//! `[wake] fix`: "blitz fix" and an instruction in plain words. The app
//! asks the model what Blitznir's typed text becomes and previews it; only
//! "confirm" (or its button) changes the text. Hands-free hears the phrase,
//! records the instruction, knows what it typed where, and hears the answer.

use super::{Driver, Hands, Msg};
use blitznir_core::{
    SAID,
    platform::Focus,
    wake::{self, CANCEL, CONFIRM, fix_instruction, is_command, ours_in},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
    thread,
    time::{Duration, Instant},
};

/// What hands-free tells the app of a fix.
pub enum Fix {
    /// The fix phrase heard: its instruction is being listened for.
    Listening,
    /// The instruction so far, as the live dictation hears it.
    Heard(String),
    /// The fix phrase and its instruction: the app asks the model and
    /// previews the edit.
    Ask(Ask),
    /// "confirm" (true) or "cancel" said alone; the app answers whether a
    /// fix it shows took it (else the words go on as any utterance).
    Answer(bool),
    /// The wake phrase while a fix's box is up: None asks whether one is
    /// (it then shows it listens); Some: the words said next, which go on
    /// its instruction, asked again.
    More(Option<String>),
}

pub struct Ask {
    /// The app Blitznir typed into, in front.
    pub to: Focus,
    /// The field's text before the caret: all a fix may change. Err: why
    /// nothing can be, for the box to say.
    pub typed: Result<String, &'static str>,
    pub instruction: String,
    /// Called with what Blitznir's text there is once the answer is typed:
    /// the edit (confirm), or `typed`.
    pub done: Box<dyn FnOnce(String) + Send>,
}

mod more;

type App = Box<dyn Fn(Fix) -> bool + Send>;

/// The driver's side of a fix.
#[derive(Default)]
pub(super) struct Fixing {
    app: Option<App>,
    /// What Blitznir typed last: the app and the text.
    ours: Option<(Focus, String)>,
    /// The instruction is being recorded: utterances meanwhile are its words.
    listening: Arc<AtomicBool>,
    /// The phrase ended a dictation then: the next utterance is its instruction.
    pub(super) awaiting: Option<Instant>,
    /// When a dictation's own phrase and instruction were last asked: a
    /// command cut at its end waits for no other instruction, and the
    /// utterance of the same words, heard as it ended, is no second fix.
    pub(super) asked: Option<Instant>,
    /// The phrase said alone: a dictation starts, its words the instruction.
    pub(super) dictate: bool,
    /// The running dictation is an edit's instruction, all of it.
    pub(super) instructing: bool,
    /// When the microphone last heard something loud: an instruction still
    /// being said keeps its box.
    pub(super) last_loud: Option<Instant>,
    /// The running dictation said the phrase: its box shows.
    heard_live: bool,

    /// What it said after the phrase so far, as the box's field shows it.
    said: String,
}

/// The instruction after the phrase alone may take this long to begin.
const BEGIN: Duration = Duration::from_secs(6);
/// After words came, this much quiet ends it: longer than the 0.5 s
/// between phrases that ends an utterance ("the part about X, I meant Y").
const PAUSE: Duration = Duration::from_millis(1200);
/// With the instruction in the phrase's own utterance, more words must
/// follow this soon to count.
const MORE: Duration = Duration::from_millis(900);
/// An utterance this soon after a dictation's fix was asked is its own
/// words heard again: the utterance ends ~0.5 s after them, the final pass
/// up to a few seconds under load.
const SAME: Duration = Duration::from_secs(3);
/// The longest instruction recorded.
const LONGEST: Duration = Duration::from_secs(30);

impl Hands {
    /// The app's side of `[wake] fix`; without one its phrase does nothing.
    pub fn on_fix(&self, app: impl Fn(Fix) -> bool + Send + 'static) {
        let app: App = Box::new(app);
        let _ = (self.tx).send(Msg::Run(Box::new(move |d| d.fixing.app = Some(app))));
    }
}

