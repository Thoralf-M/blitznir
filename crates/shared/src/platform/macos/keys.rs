//! Keys sent as a real keyboard sends them, marked as ours.

use super::*;

pub(super) fn post_marked(ev: &CGEvent, flags: CGEventFlags) {
    CGEvent::set_flags(Some(ev), flags);
    CGEvent::set_integer_value_field(Some(ev), CGEventField::EventSourceUserData, MARK);
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(ev));
}

pub(super) fn key_press(code: u16) {
    for down in [true, false] {
        if let Some(ev) = CGEvent::new_keyboard_event(None, code, down) {
            post_marked(&ev, CGEventFlags::empty());
        }
    }
    thread::sleep(Duration::from_millis(2));
}

/// ⌘+key.
pub(super) fn cmd_key(key: u16) {
    let cmd = CGEventFlags::MaskCommand | CGEventFlags::from_bits_retain(DEVICE_LEFT_CMD);
    held(KEY_LEFT_CMD, cmd, key, 1);
}

/// ⇧Return: a line break that no chat box takes as "send".
pub(super) fn shift_return() {
    let (key, flags) = shift();
    held(key, flags, super::KEY_RETURN, 1);
}

/// `key` `times` over with the modifier `modifier` held, sent like a real
/// keyboard: its own flagsChanged down, the keys with its `flags`, its up.
/// Apps (Electron's among them) take the modifier from those, not from the
/// key's flags alone; without the up the session state shows it held for
/// > 2 s and the next wait for released modifiers stalls.
pub(super) fn held(modifier: u16, flags: CGEventFlags, key: u16, times: usize) {
    wait_released(Duration::from_secs(2));
    post_key(modifier, true, flags, true);
    thread::sleep(Duration::from_millis(10));
    // one burst: a pause per key showed a long selection growing (2 ms × n)
    for _ in 0..times {
        post_key(key, true, flags, false);
        post_key(key, false, flags, false);
    }
    thread::sleep(Duration::from_millis(8));
    post_key(modifier, false, CGEventFlags::empty(), true);
    thread::sleep(Duration::from_millis(10));
}

fn post_key(code: u16, down: bool, flags: CGEventFlags, is_modifier: bool) {
    if let Some(ev) = CGEvent::new_keyboard_event(None, code, down) {
        if is_modifier {
            CGEvent::set_type(Some(&ev), CGEventType::FlagsChanged);
        }
        post_marked(&ev, flags);
    }
}

/// Left Command and left Option: their keys and flags, the device bit too.
fn command() -> (u16, CGEventFlags) {
    (
        KEY_LEFT_CMD,
        CGEventFlags::MaskCommand | CGEventFlags::from_bits_retain(DEVICE_LEFT_CMD),
    )
}

fn option() -> (u16, CGEventFlags) {
    (
        58,
        CGEventFlags::MaskAlternate | CGEventFlags::from_bits_retain(0x20),
    )
}

fn shift() -> (u16, CGEventFlags) {
    (
        56,
        CGEventFlags::MaskShift | CGEventFlags::from_bits_retain(0x02),
    )
}

/// `key` with each of `mods` held, pressed and let go in turn, as
/// [`held`] does for one (AppleScript's `using {…}` sends no modifier's
/// own down and up: VS Code's switcher stayed open, waiting for it).
fn chord(mods: &[(u16, CGEventFlags)], key: u16) {
    wait_released(Duration::from_secs(2));
    let mut flags = CGEventFlags::empty();
    for &(code, flag) in mods {
        flags |= flag;
        post_key(code, true, flags, true);
        thread::sleep(Duration::from_millis(10));
    }
    post_key(key, true, flags, false);
    post_key(key, false, flags, false);
    thread::sleep(Duration::from_millis(8));
    for &(code, flag) in mods.iter().rev() {
        flags.remove(flag);
        post_key(code, false, flags, true);
        thread::sleep(Duration::from_millis(10));
    }
}

