//! The panel's colours, the one source of them: a set of design tokens for
//! dark and one for light ([`Palette`], what components read), and the
//! Freya theme built from them, so built-in widgets (inputs, switches,
//! sliders, scrollbars, tooltips, menus, tables, the editor) match without
//! colours of their own at each call.

use super::{style::Look, theme_parts};
use freya::{code_editor::CodeEditorThemeExt, prelude::*};

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    /// The window behind everything.
    pub bg: Color,
    pub fg: Color,
    /// Secondary text: help, a thinking trace, table heads.
    pub muted: Color,
    /// Tertiary text: section labels, times, hints.
    pub tertiary: Color,
    /// Hairlines: rules, field and card edges.
    pub line: Color,
    /// A quiet fill: a hover, a pill that is off, an inline code chip.
    pub soft: Color,
    /// The sidebar's background.
    pub side: Color,
    /// A text field's inside.
    pub field: Color,
    /// A raised surface: a card or group, one step off the background.
    pub card: Color,
    /// A code block: a card's fill, a step off the text around it.
    pub sunk: Color,
    /// The chosen one of a few (a tab, a segment), raised off its track:
    /// neutral, as the lime is kept for actions.
    pub picked: Color,
    /// The accent, flat: a switch, checkbox, radio or slider that is on.
    pub accent: Color,
    /// Text and icons on the flat accent.
    pub on_accent: Color,
    /// The accent as text: on the primary button's ink, a chosen segment,
    /// a link.
    pub accent_text: Color,
    /// The primary button's fill, top to bottom (stops at 0, 68 and 100 %),
    /// at rest and hovered; pressed, one flat colour.
    pub ink: [Color; 3],
    pub ink_hover: [Color; 3],
    pub ink_pressed: Color,
    /// A chosen segment or pill: the ink as one flat colour.
    pub ink_flat: Color,
    /// The ink's edge: a hairline of accent, barely there.
    pub ink_edge: Color,
    /// The accent fill's edge (light: lime alone melts into white).
    pub accent_edge: Color,
    /// The lime as a thin mark: radios, the keyboard's focus ring, the
    /// current page's bar. Never text to read.
    pub mark: Color,
    /// A focused field's edge: neutral, as lime fights Find's yellow.
    pub focus: Color,
    /// An error's text: red, dark enough to read on the field.
    pub critical: Color,
    /// A warning's text: amber, dark enough to read on the background.
    pub warn: Color,
    /// Selected text: blue, see-through so the text stays on top, light
    /// enough that muted text under it (a thinking trace, on its card) reads
    /// 4.5:1; yellow and orange belong to Find's matches.
    pub select: Color,
    /// Find's matches in a chat, as Chrome marks them: yellow, the one shown
    /// orange; opaque, the text on them black (marks.rs).
    pub found: Color,
    pub found_now: Color,
    pub dark: bool,
}

