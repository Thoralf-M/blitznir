//! One after another: what a finished job or request leaves behind must
//! not touch what came after it.

use super::kit::*;
use blitznir_app::{
    panel::{Mode, view::Busy},
    ui,
};
use blitznir_core::{
    lock,
    platform::{Platform, fake::FakePlatform},
    store::Unanswered,
    tasks::Kind,
};
use freya::prelude::{LaunchProxy, Size2D};
use freya_testing::prelude::*;
use std::{sync::Arc, time::Duration};

/// A job that starts while the last one still pastes (a dictation's rewrite,
/// say) keeps its busy: the finished one's end clears only its own.
pub fn a_job_started_mid_paste_stays_busy(proxy: &LaunchProxy) {
    let platform = Arc::new(FakePlatform::new());
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "busy-handover", &[], platform.clone(), cfg);
    let next = Arc::downgrade(&panel);
    platform.on_type(move |_| {
        let Some(p) = next.upgrade() else {
            return Ok(());
        };
        if p.ui().busy == Some(Busy::Write) {
            p.rewrite_dictation("hello there".into(), true); // runs until Esc
            wait_for("the rewrite to start", || {
                p.ui().busy == Some(Busy::Rewrite)
            });
        }
        Ok(())
    });
    panel.write_out(Some("Out.".into()));
    wait_for("the paste", || platform.screen() == "Out.");
    std::thread::sleep(Duration::from_millis(300)); // the write-out's end
    assert_eq!(
        panel.ui().busy,
        Some(Busy::Rewrite),
        "the rewrite still runs"
    );
    panel.escape();
    assert!(panel.ui().busy.is_none(), "cancelled");
    assert_eq!(lock(&platform.pasted_into).len(), 1);
}

/// The model list asked for a server since dropped from config.toml comes
/// back last: it never replaces the list of the servers there now.
pub fn a_slow_model_list_never_replaces_a_newer_one(proxy: &LaunchProxy) {
    let server =
        |name: &str, url: &str| format!("[[endpoints]]\nname = \"{name}\"\nurl = \"{url}\"\n");
    let slow = failing_endpoint(Duration::from_millis(800));
    let platform = Arc::new(FakePlatform::new());
    let panel = panel_over(proxy, "models-race", &[], platform, local_config(&slow));
    panel.show_settings(true);
    panel.edit_config(server("slow", &slow));
    panel.save_config(); // asks the slow one
    panel.edit_config(server("gone", "http://127.0.0.1:9/v1"));
    panel.save_config(); // refused at once: the list says so
    let listed = |name: &str| panel.ui().models.iter().any(|r| r.endpoint == name);
    wait_for("the second list", || listed("gone"));
    std::thread::sleep(Duration::from_millis(1500)); // the slow one is back
    assert!(listed("gone") && !listed("slow"), "the newer list stays");
}

/// The hotkey again while a rewrite runs cancels it, and the next open
/// empties the composer: the typed instruction stays in the history, in a
/// row that says Cancelled where the answer would be.
pub fn a_rewrite_cut_short_by_a_new_open_keeps_its_prompt(proxy: &LaunchProxy) {
    const ASKED: &str = "turn this into a long poem about the sea";
    let platform = Arc::new(FakePlatform::new());
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "cancel-kept", &[], platform, cfg);
    panel.open(Mode::Rewrite, Some("the waves".into()));
    wait_for("the selection", || panel.ui().selection.is_some());
    panel.set_composer(ASKED.into());
    panel.run(Kind::Rewrite, 0); // runs until cancelled
    wait_for("the rewrite", || panel.ui().busy == Some(Busy::Rewrite));
    panel.open(Mode::Rewrite, Some("something else".into()));
    wait_for("the new open", || {
        panel.ui().selection.as_deref() == Some("something else")
    });
    let ui = panel.ui();
    assert!(ui.busy.is_none() && ui.composer.text.is_empty());
    let row = ui
        .recent
        .iter()
        .find(|h| h.cancelled)
        .expect("a cancelled row");
    assert_eq!((row.text.as_str(), row.mode.as_str()), ("", "rewrite"));
    assert_eq!(row.original.as_deref(), Some("the waves"));
    assert!(row.prompt.as_deref().is_some_and(|p| p.contains(ASKED)));
}

