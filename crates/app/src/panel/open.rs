//! An open of the panel: the selection copied from the app in front (or a
//! preset), the view reset, the window shown.

use super::*;

impl Panel {
    /// The rewrite or chat hotkey, the tray, `BLITZNIR_OPEN_PANEL`: `preset`
    /// stands in for the selection; None copies it from the app in front.
    pub fn open(self: &Arc<Self>, mode: Mode, preset: Option<String>) {
        let me = self.clone();
        if let Err(e) = spawn("panel-open", move || me.open_now(mode, preset)) {
            log::error!("cannot open the panel: {e}");
        }
    }

    pub(super) fn open_now(self: &Arc<Self>, mode: Mode, preset: Option<String>) {
        let settings = mode == Mode::Settings;
        if !settings && self.window_focused() {
            self.show(); // in front already: nothing to copy
            return;
        }
        self.cancel(); // its paste target is about to change
        // both BEFORE our window shows: the app in front gets the ⌘C
        let prev = self.platform.focused_app();
        let preset = if settings {
            Some(String::new())
        } else {
            preset
        };
        let copy = preset.is_none().then(|| self.platform.begin_copy());
        // Pick: Chat when the app in front says nothing is selected (no ⌘C
        // went out), decided now so Rewrite never shows first; else once the
        // copy came back empty
        let pick = mode == Mode::Pick;
        let mode = match mode {
            Mode::Pick if copy.is_some_and(|t| !t.sent()) => Mode::Chat,
            Mode::Pick => Mode::Rewrite,
            m => m,
        };
        let opened = self.reset(mode, prev, preset.clone());
        self.list_models();
        if copy.is_some() {
            thread::sleep(COPY_HEAD_START);
        }
        self.show();
        let text = match copy {
            Some(t) => self.platform.finish_copy(t).unwrap_or_default(),
            None => preset.unwrap_or_default(),
        };
        let editable = self.platform.focused_editable(&prev);
        // where the paste will land; the previous app answers from the background
        let bounds = (!settings)
            .then(|| self.platform.selection_bounds(&prev))
            .flatten()
            .filter(|b| b.fits(&text)); // else the mouse, by the text it just selected
        {
            let mut v = lock(&self.view);
            // a newer open, quick action or dictation has its own selection
            if v.copying != opened {
                return;
            }
            v.copying = 0;
            v.ui.chatting |= pick && text.trim().is_empty();
            v.ui.selection = Some(text.clone());
            v.ui.editable = editable;
            v.bounds = bounds;
        }
        self.notify();
        log::info!(
            "panel: {} chars selected, editable {editable:?}, previous app {:?}",
            text.chars().count(),
            prev.0
        );
    }

    /// A fresh open: forget the last one's view. The open's number.
    fn reset(&self, mode: Mode, prev: Focus, selection: Option<String>) -> u64 {
        self.end_revert(None);
        let cfg = self.cfg();
        let state = self.store.state();
        let (recent, chats) = (self.store.history(), self.rows());
        let mut v = lock(&self.view);
        (v.prev, v.bounds) = (prev, None);
        v.chat = Chat::new();
        (v.quick, v.pending, v.dictation) = (false, None, None);
        let ui = &mut v.ui;
        ui.opened += 1;
        (ui.chatting, ui.settings) = (mode == Mode::Chat, mode == Mode::Settings);
        ui.form_error = None;
        (ui.selection, ui.editable, ui.busy) = (selection, None, None);
        (ui.streaming, ui.recent, ui.chats) = (None, recent, chats);
        ui.status.clear();
        ui.preview.clear();
        ui.images.clear();
        ui.composer.set("");
        ui.restore(state, &cfg);
        let opened = ui.opened;
        v.copying = opened;
        if mode == Mode::Settings {
            self.load_config(&mut v.ui.config);
            v.ui.debug_log = cfg.log.debug;
        }
        self.sync_chat(&mut v);
        drop(v);
        self.notify();
        opened
    }

    /// Ask every endpoint (up to 5 s), on a thread of its own. A list for
    /// servers config.toml no longer names is dropped: the save that
    /// changed them asked again, and that list may be in first.
    pub(super) fn list_models(self: &Arc<Self>) {
        let me = self.clone();
        let spawned = spawn("models", move || {
            let cfg = me.cfg();
            let listings = me.block_on(me.client.list_models(&cfg));
            let now = me.cfg();
            if (&now.endpoints, &now.llm) != (&cfg.endpoints, &cfg.llm) {
                return;
            }
            let mut current = me.store.state();
            // the server switched to another model: the pick follows it
            if let Some(model) = blitznir_core::llm::served_instead(&listings, &current) {
                log::info!(
                    "model: {model} on {}, the only one it serves",
                    current.endpoint
                );
                if me.store.update_state(|s| s.model = model.clone()).is_ok() {
                    current.model = model;
                }
            }
            let rows = super::settings::rows(listings, &current, &cfg);
            me.with_ui(|ui| {
                ui.models = rows;
                ui.picked = (current.endpoint, current.model);
            });
        });
        if let Err(e) = spawned {
            log::error!("cannot list the models: {e}");
        }
    }
}
