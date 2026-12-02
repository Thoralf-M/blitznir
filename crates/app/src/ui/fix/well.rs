//! The edit box's well: the text the edit changes while the model works,
//! then the edit as two texts, before over after.

use super::{super::style::Palette, Preview};
use blitznir_core::textproc::diff::Part;
use freya::prelude::*;

/// The text the edit changes (then the edit), on a sunk fill as the chat's
/// code blocks are, readable over the box's glow; while the model works, its
/// wave above it, where the edit will show: nothing below moves then.
pub(super) fn text_well(p: &Palette, preview: &Preview) -> freya::prelude::Rect {
    let fixing = preview.working && !preview.instruction.is_empty();
    let wave = (fixing && preview.note.is_some()).then(|| {
        let note = preview.note.clone().unwrap_or_default();
        super::super::waiting::Waiting { note, color: p.fg }.into_element()
    });
    rect()
        .width(Size::fill())
        .height(Size::flex(1.0))
        .padding((8.0, 10.0))
        .spacing(6.0)
        .corner_radius(super::super::theme::RADIUS)
        .background(p.sunk)
        .border(Border::new().fill(p.line).width(1.0))
        .maybe_child(wave)
        .child(
            ScrollView::new()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(subject(p, preview)),
        )
}

/// The text it changes: while it works, the field's as it is; then the
/// edit as two texts, before over after, what went marked red in the one
/// and what came green in the other (struck and new words in one line
/// were hard to read).
fn subject(p: &Palette, preview: &Preview) -> Element {
    if preview.note.is_some() {
        let t = paragraph().width(Size::fill());
        return t
            .span(Span::new(preview.subject.clone()).color(p.fg))
            .into_element();
    }
    let red = Color::from_argb(90, p.critical.r(), p.critical.g(), p.critical.b());
    let green = Color::from_argb(90, p.accent.r(), p.accent.g(), p.accent.b());
    let side = |name: &str, keep: fn(&Part) -> Option<(&str, bool)>, mark: Color| {
        let (mut text, mut marks, mut at) = (String::new(), vec![], 0);
        for (s, changed) in preview.parts.iter().filter_map(keep) {
            let n = s.encode_utf16().count(); // Skia's ranges count UTF-16
            if changed {
                marks.push((at, at + n));
            }
            (at, text) = (at + n, text + s);
        }
        // nothing left: said so, an empty box read as a broken one
        let empty = text.is_empty();
        let words = paragraph()
            .width(Size::fill())
            .highlights(Some(marks))
            .highlight_color(mark)
            .span(Span::new(text).color(p.fg))
            .maybe(empty, |t| t.span(Span::new("(empty)").color(p.muted)));
        rect()
            .width(Size::fill())
            .spacing(2.0)
            .child(
                label()
                    .text(name.to_string())
                    .font_size(11.0)
                    .color(p.muted),
            )
            .child(words)
    };
    rect()
        .width(Size::fill())
        .spacing(8.0)
        .child(side(
            "Before",
            |part| match part {
                Part::Same(s) => Some((s, false)),
                Part::Gone(s) => Some((s, true)),
                Part::New(_) => None,
            },
            red,
        ))
        .child(side(
            "After",
            |part| match part {
                Part::Same(s) => Some((s, false)),
                Part::New(s) => Some((s, true)),
                Part::Gone(_) => None,
            },
            green,
        ))
        .into_element()
}

/// The edit's two texts, before and after.
pub(super) fn sides(parts: &[Part]) -> (String, String) {
    let (mut old, mut new) = (String::new(), String::new());
    for part in parts {
        match part {
            Part::Same(s) => (old.push_str(s), new.push_str(s)),
            Part::Gone(s) => (old.push_str(s), ()),
            Part::New(s) => ((), new.push_str(s)),
        };
    }
    (old, new)
}
