//! Cohere Transcribe 2 (Cohere Labs, Apache-2.0; rjwittams' 4-bit ONNX export, CPU) behind
//! core's `Recognizer`: greedy decoding, the language left to the model (text in a script the
//! configured languages are not written in is dropped), word ends from its CTC head.

use super::{
    align::{self, Vocab},
    mel::{BANDS, Mel},
};
use blitznir_core::{
    Error, Result,
    platform::{Recognizer, Token},
    segmenter::SAMPLE_RATE,
    speech,
};
use ort::{
    session::Session,
    value::{DynValue, Tensor},
};
use std::{path::Path, time::Instant};
use tokenizers::Tokenizer;

/// The prompt before the language: ▁ <|startofcontext|> <|startoftranscript|> <|pnc|> <|verbatim|>.
const PROMPT: [&str; 5] = [
    "\u{2581}",
    "<|startofcontext|>",
    "<|startoftranscript|>",
    "<|pnc|>",
    "<|verbatim|>",
];
/// The language token that leaves the language to the model.
const AUTO: &str = "<|unklang|>";
/// Trained on clips of at most 35 s; longer audio is split as the reference processor does.
const MAX_CLIP: usize = 35 * SAMPLE_RATE;
/// Where in the last 5 s of a clip too long to take whole it is cut: the quietest 100 ms.
const CUT_SEARCH: usize = 5 * SAMPLE_RATE;
const CUT_WINDOW: usize = SAMPLE_RATE / 10;
/// Speech runs at 3–4 tokens a second; a decode past this many is looping on noise.
const TOKENS_PER_S: usize = 16;
/// 4 → 8 intra-op threads: 15 dictations (183 s) 7.97 → 6.57 s, a 10 s segment 0.28 s (M5 Pro).
const THREADS: usize = 8;
/// Decoder layers, each with its own self-attention cache.
const LAYERS: usize = 8;

fn err(e: impl std::fmt::Display) -> Error {
    Error::Stt(e.to_string())
}

pub struct Cohere {
    /// The encoder runs on the GPU: fast enough for live text.
    pub gpu: bool,
    enc: Session,
    dec: Session,
    align: Session,
    tok: Tokenizer,
    vocab: Vocab,
    mel: Mel,
    prompt: Vec<i64>,
    eos: u32,
    auto: i64,
    /// The configured languages with their prompt tokens.
    languages: Vec<(String, i64)>,
}

/// What the encoder hands the decoder and the CTC head.
struct Encoded {
    keys: DynValue,
    values: DynValue,
    h_ts: DynValue,
    h_wb: DynValue,
    features: Tensor<f32>,
}

fn session(path: &Path) -> Result<Session> {
    let mut b = Session::builder()
        .map_err(err)?
        .with_intra_threads(THREADS)
        .map_err(err)?;
    b.commit_from_file(path).map_err(err)
}

/// Half precision for the GPU; on the CPU it writes the same text, 12 % slower.
#[cfg(target_os = "macos")]
pub const ENCODER: &str = "encoder-fp16.onnx";
#[cfg(not(target_os = "macos"))]
pub const ENCODER: &str = "encoder.onnx";

/// The encoder, nearly all of a decode's time: on the GPU where that starts, else on the CPU.
/// 12 dictations (209 s) took 17.0 s on the CPU and 3.8 s on the GPU, the same text (M5 Pro).
fn encoder(path: &Path) -> Result<(Session, bool)> {
    #[cfg(target_os = "macos")]
    match on_gpu(path) {
        Ok(s) => return Ok((s, true)),
        Err(e) => log::warn!("cohere's encoder stays on the CPU: {e}"),
    }
    Ok((session(path)?, false))
}

/// Microsoft's WebGPU plugin (Dawn on Metal), which bundle-macos.sh puts in the bundle. Loaded at
/// run time: `ort`'s own `webgpu` build loses to sherpa-onnx's ONNX Runtime at the link.
#[cfg(target_os = "macos")]
fn on_gpu(path: &Path) -> Result<Session> {
    const NAME: &str = "WebGpuExecutionProvider";
    let exe = std::env::current_exe()?;
    let lib = (exe.parent().and_then(Path::parent))
        .map(|d| d.join("Frameworks/libonnxruntime_providers_webgpu.dylib"))
        .filter(|l| l.is_file())
        .ok_or_else(|| Error::Stt("no GPU plugin in the bundle".into()))?;
    let env = ort::environment::Environment::current().map_err(err)?;
    let gpu = || env.devices().filter(|d| d.ep().is_ok_and(|n| n == NAME));
    if gpu().next().is_none() {
        // stays loaded: the handle unregisters nothing when dropped
        let _ = env.register_ep_library(NAME, lib).map_err(err)?;
    }
    if gpu().next().is_none() {
        return Err(Error::Stt("the GPU plugin found no GPU".into()));
    }
    let mut b = Session::builder()
        .map_err(err)?
        .with_devices(gpu().take(1), None)
        .map_err(err)?;
    b.commit_from_file(path).map_err(err)
}

