//! The box by the text (panel/revert.rs): the dictation as it was and
//! Revert, or the rewrite and Use rewrite, with the switch between the two
//! for next time; or a translation of text no app can take back, with Copy
//! and Open in Blitznir (its chat in the panel), and Write out where it came
//! from a field; or, with `rewrite_auto`
//! off, the dictation as typed with Rewrite; or only a Translate button over
//! text selected with the mouse. A window of its own over the
//! text, shown without taking the key focus, so typing goes on in the app and
//! ends the offer; clicked, its text can be selected and copied, and Esc
//! closes it.

use super::{
    icons::{self, icon_button},
    primary::Primary,
    section::choice,
    select::Selectable,
    style::{self, Look, Palette, button, font, head, pressable, track},
};
use crate::panel::Panel;
use blitznir_core::platform::Rect;
use freya::{prelude::*, winit::window::WindowLevel};
use std::sync::Arc;

/// A button's label 1 pt above the middle: its line keeps room below for
/// descenders, so a word without them ("Cancel") sat low.
const LABEL_PAD: (f32, f32, f32, f32) = (1.0, 12.0, 3.0, 12.0);

/// Which box it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxKind {
    /// The rewrite replaced the dictation: the dictation, with Revert.
    Revert,
    /// The dictation stayed: the rewrite, with Use rewrite.
    Suggest,
    /// A translation shown, not pasted: Copy, Open in Blitznir; `writes`:
    /// its text is still selected in a field, so Write out too.
    Translation { writes: bool },
    /// The dictation as typed (`rewrite_auto = false`): Rewrite runs it.
    Later,
    /// Text selected with the mouse (`[translate] on_select`): only a
    /// Translate button, which shows the translation.
    Pick,
}

/// What the box shows.
#[derive(Clone, PartialEq)]
pub struct Shown {
    /// The text it offers: the dictation, the rewrite or the translation.
    pub text: String,
    pub kind: BoxKind,
    /// `[dictation] rewrite_replaces` as the box opens, for its Replace /
    /// Suggest switch; None: no switch (a translation, or a rewrite asked
    /// for by a click, which always replaces).
    pub replaces: Option<bool>,
}

pub fn config(panel: Arc<Panel>, shown: Shown, at: Rect) -> WindowConfig {
    WindowConfig::new(move || app(panel.clone(), shown.clone()))
        .with_title("Blitznir revert")
        .with_app_id(crate::APP_ID)
        .with_size(at.w, at.h)
        .with_decorations(false)
        // see-through: the box draws its own rounded corners, as the
        // panel's window and its cards have (a bare window's are square)
        .with_transparency(true)
        .with_background(Color::TRANSPARENT)
        .with_resizable(false)
        .with_window_attributes(move |attrs, _| {
            let attrs = attrs
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_active(false);
            #[cfg(target_os = "macos")]
            let attrs = attrs.with_position(freya::winit::dpi::LogicalPosition::new(at.x, at.y));
            attrs
        })
}

