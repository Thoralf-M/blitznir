//! Hands-free's orders to the panel: the edit phrase on a field that hides
//! its text selects all of it and opens the rewrite on it, its instruction
//! dictated; a send closes the dictation's rewrite box; the agent and stop
//! phrases go to agent.rs. And the tray's Hands-free switch.

use super::{Mode, Panel};
use blitznir::hands::Order;
use blitznir_core::lock;
use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

/// The dictation types into the window in front: ours is waited for this long.
const FRONT_WAIT: Duration = Duration::from_secs(1);
/// A select all lands in its app before the panel's ⌘C asks for it.
const SELECT_SETTLE: Duration = Duration::from_millis(150);

impl Panel {
    /// Hands-free's orders; for the edit and agent phrases, whether the
    /// rewrite or the agent's chat is in front to dictate into.
    pub fn order(self: &Arc<Self>, o: Order) -> bool {
        match o {
            Order::Agent => self.open_agent(),
            Order::Edit => self.open_edit(),
            Order::Stop => {
                self.stop_agent();
                false
            }
            Order::Sent => {
                self.sent_out();
                false
            }
            Order::Submit => self.submit_said(),
            // "blitz close": the panel and any box away; the app keeps listening
            Order::Close => {
                self.close_note();
                self.end_revert(None);
                self.hide();
                false
            }
            Order::CloseNote => {
                self.close_note();
                false
            }
            Order::Help => {
                self.help();
                false
            }
            Order::Goto(words) => {
                self.goto(words);
                false
            }
            Order::Heard(what) => {
                self.note(&what, false);
                false
            }
        }
    }

    /// The edit phrase: all of the app in front selected, then the panel's
    /// rewrite open on it, its instruction to dictate; whether it is in front.
    fn open_edit(self: &Arc<Self>) -> bool {
        if lock(&self.view).job.busy() {
            log::info!("edit: a job runs; no rewrite");
            return false;
        }
        let app = self.platform.focused_app();
        if !matches!(self.platform.select_all(&app), Ok(true)) {
            log::info!("edit: the app in front did not take a select all");
            return false;
        }
        thread::sleep(SELECT_SETTLE);
        self.open_now(Mode::Rewrite, None); // copies the selection, as the hotkey does
        self.wait_front()
    }

    /// The send phrase with the panel up in front ("blitz edit" opened its
    /// rewrite and dictated the instruction, or the agent's chat): what
    /// Return in its composer does, run here. A Return posted to our own
    /// window did not reach the composer: "blitz send" showed "Sent" and
    /// left the rewrite unrun. False: another app has the keys (macOS names
    /// it; elsewhere only the window's focus tells), or a job runs.
    fn submit_said(self: &Arc<Self>) -> bool {
        let (shown, busy) = {
            let v = lock(&self.view);
            (v.ui.shown, v.job.busy())
        };
        let ours = self.window_focused()
            || cfg!(target_os = "macos") && self.platform.focused_app().0.is_none();
        if !shown || busy || !ours {
            return false;
        }
        log::info!("panel: the send phrase runs the composer's Return");
        self.submit();
        true
    }

    /// Ours in front within [`FRONT_WAIT`] (Wayland says nothing of focus:
    /// the window just made has it).
    pub(super) fn wait_front(&self) -> bool {
        let until = Instant::now() + FRONT_WAIT;
        while !self.window_focused() {
            if Instant::now() >= until {
                return cfg!(target_os = "linux");
            }
            thread::sleep(Duration::from_millis(50));
        }
        true
    }

    /// The tray's Hands-free: `[wake] enabled`.
    pub fn hands_free(&self) -> bool {
        self.cfg().wake.enabled
    }

    pub fn set_hands_free(self: &Arc<Self>, on: bool) {
        self.write_key(("wake", "enabled"), on);
    }
}
