//! The speech models behind core's `Recognizer` and their download: Cohere Transcribe 2
//! (stt/cohere.rs, the default) and Parakeet Ultra (moondream's post-train of Parakeet TDT 0.6B
//! v3; ONNX, CPU).

mod align;
mod cohere;
mod mel;

use blitznir_core::{
    Error, Result,
    config::{Paths, SttModel},
    platform::{Recognizer, Token},
    segmenter::SAMPLE_RATE,
};
use parakeet_rs::{ExecutionConfig, ParakeetTDT, TimestampMode, Transcriber};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

// istupakov's v3 graphs with Ultra's weights: same files, tensor names and IO as the v3 export.
// Better German (FLEURS 4.13 → 3.61 % WER), English and noise than v3, by moondream's card.
const PARAKEET: &str =
    "Masterx/parakeet-tdt-0.6b-ultra-onnx/resolve/99b09f030a5a6efeaa13cf2cf54592100ce2c3f1";
// Cohere Transcribe 2: rjwittams' 4-bit export (MatMulNBits) with its CTC head (align.onnx), for
// word times. LucaR84's int8 one (per-tensor dynamic activations) is right only with KleidiAI's
// per-row kernels, which the app's static ORT (sherpa-onnx's archive, linked in place of
// ort-sys's) does not take for it: 15 dictations (183 s), words off Cohere's own 2.0
// transcripts 31/170 here (Parakeet 33), 3/170 for this one.
const RJW: &str =
    "rjwittams/cohere-transcribe-2-onnx-q4/resolve/b9c7d3f8e0432961622014271c96cad6b58dce82";
// the 4-bit repo ships no tokenizer; the same Cohere tokenizer from LucaR84's
const LUCA: &str =
    "LucaR84/cohere-transcribe-2.0-onnx/resolve/d62971190129b80701235f3e2e2ac7015e8ca635";

/// (repo path at a revision, file, byte size as the HF API lists it). One Parakeet variant per
/// directory: its loader silently prefers fp32 when both are present.
fn files(m: SttModel) -> &'static [(&'static str, &'static str, u64)] {
    match m {
        SttModel::Cohere => &[
            #[cfg(target_os = "macos")]
            (RJW, cohere::ENCODER, 1_592_185),
            #[cfg(target_os = "macos")]
            (RJW, "encoder-fp16.onnx.data", 1_154_341_376),
            #[cfg(not(target_os = "macos"))]
            (RJW, cohere::ENCODER, 1_880_180),
            #[cfg(not(target_os = "macos"))]
            (RJW, "encoder.onnx.data", 1_282_897_920),
            (RJW, "decoder.onnx", 70_715),
            (RJW, "decoder.onnx.data", 88_444_928),
            (LUCA, "tokenizer.json", 1_816_684),
            (RJW, "align.onnx", 15_485),
            (RJW, "align.onnx.data", 19_420_168),
        ],
        SttModel::Fp32 => &[
            (PARAKEET, "encoder-model.onnx", 41_770_866),
            (PARAKEET, "encoder-model.onnx.data", 2_435_420_160),
            (PARAKEET, "decoder_joint-model.onnx", 72_520_893),
            (PARAKEET, "vocab.txt", 93_939),
        ],
        SttModel::Int8 => &[
            (PARAKEET, "encoder-model.int8.onnx", 652_183_214),
            (PARAKEET, "decoder_joint-model.int8.onnx", 18_202_004),
            (PARAKEET, "vocab.txt", 93_939),
        ],
    }
}

/// Its own directory: the Parakeet fp32 files have the v3 files' exact sizes, and presence is
/// checked by size.
pub fn model_dir(paths: &Paths, m: SttModel) -> PathBuf {
    match m {
        SttModel::Cohere => paths.models().join("cohere-transcribe-2"),
        _ => paths.models().join("parakeet-ultra").join(m.as_str()),
    }
}

/// Cohere writes its own live text where its encoder runs on the GPU (macOS): 20 dictations' live ticks
/// (280 s) took it 0.09 s at 0-3 s of audio, 0.31 s at 12-15 s, Parakeet int8 on the CPU 0.14 and
/// 0.88 s with three times the CPU time; 1.7 % of its live words were not in the final text, 4.2 %
/// of Parakeet's. On the CPU Cohere takes 0.93 s per 10 s, too slow for a 0.35 s tick.
const SOLO: bool = cfg!(target_os = "macos");

