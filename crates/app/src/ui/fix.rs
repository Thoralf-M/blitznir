//! The fix's box (panel/fix.rs): what Blitznir typed and the model's edit
//! of it as one text, the words it takes out struck through, the new ones
//! in the accent's green, with Confirm and Cancel; or, instead, why there
//! is nothing to confirm. As the revert box: a window of its own over the
//! text, shown without the key focus; clicked, Return confirms and Esc
//! cancels.

use super::{
    icons::{self, icon_button},
    primary::Primary,
    style::{self, Look, Palette, button, font, head, pressable},
};
use crate::panel::Panel;
use blitznir_core::{platform::Rect, textproc::diff::Part};
use freya::{prelude::*, winit::window::WindowLevel};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use well::{sides, text_well};

/// A button's label 1 pt above the middle: its line keeps room below for
/// descenders, so a word without them ("Cancel") sat low.
const LABEL_PAD: (f32, f32, f32, f32) = (1.0, 12.0, 3.0, 12.0);

mod well;

/// What the box shows.
#[derive(Clone, PartialEq)]
pub struct Preview {
    /// What was said after the fix phrase.
    pub instruction: String,
    /// The edit: kept, struck and new runs. Empty with a `note`.
    pub parts: Vec<Part>,
    /// Instead of an edit: why there is none to confirm, or what it is doing.
    pub note: Option<String>,
    /// The note says what it is doing ("Fixing…"), no problem: Cancel stops it.
    pub working: bool,
    /// While it works: the text the edit will change, under the note, so
    /// it is plain which part that is.
    pub subject: String,
}

impl Preview {
    /// All it shows, for the box's size.
    pub fn text(&self) -> String {
        // the edit as two texts, before and after, each in its own box
        let (old, new) = sides(&self.parts);
        let runs = match self.parts.is_empty() {
            true => String::new(),
            false => format!("{old}\n\n{new}\n"),
        };
        let body: String = runs
            .chars()
            .chain(self.note.as_deref().unwrap_or("").chars())
            .collect();
        let body = match self.working && !self.subject.is_empty() {
            true => format!("{body}\n{}", self.subject),
            false => body,
        };
        // listening: room for the words to come, three lines of them
        let said = match self.working && self.instruction.is_empty() {
            true => "\n\n",
            false => self.instruction.as_str(),
        };
        format!("{said}\n{body}")
    }
}

