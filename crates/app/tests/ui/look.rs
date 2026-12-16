//! The key screens in dark and light, to look at with `UI_SHOTS`: a chat
//! with its thinking open, code and a table; Find's marks and a selection
//! over each; Send hovered and held; the image shown large; a rewrite; the
//! revert box; the Settings form, a switch on, and its text. Asserts only
//! what it presses and drags.

use super::kit::*;
use blitznir_app::{
    panel::{Mode, form::Target},
    ui,
};
use blitznir_core::{
    config::form::field,
    lock,
    platform::fake::FakePlatform,
    store::{Chat, Store},
};
use freya::prelude::{LaunchProxy, Platform, PreferredTheme, Size2D, use_hook};
use freya_testing::prelude::*;
use std::sync::Arc;

const ANSWER: &str = "Use the fluent setters; `gas_budget` alone sets the gas.\n\n\
```rust\nlet tx = Tx::new().gas_budget(50).sender(me);\n```\n\n\
| Pattern | Calls |\n|---|---|\n| Bulk | 1 per gas change |\n| Fluent | n |\n\n\
* **Concise:** one line per field.\n* **Atomic:** built in *one go*.";

fn chat() -> Chat {
    let mut chat = Chat::new();
    chat.name = "Which setter pattern?".into();
    chat.messages = vec![
        message("user", "Bulk or fluent setters for the gas budget?".into()),
        message("assistant", ANSWER.into()),
    ];
    chat.messages[1].thinking =
        "The user sets one field most of the time.\nA bulk setter forces the gas and all.".into();
    chat
}

fn runner(panel: &Arc<blitznir_app::panel::Panel>, dark: bool) -> TestingRunner {
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    let theme = if dark {
        PreferredTheme::Dark
    } else {
        PreferredTheme::Light
    };
    t.run_in(|| Platform::get().current_window().preferred_theme.set(theme));
    settle(&mut t);
    t
}

fn find(t: &mut TestingRunner, query: &str) {
    let modifiers = if cfg!(target_os = "macos") {
        Modifiers::META
    } else {
        Modifiers::CONTROL
    };
    t.send_event(PlatformEvent::Keyboard {
        name: KeyboardEventName::KeyDown,
        key: Key::Character("f".into()),
        code: Code::Unidentified,
        modifiers,
    });
    settle(t);
    t.write_text(query);
    animate(t, 300);
}

/// A drag from the start of the paragraph holding `from` to the end of the
/// one holding `to`.
fn drag(t: &mut TestingRunner, from: &str, to: &str) {
    let (_, a) = paragraph_with(t, from).expect("the drag's start");
    let (_, b) = paragraph_with(t, to).expect("the drag's end");
    let start = (f64::from(a.min_x()) + 1.0, f64::from(a.min_y()) + 4.0);
    let end = (f64::from(b.max_x()) - 2.0, f64::from(b.max_y()) - 4.0);
    t.move_cursor(start);
    t.press_cursor(start);
    settle(t);
    t.move_cursor(end);
    settle(t);
    t.release_cursor(end);
    settle(t);
}

/// The selection over the answer (text, inline code, code, table), then
/// over the thinking trace's muted text.
fn selections(t: &mut TestingRunner, name: &str) {
    drag(t, "Use the fluent", "Fluent");
    shot(t, &format!("look-{name}-select"));
    drag(t, "The user sets", "The user sets");
    shot(t, &format!("look-{name}-select-trace"));
}

/// Each key screen, shot as `look-<theme>-<screen>`.
pub fn the_key_screens_in_both_themes(proxy: &LaunchProxy) {
    for dark in [true, false] {
        let name = if dark { "dark" } else { "light" };
        let c = chat();
        let mut other = Chat::new();
        other.name = "Rust lifetimes in one page".into();
        other.messages = vec![message("user", "hi".into())];
        let seed = |s: &Store| {
            for line in ["Call me back after lunch", "The meeting moved to Friday"] {
                s.add_history(line, "live").expect("a dictation");
            }
        };
        let cfg = local_config(&silent_endpoint());
        let chats = [c.clone(), other];
        let panel = panel_seeded(proxy, &format!("look-{name}"), &chats, fake(), cfg, seed);
        panel.open_history(true);
        panel.open_chat(&c.id);
        let mut t = runner(&panel, dark);
        press_label(&mut t, "Thinking");
        shot(&mut t, &format!("look-{name}-chat"));
        primary_states(&mut t, name);
        selections(&mut t, name);
        find(&mut t, "gas");
        shot(&mut t, &format!("look-{name}-find"));
        panel.set_folded(true);
        settle(&mut t);
        shot(&mut t, &format!("look-{name}-folded"));
        panel.set_folded(false);
        panel.show_settings(true);
        settle(&mut t);
        shot(&mut t, &format!("look-{name}-settings"));
        // a switch shown on: set before its page mounts it
        let copy = field("dictation", "auto_copy").expect("in the form");
        panel.form_set(Target::Field(copy), "true".into());
        press_label(&mut t, "Dictation");
        shot(&mut t, &format!("look-{name}-switches"));
        press_label(&mut t, "config.toml");
        shot(&mut t, &format!("look-{name}-config"));
        sideways(&mut t, name);
        rewrite_and_image(proxy, name, dark);
        the_box(proxy, name, dark);
    }
}

