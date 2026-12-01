//! Settings' Debug log (`[log] debug`, shared's logging.rs): switched on
//! and off, read on its page, deleted.

use super::Panel;
use blitznir_core::{config::form, lock};
use std::sync::Arc;

impl Panel {
    /// The switch: `[log] debug`.
    pub fn set_debug_log(self: &Arc<Self>, on: bool) {
        // shown at once; the write below says otherwise if it fails
        self.with_ui(|ui| ui.debug_log = on);
        let value = if on { "true" } else { "false" };
        let me = self.clone();
        let write = move || -> Result<String, String> {
            let mut cfg = lock(&me.cfg);
            let field = form::field("log", "debug").ok_or("not in the form")?;
            let text = me.config_get()?; // no file yet: the defaults
            let text = form::set(&text, field, value)?;
            me.config_swap(&mut cfg, &text)
        };
        let me = self.clone();
        let set = move || {
            if let Err(e) = write() {
                log::error!("[log] debug: {e}");
                me.fail(format!("Not saved to config.toml: {e}"));
            }
            let label = me.cfg().log.debug;
            // the editor's copy too: its next save writes it back whole; one
            // with unsaved edits keeps them and gets the key
            me.with_ui(|ui| {
                let field = form::field("log", "debug");
                match (ui.config.dirty, field) {
                    (true, Some(f)) => {
                        if let Ok(t) = form::set(&ui.config.text.text, f, value) {
                            ui.config.text.set(t);
                        }
                    }
                    _ => me.load_config(&mut ui.config),
                }
                ui.debug_log = label;
            });
        };
        if let Err(e) = super::spawn("debug-log", set) {
            log::error!("debug log: {e}");
        }
    }

    /// The debug log's end, for its Settings page ("" if there is none).
    pub fn debug_log_text(&self) -> String {
        blitznir::logging::debug_tail(&self.paths.debug_log()).unwrap_or_default()
    }

    /// Where the debug log's audio clips go, for its page.
    pub fn debug_clips_dir(&self) -> String {
        let dir = blitznir::logging::clips_dir(&self.paths.debug_log());
        dir.display().to_string()
    }

    /// The page's Show: the clips' folder in the file manager.
    pub fn open_debug_clips(&self) {
        let dir = blitznir::logging::clips_dir(&self.paths.debug_log());
        if !dir.is_dir() {
            return self.say("No audio clips yet");
        }
        if let Err(e) = self.platform.open_url(&dir.to_string_lossy()) {
            self.fail(format!("Folder not opened: {e}"));
        }
    }

    /// Delete: the debug log gone.
    pub fn delete_debug_log(&self) {
        match blitznir::logging::debug_clear(&self.paths.debug_log()) {
            Ok(()) => log::info!("debug log deleted"),
            Err(e) => self.fail(format!("Debug log not deleted: {e}")),
        }
    }
}
