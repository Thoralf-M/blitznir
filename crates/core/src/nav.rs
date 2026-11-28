//! Stepping through a list with the arrow keys: which row comes next, and
//! the least scroll that shows it.

/// The id after (`down`) or before `open` in `ids`, as shown. None at
/// either end. Nothing open, or the open one not shown (a search hid it):
/// Down starts at the first, Up at the last.
pub fn step<'a>(ids: &[&'a str], open: Option<&str>, down: bool) -> Option<&'a str> {
    let at = open.and_then(|o| ids.iter().position(|id| *id == o));
    let next = match (at, down) {
        (None, true) => Some(0),
        (None, false) => ids.len().checked_sub(1),
        (Some(i), true) => Some(i + 1),
        (Some(i), false) => i.checked_sub(1),
    };
    next.and_then(|i| ids.get(i).copied())
}

/// The scroll offset (0 or less: the content moved up by that much) that
/// shows a row `top..top + height` from the content's top in a viewport
/// `view` tall, moved the least from `y`: a row already whole in view
/// leaves it; one below ends at the bottom, one above starts at the top.
pub fn reveal(y: f32, (top, height): (f32, f32), view: f32) -> f32 {
    let shown_top = top + y;
    if shown_top < 0.0 {
        -top
    } else if shown_top + height > view {
        // taller than the view: its top, not its bottom
        -(top + height - view).min(top)
    } else {
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_goes_to_the_neighbour_and_stops_at_the_ends() {
        let ids = ["a", "b", "c"];
        assert_eq!(step(&ids, Some("a"), true), Some("b"));
        assert_eq!(step(&ids, Some("b"), false), Some("a"));
        assert_eq!(step(&ids, Some("c"), true), None, "the last: nothing");
        assert_eq!(step(&ids, Some("a"), false), None, "the first: nothing");
        assert_eq!(step(&ids, None, true), Some("a"));
        assert_eq!(step(&ids, Some("gone"), false), Some("c"));
        assert_eq!(step(&[], None, true), None);
    }

    #[test]
    fn reveal_scrolls_the_least() {
        // rows 25 tall, a view of 100
        assert_eq!(reveal(0.0, (50.0, 25.0), 100.0), 0.0, "in view: stays");
        assert_eq!(
            reveal(0.0, (100.0, 25.0), 100.0),
            -25.0,
            "below: at the bottom"
        );
        assert_eq!(
            reveal(-60.0, (50.0, 25.0), 100.0),
            -50.0,
            "above: at the top"
        );
        assert_eq!(reveal(-25.0, (25.0, 25.0), 100.0), -25.0, "at the top edge");
        assert_eq!(
            reveal(0.0, (50.0, 300.0), 100.0),
            -50.0,
            "too tall: its top"
        );
    }
}
