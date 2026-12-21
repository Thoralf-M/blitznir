//! Hands-free's note at the top of the screen (ui/note.rs): what was heard
//! and done ("Spotify → app: Spotify"), or, when nothing came of it, that and
//! the phrases one can say. One at a time: a new note replaces the last.

use super::Panel;
use crate::ui::note::{self, Note, WIDTH};
use blitznir_core::{config::Wake, lock, platform::Rect};
use std::{
    sync::{Arc, atomic::Ordering},
    thread,
    time::Duration,
};

/// Long enough to read a line; a miss's list of phrases longer.
const SHOW: Duration = Duration::from_secs(3);
const SHOW_HELP: Duration = Duration::from_secs(8);
/// "blitz help": long enough to read the list through and try a phrase.
const SHOW_ASKED: Duration = Duration::from_secs(20);
/// Below the menu bar.
const TOP: f64 = 36.0;

impl Panel {
    /// A note; `miss`: nothing came of what was heard, so the phrases show too.
    pub fn note(self: &Arc<Self>, text: &str, miss: bool) {
        self.note_for(text, miss, if miss { SHOW_HELP } else { SHOW });
    }

    /// The help phrase: what can be said, for [`SHOW_ASKED`].
    pub fn help(self: &Arc<Self>) {
        self.note_for("What you can say (\"close\" closes this)", true, SHOW_ASKED);
    }

    /// What was heard, in the command log only: a note at each word was
    /// more in the way than of use (owner).
    pub(super) fn log_command(&self, text: &str) {
        if let Err(e) = self.store.add_command(text) {
            log::error!("command log: {e}");
        }
    }

    fn note_for(self: &Arc<Self>, text: &str, miss: bool, show: Duration) {
        // the log has what came of it, not that it is under way ("Looking for …")
        if !text.ends_with('…') {
            self.log_command(text);
        }
        let help = match miss {
            true => phrases(&self.cfg().wake),
            false => Vec::new(),
        };
        let note = Note {
            text: text.to_owned(),
            help,
            show,
        };
        let h = note.height();
        let mouse = self.platform.mouse();
        let screens = self.on_loop(|ctx| {
            let all = ctx.active_event_loop.available_monitors();
            all.map(|m| crate::zap::screen(&m).1).collect::<Vec<_>>()
        });
        let screens = screens.unwrap_or_default();
        let screen = (mouse.and_then(|m| screens.iter().find(|s| s.contains(m))))
            .or(screens.first())
            .copied()
            .unwrap_or_default();
        let at = Rect {
            x: screen.x + (screen.w - WIDTH) / 2.0,
            y: screen.y + TOP,
            w: WIDTH,
            h,
        };
        let id = self.shots.fetch_add(1, Ordering::SeqCst);
        let me = self.clone();
        drop(self.proxy.post_callback(move |ctx| {
            let win = ctx.launch_window(note::config(me.clone(), note, at));
            let old = lock(&me.note).replace((id, win));
            if let Some((_, old)) = old {
                ctx.windows_mut().remove(&old);
            }
        }));
        let me = self.clone();
        thread::spawn(move || {
            thread::sleep(show);
            let mine = lock(&me.note).take_if(|(n, _)| *n == id);
            if let Some((_, win)) = mine {
                me.close_box(Some(win));
            }
        });
    }
}

impl Panel {
    /// The note away now: its x, the close phrase, or "close" said alone.
    pub fn close_note(&self) {
        let open = lock(&self.note).take();
        if let Some((_, win)) = open {
            self.close_box(Some(win));
        }
    }

    /// The history's Command log page in the band's place, or gone.
    pub fn show_commands(&self, on: bool) {
        lock(&self.view).ui.commands = on;
        self.notify();
    }

    pub fn command_log_text(&self) -> String {
        self.store.command_log()
    }

    pub fn delete_command_log(&self) {
        if let Err(e) = self.store.clear_command_log() {
            self.fail(format!("Command log not deleted: {e}"));
        }
    }
}

/// What can be said hands-free, by the settings' first spellings.
fn phrases(w: &Wake) -> Vec<(String, &'static str)> {
    let first = |p: &str| {
        (blitznir_core::wake::alternatives(p).next()).map_or(String::new(), |a| a.to_string())
    };
    let rows = [
        (format!("{} …", first(&w.wake)), "dictate"),
        (first(&w.stop), "end the dictation"),
        (first(&w.send), "press Return"),
        (first(&w.scratch), "take the last sentence back"),
        (
            format!("{} …", first(&w.edit)),
            "edit the field: \"delete the last word\"",
        ),
        (first(&w.close), "hide Blitznir"),
        (first(&w.switch), "the app before"),
        (first(&w.help), "this list"),
        (
            format!("{} …", first(&w.goto)),
            "app, tab, music, scroll, undo: \"Spotify\", \"runter\", \"undo\"",
        ),
    ];
    rows.into_iter()
        .filter(|(say, _)| !say.trim_end_matches(" …").trim().is_empty())
        .collect()
}