impl Driver {
    /// An utterance's transcript `text`: the fix phrase (its instruction
    /// recorded from `feed` on), "confirm" or "cancel" while a preview shows,
    /// or words of an instruction being recorded. Whether it was one.
    pub(super) fn fix(
        &mut self,
        text: &str,
        whole: bool,
        feed: &mut Option<Receiver<Vec<f32>>>,
    ) -> bool {
        if self.fixing.listening.load(Ordering::Acquire) {
            return true;
        }
        let (Some(app), Some((w, _))) = (&self.fixing.app, &self.on) else {
            return false;
        };
        if self
            .fixing
            .awaiting
            .take()
            .is_some_and(|t| t.elapsed() < BEGIN)
        {
            if is_command(text, CANCEL) {
                app(Fix::Answer(false));
                return true;
            }
            log::info!("wake: the fix's instruction, after the dictation it ended");
            // the phrase said again first ("Blitz fix, delete…") is no part of it
            let said = fix_instruction(text, &w.fix_in_dictation());
            // the speech detector cut it, `whole` or not: all of it is here
            self.ask(said.unwrap_or_else(|| text.to_string()));
            return true;
        }
        let answer = [(CONFIRM, true), (CANCEL, false)]
            .into_iter()
            .find(|(p, _)| is_command(text, p));
        if let Some((_, yes)) = answer.filter(|_| whole)
            && (app(Fix::Answer(yes)) || {
                log::info!(
                    "wake: {} said, but no fix answers to it",
                    if yes { "confirm" } else { "cancel" }
                );
                false
            })
        {
            log::info!(
                "wake: fix {} by voice",
                if yes { "confirmed" } else { "cancelled" }
            );
            return true;
        }
        // a longer one's clip is only its end: its start would be no phrase
        // on a field that says its text (else, or with a selection, it is
        // the select-all rewrite: commands.rs)
        let says = || {
            let field = self
                .platform
                .text_before_caret(&self.platform.focused_app());
            field.is_some_and(|t| !t.trim().is_empty())
        };
        let found = fix_instruction(text, &w.fix_in_dictation());
        let says = found.is_some() && says();
        log::debug!(target: SAID, "edit phrase in {text:?}: {found:?}, the field says its text: {says}");
        let Some(rest) = found.filter(|_| says) else {
            return false;
        };
        if self.fixing.asked.is_some_and(|t| t.elapsed() < SAME) {
            log::info!("wake: fix phrase in {text:?}, the dictation's own just asked");
            return true;
        }
        log::info!("wake: fix phrase in {text:?}");
        match feed.take() {
            // the phrase alone: its instruction dictated, live in the box (a
            // dictation from the phrase on: the phrase keeps it out of the field)
            Some(feed) if rest.trim().is_empty() => {
                self.feed = Some(feed);
                self.heard = String::new();
                self.fixing.dictate = true;
            }
            _ => self.ask(rest),
        }
        true
    }

    /// The edit phrase said alone: the dictation it starts is all its
    /// instruction, its box up at once.
    pub(super) fn start_instruction(&mut self) {
        self.dictator.instruct_next();
        self.fixing.instructing = true;
        self.fixing.heard_live = true;
        if let Some(app) = &self.fixing.app {
            app(Fix::Listening);
        }
    }

    /// The fix phrase ended a dictation (said at its end, taken off it):
    /// the next utterance is its instruction.
    pub(super) fn fix_next(&mut self) {
        if self.fixing.asked.is_some_and(|t| t.elapsed() < SAME) {
            return;
        }
        log::info!("wake: fix phrase at the dictation's end: listening for its instruction");
        self.fixing.awaiting = Some(Instant::now());
        if let Some(app) = &self.fixing.app {
            app(Fix::Listening);
        }
        // nothing said in time: its box goes, not after its whole countdown;
        // speech meanwhile (its utterance not cut yet) keeps it
        let tx = self.tx.clone();
        let done = Arc::new(AtomicBool::new(false));
        let expire = move || {
            thread::sleep(BEGIN);
            while !done.load(Ordering::Acquire) {
                let done = done.clone();
                let check = move |d: &mut Driver| {
                    let Some(_) = d.fixing.awaiting else {
                        return done.store(true, Ordering::Release);
                    };
                    let talking = d.fixing.last_loud.is_some_and(|t| t.elapsed() < PAUSE);
                    if talking {
                        return;
                    }
                    d.fixing.awaiting = None;
                    done.store(true, Ordering::Release);
                    log::info!("wake: no fix instruction came: its box goes");
                    if let Some(app) = &d.fixing.app {
                        app(Fix::Answer(false));
                    }
                };
                if tx.send(Msg::Run(Box::new(check))).is_err() {
                    return;
                }
                thread::sleep(Duration::from_millis(400));
            }
        };
        if let Err(e) = thread::Builder::new().name("fix-wait".into()).spawn(expire) {
            log::warn!("wake: fix: {e}");
        }
    }

