//! The arrows in the sidebar's lists: they open the row above or below and
//! scroll just enough to show it (ui/sidebar/step.rs).

use super::kit::*;
use blitznir_app::{panel::Panel, ui};
use blitznir_core::store::Chat;
use freya::prelude::{Area, LaunchProxy, Size2D};
use freya_testing::prelude::*;
use std::sync::Arc;

const CHATS: usize = 30;

/// More chats than the list shows.
pub(super) fn chats() -> Vec<Chat> {
    (0..CHATS)
        .map(|i| {
            let mut c = Chat::new();
            c.name = format!("Chat number {i:02}");
            c.messages = vec![message("user", "a question".into())];
            c
        })
        .collect()
}

/// The area of the node holding the key focus.
pub(super) fn focused(t: &mut TestingRunner) -> Option<Area> {
    let focus = t.sync_and_update().focus;
    t.find(|node, e| (e.accessibility().a11y_id == Some(focus)).then(|| node.layout().area))
}

/// A press of `key`, then frames enough for a scroll to land.
fn press(t: &mut TestingRunner, key: NamedKey) {
    t.press_key(Key::Named(key));
    settle(t);
    animate(t, 200);
}

/// A press on a chat row opens it and gives the list the keys: Down opens
/// each next chat, the list still until the open row would leave it, then
/// up by no more than a row a press (the first by what the cut row needs); nothing at either end; Up goes back the same way. In
/// the composer the arrows are the text's.
pub fn the_arrows_step_through_the_chats(proxy: &LaunchProxy) {
    let chats = chats();
    let panel = panel(proxy, "arrows-chats", &chats);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    let ids: Vec<String> = panel.ui().chats.iter().map(|c| c.id.clone()).collect();
    let name = |id: &str| {
        let c = chats.iter().find(|c| c.id == id).expect("a made chat");
        c.name.clone()
    };
    let row = |t: &TestingRunner, i: usize| paragraph_with(t, &name(&ids[i])).expect("a row").1;
    let at = row(&t, 0);
    let pitch = row(&t, 1).min_y() - at.min_y();
    // beside the name: on it, a press may start a selection
    let beside = (f64::from(at.min_x() - 4.0), f64::from(at.center().y));
    t.move_cursor(beside);
    t.click_cursor(beside);
    settle(&mut t);
    assert_eq!(panel.ui().chat_id, ids[0], "the press opened it");
    let list = focused(&mut t).expect("the list has the keys");
    let top = |t: &TestingRunner| row(t, 0).min_y();
    press(&mut t, NamedKey::ArrowUp);
    assert_eq!(panel.ui().chat_id, ids[0], "the first: Up does nothing");
    assert_eq!(top(&t), at.min_y(), "nor scrolls");
    let mut was = top(&t);
    let mut scrolled = false;
    for (i, id) in ids.iter().enumerate().skip(1) {
        press(&mut t, NamedKey::ArrowDown);
        shot(&mut t, &format!("arrows-down-{i:02}"));
        assert_eq!(&panel.ui().chat_id, id, "Down opened the next");
        let open = row(&t, i);
        assert!(
            open.min_y() >= list.min_y() - 0.5 && open.max_y() <= list.max_y() + 0.5,
            "press {i}: the open row in view: {open:?} in {list:?}"
        );
        let by = was - top(&t);
        assert!(
            (-0.5..pitch + 0.5).contains(&by),
            "press {i}: still or up by at most a row, moved {by}"
        );
        scrolled |= by > 0.5;
        was = top(&t);
    }
    assert!(scrolled, "the list scrolled to follow");
    press(&mut t, NamedKey::ArrowDown);
    assert_eq!(
        panel.ui().chat_id,
        ids[CHATS - 1],
        "the last: Down does nothing"
    );
    assert_eq!(top(&t), was, "nor scrolls");
    press(&mut t, NamedKey::ArrowUp);
    assert_eq!(
        panel.ui().chat_id,
        ids[CHATS - 2],
        "Up opened the one above"
    );
    assert_eq!(top(&t), was, "in view: no scroll");
    let (_, field) = paragraph_with(&t, "Ask anything").expect("the composer");
    let c = (f64::from(field.min_x() + 10.0), f64::from(field.center().y));
    t.move_cursor(c);
    t.click_cursor(c);
    settle(&mut t);
    t.write_text("ab");
    press(&mut t, NamedKey::ArrowLeft);
    press(&mut t, NamedKey::ArrowUp);
    t.write_text("X");
    settle(&mut t);
    let text = panel.ui().composer.text;
    assert_eq!(
        panel.ui().chat_id,
        ids[CHATS - 2],
        "the composer's Up opened nothing"
    );
    assert!(text.starts_with('X'), "Up moved the caret: {text:?}");
}