/// A rewrite whose request fails leaves its prompt in the history, with its
/// error. A chat turn cut short stays in its chat instead, saved and listed,
/// marked "Cancelled" with a Send again; no history row. Send again asks it
/// anew as the chat's last turn.
pub fn a_failed_rewrite_keeps_its_prompt_a_cancelled_chat_turn_its_chat(proxy: &LaunchProxy) {
    const ASKED: &str = "make it formal";
    const SAID: &str = "what does this paragraph mean?";
    let platform = Arc::new(FakePlatform::new());
    let cfg = local_config(&failing_endpoint(Duration::from_millis(100)));
    let panel = panel_over(proxy, "fail-kept", &[], platform.clone(), cfg);
    panel.open(Mode::Rewrite, Some("hey you".into()));
    wait_for("the selection", || panel.ui().selection.is_some());
    panel.set_composer(ASKED.into());
    panel.run(Kind::Rewrite, 0);
    let failed = || panel.ui().recent.iter().any(|h| h.failed.is_some());
    wait_for("the failed row", failed);
    let ui = panel.ui();
    let row = &ui.recent[0];
    assert!(row.unanswered().is_some_and(|w| w.starts_with("Failed: ")));
    assert!(row.prompt.as_deref().is_some_and(|p| p.contains(ASKED)));

    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "chat-kept", &[], platform, cfg);
    panel.open(Mode::Chat, Some("a paragraph".into()));
    wait_for("the selection", || panel.ui().selection.is_some());
    panel.set_composer(SAID.into());
    panel.send(); // runs until cancelled
    wait_for("the chat turn", || panel.ui().busy == Some(Busy::Chat));
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    panel.cancel(); // Esc
    wait_for("the chat listed", || panel.ui().chats.len() == 1);
    settle(&mut t);
    shot(&mut t, "chat-cancelled");
    let ui = panel.ui();
    assert!(ui.recent.iter().all(|h| h.mode != "chat"), "no history row");
    assert_eq!(ui.messages.len(), 1);
    assert_eq!(ui.messages[0].unanswered, Some(Unanswered::Cancelled));
    assert!(
        ui.composer.text.is_empty(),
        "the turn stays where it was asked"
    );
    assert!(paragraph_with(&t, SAID).is_some() && label_at(&t, "Cancelled").is_some());
    press_label(&mut t, "Send again");
    wait_for("asked again", || panel.ui().busy == Some(Busy::Chat));
    settle(&mut t);
    shot(&mut t, "chat-sent-again");
    let ui = panel.ui();
    assert_eq!(ui.messages.len(), 1, "the marked turn went, a new one came");
    assert_eq!(
        (ui.messages[0].text.as_str(), &ui.messages[0].unanswered),
        (SAID, &None)
    );
    assert!(label_at(&t, "Send again").is_none());
    // cut short by another open: kept the same way
    panel.open(Mode::Chat, Some("other".into()));
    wait_for("the new open", || {
        panel.ui().selection.as_deref() == Some("other")
    });
    let chat = &panel.ui().chats[0];
    assert_eq!(chat.messages, 1);
    assert!(
        panel.ui().recent.iter().all(|h| h.mode != "chat"),
        "still no history row"
    );
}

/// Settings' Save hands `[linux]` to the platform: the typing layout
/// changes without a restart.
pub fn a_saved_layout_reaches_the_platform_at_once(proxy: &LaunchProxy) {
    let platform = Arc::new(FakePlatform::new());
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "layout-live", &[], platform.clone(), cfg);
    panel.show_settings(true);
    panel.edit_config("[linux]\nxkb_layout = \"de\"\n".into());
    panel.save_config();
    wait_for("the layout", || {
        lock(&platform.layout).as_deref() == Some("de")
    });
}