pub fn config(panel: Arc<Panel>, preview: Preview, at: Rect) -> WindowConfig {
    WindowConfig::new(move || app(panel.clone(), preview.clone()))
        .with_title("Blitznir fix")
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
pub fn app(panel: Arc<Panel>, preview: Preview) -> Element {
    let theme = use_init_theme(|| style::theme(super::dark()));
    let p = Palette::of(&theme.read());
    let asks = preview.note.is_none();
    let keys = panel.clone();
    let on_key = move |e: Event<KeyboardEventData>| match e.key {
        Key::Named(NamedKey::Escape) => keys.keep_rewrite(),
        Key::Named(NamedKey::Enter) if asks => {
            keys.confirm_fix();
        }
        _ => {}
    };
    let closes = panel.clone();
    let close = icon_button(&p, icons::X, "Cancel", true, move |_| closes.keep_rewrite());
    let title = "Edit";
    let top = rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(6.0)
        .child(rect().width(Size::flex(1.0)).child(head(&p, title)))
        .maybe_child((!preview.working).then(|| super::countdown::Countdown {
            total: crate::panel::box_time(super::revert::BoxKind::Revert, true),
            from: None,
        }))
        .child(close);
    let listening = preview.working && preview.instruction.is_empty();
    let shows = !preview.parts.is_empty() || !preview.subject.is_empty();
    let asked = use_state(|| preview.instruction.clone());
    let (blink, heard_at) = use_listening(&panel, listening, asked);
    // a dictated instruction ends after the pause: its time left, not the wave
    let ends = (listening && panel.fix_finishes()).then(|| (panel.fix_pause(), *heard_at.read()));
    let said = (listening || !preview.instruction.is_empty())
        .then(|| instruction(&p, &panel, (listening, blink), asked));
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
        // top to bottom as it goes: the text, what to do to it, how it goes
        .maybe_child(shows.then(|| text_well(&p, &preview)))
        .maybe_child(said)
        .maybe_child(status(&p, &preview, ends))
        // still listening: a preview, or a note on an edit still open ("the
        // model changed nothing"), where Retry alone hid that speech works
        .maybe_child(live_line(asks, !preview.working && panel.fix_open()))
        // no text to show (a note why not): the room goes above the buttons
        .maybe_child((!shows).then(|| rect().height(Size::flex(1.0))))
        .child(buttons(
            &p,
            panel,
            (asks, preview.working, listening),
            asked,
        ))
        .into_element()
}

/// While `listening`, the words after the fix phrase fill `said` as they
/// are said, and the returned caret blinks. Called on every render, as
/// hooks must be: the field showing it comes and goes with the preview.
fn use_listening(
    panel: &Arc<Panel>,
    listening: bool,
    mut said: State<String>,
) -> (State<bool>, State<Instant>) {
    let heard = panel.clone();
    let mut blink = use_state(|| true);
    let mut heard_at = use_state(Instant::now);
    use_hook(move || {
        if listening {
            spawn(async move {
                // the task ends with the box (dropped with its scope)
                let mut tick = 0u32;
                loop {
                    let now = heard.fix_said();
                    if !now.is_empty() && *said.peek() != now {
                        said.set(now);
                        heard_at.set(Instant::now()); // a word: its pause starts again
                    }
                    if tick.is_multiple_of(4) {
                        blink.toggle();
                    }
                    timer(std::time::Duration::from_millis(130)).await;
                    tick = tick.wrapping_add(1);
                }
            });
        }
    });
    (blink, heard_at)
}

/// What was said after the fix phrase, in a field: typed over and Return,
/// the text is asked again with it (the box takes the keys once clicked).
fn instruction(
    p: &Palette,
    panel: &Arc<Panel>,
    (listening, blink): (bool, State<bool>),
    said: State<String>,
) -> Element {
    if listening {
        return heard_field(p, &said.read(), *blink.read());
    }
    let again = panel.clone();
    let keys = move |e: Event<KeyboardEventData>| {
        if e.key != Key::Named(NamedKey::Enter) {
            return true;
        }
        let asked = said.read().trim().to_string();
        if !asked.is_empty() {
            again.refix(asked);
        }
        // not the box's Return, which confirms: stopping the bubble alone
        // leaves the global key down; only prevent_default cancels it
        e.stop_propagation();
        e.prevent_default();
        false
    };
    Input::new(said)
        .width(Size::fill())
        .multiline(true) // a long one wraps, all of it in view
        .placeholder("What to change")
        .on_pre_key_down(keys)
        .into_element()
}

/// The field while the words come: they wrap, and a caret blinks after
/// the last (the box never takes the keys: the real caret stays in the
/// app, whose field the edit changes).
fn heard_field(p: &Palette, said: &str, on: bool) -> Element {
    let caret = Span::new("\u{258f}").color(if on { p.fg } else { Color::TRANSPARENT });
    let words = match said.is_empty() {
        true => Span::new("What to change").color(p.muted),
        false => Span::new(said.to_string()).color(p.fg),
    };
    let text = match said.is_empty() {
        true => paragraph().width(Size::fill()).span(caret).span(words),
        false => paragraph().width(Size::fill()).span(words).span(caret),
    };
    // the field's own look (theme_parts.rs "input"), focused: the words land here
    rect()
        .width(Size::fill())
        .padding(8.0)
        .corner_radius(super::theme::RADIUS)
        .background(p.field)
        .border(Border::new().fill(p.focus).width(1.0))
        .child(text)
        .into_element()
}

/// Under the instruction: what it is doing, the chat's thinking wave
/// behind it; or why there is nothing to confirm, in the warning's colour.
/// The note: while the model works, the wave behind it; while a dictated
/// instruction is listened for, the time until its pause ends it.
fn status(p: &Palette, preview: &Preview, ends: Option<(Duration, Instant)>) -> Option<Element> {
    let note = preview.note.clone()?;
    if let Some((pause, from)) = ends {
        return Some(
            rect()
                .width(Size::fill())
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(8.0)
                .child(label().text("Listening; a pause ends it").color(p.fg))
                .child(super::countdown::Countdown {
                    total: pause,
                    from: Some(from),
                })
                .into_element(),
        );
    }
    let listening = preview.working && preview.instruction.is_empty();
    Some(match preview.working {
        true if listening => label().text(note).color(p.fg).into_element(),
        // the model at work: its wave is up in the text's well (text_well)
        true if !preview.subject.is_empty() => return None,
        true => super::waiting::Waiting { note, color: p.fg }.into_element(),
        false => paragraph()
            .width(Size::fill())
            .span(Span::new(note).color(p.warn))
            .into_element(),
    })
}

/// The pulsing "listening" line: over a preview, or a note on an open edit.
fn live_line(asks: bool, open: bool) -> Option<super::countdown::Live> {
    let text = match (asks, open) {
        (true, _) => "Listening: say more to change it further",
        (false, true) => "Listening: say what to change instead",
        (false, false) => return None,
    };
    Some(super::countdown::Live { text })
}

/// Confirm and Cancel (only Cancel while it works, Close for a note), and
/// how else to answer.
fn buttons(
    p: &Palette,
    panel: Arc<Panel>,
    (asks, working, listening): (bool, bool, bool),
    asked: State<String>,
) -> freya::prelude::Rect {
    let b = |text: &str, look| {
        button(p, look)
            .padding(LABEL_PAD)
            .child(label().text(text.to_string()))
    };
    let (confirms, retries, finishes, cancels) =
        (panel.clone(), panel.clone(), panel.clone(), panel);
    // the instruction said so far goes now: no send phrase, no pause to wait for
    let finishable = listening && finishes.fix_finishes();
    let done = finishable
        .then(|| Primary::new(p, b("Done", Look::Default), move |_| finishes.finish_fix()));
    // a note: the model failed or changed nothing; ask again
    let retry = (!asks && !working).then(|| {
        let press = move |_| {
            let instruction = asked.read().trim().to_string();
            if !instruction.is_empty() {
                retries.refix(instruction);
            }
        };
        Primary::new(p, b("Retry", Look::Default), press)
    });
    let confirm = asks.then(|| {
        let press = move |_| {
            confirms.confirm_fix();
        };
        Primary::new(p, b("Confirm", Look::Default), press)
    });
    let cancel = pressable(
        b(
            if asks || working { "Cancel" } else { "Close" },
            Look::Plain,
        ),
        move |_| cancels.keep_rewrite(),
    );
    let hint = match (asks, working) {
        (true, _) => {
            "\u{201c}blitz send\u{201d} applies it \u{b7} \u{201c}cancel\u{201d} closes it"
        }
        (_, true) if finishable => {
            "Finish: \u{201c}blitz send\u{201d} or Done \u{b7} close: \u{201c}blitz cancel\u{201d}"
        }
        (_, true) => "Say \u{201c}blitz cancel\u{201d} to stop",
        _ => "Say it differently, edit it and press Return, or Retry",
    };
    rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(10.0)
        .maybe_child(confirm)
        .maybe_child(done)
        .maybe_child(retry)
        .child(cancel)
        .child(
            rect().width(Size::flex(1.0)).child(
                label()
                    .text(hint)
                    .font_size(if asks { font::CAPTION } else { font::OVERLINE })
                    .color(if asks { p.fg } else { p.muted })
                    .max_lines(1)
                    .text_overflow(TextOverflow::Ellipsis),
            ),
        )
}
