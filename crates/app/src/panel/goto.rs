//! `[wake] goto`: "blitz Spotify" → the platform's places, the picked model's
//! choice among them (no thinking), gone to; the note (note.rs) says where,
//! or why not.

use super::{Panel, spawn};
use blitznir_core::{dictation::Tidy, llm::CancellationToken, places, tasks};
use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

/// The model's check of a dictation's end waits this long at most: the
/// send waits on it; past it the rule decides (`wake::drop_tries`).
const TIDY_WAIT: Duration = Duration::from_millis(1500);

impl Panel {
    pub(super) fn goto(self: &Arc<Self>, words: String) {
        let me = self.clone();
        if let Err(e) = spawn("goto", move || me.goto_now(&words)) {
            log::error!("goto: {e}");
        }
    }

    fn goto_now(self: &Arc<Self>, words: &str) {
        // a fixed press said as it is: at once, no list and no model
        if let Some(k) = places::press_said(words) {
            return self.went(words, &places::Place::Press(k));
        }
        self.note(&format!("Looking for {words}…"), false);
        let t0 = Instant::now();
        let places = self.platform.places();
        let listed = t0.elapsed();
        let cfg = self.cfg();
        let (ep, model) = match self.target(&cfg) {
            Ok(t) => t,
            Err(e) => {
                log::warn!("goto: {e}");
                return self.note("Go to: no model picked at the top right", false);
            }
        };
        let body = tasks::goto_body(&model, &places, words);
        let cancel = CancellationToken::default();
        let answer = self.block_on(self.client.stream_served(&ep, body, &cfg, &cancel));
        let asked = t0.elapsed() - listed;
        let place = match &answer {
            Ok(a) => tasks::goto_pick(a, &places).and_then(|id| places.pick(id)),
            Err(e) => {
                log::warn!("goto: {e}");
                return self.note(&format!("Go to {words}: the model did not answer"), false);
            }
        };
        let n = places.list.len();
        log::info!(
            "goto: {words:?} → {answer:?} ({n} places listed in {listed:?}, picked in {asked:?})"
        );
        let Some(place) = place else {
            // nothing open matched: the app is closed, or the words misheard
            return self.note(&format!("Heard \"{words}\": nothing open like it"), true);
        };
        self.went(words, &place);
    }

    /// Gone to `place` (or not): the note says which.
    fn went(self: &Arc<Self>, words: &str, place: &places::Place) {
        let to = places::label(place);
        log::info!("goto: {words:?} → {to}");
        match self.platform.go_to(place) {
            Ok(true) => self.note(&format!("{words} → {to}"), false),
            // AppleScript refused: Privacy & Security → Automation lacks Blitznir
            Ok(false) => self.note(
                &format!("Could not switch to {to}: see Privacy → Automation"),
                false,
            ),
            Err(e) => log::error!("goto: {e}"),
        }
    }

    /// The dictation's model check of its end ([`Panel::tidy_end`]).
    pub fn tidy_hook(self: &Arc<Self>) -> Tidy {
        let me = Arc::downgrade(self);
        Tidy(Arc::new(move |text, command| {
            me.upgrade()?.tidy_end(text, command)
        }))
    }

    /// `text`, ended by `command`, without a missed try of it, as the picked
    /// model reads its end; None: no model, no answer in time, or none usable.
    fn tidy_end(&self, text: &str, command: &str) -> Option<String> {
        let cfg = self.cfg();
        let (ep, model) = self.target(&cfg).ok()?;
        // all its spellings: after a pause, every command's ("blitz stop,
        // blitz send, …"), as a try of any may be there
        let phrase = blitznir_core::wake::alternatives(command)
            .collect::<Vec<_>>()
            .join("\" or \"");
        let body = tasks::tidy_body(&model, text, &phrase);
        let cancel = CancellationToken::default();
        let late = cancel.clone();
        thread::spawn(move || {
            thread::sleep(TIDY_WAIT);
            late.cancel();
        });
        let t0 = Instant::now();
        let answer = self.block_on(self.client.stream_served(&ep, body, &cfg, &cancel));
        cancel.cancel(); // the timer's work done
        let answer = match answer {
            Ok(a) => a,
            Err(e) => {
                log::info!("tidy: no answer in {:?}: {e}", t0.elapsed());
                return None;
            }
        };
        let out = tasks::tidy_cut(text, &answer, command);
        let cut = out.as_ref().map(|o| text.trim_end().len() - o.len());
        log::info!(
            "tidy: answer {answer:?} in {:?}, {cut:?} bytes cut",
            t0.elapsed()
        );
        out
    }
}
