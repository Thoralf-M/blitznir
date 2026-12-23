//! One dictation session, on one thread: audio in, text typed, history kept.
//!
//! Never-lose-text rules: `recording.txt` holds the committed text while the
//! session runs (a crash leaves it for the next start or session to recover);
//! the final text reaches the history BEFORE it is typed (typing is the step
//! that can go wrong); a stuck flush gives up after `flush_timeout` and keeps
//! what it has.

use crate::{
    Result,
    platform::{Platform, Recognizer},
    segmenter::{Out, SegConfig, Segmenter},
    store::Store,
    vocab::Vocab,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

#[derive(Debug, Clone)]
pub struct Opts {
    /// Type while speaking; false = batch, type once at the end.
    pub live: bool,
    pub seg: SegConfig,
    /// Batch with a rewrite prompt: the text is kept, not typed; the
    /// rewrite types its result instead.
    pub hold: bool,
    pub auto_copy: bool,
    /// `[dictation] end_period`: false takes the last sentence's period off.
    pub end_period: bool,
    /// Max time finishing may take after stop before it types what it has.
    pub flush_timeout: Duration,
    /// Live typing at most this often.
    pub type_every: Duration,
    /// Nothing reached the screen for this long: a big correction is allowed.
    pub stale_after: Duration,
    /// `[vocabulary]`: applied to everything typed or kept.
    pub vocab: Vocab,
    /// `[wake] stop` once the spotter heard it end this dictation: said
    /// last, it was typed with the text and is taken off; "" otherwise (a
    /// text that only ends in words like it keeps them: "well done"). True:
    /// a command said at its end, cut even where the final pass wrote it
    /// otherwise.
    pub stop: Arc<Mutex<(String, bool)>>,
    /// `[wake] stop`, for a dictation the wake phrase started: said last
    /// all but exactly, it comes off even when a pause ended it first (the
    /// live text had not caught up with it).
    pub tail: String,
    /// `[wake]`'s fix phrases (fix, edit), for a dictation the wake phrase
    /// started: from where one is said, nothing more is typed; "" for none.
    pub fix: String,
    /// What was said after a fix phrase, set by the final pass (Some("")
    /// for the phrase alone): hands-free asks the fix with it.
    pub aside: Arc<Mutex<Option<String>>>,
    /// All of it is an edit's instruction (the edit phrase said alone
    /// started it): nothing typed, the whole text goes to `aside`.
    pub instruction: bool,
    /// `[wake]`'s commands: one left at the end comes off ([`crate::wake::strip_leftover`]).
    pub commands: Vec<String>,
    /// The command the final pass took off the end, set as it did: the
    /// dictation's end then does it (hands-free reads it).
    pub left: Arc<Mutex<Option<String>>>,
    /// `[wake] wake`, for a dictation the wake phrase started: its end, heard
    /// first, is taken off the text; "" otherwise.
    pub head: String,
    /// The live text as heard (the wake phrase's end off): hands-free reads
    /// the stop phrase from it, which the transcript gets right more often
    /// than its keyword spotter.
    pub text: Arc<Mutex<String>>,
    /// [`Opts::text`] with the newest hypothesis whole (`Out::Guess`).
    pub guess: Arc<Mutex<String>>,
    /// When the live text last gained a word: hands-free ends a dictation
    /// once none came for a while (music never counts as a pause by loudness).
    pub words: Arc<Mutex<Option<Instant>>>,
    /// A command ended it: the text without a missed try of that command
    /// before it, by the model (`tasks::tidy_body`); None: no answer in time,
    /// `wake::drop_tries` decides.
    pub tidy: Option<Tidy>,
}

/// [`Opts::tidy`]: (text, the command's setting) → the text tidied.
#[derive(Clone)]
pub struct Tidy(pub Arc<TidyFn>);

pub type TidyFn = dyn Fn(&str, &str) -> Option<String> + Send + Sync;

impl std::fmt::Debug for Tidy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tidy")
    }
}

/// Where the app is between sessions; the tray shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The model is not ready yet.
    Loading,
    Idle,
    Live,
    Batch,
    /// Stopped; the last decode and the typing are still running.
    Finishing,
}

/// What a dictation hotkey (live or batch) does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Start { live: bool },
    Stop,
    Ignore,
}

/// Either key stops a running recording, whichever mode it is in; nothing
/// starts before the model is loaded or while the last session finishes.
pub fn step(phase: Phase, live: bool) -> Step {
    match phase {
        Phase::Idle => Step::Start { live },
        Phase::Live | Phase::Batch => Step::Stop,
        Phase::Loading | Phase::Finishing => Step::Ignore,
    }
}

impl Opts {
    pub fn new(live: bool, cfg: &crate::config::Config) -> Opts {
        let d = &cfg.dictation;
        Opts {
            live,
            seg: SegConfig {
                live,
                ..SegConfig::from(d)
            },
            hold: !live && d.rewrite_prompt().is_some(),
            auto_copy: d.auto_copy,
            end_period: d.end_period,
            flush_timeout: Duration::from_secs(30),
            type_every: Duration::from_millis(400),
            stale_after: Duration::from_secs(2),
            // valid: Config::parse compiled it already
            vocab: Vocab::new(&cfg.vocabulary).unwrap_or_default(),
            stop: Arc::default(),
            commands: cfg.wake.commands(),
            fix: String::new(),
            aside: Arc::default(),
            instruction: false,
            left: Arc::default(),
            head: String::new(),
            tail: String::new(),
            text: Arc::default(),
            guess: Arc::default(),
            words: Arc::default(),
            tidy: None,
        }
    }
}

