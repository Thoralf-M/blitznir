//! Find in an open chat (⌘F) and the transcript's right-click menu.

use super::kit::*;
use blitznir_app::ui;
use freya::prelude::{Area, LaunchProxy, Size2D};
use freya_testing::prelude::*;

/// ⌘ (⌘⇧ with `shift`) and `key`, as the keyboard sends it.
fn command(t: &mut TestingRunner, key: &str, shift: bool) {
    let mut modifiers = if cfg!(target_os = "macos") {
        Modifiers::META
    } else {
        Modifiers::CONTROL
    };
    if shift {
        modifiers |= Modifiers::SHIFT;
    }
    t.send_event(PlatformEvent::Keyboard {
        name: KeyboardEventName::KeyDown,
        key: Key::Character(key.into()),
        code: Code::Unidentified,
        modifiers,
    });
    settle(t);
}

fn key(t: &mut TestingRunner, key: NamedKey, shift: bool) {
    let modifiers = if shift {
        Modifiers::SHIFT
    } else {
        Modifiers::default()
    };
    t.send_event(PlatformEvent::Keyboard {
        name: KeyboardEventName::KeyDown,
        key: Key::Named(key),
        code: Code::Unidentified,
        modifiers,
    });
    settle(t);
}

/// ⌘F, then `text` into the bar. The field takes the keys a frame or more after it shows: typed
/// at once, "atomic" went to the sidebar's search on the CI's slower Mac.
fn find_text(t: &mut TestingRunner, text: &str) {
    command(t, "f", false);
    wait_for("the bar's field to take the keys", || {
        settle(t);
        // right of the sidebar, above the chat
        super::arrows::focused(t).is_some_and(|at| at.min_x() > 200.0 && at.max_y() < 70.0)
    });
    t.write_text(text);
    settle(t);
}

/// `count` ("1 of 3") in the bar: the search runs a frame after the typing.
fn wait_count(t: &mut TestingRunner, count: &str) {
    wait_for(count, || {
        settle(t);
        label_at(t, count).is_some()
    });
}

/// The bar on screen: its empty field's placeholder, or its count.
fn bar(t: &TestingRunner) -> bool {
    paragraph_with(t, "Find in this chat").is_some()
        || label_where(t, |l| {
            let count = l
                .split_once(" of ")
                .is_some_and(|(a, b)| [a, b].iter().all(|n| n.parse::<usize>().is_ok()));
            count || l == "Not in this chat"
        })
        .is_some()
}

/// Every paragraph holding `text` with something selected in it: the
/// selection's start, the share of the paragraph before it, and where the
/// paragraph is. (An answer is one paragraph: where the match itself is,
/// the share of the text above it says, roughly.)
fn lit(t: &TestingRunner, text: &str) -> Vec<(usize, f32, Area)> {
    t.find_many(|node, element| {
        let p = Paragraph::try_downcast(element)?;
        let &(from, _) = p.highlights.first()?;
        let all: String = p.spans.iter().map(|s| s.text.as_ref()).collect();
        if !all.contains(text) {
            return None;
        }
        let share = from as f32 / all.encode_utf16().count().max(1) as f32;
        Some((from, share, node.layout().area))
    })
}

type Fake = std::sync::Arc<blitznir_core::platform::fake::FakePlatform>;

/// Find's marks of `word`, in order: its text black (marks.rs), with its
/// start, the share of its paragraph before it, and where that is.
fn marked(t: &TestingRunner, word: &str) -> Vec<(usize, f32, Area)> {
    let black = Some(Fill::Color(Color::BLACK));
    let found = t.find_many(|node, element| {
        let p = Paragraph::try_downcast(element)?;
        let len16 = |s: &str| s.encode_utf16().count();
        let total = p.spans.iter().map(|s| len16(&s.text)).sum::<usize>().max(1);
        let (mut at, mut out) = (0, Vec::new());
        for s in &p.spans {
            if s.text == word && s.text_style_data.color == black {
                out.push((at, at as f32 / total as f32, node.layout().area));
            }
            at += len16(&s.text);
        }
        (!out.is_empty()).then_some(out)
    });
    found.into_iter().flatten().collect()
}

fn chat_open(
    proxy: &LaunchProxy,
    name: &str,
) -> (
    TestingRunner,
    Fake,
    std::sync::Arc<blitznir_app::panel::Panel>,
) {
    chat_open_with(proxy, name, long_chat())
}

