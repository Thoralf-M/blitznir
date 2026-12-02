//! Long work with no window on screen (an agent acting on the apps): its
//! title by the hammer while the dictation is idle, and a faint breath of
//! the glow, so it shows something still runs.

use super::{Shown, Tray};
use blitznir::session::title;
use blitznir_core::{dictation::Phase, lock};
use std::{sync::Arc, thread, time::Duration};

/// The working hammer's breath: faint glow levels, one step every
/// [`PULSE_STEP`] (2.5 a second, well under the effects' 10 fps idle cap).
const PULSE: [usize; 4] = [0, 1, 2, 1];
const PULSE_STEP: Duration = Duration::from_millis(400);

impl Shown {
    /// The phase's title; idle, the work's, if any.
    pub(super) fn title(&self) -> &'static str {
        match (self.phase, self.working) {
            (Phase::Idle, Some(w)) => w,
            (phase, _) => title(phase),
        }
    }
}

impl Tray {
    /// Long work with no window on screen (`Some(title)`) or its end: the
    /// title stays by the hammer, which breathes faintly ([`PULSE`]) so it
    /// shows something still runs; macOS (Linux has no glow frames).
    pub fn working(self: &Arc<Self>, title: Option<&'static str>) {
        let mut shown = lock(&self.shown);
        let started = shown.working.is_none() && title.is_some();
        shown.working = title;
        let (flashing, text) = (shown.flash_until.is_some(), shown.title());
        drop(shown);
        if !flashing {
            self.show(text);
        }
        if !started {
            return;
        }
        let me = self.clone();
        thread::spawn(move || {
            for level in PULSE.iter().cycle() {
                if lock(&me.shown).working.is_none() {
                    break;
                }
                me.glow(*level);
                thread::sleep(PULSE_STEP);
            }
            me.glow(0);
        });
    }
}
