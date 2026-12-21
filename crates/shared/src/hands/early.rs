//! A look at speech still running (the ear's early.rs): the wake phrase at
//! its start starts the dictation now, from that start, not after the
//! spotter's late hit or the utterance's pause.

use super::Driver;
use blitznir_core::{
    SAID,
    dictation::Phase,
    wake::{Act, Kind},
};
use std::{
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

type Feed = Option<Receiver<Vec<f32>>>;

/// The held frames serve an utterance end or a look whole this soon after
/// the first look (0.5 s into speech; a short utterance is ≤ 2.5 s).
const HELD: Duration = Duration::from_secs(4);
/// A spotter hit, or a stale stash, gets their last 0.8 s on, as its own
/// tap would (the ear's BEFORE_HIT); dropped, the hit started nothing.
const BEFORE: usize = blitznir_core::segmenter::SAMPLE_RATE * 4 / 5;

impl Driver {
    /// The running utterance's frames: whole while fresh ([`HELD`]), else
    /// from [`BEFORE`] ago on.
    pub(super) fn take_early(&mut self, now: Instant) -> Option<Receiver<Vec<f32>>> {
        let (at, rx) = self.early.take()?;
        if now.duration_since(at) < HELD {
            return Some(rx);
        }
        from_last(rx, BEFORE)
    }

    /// A spotter hit's frames: its own tap's, or, an early look's tap
    /// holding the ear's one, those from [`BEFORE`] ago on, always: the
    /// phrase may sit mid-speech ("… nochmal reden, hey Blitz, und …" was
    /// typed whole, wake phrase and all, from the speech's start). Only a
    /// wake phrase's (a stop hit would hold them for nothing).
    pub(super) fn hit_feed(&mut self, kind: Kind, feed: Feed) -> Feed {
        match kind {
            Kind::Wake => feed.or_else(|| from_last(self.early.take()?.1, BEFORE)),
            _ => feed,
        }
    }

    /// An utterance's frames: a short one's, or the early look's; a long
    /// one starts nothing.
    pub(super) fn utterance_feed(&mut self, feed: Feed, whole: bool, now: Instant) -> Feed {
        match whole {
            true => feed.or_else(|| self.take_early(now)),
            false => {
                self.early = None;
                feed
            }
        }
    }

    pub(super) fn early(
        &mut self,
        clip: &[f32],
        feed: Option<Receiver<Vec<f32>>>,
        now: Instant,
    ) -> Option<Act> {
        if let Some(f) = feed {
            self.early = Some((now, f)); // this utterance's frames: a hit or its end may start from them
            self.looked_away = false;
        }
        let w = self.on.as_ref()?.0.clone();
        if self.dictator.phase() != Phase::Idle
            || self.fixing.in_box()
            || self.early.is_none()
            || self.looked_away
        {
            return None;
        }
        let text = self.dictator.transcribe(clip, false)?;
        log::debug!(target: SAID, "early look ({:.1} s): {text:?}", clip.len() as f32 / blitznir_core::segmenter::SAMPLE_RATE as f32);
        use blitznir_core::wake::{fix_instruction, hey_first, said_prefix};
        // past the phrase's words and none of it at the start: the later
        // looks, each a decode of a longer clip, would say the same (7 looks
        // of every utterance were most of the CPU while people talked)
        let most = (blitznir_core::wake::alternatives(&w.wake))
            .map(|p| p.split_whitespace().count())
            .max()
            .unwrap_or(0);
        if text.split_whitespace().count() > most + 1 && said_prefix(&text, &w.wake).is_none() {
            self.looked_away = true;
            return None;
        }
        // "hey blitz": its "hey" heard, as the utterance's check wants;
        // "blitz …" alone is a command
        let hey = w.wake.split_whitespace().count() < 2 || hey_first(&text);
        let head = said_prefix(&text, &w.wake).filter(|_| hey)?;
        if fix_instruction(&text, &w.fix_in_dictation()).is_some() {
            return None; // the edit phrase's utterance does it (fix.rs)
        }
        log::info!("wake: wake phrase in {text:?}, said still");
        self.feed = self.take_early(now);
        self.heard = head;
        self.listener.hit(Kind::Wake, now)
    }
}

/// `rx`'s frames from its last `keep` samples held so far on, the rest as
/// they come.
fn from_last(rx: Receiver<Vec<f32>>, keep: usize) -> Feed {
    let held: Vec<f32> = rx.try_iter().flatten().collect();
    let (tx, out) = mpsc::channel();
    let _ = tx.send(held[held.len().saturating_sub(keep)..].to_vec());
    let forward = move || {
        for chunk in rx {
            if tx.send(chunk).is_err() {
                break;
            }
        }
    };
    if let Err(e) = thread::Builder::new()
        .name("early-feed".into())
        .spawn(forward)
    {
        log::warn!("wake: {e}");
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hit late in long speech: the held frames from the speech's start
    /// are cut to the last ones, and the frames after still follow.
    #[test]
    fn stale_frames_start_from_their_last_and_the_rest_follow() {
        let (tx, rx) = mpsc::channel();
        for i in 0..10 {
            tx.send(vec![i as f32; 4]).unwrap();
        }
        let out = from_last(rx, 6).expect("a feed");
        tx.send(vec![99.0]).unwrap();
        drop(tx);
        let got: Vec<f32> = out.iter().flatten().collect();
        assert_eq!(got, [8.0, 8.0, 9.0, 9.0, 9.0, 9.0, 99.0]);
    }
}
