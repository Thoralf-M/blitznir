//! Whether someone finished saying something: Pipecat's Smart Turn v3
//! (8M parameters, from the sound, not the transcript: intonation and
//! a sentence cut off are heard, a misheard word does not matter). Fed the
//! microphone's 16 kHz frames, asked once a pause starts. Anything that
//! waits for the end of what is said can use it: the edit box's
//! instruction now, an agent's request later.

use blitznir_core::{Error, Result};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use wavekat_turn::{AudioFrame, AudioTurnDetector, TurnState, audio::PipecatSmartTurn};

/// A pause this long after the last word asks the model: under it, the
/// speaker is mid-word or breathing.
pub const PAUSE: Duration = Duration::from_millis(400);
/// The model's own cut (its sigmoid): over it, finished.
const SURE: f32 = 0.5;
const FILE: &str = "smart-turn-v3.2-cpu.onnx";
const URL: &str =
    "https://huggingface.co/pipecat-ai/smart-turn-v3/resolve/main/smart-turn-v3.2-cpu.onnx";
const SIZE: u64 = 8_679_182;
const SHA256: &str = "2bb026316b14a660486a75b1733cd3fbab8c2fd0314dc9af7be49f8cca967e4f";

/// Where the model lives under the models folder.
pub fn model_dir(models: &Path) -> PathBuf {
    models.join("smart-turn")
}

/// The model's file in `dir`, downloaded and checked, unless there.
pub fn ensure(dir: &Path) -> Result<()> {
    let file = dir.join(FILE);
    if std::fs::metadata(&file).is_ok_and(|m| m.len() == SIZE) {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    crate::stt::download(URL, &file, SIZE, &mut |_| {})?;
    let sum = ring::digest::digest(&ring::digest::SHA256, &std::fs::read(&file)?);
    let hex: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if hex != SHA256 {
        let _ = std::fs::remove_file(&file);
        return Err(Error::Stt(format!(
            "{URL}: SHA-256 {hex}, expected {SHA256}"
        )));
    }
    Ok(())
}

pub struct EndOfTurn {
    /// Its file ([`ensure`]); read at the first frame heard.
    file: PathBuf,
    /// Loaded at the first frame: its 8 MB stay out of memory until used.
    model: Option<PipecatSmartTurn>,
    /// Loading failed this turn (no file yet: its download runs): tried
    /// again at the next.
    broken: bool,
    /// The pause (its last word) already asked about: once per pause.
    asked: Option<Instant>,
    heard: bool,
}

impl EndOfTurn {
    pub fn new(dir: &Path) -> Self {
        EndOfTurn {
            file: dir.join(FILE),
            model: None,
            broken: false,
            asked: None,
            heard: false,
        }
    }

    /// 16 kHz mono samples, in order; the model keeps the last 8 s.
    pub fn hear(&mut self, pcm: &[f32]) {
        if self.model.is_none() && !self.broken {
            match PipecatSmartTurn::from_file(&self.file) {
                Ok(m) => self.model = Some(m),
                Err(e) => {
                    self.broken = true;
                    log::error!("end of turn: {e}");
                }
            }
        }
        if let Some(m) = self.model.as_mut() {
            m.push_audio(&AudioFrame::new(pcm, 16_000));
            self.heard = true;
        }
    }

    /// What was heard is over: the next speech starts afresh.
    pub fn reset(&mut self) {
        if std::mem::take(&mut self.heard)
            && let Some(m) = self.model.as_mut()
        {
            m.reset();
        }
        self.asked = None;
        self.broken = false;
    }

    /// Whether the speech whose last word came at `last_word` sounds
    /// finished: asked once the pause is [`PAUSE`] long, once per pause.
    pub fn finished(&mut self, last_word: Option<Instant>) -> bool {
        let Some(at) = last_word.filter(|t| t.elapsed() >= PAUSE) else {
            return false;
        };
        if self.asked == Some(at) {
            return false;
        }
        self.asked = Some(at);
        let Some(m) = self.model.as_mut() else {
            return false;
        };
        match m.predict() {
            Ok(p) => {
                let done = p.state == TurnState::Finished && p.confidence >= SURE;
                log::info!(
                    "end of turn: {:?} {:.2} in {} ms",
                    p.state,
                    p.confidence,
                    p.latency_ms
                );
                done
            }
            Err(e) => {
                log::warn!("end of turn: {e}");
                false
            }
        }
    }
}
