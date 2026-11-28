//! Freya's per-widget themes, from the tokens (theme.rs): the built-in
//! buttons, fields, switch, slider, scrollbar, tooltip, menus, tables and
//! the Settings editor look like the rest without colours at each call.

use super::{
    style::Look,
    theme::{CARD_RADIUS, Palette, RADIUS, button_colors, font},
};
use freya::{
    code_editor::{EditorTheme, EditorThemePreference},
    prelude::*,
};

fn c(color: Color) -> Preference<Color> {
    Preference::Specific(color)
}

fn radius(r: f32) -> Preference<CornerRadius> {
    Preference::Specific(CornerRadius::new_all(r))
}

pub(super) fn buttons(theme: &mut Theme, p: &Palette) {
    let looks = [
        ("button", Look::Plain),
        ("filled_button", Look::Default),
        ("flat_button", Look::Tool),
        ("outline_button", Look::Quiet),
    ];
    for (key, look) in looks {
        let b = button_colors(p, look);
        theme.set(
            key,
            ButtonColorsThemePreference {
                background: c(b.background),
                hover_background: c(b.hover_background),
                border_fill: c(b.border_fill),
                focus_border_fill: c(b.focus_border_fill),
                color: c(b.color),
            },
        );
    }
    theme.set(
        "button_layout",
        ButtonLayoutThemePreference {
            padding: Preference::Specific(Gaps::new(4.0, 10.0, 4.0, 10.0)),
            margin: Preference::Specific(Gaps::new_all(0.0)),
            corner_radius: radius(RADIUS),
            width: Preference::Specific(Size::Inner),
            height: Preference::Specific(Size::Inner),
        },
    );
}

pub(super) fn fields(theme: &mut Theme, p: &Palette) {
    theme.set(
        "input",
        InputColorsThemePreference {
            background: c(p.field),
            focus_background: c(p.field),
            color: c(p.fg),
            placeholder_color: c(p.muted),
            border_fill: c(p.line),
            focus_border_fill: c(p.focus),
        },
    );
    // the composer's: it sits on its own card, borderless
    theme.set(
        "flat_input",
        InputColorsThemePreference {
            background: c(Color::TRANSPARENT),
            focus_background: c(Color::TRANSPARENT),
            color: c(p.fg),
            placeholder_color: c(p.muted),
            border_fill: c(Color::TRANSPARENT),
            focus_border_fill: c(Color::TRANSPARENT),
        },
    );
    let layout = |r: f32, (v, h): (f32, f32)| InputLayoutThemePreference {
        corner_radius: radius(r),
        padding: Preference::Specific(Gaps::new(v, h, v, h)),
    };
    // 8 all round: the composer's wrapping copy (dictation.rs PAD) mirrors it
    theme.set("input_layout", layout(RADIUS, (8.0, 8.0)));
    // compact fields (the searches, a chat's title): the buttons' corners
    theme.set("compact_input_layout", layout(RADIUS, (4.0, 10.0)));
    let editor = EditorTheme {
        background: p.field,
        text: p.fg,
        gutter_unselected: p.tertiary,
        gutter_selected: p.fg,
        line_selected_background: p.soft,
        // its selection, blue as everywhere else
        highlight: p.select,
        // Freya draws the caret as a block over the glyph: see-through,
        // the glyph reads under it
        cursor: p.fg.with_a(90),
        ..if p.dark {
            EditorTheme::dark()
        } else {
            EditorTheme::light()
        }
    };
    theme.set("code_editor", EditorThemePreference::from(editor));
}

pub(super) fn controls(theme: &mut Theme, p: &Palette) {
    let (off, knob_off, knob_on) = if p.dark {
        (p.picked, p.muted, p.bg)
    } else {
        (
            Color::from_rgb(0xDA, 0xDF, 0xDC),
            Color::WHITE,
            Color::WHITE,
        )
    };
    theme.set(
        "switch",
        SwitchColorsThemePreference {
            background: c(off),
            thumb_background: c(knob_off),
            toggled_background: c(p.accent),
            toggled_thumb_background: c(knob_on),
            focus_border_fill: c(p.mark),
        },
    );
    // a switch the height of a line of the form, not Freya's 48x28 one: a
    // knob 4 under the track's height, its travel what the track leaves
    // inside its padding, 34 - 2*2 = 14 (the knob) + 16
    let n = Preference::Specific;
    theme.set(
        "switch_layout",
        SwitchLayoutThemePreference {
            margin: Preference::Specific(Gaps::new_all(0.0)),
            width: n(34.0),
            height: n(18.0),
            padding: n(2.0),
            thumb_size: n(14.0),
            toggled_thumb_size: n(14.0),
            pressed_thumb_size_offset: n(2.0),
            thumb_offset: n(0.0),
            toggled_thumb_offset: n(16.0),
        },
    );
    theme.set(
        "slider",
        SliderThemePreference {
            background: c(p.line),
            thumb_background: c(p.card),
            thumb_inner_background: c(p.accent),
            border_fill: c(p.line),
        },
    );
    theme.set(
        "scrollbar",
        ScrollBarThemePreference {
            background: c(Color::TRANSPARENT),
            thumb_background: c(p.mix(p.line, 0.15)),
            hover_thumb_background: c(p.mix(p.line, 0.45)),
            active_thumb_background: c(p.muted),
            thumb_cross_size: n(5.0),
            expanded_thumb_cross_size: n(8.0),
            opacity: n(0.0),
            expanded_opacity: n(220.0),
            cross_gap: n(0.0),
            expanded_cross_gap: n(3.0),
        },
    );
}

pub(super) fn overlays(theme: &mut Theme, p: &Palette) {
    theme.set(
        "tooltip",
        TooltipThemePreference {
            background: c(p.card),
            color: c(p.fg),
            border_fill: c(p.line),
            font_size: Preference::Specific(font::CAPTION),
        },
    );
    theme.set(
        "menu_container",
        MenuContainerThemePreference {
            background: c(p.card),
            padding: Preference::Specific(Gaps::new_all(4.0)),
            shadow: Preference::Reference("shadow"),
            border_fill: c(p.line),
            corner_radius: radius(CARD_RADIUS),
        },
    );
    theme.set(
        "menu_item",
        MenuItemThemePreference {
            background: c(Color::TRANSPARENT),
            hover_background: c(p.soft),
            select_background: c(p.soft),
            border_fill: c(Color::TRANSPARENT),
            focus_border_fill: c(p.mark),
            corner_radius: radius(RADIUS),
            color: c(p.fg),
            select_color: c(p.fg),
        },
    );
    theme.set(
        "table",
        TableThemePreference {
            background: c(p.card),
            row_background: c(Color::TRANSPARENT),
            hover_row_background: c(p.soft),
            divider_fill: c(p.line),
            corner_radius: radius(CARD_RADIUS),
            color: c(p.fg),
        },
    );
}
