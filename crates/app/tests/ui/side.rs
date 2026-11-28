//! The sidebar's edge between the chats and History: a drag moves it, and
//! state.json keeps where.

use super::kit::*;
use blitznir_app::{panel::List, ui};
use blitznir_core::store::{Chat, HistoryKind, Store};
use freya::prelude::{LaunchProxy, Size2D};
use freya_testing::prelude::*;

/// Room for History to grow by the drag, short of its ten rows (the test
/// store keeps ten): neither limit is what is tested.
const TALL: f32 = 700.0;
const UP: f32 = 60.0;

/// The History heading's top, in the window.
fn history_y(t: &TestingRunner) -> f32 {
    label_where(t, |s| s.starts_with("History ·"))
        .expect("the History heading")
        .min_y()
}

/// The edge's middle: over the heading's padding (4), its button's (1)
/// and half the edge (4.5).
fn edge_at(t: &TestingRunner) -> (f64, f64) {
    (100.0, f64::from(history_y(t)) - 10.0)
}

/// Many chats and dictations, History open: a drag of the edge over it
/// [`UP`] pt up gives History that much more, and state.json keeps it; a
/// drag far down leaves History its headings.
pub fn the_edge_over_history_drags_its_share(proxy: &LaunchProxy) {
    let chats: Vec<Chat> = (0..12)
        .map(|i| {
            let mut c = Chat::new();
            c.name = format!("Chat number {i}");
            c.messages = vec![message("user", "hi".into())];
            c
        })
        .collect();
    let seed = |s: &Store| {
        for i in 0..20 {
            s.add_history(&format!("dictated line {i}"), "live")
                .expect("a dictation");
        }
    };
    let cfg = blitznir_core::config::Config::default();
    let panel = panel_seeded(proxy, "history-edge", &chats, fake(), cfg, seed);
    panel.open_history(true);
    panel.fold_list(List::Rows(HistoryKind::Replacement)); // one list to grow
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, TALL), |_| {}, 1.0);
    settle(&mut t);
    shot(&mut t, "history-edge-before");
    let y0 = history_y(&t);
    let edge = edge_at(&t);
    let drag = |t: &mut TestingRunner, to: f64| {
        t.move_cursor(edge);
        t.press_cursor(edge);
        settle(t);
        t.move_cursor((edge.0, to));
        settle(t);
        t.release_cursor((edge.0, to));
        settle(t);
    };
    drag(&mut t, edge.1 - f64::from(UP));
    shot(&mut t, "history-edge-up");
    let up = y0 - history_y(&t);
    assert!(
        (UP - 4.0..=UP + 4.0).contains(&up),
        "History grew by the drag: {up}"
    );
    let share = panel.ui().history_share.expect("kept in state.json");
    assert!(share > 0.0, "{share}");
    let edge = edge_at(&t);
    t.move_cursor(edge);
    t.press_cursor(edge);
    settle(&mut t);
    t.move_cursor((edge.0, f64::from(TALL) + 200.0));
    settle(&mut t);
    t.release_cursor((edge.0, f64::from(TALL)));
    settle(&mut t);
    shot(&mut t, "history-edge-down");
    let heading = |start: &str| label_where(&t, |s| s.starts_with(start)).expect(start);
    let rows = heading("Replacements ·").min_y() - heading("Dictations ·").max_y();
    assert!(
        (20.0..=50.0).contains(&rows),
        "History down to one row of its open list: {rows} pt of rows"
    );
    assert!(history_y(&t) > y0, "the chats got the room");
}

/// History pulled high with Replacements open, then Dictations opened: the
/// list just opened has no height from the last frame yet, and must not
/// count as a short one (0 pt) that leaves Replacements all the room; the
/// column would overflow up over the search and the chats.
pub fn second_list_under_chats(proxy: &LaunchProxy) {
    use blitznir_core::store::Made;
    let seed = |s: &Store| {
        let made = Made::new("rewrite", "Rewrite", None);
        for i in 0..10 {
            s.add_history(&format!("dictated line {i}"), "live")
                .expect("a dictation");
            (s.add_replacement(&format!("after {i}"), &format!("before {i}"), &made))
                .expect("a replacement");
        }
    };
    let cfg = blitznir_core::config::Config::default();
    let panel = panel_seeded(proxy, "history-reopen", &[], fake(), cfg, seed);
    panel.open_history(true);
    panel.set_history_share(0.9);
    panel.fold_list(List::Rows(HistoryKind::Dictation));
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, TALL), |_| {}, 1.0);
    settle(&mut t);
    let heading = |t: &TestingRunner, start: &str| {
        label_where(t, |s| s.starts_with(start))
            .expect(start)
            .min_y()
    };
    let chats = heading(&t, "Chats ·");
    panel.fold_list(List::Rows(HistoryKind::Dictation)); // open it again
    settle(&mut t);
    shot(&mut t, "history-reopen");
    assert_eq!(heading(&t, "Chats ·"), chats, "the chats' heading stays");
    for start in ["History ·", "Dictations ·", "Replacements ·"] {
        assert!(heading(&t, start) > chats, "{start} under the chats");
    }
}

