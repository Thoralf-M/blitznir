//! A chat's answers, as the model wrote them.

use super::kit::*;
use blitznir_app::{panel::Mode, ui};
use blitznir_core::store::Chat;
use freya::prelude::{Area, Key, LaunchProxy, NamedKey, Size2D};
use freya_testing::prelude::*;

/// An answer that opens with a code block keeps its fences: markdown to
/// draw, not a rewrite to unwrap (its code came out as text, and the
/// explanation after it as code).
pub fn a_chat_answer_keeps_its_code_fences(proxy: &LaunchProxy) {
    // JSON-escaped: the endpoint sends it as written
    let url = answering_endpoint("```py\\nx = 1\\n```\\nThat sets x.");
    let panel = panel_over(proxy, "chat-fences", &[], fake(), local_config(&url));
    panel.open(Mode::Chat, Some(String::new()));
    wait_for("the open", || {
        let ui = panel.ui();
        ui.chatting && ui.selection.is_some()
    });
    panel.set_composer("Set x in Python".into());
    panel.send();
    wait_for("the answer", || {
        let ui = panel.ui();
        ui.messages.len() == 2 && ui.busy.is_none()
    });
    let ui = panel.ui();
    assert_eq!(ui.messages[1].text, "```py\nx = 1\n```\nThat sets x.");
}

/// A chat named `name` with one exchange.
fn named(name: &str) -> Chat {
    let mut chat = Chat::new();
    chat.name = name.into();
    chat.messages = vec![
        message("user", "What is left to do?".into()),
        message("assistant", "Noted.".into()),
    ];
    chat
}

/// The paragraph holding `text` right of the sidebar: the open chat's head.
fn in_head(t: &TestingRunner, text: &str) -> Option<Area> {
    let side = blitznir_core::store::State::SIDE_DEFAULT;
    t.find_many(|node, e| {
        Paragraph::try_downcast(e)
            .filter(|p| p.spans.iter().any(|s| s.text.contains(text)))
            .map(|_| node.layout().area)
    })
    .into_iter()
    .find(|a| a.min_x() > side)
}

/// The pencil opened on one chat's title, then another chat opened: its
/// head shows its own title, not the first one's name in a field whose
/// Return would rename it.
pub fn a_rename_stays_with_its_chat(proxy: &LaunchProxy) {
    let (a, b) = (named("Alpha plans"), named("Beta notes"));
    let panel = panel(proxy, "rename-stays", &[a.clone(), b.clone()]);
    panel.open_chat(&a.id);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    let title = in_head(&t, "Alpha plans").expect("A's title in its head");
    let pencil = (f64::from(title.max_x()) + 12.0, f64::from(title.center().y));
    t.move_cursor(pencil);
    t.click_cursor(pencil);
    settle(&mut t);
    let save = |t: &TestingRunner| {
        t.find(|_, e| Label::try_downcast(e).filter(|l| l.text.as_ref() == "Save"))
            .is_some()
    };
    assert!(save(&t), "the pencil opened the field");
    shot(&mut t, "rename-open");
    panel.open_chat(&b.id);
    settle(&mut t);
    shot(&mut t, "rename-other");
    assert!(in_head(&t, "Beta notes").is_some(), "B's own title shows");
    assert!(
        in_head(&t, "Alpha plans").is_none() && !save(&t),
        "no field with A's name over B"
    );
}

/// A long title in a narrow window is cut short: the head's note and
/// Delete keep their width (squeezed, each wrapped a letter a line).
pub fn a_long_title_leaves_the_head_its_delete(proxy: &LaunchProxy) {
    let chat = named("A title as long as an auto title gets, sixty characters");
    let panel = panel(proxy, "long-title", std::slice::from_ref(&chat));
    panel.open_chat(&chat.id);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(420.0, 400.0), |_| {}, 1.0);
    settle(&mut t);
    shot(&mut t, "long-title");
    let at = |text: &str| label_at(&t, text).unwrap_or_else(|| panic!("the head's {text:?}"));
    let (delete, note) = (at("Delete"), at("2 messages"));
    assert!(
        delete.width() > 30.0 && delete.max_x() <= 420.0,
        "Delete at {delete:?}"
    );
    assert!(note.height() < 20.0, "the note on one line: {note:?}");
}

/// ⌘ and `key`, as the keyboard sends it.
pub fn command(t: &mut TestingRunner, key: &str) {
    let modifiers = if cfg!(target_os = "macos") {
        Modifiers::META
    } else {
        Modifiers::CONTROL
    };
    let code = if key == "a" { Code::KeyA } else { Code::KeyC };
    t.send_event(PlatformEvent::Keyboard {
        name: KeyboardEventName::KeyDown,
        key: Key::Character(key.into()),
        code,
        modifiers,
    });
    settle(t);
}

