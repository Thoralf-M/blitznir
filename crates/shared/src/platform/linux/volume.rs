//! PipeWire's default sink through `wpctl`: `[wake] duck`'s volume.

use blitznir_core::Result;

/// "Volume: 0.40", maybe " [MUTED]" after it.
pub(super) fn get() -> Option<f32> {
    let out = std::process::Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.split_whitespace().nth(1)?.parse().ok()
}

pub(super) fn set(volume: f32) -> Result<bool> {
    let level = format!("{:.2}", volume.clamp(0.0, 1.0));
    let status = std::process::Command::new("wpctl")
        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &level])
        .status()?;
    Ok(status.success())
}
