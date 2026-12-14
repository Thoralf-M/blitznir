//! The band: the selection until a chat is entered, then the transcript
//! (answers as markdown, the user's words literal, Copy on every message).
//! It follows the text to the bottom while the reader is there (follow.rs).

use super::{
    answer::{Body, use_selection},
    follow::use_follow,
    icons::{self, icon_button},
    opened::{self, Delete, DictationCard, Head},
    reasoning::{Live, Reasoning, use_live},
    section::choice,
    select::Selectable,
    style::{Look, Palette, font, head, use_palette},
    thinking::{Thinking, Wave, use_wave},
    thumbs::{Shown, thumbs},
};
use crate::panel::{
    Panel,
    view::{self, Msg, RET, Ui},
};
use blitznir_core::{
    markdown::select::{self, Piece},
    store::Unthought,
    tasks,
};
use freya::prelude::*;
use std::sync::Arc;

#[derive(PartialEq)]
struct MessageCard {
    msg: Msg,
    /// Its place in the chat: what Send again sends.
    index: usize,
    /// Its first piece in the chat's selection.
    base: usize,
    /// The answer just in: the thinking wave fades out over it.
    wave: bool,
    /// Its trace's fold, when the band keeps it ([`Reasoning::fold`]).
    fold: Option<State<bool>>,
    /// The chat's last answer, nothing running: Retry asks for another.
    retry: bool,
}

impl Component for MessageCard {
    fn render(&self) -> impl IntoElement {
        let p = use_palette();
        let panel = use_consume::<Arc<Panel>>();
        let shown = use_consume::<Shown>();
        let m = &self.msg;
        let user = m.role == "user";
        let (copy, text) = (panel.clone(), m.text.clone());
        let (end, all) = (panel.clone(), m.text.clone());
        // a long answer's Copy at its end too: no scrolling back up for it
        let long = !user && (m.text.lines().count() > 20 || m.text.len() > 1500);
        let ts = m.ts.get(11..16).unwrap_or_default().to_string(); // "16:10"
        let again_panel = panel.clone();
        let mut meta = rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(6.0)
            .child(
                label()
                    .text(if user { "You" } else { "Assistant" })
                    .font_weight(FontWeight::SEMI_BOLD),
            )
            .child(label().text(ts).font_size(font::OVERLINE).color(p.tertiary))
            .child(icon_button(&p, icons::COPY, "Copy", true, move |_| {
                copy.copy(text.clone(), "Copied".into());
            }));
        if !user {
            let text = m.text.clone();
            let tip = "Write out: paste this answer into the app you came from";
            let write = panel.clone();
            meta = meta.child(icon_button(&p, icons::OUT, tip, true, move |_| {
                write.write_out(Some(text.clone()));
            }));
            let (i, tip) = (self.index, "Retry: delete this answer and ask again");
            meta = meta.maybe_child(
                self.retry
                    .then(|| icon_button(&p, icons::RETRY, tip, true, move |_| panel.retry(i))),
            );
        }
        let body = Body {
            text: m.text.clone(),
            markdown: !user,
            base: self.base,
            muted: false,
        };
        let at = (self.index, self.base);
        // a user's turn has one only when cancelled mid-thought: under it
        let thinking = (!m.thinking.is_empty()).then(|| Reasoning::of(m, at, self.fold));
        let (above, under) = if user {
            (None, thinking)
        } else {
            (thinking, None)
        };
        let again = self.index;
        let unanswered = m.unanswered.as_ref().map(|why| {
            let (resend, says) = (again_panel.clone(), why.says());
            // a narrow card puts the button under the note, whole
            rect()
                .width(Size::fill())
                .horizontal()
                .content(Content::wrap())
                .cross_align(Alignment::Center)
                .spacing(6.0)
                .child(label().text(says).font_size(font::CAPTION).color(p.muted))
                .child(choice(&p, Look::Tool, "Send again", move |_| {
                    resend.resend(again)
                }))
        });
        rect()
            .width(Size::fill())
            .spacing(4.0)
            .child(meta)
            .maybe_child(above)
            .maybe_child(thumbs(&p, &m.images, (&again_panel, false), shown))
            .child(body)
            .maybe_child(under)
            .maybe_child(long.then(|| {
                icon_button(&p, icons::COPY, "Copy", true, move |_| {
                    end.copy(all.clone(), "Copied".into());
                })
            }))
            .maybe_child(unanswered)
            .maybe_child(self.wave.then_some(Thinking { base: self.base }))
    }
}