impl Cohere {
    pub fn load(dir: &Path, languages: &[String]) -> Result<Cohere> {
        let started = Instant::now();
        let tok = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(err)?;
        let id = |t: &str| {
            (tok.token_to_id(t).map(i64::from))
                .ok_or_else(|| Error::Stt(format!("tokenizer.json lacks {t}")))
        };
        let prompt = PROMPT.iter().map(|t| id(t)).collect::<Result<Vec<_>>>()?;
        let languages = (languages.iter())
            .map(|l| Ok((l.clone(), id(&format!("<|{l}|>"))?)))
            .collect::<Result<Vec<_>>>()?;
        let (auto, eos) = (id(AUTO)?, id("<|endoftext|>")? as u32);
        let (enc, gpu) = encoder(&dir.join(ENCODER))?;
        let mut c = Cohere {
            gpu,
            enc,
            dec: session(&dir.join("decoder.onnx"))?,
            align: session(&dir.join("align.onnx"))?,
            vocab: Vocab::new(&tok),
            tok,
            mel: Mel::new(),
            prompt,
            eos,
            auto,
            languages,
        };
        // the first decode pays one-off setup costs; not the user's first words
        let hum: Vec<f32> = (0..SAMPLE_RATE)
            .map(|i| (i as f32 * 0.03).sin() * 0.05)
            .collect();
        c.transcribe(&hum)?;
        log::info!(
            "loaded {} in {:.1} s (CTC vocabulary {})",
            dir.display(),
            started.elapsed().as_secs_f32(),
            c.vocab.len()
        );
        Ok(c)
    }

    fn encode(&mut self, pcm: &[f32]) -> Result<Encoded> {
        let feats = self.mel.features(pcm);
        let frames = feats.len() / BANDS;
        let features = Tensor::from_array(([1, frames, BANDS], feats)).map_err(err)?;
        let mut out = (self.enc)
            .run(ort::inputs!["features" => &features])
            .map_err(err)?;
        let mut take = |name: &str| {
            out.remove(name)
                .ok_or_else(|| Error::Stt(format!("the encoder has no output {name}")))
        };
        Ok(Encoded {
            keys: take("cross_k")?,
            values: take("cross_v")?,
            h_ts: take("h_ts")?,
            h_wb: take("h_wb")?,
            features,
        })
    }

    /// Greedy tokens in `language` (a prompt token).
    fn decode(&mut self, e: &Encoded, language: i64, budget: usize) -> Result<Vec<u32>> {
        let mut ids: Vec<i64> = self.prompt.iter().copied().chain([language]).collect();
        let empty = || Tensor::<f32>::from_array(([1, 4, 0, 128], vec![])).map_err(err);
        let mut past: Vec<DynValue> = (0..2 * LAYERS)
            .map(|_| Ok(empty()?.into_dyn()))
            .collect::<Result<_>>()?;
        let (mut out, mut pos) = (vec![], 0);
        while out.len() < budget {
            let total = (pos + ids.len()) as i32;
            let mut inputs: Vec<(String, ort::session::SessionInputValue)> = vec![
                (
                    "input_ids".into(),
                    Tensor::from_array(([1, ids.len()], ids.clone()))
                        .map_err(err)?
                        .into(),
                ),
                ("cross_k".into(), (&e.keys).into()),
                ("cross_v".into(), (&e.values).into()),
                (
                    "seqlens_k".into(),
                    Tensor::from_array(([1], vec![total - 1]))
                        .map_err(err)?
                        .into(),
                ),
                (
                    "total_seq_len".into(),
                    Tensor::from_array(((), vec![total])).map_err(err)?.into(),
                ),
            ];
            for (i, v) in past.iter().enumerate() {
                let kv = if i.is_multiple_of(2) { 'k' } else { 'v' };
                inputs.push((format!("past_{kv}_{}", i / 2), v.into()));
            }
            let mut r = self.dec.run(inputs).map_err(err)?;
            let (_, logits) = r["logits"].try_extract_tensor::<f32>().map_err(err)?;
            let (best, _) =
                (logits.iter().enumerate()).fold((0, f32::NEG_INFINITY), |m, (i, &v)| {
                    if v > m.1 { (i, v) } else { m }
                });
            if best as u32 == self.eos {
                break;
            }
            out.push(best as u32);
            pos += ids.len();
            ids = vec![best as i64];
            for (i, slot) in past.iter_mut().enumerate() {
                let name = format!(
                    "present_{}_{}",
                    if i.is_multiple_of(2) { 'k' } else { 'v' },
                    i / 2
                );
                *slot = r
                    .remove(&name)
                    .ok_or_else(|| Error::Stt(format!("no {name}")))?;
            }
        }
        Ok(out)
    }

