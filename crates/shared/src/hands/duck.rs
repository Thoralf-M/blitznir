//! `[wake] duck`: the system volume down while a dictation the wake phrase
//! started runs, back after. Music talking over the speaker garbled the
//! commands ("Blitzstock" for "blitz stop", "Blitzcent, sind" for "blitz
//! send"); turned down, the speech model hears the speaker over it. Its own
//! thread: AppleScript's volume takes ~130 ms a call, which must not hold up
//! the first audio of the dictation. The volume it found is kept in a file
//! until it is back, so one ducked by a crash is restored at the next start.

use blitznir_core::platform::Platform;
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    thread,
};

/// Back only if the volume is still about where we left it (one step of
/// AppleScript's 0–100): the user may have turned it themselves meanwhile.
const STILL_OURS: f32 = 0.02;

enum Op {
    /// To this share of the volume now.
    Down(f32),
    Back,
}

pub(super) struct Ducker(mpsc::Sender<Op>);

impl Ducker {
    /// Its thread, which first restores a volume a crash left ducked.
    pub(super) fn start(platform: Arc<dyn Platform>, file: PathBuf) -> Ducker {
        let (tx, rx) = mpsc::channel();
        let run = move || {
            if let Some(v) = std::fs::read_to_string(&file)
                .ok()
                .and_then(|s| s.trim().parse().ok())
            {
                log::info!("duck: the volume a crash left down goes back to {v:.2}");
                let _ = platform.set_output_volume(v);
                let _ = std::fs::remove_file(&file);
            }
            // (the volume found, the volume set)
            let mut held: Option<(f32, f32)> = None;
            for op in rx {
                match op {
                    Op::Down(share) if held.is_none() && share > 0.0 && share < 1.0 => {
                        let Some(v) = platform.output_volume().filter(|v| *v > 0.01) else {
                            continue;
                        };
                        let to = v * share;
                        let _ = std::fs::write(&file, format!("{v}"));
                        match platform.set_output_volume(to) {
                            Ok(true) => {
                                log::info!("duck: volume {v:.2} → {to:.2}");
                                held = Some((v, to));
                            }
                            _ => drop(std::fs::remove_file(&file)),
                        }
                    }
                    Op::Down(_) => {}
                    Op::Back => {
                        let Some((v, to)) = held.take() else {
                            continue;
                        };
                        let now = platform.output_volume();
                        if now.is_none_or(|n| (n - to).abs() <= STILL_OURS) {
                            let _ = platform.set_output_volume(v);
                            log::info!("duck: volume back to {v:.2}");
                        } else {
                            log::info!("duck: volume turned meanwhile ({now:?}): left as it is");
                        }
                        let _ = std::fs::remove_file(&file);
                    }
                }
            }
        };
        if let Err(e) = thread::Builder::new().name("duck".into()).spawn(run) {
            log::error!("duck: {e}");
        }
        Ducker(tx)
    }

    /// The volume to `share` of itself (0 or 1: untouched); once per dictation.
    pub(super) fn down(&self, share: f32) {
        let _ = self.0.send(Op::Down(share));
    }

    pub(super) fn back(&self) {
        let _ = self.0.send(Op::Back);
    }
}

#[cfg(test)]
mod tests {
    use super::Ducker;
    use blitznir_core::{
        lock,
        platform::{Platform, fake::FakePlatform},
    };
    use std::{sync::Arc, thread, time::Duration};

    fn file(name: &str) -> std::path::PathBuf {
        let f = std::env::temp_dir().join(format!("blitznir-duck-{name}-{}", std::process::id()));
        let _ = std::fs::remove_file(&f);
        f
    }

    fn settle() {
        thread::sleep(Duration::from_millis(100));
    }

    #[test]
    fn down_while_dictating_then_back_unless_turned_meanwhile() {
        let fake = Arc::new(FakePlatform::new());
        *lock(&fake.volume) = Some(0.5);
        let d = Ducker::start(fake.clone(), file("back"));
        d.down(0.2);
        settle();
        assert_eq!(fake.output_volume(), Some(0.1), "down to a fifth");
        d.back();
        settle();
        assert_eq!(fake.output_volume(), Some(0.5), "back");
        // turned by hand meanwhile: left as it is
        d.down(0.2);
        settle();
        *lock(&fake.volume) = Some(0.7);
        d.back();
        settle();
        assert_eq!(fake.output_volume(), Some(0.7), "the user's volume kept");
    }

    #[test]
    fn a_volume_a_crash_left_down_goes_back_at_start() {
        let fake = Arc::new(FakePlatform::new());
        *lock(&fake.volume) = Some(0.1);
        let f = file("crash");
        std::fs::write(&f, "0.6").expect("written");
        let _d = Ducker::start(fake.clone(), f.clone());
        settle();
        assert_eq!(fake.output_volume(), Some(0.6));
        assert!(!f.exists(), "its file gone");
    }
}
