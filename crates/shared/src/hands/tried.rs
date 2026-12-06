//! A command's try the transcript garbled at a dictation's end ("Und bitte
//! stopp.", "Complets stop."): its first word heard as talk, so neither the
//! spotter nor the text took it. Once the words settle on an end like one
//! (core's `wake::ends_like`), the app's model is asked, as its tidy check
//! (a number: the try's first word, 0 for none); a yes ends the dictation as
//! the command would. On real talk ending so ("…grün sind.", "Okay, the
//! report is ready, let's send.") it said no in 19 of 20 sentences; on the
//! logged tries it caught 5 of 9 (the rest read as talk: "Let's stop.").

use super::{After, Driver, Msg};
use std::thread;

/// A try longer than this is no try: a yes over more words cut talk.
const MOST: usize = 4;

#[derive(Default)]
pub(super) struct Tried {
    /// Counts dictations: an answer about an earlier one is dropped.
    round: u64,
    /// The live text last asked about: each is asked once.
    asked: Option<String>,
    /// The model's yes: the text asked about, the try's words, the phrase,
    /// and the command's deed (None: the stop phrase).
    yes: Option<(String, String, String, Option<After>)>,
    /// A stop so taken: its phrase, for the final pass.
    pub(super) stop: Option<String>,
}

impl Tried {
    /// A dictation started: nothing of the last one carries over.
    pub(super) fn reset(&mut self) {
        let round = self.round + 1;
        *self = Tried {
            round,
            ..Tried::default()
        };
    }
}

impl Driver {
    /// Asks the model about the live text's end, once per text, off this
    /// thread; its answer comes back as a message.
    pub(super) fn ask_tried(&mut self) {
        let Some((w, _)) = &self.on else { return };
        let live = self.dictator.live_text();
        if self.fixing.in_box() || self.tried.asked.as_deref() == Some(live.as_str()) {
            return;
        }
        let commands = [(w.stop.clone(), None), (w.send.clone(), Some(After::Send))];
        let Some((setting, then)) = (commands.into_iter())
            .find(|(s, _)| !s.trim().is_empty() && blitznir_core::wake::ends_like(&live, s))
        else {
            return;
        };
        let Some(tidy) = blitznir_core::lock(&self.dictator.app)
            .as_ref()
            .map(|a| a.0.clone())
        else {
            return;
        };
        self.tried.asked = Some(live.clone());
        let (tx, round) = (self.tx.clone(), self.tried.round);
        let ask = move || {
            let Some(kept) = (tidy.0)(&live, &setting) else {
                return;
            };
            // the model's cut keeps the text before the try: the rest is it
            let Some(tail) = live.trim_end().strip_prefix(kept.as_str()) else {
                return;
            };
            let tail: String = tail.chars().filter(|c| *c != ',').collect();
            let tail = tail.trim().to_string();
            if tail.is_empty() || tail.split_whitespace().count() > MOST {
                return;
            }
            let yes = (live, tail, setting, then);
            let take = move |d: &mut Driver| {
                if d.tried.round == round {
                    d.tried.yes = Some(yes);
                }
            };
            let _ = tx.send(Msg::Run(Box::new(take)));
        };
        if let Err(e) = thread::Builder::new().name("tried".into()).spawn(ask) {
            log::warn!("wake: {e}");
        }
    }

    /// The model's yes, while the live text is still the one asked about:
    /// the command's cut set, true to end the dictation.
    pub(super) fn take_tried(&mut self) -> bool {
        let Some((asked, tail, setting, then)) = self.tried.yes.take() else {
            return false;
        };
        if self.fixing.in_box() || self.dictator.live_text() != asked {
            return false; // more was said: the try was talk after all
        }
        log::info!("wake: the model took {tail:?} for {setting:?}");
        // the phrase alone, never the try's words: as a phrase of its own,
        // its "Und" made the final pass's rule cut a sentence to its first
        // word; the final pass asks the model again, and keeps the words
        // when no answer comes
        match then {
            Some(then) => self.cut = Some((setting, then)),
            None => self.tried.stop = Some(setting),
        }
        self.alone = None;
        true
    }
}