/// The models `m` runs on.
fn parts(m: SttModel) -> &'static [SttModel] {
    match m {
        SttModel::Cohere if SOLO => &[SttModel::Cohere],
        SttModel::Cohere => &[SttModel::Cohere, SttModel::Int8],
        SttModel::Fp32 => &[SttModel::Fp32],
        SttModel::Int8 => &[SttModel::Int8],
    }
}

/// The files `m` needs that are missing or have the wrong size: (directory, repo, file, size).
fn missing(paths: &Paths, m: SttModel) -> Vec<(PathBuf, &'static str, &'static str, u64)> {
    let mut out = vec![];
    for &part in parts(m) {
        let dir = model_dir(paths, part);
        for &(repo, name, size) in files(part) {
            if !std::fs::metadata(dir.join(name)).is_ok_and(|md| md.len() == size) {
                out.push((dir.clone(), repo, name, size));
            }
        }
    }
    out
}

pub fn model_present(paths: &Paths, m: SttModel) -> bool {
    missing(paths, m).is_empty()
}

/// Download every file that is missing or has the wrong size; `progress`
/// hears the percentage of the whole download each time it grows.
pub fn ensure_model(paths: &Paths, m: SttModel, progress: &mut dyn FnMut(u64)) -> Result<()> {
    let todo = missing(paths, m);
    let total = todo.iter().map(|(.., size)| size).sum::<u64>().max(1);
    let (mut done, mut shown) = (0, 0);
    for (dir, repo, name, size) in todo {
        std::fs::create_dir_all(&dir)?;
        let url = format!("https://huggingface.co/{repo}/{name}");
        download(&url, &dir.join(name), size, &mut |n| {
            done += n;
            if done * 100 / total > shown {
                shown = done * 100 / total;
                progress(shown);
            }
        })?;
    }
    Ok(())
}

/// To `dest.part`, then renamed once the size is right: a
/// broken download never looks like a model. `got_bytes` hears every block's byte count.
pub(crate) fn download(
    url: &str,
    dest: &Path,
    size: u64,
    got_bytes: &mut dyn FnMut(u64),
) -> Result<()> {
    log::info!("downloading {url} ({} MB)", size / 1_000_000);
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        .timeout(None::<Duration>)
        .build()?;
    let mut resp = client.get(url).send()?.error_for_status()?;
    let mut file = std::fs::File::create(&part)?;
    let (mut buf, mut got) = (vec![0; 1 << 20], 0_u64);
    loop {
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        got += n as u64;
        got_bytes(n as u64);
    }
    file.sync_all()?;
    if got != size {
        let _ = std::fs::remove_file(&part);
        return Err(Error::Stt(format!(
            "{url}: got {got} bytes, expected {size}"
        )));
    }
    Ok(std::fs::rename(&part, dest)?)
}

fn stt_error(e: parakeet_rs::Error) -> Error {
    Error::Stt(e.to_string())
}

/// `m` (downloaded): Cohere writes `languages` (`[dictation] languages`).
pub fn load(paths: &Paths, m: SttModel, languages: &[String]) -> Result<Box<dyn Recognizer>> {
    let parakeet = |m| Parakeet::load(&model_dir(paths, m));
    Ok(match m {
        SttModel::Cohere => {
            let text = cohere::Cohere::load(&model_dir(paths, m), languages)?;
            // SOLO without its GPU: Parakeet if an earlier version left it here, else slow live text
            let solo = text.gpu || SOLO && !model_present(paths, SttModel::Int8);
            let preview = match solo {
                true => None,
                false => Some(Previewer::new(parakeet(SttModel::Int8)?)?),
            };
            Box::new(TwoPass { text, preview })
        }
        _ => Box::new(parakeet(m)?),
    })
}

/// Cohere's text, and Parakeet's live preview unless Cohere writes that too ([`SOLO`]). A failed Cohere decode is tried
/// again, then keeps Parakeet's text: in `blitznir listen` ORT's "GetElementType is not implemented" hit 4 of 5
/// wake-started dictations right after the wake (Parakeet alone too, 1 of 5), the same audio
/// decoding fine on its own.
struct TwoPass {
    text: cohere::Cohere,
    preview: Option<Previewer>,
}