const fn rgb(hex: u32) -> Color {
    Color::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Palette {
    /// Near-black with a faint green cast; each surface one step up; the
    /// accent a soft green, its primary button a dark green ink.
    pub const DARK: Palette = Palette {
        bg: rgb(0x0E100F),
        fg: rgb(0xE6EAE8),
        muted: rgb(0x9AA39E), // 7.4:1 on bg; 4.6:1 under the selection on a card
        tertiary: rgb(0x7C837F), // 4.9:1 on bg, 4.8:1 on the sidebar
        line: rgb(0x272C29),
        soft: rgb(0x1D211F),
        side: rgb(0x121413),
        field: rgb(0x0B0D0C),
        card: rgb(0x161917),
        sunk: rgb(0x161917),
        picked: rgb(0x2E3430),
        accent: rgb(0x8BD598),
        on_accent: rgb(0x0E100F), // 11:1 on the accent
        // 7.5:1 on the ink's lightest stop (hovered top), 11.7:1 pressed
        accent_text: rgb(0xA6E5B0),
        ink: [rgb(0x203829), rgb(0x16281D), rgb(0x1A2F21)],
        ink_hover: [rgb(0x24432F), rgb(0x1B3222), rgb(0x203827)],
        ink_pressed: rgb(0x0F2015),
        ink_flat: rgb(0x1A2E23),                          // the ink's mean
        ink_edge: Color::from_argb(15, 0x8B, 0xD5, 0x98), // 6 %
        accent_edge: rgb(0x8BD598),
        mark: rgb(0x8BD598),
        focus: rgb(0x5E6561), // 3:1 on a field: an edge that must show
        critical: rgb(0xFF7A70),
        warn: rgb(0xF5C15A),
        // a third blue: muted text (a thinking trace) under it stays 4.5:1
        select: Color::from_argb(80, 51, 120, 230),
        found: rgb(0xFFFF00),
        found_now: rgb(0xFF9632),
        dark: true,
    };

    /// Off-white, cards white, the same lime as a fill with a darker edge;
    /// lime as a line goes olive, as lime on white does not show.
    pub const LIGHT: Palette = Palette {
        bg: rgb(0xF7F8F7),
        fg: rgb(0x141917),
        muted: rgb(0x555C58), // 6.6:1 on bg; 4.6:1 under the selection on a chip
        tertiary: rgb(0x646B67), // 5.1:1 on bg, 4.9:1 on the sidebar
        line: rgb(0xE3E7E5),
        soft: rgb(0xECEEED),
        side: rgb(0xF1F3F2),
        field: rgb(0xFFFFFF),
        card: rgb(0xFFFFFF),
        sunk: rgb(0xEEF0EF),
        picked: rgb(0xFFFFFF),
        // the dark theme's mint, deepened: 3.8:1 on white, a switch reads
        accent: rgb(0x3A9453),
        on_accent: rgb(0xFFFFFF),
        // 5.7:1 on the ink's darkest (pressed), 6.5:1 at rest
        accent_text: rgb(0x1F5A30),
        // a pale mint ink, the dark theme's valley turned light
        ink: [rgb(0xDFF2E3), rgb(0xD2EBD7), rgb(0xD8EFDD)],
        ink_hover: [rgb(0xD6EEDB), rgb(0xC8E5CF), rgb(0xCFE9D5)],
        ink_pressed: rgb(0xBFE0C7),
        ink_flat: rgb(0xFFFFFF),
        ink_edge: Color::from_argb(77, 0x3A, 0x94, 0x53), // 30 %
        accent_edge: rgb(0x3A9453),
        mark: rgb(0x2F7A44),  // 5.3:1 on white
        focus: rgb(0x8E9692), // 3:1 on white
        critical: rgb(0xC0261E),
        warn: rgb(0x9A5B00),
        select: Color::from_argb(64, 51, 140, 255), // ~ #CCE2FF on white
        found: rgb(0xFFFF00),
        found_now: rgb(0xFF9632),
        dark: false,
    };

    /// The tokens a theme from [`theme`] was built of.
    pub fn of(theme: &Theme) -> Palette {
        if theme.name == "dark" {
            Palette::DARK
        } else {
            Palette::LIGHT
        }
    }

    pub(super) fn mix(&self, a: Color, t: f32) -> Color {
        Color::lerp(a, self.fg, t)
    }
}

/// The palette of the theme in use; the component follows its changes.
pub fn use_palette() -> Palette {
    Palette::of(&use_theme().read())
}

/// Freya's sheet, every slot from the tokens: its widgets' themes refer to
/// these by name.
fn sheet(p: &Palette) -> ColorsSheet {
    ColorsSheet {
        primary: p.accent,
        secondary: Color::lerp(p.accent, p.bg, 0.6),
        tertiary: Color::lerp(p.accent, p.fg, 0.15),
        success: p.accent,
        warning: p.warn,
        error: p.critical,
        info: Color::from_rgb(51, 120, 230),
        background: p.bg,
        surface_primary: p.line,
        surface_secondary: p.soft,
        surface_tertiary: p.card,
        surface_inverse: p.mix(p.line, 0.3),
        surface_inverse_secondary: p.mix(p.line, 0.45),
        surface_inverse_tertiary: p.muted,
        border: p.line,
        border_focus: p.focus,
        border_disabled: p.soft,
        text_primary: p.fg,
        text_secondary: p.muted,
        text_placeholder: p.muted,
        text_inverse: p.on_accent,
        text_highlight: p.mark,
        focus: p.soft,
        active: p.line,
        disabled: p.soft,
        overlay: Color::from_af32rgb(0.5, 0, 0, 0),
        shadow: shadow(p),
    }
}

/// The theme for the system's light or dark: Freya's widget themes over our
/// sheet, the ones we style further set here.
pub fn theme(dark: bool) -> Theme {
    let p = if dark { Palette::DARK } else { Palette::LIGHT };
    let mut theme = if dark {
        dark_theme().with_dark_code_editor()
    } else {
        light_theme().with_light_code_editor()
    };
    theme.colors = sheet(&p);
    theme_parts::buttons(&mut theme, &p);
    theme_parts::fields(&mut theme, &p);
    theme_parts::controls(&mut theme, &p);
    theme_parts::overlays(&mut theme, &p);
    theme
}

/// The type scale, the one source of font sizes, in pt. The roles carry
/// the names of Freya's TypographyScale (base_size, body, title, subtitle,
/// caption, overline) where one fits, so moving to it is a rename. Control
/// has no const: buttons and fields take the window's [`font::BASE_SIZE`].
pub mod font {
    /// Italic's family on macOS: the window's (.AppleSystemUIFont) has no
    /// italic face, so Skia slanted it 14°; "System Font" brings SF's own
    /// italic, 12° and drawn as italic.
    pub const ITALIC: Option<&str> = if cfg!(target_os = "macos") {
        Some("System Font")
    } else {
        None
    };
    /// The window's text: chrome, fields, buttons, a setting's name.
    pub const BASE_SIZE: f32 = 13.0;
    /// A chat's prose: the chrome's size, so a narrow window holds more of
    /// an answer without scrolling.
    pub const BODY: f32 = BASE_SIZE;
    /// A settings page's title; a markdown `#`.
    pub const TITLE: f32 = 20.0;
    /// A chat's name, the Settings and About headings.
    pub const SUBTITLE: f32 = 15.0;
    /// Secondary text: help, errors, the status line, a thinking trace,
    /// tooltips, small buttons.
    pub const CAPTION: f32 = 12.0;
    /// The smallest: section labels, times, notes, counts, pill labels.
    pub const OVERLINE: f32 = 11.0;
    /// Monospace: code blocks, config.toml's editor, a capture's text.
    pub const CODE: f32 = 12.0;
    /// Markdown headings `#` to `####`; deeper ones are body text.
    pub const HEADINGS: [f32; 4] = [TITLE, 18.0, 16.0, 14.0];

    /// A line's height at `size` with a leading of 1.4 (CodeEditor's and our
    /// fields' default), in whole pixels as layout rounds it.
    pub const fn line(size: f32) -> f32 {
        (size * 1.4) as i32 as f32
    }
}

/// Corner radii: a control, a raised card, and a pill (fully round).
pub const RADIUS: f32 = 8.0;
pub const CARD_RADIUS: f32 = 12.0;
/// A control inside a [`RADIUS`] group with 2 pt padding: concentric corners.
pub const INNER_RADIUS: f32 = RADIUS - 2.0;

/// Under what floats: menus, the model list, the image's bar.
pub fn shadow(p: &Palette) -> Color {
    Color::from_af32rgb(if p.dark { 0.45 } else { 0.10 }, 0, 0, 0)
}

/// A [`Look`]'s colours, enabled; style.rs fades them when it is not.
pub fn button_colors(p: &Palette, look: Look) -> ButtonColorsTheme {
    let (background, hover_background, border_fill, color) = match look {
        Look::Plain => (p.card, p.soft, p.line, p.fg),
        // see-through: primary.rs paints the ink under it
        Look::Default => (
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            p.ink_edge,
            p.accent_text,
        ),
        // its hover a tint of the text: it shows on any surface, a dark disc too
        Look::Tool => (
            Color::TRANSPARENT,
            p.fg.with_a(22),
            Color::TRANSPARENT,
            p.muted,
        ),
        // a hairline holds its shape; dark: the soft fill, picked's grey read
        // too bright for the header's model picker
        Look::Quiet => {
            let fill = if p.dark { p.soft } else { p.picked };
            // its hover a tenth toward the text: 6 % did not show
            (fill, p.mix(fill, 0.1), p.mix(p.line, 0.12), p.fg)
        }
        // light: as Quiet, until its own design
        Look::Picked if !p.dark => return button_colors(p, Look::Quiet),
        Look::Picked => (
            p.ink_flat,
            Color::lerp(p.ink_flat, p.accent, 0.04),
            p.ink_edge,
            p.accent_text,
        ),
    };
    ButtonColorsTheme {
        background,
        hover_background,
        border_fill,
        focus_border_fill: if look == Look::Default { p.fg } else { p.mark },
        color,
    }
}