/// Where the window system gives no theme (Wayland), the desktop's dark
/// preference from the platform makes the panel dark.
pub fn the_desktops_dark_preference_makes_the_panel_dark(proxy: &LaunchProxy) {
    use blitznir_app::ui;
    use freya::prelude::{Platform, PreferredTheme, Size2D};
    use freya_testing::prelude::TestingRunner;
    let mut fake = FakePlatform::new();
    fake.dark = Some(true);
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "dark-desktop", &[], Arc::new(fake), cfg);
    let app = move || ui::app(panel.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(760.0, 540.0), |_| {}, 1.0);
    settle(&mut t);
    let theme = t.run_in(|| *Platform::get().current_window().preferred_theme.read());
    assert!(matches!(theme, PreferredTheme::Dark));
}

/// Esc on a live dictation's rewrite leaves the dictation typed; the next
/// paste-back (here a Write out) must not take those characters back.
pub fn a_cancelled_dictation_rewrite_leaves_the_next_paste_alone(proxy: &LaunchProxy) {
    let platform = Arc::new(FakePlatform::new());
    let said = "hello there";
    platform.type_text(said).expect("typed");
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "dictation-cancel", &[], platform.clone(), cfg);
    panel.rewrite_dictation(said.into(), true);
    wait_for("the rewrite to run", || panel.ui().busy.is_some());
    panel.escape();
    assert!(panel.ui().busy.is_none(), "cancelled");
    panel.write_out(Some(" Out.".into()));
    let pasted = || !lock(&platform.pasted_into).is_empty();
    wait_for("the paste", pasted);
    assert_eq!(platform.screen(), "hello there Out.");
}

/// Esc on a live dictation's rewrite while the effect's overlay has the key
/// focus: the app dictated into gets it back, with no panel shown.
pub fn a_cancelled_dictation_rewrite_gives_the_focus_back(proxy: &LaunchProxy) {
    use std::sync::atomic::Ordering;
    let platform = Arc::new(FakePlatform::new());
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "dictation-refocus", &[], platform.clone(), cfg);
    let dictated_in = platform.focused_app();
    panel.rewrite_dictation("hello there".into(), true);
    wait_for("the rewrite to run", || panel.ui().busy.is_some());
    platform.ours_in_front.store(true, Ordering::SeqCst);
    panel.escape();
    wait_for("the focus back", || !lock(&platform.refocused).is_empty());
    assert_eq!(*lock(&platform.refocused), [dictated_in]);
    assert!(!panel.ui().shown, "no panel");
}

/// Esc on a batch dictation's rewrite: nothing was typed while it ran, so
/// what was said is pasted where it was dictated, as a failed rewrite does.
pub fn a_cancelled_batch_rewrite_puts_the_dictation_in(proxy: &LaunchProxy) {
    let platform = Arc::new(FakePlatform::new());
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "batch-cancel", &[], platform.clone(), cfg);
    panel.rewrite_dictation("hello there".into(), false);
    wait_for("the rewrite to run", || panel.ui().busy.is_some());
    assert_eq!(platform.screen(), "", "batch holds it back");
    panel.escape();
    wait_for("the dictation pasted", || {
        platform.screen() == "hello there"
    });
    assert_eq!(lock(&platform.pasted_into).len(), 1, "once");
}

