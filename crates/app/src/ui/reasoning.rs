//! An answer's reasoning, above it: one muted "Thinking" row, folded until
//! a press opens it at its full height, with a Fold at its end. The
//! fold is this view's own, per message, never stored; the band keeps the
//! streaming answer's, so it stays as it was when the answer is in.

use super::{
    chat_find::ChatFind,
    find_traces::Traces,
    follow::{Follow, use_follow},
    icons::{self, icon},
    marks::Marks,
    section::choice,
    select::Selectable,
    style::{Look, Palette, button, card, font, head, pressable, use_palette},
};
use crate::panel::{
    Panel,
    view::{Msg, Ui},
};
use blitznir_core::store::Unthought;
use freya::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

#[derive(PartialEq)]
pub struct Reasoning {
    pub text: String,
    pub unthought: Unthought,
    /// The fold, when the band keeps it: the answer streaming, then just
    /// in. Its box follows its own bottom, as the band's does.
    pub fold: Option<State<bool>>,
    /// Its message's place in the chat, and that message's first piece: Find
    /// steps through its matches there (find_traces.rs).
    pub index: usize,
    pub base: usize,
    /// It is still thinking: its row offers to stop that.
    pub stop: bool,
}

impl Reasoning {
    /// `m`'s trace, at `index` in the chat, its text from piece `base`.
    pub fn of(m: &Msg, (index, base): (usize, usize), fold: Option<State<bool>>) -> Reasoning {
        let (text, unthought) = (m.thinking.clone(), m.unthought);
        Reasoning {
            text,
            unthought,
            fold,
            index,
            base,
            stop: false,
        }
    }
}