    /// The text's tokens in the model's own language pick (one language configured: that one),
    /// none when it wrote a script the configured languages are not written in. Forcing a
    /// configured language there instead makes it loop ("No, no, no, …") on the owner's
    /// Japanese clips, and costs a decode per language.
    fn pick(&mut self, e: &Encoded, budget: usize) -> Result<Vec<u32>> {
        let language = match self.languages.as_slice() {
            [(_, only)] => *only,
            _ => self.auto,
        };
        let ids = self.decode(e, language, budget)?;
        let text = self.tok.decode(&ids, true).unwrap_or_default();
        let codes: Vec<String> = self.languages.iter().map(|(l, _)| l.clone()).collect();
        if speech::fits(&text, &codes) {
            return Ok(ids);
        }
        log::debug!(target: blitznir_core::SAID, "dropped, not in {codes:?}: {text:?}");
        Ok(vec![])
    }

    /// One clip of at most 35 s.
    fn clip(&mut self, pcm: &[f32]) -> Result<Vec<Token>> {
        if pcm.len() < CUT_WINDOW {
            return Ok(vec![]);
        }
        let e = self.encode(pcm)?;
        let budget = 8 + TOKENS_PER_S * pcm.len() / SAMPLE_RATE;
        let ids = self.pick(&e, budget)?;
        let mut words = align::words(&self.tok, &ids);
        let (labels, per_word) = align::targets(&self.vocab, &self.tok, &words);
        let n = labels.len();
        let labels = Tensor::from_array(([n], labels)).map_err(err)?;
        let r = (self.align)
            .run(ort::inputs![
                "h_ts" => &e.h_ts,
                "h_wb" => &e.h_wb,
                "features" => &e.features,
                "labels" => labels,
            ])
            .map_err(err)?;
        let (_, ctc) = r["ctc"].try_extract_tensor::<f32>().map_err(err)?;
        align::place(&mut words, &per_word, ctc, n)?;
        let timed: Vec<String> = words
            .iter()
            .map(|w| format!("{}@{:.2}", w.text.trim(), w.end_s))
            .collect();
        log::debug!(target: blitznir_core::SAID, "words: {}", timed.join(" "));
        Ok(words)
    }
}

/// Where a buffer longer than [`MAX_CLIP`] is cut: the quietest 100 ms in its clip's last 5 s.
fn cut(pcm: &[f32]) -> usize {
    let energy = |at: usize| pcm[at..at + CUT_WINDOW].iter().map(|x| x * x).sum::<f32>();
    (MAX_CLIP - CUT_SEARCH..MAX_CLIP - CUT_WINDOW)
        .step_by(CUT_WINDOW)
        .min_by(|a, b| energy(*a).total_cmp(&energy(*b)))
        .unwrap_or(MAX_CLIP)
}

impl Recognizer for Cohere {
    fn transcribe(&mut self, pcm16k: &[f32]) -> Result<Vec<Token>> {
        let mut out = vec![];
        let mut start = 0;
        while start < pcm16k.len() {
            let rest = &pcm16k[start..];
            let len = if rest.len() > MAX_CLIP {
                cut(rest)
            } else {
                rest.len()
            };
            let offset = start as f32 / SAMPLE_RATE as f32;
            for mut t in self.clip(&rest[..len])? {
                t.end_s += offset;
                out.push(t);
            }
            start += len;
        }
        Ok(out)
    }
}
