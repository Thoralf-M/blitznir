//! An utterance the ear closed: the phrases its transcript says where the
//! spotter missed them, and the edit phrase at a long one's start.

use super::Driver;
use blitznir_core::{
    SAID,
    dictation::Phase,
    wake::{Act, Kind},
};
use std::{sync::mpsc, time::Instant};

impl Driver {
    /// A short utterance, or any while a send phrase could follow: the
    /// transcript has a phrase right where the spotter missed it (a
    /// speaker's clear "hey blitz" five times in a row).
    pub(super) fn utterance(
        &mut self,
        clip: &[f32],
        mut feed: Option<mpsc::Receiver<Vec<f32>>>,
        whole: bool,
        now: Instant,
    ) -> Option<Act> {
        let w = self.on.as_ref()?.0.clone();
        let armed = self.listener.armed(now);
        if !armed && self.dictator.phase() != Phase::Idle {
            // dictating: the live text has it; a command ends ours
            self.alone = self.woke.then_some(now);
            return None;
        }
        if !whole && self.refine_live(&mut feed) {
            return self.listener.hit(Kind::Wake, now);
        }
        // a long one, nothing armed: only its start is heard, and only an
        // edit phrase there ("blitz edit, translate it…") takes it further
        let edit_only = !armed && !whole && self.fixing.awaiting.is_none();
        if edit_only {
            let edits = w.fix_in_dictation();
            let head = &clip[..clip.len().min(crate::wake::CLIP * 3 / 2)];
            let head = (!edits.is_empty())
                .then(|| self.dictator.transcribe(head))
                .flatten();
            log::debug!(target: SAID, "long utterance, its start: {head:?}");
            let opens =
                head.is_some_and(|h| blitznir_core::wake::fix_instruction(&h, &edits).is_some());
            if !opens {
                return None;
            }
            log::info!("wake: a long utterance opens with the edit phrase");
        }
        let Some(text) = self.dictator.transcribe(clip) else {
            log::info!("wake: an utterance the speech model could not take");
            return None;
        };
        let wav = self.debug.clip("utterance", clip);
        log::debug!(target: SAID, "utterance (whole {whole}, armed {armed}): {text:?} ({wav:?})");
        use blitznir_core::wake::{command_like, is_command, said_apart};
        if self.fix(&text, whole, &mut feed) {
            if std::mem::take(&mut self.fixing.dictate) {
                log::info!("wake: the edit phrase alone: its instruction dictated");
                self.start_instruction();
                return self.listener.hit(Kind::Wake, now);
            }
            return None;
        }
        if edit_only {
            return None;
        }
        // a command is all of it (`whole`): a longer one's clip is only its end
        let armed = armed && whole;
        // the take-back first, and any time: it removes the sentence before
        // the caret, dictated or not; a send only after a dictation of ours
        if whole && is_command(&text, &w.scratch) {
            log::info!("wake: scratch phrase in {text:?}");
            self.scratch_back(self.listener.armed(now));
            return None;
        }
        if let Some(act) = self.edit_phrase(&text, whole, &mut feed, now) {
            return act;
        }
        if whole && is_command(&text, &w.send) {
            log::info!("wake: send phrase in {text:?}");
            return match armed {
                // after a dictation of ours: into its app; else wherever the keys are
                true => self.listener.hit(Kind::Send, now),
                false => self.send_here(&text, &w.send),
            };
        }
        // "Blitz end.": a command misheard (or a send with nothing to send),
        // no wake phrase: a dictation of "End" helps no one
        let cmds = [w.scratch.as_str(), w.send.as_str()];
        if whole && command_like(&text, &cmds) && !command_like(&text, &[&w.wake]) {
            log::info!("wake: no command now in {text:?}");
            return None;
        }
        let cmds = [&w.stop, &w.send, &w.scratch, &w.fix, &w.edit].map(String::as_str);
        let accented = || whole && blitznir_core::wake::said_accented_alone(&text, &w.wake);
        if said_apart(&text, &w.wake, &cmds) || accented() {
            log::info!("wake: wake phrase in {text:?}");
            self.feed = feed;
            // its clip goes to the dictation: the phrase comes off as written here
            self.heard = blitznir_core::wake::said_prefix(&text, &w.wake).unwrap_or_default();
            return self.listener.hit(Kind::Wake, now);
        }
        if armed {
            log::info!("wake: send armed, heard {text:?}: no phrase");
        }
        None
    }
}