fn chat_open_with(
    proxy: &LaunchProxy,
    name: &str,
    chat: blitznir_core::store::Chat,
) -> (
    TestingRunner,
    Fake,
    std::sync::Arc<blitznir_app::panel::Panel>,
) {
    let platform = fake();
    let cfg = blitznir_core::config::Config::default();
    let id = chat.id.clone();
    let panel = panel_over(
        proxy,
        name,
        std::slice::from_ref(&chat),
        platform.clone(),
        cfg,
    );
    panel.open_chat(&id);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    (t, platform, panel)
}

/// ⌘F opens the bar; what is typed selects its first match, Return the
/// next (wrapping), ⇧Return the one before, each scrolled into view; Esc
/// closes it. ⌘⇧F is the sidebar's search, not this bar.
pub fn find_in_a_chat_selects_each_match_in_view(proxy: &LaunchProxy) {
    let (mut t, platform, panel) = chat_open(proxy, "chat-find");
    command(&mut t, "F", true);
    assert!(!bar(&t), "⌘⇧F: the sidebar's search, no bar");
    find_text(&mut t, "atomic");
    wait_count(&mut t, "1 of 3");
    animate(&mut t, 500); // scrolled into view
    shot(&mut t, "chat-find");
    let first = marked(&t, "Atomic");
    assert_eq!(
        first.len(),
        3,
        "every match marked, its text black: {first:?}"
    );
    // the chat opened at its end: the first match is above the window
    let in_view = |(_, share, at): (usize, f32, Area)| {
        let y = at.min_y() + share * at.height();
        assert!(y > 0.0 && y < WINDOW.1, "in view: about y {y} in {at:?}");
    };
    in_view(first[0]); // "1 of 3"
    key(&mut t, NamedKey::Enter, false);
    key(&mut t, NamedKey::Enter, false);
    wait_count(&mut t, "3 of 3"); // Return: the next, twice
    animate(&mut t, 500);
    let third = marked(&t, "Atomic")[2];
    let ((a, _, _), (b, _, _)) = (first[0], third);
    assert!(b > a, "a later match: at {a}, then {b}");
    in_view(third);
    key(&mut t, NamedKey::Enter, false);
    assert!(label_at(&t, "1 of 3").is_some(), "past the last: the first");
    key(&mut t, NamedKey::Enter, true);
    assert!(
        label_at(&t, "3 of 3").is_some(),
        "⇧Return: back to the last"
    );
    key(&mut t, NamedKey::Escape, false);
    assert!(!bar(&t), "Esc closes it");
    command(&mut t, "c", false);
    // the UI must run to copy: a bare wait never let it on the CI's slower Mac
    wait_for("the match copied", || {
        settle(&mut t);
        !platform.clipboard().is_empty()
    });
    assert_eq!(platform.clipboard(), "Atomic", "the keys back in the chat");
    find_text(&mut t, "zzq");
    // the search runs as the bar's query settles: one 60 ms settle missed
    // it on the CI's slower Mac
    wait_for("no match said", || {
        settle(&mut t);
        label_at(&t, "Not in this chat").is_some()
    });
    let miss = label_at(&t, "Not in this chat").expect("the query kept, then no match");
    shot(&mut t, "chat-find-miss");
    assert!(miss.height() < 20.0, "on one line: {miss:?}");
    assert!(lit(&t, "Atomic:").is_empty(), "nothing left selected");
    assert!(marked(&t, "Atomic").is_empty(), "nothing marked");
    panel.show_settings(true);
    settle(&mut t);
    assert!(!bar(&t), "not over Settings");
    key(&mut t, NamedKey::Escape, false);
    assert!(
        !panel.ui().settings,
        "Esc is Settings', not the hidden bar's"
    );
}

