//! `[wake] fix`: "blitz fix" and an instruction in plain words. The app
//! asks the model what Blitznir's typed text becomes and previews it; only
//! "confirm" (or its button) changes the text. Hands-free hears the phrase,
//! records the instruction, knows what it typed where, and hears the answer.

use super::{Driver, Hands, Msg};
use blitznir_core::{
    SAID,
    platform::Focus,
    wake::{self, CANCEL, fix_instruction, is_command},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
    time::{Duration, Instant},
};

/// What hands-free tells the app of a fix.
pub enum Fix {
    /// The fix phrase heard: its instruction is being listened for. Done,
    /// when it is a dictation, ends it at once (as the send phrase would);
    /// None: it is the next utterance, which ends at its pause.
    Listening(Option<Done>),
    /// The instruction so far, as the live dictation hears it.
    Heard(String),
    /// The send phrase or Done ended the instruction (this, as heard so
    /// far): the box shows it took it, while the final pass still runs.
    Ending(String),
    /// The fix phrase and its instruction: the app asks the model and
    /// previews the edit.
    Ask(Ask),
    /// "confirm" (true) or "cancel" said alone; the app answers whether a
    /// fix it shows took it (else the words go on as any utterance).
    Answer(bool),
    /// Whether an edit's box is up (asked, working or previewed): speech
    /// then is a change to it, dictated live.
    Up,
    /// The wake phrase while a fix's box is up: None asks whether one is
    /// (it then shows it listens); Some: the words said next, which go on
    /// its instruction, asked again.
    More(Option<String>),
}

/// Ends the instruction being dictated, from any thread.
pub type Done = Arc<dyn Fn() + Send + Sync>;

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

mod ask;
mod live;
mod more;

type App = Box<dyn Fn(Fix) -> bool + Send>;

/// The driver's side of a fix.
#[derive(Default)]
pub(super) struct Fixing {
    /// Our own window's field (the panel's composer) while it has the keys:
    /// no other app is in front then, and it says its text to no one.
    pub(super) own: Option<OwnField>,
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
    /// "blitz cancel" or the stop phrase ended the instruction: its box goes.
    pub(super) cancel: bool,
    /// The running dictation is a change to the edit up: its words go to
    /// the edit as more (on its latest version), not as a new one.
    pub(super) refining: bool,
    /// The instruction last asked, grown by each adjustment: an utterance
    /// of only its words is it heard again, no adjustment.
    asked_words: std::cell::RefCell<String>,
    /// When the microphone last heard something loud: an instruction still
    /// being said keeps its box.
    pub(super) last_loud: Option<Instant>,
    /// The running dictation said the phrase: its box shows.
    heard_live: bool,

    /// What it said after the phrase so far, as the box's field shows it.
    said: String,
}

impl Fixing {
    /// The running dictation goes to the edit box, all or from its phrase on.
    pub(super) fn in_box(&self) -> bool {
        self.instructing || self.heard_live
    }

    /// Whether an edit's box is up (`Fix::Up`).
    pub(super) fn up(&self) -> bool {
        (self.app.as_ref()).is_some_and(|app| app(Fix::Up))
    }

    /// The instruction has words so far.
    pub(super) fn has_said(&self) -> bool {
        self.said.chars().any(char::is_alphanumeric)
    }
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

    /// The app's own field ([`Fixing::own`]): "blitz edit" in its window.
    /// `own(None)` reads it; `own(Some((read, kept)))` sets it to `kept` (a
    /// take-back) if it still holds `read`, Some if it did.
    pub fn on_own_field(&self, own: impl Fn(Option<Pair>) -> Option<String> + Send + 'static) {
        let own: OwnField = Box::new(own);
        let _ = (self.tx).send(Msg::Run(Box::new(move |d| d.fixing.own = Some(own))));
    }
}

type Pair = (String, String);
type OwnField = Box<dyn Fn(Option<Pair>) -> Option<String> + Send>;

