//! The wake phrase heard by the speech model while it is still being said:
//! while speech runs and no dictation listens, its start so far goes out
//! every [`EVERY`] frames, up to [`CLIP`] of speech. The spotter fired up to
//! a second after the phrase, so "hey blitz" showed only after the next
//! words, and missed a quarter of them (25 of a day's 86 starts came from
//! the pause after the utterance instead, seconds later). A 1 s clip
//! decodes in ~50 ms.

use super::{CLIP, FRAME, Heard};
use blitznir_core::segmenter::SAMPLE_RATE;
use std::{
    collections::VecDeque,
    sync::mpsc::{self, Sender},
};

/// 300 ms between looks.
const EVERY: usize = 6;
/// "hey blitz" takes ~0.5 s to say: no look before.
const FROM: usize = SAMPLE_RATE / 2;
/// The detector says speech ~0.25 s after it began (its shortest speech):
/// the clip starts this long before it said so, as a spotter hit's feed does.
const LEAD: usize = SAMPLE_RATE * 4 / 5;

#[derive(Default)]
pub(super) struct Peek {
    /// The sample the detector first said speech at, this utterance.
    onset: usize,
    /// The tap is this utterance's look, not a running dictation's: a later
    /// look sends no new one, and a spotter hit or the utterance's end use
    /// it (hands holds its other end).
    early: bool,
}

impl Peek {
    /// A frame heard: `talking` frames of speech so far, `fed` samples in
    /// all, the last of them in `recent`. The look to send, if one is due.
    pub(super) fn frame(
        &mut self,
        talking: usize,
        fed: usize,
        recent: &VecDeque<f32>,
        tap: &mut Option<Sender<Vec<f32>>>,
    ) -> Option<Heard> {
        if talking == 1 {
            self.onset = fed.saturating_sub(FRAME);
        }
        let spoken = talking * FRAME;
        if !(FROM..=CLIP).contains(&spoken) || !talking.is_multiple_of(EVERY) {
            return None;
        }
        let ours = self.early && tap.is_some();
        if tap.is_some() && !ours {
            return None; // a dictation listens
        }
        let from = (self.onset.saturating_sub(LEAD)).max(fed.saturating_sub(recent.len()));
        let clip: Vec<f32> = recent
            .range(recent.len() - (fed - from)..)
            .copied()
            .collect();
        // its frames from the speech's start on, once: a dictation the
        // phrase starts hears all of it, and the frames after follow
        let feed = (!ours).then(|| {
            let (tx, rx) = mpsc::channel();
            let _ = tx.send(clip.clone());
            *tap = Some(tx);
            self.early = true;
            rx
        });
        Some(Heard::Early(clip, feed))
    }

    /// The utterance ended: whether the tap was its look's (now an
    /// ordinary one: hands starts from it, or drops it and the ear the tap).
    pub(super) fn end(&mut self) -> bool {
        std::mem::take(&mut self.early)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3 s of speech: a look every 300 ms from 0.5 s to 2.5 s, the first
    /// with the frames from its start; none while a dictation's tap listens.
    #[test]
    fn looks_every_300_ms_and_feeds_once() {
        let (mut peek, mut tap) = (Peek::default(), None);
        let mut recent = VecDeque::new();
        let mut looks = Vec::new();
        for talking in 1..=60 {
            recent.extend(std::iter::repeat_n(0.0, FRAME));
            let fed = recent.len();
            if let Some(Heard::Early(clip, feed)) = peek.frame(talking, fed, &recent, &mut tap) {
                looks.push((talking, clip.len(), feed.is_some()));
            }
        }
        let at: Vec<usize> = looks.iter().map(|l| l.0).collect();
        assert_eq!(at, [12, 18, 24, 30, 36, 42, 48]);
        assert!(looks[0].2 && looks[1..].iter().all(|l| !l.2), "{looks:?}");
        assert_eq!(looks[0].1, 12 * FRAME, "from the speech's start");
        assert!(peek.end(), "the tap was the look's");
        let mut peek = Peek::default();
        let (busy, _rx) = mpsc::channel();
        let mut tap = Some(busy);
        assert!(peek.frame(12, recent.len(), &recent, &mut tap).is_none());
    }
}
