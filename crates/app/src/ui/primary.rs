//! The primary action's button. Freya's Button fills with one colour and
//! the primary one is an ink gradient, so a rect paints the ink under a
//! see-through Button ([`Look::Default`](super::style::Look::Default)): the rect its hover and press,
//! the Button its edge, text, focus ring and the press itself.

use super::style::{Palette, RADIUS, pressable};
use freya::prelude::*;

#[derive(Clone, PartialEq)]
pub struct Primary {
    p: Palette,
    button: Button,
    press: EventHandler<Event<PressEventData>>,
}

impl Primary {
    /// `button` is a [`Look::Default`](super::style::Look::Default) one.
    pub fn new(
        p: &Palette,
        button: Button,
        press: impl Into<EventHandler<Event<PressEventData>>>,
    ) -> Self {
        Primary {
            p: *p,
            button,
            press: press.into(),
        }
    }
}

/// `b` pressed by `press`; on the ink while `primary`, `b` then a
/// [`Look::Default`](super::style::Look::Default) button.
pub fn action(
    p: &Palette,
    primary: bool,
    b: Button,
    press: impl Into<EventHandler<Event<PressEventData>>>,
) -> Element {
    if primary {
        Primary::new(p, b, press).into_element()
    } else {
        pressable(b, press).into_element()
    }
}

/// Top to bottom, the darkest at 68 %.
fn ink([top, mid, bottom]: [Color; 3]) -> Fill {
    LinearGradient::new()
        .stop((top, 0.0))
        .stop((mid, 68.0))
        .stop((bottom, 100.0))
        .into()
}

impl Component for Primary {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let mut down = use_state(|| false);
        let p = &self.p;
        let fill = match (down(), hovering()) {
            (true, _) => Fill::from(p.ink_pressed),
            (false, true) => ink(p.ink_hover),
            (false, false) => ink(p.ink),
        };
        // a step off the surface; pressed, flat on it
        let shade = if p.dark && !down() { 0.18 } else { 0.0 };
        rect()
            .corner_radius(RADIUS)
            .background(fill)
            .shadow((0.0, 1.0, 2.0, 0.0, Color::from_af32rgb(shade, 0, 0, 0)))
            .on_pointer_over(move |_| hovering.set_if_modified(true))
            .on_pointer_out(move |_| hovering.set_if_modified(false))
            .on_pointer_down(move |_| down.set_if_modified(true))
            .on_global_pointer_up(move |_| down.set_if_modified(false))
            .child(pressable(self.button.clone(), self.press.clone()))
    }
}
