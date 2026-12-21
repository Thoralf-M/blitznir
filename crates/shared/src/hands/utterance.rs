//! An utterance the ear closed: the phrases its transcript says where the
//! spotter missed them, and the edit phrase at a long one's start.

use super::Driver;
use blitznir_core::{
    SAID,
    config::Wake,
    dictation::Phase,
    wake::{Act, Kind},
};
use std::{sync::mpsc, time::Instant};

/// A breath between "blitz" and its words, not a new thought (0.5 s ends
/// an utterance; the owner's "blitz … switch to" took over a second).
const JOIN: std::time::Duration = std::time::Duration::from_secs(3);

impl Driver {
    /// A long utterance with nothing armed: only its start is heard, and
    /// only an edit phrase there ("blitz edit, translate it…") takes it on.
    fn long_opens(&mut self, clip: &[f32], edits: &str) -> bool {
        let head = &clip[..clip.len().min(crate::wake::CLIP * 3 / 2)];
        let head = (!edits.is_empty())
            .then(|| self.dictator.transcribe(head, false))
            .flatten();
        // its audio too: commands in long ones (over music) were missed most
        let named = (head.as_deref().zip(self.on.as_ref()))
            .is_some_and(|(h, (w, _))| blitznir_core::wake::names_command(h, w));
        let wav = self.debug.utterance_clip("long", clip, named);
        log::debug!(target: SAID, "long utterance, its start: {head:?} ({wav:?})");
        let opens = (head.as_deref())
            .is_some_and(|h| blitznir_core::wake::fix_instruction(h, edits).is_some());
        if opens {
            log::info!("wake: a long utterance opens with the edit phrase");
        } else if wav.is_some() {
            let start = head.as_deref().unwrap_or_default().trim();
            self.heard(format!(
                "Heard a long utterance, no command: \"{start}…\" (saved)"
            ));
        }
        opens
    }
    /// The fast model screens the room's talk; a text that may be kept (an
    /// edit's words, a command's) is decoded again by the full one.
    fn utterance_text(&self, clip: &[f32], armed: bool, w: &Wake) -> Option<String> {
        let text = self.dictator.transcribe(clip, false)?;
        // a lone "blitz" before: these are its command's words
        let kept = armed
            || self.blitz.is_some()
            || self.fixing.awaiting.is_some()
            || blitznir_core::wake::names_command(&text, w)
            || self.fixing.up();
        Some(match kept && self.dictator.two_pass() {
            true => self.dictator.transcribe(clip, true).unwrap_or(text),
            false => text,
        })
    }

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
        if edit_only && !self.long_opens(clip, &w.fix_in_dictation()) {
            return None;
        }
        let Some(text) = self.utterance_text(clip, armed, &w) else {
            log::info!("wake: an utterance the speech model could not take");
            return None;
        };
        let named = blitznir_core::wake::names_command(&text, &w);
        let wav = self.debug.utterance_clip("utterance", clip, named);
        if wav.is_some() {
            // the action's own note, if any, replaces it
            (self.order)(super::Order::Heard(format!(
                "Heard \"{}\" (saved)",
                text.trim()
            )));
        }
        log::debug!(target: SAID, "utterance (whole {whole}, armed {armed}): {text:?} ({wav:?})");
        let text = self.after_blitz(text, &w.goto, now)?;
        use blitznir_core::wake::{is_command, said_apart};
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
        if let Some(act) = self.agent(&text, whole, &mut feed, now) {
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
        if whole && self.not_the_wake(&text, &w) {
            return None;
        }
        let cmds = [&w.stop, &w.send, &w.scratch, &w.fix, &w.edit].map(String::as_str);
        let accented = || whole && blitznir_core::wake::said_accented_alone(&text, &w.wake);
        // a long one only when it opens with the phrase: with music on, one
        // ran 20 s and held "…the hey Blitz, the sun…" (a lyric, or the
        // owner's earlier wake re-heard) and started a dictation into the field
        let opens = whole || blitznir_core::wake::said_prefix(&text, &w.wake).is_some();
        // "blitz …" alone is a command, never a dictation: the phrase's "hey"
        // must be heard (the spotter, apart from this, hears it whole)
        let hey = w.wake.split_whitespace().count() < 2 || blitznir_core::wake::hey_first(&text);
        if opens && hey && (said_apart(&text, &w.wake, &cmds) || accented()) {
            log::info!("wake: wake phrase in {text:?}");
            self.feed = feed;
            // its clip goes to the dictation: the phrase comes off as written here
            self.heard = blitznir_core::wake::said_prefix(&text, &w.wake).unwrap_or_default();
            return self.listener.hit(Kind::Wake, now);
        }
        if armed {
            log::info!("wake: send armed, heard {text:?}: no phrase");
        }
        if whole && blitznir_core::places::mentions(&text, &w.goto) {
            self.no_command(&text);
        }
        None
    }

    /// A go-to ("Blitz Spotify.", before the checks below would take it for
    /// a misheard send, or "Blitz zu Discord." for the wake phrase without
    /// its "hey"), or a command misheard ("Blitz end.", or a send with
    /// nothing to send): no dictation; whether it was either.
    fn not_the_wake(&self, text: &str, w: &blitznir_core::config::Wake) -> bool {
        if self.goto(text, w) {
            return true;
        }
        let cmds = [w.scratch.as_str(), w.send.as_str()];
        use blitznir_core::wake::command_like;
        let misheard = command_like(text, &cmds) && !command_like(text, &[&w.wake]);
        if misheard {
            log::info!("wake: no command now in {text:?}");
            self.no_command(text);
        }
        misheard
    }

    /// "blitz Spotify": what follows the go-to word, said first, names a
    /// place ("Hey blitz, …" opens with "hey": the wake phrase's); whether it did.
    fn goto(&self, text: &str, w: &blitznir_core::config::Wake) -> bool {
        let Some(place) = blitznir_core::places::command(text, &w.goto) else {
            return false;
        };
        // an edit box's answers, never a key: "Blitz confirm." with no box
        // went to the model, which pressed Return and sent a chat message
        let answer = ["confirm", "cancel", "bestätigen", "abbrechen"];
        if answer
            .iter()
            .any(|a| blitznir_core::wake::is_command(&place, a))
        {
            log::info!("wake: {text:?} answers no edit box now: nothing");
            self.no_command(text);
            return true;
        }
        log::info!("wake: go-to word in {text:?}");
        (self.order)(super::Order::Goto(place));
        true
    }

    /// "Blitz" said alone waits [`JOIN`] for its next words: the detector
    /// ends an utterance at a 0.5 s pause, and a breath after "blitz" split
    /// the command off it. None: it was that "blitz", now waiting.
    fn after_blitz(&mut self, text: String, goto: &str, now: Instant) -> Option<String> {
        let head = goto.split_whitespace().next().unwrap_or_default();
        let words: Vec<&str> = text.split_whitespace().collect();
        if let [one] = words.as_slice()
            && !head.is_empty()
            && blitznir_core::wake::opens(one, head)
        {
            log::info!("wake: {text:?} alone: its words may follow");
            self.blitz = Some(now);
            return None;
        }
        match self.blitz.take() {
            Some(t) if now.duration_since(t) < JOIN && !text.trim().is_empty() => {
                log::info!("wake: {text:?} follows the \"{head}\" before it");
                Some(format!("{head} {text}"))
            }
            _ => Some(text),
        }
    }

    /// Said to us, but nothing came of it: the command log says what was
    /// heard, so a misheard word shows as one.
    fn no_command(&self, text: &str) {
        self.heard(format!("Heard \"{text}\": no command"));
    }
}
