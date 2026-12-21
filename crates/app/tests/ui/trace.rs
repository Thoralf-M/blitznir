//! An open thinking trace's text: a drag selects on as the chat scrolls
//! under it, and its Copy takes the whole trace.

use super::kit::*;
use blitznir_app::ui;
use blitznir_core::{platform::fake::FakePlatform, store::Chat};
use freya::prelude::{LaunchProxy, Size2D};
use freya_testing::prelude::*;
use std::{sync::Arc, time::Duration};

/// 80 lines of reasoning: taller than the window.
fn trace() -> String {
    (0..80)
        .map(|i| format!("Step {i}: check the sky.\n"))
        .collect()
}

/// A chat with one answer whose long trace is open, at the chat's top.
fn opened(proxy: &LaunchProxy, name: &str, platform: Arc<FakePlatform>) -> TestingRunner {
    let mut chat = Chat::new();
    chat.name = "Why blue?".into();
    let mut a = message("assistant", "Noted.".into());
    a.thinking = trace();
    chat.messages = vec![message("user", "Why is the sky blue?".into()), a];
    let cfg = blitznir_core::config::Config::default();
    let panel = panel_over(proxy, name, std::slice::from_ref(&chat), platform, cfg);
    panel.open_chat(&chat.id);
    let app = move || ui::app(panel.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    press_label(&mut t, "Thinking");
    t.scroll((500.0, 250.0), (0.0, 20000.0)); // to the top
    settle(&mut t);
    t
}

/// The end of the trace's selection, in characters.
fn selected_to(t: &TestingRunner) -> usize {
    let (lit, _) = paragraph_with(t, "Step 0:").expect("the trace laid out");
    lit.iter().map(|&(a, b)| a.max(b)).max().unwrap_or(0)
}

/// A drag from the trace's first line held below the chat scrolls it and
/// selects to the trace's end; a wheel mid-drag selects on too.
pub fn a_drag_in_a_trace_selects_on_as_the_chat_scrolls(proxy: &LaunchProxy) {
    let mut t = opened(proxy, "trace-drag", fake());
    let (_, first) = paragraph_with(&t, "Step 0:").expect("the trace");
    let start = (
        f64::from(first.min_x()) + 2.0,
        f64::from(first.min_y()) + 5.0,
    );
    t.move_cursor(start);
    t.press_cursor(start);
    settle(&mut t);
    let mid = (start.0, start.1 + 120.0);
    t.move_cursor(mid);
    settle(&mut t);
    let before = selected_to(&t);
    assert!(before > 0, "the drag selected: {first:?}");
    // the wheel alone, as a trackpad sends it: no pointer move after it
    t.send_event(PlatformEvent::Wheel {
        name: WheelEventName::Wheel,
        scroll: (0.0, -200.0).into(),
        cursor: mid.into(),
        source: WheelSource::Pixel,
        phase: TouchPhase::Moved,
    });
    settle(&mut t);
    let wheeled = selected_to(&t);
    assert!(
        wheeled > before,
        "the wheel took it on: {before} -> {wheeled}"
    );
    // a wheel ends the band's edge scroll: the edge's own drag anew
    t.release_cursor(mid);
    t.scroll((500.0, 250.0), (0.0, 20000.0));
    settle(&mut t);
    t.move_cursor(start);
    t.press_cursor(start);
    settle(&mut t);
    let below = (start.0, f64::from(WINDOW.1) - 10.0); // over the composer
    t.move_cursor(below);
    for _ in 0..60 {
        t.poll(Duration::from_millis(16), Duration::from_millis(250));
        let end = paragraph_with(&t, "Step 0:").map(|(_, at)| at.max_y());
        if end.is_some_and(|y| y < WINDOW.1 - 60.0) {
            break;
        }
    }
    t.poll(Duration::from_millis(16), Duration::from_millis(300)); // its selection catches up
    shot(&mut t, "trace-drag");
    let end = selected_to(&t);
    t.release_cursor(below);
    settle(&mut t);
    assert!(
        end + 30 > trace().trim().len(),
        "selected to the end: {end} of {}",
        trace().trim().len()
    );
}

/// An open trace's row has a Copy: the whole trace on the clipboard.
pub fn a_traces_copy_copies_it(proxy: &LaunchProxy) {
    let platform = fake();
    let mut t = opened(proxy, "trace-copy", platform.clone());
    let row = label_at(&t, "Thinking").expect("the row");
    let y = f64::from(row.center().y);
    let mut copy = None;
    for x in (0..240).step_by(8) {
        let at = (f64::from(WINDOW.0) - 8.0 - f64::from(x), y);
        t.move_cursor(at);
        animate(&mut t, 700); // the tooltip's delay
        if label_at(&t, "Copy thinking").is_some() {
            copy = Some(at);
            break;
        }
    }
    let copy = copy.expect("a Copy on the open trace's row");
    shot(&mut t, "trace-copy");
    t.click_cursor(copy);
    wait_for("the copy", || platform.clipboard() == trace().trim());
}