/// A right-click in the transcript: Select All and Find in Chat, and Copy
/// once something is selected, which copies it.
pub fn a_right_click_offers_copy_select_all_and_find(proxy: &LaunchProxy) {
    let (mut t, platform, _) = chat_open(proxy, "chat-menu");
    let right_click = |t: &mut TestingRunner| {
        // its last line: the chat opens at its end
        let (_, at) = paragraph_with(t, LAST_LINE).expect("the answer");
        let cursor = (f64::from(at.min_x()) + 4.0, f64::from(at.center().y));
        t.move_cursor(cursor);
        for name in [MouseEventName::MouseDown, MouseEventName::MouseUp] {
            t.send_event(PlatformEvent::Mouse {
                name,
                cursor: cursor.into(),
                button: Some(MouseButton::Right),
            });
            settle(t);
        }
    };
    right_click(&mut t);
    shot(&mut t, "chat-menu");
    assert!(label_at(&t, "Select All").is_some(), "Select All");
    assert!(label_at(&t, "Find in Chat").is_some(), "Find in Chat");
    assert!(label_at(&t, "Copy").is_none(), "nothing selected: no Copy");
    press_label(&mut t, "Select All");
    assert!(!lit(&t, LAST_LINE).is_empty(), "the chat selected");
    right_click(&mut t);
    assert!(!lit(&t, LAST_LINE).is_empty(), "a right-click keeps it");
    press_label(&mut t, "Copy");
    std::thread::sleep(std::time::Duration::from_millis(300)); // a copy's thread
    let copied = platform.clipboard();
    assert!(
        copied.contains("Both work") && copied.contains("Conclusion"),
        "the chat copied: {copied:?}"
    );
    assert!(label_at(&t, "Select All").is_none(), "the menu closed");
}

/// The bar stays over a round trip to Settings and the keys reach the
/// composer after it; another chat closes it, and what is typed next goes
/// to the composer, not to the field that went with the bar.
pub fn the_bar_goes_with_its_chat_and_keeps_the_keys_typing(proxy: &LaunchProxy) {
    let (a, mut b) = (long_chat(), long_chat());
    b.name = "Other".into();
    let platform = fake();
    let cfg = blitznir_core::config::Config::default();
    let panel = panel_over(
        proxy,
        "chat-find-leave",
        &[a.clone(), b.clone()],
        platform,
        cfg,
    );
    panel.open_chat(&a.id);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    find_text(&mut t, "atomic");
    panel.show_settings(true);
    settle(&mut t);
    panel.show_settings(false);
    settle(&mut t);
    assert!(bar(&t), "back from Settings: the bar still open");
    // the composer takes the keys a frame or more later (a CI Mac: later still)
    animate(&mut t, 500);
    t.write_text("hi");
    settle(&mut t);
    assert_eq!(panel.ui().composer.text, "hi", "the keys at the composer");
    command(&mut t, "f", false); // the bar's field has the keys again
    panel.open_chat(&b.id);
    settle(&mut t);
    assert!(!bar(&t), "another chat: closed");
    animate(&mut t, 500);
    t.write_text("yo");
    settle(&mut t);
    assert_eq!(panel.ui().composer.text, "hiyo", "then the composer's");
}

/// A thinking trace, folded, with the query in it: Find opens it, marks
/// its match as in the answer (yellow, its text black) and steps through it
/// in reading order: the trace sits above its answer.
pub fn a_folded_thinking_trace_with_a_match_opens_marked(proxy: &LaunchProxy) {
    let mut chat = long_chat();
    chat.messages[1].thinking = "First: is atomic needed?".into();
    let (mut t, platform, _) = chat_open_with(proxy, "chat-find-trace", chat);
    assert!(marked(&t, "atomic").is_empty(), "folded, nothing found yet");
    find_text(&mut t, "atomic");
    wait_count(&mut t, "1 of 4");
    animate(&mut t, 500); // the trace opens, then scrolls into view
    shot(&mut t, "chat-find-trace");
    assert_eq!(
        marked(&t, "atomic").len(),
        1,
        "the trace open, its match marked"
    );
    assert!(
        label_at(&t, "1 of 4").is_some(),
        "its match first, then the answer's 3"
    );
    let (_, share, at) = marked(&t, "atomic")[0];
    let y = at.min_y() + share * at.height();
    assert!(
        y > 0.0 && y < WINDOW.1,
        "scrolled into view: y {y} in {at:?}"
    );
    assert!(
        lit(&t, "Atomic:").is_empty(),
        "the trace's: no answer text selected"
    );
    key(&mut t, NamedKey::Enter, false);
    assert!(
        label_at(&t, "2 of 4").is_some(),
        "Return: the answer's first"
    );
    key(&mut t, NamedKey::Enter, true);
    assert!(
        label_at(&t, "1 of 4").is_some(),
        "⇧Return: back into the trace"
    );
    key(&mut t, NamedKey::Enter, false);
    key(&mut t, NamedKey::Escape, false);
    command(&mut t, "c", false);
    wait_for("the match copied", || {
        settle(&mut t);
        !platform.clipboard().is_empty()
    });
    assert_eq!(
        platform.clipboard(),
        "Atomic",
        "the answer's match selected"
    );
}