impl Driver {
    /// The text before the caret in `to`: another app's by the platform,
    /// ours (no app named) by the app.
    pub(super) fn field_of(&self, to: &Focus) -> Option<String> {
        match (to.0, &self.fixing.own) {
            (None, Some(own)) => own(None).or_else(|| self.platform.text_before_caret(to)),
            _ => self.platform.text_before_caret(to),
        }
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
        if self.fixing.listening.load(Ordering::Acquire) || self.command_echo(text, whole) {
            return true;
        }
        let (Some(app), Some((w, _))) = (&self.fixing.app, &self.on) else {
            return false;
        };
        if whole && not_the_box(text, w) {
            return false;
        }
        if self
            .fixing
            .awaiting
            .take()
            .is_some_and(|t| t.elapsed() < BEGIN)
        {
            if is_command(text, CANCEL) || is_command(text, &w.stop) {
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
        // the send phrase approves a preview (no Return: the edit is what goes);
        // with none showing it falls through and sends as ever
        let Some(answer) = self.box_answer(text, whole) else {
            return true; // the edit's own instruction heard again
        };
        if let Some(yes) = answer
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
        if whole && answer.is_none() && self.adjust(text) {
            return true;
        }
        // a longer one's clip is only its end: its start would be no phrase
        // on a field that says its text (else, or with a selection, it is
        // the select-all rewrite: commands.rs)
        let says = || {
            let field = self.field_of(&self.platform.focused_app());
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

    /// The late utterance of a send or scratch that just ended the
    /// instruction: neither its words nor a yes to a preview not seen yet.
    fn command_echo(&mut self, text: &str, whole: bool) -> bool {
        let (Some(_), Some((w, _))) = (&self.fixing.app, &self.on) else {
            return false;
        };
        let commands = [w.send.as_str(), w.scratch.as_str()];
        let echo = self.commanded.is_some_and(|t| t.elapsed() < super::AGAIN);
        if whole && echo && wake::command_like(text, &commands) {
            self.commanded = None;
            log::info!("wake: {text:?} is the command that ended the instruction");
            return true;
        }
        false
    }

    /// Words said while an edit's box is up: they adjust its edit, asked
    /// again with the instruction grown, as often as one likes ("blitz
    /// send" or "confirm" applies it). Not a command, not the instruction
    /// heard again (its utterance closes after the ask), not a lone word
    /// (the room's noise transcribed: "Yeah?", "Já?").
    fn adjust(&self, text: &str) -> bool {
        let (Some((w, _)), Some(app)) = (&self.on, &self.fixing.app) else {
            return false;
        };
        let commands = [
            w.send.as_str(),
            w.scratch.as_str(),
            w.stop.as_str(),
            w.wake.as_str(),
        ];
        let words =
            fix_instruction(text, &w.fix_in_dictation()).unwrap_or_else(|| text.to_string());
        let heard = |s: &str| -> Vec<String> {
            s.split_whitespace()
                .map(|w| {
                    w.chars()
                        .filter(|c| c.is_alphanumeric())
                        .flat_map(char::to_lowercase)
                        .collect()
                })
                .filter(|w: &String| !w.is_empty())
                .collect()
        };
        let known = heard(&format!(
            "{} {}",
            self.fixing.asked_words.borrow(),
            commands.join(" ")
        ));
        let said = heard(&words);
        let again = said.iter().all(|w| known.contains(w));
        if said.len() < 2 || again || wake::command_like(text, &commands) {
            return false;
        }
        if !app(Fix::More(Some(words.clone()))) {
            return false; // no edit's box up
        }
        log::info!("wake: more words for the edit in its box: asked again");
        self.fixing
            .asked_words
            .borrow_mut()
            .push_str(&format!(" {words}"));
        true
    }
}

impl Driver {
    /// What `text` answers an edit's preview: yes, no, nothing (Some(None));
    /// None: the instruction's own speech heard again, to drop.
    fn box_answer(&self, text: &str, whole: bool) -> Option<Option<bool>> {
        let (Some(app), Some((w, _))) = (&self.fixing.app, &self.on) else {
            return Some(None);
        };
        let edits = w.fix_in_dictation();
        let asked = self.fixing.asked_words.borrow().clone();
        let reply = wake::box_reply(text, (&w.send, &w.stop, &edits), &asked);
        if reply == wake::Reply::Echo && whole && app(Fix::Up) {
            log::info!("wake: the edit's own instruction heard again: nothing");
            return None;
        }
        let answer = match reply {
            wake::Reply::Answer(yes) => Some(yes),
            _ => None,
        };
        // a long one (music on: the speech detector never paused) answers by
        // its last sentence: "…the sun is shining. Confirm." was lost
        Some(match whole {
            true => answer,
            false if app(Fix::Up) => last_answer(text, (&w.send, &w.stop, &edits)),
            false => None,
        })
    }
}

/// The answer a long utterance ends with: its last sentence, said alone.
fn last_answer(text: &str, phrases: (&str, &str, &str)) -> Option<bool> {
    let body = text.trim_end_matches(|c: char| c.is_whitespace() || ".!?".contains(c));
    let last = body.rsplit(['.', '!', '?']).next()?.trim();
    match wake::box_reply(last, phrases, "") {
        wake::Reply::Answer(yes) => Some(yes),
        _ => None,
    }
}

/// Commands of their own (commands.rs), not the box's: it would take a
/// two-word "Blitz close" for a misheard send and apply the edit.
fn not_the_box(text: &str, w: &blitznir_core::config::Wake) -> bool {
    is_command(text, &w.close) || is_command(text, &w.switch)
}
