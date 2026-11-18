//! The box by the text showing a translation (the quick hotkey's on text
//! no app takes back, the Translate button's): Copy, Write out (from a
//! field, over the selection), Open in Blitznir.

use super::Panel;
use crate::ui::revert::BoxKind;
use blitznir_core::lock;
use std::sync::Arc;

impl Panel {
    /// A translation of text the app cannot take back (a web page), from
    /// the quick hotkey: in the box by the text rather than the whole panel;
    /// false: nowhere to put it (macOS only).
    pub(super) fn offer_translation(self: &Arc<Self>, out: &str) -> bool {
        let (to, writes) = {
            let v = lock(&self.view);
            (v.prev, v.writes)
        };
        let kind = BoxKind::Translation { writes };
        // a model's answer often ends in a newline: no empty line in the box
        cfg!(target_os = "macos") && self.offer(to, "", out.trim(), kind)
    }

    /// The translation box's Write out: its text pasted over the selection
    /// it translates, in the app it came from; the box closes.
    pub fn write_offer(self: &Arc<Self>) {
        let Some(text) = lock(&self.revert).as_ref().map(|o| o.other.clone()) else {
            return;
        };
        self.end_revert(None);
        self.write_out(Some(text));
    }

    /// The translation box's Copy: its text on the clipboard; the box closes.
    pub fn copy_offer(self: &Arc<Self>) {
        let Some(text) = lock(&self.revert).as_ref().map(|o| o.other.clone()) else {
            return;
        };
        self.end_revert(None);
        match self.platform.set_clipboard(&text) {
            Ok(()) => self.tray.flash("Copied"),
            Err(e) => log::error!("copy: {e}"),
        }
    }

    /// The translation box's Open in Blitznir: the panel, on its chat.
    pub fn open_offer(self: &Arc<Self>) {
        self.end_revert(None);
        self.show();
    }
}
