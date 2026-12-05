//! macOS: CoreGraphics events, NSPasteboard, Accessibility.

mod backspace;
mod caret;
mod focus;
mod grants;
mod keys;
mod osa;
mod pinch;
mod tap;
mod window;

use backspace::utf16_chunks;
use blitznir_core::{
    Error, Result,
    platform::{Bounds, CopyToken, Focus, KeyEvent, Platform, Rect},
};
use focus::{
    bring_front, editable, frontmost, nothing_selected, ours_active, selection_bounds, yield_to,
};
pub use grants::{PERMISSIONS, permission_help};
use grants::{may_post, request_permissions};
use keys::{cmd_key, key_press, layout_key, post_marked};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSPasteboard, NSPasteboardTypePNG,
    NSPasteboardTypeString, NSPasteboardTypeTIFF,
};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
    CGEventType,
};
use objc2_foundation::{NSData, NSDictionary, NSString};
use std::{
    path::Path,
    process::{Child, Command},
    sync::mpsc::Sender,
    thread,
    time::{Duration, Instant},
};
pub use window::{no_title_bar_zoom, set_frame, visible_frame};

/// kCGEventSourceUserData on every event we post, so our own tap skips them.
const MARK: i64 = 0x424C_5A52; // "BLZR"
const KEY_C: u16 = 8;
const KEY_V: u16 = 9;
/// Where US keyboards have Z; [`layout_key`] finds it on the one in use.
const KEY_Z: u16 = 6;
const KEY_DELETE: u16 = 51;
const KEY_RETURN: u16 = 36;
const KEY_TAB: u16 = 48;
const KEY_LEFT_CMD: u16 = 55;
/// NX_DEVICELCMDKEYMASK: a real ⌘ press sets it next to the generic flag.
const DEVICE_LEFT_CMD: u64 = 0x08;
pub struct Mac;

/// Re-activate `f`; false: it never came to the front.
fn front(f: &Focus) -> bool {
    let Some(pid) = f.0 else {
        return false;
    };
    yield_to(pid);
    if !bring_front(pid) {
        log::warn!("pid {pid} never came back to the front");
        return false;
    }
    thread::sleep(Duration::from_millis(120)); // let its window become key
    true
}

/// Re-activate `f` and send ⌘`key` there; false: it never came to the front.
fn cmd_into(f: &Focus, key: impl FnOnce() -> u16) -> Result<bool> {
    if !front(f) {
        return Ok(false);
    }
    cmd_key(key());
    Ok(true)
}