/// Message `i` is an answer Retry may ask again: to a chat turn, not a
/// translation ([`tasks::retryable`]), and nothing is running.
fn retryable(ui: &Ui, i: usize) -> bool {
    let asked = i.checked_sub(1).and_then(|q| ui.messages.get(q));
    ui.busy.is_none()
        && ui.messages.get(i).is_some_and(|m| m.role == "assistant")
        && asked.is_some_and(|q| q.role == "user" && tasks::retryable(&q.text))
}

fn note(p: &Palette, text: String) -> Label {
    label().text(text).color(p.muted)
}

fn selection(p: &Palette, ui: &Ui) -> Vec<Element> {
    let mut out: Vec<Element> = match &ui.selection {
        None => vec![note(p, "Copying the selection…".into()).into()],
        Some(s) if !s.is_empty() => {
            let where_ = if ui.editable == Some(false) {
                "Translate shows the result here"
            } else {
                "Translate replaces it"
            };
            let n = s.chars().count();
            vec![
                head(p, format!("Selected text · {n} characters · {where_}")).into(),
                // the text the buttons act on, set apart from the chrome
                (super::style::card(p).padding(12.0))
                    .child(Selectable::new().span(s.clone()).width(Size::fill()).in_band())
                    .into(),
            ]
        }
        Some(_) => vec![
            head(p, "Nothing selected").into(),
            note(
                p,
                format!("Type what you want below and press {RET}, add a screenshot or an image, or start a chat."),
            )
            .into(),
        ],
    };
    if !ui.preview.is_empty() {
        out.push(super::spans::rule(p).into());
        out.push(
            Selectable::new()
                .span(ui.preview.clone())
                .width(Size::fill())
                .in_band()
                .into_element(),
        );
    }
    out
}

/// The chat's cards, and its pieces of text in order for the selection;
/// `fading`: the thinking wave fades out over the last answer; `live`: the
/// streaming answer's fold, and the message it lands as.
fn chat(
    p: &Palette,
    ui: &Ui,
    wave: &Wave,
    (fading, live): (bool, Live),
) -> (Vec<Element>, Vec<Piece>) {
    let mut pieces = vec![];
    let mut out: Vec<Element> = vec![];
    // the row it is about first: its parts are the selection's first pieces
    let card = ui.about.as_ref().map(|item| {
        let card = DictationCard {
            item: item.clone(),
            images: ui.about_images.clone(),
            deletable: view::viewing(ui),
            base: 0,
        };
        for part in opened::parts(item) {
            pieces.extend(select::pieces(&part.blocks()));
        }
        card
    });
    let n = ui.messages.len();
    for (i, m) in ui.messages.iter().enumerate() {
        let base = pieces.len();
        pieces.extend(select::pieces(&select::message(&m.text, m.role != "user")));
        let card = MessageCard {
            msg: m.clone(),
            index: i,
            base,
            wave: fading && i + 1 == n,
            fold: (live.1 == Some(i)).then_some(live.0),
            retry: i + 1 == n && retryable(ui, i),
        };
        // keyed by chat too: a card's own state (a trace's fold) is its chat's
        let key = (ui.chat_id.as_str(), i);
        out.push(rect().key(key).width(Size::fill()).child(card).into());
    }
    if let Some(card) = card {
        out.insert(
            0,
            rect()
                .key(usize::MAX)
                .width(Size::fill())
                .child(card)
                .into(),
        );
    }
    if !ui.messages.is_empty() {
        let top = Head {
            title: ui.chat_name.clone(),
            note: format!("{n} message{}", if n == 1 { "" } else { "s" }),
            text: None,
            delete: Some(Delete {
                ask: "Delete this chat and its images?",
                tip: "Delete this chat and its images",
            }),
            rename: true,
        };
        let top = rect().key(usize::MAX - 1).width(Size::fill()).child(top);
        out.insert(0, top.into());
    }
    // a history row's hint is the composer's placeholder
    if !view::viewing(ui) && ui.messages.is_empty() && ui.streaming.is_none() {
        let n = ui.selection.as_ref().map_or(0, |s| s.chars().count());
        let hint = if n > 0 {
            format!("Ask anything below. The selected text ({n} characters) goes along as context.")
        } else {
            "Ask anything below. A screenshot or a pasted image goes along with your message."
                .into()
        };
        out.push(head(p, "No messages yet").into());
        out.push(note(p, hint).into());
    }
    if let Some(text) = &ui.streaming {
        let wave = ui.thinking.then_some(wave);
        let trace = (!ui.trace.is_empty()).then(|| Reasoning {
            text: ui.trace.clone(),
            unthought: Unthought::No,
            fold: Some(live.0),
            // not a message yet: Find leaves it out (find_traces.rs)
            index: n,
            base: pieces.len(),
            stop: text.is_empty(),
        });
        out.push(streaming(p, (text, trace), wave, &mut pieces));
    }
    (out, pieces)
}