/// Once dragged, the edge stays where it was put: folding a list or
/// History leaves it; at the bottom, a list opened raises it to show a row.
pub fn edge_stays_put(proxy: &LaunchProxy) {
    let seed = |s: &Store| {
        for i in 0..10 {
            s.add_history(&format!("dictated line {i}"), "live")
                .expect("a dictation");
        }
    };
    let cfg = blitznir_core::config::Config::default();
    let panel = panel_seeded(proxy, "history-stays", &[], fake(), cfg, seed);
    panel.open_history(true);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, TALL), |_| {}, 1.0);
    settle(&mut t);
    let drag = |t: &mut TestingRunner, to: f64| {
        let edge = edge_at(t);
        t.move_cursor(edge);
        t.press_cursor(edge);
        settle(t);
        t.move_cursor((edge.0, to));
        settle(t);
        t.release_cursor((edge.0, to));
        settle(t);
    };
    let to = edge_at(&t).1 - f64::from(UP);
    drag(&mut t, to);
    let put = history_y(&t);
    panel.fold_list(List::Rows(HistoryKind::Replacement));
    settle(&mut t);
    assert_eq!(history_y(&t), put, "a list folded: the edge stays");
    panel.open_history(false);
    settle(&mut t);
    assert_eq!(history_y(&t), put, "History folded: the edge stays");
    panel.open_history(true);
    panel.fold_list(List::Rows(HistoryKind::Dictation));
    settle(&mut t);
    drag(&mut t, f64::from(TALL) + 100.0);
    let bottom = history_y(&t);
    assert!(bottom > put, "dragged down to the headings");
    panel.fold_list(List::Rows(HistoryKind::Dictation)); // open it again
    settle(&mut t);
    shot(&mut t, "history-stays-opened");
    let head = label_where(&t, |s| s.starts_with("Dictations ·")).expect("its heading");
    let (_, row) = paragraph_with(&t, "dictated line 9").expect("its newest row");
    assert!(history_y(&t) < bottom, "the edge rose for it");
    assert!(
        row.min_y() >= head.max_y() && row.max_y() <= TALL,
        "a row shows: {row:?}"
    );
}

/// The frame's colour at `(x, y)`.
fn pixel(t: &mut TestingRunner, (x, y): (f32, f32)) -> [u8; 4] {
    let png = t.render();
    let img = image::load_from_memory(png.as_bytes()).expect("the frame");
    img.to_rgba8().get_pixel(x as u32, y as u32).0
}

/// A chat row stays lit while the pointer is on its name (selectable text)
/// as well as beside it, and the open chat's row is lit apart from a
/// hovered one.
pub fn a_row_stays_lit_over_its_name(proxy: &LaunchProxy) {
    let chats: Vec<Chat> = ["Open one", "Other one"]
        .iter()
        .map(|n| {
            let mut c = Chat::new();
            c.name = (*n).into();
            c.messages = vec![message("user", "hi".into())];
            c
        })
        .collect();
    let panel = panel(proxy, "row-hover", &chats);
    panel.open_chat(&chats[0].id);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    let (_, name) = paragraph_with(&t, "Other one").expect("the other row");
    // inside the row, left of its name: its fill shows there
    let edge = (name.min_x() - 4.0, name.center().y);
    let bare = pixel(&mut t, edge);
    t.move_cursor((f64::from(name.center().x), f64::from(name.center().y)));
    settle(&mut t);
    let over_name = pixel(&mut t, edge);
    shot(&mut t, "row-hover-name");
    assert_ne!(bare, over_name, "lit with the pointer on its name");
    let (_, open) = paragraph_with(&t, "Open one").expect("the open row");
    let open_fill = pixel(&mut t, (open.min_x() - 4.0, open.center().y));
    assert_ne!(open_fill, over_name, "open and hovered differ");
}
