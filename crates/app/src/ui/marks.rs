//! Find's marks in a chat paragraph, as Chrome shows them: every match on
//! yellow, the one shown on orange, its text black on both, in either theme.
//! A paragraph has one highlight colour (the selection's), so a box behind
//! it paints the marks, from where its text was laid out.

use super::{canvas, spans::span, style::Palette};
use blitznir_core::markdown::{Run, find::cut};
use freya::{
    engine::prelude::{Paint, Rect as SkRect, RectHeightStyle, RectWidthStyle},
    prelude::*,
};

/// One paragraph's marks, as UTF-16 ranges of its text; `now`, the match
/// shown, is among `found`.
#[derive(Clone, Default)]
pub struct Marks {
    pub found: Vec<(usize, usize)>,
    pub now: Option<(usize, usize)>,
}

impl Marks {
    /// `r`, which starts at offset `from` of the paragraph, as spans: what a
    /// mark holds in black, readable on yellow and orange alike.
    pub fn spans(&self, p: &Palette, r: &Run, from: usize, fg: Color) -> Vec<Span<'static>> {
        let part = |(text, marked): (String, bool)| {
            let s = span(
                p,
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
        if self.found.is_empty() {
            return at.child(text);
        }
        let (yellow, orange) = (p.found, p.found_now);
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
            let all = self.found.iter().map(|&r| (r, yellow));
            for ((from, to), color) in all.chain(self.now.map(|r| (r, orange))) {
                paint.set_color(color);
                let tight = (RectHeightStyle::Tight, RectWidthStyle::Tight);
                for b in laid
                    .paragraph
                    .get_rects_for_range(from..to, tight.0, tight.1)
                {
                    let r = b.rect;
                    let r = SkRect::new(
                        r.left / scale,
                        r.top / scale,
                        r.right / scale,
                        r.bottom / scale,
                    );
                    c.draw_rect(r, &paint);
                }
            }
        });
        at.background(draw).child(text)
    }
}
