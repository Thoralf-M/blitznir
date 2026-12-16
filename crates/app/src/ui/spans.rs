//! A markdown run's look in an answer: headings, bold, links, code.

use super::{marks::Marks, style::font};
use blitznir_core::markdown::{Run, select::len16};
use freya::prelude::*;

fn heading_size(level: u8) -> f32 {
    let at = usize::from(level.max(1) - 1);
    font::HEADINGS.get(at).copied().unwrap_or(font::BODY)
}

pub fn span(r: &Run, fg: Color) -> Span<'static> {
    let s = &r.style;
    let mut span = Span::new(r.text.clone()).color(fg);
    if s.heading > 0 {
        span = span
            .font_size(heading_size(s.heading))
            .font_weight(FontWeight::BOLD);
    }
    if s.bold {
        span = span.font_weight(FontWeight::BOLD);
    }
    if s.italic {
        span = span.font_slant(FontSlant::Italic);
        if let Some(f) = font::ITALIC {
            span = span.font_family(f);
        }
    }
    if s.strike {
        span = span.text_decoration(TextDecoration::LineThrough);
    } else if s.link.is_some() {
        span = span.text_decoration(TextDecoration::Underline);
    }
    if s.code {
        span = span.font_family("monospace");
    }
    span
}

/// A Markdown rule: a hairline.
pub fn rule(p: &super::style::Palette) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(1.0))
        .background(p.line)
}

/// Markdown's gap between paragraphs, before a list or a heading, is a
/// blank line inside one paragraph: at 14 pt with 1.4 leading a whole 20 pt,
/// so "Pros:" stood a line and a half off its bullets. A blank line takes the
/// size of its newline, so each one (a '\n' right after another) is set at
/// 6 pt, about 8 pt tall; before a heading at 14, its 20.
pub fn spaced(
    marks: &Marks,
    r: &Run,
    at: usize,
    (fg, heading_next): (Color, bool),
) -> Vec<Span<'static>> {
    let (mut out, mut from, mut prev) = (vec![], 0, '\0');
    // a blank line set at `gap` pt (None: as it is)
    let push = |text: &str, from16: usize, gap: Option<f32>, out: &mut Vec<Span<'static>>| {
        let piece = Run {
            text: text.to_string(),
            style: r.style.clone(),
        };
        for s in marks.spans(&piece, at + from16, fg) {
            out.push(match gap {
                Some(g) => s.font_size(g),
                None => s,
            });
        }
    };
    for (i, c) in r.text.char_indices() {
        if c == '\n' && prev == '\n' {
            let before = &r.text[from..i];
            if !before.is_empty() {
                push(before, len16(&r.text[..from]), None, &mut out);
            }
            // only the run's last blank line stands over the heading after it
            let last = i + 1 == r.text.len();
            let gap = if heading_next && last { 14.0 } else { 6.0 };
            push("\n", len16(&r.text[..i]), Some(gap), &mut out);
            from = i + 1;
        }
        prev = c;
    }
    if from < r.text.len() {
        push(&r.text[from..], len16(&r.text[..from]), None, &mut out);
    }
    out
}
