//! Streaming speech-to-text on a model without a streaming API.
//!
//! How it works: audio arrives in 50 ms blocks. Every tick (≥ 0.35 s of new
//! audio, so a slow decode throttles itself) the whole current *segment* is
//! re-decoded, and the text two consecutive decodes agree on, cut at a word
//! boundary, is what live mode may type. A segment ends at a speech pause
//! (≥ 0.5 s of silence, once it is ≥ 3 s long) or at the hard cap
//! (`segment_max_s`). Its text is then *committed* — never touched again —
//! and the last 2 s of audio are re-fed to the next segment, so words at the
//! boundary are heard with context on both sides. Words of that re-fed
//! overlap duplicate committed text and are skipped by their end time (up to
//! the cut); `smart_join` still drops textual repeats at the seam.
//!
//! A pause cut fires 0.5 s into the pause, too early to know whether the
//! model's "." is a sentence end or a hesitation: the dot is held back and
//! restored if the pause lasted ≥ 1.2 s, or else if the next segment's first
//! decode, hearing the boundary with words on both sides, writes it.
//!
//! A tick that ends no segment decodes with `Recognizer::preview`, one that commits (and the
//! last decode) with `transcribe`: a slow, accurate model writes only what is kept.
//!
//! A segment without a voiced 50 ms frame since the last pause cut is never decoded: the int8
//! model invents "Thank you." on silence, and a pause cut's re-fed overlap is already committed
//! (in a long pause the segment regrows to 3 s and cut again, decoding it once more).

use crate::{
    Result,
    config::Dictation,
    platform::{Recognizer, Token},
    textproc::{smart_join, stable_prefix},
};

pub const SAMPLE_RATE: usize = 16_000;
/// RMS frame; also the capture block size.
const FRAME: usize = SAMPLE_RATE / 20;
const FRAME_MS: u32 = 50;
/// New audio per tick.
const TICK: usize = SAMPLE_RATE * 35 / 100;
/// Pause length that ends a segment.
const SEGMENT_SILENCE_MS: u32 = 500;
/// Don't end segments faster than this.
const SEGMENT_MIN: usize = 3 * SAMPLE_RATE;
/// Audio re-fed to the next segment so boundary words get context on both sides.
const SEGMENT_OVERLAP: usize = 2 * SAMPLE_RATE;
/// At a cap cut, audio before the last committed word's end re-fed with the
/// next segment: its first word heard with what came before it.
const CAP_CONTEXT: usize = SAMPLE_RATE;
/// A trailing "." after a shorter pause than this is hesitation, not a sentence end.
const SENTENCE_PAUSE_MS: u32 = 1200;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegConfig {
    /// Below this RMS a 50 ms frame is silence.
    pub silence_rms: f32,
    /// Hard cap on one segment, seconds.
    pub max_s: f32,
    /// Every tick decodes, for text while speaking; false (batch): only a tick that ends a
    /// segment does. The committed text is the same: a cut commits that tick's decode. 15
    /// dictations (183 s) through `blitznir transcribe`: Parakeet 93.8 s ticking, 8.7 s in one
    /// decode each, since a 15 s segment was decoded ~40 times.
    pub live: bool,
}