/// Send hovered (its tooltip up), then held down; released off it, so
/// nothing is sent.
fn primary_states(t: &mut TestingRunner, name: &str) {
    let at = label_at(t, "Send").expect("the Send button");
    let c = (f64::from(at.center().x), f64::from(at.center().y));
    t.move_cursor(c);
    animate(t, 1200); // the tooltip's delay
    shot(t, &format!("look-{name}-send-hover"));
    t.press_cursor(c);
    settle(t);
    shot(t, &format!("look-{name}-send-pressed"));
    t.move_cursor((5.0, 300.0));
    t.release_cursor((5.0, 300.0));
    settle(t);
}

/// The revert box offering a rewrite: Use rewrite, Replace or Suggest.
fn the_box(proxy: &LaunchProxy, name: &str, dark: bool) {
    use blitznir_app::ui::revert::{BoxKind, Shown, app};
    let panel = panel(proxy, &format!("look-box-{name}"), &[]);
    let shown = Shown {
        text: "Hello there, the meeting moved to Friday.".into(),
        kind: BoxKind::Suggest,
        replaces: Some(false),
    };
    let theme = if dark {
        PreferredTheme::Dark
    } else {
        PreferredTheme::Light
    };
    // the box takes its theme once, as it mounts: set before
    let view = move || {
        use_hook(|| Platform::get().current_window().preferred_theme.set(theme));
        app(panel.clone(), shown.clone())
    };
    let (mut t, ()) = TestingRunner::new(view, Size2D::new(400.0, 132.0), |_| {}, 1.0);
    settle(&mut t);
    shot(&mut t, &format!("look-{name}-box"));
}

/// The config text's long lines scroll sideways under a horizontal wheel.
fn sideways(t: &mut TestingRunner, name: &str) {
    const LINE: &str = "Blitznir settings";
    let (_, before) = paragraph_with(t, LINE).expect("the config text");
    let over = (450.0, f64::from(before.center().y)); // the line runs far past the window
    t.scroll(over, (-120.0, 0.0));
    animate(t, 400);
    let (_, after) = paragraph_with(t, LINE).expect("the config text");
    assert!(
        after.min_x() < before.min_x() - 20.0,
        "scrolled: {before:?} -> {after:?}"
    );
    shot(t, &format!("look-{name}-config-sideways"));
}

/// A rewrite opened on a selection, then an image shown large.
fn rewrite_and_image(proxy: &LaunchProxy, name: &str, dark: bool) {
    let mut png = Vec::new();
    // bright, where a corner button must still show
    image::RgbImage::from_fn(400, 300, |x, y| {
        image::Rgb([200 + (x / 8) as u8, 210, 190 + (y / 8) as u8])
    })
    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
    .expect("a PNG");
    let platform = Arc::new(FakePlatform::new());
    *lock(&platform.image) = Some(png);
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, &format!("look-rw-{name}"), &[], platform, cfg);
    panel.open(
        Mode::Rewrite,
        Some("the meeting is moved to friday i think".into()),
    );
    wait_for("the open", || panel.ui().shown);
    let mut t = runner(&panel, dark);
    shot(&mut t, &format!("look-{name}-rewrite"));
    panel.open(Mode::Chat, Some(String::new()));
    panel.paste_image(true);
    wait_for("the image attached", || panel.ui().images.len() == 1);
    let thumb = super::view::decoded(&mut t, 1)[0];
    shot(&mut t, &format!("look-{name}-attached"));
    t.click_cursor((f64::from(thumb.min_x()) + 10.0, f64::from(thumb.center().y)));
    settle(&mut t);
    shot(&mut t, &format!("look-{name}-image"));
}

/// Hands-free's note at the top of the screen (`UI_SHOTS`): a heard line, and
/// after a miss the phrases, all inside its height.
pub fn the_note_says_what_was_heard_and_after_a_miss_what_to_say(_proxy: &LaunchProxy) {
    use blitznir_app::ui::note::{Note, WIDTH, app};
    let help = vec![
        ("hey blitz …".to_string(), "dictate"),
        ("blitz send".to_string(), "press Return"),
        (
            "blitz edit …".to_string(),
            "edit the field: \"delete the last word\"",
        ),
        ("blitz help".to_string(), "this list"),
        (
            "blitz …".to_string(),
            "app, tab, music, scroll: \"Spotify\", \"next song\", \"runter\"",
        ),
    ];
    let cases = [
        ("note-done", "Spotify → app: Spotify", vec![]),
        ("note-miss", "Heard \"Spotfy\": nothing open like it", help),
    ];
    for (name, text, help) in cases {
        let note = Note {
            text: text.into(),
            help,
            show: std::time::Duration::from_secs(20),
        };
        let h = note.height() as f32;
        let shown = note.clone();
        let (mut t, ()) = TestingRunner::new(
            move || app(None, shown.clone()),
            Size2D::new(WIDTH as f32, h),
            |_| {},
            1.0,
        );
        settle(&mut t);
        shot(&mut t, name);
        let line = label_where(&t, |l| l == text).expect("the heard line");
        assert!(line.max_y() <= h, "{name}: its line inside");
        for (say, _) in &note.help {
            let quoted = format!("\u{201c}{say}\u{201d}");
            let at = label_where(&t, |l| l == quoted).expect("a phrase");
            assert!(at.max_y() <= h, "{name}: {say} inside");
        }
    }
}
