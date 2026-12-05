//! What Linux needs granted, for `--check` and the tray.

use super::{clip, keys};

const INPUT_GROUP: &str = "input group";
const UINPUT: &str = "uinput access";
const TRAY_HOST: &str = "AppIndicator extension";

/// What `missing_permissions` can report, for `--check`.
pub const PERMISSIONS: &[&str] = &[INPUT_GROUP, UINPUT, TRAY_HOST];

/// Nothing to open on Linux: scripts/install-linux.sh fixes all three.
pub fn permission_help(_name: &str) -> Option<&'static str> {
    None
}

pub(super) const INPUT_HELP: &str = "cannot read /dev/input: add yourself to the input group \
     (scripts/install-linux.sh does), then log out and back in";

/// The grants missing; `no_keyboard`: no uinput keyboard was made.
pub(super) fn missing(no_keyboard: bool) -> Vec<&'static str> {
    let missing = [keys::input_denied(), no_keyboard, !clip::tray_host()];
    (PERMISSIONS.iter().zip(missing))
        .filter(|(_, m)| *m)
        .map(|(name, _)| *name)
        .collect()
}
