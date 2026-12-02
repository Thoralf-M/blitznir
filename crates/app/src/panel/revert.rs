//! `[dictation] revert`: once a dictation's rewrite is pasted, the dictation
//! shows in a small box by the text (ui/revert.rs) with Revert; with
//! `rewrite_replaces = false` the dictation stays and the box offers the
//! rewrite instead (Use rewrite), and switches that setting for next time.
//! What is in the app stays: any key, a click outside the box, the next job or
//! [`OFFER`] ends the offer. A click in the box gives it the keyboard (its
//! text can be selected and copied): from then on only a click outside or
//! the box's Esc ends it. Revert selects the rewrite (else backspaces it) and
//! pastes the dictation, so it is offered only while nothing can have moved
//! the cursor. macOS only: Wayland lets no window place itself.

use super::{Panel, fix, spawn};
use crate::ui::revert::{self, BoxKind};
use blitznir_core::{
    lock,
    platform::{Focus, KeyEvent, Rect},
    sky,
    store::Made,
    textproc,
};
use freya::winit::window::WindowId;
use place::{SWITCH_ROW, frame};
pub use place::{box_size, fix_box_size};
use std::{
    sync::{Arc, atomic::Ordering},
    thread,
    time::{Duration, Instant},
};

/// Long enough to read two lines and decide; any key ends it sooner
/// (12 s felt long idle).
const OFFER: Duration = Duration::from_secs(8);
/// The Translate button on a mouse selection (panel/pick.rs): it asks for a
/// glance, not reading, and a selection made to copy should not keep it long.
const PICK_FOR: Duration = Duration::from_secs(5);
/// After ⌘⇧4 and the like, clicks are the screenshot's for this long.
const SHOT: Duration = Duration::from_secs(20);
/// A region screenshot's drag, which a box ending by its time would leave.
const SHOT_DRAG: Duration = Duration::from_secs(5);
/// The open offer.
pub struct Offer {
    pub(super) id: u64,
    /// What the app holds now, and what the box offers in its place.
    there: String,
    pub(super) other: String,
    to: Focus,
    frame: Rect,
    win: Option<WindowId>,
    /// Clicked: the box has the keyboard, and the timer no longer runs.
    held: bool,
    /// A screenshot began then: its region is dragged out with clicks.
    shot: Option<Instant>,
    /// The Translate button on a mouse selection (pick.rs).
    pub(super) pick: bool,
    /// Pressed: we became the active app.
    clicked: bool,
    /// A fix's preview (fix.rs): Some(its id) if it can be confirmed.
    pub(super) fix: Option<Option<u64>>,
}

/// How long a box of `kind` stays without an answer (its ring counts it down).
pub fn box_time(kind: BoxKind, fix: bool) -> Duration {
    match kind {
        BoxKind::Pick => PICK_FOR,
        _ if fix => fix::ANSWER,
        _ => OFFER,
    }
}

impl Panel {
    /// The dictation `original` was replaced by `rewrite` in `to`: offer it back.
    pub(super) fn offer_revert(self: &Arc<Self>, to: Focus, original: &str, rewrite: &str) {
        if cfg!(target_os = "macos") && self.cfg().dictation.revert {
            self.offer(to, rewrite, original, BoxKind::Revert);
        }
    }

    /// `[dictation] rewrite_replaces = false` (macOS): the dictation stays (a
    /// batch one, held back, is pasted now) and the box offers the rewrite.
    pub(super) fn suggest(&self, to: Focus, typed: usize, said: &str, rewrite: &str, made: &Made) {
        if let Err(e) = self.store.add_replacement(rewrite, said, made) {
            log::error!("history: {e}");
        }
        self.hide_and_wait();
        // a live one is typed already: its app only comes back to the front
        let back = if typed == 0 {
            (self.platform.set_clipboard(said)).and_then(|()| self.platform.paste_into(&to))
        } else {
            self.platform.backspace_into(&to, 0)
        };
        if !matches!(back, Ok(true)) {
            log::warn!("dictation rewrite: the dictation's app did not come back: {back:?}");
        }
        let recent = self.store.history();
        self.with_ui(|ui| ui.recent = recent);
        let offered = self
            .me
            .upgrade()
            .is_some_and(|me| me.offer(to, said, rewrite, BoxKind::Suggest));
        if !offered {
            // no place for the box: the rewrite must not end up only in the history
            if let Err(e) = self.platform.set_clipboard(rewrite) {
                log::error!("clipboard: {e}");
            }
            self.tray.flash("Rewrite on the clipboard");
        }
    }

    /// The box over `to`, which holds `there`, offering `other` in its place;
    /// false: nowhere to put it (neither the text's bounds nor the mouse).
    pub(super) fn offer(
        self: &Arc<Self>,
        to: Focus,
        there: &str,
        other: &str,
        kind: BoxKind,
    ) -> bool {
        self.offer_box(to, (there, other), kind, None)
    }