/// Tab onto the first chat row, nothing open: Down opens the chat below
/// it, then the next (the composer the first open brings keeps no key), and the list
/// does not scroll. Freya 0.5.4 scrolls it a step a press and then back
/// to the focused row (freya-rs/freya#2616).
pub fn a_tab_focused_row_steps_too(proxy: &LaunchProxy) {
    let chats = chats();
    let panel = panel(proxy, "arrows-tab", &chats);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    let ids: Vec<String> = panel.ui().chats.iter().map(|c| c.id.clone()).collect();
    let first = &chats.iter().find(|c| c.id == ids[0]).expect("made").name;
    let at = paragraph_with(&t, first).expect("the first row").1;
    for _ in 0..40 {
        if focused(&mut t).is_some_and(|f| f.contains(at.center())) {
            break;
        }
        press(&mut t, NamedKey::Tab);
    }
    assert!(
        focused(&mut t).is_some_and(|f| f.contains(at.center())),
        "Tab reached the row"
    );
    for (i, id) in ids.iter().enumerate().skip(1).take(3) {
        press(&mut t, NamedKey::ArrowDown);
        assert_eq!(&panel.ui().chat_id, id, "press {i}: the next chat");
        let now = paragraph_with(&t, first).expect("the first row").1;
        assert_eq!(now.min_y(), at.min_y(), "press {i}: the list stays");
    }
}

/// The history row now read, by its text.
fn reading(panel: &Panel) -> Option<String> {
    panel.ui().about.map(|h| h.text)
}

/// Ten dictations and ten replacements, History open: the panel, its UI,
/// and the rows' texts as listed, Dictations above Replacements.
fn history(
    proxy: &LaunchProxy,
    name: &str,
    chats: &[Chat],
) -> (Arc<Panel>, TestingRunner, Vec<String>) {
    use blitznir_core::store::{HistoryKind, Made, Store};
    let seed = |s: &Store| {
        let made = Made::new("rewrite", "Rewrite", None);
        for i in 0..10 {
            (s.add_history(&format!("dictated line {i:02}"), "live")).expect("a dictation");
            (s.add_replacement(&format!("after {i:02}"), &format!("before {i:02}"), &made))
                .expect("a replacement");
        }
    };
    let cfg = blitznir_core::config::Config::default();
    let panel = panel_seeded(proxy, name, chats, fake(), cfg, seed);
    panel.open_history(true);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    let recent = panel.ui().recent;
    let of = |k| {
        recent
            .iter()
            .filter(move |r| r.kind() == k)
            .map(|r| r.text.clone())
    };
    let order = (of(HistoryKind::Dictation)).chain(of(HistoryKind::Replacement));
    (panel, t, order.collect())
}

fn row(t: &TestingRunner, text: &str) -> Area {
    paragraph_with(t, text).expect("a row").1
}

/// A click beside the text of the row reading `text`.
pub(super) fn click_row(t: &mut TestingRunner, text: &str) {
    let at = row(t, text);
    let beside = (f64::from(at.min_x() - 4.0), f64::from(at.center().y));
    t.move_cursor(beside);
    t.click_cursor(beside);
    settle(t);
}

/// A press on the first dictation reads it and gives History the keys;
/// Down reads each next one, its list scrolling no more than a row a press
/// to show it, then on from the last dictation to the first replacement,
/// to the last; nothing past either end; Up crosses back.
pub fn history_rows_step_across_their_lists(proxy: &LaunchProxy) {
    let (panel, mut t, order) = history(proxy, "arrows-history", &[]);
    click_row(&mut t, &order[0]);
    assert_eq!(
        reading(&panel).as_ref(),
        Some(&order[0]),
        "the press read it"
    );
    press(&mut t, NamedKey::ArrowUp);
    assert_eq!(
        reading(&panel).as_ref(),
        Some(&order[0]),
        "the first: Up does nothing"
    );
    let heading = |t: &TestingRunner, s: &str| label_where(t, |l| l.starts_with(s)).expect(s);
    let mut scrolled = false;
    for (i, text) in order.iter().enumerate().skip(1) {
        let first = |t: &TestingRunner| row(t, &order[i / 10 * 10]).min_y();
        let was = first(&t);
        press(&mut t, NamedKey::ArrowDown);
        shot(&mut t, &format!("arrows-history-{i:02}"));
        assert_eq!(
            reading(&panel).as_ref(),
            Some(text),
            "press {i}: Down read the next"
        );
        let (open, repl) = (row(&t, text), heading(&t, "Replacements ·"));
        let (top, bottom) = match i < 10 {
            true => (heading(&t, "Dictations ·").max_y(), repl.min_y()),
            false => (repl.max_y(), WINDOW.1),
        };
        assert!(
            open.min_y() >= top - 0.5 && open.max_y() <= bottom + 0.5,
            "press {i}: in view"
        );
        let by = was - first(&t);
        assert!(
            (-0.5..45.0).contains(&by),
            "press {i}: up by at most a row, moved {by}"
        );
        scrolled |= by > 0.5;
    }
    assert!(scrolled, "the lists scrolled to follow");
    press(&mut t, NamedKey::ArrowDown);
    assert_eq!(
        reading(&panel).as_ref(),
        order.last(),
        "the last: Down does nothing"
    );
    for _ in 10..order.len() {
        press(&mut t, NamedKey::ArrowUp);
    }
    assert_eq!(reading(&panel).as_ref(), Some(&order[9]), "Up crossed back");
}

