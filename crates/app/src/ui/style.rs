//! The panel's shapes over its colours (theme.rs): buttons, headings,
//! lines, and the Settings editor's syntax colours.

use super::select::Selectable;
pub use super::theme::{CARD_RADIUS, INNER_RADIUS, Palette, RADIUS, font, theme, use_palette};
use freya::{code_editor::EditorSyntaxTheme, prelude::*};

/// config.toml's colours: comments quiet, [tables] the lime mark, keys
/// the text's colour, strings green, numbers and booleans amber.
pub fn syntax(p: &Palette) -> EditorSyntaxTheme {
    let rgb = Color::from_rgb;
    let (table, key) = (p.mark, p.fg);
    let (string, number) = if p.dark {
        (rgb(0xA7, 0xD7, 0xA0), rgb(0xF0, 0xB4, 0x5A))
    } else {
        (rgb(0x2F, 0x7A, 0x3A), rgb(0xA3, 0x5A, 0x00))
    };
    let punct = Color::lerp(p.field, p.fg, 0.55);
    let base = if p.dark {
        EditorSyntaxTheme::dark()
    } else {
        EditorSyntaxTheme::light()
    };
    EditorSyntaxTheme {
        text: p.fg,
        comment: p.tertiary,
        type_: table,
        property: key,
        variable: key,
        string,
        string_special: string,
        number,
        boolean: number,
        constant: number,
        punctuation: punct,
        punctuation_bracket: punct,
        punctuation_delimiter: punct,
        operator: punct,
        ..base
    }
}

/// How a button looks; theme.rs holds each one's colours.
#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// A raised hairline button.
    Plain,
    /// The primary action (what Return runs), on the accent's ink: only
    /// inside primary.rs's [`Primary`](super::primary::Primary).
    Default,
    /// Borderless and muted: the icons and the tools row.
    Tool,
    /// A neutral raised fill: the model picker, the current Settings page.
    Quiet,
    /// The chosen segment or pill: the ink, flat, its text the accent.
    Picked,
}

pub fn button(p: &Palette, look: Look) -> Button {
    button_if(p, look, true)
}

/// [`button`], faded towards the background while `enabled` is false:
/// Freya's own dimming (x0.9) is no change on a dark panel.
pub fn button_if(p: &Palette, look: Look, enabled: bool) -> Button {
    let b = match look {
        Look::Plain => Button::new(),
        Look::Default => Button::new().filled(),
        Look::Tool => Button::new().flat(),
        Look::Quiet | Look::Picked => Button::new().outline(),
    }
    .enabled(enabled);
    if enabled && look != Look::Picked {
        return b;
    }
    // a primary one goes plain first: its text on a faded fill read 2:1
    let quiet = if look == Look::Default && !enabled {
        Look::Plain
    } else {
        look
    };
    let c = super::theme::button_colors(p, quiet);
    if enabled {
        return b
            .background(c.background)
            .hover_background(c.hover_background)
            .border_fill(c.border_fill)
            .color(c.color);
    }
    let fade = |c: Color| Color::lerp(c, p.bg, 0.55);
    b.background(fade(c.background))
        .hover_background(fade(c.background))
        .border_fill(fade(c.border_fill))
        .color(fade(c.color))
}

/// A raised surface for what belongs together (a settings group, a code
/// block, a thinking trace, the composer): one step off the background,
/// a hairline edge, rounder than a control. Static: no shadow to paint.
pub fn card(p: &Palette) -> Rect {
    rect()
        .width(Size::fill())
        .corner_radius(CARD_RADIUS)
        .background(p.card)
        .border(Border::new().fill(p.line).width(1.0))
}

/// What floats over the window (the model list, the image's bar): a card
/// with a soft shadow under it.
pub fn floating(p: &Palette) -> Rect {
    let shade = super::theme::shadow(p);
    card(p)
        .width(Size::auto())
        .shadow((0.0, 4.0, 14.0, 0.0, shade))
}

/// The ring round a control Tab has focused: Button draws its own in
/// [`button_if`]'s colour, list rows use this.
pub fn ring(p: &Palette) -> Border {
    Border::new()
        .fill(p.mark)
        .width(2.0)
        .alignment(BorderAlignment::Inner)
}

