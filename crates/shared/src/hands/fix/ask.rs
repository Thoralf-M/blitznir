//! Asking for a fix: the instruction at a dictation's end, the field's
//! text it edits, and what Blitznir's text is once the app answers.

use super::{Ask, BEGIN, Fix, PAUSE, SAME, live::after_scratch};
use crate::hands::{Driver, Msg};
use blitznir_core::{
    SAID,
    platform::Focus,
    wake::{self, ours_in},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

impl Driver {
    /// The fix phrase ended a dictation (said at its end, taken off it):
    /// the next utterance is its instruction.
    pub(in crate::hands) fn fix_next(&mut self) {
        if self.fixing.asked.is_some_and(|t| t.elapsed() < SAME) {
            return;
        }
        log::info!("wake: fix phrase at the dictation's end: listening for its instruction");
        self.fixing.awaiting = Some(Instant::now());
        if let Some(app) = &self.fixing.app {
            app(Fix::Listening(None));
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
    pub(super) fn ask(&mut self, instruction: String) {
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
        self.fixing.asked_words.replace(instruction.clone());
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
    /// `scratched`: the scratch phrase ended the dictation (its instruction
    /// cleared).
    pub(in crate::hands) fn typed(
        &mut self,
        typed: bool,
        text: String,
        to: Focus,
        (scratched, by_send): (bool, bool),
    ) -> String {
        let shown = std::mem::take(&mut self.fixing.heard_live);
        self.fixing.instructing = false;
        self.fixing.said.clear();
        if std::mem::take(&mut self.fixing.cancel) {
            log::info!("wake: the edit's instruction cancelled by voice");
            self.dictator.take_aside();
            if let Some(app) = &self.fixing.app {
                app(Fix::Answer(false));
            }
            self.remember(typed, &text, to);
            return text;
        }
        self.fixing.said.clear();
        self.remember(typed, &text, to);
        let Some(app) = self.fixing.app.as_ref() else {
            return text;
        };
        // the final pass stopped the text before a fix phrase; what followed
        // (also when nothing was typed: a dictation that began with it)
        let scratch = self.on.as_ref().map_or("", |(w, _)| w.scratch.as_str());
        let aside = (self.dictator.take_aside()).map(|i| {
            if scratched {
                String::new()
            } else {
                after_scratch(&i, scratch)
            }
        });
        if std::mem::take(&mut self.fixing.refining) {
            let change = aside.unwrap_or_default();
            // "blitz send" with no new words applies the edit; with words,
            // they change it once more, and the next send applies that
            let answer = match by_send && change.trim().is_empty() {
                true => Fix::Answer(true),
                false => Fix::More(Some(change)),
            };
            self.fixing.asked = Some(Instant::now());
            app(answer);
            return text;
        }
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