impl From<&Dictation> for SegConfig {
    fn from(d: &Dictation) -> Self {
        SegConfig {
            silence_rms: d.silence_rms,
            max_s: d.segment_max_s,
            live: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// What live mode may have on screen now: committed text + the stable prefix.
    Target(String),
    /// Committed text + the whole newest hypothesis, its last word not yet
    /// confirmed: for what reacts to words, not types them (the edit box).
    Guess(String),
    /// A segment was committed; everything committed so far (for recording.txt).
    Committed(String),
}

/// Tokens merged into words: a token without a leading space continues the
/// previous word. A word ends where its last token (punctuation included) ends.
struct Word {
    text: String,
    end_s: f32,
}

fn words(tokens: Vec<Token>) -> Vec<Word> {
    let mut out: Vec<Word> = vec![];
    for t in tokens {
        match out.last_mut() {
            Some(w) if !t.text.starts_with(' ') => {
                w.text.push_str(&t.text);
                w.end_s = t.end_s;
            }
            _ => out.push(Word {
                text: t.text,
                end_s: t.end_s,
            }),
        }
    }
    out
}

fn secs(samples: usize) -> f32 {
    samples as f32 / SAMPLE_RATE as f32
}

fn rms(frame: &[f32]) -> f32 {
    (frame.iter().map(|x| x * x).sum::<f32>() / frame.len().max(1) as f32).sqrt()
}

pub struct Segmenter {
    cfg: SegConfig,
    /// Audio since the last tick.
    pending: Vec<f32>,
    /// Samples not yet in a whole RMS frame.
    frame: Vec<f32>,
    /// The current segment, starting with the re-fed overlap.
    seg: Vec<f32>,
    /// Words ending at or before this (seconds into `seg`) are the re-fed
    /// overlap, already committed: the cut. A cap cut keeps its last 2 s
    /// uncommitted, so there it is 0. A pause cut fires 0.5 s into silence, so
    /// no new word ends before it; a 0.4 s margin before it let re-heard words
    /// through, written anew and doubled ("at 5 30 5.30"). Lost instead: a soft
    /// word the cut's decode missed and the next one hears, ending in those
    /// 0.4 s — rare, and the duplicates were not.
    skip_s: f32,
    silence_ms: u32,
    /// A voiced frame came since the last pause cut: there is something to decode.
    spoke: bool,
    /// A sentence dot stripped at a pause cut, fate undecided.
    pending_dot: bool,
    /// Speech resumed after a shorter pause: the next decode decides the dot.
    recheck_dot: bool,
    committed: String,
    prev_hyp: String,
    /// The last decode of `seg`.
    words: Vec<Word>,
}

impl Segmenter {
    pub fn new(cfg: SegConfig) -> Self {
        Segmenter {
            cfg,
            pending: vec![],
            frame: vec![],
            seg: vec![],
            skip_s: 0.0,
            silence_ms: 0,
            spoke: false,
            pending_dot: false,
            recheck_dot: false,
            committed: String::new(),
            prev_hyp: String::new(),
            words: vec![],
        }
    }

    /// Text finalized by earlier segments.
    pub fn committed(&self) -> &str {
        &self.committed
    }

    /// Feed audio; decodes once enough new audio for a tick has arrived.
    pub fn push(&mut self, rec: &mut dyn Recognizer, audio: &[f32]) -> Result<Vec<Out>> {
        self.pending.extend_from_slice(audio);
        if self.pending.len() < TICK {
            return Ok(vec![]);
        }
        let chunk = std::mem::take(&mut self.pending);
        self.absorb(&chunk);
        if !self.cfg.live && !self.cut_due() {
            return Ok(vec![]);
        }
        self.decode(rec, !self.cut_due())?;
        let hyp = self.text(self.skip_s, f32::INFINITY);
        let target = smart_join(&self.committed, &stable_prefix(&self.prev_hyp, &hyp));
        let guess = smart_join(&self.committed, &hyp);
        self.prev_hyp = hyp;
        let mut out = vec![Out::Guess(guess), Out::Target(target)];
        out.extend(self.cut().map(Out::Committed));
        Ok(out)
    }

    /// The recording ended: take `tail` (audio after the last push), decode
    /// the last segment once, and return the whole text.
    pub fn finish(&mut self, rec: &mut dyn Recognizer, tail: &[f32]) -> Result<String> {
        let mut rest = std::mem::take(&mut self.pending);
        rest.extend_from_slice(tail);
        self.absorb(&rest);
        self.decode(rec, false)?;
        let last = self.text(self.skip_s, f32::INFINITY);
        let joined = smart_join(&self.committed, &last);
        // nothing new after the pause (at most a re-heard "done." the join
        // dropped as overlap): the recording ended on that sentence
        let words = |s: &str| s.split_whitespace().count();
        if self.pending_dot && words(&joined) == words(&self.committed) {
            self.pending_dot = false;
            return Ok(format!("{}.", joined.trim_end()).trim().to_string());
        }
        Ok(joined.trim().to_string())
    }

    /// Append audio to the segment; track trailing silence per 50 ms frame.
    fn absorb(&mut self, audio: &[f32]) {
        self.seg.extend_from_slice(audio);
        self.frame.extend_from_slice(audio);
        let (frames, _) = self.frame.as_chunks::<FRAME>();
        let loud: Vec<bool> = frames
            .iter()
            .map(|f| rms(f) >= self.cfg.silence_rms)
            .collect();
        self.frame.drain(..loud.len() * FRAME);
        for loud in loud {
            if !loud {
                self.silence_ms += FRAME_MS;
                continue;
            }
            // speech resumed: a long pause was a sentence end after all
            if self.pending_dot && self.silence_ms >= SENTENCE_PAUSE_MS {
                self.committed = format!("{}. ", self.committed.trim_end());
            } else if self.pending_dot {
                self.recheck_dot = true;
            }
            self.pending_dot = false;
            self.silence_ms = 0;
            self.spoke = true;
        }
    }

    fn decode(&mut self, rec: &mut dyn Recognizer, preview: bool) -> Result<()> {
        self.words = if self.spoke {
            let at = std::time::Instant::now();
            let heard = match preview {
                // a live preview is redone next tick: a failed one keeps the last words
                true => match rec.preview(&self.seg) {
                    Ok(heard) => heard,
                    Err(crate::Error::Cancelled) => return Ok(()), // the recording stopped
                    Err(e) => {
                        log::warn!("preview failed, the last text kept: {e}");
                        return Ok(());
                    }
                },
                false => match rec.transcribe(&self.seg) {
                    Ok(heard) => heard,
                    // this segment's live words, less the last tick's, beat losing them all
                    Err(e) if !self.words.is_empty() => {
                        log::warn!("the kept decode failed, the live text kept: {e}");
                        return Ok(());
                    }
                    Err(e) => return Err(e),
                },
            };
            let secs = self.seg.len() as f32 / SAMPLE_RATE as f32;
            log::debug!(target: crate::SAID, "decode: {secs:.1} s in {} ms", at.elapsed().as_millis());
            words(heard)
        } else {
            vec![]
        };
        if self.recheck_dot {
            self.recheck();
        }
        Ok(())
    }

    /// The dot held back at a shorter pause, once a decode has words past
    /// the cut: the re-fed boundary word, now heard with what follows, keeps
    /// it as a whole-file decode would. Through a speaker "…a bottle of milk.
    /// Then call…" lost its dot (and "Then" its capital) at a sub-1.2 s pause;
    /// the re-heard "milk." ended 0.16 s before the cut.
    fn recheck(&mut self) {
        if !self.words.iter().any(|w| w.end_s > self.skip_s) {
            return;
        }
        self.recheck_dot = false;
        let edge = self.words.iter().rfind(|w| w.end_s <= self.skip_s);
        let dot = |t: &str| t.ends_with('.') && !t.ends_with("..");
        if edge.is_some_and(|w| dot(w.text.trim())) {
            self.committed = format!("{}. ", self.committed.trim_end());
        }
    }

    /// Words of the last decode ending in `(after, upto]` seconds.
    fn text(&self, after: f32, upto: f32) -> String {
        let text: String = self
            .words
            .iter()
            .filter(|w| w.end_s > after && w.end_s <= upto)
            .map(|w| w.text.as_str())
            .collect();
        text.trim().to_string()
    }

    /// A pause long enough, in a segment long enough, ends it.
    fn paused(&self) -> bool {
        self.silence_ms >= SEGMENT_SILENCE_MS && self.seg.len() >= SEGMENT_MIN
    }

    /// This tick ends the segment: a pause or the cap.
    fn cut_due(&self) -> bool {
        self.paused() || secs(self.seg.len()) >= self.cfg.max_s
    }

    /// End the segment at a pause or the cap: commit its text and restart
    /// from the overlap. Returns the committed text when it changed.
    fn cut(&mut self) -> Option<String> {
        if !self.cut_due() {
            return None;
        }
        let len = self.seg.len();
        let pause = self.paused();
        // At a pause every word is finished: commit them all. At the cap
        // (mid-speech) hold back the overlap for the next segment to re-hear.
        let cut = if pause {
            len
        } else {
            len.saturating_sub(SEGMENT_OVERLAP)
        };
        let upto = if pause { f32::INFINITY } else { secs(cut) };
        // the same lenient lower bound as the live text: anything that could
        // have been typed MUST be committed, or the final pass would delete it
        let mut text = self.text(self.skip_s, upto);
        if pause && text.ends_with('.') && !text.ends_with("..") {
            text.pop();
            text.truncate(text.trim_end().len());
            // a dot heard before any word ends no sentence
            self.pending_dot = !text.is_empty() || !self.committed.trim().is_empty();
        }
        let changed = !text.is_empty();
        if changed {
            self.committed = smart_join(&self.committed, &text) + " ";
        }
        // at the cap the next segment starts at the last committed word's end
        // (less CAP_CONTEXT, skipped by time): from the cut itself, a word
        // spoken across it was heard only in part, and the model dropped the
        // fragment ("…auch anschauen, blitz send" typed "anschauen", then
        // lost it); a pause cut has no word across it
        let boundary = match pause {
            true => cut,
            false => (self.words.iter())
                .map(|w| w.end_s)
                .filter(|&e| e > self.skip_s && e <= upto)
                .reduce(f32::max)
                .map_or(cut, |e| ((e * SAMPLE_RATE as f32) as usize).min(cut)),
        };
        // never from more than 2 s before the cut (a word across it started
        // later): with music and no new words, the last word's end stays put,
        // and the segment would outgrow the cap, each tick decoding all of it
        let seed_start = match pause {
            true => len - len.min(SEGMENT_OVERLAP),
            false => {
                (boundary.saturating_sub(CAP_CONTEXT)).max(cut.saturating_sub(2 * CAP_CONTEXT))
            }
        };
        log::debug!(
            target: crate::SAID,
            "segment cut ({}) at {:.2} s: committed {text:?}, next from {:.2} s",
            if pause { "pause" } else { "cap" },
            secs(cut),
            secs(seed_start)
        );
        self.seg.drain(..seed_start);
        self.skip_s = (secs(boundary) - secs(seed_start)).max(0.0);
        self.prev_hyp.clear();
        self.words.clear();
        self.recheck_dot = false; // the re-fed boundary is another one now
        self.spoke &= !pause; // a cap cut re-feeds words not yet committed
        changed.then(|| self.committed.clone())
    }
}

#[cfg(test)]
mod tests;
