//! The tray's icons: the hammer, its glow's frames (macOS), the state's
//! icon (Linux).

use blitznir_core::dictation::Phase;
#[cfg(target_os = "linux")]
use freya::prelude::LaunchConfig;
use freya::tray::Icon;

/// hammer.png is white on black; a template image wants the shape in alpha.
#[cfg(target_os = "macos")]
pub(super) fn state_icon(_phase: Phase) -> Icon {
    let png = image::load_from_memory(include_bytes!("../../../../assets/hammer.png"))
        .expect("assets/hammer.png is a PNG")
        .to_rgba8();
    let (w, h) = png.dimensions();
    let rgba = png.pixels().flat_map(|p| [0, 0, 0, p[0]]).collect();
    Icon::from_rgba(rgba, w, h).expect("width × height × 4 bytes")
}

/// The idle icon, then the glow's strengths 1 to [`super::GLOW_PEAK`]
/// (assets/make-glow.sh), shaped in alpha already.
#[cfg(target_os = "macos")]
pub(super) fn glow_frames() -> Vec<Icon> {
    let pngs: [&[u8]; super::GLOW_PEAK] = [
        include_bytes!("../../../../assets/glow-1.png"),
        include_bytes!("../../../../assets/glow-2.png"),
        include_bytes!("../../../../assets/glow-3.png"),
        include_bytes!("../../../../assets/glow-4.png"),
        include_bytes!("../../../../assets/glow-5.png"),
    ];
    let glow = pngs.map(freya::prelude::LaunchConfig::tray_icon);
    std::iter::once(state_icon(Phase::Idle))
        .chain(glow)
        .collect()
}

/// None: the Linux tray shows no glow, only the state's icon.
#[cfg(target_os = "linux")]
pub(super) fn glow_frames() -> Vec<Icon> {
    vec![]
}

/// A Linux tray has no title text, so the icon shows the state.
#[cfg(target_os = "linux")]
pub(super) fn state_icon(phase: Phase) -> Icon {
    let png: &[u8] = match phase {
        Phase::Idle => include_bytes!("../../../../assets/tray-idle.png"),
        Phase::Live | Phase::Batch => include_bytes!("../../../../assets/tray-recording.png"),
        Phase::Loading | Phase::Finishing => include_bytes!("../../../../assets/tray-working.png"),
    };
    LaunchConfig::tray_icon(png)
}
