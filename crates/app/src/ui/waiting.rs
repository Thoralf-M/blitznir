//! The thinking wave behind a line that says Blitznir is working (the fix
//! box's "Fixing…"): zap/wave's stream along the line, clipped round the
//! words, as long as the chat's waiting in its answer's slot
//! (ui/thinking.rs) and run on from the words' end: started under them,
//! the words hid all but its head's blur. The words never move, so it needs
//! no spring and no trail. A canvas behind the line: never a key or a
//! click. 30 frames a second while it fades in, 10 once it rests (core's
//! [`frame`]); none once the line is gone (its timer goes with it).

use super::style::use_palette;
use crate::zap::wave::{self, Cache, Frame, Ink, Stream};
use blitznir_core::wave::{frame, strength};
use freya::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

/// Fading in over this, as the chat's wave does from the ask.
const IN_SECS: f32 = 0.4;
/// The stream's length: the chat's tip waits 150 points into its slot.
const LONG: f32 = 150.0;
/// It starts this far past the words, its tip stays this far inside the
/// right edge, its glow with it.
const GAP: f32 = 4.0;
const EDGE: f32 = 12.0;

/// `note` in `color`, the wave behind it.
#[derive(PartialEq)]
pub struct Waiting {
    pub note: String,
    pub color: Color,
}

impl Component for Waiting {
    fn render(&self) -> impl IntoElement {
        let ink = if use_palette().dark {
            Ink::Light
        } else {
            Ink::Dark
        };
        let start = use_hook(Instant::now);
        let cache = use_hook(|| Rc::new(RefCell::new(Cache::default())));
        // the canvas's and the words' places, in the window
        let origin = use_hook(|| Rc::new(Cell::new((0.0f32, 0.0f32))));
        let words = use_hook(|| Rc::new(Cell::new([0.0f32; 4])));
        use_hook(move || {
            let window = Platform::get().current_window();
            spawn(async move {
                loop {
                    window.request_redraw();
                    timer(frame(start.elapsed())).await;
                }
            });
        });
        let (at, text) = (origin.clone(), words.clone());
        let render = RenderCallback::new(move |ctx| {
            let (ox, oy) = at.get();
            let [x, y, w, h] = text.get();
            let (x, y) = (x - ox, y - oy);
            let t = start.elapsed().as_secs_f32();
            let xa = x + w + GAP;
            let streams = [Stream {
                t,
                xa,
                xb: (xa + LONG).min(ctx.size.width - EDGE),
                // the x-height's middle, where the chat's runs through a line
                y: y + 0.5 * h,
                k: strength(t, IN_SECS, -1.0, 1.0),
                core: 1.0,
            }];
            let f = Frame {
                streams: &streams,
                text: &[[x - 2.0, y, w + 4.0, h]],
                trail: None,
            };
            if let Some(c) = super::canvas(ctx) {
                wave::draw(c, ink, &mut cache.borrow_mut(), &f);
            }
        });
        let canvas = rect()
            .background(render)
            .position(Position::new_absolute().top(0.0).left(0.0))
            .width(Size::percent(100.0))
            .height(Size::percent(100.0))
            .on_sized(move |e: Event<SizedEventData>| {
                origin.set((e.area.min_x(), e.area.min_y()));
            });
        let note = label().text(self.note.clone()).color(self.color).on_sized(
            move |e: Event<SizedEventData>| {
                let a = e.area;
                words.set([a.min_x(), a.min_y(), a.width(), a.height()]);
            },
        );
        rect()
            .width(Size::fill())
            .padding((6.0, 0.0))
            .child(canvas)
            .child(note)
    }
}
