//! The ear hands-free listens with: made anew when `[wake]` changed; its
//! blocks of sound, and the speech model's check of what its spotter heard.

use super::{Driver, Msg};
use crate::wake::{self, Heard};
use blitznir_core::{
    config::Config,
    dictation::Phase,
    wake::{Act, Kind, Listener},
};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// A word this recent means someone is still dictating: the live text
/// grows every tick or two (350 ms each) while words come.
const FRESH: Duration = Duration::from_secs(1);
/// The live text ending in the stop phrase stops it once no word came for
/// this long ("blitz stop the music" goes on).
const SETTLED: Duration = Duration::from_millis(600);

impl Driver {
    /// Listen as `cfg` says: the ear is made anew only when its settings changed.
    pub(super) fn configure(&mut self, cfg: &Config) {
        let want = cfg
            .wake
            .enabled
            .then(|| (cfg.wake.clone(), cfg.dictation.silence_rms));
        if want == self.on {
            return;
        }
        self.ear = None; // closes the old one's microphone
        self.listener = Listener::new(&cfg.wake);
        self.on = want.clone();
        let Some((w, rms)) = want else {
            return log::info!("wake: off");
        };
        // the ear's own channel: forwarded into this thread's
        let (htx, hrx) = mpsc::channel::<Heard>();
        let tx = self.tx.clone();
        let forward = move || {
            for h in hrx {
                if tx.send(Msg::Heard(h)).is_err() {
                    break;
                }
            }
        };
        if let Err(e) = thread::Builder::new()
            .name("wake-forward".into())
            .spawn(forward)
        {
            return log::error!("wake: {e}");
        }
        // the edit instruction's end (edit_end.rs): without it, its pause
        // ends it; off this thread, a stalled download held up hands-free
        if let Some(dir) = self.dir.parent().map(crate::turn::model_dir) {
            let get = move || {
                if let Err(e) = crate::turn::ensure(&dir) {
                    log::warn!("end of turn: {e}");
                }
            };
            if let Err(e) = thread::Builder::new().name("turn-model".into()).spawn(get) {
                log::warn!("end of turn: {e}");
            }
        }
        match wake::ensure_model(&self.dir)
            .and_then(|()| wake::listen(&self.dir, &self.source, &w, rms, htx))
        {
            Ok(ear) => self.ear = Some(ear),
            Err(e) => {
                self.on = None; // the next save tries again
                log::error!("wake: not listening: {e}");
                (self.flash)("Hands-free is off: see blitznir.log");
            }
        }
    }

    /// A 50 ms block of the microphone, loud or not.
    pub(super) fn block(&mut self, loud: bool, now: Instant) -> Option<Act> {
        if loud {
            self.fixing.last_loud = Some(now);
        }
        // while dictating, speech is words arriving: music is loud too
        let dictating = matches!(self.dictator.phase(), Phase::Live | Phase::Batch);
        let words = self.dictator.words_at();
        let speech = match dictating {
            true => words.is_some_and(|t| t.elapsed() < FRESH),
            false => loud,
        };
        // the stop phrase as the transcript has it, once no word follows
        let settled = words.is_some_and(|t| t.elapsed() >= SETTLED);
        if dictating && self.woke {
            self.fix_live();
        }
        let end = dictating && self.woke && settled;
        // a try the model confirmed, or one the text has
        match end && (self.take_tried() || self.said_at_end(now)) {
            true => self.listener.hit(Kind::Stop, now),
            false => {
                if end {
                    self.ask_tried(); // a garbled try, maybe
                }
                self.listener.block(speech, now)
            }
        }
    }

    /// The speech model's second opinion on a wake phrase the
    /// spotter heard (false while a dictation runs: nothing would follow).
    pub(super) fn confirmed(&self, kind: Kind, clip: &[f32]) -> bool {
        let (Some(text), Some((w, _))) = (self.dictator.transcribe(clip, false), &self.on) else {
            return false;
        };
        if blitznir_core::wake::fix_instruction(&text, &w.fix_in_dictation()).is_some() {
            return false; // the fix phrase's utterance does it (fix.rs)
        }
        use blitznir_core::wake::{command_like, command_start, is_command, said, said_accented};
        // the spotter took "Blitz delete" in a fan's noise for "hey blitz": a
        // command is no wake phrase (its utterance does it, wake.rs)
        let cmds = [w.scratch.as_str(), w.send.as_str()];
        let opens = [w.agent.as_str(), w.edit.as_str()];
        // the clip ends where the spotter fired: "Ein Blitzcomputer." of
        // "blitz computer use" (its utterance does it)
        let said_one =
            cmds.iter().chain(&opens).any(|c| is_command(&text, c)) || command_start(&text, &opens);
        let command = (said_one || command_like(&text, &cmds)) && !command_like(&text, &[&w.wake])
            || kind == Kind::Wake && blitznir_core::wake::end_and_more(&text, &w.wake);
        // the spotter took "Blitz, stopp." for the wake phrase; mid-dictation
        // it ends the dictation, never an agent (or its stop command)
        if self.idle() && is_command(&text, &w.stop) {
            self.stop_agent();
        }
        let phrase = w.phrase(kind);
        let yes =
            !command && (said(&text, phrase) || kind == Kind::Wake && said_accented(&text, phrase));
        if !yes {
            log::info!("wake: the spotter heard {kind:?}, the speech model {text:?}");
        }
        yes
    }

    /// A spotter hit the speech model did not confirm: kept, and shown
    /// while the debug log keeps clips.
    pub(super) fn rejected(&self, kind: Kind, clip: &[f32]) {
        let wav = self.debug.clip("rejected", clip);
        self.debug.command(); // a try: the utterances around it stay
        log::debug!(target: blitznir_core::SAID, "spotter: {kind:?} not confirmed ({wav:?})");
        if wav.is_some() {
            self.heard("Spotter heard the wake phrase, the speech model not (saved)".into());
        }
    }

    /// A note of what the ear heard and kept ([`super::Order::Heard`]).
    pub(super) fn heard(&self, note: String) {
        (self.order)(super::Order::Heard(note));
    }
}