    /// The app asked to fix the field's text in the app in front.
    fn ask(&mut self, instruction: String) {
        // "…, blitz send" ended it: a command, not its words
        let instruction = match &self.on {
            Some((w, _)) => wake::strip_leftover(&instruction, &[w.send.clone(), w.stop.clone()]),
            None => instruction,
        };
        let to = self.platform.focused_app();
        let typed = self.field_text(to);
        let tx = self.tx.clone();
        let done = move |text: String| {
            let _ = tx.send(Msg::Run(Box::new(move |d: &mut Driver| d.fixed(to, text))));
        };
        log::info!(
            "wake: fix asked: instruction {} chars, {} chars typed: {:?}",
            instruction.chars().count(),
            typed.as_ref().map_or(0, |t| t.chars().count()),
            typed.as_ref().err()
        );
        if let Some(app) = &self.fixing.app {
            app(Fix::Ask(Ask {
                to,
                typed,
                instruction,
                done: Box::new(done),
            }));
        }
    }

    /// The text before the caret in `to`'s field: all a fix edits (any
    /// field, not only what Blitznir typed); else why not. Read until two
    /// reads agree: the final pass's Backspaces land after they are sent.
    /// A field that will not say (none while text is selected) is never
    /// guessed at: the Backspaces could eat text it did not show.
    fn field_text(&self, to: Focus) -> Result<String, &'static str> {
        let start = Instant::now();
        let mut last = self.platform.text_before_caret(&to);
        while start.elapsed() < Duration::from_secs(1) {
            thread::sleep(Duration::from_millis(80));
            let now = self.platform.text_before_caret(&to);
            if now == last {
                break;
            }
            last = now;
        }
        log::debug!(target: SAID, "field of {to:?}: {last:?}");
        match last {
            None => Err("This field does not say what is before the caret (or text is selected)."),
            Some(t) if t.trim().is_empty() => Err("Nothing in this field to fix."),
            Some(t) => Ok(t),
        }
    }

    /// A dictation ended; `typed`: `text` went onto the screen in `to`,
    /// after what Blitznir typed there before if the field shows both.
    /// One that said the fix phrase and an instruction after it asks for the
    /// fix; the screen stays as it is until the answer. What it typed.
    pub(super) fn typed(&mut self, typed: bool, text: String, to: Focus) -> String {
        let shown = std::mem::take(&mut self.fixing.heard_live);
        self.fixing.instructing = false;
        self.fixing.said.clear();
        self.remember(typed, &text, to);
        let Some(app) = self.fixing.app.as_ref() else {
            return text;
        };
        // the final pass stopped the text before a fix phrase; what followed
        // (also when nothing was typed: a dictation that began with it)
        let aside = self.dictator.take_aside();
        if !typed && aside.is_none() {
            return text;
        }
        match aside {
            Some(instruction) if !instruction.is_empty() => {
                log::info!(
                    "wake: fix phrase in the dictation, instruction {} chars",
                    instruction.len()
                );
                self.ask(instruction);
                self.fixing.asked = Some(Instant::now());
            }
            // the phrase alone at its end: the next utterance is its instruction
            Some(_) => self.fix_next(),
            None if shown => drop(app(Fix::Answer(false))), // its box goes: no instruction came
            None => {}
        }
        text
    }

    /// The live dictation says the fix phrase: its box shows at once, so the
    /// phrase is seen heard while the instruction is still being said.
    pub(super) fn fix_live(&mut self) {
        let Some((w, _)) = &self.on else { return };
        let Some(app) = self.fixing.app.as_ref() else {
            return;
        };
        let live = self.dictator.live_text();
        let split = wake::split_fix(&live, &w.fix_in_dictation()).map(|(_, said)| said);
        let said = match (self.fixing.instructing, split) {
            (_, Some(said)) => said,
            (true, None) => live.trim().to_string(),
            (false, None) => return,
        };
        if !self.fixing.heard_live {
            log::info!("wake: fix phrase in the live dictation");
            self.fixing.heard_live = true;
            app(Fix::Listening);
        }
        // what follows it, into the box's field as it is said
        if self.fixing.said != said {
            log::debug!(target: SAID, "live instruction: {said:?}");
            app(Fix::Heard(said.clone()));
            self.fixing.said = said;
        }
    }

    fn remember(&mut self, typed: bool, text: &str, to: Focus) {
        if !typed {
            return;
        }
        let field = self.platform.text_before_caret(&to);
        let prev = (self.fixing.ours.as_ref()).filter(|o| o.0 == to);
        let ours = ours_in(field.as_deref(), prev.map(|o| o.1.as_str()), text);
        self.fixing.ours = Some((to, ours));
    }

    /// The app answered a fix: Blitznir's text in `to` is `text` now.
    fn fixed(&mut self, to: Focus, text: String) {
        if let Some((at, last)) = self.last.as_mut()
            && *at == to
        {
            last.clone_from(&text); // the take-back phrase's too
        }
        self.fixing.ours = Some((to, text));
    }
}
