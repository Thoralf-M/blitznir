//! A box's time left, by its close button: the seconds and a small ring
//! that empties as the time runs out, so it is plain the box goes away by
//! itself and when.

use super::theme::use_palette;
use freya::prelude::*;
use std::time::{Duration, Instant};

/// Redraws a quarter of a second apart: the ring moves smoothly enough
/// for a 5 to 30 s wait, for four tiny repaints a second.
const STEP: Duration = Duration::from_millis(250);

#[derive(PartialEq)]
pub struct Countdown {
    /// The box's whole time, from when it showed.
    pub total: Duration,
    /// Counted from this instead of from when it showed, and restarting
    /// as it moves (the edit's instruction: each word heard restarts its pause).
    pub from: Option<Instant>,
}

impl Component for Countdown {
    fn render(&self) -> impl IntoElement {
        let p = use_palette();
        let shown = use_hook(Instant::now);
        let start = self.from.unwrap_or(shown);
        let mut tick = use_state(|| 0u32);
        let (total, restarts) = (self.total, self.from.is_some());
        use_hook(move || {
            spawn(async move {
                // an empty ring stays empty: no repaints after its time
                while restarts || shown.elapsed() < total {
                    timer(STEP).await;
                    *tick.write() += 1;
                }
            });
        });
        let _ = tick(); // each step renders it again
        let gone = start.elapsed().as_secs_f32() / self.total.as_secs_f32().max(0.1);
        let left = (1.0 - gone).clamp(0.0, 1.0) * 100.0;
        // filled clockwise from the top, the empty part grows with the time
        let pie = ConicGradient::new()
            .stop((p.muted, 0.0))
            .stop((p.muted, left))
            .stop((Color::TRANSPARENT, left))
            .stop((Color::TRANSPARENT, 100.0));
        let secs = self
            .total
            .saturating_sub(start.elapsed())
            .as_secs_f32()
            .ceil();
        let ring = rect()
            .width(Size::px(11.0))
            .height(Size::px(11.0))
            .corner_radius(5.5)
            .border(Border::new().fill(p.muted).width(1.0))
            .background(pie);
        // the seconds too: a ring alone did not say how long is left
        rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(4.0)
            .child(
                label()
                    .text(format!("{secs:.0} s"))
                    .color(p.muted)
                    .font_size(11.0),
            )
            .child(ring)
    }
}

/// Still listening (an edit's preview takes more words): a dot that pulses
/// and what saying more does.
#[derive(PartialEq)]
pub struct Live {
    pub text: &'static str,
}

impl Component for Live {
    fn render(&self) -> impl IntoElement {
        let p = use_palette();
        let mut on = use_state(|| true);
        use_hook(move || {
            spawn(async move {
                loop {
                    timer(Duration::from_millis(600)).await;
                    on.toggle();
                }
            });
        });
        let dot = rect()
            .width(Size::px(8.0))
            .height(Size::px(8.0))
            .corner_radius(4.0)
            .background(if on() { p.accent } else { p.line });
        rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(6.0)
            .child(dot)
            .child(label().text(self.text).color(p.fg))
    }
}
