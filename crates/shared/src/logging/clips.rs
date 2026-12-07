//! The debug log's audio: each clip hands-free judged (a spotter hit, an
//! utterance), as a 16 kHz WAV in `debug-audio/` next to the log, named in
//! its log line, so a real miss replays through `blitznir listen --wav`
//! (scripts/edit-audio). Only while the debug log runs; the newest
//! [`keep`] of each kind stay, so dictations never push the clips out.

use blitznir_core::segmenter::SAMPLE_RATE;
use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// How many of `kind` stay: a wake clip is ~80 KB (3 s of 16-bit mono),
/// a whole dictation ~0.8 MB; with utterances unrelated to a command
/// mostly deleted (core's `wake::Keeper`), weeks of tries, ~1.5 GB at most.
fn keep(kind: &str) -> usize {
    match kind {
        "dictation" => 300,
        // a long utterance outside a dictation: up to ~15 s, ~0.15 MB
        "long" => 1000,
        _ => 5000,
    }
}

pub(super) fn dir(log: &Path) -> PathBuf {
    log.with_file_name("debug-audio")
}

/// `pcm` saved as `kind`'s clip in `dir`; its file name.
pub(super) fn save(dir: &Path, kind: &str, pcm: &[f32]) -> Option<String> {
    fs::create_dir_all(dir).ok()?;
    let _ = fs::set_permissions(dir, Permissions::from_mode(0o700));
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .subsec_millis();
    let stamp = blitznir_core::now_stamp().replace(':', "-");
    let name = format!("{stamp}.{ms:03}-{kind}.wav");
    let path = dir.join(&name);
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: u32::try_from(SAMPLE_RATE).ok()?,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&path, spec).ok()?;
    for s in pcm {
        // a float sample to 16 bits, clipped
        let v = (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        w.write_sample(v).ok()?;
    }
    w.finalize().ok()?;
    let _ = fs::set_permissions(&path, Permissions::from_mode(0o600));
    prune(dir, kind);
    Some(name)
}

/// `kind`'s oldest gone past [`keep`]: names start with their time.
fn prune(dir: &Path, kind: &str) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let end = format!("-{kind}.wav");
    let mut names: Vec<PathBuf> = (read.filter_map(|e| Some(e.ok()?.path())))
        .filter(|p| p.to_string_lossy().ends_with(&end))
        .collect();
    names.sort();
    let extra = names.len().saturating_sub(keep(kind));
    for old in &names[..extra] {
        let _ = fs::remove_file(old);
    }
}

/// Settings' Delete: every clip gone.
pub(super) fn clear(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_is_a_16k_wav_and_only_the_newest_stay() {
        let dir = std::env::temp_dir().join(format!("blitznir-clips-{}", std::process::id()));
        let name = save(&dir, "utterance", &[0.0, 0.5, -0.5, 2.0]).expect("saved");
        let r = hound::WavReader::open(dir.join(&name)).expect("a wav");
        assert_eq!((r.spec().sample_rate, r.spec().channels), (16_000, 1));
        let s: Vec<i16> = r.into_samples().map(Result::unwrap).collect();
        assert_eq!(s, [0, 16383, -16383, i16::MAX], "clipped, not wrapped");
        fs::write(dir.join("0000-dictation.wav"), b"").unwrap();
        for i in 0..keep("utterance") + 5 {
            fs::write(dir.join(format!("0000-{i:04}-utterance.wav")), b"").unwrap();
        }
        prune(&dir, "utterance");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), keep("utterance") + 1);
        assert!(
            dir.join("0000-dictation.wav").exists(),
            "another kind's own count"
        );
        assert!(dir.join(&name).exists(), "the newest kept");
        clear(&dir);
        assert!(!dir.exists());
    }
}
