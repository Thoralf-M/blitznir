//! `[wake]`'s ear: a small keyword spotter (k2-fsa's sherpa-onnx, a 3.3 M
//! parameter streaming zipformer trained on GigaSpeech) on a microphone
//! stream of its own, hearing all of it, and Silero's voice activity
//! detector cutting it into utterances (both about 3 % of a core, measured
//! idle); and their download.
//! What a hit means is core's wake.rs.

mod early;

use crate::audio::{self, Source};
use blitznir_core::{
    Error, Result,
    config::{Paths, Wake},
    segmenter::SAMPLE_RATE,
    wake::{self, Kind},
};
use sherpa_onnx::{
    KeywordSpotter, KeywordSpotterConfig, SileroVadModelConfig, VadModelConfig,
    VoiceActivityDetector,
};
use std::{
    collections::VecDeque,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

/// k2-fsa's release, pinned by size and SHA-256.
const URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/kws-models/sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2";
const SIZE: u64 = 17_626_723;
const SHA256: &str = "f170013b4716e41b62b9bfd809687c207cef798ef9bc6534d524e17af9b6561a";
const IN_TAR: &str = "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01/";
/// The int8 graphs (5 MB together) and the token table: all the spotter reads.
const FILES: [&str; 4] = [
    "encoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx",
    "decoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx",
    "joiner-epoch-12-avg-2-chunk-16-left-64.int8.onnx",
    "tokens.txt",
];

/// Silero VAD from the same releases, pinned too: where speech starts and
/// ends. A loudness threshold took steady noise for speech: with a fan's
/// (RMS 0.006 to 0.012, Phonon recordings) "blitz delete" and "blitz send"
/// said alone never ended and were dropped; Silero cut "blitz delete" right
/// in 6 of 6.
const VAD_URL: &str =
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx";
const VAD_SIZE: u64 = 643_854;
const VAD_SHA256: &str = "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6";
const VAD: &str = "silero_vad.onnx";

pub fn model_dir(paths: &Paths) -> PathBuf {
    paths.models().join("kws-gigaspeech-3.3m")
}

pub fn model_present(dir: &Path) -> bool {
    (FILES.iter().chain([&VAD])).all(|f| std::fs::metadata(dir.join(f)).is_ok_and(|m| m.len() > 0))
}

/// `bytes` as `url` promised them.
fn check(url: &str, bytes: &[u8], want: &str) -> Result<()> {
    let sum = ring::digest::digest(&ring::digest::SHA256, bytes);
    let hex: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    match hex == want {
        true => Ok(()),
        false => Err(Error::Stt(format!("{url}: SHA-256 {hex}, expected {want}"))),
    }
}

/// The voice detector's file, downloaded and checked, unless there.
fn ensure_vad(dir: &Path) -> Result<()> {
    let file = dir.join(VAD);
    if std::fs::metadata(&file).is_ok_and(|m| m.len() == VAD_SIZE) {
        return Ok(());
    }
    crate::stt::download(VAD_URL, &file, VAD_SIZE, &mut |_| {})?;
    let checked = check(VAD_URL, &std::fs::read(&file)?, VAD_SHA256);
    if checked.is_err() {
        let _ = std::fs::remove_file(&file);
    }
    checked
}

/// Download the release once, check it, and keep only [`FILES`].
pub fn ensure_model(dir: &Path) -> Result<()> {
    if model_present(dir) {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    ensure_vad(dir)?;
    if FILES.iter().all(|f| dir.join(f).exists()) {
        return Ok(());
    }
    let tarball = dir.join("model.tar.bz2");
    crate::stt::download(URL, &tarball, SIZE, &mut |_| {})?;
    let bytes = std::fs::read(&tarball)?;
    let _ = std::fs::remove_file(&tarball);
    check(URL, &bytes, SHA256)?;
    let mut tar = tar::Archive::new(bzip2::read::BzDecoder::new(&bytes[..]));
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.to_string_lossy().into_owned();
        let Some(name) = path.strip_prefix(IN_TAR).filter(|n| FILES.contains(n)) else {
            continue;
        };
        let mut data = vec![];
        entry.read_to_end(&mut data)?;
        // a write cut short must not pass for the model: .part, then renamed
        let part = dir.join(format!("{name}.part"));
        std::fs::write(&part, &data)?;
        std::fs::rename(&part, dir.join(name))?;
    }
    match model_present(dir) {
        true => Ok(()),
        false => Err(Error::Stt(format!("{URL}: files missing from the release"))),
    }
}

/// What the ear hears.
#[derive(Debug)]
pub enum Heard {
    /// A phrase, the last [`CLIP`] of audio up to it (for the check), and
    /// for a wake phrase every frame from it on (for the dictation it
    /// starts; dropped, the ear stops sending).
    Hit(Kind, Vec<f32>, Option<Receiver<Vec<f32>>>),
    /// 50 ms of audio, loud or not (core's `Listener` reads it where no
    /// dictation's words say whether someone talks), and its samples.
    Block(bool, Vec<f32>),
    /// An utterance between pauses: a short one (a phrase said on its own),
    /// or any while a send phrase could follow; its clip, for the transcript;
    /// for a short one every frame from it on, for the dictation it may
    /// start; and whether it was short, its clip all of it.
    Utterance(Vec<f32>, Option<Receiver<Vec<f32>>>, bool),
    /// Speech still running, its start so far (early.rs); with the first
    /// look, every frame from that start on.
    Early(Vec<f32>, Option<Receiver<Vec<f32>>>),
}

/// What a wake phrase's check hears: the phrase and a breath around it.
pub const CLIP: usize = SAMPLE_RATE * 5 / 2;
/// The dictation a wake phrase starts hears from this long before the
/// spotter fired: it fires up to a second after the phrase ("hey blitz,
/// write a short note" lost "write a"). What it hears of the phrase is
/// taken off (core's `wake::strip_head`).
const BEFORE_HIT: usize = SAMPLE_RATE * 4 / 5;
/// 50 ms: what `[dictation] silence_rms` is measured over.
const FRAME: usize = SAMPLE_RATE / 20;

/// Speech is loud from half `[dictation] silence_rms` up: Phonon through a MacBook's speaker, across
/// a desk, put 25 % of its 50 ms frames over 0.01 and 40 % over 0.005, a
/// quiet room none over 0.0022.
pub(crate) const LOUD: f32 = 0.5;

/// Silero's detector: speech from probability 0.5, an utterance ended by
/// 0.5 s without it (as a pause between phrases), 0.25 s of speech at least
/// (a click or a cough is none), 512-sample windows (its 16 kHz size). Past
/// 20 s of speech it only grows stricter, and keeps a copy of all of it.
fn detector(dir: &Path) -> Result<VoiceActivityDetector> {
    let c = VadModelConfig {
        silero_vad: SileroVadModelConfig {
            model: Some(dir.join(VAD).to_string_lossy().into_owned()),
            threshold: 0.5,
            min_silence_duration: 0.5,
            min_speech_duration: 0.25,
            window_size: 512,
            max_speech_duration: 20.0,
        },
        sample_rate: SAMPLE_RATE as i32,
        num_threads: 1,
        ..Default::default()
    };
    VoiceActivityDetector::create(&c, 30.0)
        .ok_or_else(|| Error::Stt("the voice activity detector did not load".into()))
}

/// An utterance this short (2.5 s) may be a wake phrase said on its own:
/// the speech model hears it (the spotter missed a speaker's clear "hey
/// blitz" five times in a row; the model wrote it right four times).
const SHORT: usize = CLIP / FRAME;
/// Frames an utterance's clip starts before the speech the detector found
/// (1 s), never before the last one's end: from 0.3 s before, a clean
/// "blitz delete" came out "Let's delete."; from 0.6 s, "Blitz pause." and
/// "Blitz volume ab." still came out "Let's pause." and "Volume up." on a
/// noisy webcam mic, the same clips whole right.
const LEAD: usize = 20;
/// The audio kept: the longest utterance, its lead and the pause that
/// ended it (a long one may start with the edit phrase, its instruction
/// after it).
const KEPT: usize = TALK_MAX * FRAME + LEAD * FRAME + SAMPLE_RATE;
/// What an utterance's clip keeps after its speech: the detector's own
/// pause (0.5 s) that ended it.
const TAIL: usize = SAMPLE_RATE / 2;
/// Speech this long without a pause (TV, a call) starts the detector over.
const TALK_MAX: usize = 20 * SAMPLE_RATE / FRAME;

pub(crate) fn rms(frame: &[f32]) -> f32 {
    (frame.iter().map(|x| x * x).sum::<f32>() / frame.len().max(1) as f32).sqrt()
}

/// The ear's loop: 50 ms frames, each reported loud or not, all of them
/// to the spotter. Fed only while loud (a gate to save CPU it hardly
/// needs: real time × 0.008), a speaker's normal "hey blitz" came through
/// in pieces and was heard only said very clearly.
fn hear(
    (kws, vad): (&KeywordSpotter, &VoiceActivityDetector),
    rx: Receiver<Vec<f32>>,
    silence_rms: f32,
    heard: &Sender<Heard>,
) {
    let stream = kws.create_stream();
    let rate = SAMPLE_RATE as i32;
    let mut pending = Vec::new();
    let mut recent = VecDeque::with_capacity(KEPT + FRAME);
    // a wake phrase's frames on to the dictation it starts
    let mut tap = None::<Sender<Vec<f32>>>;
    let mut fed = 0usize; // samples given to the detector
    // where its segments' clock starts: a reset starts it over at 0, and
    // clips cut by the old one came out empty from then on ("Invalid input
    // shape {0,128}" for every utterance after a long dictation)
    let mut base = 0usize;
    let mut talking = 0usize; // frames of speech without a pause
    // the last utterance's clip end: the next one's lead never reaches back
    // into its words ("…word. Blitz pause." is no command)
    let mut last_end = 0usize;
    let mut peek = early::Peek::default();
    for block in rx {
        pending.extend(block);
        while pending.len() >= FRAME {
            let frame: Vec<f32> = pending.drain(..FRAME).collect();
            if tap.as_ref().is_some_and(|t| t.send(frame.clone()).is_err()) {
                tap = None; // that dictation ended, or never started
            }
            recent.extend(frame.iter().copied());
            recent.drain(..recent.len().saturating_sub(KEPT));
            let loud = rms(&frame) >= silence_rms * LOUD;
            if heard.send(Heard::Block(loud, frame.clone())).is_err() {
                return;
            }
            vad.accept_waveform(&frame);
            fed += frame.len();
            talking = if vad.detected() { talking + 1 } else { 0 };
            if talking > TALK_MAX {
                vad.reset(); // nothing said alone in it
                base = fed;
                talking = 0;
                // a dictation may run on the look's tap: never dropped here
                peek.end();
            }
            if let Some(look) = peek.frame(talking, fed, &recent, &mut tap)
                && heard.send(look).is_err()
            {
                return;
            }
            while let Some(seg) = vad.front() {
                vad.pop();
                peek.end(); // a look's tap: hands holds it for this one
                let speech = usize::try_from(seg.n()).unwrap_or(0);
                let short = speech <= SHORT * FRAME;
                // a long one goes out too: hands checks its start for the
                // edit phrase, and drops it unless armed
                // from a little before its speech to its end and the pause after
                // it, never to now: with music on, a segment came out late and
                // its clip ran on over the next ones, so each said the speech
                // before it again ("Blitz delete. Blitz edit." over and over)
                let start = base + usize::try_from(seg.start()).unwrap_or(0);
                let end = (start + speech + TAIL).min(fed);
                let from = start
                    .saturating_sub(LEAD * FRAME)
                    .max(fed.saturating_sub(recent.len()))
                    .max(last_end.min(start));
                last_end = end;
                let at = |s: usize| recent.len() - (fed - s); // a sample's place in `recent`
                let clip: Vec<f32> = recent.range(at(from)..at(end.max(from))).copied().collect();
                // the dictation it may start hears it too: "hey blitz, write a
                // note" in one breath lost "write a note" (the phrase comes off
                // the text: core's `wake::strip_head`)
                let feed = (short && tap.is_none()).then(|| {
                    let (tx, rx) = mpsc::channel();
                    // all of it to now: the frames from now on follow it
                    let _ = tx.send(recent.range(at(from)..).copied().collect());
                    tap = Some(tx);
                    rx
                });
                let _ = heard.send(Heard::Utterance(clip, feed, short));
            }
            stream.accept_waveform(rate, &frame);
            spot(kws, &stream, &recent, &mut tap, heard);
        }
    }
}

/// The spotter's hits in what `stream` has heard so far.
fn spot(
    kws: &KeywordSpotter,
    stream: &sherpa_onnx::OnlineStream,
    recent: &VecDeque<f32>,
    tap: &mut Option<Sender<Vec<f32>>>,
    heard: &Sender<Heard>,
) {
    while kws.is_ready(stream) {
        kws.decode(stream);
        let Some(kind) = kws.get_result(stream).and_then(|h| Kind::of(&h.keyword)) else {
            continue;
        };
        log::info!("wake: heard {kind:?}");
        // the check hears the last CLIP, as it was measured with
        let clip = (recent.range(recent.len().saturating_sub(CLIP)..))
            .copied()
            .collect();
        // one at a time: a new one would cut the running dictation's (an
        // early look's tap: hands starts from that one's frames)
        let feed = (kind == Kind::Wake && tap.is_none()).then(|| {
            let (tx, rx) = mpsc::channel();
            let before = recent.len().saturating_sub(BEFORE_HIT);
            let _ = tx.send(recent.range(before..).copied().collect());
            *tap = Some(tx);
            rx
        });
        let _ = heard.send(Heard::Hit(kind, clip, feed));
        kws.reset(stream);
    }
}

/// A running ear; dropping it closes its microphone.
pub struct Ear {
    stop: Arc<AtomicBool>,
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn spotter(dir: &Path, w: &Wake) -> Result<KeywordSpotter> {
    let file = |f: &str| Some(dir.join(f).to_string_lossy().into_owned());
    let mut c = KeywordSpotterConfig::default();
    c.model_config.transducer.encoder = file(FILES[0]);
    c.model_config.transducer.decoder = file(FILES[1]);
    c.model_config.transducer.joiner = file(FILES[2]);
    c.model_config.tokens = file(FILES[3]);
    c.model_config.num_threads = 1;
    c.keywords_buf = Some(wake::keywords(w).map_err(Error::Config)?);
    KeywordSpotter::create(&c).ok_or_else(|| Error::Stt("the keyword spotter did not load".into()))
}

/// Listen for `w`'s phrases with the model in `dir`; what is heard goes
/// to `heard`. Fails when the model or the microphone does not open.
pub fn listen(
    dir: &Path,
    source: &Source,
    w: &Wake,
    silence_rms: f32,
    heard: Sender<Heard>,
) -> Result<Ear> {
    let stop = Arc::new(AtomicBool::new(false));
    let (ready_tx, ready) = mpsc::sync_channel::<Result<()>>(1);
    let phrase = w.wake.clone();
    let (dir, w, flag, source) = (dir.to_path_buf(), w.clone(), stop.clone(), source.clone());
    let run = move || {
        // made on this thread: the spotter's handle is not shared
        let kws = match spotter(&dir, &w) {
            Ok(k) => k,
            Err(e) => return drop(ready_tx.send(Err(e))),
        };
        let vad = match detector(&dir) {
            Ok(v) => v,
            Err(e) => return drop(ready_tx.send(Err(e))),
        };
        let (tx, rx) = mpsc::channel();
        let recorder = match audio::start(&source, tx, flag.clone()) {
            Ok(r) => r,
            Err(e) => return drop(ready_tx.send(Err(e))),
        };
        let _ = ready_tx.send(Ok(()));
        hear((&kws, &vad), rx, silence_rms, &heard);
        flag.store(true, Ordering::Release);
        drop(recorder.finish(Duration::from_secs(2)));
    };
    thread::Builder::new().name("wake".into()).spawn(run)?;
    ready
        .recv()
        .map_err(|_| Error::Stt("the listener thread ended".into()))??;
    log::info!("wake: listening for {phrase:?}");
    Ok(Ear { stop })
}