    /// [`Panel::offer`]; `fix`: a fix's preview (fix.rs), its id if it
    /// can be confirmed, drawn by ui/fix.rs.
    pub(super) fn offer_box(
        self: &Arc<Self>,
        to: Focus,
        (there, other): (&str, &str),
        kind: BoxKind,
        fix: Option<(Option<u64>, crate::ui::fix::Preview)>,
    ) -> bool {
        // where the effect aims: a field or a window is no place for a box
        // by the text, the mouse in it, which just selected the text, is
        let mouse = self.platform.mouse();
        let pick = kind == BoxKind::Pick; // the button goes just above the pointer
        let text = (!pick)
            .then(|| sky::aim(lock(&self.view).bounds, mouse).map(|(r, _)| r))
            .flatten();
        let screens = self.on_loop(|ctx| {
            let all = ctx.active_event_loop.available_monitors();
            all.map(|m| crate::zap::screen(&m).1).collect::<Vec<_>>()
        });
        let fix_id = fix.as_ref().map(|(id, _)| *id);
        let (fix_box, sized) = match &fix {
            Some((_, p)) => (true, p.text()),
            None => (false, other.to_string()),
        };
        let (w, h) = box_size(kind, &sized);
        let d = self.cfg().dictation;
        // the switch is the automatic rewrite's: a clicked one always replaces
        let auto = matches!(kind, BoxKind::Revert | BoxKind::Suggest) && d.rewrite_auto;
        let replaces = auto.then_some(d.rewrite_replaces);
        let size = match fix_box {
            true => place::fix_box_size(&sized),
            false => (w, if auto || pick { h } else { h - SWITCH_ROW }),
        };
        let Some(frame) = frame(size, text, mouse, &screens.unwrap_or_default()) else {
            return false;
        };
        let id = self.shots.fetch_add(1, Ordering::SeqCst);
        let offer = Offer {
            id,
            there: there.into(),
            other: other.into(),
            to,
            frame,
            win: None,
            held: false,
            shot: None,
            pick,
            clicked: false,
            fix: fix_id,
        };
        let old = {
            let mut slot = lock(&self.revert);
            // a fix's box stays over the dictation's own offers (its Rewrite)
            if offer.fix.is_none() && slot.as_ref().is_some_and(|o| o.fix.is_some()) {
                return false;
            }
            slot.replace(offer)
        }; // let go before drop_fix locks
        if let Some(old) = old {
            match old.fix {
                // its box gone unanswered; its own next box goes on with it
                Some(Some(fix)) if fix_id != Some(Some(fix)) => self.drop_fix(Some(fix)),
                _ => {}
            }
            self.close_box(old.win);
        }
        self.platform.show_quietly(); // the paste hid our windows
        let shown = revert::Shown {
            text: other.to_string(),
            kind,
            replaces,
        };
        let me = self.clone();
        drop(self.proxy.post_callback(move |ctx| {
            let win = ctx.launch_window(match fix {
                Some((_, preview)) => crate::ui::fix::config(me.clone(), preview, frame),
                None => revert::config(me.clone(), shown, frame),
            });
            match lock(&me.revert).as_mut() {
                Some(o) if o.id == id => o.win = Some(win),
                _ => drop(ctx.windows_mut().remove(&win)), // ended before it showed
            }
        }));
        self.time_box(id, kind, fix_box);
        log::info!("revert offered at {:.0}, {:.0}", frame.x, frame.y);
        true
    }

    /// The box `id` ends by itself after its time, unless it was clicked.
    fn time_box(&self, id: u64, kind: BoxKind, fix: bool) {
        let me = self.me.clone();
        let timer = move || {
            thread::sleep(box_time(kind, fix));
            // a screenshot being taken: the box stays in it
            let shot = me.upgrade().and_then(|me| lock(&me.revert).as_ref()?.shot);
            if let Some(left) = shot.and_then(|t| SHOT_DRAG.checked_sub(t.elapsed())) {
                thread::sleep(left);
            }
            // a pressed button may still be held down: its release translates
            let held = |me: &Panel| {
                (lock(&me.revert).as_ref()).is_some_and(|o| o.held || o.pick && o.clicked)
            };
            if let Some(me) = me.upgrade()
                && !held(&me)
            {
                me.end_revert(Some(id));
            }
        };
        if let Err(e) = spawn("revert-offer", timer) {
            log::warn!("revert: {e}");
        }
    }