/// Run a session until `stop` is set and the audio channel is drained and
/// closed (or `flush_timeout` passed). Returns the final text.
pub fn run(
    audio: &Receiver<Vec<f32>>,
    stop: &AtomicBool,
    rec: &mut dyn Recognizer,
    platform: &dyn Platform,
    store: &Store,
    opts: &Opts,
) -> String {
    // A crash (of the daemon or of `blitznir dictate`) left words here:
    // into the history with them before this session overwrites the file.
    if let Err(e) = store.recover_recording() {
        log::error!("cannot recover recording.txt: {e}");
    }
    let mut s = Session {
        platform,
        store,
        opts,
        seg: Segmenter::new(opts.seg),
        // the field's last character, read once: a word there gets a space first
        typer: Typer::after(
            platform
                .text_before_caret(&platform.focused_app())
                .as_deref(),
        ),
        heard: String::new(),
        typing_live: opts.live,
        words: 0,
    };
    match s
        .listen(audio, stop, rec)
        .and_then(|tail| s.seg.finish(rec, &tail))
    {
        Ok(text) => s.finish(text),
        Err(e) => {
            log::error!("dictation failed: {e}; keeping the text committed so far");
            let kept = opts.vocab.apply(s.seg.committed().trim()).into_owned();
            let kept = match opts.end_period {
                true => kept,
                false => crate::textproc::without_end_period(&kept).to_string(),
            };
            s.keep(&kept);
            kept
        }
    }
}

struct Session<'a> {
    platform: &'a dyn Platform,
    store: &'a Store,
    opts: &'a Opts,
    seg: Segmenter,
    typer: Typer,
    /// The words as heard, before the vocabulary, of what is on screen.
    heard: String,
    /// Live and no typing error yet; after one, the final pass types the rest.
    typing_live: bool,
    /// The most words the live text has had.
    words: usize,
}

impl Session<'_> {
    /// `heard` without the wake phrase's end it may start with, and with
    /// what a take-back phrase takes back.
    fn unhead(&self, heard: &str) -> String {
        match self.opts.head.is_empty() {
            true => heard.to_string(),
            false => crate::wake::strip_head(heard, &self.opts.head),
        }
    }

    /// The live text may still be the wake phrase, half heard or misheard: no more words than it
    /// has, and none of them taken off. "Hey " and "Heblitz." flashed in the field until the next
    /// ticks heard it whole; the final pass types a dictation this short.
    fn maybe_head(&self, heard: &str, unheaded: &str) -> bool {
        let count = |s: &str| s.split_whitespace().count();
        let most = crate::wake::alternatives(&self.opts.head).map(count).max();
        self.typer.typed.is_empty()
            && count(heard) <= most.unwrap_or(0)
            && count(unheaded) == count(heard)
    }

    fn offer(&mut self, raw: &str) {
        let heard = &self.unhead(raw);
        crate::lock(&self.opts.text).clone_from(heard);
        let n = heard.split_whitespace().count();
        if n > self.words {
            self.words = n;
            *crate::lock(&self.opts.words) = Some(Instant::now());
        }
        if self.maybe_head(raw, heard) {
            return;
        }
        let target = self.opts.vocab.apply(heard);
        // the fix phrase and its instruction go to the fix's box, not here
        let typed = match self.before_fix(&target) {
            // the words typed from the phrase on come off at once: live typing
            // never shrinks the text otherwise, and "Blitz" before "edit"
            // stayed on the screen
            Some(kept) => self.typer.cut(self.platform, &kept),
            None => self
                .typer
                .offer(self.platform, &target, Instant::now(), self.opts),
        };
        match typed {
            Ok(true) => self.heard = heard.to_string(),
            Ok(false) => {}
            Err(e) => {
                log::error!("typing failed: {e}; the rest of this session is typed when it ends");
                self.typing_live = false;
                self.heard = self.typer.typed.clone(); // part of a target: as typed will do
            }
        }
    }

    /// Read audio and tick the segmenter until the session ends. Returns the
    /// audio that arrived after stop, for the final decode.
    fn listen(
        &mut self,
        audio: &Receiver<Vec<f32>>,
        stop: &AtomicBool,
        rec: &mut dyn Recognizer,
    ) -> Result<Vec<f32>> {
        let mut deadline: Option<Instant> = None;
        let mut tail = vec![];
        let mut peak = 0.0_f32;
        loop {
            if stop.load(Ordering::Acquire) {
                let d = *deadline.get_or_insert_with(|| Instant::now() + self.opts.flush_timeout);
                if Instant::now() >= d {
                    // a mic that refuses to close keeps the channel open forever
                    log::warn!("flush timed out — finalizing with what we have");
                    break;
                }
            }
            // Drain EVERYTHING pending: a decode can take longer than a block.
            let mut got = match audio.recv_timeout(Duration::from_millis(100)) {
                Ok(chunk) => chunk,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            got.extend(audio.try_iter().flatten());
            peak = got.iter().fold(peak, |m, x| m.max(x.abs()));
            if deadline.is_some() {
                tail.extend(got); // finishing: no more ticks, one final decode
                continue;
            }
            for out in self.seg.push(rec, &got)? {
                match out {
                    Out::Target(t) if self.typing_live => self.offer(&t),
                    Out::Target(_) => {}
                    Out::Guess(g) => crate::lock(&self.opts.guess).clone_from(&self.unhead(&g)),
                    Out::Committed(c) => self.recording(&self.opts.vocab.apply(&c)),
                }
            }
        }
        if peak < 0.0005 {
            log::warn!(
                "the microphone delivered silence — check the Microphone permission and the input device"
            );
        }
        Ok(tail)
    }
}

mod aside;
mod finish;
mod typer;
use typer::Typer;

#[cfg(test)]
mod tests;
