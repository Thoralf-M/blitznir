//! The arrows in the sidebar: Up and Down open the row above or below, as
//! a press on it does, and scroll its list just enough to show it. The
//! chats, Dictations and Replacements step as one sequence, in the order
//! they show: Down from the last chat opens the first History row, Down
//! from the last dictation the first replacement; a folded list, folded
//! History and rows a search hides are skipped; at the very first or last
//! row nothing happens. A step goes from the open row, or from a
//! Tab-focused one the arrow came through. The chats and History each
//! have a holder of the key focus, which it takes after a press on one of
//! its rows (or Tab on one) and as a step opens one, so the next arrow goes
//! on from there; a field keeps its own arrows. No ScrollView here scrolls
//! by an arrow: with a row focused, Freya 0.5.2 both scrolled it a fifth
//! of the view and, for the arrow's focus request that moved nothing,
//! scrolled the row back into view at the top (fixed upstream in
//! freya-rs/freya#2616). A key that writes goes to the composer
//! (ui/typing.rs); the rest keep their meaning.

use super::{
    super::typing::{self, TypeTo},
    room,
};
use crate::panel::{
    Panel,
    view::{self, Ui},
};
use blitznir_core::{nav, store::HistoryItem};
use freya::prelude::*;
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

/// The lists, as they show: the chats, Dictations, Replacements.
const LISTS: usize = 3;
/// History's two lists' rows, with their index in the history, and which
/// of them are open.
type Lists<'a> = ([&'a [(usize, &'a HistoryItem)]; 2], [bool; 2]);

/// A chat row's key.
pub(super) fn chat_key(id: &str) -> String {
    format!("c{id}")
}

/// A history row's key, by its index in the history.
pub(super) fn history_key(i: usize) -> String {
    format!("h{i}")
}

/// The holders' key focus (the chats', History's), each list's scroll, and
/// where the last frame laid out each row (its top and height in the
/// window, by key).
#[derive(Clone)]
pub(super) struct Steps {
    ids: [AccessibilityId; 2],
    scroll: [ScrollController; LISTS],
    rows: Rc<RefCell<HashMap<String, (f32, f32)>>>,
    /// The Tab-focused row an arrow came through: the step goes from it.
    from: Rc<RefCell<Option<String>>>,
    /// The row last pressed or stepped to: of two equal history rows, the
    /// one read.
    last: Rc<RefCell<Option<String>>>,
    /// Where typing goes (ui/typing.rs).
    type_to: TypeTo,
}

pub(super) fn use_steps() -> Steps {
    Steps {
        ids: [(); 2].map(|()| use_a11y()),
        scroll: [(); LISTS].map(|()| use_scroll_controller(ScrollConfig::default)),
        rows: use_hook(|| Rc::new(RefCell::new(HashMap::new()))),
        from: use_hook(|| Rc::new(RefCell::new(None))),
        last: use_hook(|| Rc::new(RefCell::new(None))),
        type_to: use_consume::<TypeTo>(),
    }
}

/// The rows the arrows step through, in order, each with its list; the
/// open one; and how to open one.
#[derive(Clone)]
pub(super) struct Seq {
    shown: Rc<Vec<(String, usize)>>,
    open: Option<String>,
    panel: Arc<Panel>,
    laid: Rc<room::Laid>,
    busy: bool,
    composing: bool,
}

impl Seq {
    fn go(&self, key: &str) {
        match key.split_at(1) {
            ("c", id) => self.panel.open_chat(id),
            (_, i) => i
                .parse()
                .into_iter()
                .for_each(|i| self.panel.open_recent(i)),
        }
    }

    /// A list's height from the last frame.
    fn view(&self, n: usize) -> f32 {
        match n {
            0 => self.laid.chats.get(),
            n => self.laid.lists[n - 1].get(),
        }
    }
}

/// The holder of list `n`'s rows: the chats' (0) or History's (1).
fn holder_of(n: usize) -> usize {
    n.min(1)
}

impl Steps {
    /// The scroll of History's list `n` (Dictations 0, Replacements 1).
    pub fn history_scroll(&self, n: usize) -> ScrollController {
        self.scroll[n + 1]
    }

    /// A press on the row keyed `key`: its holder takes the keys.
    pub fn pressed(&self, key: &str) {
        self.last.replace(Some(key.to_string()));
        self.from.replace(None);
        take_keys(self.ids[usize::from(key.starts_with('h'))]);
    }

    /// The row keyed `key`, its place noted as it is laid out, and a key
    /// through it (it has the focus) noted for the holder.
    pub fn row(&self, key: &str, row: Element) -> Element {
        let (rows, key) = (self.rows.clone(), key.to_string());
        let (from, through) = (self.from.clone(), key.clone());
        rect()
            // by the row's id: its hover and focus stay with it as rows come
            // and go above it
            .key(&key)
            .width(Size::fill())
            // only the keys the holder takes: the ScrollView keeps Page
            // Up/Down, Home and End, and a stale one would stay
            .on_key_down(move |e: Event<KeyboardEventData>| {
                if arrow(&e).is_some() || typing::writes(&e) {
                    from.replace(Some(through.clone()));
                }
            })
            .on_sized(move |e: Event<SizedEventData>| {
                let at = (e.area.min_y(), e.area.height());
                rows.borrow_mut().insert(key.clone(), at);
            })
            .child(row)
            .into_element()
    }

    /// The sequence: `chats` the shown chats' ids, then History's open
    /// lists' rows; the open chat or the history row read.
    pub fn seq(
        &self,
        (panel, ui): (&Arc<Panel>, &Ui),
        chats: Vec<String>,
        (rows, shows): Lists,
        laid: &Rc<room::Laid>,
    ) -> Seq {
        let reading = ui.about.as_ref().filter(|_| view::viewing(ui));
        let last = self
            .last
            .borrow()
            .as_ref()
            .and_then(|k| k[1..].parse().ok());
        let last = last.filter(|i: &usize| ui.recent.get(*i) == reading);
        let read = reading.and_then(|h| last.or_else(|| ui.recent.iter().position(|r| r == h)));
        let chat = (ui.chatting && !view::viewing(ui)).then(|| chat_key(&ui.chat_id));
        let history = (0..2).filter(|n| shows[*n]);
        let history =
            history.flat_map(|n| rows[n].iter().map(move |(i, _)| (history_key(*i), n + 1)));
        let shown = chats.iter().map(|id| (chat_key(id), 0)).chain(history);
        Seq {
            shown: Rc::new(shown.collect()),
            open: chat.or(read.map(history_key)),
            panel: panel.clone(),
            laid: laid.clone(),
            busy: ui.busy.is_some(), // no open then: nor a scroll
            composing: !ui.settings, // Settings has no composer
        }
    }

    /// The chat list's holder, round its `rows`.
    pub fn chats(&self, seq: &Seq, rows: Vec<Element>) -> Rect {
        let list = room::chats_list(rows, &seq.laid, self.scroll[0]);
        self.holder(0, seq).height(Size::flex(1.0)).child(list)
    }

    /// History's holder, round its `lists` (its headings and lists).
    pub fn history(&self, seq: &Seq, lists: Rect) -> Rect {
        self.holder(1, seq).child(lists)
    }

    /// Holder `h`, its keys: the arrows over `seq`, typing to the composer.
    fn holder(&self, h: usize, seq: &Seq) -> Rect {
        let (seq, ids, mut scroll, rows) = (seq.clone(), self.ids, self.scroll, self.rows.clone());
        let (from, last, type_to) = (self.from.clone(), self.last.clone(), self.type_to.clone());
        let keys = move |e: Event<KeyboardEventData>| {
            // from a row, or the holder itself; a heading's button keeps its keys
            let from = from.borrow_mut().take();
            if from.is_none() && !ids[h].is_focused() {
                return;
            }
            // Space on a row presses it (style.rs press_keys)
            let pressed = from.is_some() && e.key == Key::Character(" ".into());
            if typing::writes(&e) && !pressed && seq.composing {
                e.stop_propagation();
                e.prevent_default();
                return type_to.send(&e);
            }
            let Some(down) = arrow(&e) else {
                return;
            };
            // nor Freya's arrow focus (a global key down) after it
            e.stop_propagation();
            e.prevent_default();
            let keys: Vec<&str> = seq.shown.iter().map(|(k, _)| k.as_str()).collect();
            let at = from.as_deref().or(seq.open.as_deref());
            let Some(next) = nav::step(&keys, at, down).filter(|_| !seq.busy) else {
                return;
            };
            seq.go(next);
            last.replace(Some(next.to_string()));
            let n = seq
                .shown
                .iter()
                .find(|(k, _)| k == next)
                .map_or(0, |(_, n)| *n);
            take_keys(ids[holder_of(n)]); // off a Tab-focused row, its ring with it
            let rows = rows.borrow();
            let first = seq.shown.iter().find(|(_, m)| *m == n);
            let first = first.and_then(|(k, _)| rows.get(k));
            if let (Some((first, _)), Some((top, height))) = (first, rows.get(next)) {
                // the rows' offsets from their list's first: the same at any scroll
                let to = nav::reveal(scroll[n].position().y, (top - first, *height), seq.view(n));
                scroll[n].scroll_to_y(to.round() as i32);
            }
        };
        rect()
            .width(Size::fill())
            // focused on request only, no Tab stop of its own
            .a11y_id(self.ids[h])
            .a11y_focusable(Focusable::Unknown)
            .a11y_role(AccessibilityRole::List)
            .on_key_down(keys)
    }
}

/// Down (true) or Up (false), without a modifier.
fn arrow(e: &Event<KeyboardEventData>) -> Option<bool> {
    let down = match e.key {
        Key::Named(NamedKey::ArrowDown) => true,
        Key::Named(NamedKey::ArrowUp) => false,
        _ => return None,
    };
    e.modifiers.is_empty().then_some(down)
}

/// The list takes the keys (from a press on a row, or a step), and again a
/// frame later: a chat opened from History or nothing brings the composer,
/// whose auto focus would take them in the frame that makes it.
fn take_keys(list: AccessibilityId) {
    list.request_focus();
    spawn(async move {
        timer(std::time::Duration::from_millis(16)).await;
        list.request_focus();
    });
}