/// Parakeet on a thread of its own, so a stop need not wait for the preview in flight: the
/// waiter gives up, and the decode ends unseen while Cohere runs.
struct Previewer {
    jobs: mpsc::Sender<(u64, Vec<f32>)>,
    done: mpsc::Receiver<(u64, Result<Vec<Token>>)>,
    next: u64,
    abort: Option<Arc<AtomicBool>>,
}

impl Previewer {
    fn new(mut p: Parakeet) -> Result<Previewer> {
        let (jobs, rx) = mpsc::channel::<(u64, Vec<f32>)>();
        let (tx, done) = mpsc::channel();
        std::thread::Builder::new()
            .name("parakeet".into())
            .spawn(move || {
                for (id, pcm) in rx {
                    if tx.send((id, p.transcribe(&pcm))).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Previewer {
            jobs,
            done,
            next: 0,
            abort: None,
        })
    }

    fn decode(&mut self, pcm16k: &[f32], abortable: bool) -> Result<Vec<Token>> {
        let stopped = || {
            abortable
                && self
                    .abort
                    .as_ref()
                    .is_some_and(|a| a.load(Ordering::Acquire))
        };
        if stopped() {
            return Err(Error::Cancelled); // no new decode beside Cohere's final pass
        }
        self.next += 1;
        let id = self.next;
        let gone = || Error::Stt("the Parakeet thread is gone".into());
        self.jobs.send((id, pcm16k.to_vec())).map_err(|_| gone())?;
        loop {
            match self.done.recv_timeout(Duration::from_millis(5)) {
                Ok((got, r)) if got == id => return r,
                Ok(_) => {} // an abandoned preview's text
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if stopped() {
                        return Err(Error::Cancelled); // the stop throws its text away
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(gone()),
            }
        }
    }
}

impl Recognizer for TwoPass {
    fn transcribe(&mut self, pcm16k: &[f32]) -> Result<Vec<Token>> {
        match self.text.transcribe(pcm16k) {
            Ok(t) => return Ok(t),
            Err(e) => log::warn!("cohere failed, retrying: {e}"),
        }
        match (self.text.transcribe(pcm16k), &mut self.preview) {
            (Err(e), Some(p)) => {
                log::warn!("cohere failed, Parakeet's text kept: {e}");
                p.decode(pcm16k, false)
            }
            (r, _) => r,
        }
    }

    fn preview(&mut self, pcm16k: &[f32]) -> Result<Vec<Token>> {
        match &mut self.preview {
            Some(p) => p.decode(pcm16k, true),
            None => self.text.transcribe(pcm16k),
        }
    }

    fn abort_previews_on(&mut self, stop: Option<Arc<AtomicBool>>) {
        if let Some(p) = &mut self.preview {
            p.abort = stop;
        }
    }

    fn two_pass(&self) -> bool {
        self.preview.is_some()
    }
}

pub struct Parakeet(ParakeetTDT);

impl Parakeet {
    pub fn load(dir: &Path) -> Result<Parakeet> {
        let started = Instant::now();
        // past 4 intra-op threads the encoder barely scales (measured); no
        // spinning between decodes: the wake checks decode all talk in the
        // room, and the idle pool spun ~20 % of that CPU
        let cfg = ExecutionConfig::new()
            .with_intra_threads(4)
            .with_custom_configure(|b| Ok(b.with_intra_op_spinning(false)?));
        let mut p = Parakeet(ParakeetTDT::from_pretrained(dir, Some(cfg)).map_err(stt_error)?);
        // the first decode pays one-off setup costs; not the user's first words
        p.transcribe(&vec![0.0; SAMPLE_RATE / 2])?;
        log::info!(
            "loaded {} in {:.1} s",
            dir.display(),
            started.elapsed().as_secs_f32()
        );
        Ok(p)
    }
}

impl Recognizer for Parakeet {
    fn transcribe(&mut self, pcm16k: &[f32]) -> Result<Vec<Token>> {
        // Tokens, not Words: Words silently drops repeated words
        let r = self.0.transcribe_samples(
            pcm16k.to_vec(),
            SAMPLE_RATE as u32,
            1,
            Some(TimestampMode::Tokens),
        );
        Ok(r.map_err(stt_error)?
            .tokens
            .into_iter()
            .map(|t| Token {
                text: t.text,
                end_s: t.end,
            })
            .collect())
    }
}