    /// Every key and click the listener hears (none of ours): a key or a
    /// click outside the box keeps the rewrite.
    pub fn saw(&self, ev: KeyEvent) {
        if self.recorded(ev) {
            return; // a Settings hotkey field took it
        }
        if let Some(me) = self.me.upgrade() {
            me.heard(ev); // the mouse selections' button (pick.rs)
        }
        let mut offer = lock(&self.revert);
        let Some(o) = offer.as_mut() else {
            return;
        };
        let ends = match ev {
            KeyEvent::Other | KeyEvent::FKey(_) => !o.held, // held: typed into the box
            KeyEvent::Click => {
                let hit = self.platform.mouse().is_some_and(|m| o.frame.contains(m));
                // a screenshot's drag that starts on the box pins nothing either
                let shooting = o.shot.is_some_and(|t| t.elapsed() < SHOT);
                // nothing in the button's box to read: a press must not pin it
                (o.held, o.clicked) = (o.held || hit && !o.pick && !shooting, hit); // outside: another app's

                !hit && !shooting
            }
            // a screenshot of the box: it stays through the region's drag
            // (time_box), then ends as ever; held, it stayed for good at "0 s"
            KeyEvent::Screenshot => {
                o.shot = Some(Instant::now());
                false
            }
            KeyEvent::Modifier { .. } | KeyEvent::Reset | KeyEvent::Selected => false,
        };
        drop(offer);
        if ends {
            self.end_revert(None);
        }
    }

    /// End the offer (`id`: only that one, for its timer); the rewrite stays.
    pub fn end_revert(&self, id: Option<u64>) {
        self.end_offer(id, false);
    }

    /// [`Panel::end_revert`]; `now`: a pressed Translate button's app is
    /// back in front when this returns (else soon after).
    pub(super) fn end_offer(&self, id: Option<u64>, now: bool) {
        let mut offer = lock(&self.revert);
        let Some(o) = offer.take_if(|o| id.is_none_or(|id| o.id == id)) else {
            return;
        };
        drop(offer);
        if o.pick && o.clicked {
            self.unpick(o.to, now);
        }
        if let Some(Some(fix)) = o.fix {
            self.drop_fix(Some(fix)); // gone unanswered: cancelled
        }
        if o.fix == Some(None) && lock(&self.fix_listening).is_some() {
            self.fix_dropped
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
        self.close_box(o.win);
    }

    /// The box's Esc or its x: it may have had the keyboard, which goes back to the app.
    pub fn keep_rewrite(self: &Arc<Self>) {
        let Some(to) = lock(&self.revert).as_ref().map(|o| o.to) else {
            return;
        };
        self.end_revert(None);
        let me = self.clone();
        let back = move || {
            // no characters: only the app brought back to the front
            if let Err(e) = me.platform.backspace_into(&to, 0) {
                log::warn!("revert: back to the app: {e}");
            }
        };
        if let Err(e) = spawn("revert-keep", back) {
            log::warn!("revert: {e}");
        }
    }

    /// The open offer ended by its own button: what the app holds, and where.
    pub(super) fn take_offer(&self) -> Option<(String, Focus)> {
        let offer = lock(&self.revert).take()?;
        self.close_box(offer.win);
        Some((offer.there, offer.to))
    }

    /// The open box if it is fix `id`'s preview, ended by its answer: what
    /// the app holds, what replaces it, and where.
    pub(super) fn take_fix(&self, id: Option<u64>) -> Option<(String, String, Focus)> {
        let offer = lock(&self.revert).take_if(|o| o.fix == Some(id))?;
        self.close_box(offer.win);
        Some((offer.there, offer.other, offer.to))
    }

    pub(super) fn close_box(&self, win: Option<WindowId>) {
        if let Some(win) = win {
            drop(self.proxy.post_callback(move |ctx| {
                ctx.windows_mut().remove(&win);
            }));
        }
    }

    /// The box's switch: `[dictation] rewrite_replaces` in config.toml.
    pub fn set_rewrite_replaces(self: &Arc<Self>, on: bool) {
        self.write_key(("dictation", "rewrite_replaces"), on);
    }

    /// The box's Revert or Use rewrite: what the app holds is taken back and
    /// the other text pasted in its place.
    pub fn revert(self: &Arc<Self>) {
        let Some(offer) = lock(&self.revert).take() else {
            return;
        };
        self.close_box(offer.win);
        drop(self.last.take()); // Undo last replace would undo the wrong paste
        self.tray.refresh();
        let me = self.clone();
        let undo = move || {
            let n = textproc::backspaces(&offer.there);
            let back = me.platform.backspace_into(&offer.to, n).and_then(|ok| {
                me.platform.set_clipboard(&offer.other)?;
                Ok(ok && me.platform.paste_into(&offer.to)?)
            });
            match back {
                Ok(true) => log::info!("revert: {n} chars swapped for the box's text"),
                Ok(false) => me.tray.flash("Not swapped: the text is on the clipboard"),
                Err(e) => {
                    log::error!("revert: {e}");
                    me.tray.flash("Revert failed: see blitznir.log");
                }
            }
        };
        if let Err(e) = spawn("revert", undo) {
            log::error!("revert: {e}");
        }
    }
}

mod place;
#[cfg(test)]
mod tests;