/// The box's content (pub for the UI tests, which render it headless).
pub fn app(panel: Arc<Panel>, shown: Shown) -> Element {
    let theme = use_init_theme(|| style::theme(super::dark()));
    let p = Palette::of(&theme.read());
    // before the pick's return: the same hooks on every render, whatever the kind
    let replaces = use_state(|| shown.replaces.unwrap_or(true));
    if shown.kind == BoxKind::Pick {
        return pick(&p, panel);
    }
    let keys = panel.clone();
    let on_key = move |e: Event<KeyboardEventData>| {
        if e.key == Key::Named(NamedKey::Escape) {
            keys.keep_rewrite();
        }
    };
    let (title, act, keeps) = texts(shown.kind);
    let top = top(&p, &panel, shown.kind, title);
    let action = button(&p, Look::Default)
        .padding(LABEL_PAD)
        .child(label().text(act));
    let translation = matches!(shown.kind, BoxKind::Translation { .. });
    let writes = shown.kind == BoxKind::Translation { writes: true };
    let switch = shown.replaces.is_some();
    let (acts, opens, writer) = (panel.clone(), panel.clone(), panel.clone());
    let b = |text: &str| {
        button(&p, Look::Plain)
            .padding(LABEL_PAD)
            .child(label().text(text.to_string()))
    };
    let write = writes.then(|| pressable(b("Write out"), move |_| writer.write_offer()));
    let open = translation.then(|| pressable(b("Open in Blitznir"), move |_| opens.open_offer()));
    let row = rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(10.0)
        .child(Primary::new(&p, action, move |_| match shown.kind {
            BoxKind::Translation { .. } => acts.copy_offer(),
            BoxKind::Later => acts.rewrite_offered(),
            BoxKind::Revert | BoxKind::Suggest => acts.revert(),
            BoxKind::Pick => acts.translate_picked(), // drawn by pick()
        }))
        .maybe_child(write)
        .maybe_child(open)
        .child(
            rect().width(Size::flex(1.0)).child(
                label()
                    .text(keeps)
                    .font_size(font::OVERLINE)
                    .color(p.muted)
                    .max_lines(1)
                    .text_overflow(TextOverflow::Ellipsis),
            ),
        );
    rect()
        .expanded()
        .background(super::glow::wash(&p, super::glow::BOX))
        .corner_radius(super::theme::CARD_RADIUS)
        .color(p.fg)
        .font_size(font::CAPTION)
        .border(Border::new().fill(p.line).width(1.0))
        .padding(10.0)
        .spacing(6.0)
        .content(Content::flex())
        .on_global_key_down(on_key)
        .child(top)
        .child(
            ScrollView::new()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(Selectable::new().span(shown.text).width(Size::fill())),
        )
        .child(row)
        .maybe_child(switch.then(|| next_time(&p, panel, replaces)))
        .into_element()
}

/// The box's head: its title, the countdown to its close, and its x.
fn top(p: &Palette, panel: &Arc<Panel>, kind: BoxKind, title: &str) -> Element {
    let closes = panel.clone();
    let close = icon_button(p, icons::X, "Close", true, move |_| closes.keep_rewrite());
    rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(6.0)
        .child(rect().width(Size::flex(1.0)).child(head(p, title)))
        .child(super::countdown::Countdown {
            total: crate::panel::box_time(kind, false),
            from: None,
        })
        .child(close)
        .into_element()
}

/// The Translate button on a mouse selection, and its close: the whole box.
fn pick(p: &Palette, panel: Arc<Panel>) -> Element {
    let b = button(p, Look::Plain)
        .padding(LABEL_PAD)
        .child(label().text("Translate"));
    let closes = panel.clone();
    let close = icon_button(p, icons::X, "Close", true, move |_| closes.keep_rewrite());
    rect()
        .expanded()
        .background(super::glow::wash(p, super::glow::BOX))
        .corner_radius(super::theme::CARD_RADIUS)
        .color(p.fg)
        .font_size(font::CAPTION)
        .border(Border::new().fill(p.line).width(1.0))
        .center()
        .horizontal()
        .spacing(2.0)
        .child(pressable(b, move |_| panel.translate_picked()))
        .child(close)
        .into_element()
}

/// The box's title, its button and its hint.
fn texts(kind: BoxKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        BoxKind::Suggest => (
            "Rewrite ready, your dictation is in place:",
            "Use rewrite",
            "Type on or click away: your dictation stays",
        ),
        BoxKind::Revert => (
            "Rewritten. Your dictation was:",
            "Revert",
            "Type on or click away: the rewrite stays",
        ),
        BoxKind::Translation { .. } => ("Translation:", "Copy", "Type on or click away to close"),
        BoxKind::Later => (
            "Dictated:",
            "Rewrite",
            "Type on or click away: it stays as said",
        ),
        BoxKind::Pick => ("", "Translate", ""), // drawn by pick()
    }
}

/// Replace or Suggest for the next dictation, written to config.toml.
fn next_time(p: &Palette, panel: Arc<Panel>, mut replaces: State<bool>) -> Element {
    let switch = move |on: bool| {
        let panel = panel.clone();
        move |_| {
            replaces.set(on);
            panel.set_rewrite_replaces(on);
        }
    };
    let look = |on: bool| if on { Look::Picked } else { Look::Tool };
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(6.0)
        .child(
            label()
                .text("Next time:")
                .font_size(font::OVERLINE)
                .color(p.muted),
        )
        .child(
            track(p)
                .child(choice(p, look(replaces()), "Replace", switch(true)))
                .child(choice(p, look(!replaces()), "Suggest", switch(false))),
        )
        .into_element()
}
