//! Find's marks in a chat paragraph, as Chrome shows them: every match on
//! yellow, the one shown on orange, its text black on both, in either theme.
//! A paragraph has one highlight colour (the selection's), so a box behind
//! it paints the marks, from where its text was laid out.

use super::{canvas, spans::span, style::Palette};
use blitznir_core::markdown::{
    Run,
    find::{cut, find},
    select::Piece,
};
use freya::{
    engine::prelude::{Paint, Rect as SkRect, RectHeightStyle, RectWidthStyle},
    prelude::*,
};

/// One paragraph's marks, as UTF-16 ranges of its text; `now`, the match
/// shown, is among `found`.
#[derive(Clone, Default, PartialEq)]
pub struct Marks {
    pub found: Vec<(usize, usize)>,
    pub now: Option<(usize, usize)>,
    /// Inline code: a quiet chip behind each, under any match.
    pub chips: Vec<(usize, usize)>,
    /// The selection: no chip under it, its blue one even fill.
    pub selected: Option<(usize, usize)>,
}

/// `r` without the parts in `cuts`.
fn minus((from, to): (usize, usize), cuts: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut out = vec![(from.min(to), from.max(to))];
    for &(a, b) in cuts {
        out = (out.into_iter())
            .flat_map(|(x, y)| [(x, y.min(a)), (x.max(b), y)])
            .filter(|(x, y)| x < y)
            .collect();
    }
    out
}

impl Marks {
    /// `query`'s matches in `text`, one paragraph (a thinking trace).
    pub fn in_text(text: &str, query: &str) -> Marks {
        let piece = Piece {
            text: text.to_string(),
            sep: "",
        };
        let found = find(&[piece], query).into_iter();
        Marks {
            found: found.map(|((_, a), (_, b))| (a, b)).collect(),
            ..Marks::default()
        }
    }

    /// The paragraph's selection highlight: `sel` without the matches, so
    /// a match in it keeps its opaque yellow or orange (the see-through blue
    /// over yellow turned it lime, the accent's colour).
    pub fn lit(&self, sel: Option<(usize, usize)>) -> Option<Vec<(usize, usize)>> {
        sel.map(|r| minus(r, &self.found))
    }

    /// `text` as spans, what a mark holds black ([`Marks::spans`]).
    pub fn plain(&self, text: &str) -> Vec<Span<'static>> {
        let part = |(t, marked): (String, bool)| match marked {
            true => Span::new(t).color(Color::BLACK),
            false => Span::new(t),
        };
        cut(text, 0, &self.found).into_iter().map(part).collect()
    }

    /// `r`, which starts at offset `from` of the paragraph, as spans: what a
    /// mark holds in black, readable on yellow and orange alike.
    pub fn spans(&self, r: &Run, from: usize, fg: Color) -> Vec<Span<'static>> {
        let part = |(text, marked): (String, bool)| {
            let s = span(
                &Run {
                    text,
                    style: r.style.clone(),
                },
                fg,
            );
            if marked { s.color(Color::BLACK) } else { s }
        };
        cut(&r.text, from, &self.found)
            .into_iter()
            .map(part)
            .collect()
    }

    /// `text` (whose layout `holder` receives) over a box painting the marks.
    pub fn behind(self, p: &Palette, text: Paragraph, holder: ParagraphHolder) -> Rect {
        let at = rect().width(Size::fill());
        if self.found.is_empty() && self.chips.is_empty() {
            return at.child(text);
        }
        let (yellow, orange, chip) = (p.found, p.found_now, p.soft);
        let draw = RenderCallback::new(move |ctx| {
            let Some(c) = canvas(ctx) else {
                return;
            };
            let laid = holder.0.borrow();
            let Some(laid) = laid.as_ref() else {
                return;
            };
            let scale = laid.scale_factor as f32;
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            let boxes = |(from, to): (usize, usize)| {
                let tight = (RectHeightStyle::Tight, RectWidthStyle::Tight);
                let rects = laid
                    .paragraph
                    .get_rects_for_range(from..to, tight.0, tight.1);
                rects.into_iter().map(move |b| {
                    let r = b.rect;
                    SkRect::new(
                        r.left / scale,
                        r.top / scale,
                        r.right / scale,
                        r.bottom / scale,
                    )
                })
            };
            // a chip reaches 3 pt past its text, into the spaces beside it
            paint.set_color(chip);
            let bare = |&r: &(usize, usize)| match self.selected {
                Some(s) => minus(r, &[(s.0.min(s.1), s.0.max(s.1))]),
                None => vec![r],
            };
            for r in self.chips.iter().flat_map(bare).flat_map(boxes) {
                c.draw_round_rect(r.with_outset((3.0, 0.0)), 4.0, 4.0, &paint);
            }
            let all = self.found.iter().map(|&r| (r, yellow));
            for (range, color) in all.chain(self.now.map(|r| (r, orange))) {
                paint.set_color(color);
                for r in boxes(range) {
                    c.draw_rect(r, &paint);
                }
            }
        });
        at.background(draw).child(text)
    }
}
