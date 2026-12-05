//! Hands-free's note (panel/note.rs): at the top of the screen, what was
//! heard and what came of it; when nothing did, what can be said. A window of
//! its own, shown without taking the key focus; it ends by itself, or at its x.

use super::{
    icons::{self, icon_button},
    style::{self, Palette, font},
};
use crate::panel::Panel;
use blitznir_core::platform::Rect;
use freya::{prelude::*, winit::window::WindowLevel};
use std::sync::Arc;

/// The note's one line and, after a miss, the phrases and what each does.
#[derive(Clone, PartialEq)]
pub struct Note {
    pub text: String,
    pub help: Vec<(String, &'static str)>,
    /// How long it shows: the countdown by its x.
    pub show: std::time::Duration,
}

pub const WIDTH: f64 = 460.0;
const LINE: f64 = 18.0;
/// A table row: its rule, its line and the padding around it.
const ROW: f64 = 24.0;
/// The table's head row ("Say", "Does").
const HEAD: f64 = 16.0;
/// The phrase column.
const SAY: f32 = 118.0;

impl Note {
    pub fn height(&self) -> f64 {
        let help = match self.help.is_empty() {
            true => 0.0,
            false => 10.0 + HEAD + ROW * self.help.len() as f64,
        };
        20.0 + LINE + help
    }
}

pub fn config(panel: Arc<Panel>, note: Note, at: Rect) -> WindowConfig {
    WindowConfig::new(move || app(Some(panel.clone()), note.clone()))
        .with_title("Blitznir note")
        .with_app_id(crate::APP_ID)
        .with_size(at.w, at.h)
        .with_decorations(false)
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

/// The note's content (pub for the UI tests, which render it headless:
/// no panel, an x that does nothing).
pub fn app(panel: Option<Arc<Panel>>, note: Note) -> Element {
    let theme = use_init_theme(|| style::theme(super::dark()));
    let p = Palette::of(&theme.read());
    // one row per phrase: what to say, strong, beside what it does, muted,
    // a rule under each, so a row reads as one
    let row = |say: &str, does: &str, p: &Palette| {
        let cell = |w: Size, text: Element| rect().width(w).child(text);
        rect()
            .horizontal()
            .width(Size::fill())
            .cross_align(Alignment::Center)
            .padding((4.0, 2.0))
            .child(cell(
                Size::px(SAY),
                label()
                    .text(format!("\u{201c}{say}\u{201d}"))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .max_lines(1)
                    .into_element(),
            ))
            .child(cell(
                Size::flex(1.0),
                label()
                    .text(does.to_string())
                    .color(p.muted)
                    .max_lines(1)
                    .text_overflow(TextOverflow::Ellipsis)
                    .into_element(),
            ))
    };
    let help = (!note.help.is_empty()).then(|| {
        let heading = |t: &str| {
            label()
                .text(t.to_string())
                .color(p.muted)
                .font_size(font::OVERLINE)
        };
        let mut list = rect().width(Size::fill()).content(Content::flex()).child(
            rect()
                .horizontal()
                .padding((0.0, 2.0, 2.0, 2.0))
                .child(rect().width(Size::px(SAY)).child(heading("Say")))
                .child(heading("Does")),
        );
        for (say, does) in &note.help {
            let rule = rect()
                .width(Size::fill())
                .height(Size::px(1.0))
                .background(p.line);
            list = list.child(rule).child(row(say, does, &p));
        }
        list
    });
    rect()
        .expanded()
        .background(super::glow::wash(&p, super::glow::BOX))
        .corner_radius(super::theme::CARD_RADIUS)
        .color(p.fg)
        .font_size(font::CAPTION)
        .border(Border::new().fill(p.line).width(1.0))
        .padding((10.0, 14.0))
        .spacing(10.0)
        .child(top(&p, panel, note.text, note.show))
        .maybe_child(help)
        .into_element()
}

/// The heard line and the x that closes the note.
fn top(
    p: &Palette,
    panel: Option<Arc<Panel>>,
    text: String,
    total: std::time::Duration,
) -> impl IntoElement {
    let close = icon_button(p, icons::X, "Close", true, move |_| {
        if let Some(panel) = &panel {
            panel.close_note();
        }
    });
    rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .child(
            rect().width(Size::flex(1.0)).child(
                label()
                    .text(text)
                    .max_lines(1)
                    .text_overflow(TextOverflow::Ellipsis),
            ),
        )
        .spacing(6.0)
        .child(super::countdown::Countdown { total, from: None })
        .child(close)
}