/// The answer as it streams in, its pieces after the chat's; `wave`: the
/// thinking wave over it (it stands in for the dots before the first word).
fn streaming(
    p: &Palette,
    (text, trace): (&str, Option<Reasoning>),
    wave: Option<&Wave>,
    pieces: &mut Vec<Piece>,
) -> Element {
    let meta = label().text("Assistant").font_weight(FontWeight::SEMI_BOLD);
    let base = pieces.len();
    let body: Element = if text.is_empty() {
        note(p, if wave.is_some() { " " } else { "…" }.into()).into()
    } else {
        pieces.extend(select::pieces(&select::message(text, true)));
        Body {
            text: text.to_string(),
            markdown: true,
            base,
            muted: false,
        }
        .into_element()
    };
    let card = rect()
        .width(Size::fill())
        .spacing(4.0)
        .child(meta)
        .maybe_child(trace)
        .child(body);
    match wave {
        Some(w) => card
            .child(Thinking { base })
            .on_sized(w.card_sized())
            .into(),
        None => card.into(),
    }
}

#[derive(PartialEq)]
pub struct Band;

impl Component for Band {
    fn render(&self) -> impl IntoElement {
        let p = use_palette();
        let state = use_consume::<State<Ui>>();
        let ui = state.read();
        let follow = use_follow();
        let focus = use_a11y();
        let chosen = use_selection();
        let find = super::chat_find::use_back(focus);
        super::chat_find::use_switch(&ui, state, chosen.clone(), find);
        let (wave, fading) = use_wave(ui.thinking, ui.streaming.is_some(), ui.messages.len());
        let live = use_live(state, follow.clone());
        let panel = use_consume::<Arc<Panel>>();
        let open = ui.chatting.then(|| ui.chat_id.clone());
        let open_chat = ui.chatting;
        let (items, pieces) = if ui.chatting {
            chat(&p, &ui, &wave, (fading && ui.thinking, live))
        } else {
            (selection(&p, &ui), vec![])
        };
        chosen.set_pieces(pieces);
        let (grown, framed, keys) = (follow.clone(), follow.clone(), follow.clone());
        let grown = move |e: Event<SizedEventData>| grown.content(e.area.height(), open.as_deref());
        let framed = move |e: Event<SizedEventData>| framed.viewport(e.area);
        let (c, down) = (chosen.clone(), chosen.clone());
        let keys = move |e: Event<KeyboardEventData>| {
            if c.key(&e, &panel) || keys.key(&e) {
                e.stop_propagation();
            }
        };
        // a press starts the chat's selection and focuses the transcript,
        // so ⌘C and the scroll keys reach it; the selection view's text is
        // Selectable, which keeps its press to itself
        let scroll = follow.controller();
        let (edge, dragged, let_go, wheel) =
            (follow.clone(), follow.clone(), follow.clone(), follow);
        let (menu, menu_panel) = (chosen.clone(), use_consume::<Arc<Panel>>());
        let click = move |e: Event<PointerEventData>| {
            down.down(&e);
            if e.data().is_primary() {
                edge.pressed(e.global_location().y as f32);
            }
            // here, not on_secondary_down: a handler of its own keeps a double
            // click from selecting the word (ui test view.rs)
            if open_chat && e.data().button() == Some(MouseButton::Right) {
                super::chat_menu::open(&menu, &menu_panel, find);
            }
            focus.request_focus();
        };
        let (moved, released, anywhere) = (chosen.clone(), chosen.clone(), chosen);
        let open_bar = ui.chatting && *find.open.read();
        let scrolled = ScrollView::new_controlled(scroll)
            .width(Size::fill())
            .height(Size::flex(1.0))
            .on_sized(framed)
            .child(
                rect()
                    .a11y_id(focus)
                    .a11y_focusable(true)
                    .width(Size::fill())
                    .padding((12.0, 16.0))
                    .spacing(if ui.chatting { 16.0 } else { 6.0 })
                    .on_sized(grown)
                    .on_key_down(keys)
                    .on_pointer_down(click)
                    .on_global_pointer_move(move |e: Event<PointerEventData>| {
                        dragged.dragged(e.global_location().y as f32);
                        moved.moved(&e);
                    })
                    .on_global_pointer_up(move |_| {
                        let_go.released();
                        released.released();
                    })
                    // a wheel or trackpad scroll is no selecting drag: a press
                    // let go outside the window never reached the up above,
                    // and its edge scroll fought every scroll down after it
                    .on_wheel(move |_| wheel.released())
                    // a right-click keeps it, for its menu
                    .on_global_pointer_down(move |e: Event<PointerEventData>| {
                        e.data().is_primary().then(|| anywhere.clear());
                    })
                    .children(items),
            );
        super::chat_find::over(open_bar, scrolled)
    }
}