/// `[wake] goto`'s tab steps, as a keyboard sends them to the app in front:
/// ⌘⌥→/← go by position in Chrome, Firefox and VS Code, on every layout
/// (Ctrl+Tab is the last used one in VS Code; ⌘⇧] needs ⌥ on a German one).
pub(super) fn step(s: blitznir_core::places::Step) {
    use blitznir_core::places::Step;
    match s {
        Step::Next => chord(&[command(), option()], KEY_RIGHT),
        Step::Previous => chord(&[command(), option()], KEY_LEFT),
        Step::First => cmd_key(layout_key('1', 18)),
        Step::Last => cmd_key(layout_key('9', 25)),
    }
}

/// The key that types `ch` on the current layout, else `ansi`: an app
/// matches ⌘Z by the character, and a German layout has Z on the US Y key.
/// The layout answers on the main thread only: elsewhere, an event has no
/// characters (measured on macOS 26).
pub(super) fn layout_key(ch: char, ansi: u16) -> u16 {
    let types = move |code: u16| {
        let Some(ev) = CGEvent::new_keyboard_event(None, code, true) else {
            return false;
        };
        let (mut buf, mut len) = ([0u16; 4], 0);
        // SAFETY: `buf` has room for the 4 units asked for; `len` is a valid out-pointer.
        unsafe { CGEvent::keyboard_get_unicode_string(Some(&ev), 4, &mut len, buf.as_mut_ptr()) };
        String::from_utf16(&buf[..len as usize]).is_ok_and(|s| s.chars().eq([ch]))
    };
    // the letter keys are codes 0 to 50 on every Apple keyboard
    dispatch2::run_on_main(move |_| (0..=50).find(|&c| types(c))).unwrap_or(ansi)
}

/// A media key as a keyboard's F7–F9 send it: a system-defined event
/// (subtype 8, the NX_KEYTYPE in data1's high half, 0xA down / 0xB up in its
/// flags byte), so whatever app plays music or video answers to it.
fn media_key(code: isize) {
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
    for state in [0xA_isize, 0xB] {
        let ev = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::SystemDefined,
            objc2_foundation::NSPoint::new(0.0, 0.0),
            NSEventModifierFlags((state << 8) as usize),
            0.0,
            0,
            None,
            8,
            (code << 16) | (state << 8),
            -1,
        );
        if let Some(cg) = ev.and_then(|e| e.CGEvent()) {
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&cg));
        }
    }
}

/// Arrow presses a scroll sends: about half a screen of a web page (the
/// owner found arrows scroll where the focus is; a page key jumps a whole screen).
const ARROWS: usize = 6;
const KEY_UP: u16 = 126;
const KEY_LEFT: u16 = 123;
const KEY_RIGHT: u16 = 124;
const KEY_DOWN: u16 = 125;

/// `[wake] goto`'s presses: media keys to whatever plays, arrows,
/// ⌘↑/⌘↓ and Return to the app in front.
pub(super) fn press(k: blitznir_core::places::Press) {
    use blitznir_core::places::Press;
    // NX_KEYTYPE_PLAY, _NEXT, _PREVIOUS, _SOUND_UP, _SOUND_DOWN; the volume
    // two of its 16 steps, with the system's own volume display
    match k {
        Press::VolumeUp => (0..2).for_each(|_| media_key(0)),
        Press::VolumeDown => (0..2).for_each(|_| media_key(1)),
        Press::PlayPause => media_key(16),
        Press::NextTrack => media_key(17),
        Press::PreviousTrack => media_key(18),
        // keys, to the app in front: a posted scroll wheel reached the window
        // under the pointer, which scrolled it but drew it only once the
        // pointer moved (a mouse move posted after it did not help)
        Press::ScrollUp => (0..ARROWS).for_each(|_| key_press(KEY_UP)),
        Press::ScrollDown => (0..ARROWS).for_each(|_| key_press(KEY_DOWN)),
        Press::Top => cmd_key(KEY_UP),
        Press::Bottom => cmd_key(KEY_DOWN),
        Press::Enter => key_press(super::KEY_RETURN),
        Press::Undo => cmd_key(layout_key('z', super::KEY_Z)),
    }
}