/// Never type while the user holds a modifier: the app would see shortcuts.
fn wait_released(max: Duration) -> bool {
    let mods = CGEventFlags::MaskCommand
        | CGEventFlags::MaskAlternate
        | CGEventFlags::MaskControl
        | CGEventFlags::MaskShift;
    let end = Instant::now() + max;
    while CGEventSource::flags_state(CGEventSourceStateID::CombinedSessionState).intersects(mods) {
        if Instant::now() > end {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
    true
}

/// NSPasteboard is main-thread only: from any other thread AppKit traps
/// ("mutated while enumerated") beside Freya's own clipboard reads. On the
/// main thread this runs inline.
fn on_pasteboard<T: Send>(f: impl FnOnce(&NSPasteboard) -> T + Send) -> T {
    dispatch2::run_on_main(move |_| f(&NSPasteboard::generalPasteboard()))
}

fn clipboard_text() -> Option<String> {
    on_pasteboard(|pb| {
        // SAFETY: reading an immutable AppKit constant.
        let kind = unsafe { NSPasteboardTypeString };
        pb.stringForType(kind).map(|s| s.to_string())
    })
}

/// `line` (no line break) as typed characters, ≤ 16 UTF-16 units an event.
fn type_line(line: &str) {
    for chunk in utf16_chunks(line) {
        for down in [true, false] {
            let Some(ev) = CGEvent::new_keyboard_event(None, 0, down) else {
                continue;
            };
            // SAFETY: pointer + length describe `chunk`, alive for the call.
            unsafe {
                CGEvent::keyboard_set_unicode_string(Some(&ev), chunk.len() as _, chunk.as_ptr())
            };
            post_marked(&ev, CGEventFlags::empty());
        }
        thread::sleep(Duration::from_millis(2));
    }
}

impl Platform for Mac {
    fn listen(&self, tx: Sender<KeyEvent>) -> Result<()> {
        request_permissions();
        tap::spawn(tx)
    }

    fn type_text(&self, s: &str) -> Result<()> {
        if !may_post() {
            return Err(Error::Platform(
                "cannot type: grant Accessibility in System Settings → Privacy & Security".into(),
            ));
        }
        wait_released(Duration::from_secs(2));
        // a "\n" inside a typed string is dropped or mangled (Chrome lost one
        // of three in a line-per-word edit): each line break is a real
        // ⇧Return, which breaks the line in editors and chat boxes alike
        // without sending the message
        for (i, line) in s.split('\n').enumerate() {
            if i > 0 {
                keys::shift_return();
            }
            type_line(line);
        }
        Ok(())
    }

    fn backspace(&self, n: usize) -> Result<()> {
        for _ in 0..n {
            key_press(KEY_DELETE);
        }
        Ok(())
    }

    fn wait_modifiers_released(&self) {
        wait_released(Duration::from_secs(2));
    }

    fn focused_app(&self) -> Focus {
        Focus(frontmost())
    }

    fn focused_editable(&self, f: &Focus) -> Option<bool> {
        f.0.and_then(editable)
    }

    /// No other app in front (ours is, or none): no ⌘C, since it would land
    /// in our own window. That counts as nothing selected. Nor when the
    /// focused text field says its selection is empty: a ⌘C would change
    /// nothing, and finish_copy would wait its whole timeout to learn that.
    fn begin_copy(&self) -> CopyToken {
        let Some(pid) = frontmost() else {
            return CopyToken::NONE;
        };
        if nothing_selected(pid) {
            log::info!("nothing selected (the focused text field says so): no ⌘C");
            return CopyToken::NONE;
        }
        let before = on_pasteboard(|pb| pb.changeCount());
        cmd_key(KEY_C);
        CopyToken(before as i64)
    }

    /// The counter is the only honest signal: an unchanged one means nothing
    /// was selected, while the string would be whatever was copied before.
    fn finish_copy(&self, t: CopyToken) -> Option<String> {
        if !t.sent() {
            return None;
        }
        let end = Instant::now() + Duration::from_millis(1500);
        let count = || on_pasteboard(|pb| pb.changeCount()) as i64;
        while count() == t.0 && Instant::now() < end {
            thread::sleep(Duration::from_millis(30));
        }
        (count() != t.0).then(clipboard_text).flatten()
    }

    fn selection_bounds(&self, f: &Focus) -> Option<Bounds> {
        f.0.and_then(selection_bounds)
    }

    fn selected_text(&self, f: &Focus) -> Option<String> {
        f.0.and_then(focus::selected_text)
    }

    fn caret(&self, f: &Focus) -> Option<Rect> {
        f.0.and_then(caret::line)
    }

    fn text_before_caret(&self, f: &Focus) -> Option<String> {
        f.0.and_then(caret::text_before)
    }

    /// A null event's location: global points from the main screen's top left.
    fn mouse(&self) -> Option<(f64, f64)> {
        CGEvent::new(None)
            .map(|ev| CGEvent::location(Some(&ev)))
            .map(|p| (p.x, p.y))
    }

    fn set_clipboard(&self, s: &str) -> Result<()> {
        let set = on_pasteboard(|pb| {
            pb.clearContents();
            // SAFETY: reading an immutable AppKit constant.
            let kind = unsafe { NSPasteboardTypeString };
            pb.setString_forType(&NSString::from_str(s), kind)
        });
        if set {
            Ok(())
        } else {
            Err(Error::Platform("the pasteboard refused the text".into()))
        }
    }

    /// PNG as it is; TIFF (what Preview and most browsers copy) re-encoded.
    fn clipboard_image(&self) -> Option<Vec<u8>> {
        on_pasteboard(|pb| {
            // SAFETY: reading immutable AppKit constants.
            let (png, tiff) = unsafe { (NSPasteboardTypePNG, NSPasteboardTypeTIFF) };
            if let Some(data) = pb.dataForType(png) {
                return Some(data.to_vec());
            }
            let tiff = pb.dataForType(tiff)?;
            let rep = NSBitmapImageRep::imageRepWithData(&tiff)?;
            // SAFETY: an empty properties dictionary is of every key and value type.
            let data = unsafe {
                rep.representationUsingType_properties(
                    NSBitmapImageFileType::PNG,
                    &NSDictionary::new(),
                )
            };
            data.map(|d| d.to_vec())
        })
    }

    fn set_clipboard_image(&self, png: &[u8]) -> Result<()> {
        let png = png.to_vec();
        let set = on_pasteboard(move |pb| {
            let data = NSData::with_bytes(&png);
            pb.clearContents();
            // SAFETY: reading an immutable AppKit constant.
            pb.setData_forType(Some(&data), unsafe { NSPasteboardTypePNG })
        });
        set.then_some(())
            .ok_or_else(|| Error::Platform("the pasteboard refused the image".into()))
    }

    fn paste_into(&self, f: &Focus) -> Result<bool> {
        cmd_into(f, || KEY_V)
    }

    fn refocus(&self, f: &Focus) -> bool {
        front(f)
    }

    fn select_all(&self, f: &Focus) -> Result<bool> {
        cmd_into(f, || layout_key('a', 0)) // 0: the ANSI A key
    }

    fn output_volume(&self) -> Option<f32> {
        osa::volume()
    }

    fn set_output_volume(&self, volume: f32) -> Result<bool> {
        osa::set_volume(volume)
    }

    fn places(&self) -> blitznir_core::places::Places {
        osa::places()
    }

    fn go_to(&self, place: &blitznir_core::places::Place) -> Result<bool> {
        osa::go_to(place)
    }

    /// ⌘Tab, the switcher's one step: whatever is in front, ours included.
    fn switch_app(&self) -> Result<bool> {
        cmd_key(KEY_TAB);
        Ok(true)
    }

    fn watch_pinch(&self, on: Box<dyn Fn(f32)>) -> Box<dyn std::any::Any> {
        pinch::watch(on)
    }

    fn undo(&self, f: &Focus) -> Result<bool> {
        cmd_into(f, || layout_key('z', KEY_Z))
    }

    fn send(&self, f: &Focus) -> Result<bool> {
        if !(f.0.is_none() && ours_active() || front(f)) {
            return Ok(false);
        }
        wait_released(Duration::from_secs(2));
        key_press(KEY_RETURN);
        Ok(true)
    }

    fn show_quietly(&self) {
        focus::show_quietly();
    }

    /// Nothing read at the start: the layout is the system's, asked each time.
    fn configure(&self, _cfg: &blitznir_core::config::Config) {}

    /// AppKit tells the windows itself.
    fn prefers_dark(&self) -> Option<bool> {
        None
    }

    /// Backspace in every app, not a selection: backspace.rs says why.
    fn backspace_into(&self, f: &Focus, n: usize) -> Result<bool> {
        Ok(backspace::backspace(f, n))
    }

    fn capture(&self, cmd: &str, out: &Path) -> Result<bool> {
        super::run_capture(cmd, out)
    }

    fn open_url(&self, url: &str) -> Result<()> {
        super::spawn_reaped("/usr/bin/open", url)
    }

    fn play_sound(&self, path: &Path) -> Result<Option<Child>> {
        let child = Command::new("/usr/bin/afplay").arg(path).spawn()?;
        Ok(Some(child))
    }

    fn missing_permissions(&self) -> Vec<&'static str> {
        grants::missing()
    }
}

#[cfg(test)]
mod tests;
