//! The live side of a fix's instruction: the box opened from the live
//! dictation, its words into the box's field, and the box's Done.

use super::{Done, Fix};
use crate::hands::{Driver, Msg};
use blitznir_core::{SAID, wake};
use std::sync::{Arc, mpsc::Receiver};

impl Driver {
    /// The edit phrase said alone: the dictation it starts is all its
    /// instruction, its box up at once.
    /// Speech starting while an edit's box is up: a change to it, dictated
    /// live into its field (the countdown, Done, "blitz send" to finish)
    /// and asked on the edit's latest version. Whether it took `feed`.
    pub(in crate::hands) fn refine_live(&mut self, feed: &mut Option<Receiver<Vec<f32>>>) -> bool {
        let up = (self.fixing.app.as_ref()).is_some_and(|app| app(Fix::Up));
        let Some(f) = feed.take().filter(|_| up) else {
            return false;
        };
        log::info!("wake: speech while an edit is up: a change to it, dictated");
        self.feed = Some(f);
        self.heard = String::new();
        self.fixing.refining = true;
        self.start_instruction();
        true
    }

    /// The box's Done: the dictation of the instruction ends now.
    fn done(&self) -> Done {
        let tx = self.tx.clone();
        Arc::new(move || {
            let _ = tx.send(Msg::Run(Box::new(|d: &mut Driver| {
                use blitznir_core::dictation::Phase::{Batch, Live};
                let dictating = matches!(d.dictator.phase(), Live | Batch);
                if dictating && d.fixing.in_box() {
                    log::info!("wake: the edit box's Done ended its instruction");
                    d.dictator.stop();
                    d.show_ending();
                }
            })));
        })
    }

    /// The instruction is over (its send phrase heard, or Done): the box
    /// says so at once, not only once the final pass and the model are done.
    pub(in crate::hands) fn show_ending(&self) {
        let (Some((w, _)), Some(app)) = (&self.on, &self.fixing.app) else {
            return;
        };
        app(Fix::Ending(wake::strip_tail(&self.fixing.said, &w.send)));
    }

    pub(in crate::hands) fn start_instruction(&mut self) {
        self.dictator.instruct_next();
        self.listener.editing();
        self.fixing.instructing = true;
        self.fixing.heard_live = true;
        if let Some(app) = &self.fixing.app {
            app(Fix::Listening(Some(self.done())));
        }
    }

    /// The live dictation says the fix phrase: its box shows at once, so the
    /// phrase is seen heard while the instruction is still being said.
    pub(in crate::hands) fn fix_live(&mut self) {
        let Some((w, _)) = &self.on else { return };
        let Some(app) = self.fixing.app.as_ref() else {
            return;
        };
        // the newest guess: the box opened only once the words after the
        // phrase confirmed its "edit" ("blitz edit delete everything" said
        // quickly: the box came with all of it)
        let live = self.dictator.guess_text();
        let split = wake::split_fix(&live, &w.fix_in_dictation()).map(|(_, said)| said);
        let said = match (self.fixing.instructing, split) {
            (_, Some(said)) => said,
            // only the phrase's words (the decoder at times has just "Blitz"):
            // no instruction yet, the box keeps what it shows
            (true, None) if wake::phrase_only(&live, &w.fix_in_dictation()) => return,
            (true, None) => live.trim().to_string(),
            (false, None) => return,
        };
        if !self.fixing.heard_live {
            log::info!("wake: fix phrase in the live dictation");
            self.fixing.heard_live = true;
            self.listener.editing(); // its instruction ends after the edit's pause
            app(Fix::Listening(Some(self.done())));
        }
        let kept = after_scratch(&said, &w.scratch);
        let scratched = kept != said;
        let said = kept;
        // what follows it, into the box's field as it is said; the decoder
        // drops a last word and brings it back: the field never steps back
        // to a start of what it shows (the final pass has the last word),
        // but for the scratch phrase, which clears it
        let back = !scratched
            && said.len() < self.fixing.said.len()
            && self.fixing.said.starts_with(&said);
        if self.fixing.said != said && !back {
            log::debug!(target: SAID, "live instruction: {said:?}, of {live:?}");
            app(Fix::Heard(said.clone()));
            self.fixing.said = said;
        }
    }
}

/// An instruction from its last scratch phrase on: "blitz delete" said in
/// the edit box clears what came before it, as it takes back a sentence in
/// a field.
pub(super) fn after_scratch(instruction: &str, scratch: &str) -> String {
    match scratch.trim().is_empty() {
        true => instruction.to_string(),
        false => wake::find_fix(instruction, scratch)
            .map_or_else(|| instruction.to_string(), |(_, rest)| rest),
    }
}
