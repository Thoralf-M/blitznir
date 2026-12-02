//! An edit's instruction ends when it sounds finished (turn.rs), not only
//! after its pause or "blitz send": "make it formal" and a breath ends it.
//! Ordinary dictation is not asked: a finished sentence there is often
//! followed by the next after a thought.

use super::Driver;
use blitznir_core::dictation::Phase;

impl Driver {
    /// A 50 ms frame of the microphone.
    pub(super) fn edit_turn(&mut self, pcm: &[f32]) {
        let dictating = matches!(self.dictator.phase(), Phase::Live | Phase::Batch);
        if !(dictating && self.fixing.in_box()) {
            self.turn.reset();
            return;
        }
        self.turn.hear(pcm);
        // ended by a command ("…make it formal, blitz send"): its own path
        // ends it a little later and takes its words off; ended here they stay
        let commanded = self.on.as_ref().is_some_and(|(w, _)| {
            // the newest guess: the confirmed text lags it by a word ("…Blitz"
            // there, "…Blitzzent." here, and the turn ended between them)
            let live = self.dictator.guess_text();
            [&w.send, &w.stop, &w.scratch, &w.edit, &w.fix]
                .iter()
                .any(|c| blitznir_core::wake::command_tail_loose(&live, c).is_some())
        });
        // the live text lags the voice: its words stalled while the speaker
        // still talked ("translates this to" ended "…but delete the first
        // sentence"), so the microphone must be quiet too
        let quiet = self
            .fixing
            .last_loud
            .is_none_or(|t| t.elapsed() >= crate::turn::PAUSE);
        let words = self.dictator.words_at();
        if !commanded && quiet && self.fixing.has_said() && self.turn.finished(words) {
            log::info!("wake: the edit's instruction sounds finished: it ends");
            self.dictator.stop(); // a press could start one, had it just ended
            self.show_ending();
            self.turn.reset();
        }
    }
}