/// All of one chat selected, then another opened without a press (from the
/// tray's list, by a hotkey): nothing of it is selected, ⌘C copies nothing.
pub fn a_selection_goes_with_its_chat(proxy: &LaunchProxy) {
    let (a, mut b) = (named("Alpha plans"), named("Beta notes"));
    b.messages[1] = message("assistant", "Unrelated text of another chat.".into());
    let platform = fake();
    let chats = [a.clone(), b.clone()];
    let cfg = blitznir_core::config::Config::default();
    let panel = panel_over(proxy, "select-switch", &chats, platform.clone(), cfg);
    panel.open_chat(&a.id);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    // a press in the transcript gives it the keys; ⌘A selects the chat
    let (_, at) = paragraph_with(&t, "Noted.").expect("A's answer");
    let c = (f64::from(at.min_x()) + 4.0, f64::from(at.center().y));
    t.move_cursor(c);
    t.press_cursor(c);
    settle(&mut t);
    t.release_cursor(c);
    settle(&mut t);
    command(&mut t, "a");
    let lit = |t: &TestingRunner, text| paragraph_with(t, text).expect("shown").0;
    assert!(!lit(&t, "Noted.").is_empty(), "A selected");
    panel.open_chat(&b.id);
    settle(&mut t);
    command(&mut t, "c");
    std::thread::sleep(std::time::Duration::from_millis(300)); // a copy's thread
    assert!(
        lit(&t, "Unrelated text").is_empty(),
        "nothing of B selected"
    );
    assert_eq!(platform.clipboard(), "", "nothing copied");
}

/// Yes on the open chat's Delete leaves a new, empty chat: the band stays
/// in Chat (it went back to Rewrite).
pub fn deleting_the_open_chat_leaves_a_new_chat(proxy: &LaunchProxy) {
    let chat = named("Alpha plans");
    let panel = panel(proxy, "delete-chat", std::slice::from_ref(&chat));
    panel.open(Mode::Chat, Some(String::new()));
    wait_for("the open", || panel.ui().selection.is_some());
    panel.open_chat(&chat.id);
    panel.delete_viewed();
    let ui = panel.ui();
    assert!(ui.chats.is_empty(), "deleted");
    assert!(ui.chatting, "still chatting");
    assert!(
        ui.messages.is_empty() && ui.chat_id != chat.id,
        "a new chat"
    );
}

/// Return in the composer, as the keyboard sends it.
fn enter(t: &mut TestingRunner) {
    t.send_event(PlatformEvent::Keyboard {
        name: KeyboardEventName::KeyDown,
        key: Key::Named(NamedKey::Enter),
        code: Code::Enter,
        modifiers: Modifiers::default(),
    });
    settle(t);
}

/// The status line's error, if one shows.
fn error(panel: &blitznir_app::panel::Panel) -> Option<String> {
    let ui = panel.ui();
    ui.status.error.then_some(ui.status.text)
}

/// The owner's sequence: a chat picked while the open's ⌘C is still out
/// (its New chat, a sidebar row), an image attached, Return; on an error,
/// its x and Return again. The copy lands all the same and the first
/// Return sends; it said "Still copying the selection" at every Return,
/// the x notwithstanding, until the next open.
pub fn a_chat_picked_while_the_copy_is_out_still_sends(proxy: &LaunchProxy) {
    let mut png = Vec::new();
    image::RgbImage::from_pixel(40, 30, image::Rgb([40, 120, 200]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("a PNG");
    let platform = fake();
    let cfg = local_config(&answering_endpoint("Blue."));
    let panel = panel_over(proxy, "copy-out", &[], platform.clone(), cfg);
    let before = panel.ui().opened;
    let out = blitznir_core::lock(&platform.selection); // the copy waits on it
    panel.open(Mode::Chat, None);
    wait_for("the open", || panel.ui().opened > before);
    panel.open_chat("");
    drop(out);
    // the open's thread reads the copy and ends: nothing else is to come
    std::thread::sleep(std::time::Duration::from_millis(500));
    *blitznir_core::lock(&platform.image) = Some(png);
    panel.paste_image(true);
    wait_for("the image attached", || panel.ui().images.len() == 1);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    enter(&mut t);
    let mut seen = vec![format!("Return: {:?}", error(&panel))];
    if let Some(text) = error(&panel) {
        shot(&mut t, "copy-out-error");
        let (_, at) = paragraph_with(&t, &text).expect("the error shown");
        // the x right of the error's text
        t.click_cursor((f64::from(at.max_x()) + 12.0, f64::from(at.center().y)));
        settle(&mut t);
        seen.push(format!("x: {:?}", error(&panel)));
        // back into the composer (the x took the keys), Return again
        let (_, field) = paragraph_with(&t, "Ask anything").expect("the composer");
        t.click_cursor((f64::from(field.min_x()) + 20.0, f64::from(field.center().y)));
        settle(&mut t);
        enter(&mut t);
        seen.push(format!("Return: {:?}", error(&panel)));
    }
    assert_eq!(seen, ["Return: None"], "the first Return sends");
    wait_for("the answer", || {
        let ui = panel.ui();
        ui.busy.is_none() && ui.messages.len() == 2
    });
}
