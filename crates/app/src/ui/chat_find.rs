//! Find in the open chat: ⌘F, the head's magnifier or the right-click menu
//! opens a bar over the transcript. Each match becomes the chat's selection
//! and scrolls into view; Return goes to the next, ⇧Return back, Esc closes
//! and gives the transcript the keys back, so ⌘C copies the match. Another
//! chat closes it. ⌘⇧F is the sidebar's search over every chat.

use super::{
    answer::Selection,
    find_traces::{Hit, Traces, hits, use_traces},
    follow::Follow,
    icons::{self, icon, icon_button_if},
    keys::field_keys,
    style::{Palette, font, use_palette},
};
use crate::panel::view::{Msg, Ui};
use blitznir_core::markdown::{find::find, select::Point};
use freya::{
    engine::prelude::{RectHeightStyle, RectWidthStyle},
    prelude::*,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

/// A match: its start and end in the chat's pieces.
pub type Match = (Point, Point);

#[derive(Clone, Copy, PartialEq)]
pub struct ChatFind {
    pub open: State<bool>,
    query: State<String>,
    /// The match shown, counted from the first, and which it is.
    at: State<usize>,
    pub now: State<Option<Hit>>,
    id: AccessibilityId,
    /// The transcript's, which gets the keys back on close.
    pub back: State<Option<AccessibilityId>>,
    /// The composer's, which gets them when another chat takes the bar away.
    typing: AccessibilityId,
}

pub fn use_chat_find(typing: AccessibilityId) -> ChatFind {
    let f = ChatFind {
        open: use_state(|| false),
        query: use_state(String::new),
        at: use_state(|| 0),
        now: use_state(|| None),
        id: use_a11y(),
        back: use_state(|| None),
        typing,
    };
    use_traces();
    use_provide_context(|| f)
}

/// The bar's state, told that `focus` (the transcript) gets the keys back
/// when the bar closes.
pub fn use_back(focus: AccessibilityId) -> ChatFind {
    let find = use_consume::<ChatFind>();
    use_hook(move || {
        let mut back = find.back;
        back.set(Some(focus));
    });
    find
}

impl ChatFind {
    /// The bar open, `with` as its query if given; its field takes the focus
    /// a frame later, once the bar this may make is there.
    pub fn show(self, with: Option<String>) {
        let (mut open, mut query, id) = (self.open, self.query, self.id);
        if let Some(q) = with.filter(|q| !q.trim().is_empty()) {
            query.set(q);
        }
        open.set(true);
        spawn(async move {
            timer(Duration::from_millis(16)).await;
            id.request_focus();
        });
    }

    /// The open bar's query, unless blank: a thinking trace marks it too.
    pub fn query(self) -> Option<String> {
        let q = self.query.read().trim().to_string();
        (*self.open.read() && !q.is_empty()).then_some(q)
    }

    /// On screen: open, in an open chat (not Settings).
    pub fn shown(self, ui: &Ui) -> bool {
        *self.open.peek() && ui.chatting && !ui.settings
    }

    /// Esc or its X: the transcript gets the keys, for ⌘C on the match.
    pub fn close(self) {
        if self.shut()
            && let Some(back) = *self.back.peek()
        {
            back.request_focus();
        }
    }

    /// Another chat opened: closed, and if it was typed in, the composer
    /// gets the keys (its field is gone).
    pub fn leave(self) {
        let typed_in = *Platform::get()
            .current_window()
            .focused_accessibility_id
            .peek()
            == self.id;
        if self.shut() && typed_in {
            self.typing.request_focus();
        }
    }

    /// Closed; whether it was open.
    fn shut(self) -> bool {
        let mut open = self.open;
        let was = *open.peek();
        open.set_if_modified(false);
        was
    }

    /// Every match while the bar is open with a query, and the one shown,
    /// to mark them (marks.rs).
    pub fn found(self, s: &Selection) -> (Vec<Match>, Option<Match>) {
        let query = self.query.read();
        if !*self.open.read() || query.trim().is_empty() {
            return (Vec::new(), None);
        }
        let all = find(&s.pieces.borrow(), &query);
        let now = match *self.now.read() {
            Some(Hit::Text(m)) => Some(m),
            _ => None, // in a trace (find_traces.rs), or none
        };
        (all, now)
    }

    /// The match shown in message `index`'s trace, while the bar is open.
    pub fn now_in_trace(self, index: usize) -> Option<(usize, usize)> {
        match (*self.open.read(), *self.now.read()) {
            (true, Some(Hit::Trace(i, r))) if i == index => Some(r),
            _ => None,
        }
    }

    /// Match `n` (wrapping either way) shown: one in the text becomes the
    /// selection, in view; one in a trace its trace shows (reasoning.rs).
    fn go(self, s: &Selection, follow: &Follow, (traces, msgs): (&Traces, &[Msg]), n: isize) {
        if self.query.peek().trim().is_empty() {
            return; // opened empty: the chat's selection stays
        }
        let found = hits(&s.pieces.borrow(), traces, msgs, &self.query.peek());
        let (mut sel, mut now) = (s.sel, self.now);
        let len = isize::try_from(found.len()).unwrap_or(0);
        if len == 0 {
            sel.set(None); // no match: no older one left lit
            now.set_if_modified(None);
            return;
        }
        let i = n.rem_euclid(len) as usize;
        let mut at = self.at;
        // a step past the only match lands on it again: nothing to redraw
        at.set_if_modified(i);
        now.set_if_modified(Some(found[i]));
        match found[i] {
            Hit::Text((a, b)) => {
                sel.set(Some((a, b)));
                if let Some((top, bottom)) = place(s, a, b) {
                    follow.reveal(top, bottom);
                }
            }
            Hit::Trace(..) => sel.set_if_modified(None), // ⌘C copies no older match
        }
    }
}

/// Where the text `a`–`b` (in one piece) is laid out, in the window: its
/// first line, so a match deep in a long paragraph is the one shown.
fn place(s: &Selection, (k, from): Point, (_, to): Point) -> Option<(f32, f32)> {
    let geos = s.geos.borrow();
    let g = geos.get(k)?;
    let laid = g.holder.0.borrow();
    let line = laid.as_ref().and_then(|laid| {
        let scale = laid.scale_factor as f32;
        let rects = (laid.paragraph).get_rects_for_range(
            from..to,
            RectHeightStyle::Tight,
            RectWidthStyle::Tight,
        );
        let r = rects.first()?.rect;
        Some((r.top / scale, r.bottom / scale))
    });
    let (top, bottom) = line.unwrap_or((0.0, g.area.height()));
    Some((g.area.min_y() + top, g.area.min_y() + bottom))
}

/// The bar, over the transcript while it is open.
#[derive(PartialEq)]
pub struct FindBar;

impl Component for FindBar {
    fn render(&self) -> impl IntoElement {
        let p = use_palette();
        let f = use_consume::<ChatFind>();
        let s = use_consume::<Selection>();
        let follow = use_consume::<Follow>();
        // a new message, streamed or sent: counted again
        let ui = use_consume::<State<Ui>>();
        let traces = use_consume::<Traces>();
        use_first_match(f, (&s, &follow), (&traces, ui));
        // read in place, not cloned: every message's text, at each key typed
        let found = hits(
            &s.pieces.borrow(),
            &traces,
            &ui.read().messages,
            &f.query.read(),
        )
        .len();
        let at = (*f.at.read()).min(found.saturating_sub(1));
        let count = match (found, f.query.read().trim().is_empty()) {
            (_, true) => String::new(),
            (0, false) => "Not in this chat".to_string(),
            (n, false) => format!("{} of {n}", at + 1),
        };
        // the buttons' and the keys' steps: by one, from the match shown
        let by = move |n: isize| {
            let now = *f.at.peek(); // not borrowed while `go` writes it
            f.go(
                &s,
                &follow,
                (&traces, &ui.peek().messages),
                now as isize + n,
            );
        };
        let (back, next) = (by.clone(), by.clone());
        let keys = move |e: Event<KeyboardEventData>| {
            field_keys(&e, |e| match e.key {
                Key::Named(NamedKey::Enter) if e.modifiers.contains(Modifiers::SHIFT) => {
                    by(-1);
                    Some(false)
                }
                Key::Named(NamedKey::Enter) => {
                    by(1);
                    Some(false)
                }
                Key::Named(NamedKey::Escape) => {
                    f.close();
                    Some(false)
                }
                _ => None,
            })
        };
        let any = found > 0;
        rect()
            .width(Size::fill())
            .horizontal()
            .content(Content::flex()) // the field takes what the rest leaves
            .cross_align(Alignment::Center)
            .spacing(6.0)
            .padding((6.0, 16.0))
            .child(field(&p, f).on_pre_key_down(keys))
            .child(label().text(count).font_size(font::CAPTION).color(p.muted))
            .child(icon_button_if(
                &p,
                icons::UP,
                "Previous (⇧Return)",
                (true, any),
                move |_| back(-1),
            ))
            .child(icon_button_if(
                &p,
                icons::OPEN,
                "Next (Return)",
                (true, any),
                move |_| next(1),
            ))
            .child(icon_button_if(
                &p,
                icons::X,
                "Close (Esc)",
                (true, true),
                move |_| {
                    f.close();
                },
            ))
    }
}

/// A new query shows its first match; the field writes the same one again on
/// Return, which must not take the step back.
fn use_first_match(
    f: ChatFind,
    (s, follow): (&Selection, &Follow),
    (traces, ui): (&Traces, State<Ui>),
) {
    let (typed, first, known) = (s.clone(), follow.clone(), traces.clone());
    // compared, not just written: Return's same query runs nothing
    let query = f.query.read().clone();
    use_side_effect_with_deps(&query, move |_| {
        // a frame later: the bar just made takes room from the view first
        let (typed, first, known) = (typed.clone(), first.clone(), known.clone());
        spawn(async move {
            timer(Duration::from_millis(16)).await;
            f.go(&typed, &first, (&known, &ui.peek().messages), 0);
        });
    });
}

/// The query's field, as the sidebar's search looks.
fn field(p: &Palette, f: ChatFind) -> Input {
    Input::new(f.query)
        .a11y_id(f.id)
        .placeholder("Find in this chat")
        .width(Size::flex(1.0))
        .compact()
        .leading(icon(icons::SEARCH, p.muted, 13.0))
}

/// The transcript, under the bar while it is `open`.
pub fn over(open: bool, transcript: ScrollView) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::flex(1.0))
        .content(Content::flex())
        .maybe_child(open.then_some(FindBar))
        .child(transcript)
}

/// Another chat, opened without a press (the tray, a hotkey): the
/// selection's offsets would pick out its text. What it shows as it is
/// made counts as seen: back from Settings is no other chat.
pub fn use_switch(ui: &Ui, state: State<Ui>, switched: Selection, find: ChatFind) {
    let now = ui.chatting.then(|| ui.chat_id.clone());
    let shown = use_hook(|| Rc::new(RefCell::new(now)));
    use_side_effect(move || {
        let u = state.read();
        let now = u.chatting.then(|| u.chat_id.clone());
        if shown.replace(now.clone()) != now {
            switched.clear();
            find.leave(); // its matches were the other chat's
        }
    });
}