/// A rewrite of a selected prompt with a screenshot attached: the button's
/// own prompt on the selection, with the image as context beside it.
pub fn a_rewrite_with_an_image_keeps_the_buttons_prompt(proxy: &LaunchProxy) {
    let mut png = Vec::new();
    image::RgbImage::from_pixel(40, 20, image::Rgb([200, 120, 40]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("a PNG");
    let mut platform = FakePlatform::new();
    platform.editable = Some(true);
    *lock(&platform.image) = Some(png);
    let platform = Arc::new(platform);
    let (url, bodies) = capturing_endpoint("A sharper prompt.");
    let button = "[[actions]]\nlabel = \"Sharpen\"\nprompt = \"Sharpen this prompt.\\n{text}\"\n";
    let cfg = blitznir_core::config::Config {
        actions: blitznir_core::config::Config::parse(button)
            .expect("a button")
            .actions,
        ..local_config(&url)
    };
    let panel = panel_over(proxy, "rewrite-image", &[], platform.clone(), cfg);
    panel.open(
        Mode::Rewrite,
        Some("draw the button in the screenshot".into()),
    );
    wait_for("the selection", || panel.ui().selection.is_some());
    panel.paste_image(true);
    wait_for("the image attached", || panel.ui().images.len() == 1);
    panel.run(Kind::Rewrite, 0);
    wait_for("the paste", || !lock(&platform.pasted_into).is_empty());
    let body = lock(&bodies).last().cloned().expect("the request");
    assert!(
        body.contains("Sharpen this prompt.\\ndraw the button in the screenshot"),
        "the button's prompt on the selection: {body}"
    );
    assert!(
        !body.contains("Read that text"),
        "not read as the input: {body}"
    );
    assert!(
        body.contains(r#""image_url":{"url":"data:image/"#),
        "the image: {body}"
    );
}

/// An image read with nothing selected stays with its history row: the row
/// opened shows it as a thumbnail that opens large; a row stored without
/// images opens as before.
pub fn a_rewrites_images_show_in_its_history_row(proxy: &LaunchProxy) {
    let mut png = Vec::new();
    image::RgbImage::from_pixel(400, 300, image::Rgb([40, 120, 200]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("a PNG");
    let mut platform = FakePlatform::new();
    platform.editable = Some(true);
    *lock(&platform.image) = Some(png);
    let platform = Arc::new(platform);
    let (url, _) = capturing_endpoint("Read from the image.");
    let old = r#"[{"text":"Old.","mode":"rewrite","ts":"2020-01-02T09:30:00","original":"old"}]"#;
    let history = data_dir("history-image").join("history.json");
    let seed = |_: &_| std::fs::write(&history, old).expect("an old row");
    let cfg = local_config(&url);
    let panel = panel_seeded(proxy, "history-image", &[], platform.clone(), cfg, seed);
    panel.open(Mode::Rewrite, Some(String::new())); // nothing selected
    wait_for("the open", || panel.ui().selection.as_deref() == Some(""));
    panel.paste_image(true);
    wait_for("the image attached", || panel.ui().images.len() == 1);
    panel.run(Kind::Rewrite, 0);
    wait_for("the row", || panel.ui().recent.len() == 2);
    let row = panel.ui().recent[0].clone();
    assert_eq!(row.text, "Read from the image.");
    assert_eq!(row.images.len(), 1, "kept with its image");
    let file = data_dir("history-image")
        .join("images")
        .join(&row.images[0]);
    assert!(file.exists(), "written to images/");
    panel.open_recent(0);
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    let thumbs = super::view::decoded(&mut t, 1);
    shot(&mut t, "history-image-row");
    assert_eq!(thumbs.len(), 1, "its thumbnail: {thumbs:?}");
    assert!(thumbs[0].height() <= 90.0, "a thumbnail");
    let thumb = thumbs[0];
    t.click_cursor((f64::from(thumb.min_x()) + 10.0, f64::from(thumb.center().y)));
    let large = super::view::decoded(&mut t, 2)[0];
    shot(&mut t, "history-image");
    assert_eq!(
        (large.width(), large.height()),
        (400.0, 300.0),
        "shown large"
    );
    t.press_key(Key::Named(NamedKey::Escape));
    settle(&mut t);
    panel.open_recent(1); // the row from before images were kept
    settle(&mut t);
    assert_eq!(
        panel.ui().about.as_ref().map(|h| h.text.as_str()),
        Some("Old.")
    );
    assert!(
        super::view::images(&t).is_empty(),
        "no images, no thumbnails"
    );
}

/// The open hotkey and the tray: Chat with nothing selected, Rewrite on a
/// selection (Return then rewrites it).
pub fn an_open_on_nothing_selected_chats(proxy: &LaunchProxy) {
    let platform = Arc::new(FakePlatform::new());
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "open-pick", &[], platform.clone(), cfg);
    panel.open(Mode::Pick, None);
    wait_for("the open", || panel.ui().selection.is_some());
    assert!(panel.ui().chatting, "nothing selected: Chat");
    *lock(&platform.selection) = Some("the waves".into());
    panel.open(Mode::Pick, None);
    wait_for("the second open", || {
        panel.ui().selection.as_deref() == Some("the waves")
    });
    assert!(!panel.ui().chatting, "a selection: Rewrite");
}