/// Return or Space presses the focused control. Freya presses on them itself
/// only while it sees no screen reader; on macOS any accessibility client
/// asking for the window's tree counts as one for the rest of the run, and
/// then only VoiceOver's Ctrl+Alt+Space presses. This takes over exactly
/// then, so a key never presses twice.
pub fn press_keys(
    press: EventHandler<Event<PressEventData>>,
) -> impl FnMut(Event<KeyboardEventData>) + 'static {
    move |e: Event<KeyboardEventData>| {
        let key = match &e.key {
            Key::Named(NamedKey::Enter) => true,
            Key::Character(c) => c == " ",
            _ => false,
        };
        if key && !e.is_press_event() {
            e.stop_propagation();
            e.prevent_default();
            press.call(e.map(PressEventData::Keyboard));
        }
    }
}

/// `b` pressed by `press`: a click, or Return or Space while it has focus.
pub fn pressable(b: Button, press: impl Into<EventHandler<Event<PressEventData>>>) -> Rect {
    let press = press.into();
    rect()
        .on_key_down(press_keys(press.clone()))
        .child(b.on_press(press))
}

/// A small section label ("Chats · 2", "Selected text · …").
pub fn head(p: &Palette, text: impl Into<String>) -> Label {
    label()
        .text(text.into())
        .font_size(font::OVERLINE)
        .font_weight(FontWeight::SEMI_BOLD)
        .color(p.tertiary)
}

/// One of a few choices, as a pill on a [`track`]: on, in the flat ink;
/// off, bare. Its corners sit inside the track's, its padding in.
pub fn pill(p: &Palette, on: bool) -> Button {
    button(p, if on { Look::Picked } else { Look::Tool }).corner_radius(INNER_RADIUS)
}

/// A [`pill`]'s label weight: the chosen one semibold, besides its colour.
pub fn weight(on: bool) -> FontWeight {
    if on {
        FontWeight::SEMI_BOLD
    } else {
        FontWeight::NORMAL
    }
}

/// The groove a row of [`pill`]s sits in: the tabs, the speech model, the
/// revert box's Replace and Suggest.
pub fn track(p: &Palette) -> Rect {
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(2.0)
        .padding(2.0)
        .corner_radius(RADIUS)
        .background(p.soft)
}

/// A list row's fill (the chats, the model list): hovered (or Tab's) a
/// grey shade; the open or picked one in the accent's ink, as a chosen
/// pill, so chosen reads apart from hovered.
pub fn row_fill(p: &Palette, open: bool, hovered: bool) -> Color {
    // light's flat ink is white (its pills are neutral): its palest stop
    let ink = if p.dark { p.ink_flat } else { p.ink[0] };
    match (open, hovered) {
        (true, true) => Color::lerp(ink, p.accent, 0.08),
        (true, false) => ink,
        (false, true) => Color::lerp(p.soft, p.fg, 0.06),
        (false, false) => Color::TRANSPARENT,
    }
}

/// [`row_fill`] for the open chat: its ink lit toward the sidebar's edge,
/// where the glow beside it starts, plain at its left.
pub fn row_ink(p: &Palette, open: bool, hovered: bool) -> Fill {
    let flat = row_fill(p, open, hovered);
    if !open {
        return flat.into();
    }
    LinearGradient::new()
        .dither(true)
        .angle(90.0) // from the right
        .stop((Color::lerp(flat, p.accent, 0.06), 0.0))
        .stop((flat, 100.0))
        .into()
}

/// One line to select and copy (⌘C), cut with an ellipsis.
pub fn selectable_line(text: impl Into<String>) -> Selectable {
    Selectable::new()
        .span(text.into())
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
}

/// One line, cut with an ellipsis.
pub fn line(text: impl Into<String>) -> Label {
    label()
        .text(text.into())
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
}

/// A multiline field's height for `text` at `width`: `lines.0` lines
/// empty, growing with its wrapped lines (estimated, base-size text) to
/// `lines.1`, then the input scrolls itself (it keeps the caret's line in
/// view). Growing shows a short text whole, with no scrollbar.
pub fn grown_height(text: &str, width: f32, (min, max): (f32, f32)) -> f32 {
    const LINE: f32 = font::line(font::BASE_SIZE);
    const CHAR: f32 = 7.0;
    let per_line = ((width - 16.0) / CHAR).max(1.0);
    let wrapped = |l: &str| (l.chars().count() as f32 / per_line).ceil().max(1.0);
    let lines: f32 = text.split('\n').map(wrapped).sum();
    lines.clamp(min, max) * LINE + 16.0
}
