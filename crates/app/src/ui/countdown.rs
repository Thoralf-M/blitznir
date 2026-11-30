//! A box's time left, by its close button: a small ring that empties as
//! the time runs out, so it is plain the box goes away by itself.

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
}

impl Component for Countdown {
    fn render(&self) -> impl IntoElement {
        let p = use_palette();
        let start = use_hook(Instant::now);
        let mut tick = use_state(|| 0u32);
        let total = self.total;
        use_hook(move || {
            spawn(async move {
                // an empty ring stays empty: no repaints after its time
                while start.elapsed() < total {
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
        rect()
            .width(Size::px(11.0))
            .height(Size::px(11.0))
            .corner_radius(5.5)
            .border(Border::new().fill(p.muted).width(1.0))
            .background(pie)
    }
}