/// One row read, another reached by Tab (the row, not History's holder
/// round all of them): Down reads the one below the focused row, not
/// below the read one.
pub fn a_tab_focused_history_row_steps_from_itself(proxy: &LaunchProxy) {
    let (panel, mut t, order) = history(proxy, "arrows-history-tab", &[]);
    click_row(&mut t, &order[0]);
    let target = row(&t, &order[2]);
    for _ in 0..60 {
        if focused(&mut t).is_some_and(|f| f.contains(target.center()) && f.height() < 60.0) {
            break;
        }
        press(&mut t, NamedKey::Tab);
    }
    let on = focused(&mut t).is_some_and(|f| f.contains(target.center()) && f.height() < 60.0);
    assert!(on, "Tab reached the third dictation");
    press(&mut t, NamedKey::ArrowDown);
    assert_eq!(
        reading(&panel).as_ref(),
        Some(&order[3]),
        "from the focused row"
    );
}

/// Three chats over History: Down from the last chat reads the first
/// dictation, and History takes the keys, so Down goes on there; Up from
/// the first dictation opens the last chat. Dictations folded, Down from
/// the last chat reads the first replacement; History folded, it does
/// nothing (the end of all of them); the chats folded, Up from the first
/// History row does nothing.
pub fn the_arrows_cross_between_chats_and_history(proxy: &LaunchProxy) {
    use blitznir_app::panel::List;
    use blitznir_core::store::HistoryKind;
    let chats: Vec<Chat> = chats().into_iter().take(3).collect();
    let (panel, mut t, order) = history(proxy, "arrows-cross", &chats);
    let ids: Vec<String> = panel.ui().chats.iter().map(|c| c.id.clone()).collect();
    let name = |id: &str| {
        chats
            .iter()
            .find(|c| c.id == id)
            .expect("made")
            .name
            .clone()
    };
    let last = name(&ids[2]);
    let holds = |t: &mut TestingRunner, text: &str| {
        let at = row(t, text);
        focused(t).is_some_and(|f| f.contains(at.center()))
    };
    click_row(&mut t, &last);
    press(&mut t, NamedKey::ArrowDown);
    assert_eq!(
        reading(&panel).as_ref(),
        Some(&order[0]),
        "Down crossed into History"
    );
    assert!(holds(&mut t, &order[0]), "History has the keys");
    press(&mut t, NamedKey::ArrowDown);
    assert_eq!(
        reading(&panel).as_ref(),
        Some(&order[1]),
        "and Down goes on there"
    );
    press(&mut t, NamedKey::ArrowUp);
    press(&mut t, NamedKey::ArrowUp);
    assert_eq!(
        panel.ui().chat_id,
        ids[2],
        "Up crossed back to the last chat"
    );
    assert!(reading(&panel).is_none(), "no history row read");
    assert!(holds(&mut t, &last), "the chats have the keys");
    panel.fold_list(List::Rows(HistoryKind::Dictation));
    settle(&mut t);
    press(&mut t, NamedKey::ArrowDown);
    assert_eq!(
        reading(&panel).as_ref(),
        Some(&order[10]),
        "folded Dictations skipped"
    );
    click_row(&mut t, &last);
    panel.open_history(false);
    settle(&mut t);
    press(&mut t, NamedKey::ArrowDown);
    assert_eq!(
        panel.ui().chat_id,
        ids[2],
        "History folded: the last chat is the end"
    );
    assert!(reading(&panel).is_none(), "nothing read");
    panel.open_history(true);
    panel.fold_list(List::Chats);
    settle(&mut t);
    click_row(&mut t, &order[10]);
    press(&mut t, NamedKey::ArrowUp);
    assert_eq!(
        reading(&panel).as_ref(),
        Some(&order[10]),
        "Chats folded: nothing above"
    );
}

/// A row's trash deletes it at once; Write out is gone from the rows.
pub fn a_history_row_deletes_from_its_trash(proxy: &LaunchProxy) {
    let (panel, mut t, order) = history(proxy, "row-trash", &[]);
    let at = row(&t, &order[3]);
    let found = (0..60).map(|i| at.min_x() + 4.0 * i as f32).find_map(|x| {
        let p = (f64::from(x), f64::from(at.center().y));
        t.move_cursor(p);
        animate(&mut t, 700); // the tooltip's delay
        assert!(label_at(&t, "Write out: paste it into the app you came from").is_none());
        label_at(&t, "Delete").map(|_| p)
    });
    let p = found.expect("a trash on the row");
    t.click_cursor(p);
    settle(&mut t);
    let left: Vec<String> = panel.ui().recent.into_iter().map(|h| h.text).collect();
    assert!(!left.contains(&order[3]), "deleted");
    assert_eq!(left.len(), order.len() - 1, "only it");
}