/// The chevron and a word, pressed to fold or unfold: the card's whole row
/// presses, and its words light up under the pointer, so it shows where.
fn toggle(
    p: &Palette,
    (chevron, title): (&'static [u8], &str),
    mut hot: State<bool>,
    press: impl FnMut(Event<PressEventData>) + 'static,
) -> Rect {
    let color = if hot() { p.fg } else { p.muted };
    let row = rect()
        .width(Size::fill())
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(3.0)
        .child(icon(chevron, color, 12.0))
        .child(head(p, title).font_size(font::CAPTION).color(color));
    // no fill on hover: a row heading, not a button to look at
    let b = button(p, Look::Tool)
        .hover_background(Color::TRANSPARENT)
        .width(Size::fill())
        .cursor(CursorIcon::Pointer);
    pressable(b.padding((1.0, 2.0)).child(row), EventHandler::new(press))
        .width(Size::fill())
        .on_pointer_enter(move |_| hot.set_if_modified(true))
        .on_pointer_leave(move |_| hot.set_if_modified(false))
}

impl Component for Reasoning {
    fn render(&self) -> impl IntoElement {
        let p = use_palette();
        let band = use_consume::<Follow>();
        let inner = use_follow();
        let own = use_state(|| false);
        let mut open = self.fold.unwrap_or(own);
        // Find in the chat: a trace with a match opens, its matches marked,
        // the one shown orange and scrolled to
        let trace = self.text.trim();
        if let Some(t) = use_try_consume::<Traces>() {
            t.register(self.index, self.base, trace);
        }
        let find = use_try_consume::<ChatFind>();
        let query = find.and_then(ChatFind::query);
        let mut marks = query.map(|q| Marks::in_text(trace, &q)).unwrap_or_default();
        marks.now = find.and_then(|f| f.now_in_trace(self.index));
        let laid = use_hook(|| Rc::new(Cell::new(None::<Area>)));
        // read, not a dependency: a streaming trace grows under the match
        // shown, which must not scroll to it again
        let length = use_reactive(&trace.encode_utf16().count());
        let follows = (inner.clone(), band.clone(), laid.clone());
        use_side_effect_with_deps(&marks.now, move |now| {
            if let Some((from, _)) = *now {
                let share = from as f32 / (*length.peek()).max(1) as f32;
                let (inner, band, laid) = follows.clone();
                reveal((inner, band), laid, share);
            }
        });
        let shown = open() || !marks.found.is_empty();
        let title = match self.unthought {
            Unthought::No => "Thinking",
            Unthought::RanOut => "Thinking (ran out, answered without it)",
            Unthought::Looped => "Thinking (looped, answered without it)",
            Unthought::Stopped => "Thinking (stopped, answered from it)",
        };
        let (hot_top, mut hot_end) = (use_state(|| false), use_state(|| false));
        let flip = move |_| {
            band.hold();
            open.toggle();
            hot_end.set_if_modified(false); // the Fold goes with no pointer leaving it
        };
        let chevron = if shown { icons::OPEN } else { icons::SHUT };
        let panel = use_consume::<Arc<Panel>>();
        let top = toggle(&p, (chevron, title), hot_top, flip.clone());
        // folded too: the row keeps its height as it opens
        let copy = (!trace.is_empty()).then(|| (panel.clone(), trace.to_string()));
        let top = row(&p, top, (self.stop.then_some(panel), copy));
        let follows = self.fold.is_some().then_some("live");
        // a trace taller than a glance gets a Fold at its end too: no
        // scrolling back up to its row to put it away
        let long = trace.lines().count() > 10 || trace.len() > 900;
        let body = shown.then(|| {
            let text = (marks.plain(trace).into_iter())
                .fold(Selectable::new(), Selectable::span)
                .marks(marks.clone())
                .in_band()
                .width(Size::fill())
                .font_size(font::CAPTION)
                .color(p.muted);
            let (grown, framed, at) = (inner.clone(), inner.clone(), laid.clone());
            // under the row's title, past its chevron
            let lines = rect()
                .width(Size::fill())
                .padding((0.0, 8.0, 0.0, 17.0))
                .on_sized(move |e: Event<SizedEventData>| {
                    at.set(Some(e.area));
                    grown.content(e.area.height(), follows);
                })
                .child(text);
            let scroll = ScrollView::new_controlled(inner.controller())
                .width(Size::fill())
                .height(Size::auto())
                .drag_scrolling(false)
                .on_sized(move |e: Event<SizedEventData>| framed.viewport(e.area))
                .child(lines);
            rect()
                .width(Size::fill())
                .spacing(4.0)
                .child(scroll)
                .maybe_child(long.then(|| toggle(&p, (icons::OPEN, "Fold"), hot_end, flip)))
        });
        // one card, its row inside: the row stays put as it opens
        card(&p)
            .spacing(6.0)
            .padding((6.0, 8.0, if shown { 10.0 } else { 6.0 }, 8.0))
            .child(top)
            .maybe_child(body)
    }
}

/// The toggle, and at its end: Stop thinking while `stop` holds the panel
/// (the model answers from what it has thought so far), and Copy.
type Ends = (Option<Arc<Panel>>, Option<(Arc<Panel>, String)>);
fn row(p: &Palette, top: Rect, (stop, copy): Ends) -> Rect {
    let stop = stop.map(|panel| {
        choice(p, Look::Tool, "Stop thinking", move |_| {
            panel.stop_thinking()
        })
    });
    let copy = copy.map(|(panel, text)| {
        icons::icon_button(p, icons::COPY, "Copy thinking", true, move |_| {
            panel.copy(text.clone(), "Copied".into());
        })
    });
    rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .child(rect().width(Size::flex(1.0)).child(top))
        .maybe_child(stop)
        .maybe_child(copy)
}

/// The line `share` of the way down a trace's text (laid out at `laid`, in
/// the window) into view: in its box first, then the box in the band, each a
/// frame after the last moved it. By share of the text, as near as a line.
fn reveal((inner, band): (Follow, Follow), laid: Rc<Cell<Option<Area>>>, share: f32) {
    const LINE: f32 = font::line(font::CAPTION); // its text's line
    let at = move || laid.get().map(|a| a.min_y() + share * a.height());
    spawn(async move {
        // a trace Find just opened is laid out a frame or two later
        for _ in 0..10 {
            timer(Duration::from_millis(16)).await;
            if at().is_some() {
                break;
            }
        }
        for follow in [inner, band] {
            if let Some(y) = at() {
                follow.reveal(y - LINE / 4.0, y + LINE);
            }
            timer(Duration::from_millis(16)).await;
        }
    });
}

/// The streaming answer's fold, and the message it lands as.
pub type Live = (State<bool>, Option<usize>);

/// [`Live`], folded again at each new answer, and gone with another chat;
/// the band's `follow` goes to its folds ([`Follow::hold`]).
pub fn use_live(state: State<Ui>, follow: Follow) -> Live {
    use_provide_context(|| follow);
    let mut fold = use_state(|| false);
    let at = use_hook(|| Rc::new(Cell::new(None::<usize>)));
    let (lands, shown) = (at.clone(), use_hook(|| Rc::new(RefCell::new(None))));
    let was = use_hook(|| Rc::new(Cell::new(false)));
    use_side_effect(move || {
        let u = state.read();
        let now = u.chatting.then(|| u.chat_id.clone());
        if shown.replace(now.clone()) != now {
            lands.set(None);
        }
        // each answer starts folded, a resent turn's too
        let streaming = u.streaming.is_some();
        if streaming && !was.replace(true) {
            lands.set(Some(u.messages.len()));
            fold.set(false);
        }
        was.set(streaming);
    });
    (fold, at.get())
}
