//! A message's several images: the large view steps through them, and a
//! right-click on one copies it.

use super::{
    kit::*,
    view::{decoded, images},
};
use blitznir_app::{
    panel::{Mode, Panel},
    ui,
};
use blitznir_core::{lock, platform::fake::FakePlatform};
use freya::prelude::{Area, Key, LaunchProxy, NamedKey, Size2D};
use freya_testing::prelude::*;
use std::sync::Arc;

/// A one-colour PNG of `w` × `h`.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut png = Vec::new();
    image::RgbImage::from_pixel(w, h, image::Rgb([40, 120, 200]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("a PNG");
    png
}

/// A panel whose chat has one question with `pngs` attached, answered.
fn sent_with(proxy: &LaunchProxy, name: &str, pngs: &[Vec<u8>]) -> (Arc<Panel>, Arc<FakePlatform>) {
    let platform = fake();
    let cfg = local_config(&answering_endpoint("Two blue images."));
    let panel = panel_over(proxy, name, &[], platform.clone(), cfg);
    panel.open(Mode::Chat, Some(String::new()));
    wait_for("the open", || panel.ui().selection.is_some());
    for (n, png) in pngs.iter().enumerate() {
        *lock(&platform.image) = Some(png.clone());
        panel.paste_image(true);
        wait_for("the image attached", || panel.ui().images.len() == n + 1);
    }
    *lock(&platform.image) = None;
    panel.send();
    wait_for("the answer", || {
        let ui = panel.ui();
        ui.busy.is_none() && ui.messages.len() == 2
    });
    (panel, platform)
}

/// The size of the largest image shown, once decoded.
fn largest(t: &mut TestingRunner) -> (f32, f32) {
    let a = decoded(t, 3)[0];
    (a.width(), a.height())
}

fn key(t: &mut TestingRunner, key: NamedKey) {
    t.press_key(Key::Named(key));
    settle(t);
}

/// A message's two images: › and ‹ in the large view, and the arrow keys,
/// show the other one, round from the last to the first.
pub fn the_large_view_steps_through_a_messages_images(proxy: &LaunchProxy) {
    let (panel, _) = sent_with(proxy, "image-steps", &[png(400, 300), png(200, 100)]);
    let app = move || ui::app(panel.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    let mut thumbs = decoded(&mut t, 2);
    thumbs.sort_by(|a, b| a.min_x().total_cmp(&b.min_x()));
    let first = thumbs[0];
    t.click_cursor((f64::from(first.min_x()) + 10.0, f64::from(first.center().y)));
    assert_eq!(largest(&mut t), (400.0, 300.0), "the one pressed");
    shot(&mut t, "image-steps");
    press_label(&mut t, "›");
    assert_eq!(largest(&mut t), (200.0, 100.0), "› the next");
    press_label(&mut t, "›");
    assert_eq!(largest(&mut t), (400.0, 300.0), "round to the first");
    key(&mut t, NamedKey::ArrowLeft);
    assert_eq!(largest(&mut t), (200.0, 100.0), "← round to the last");
    key(&mut t, NamedKey::ArrowRight);
    assert_eq!(largest(&mut t), (400.0, 300.0), "→ the next");
    press_label(&mut t, "‹");
    assert_eq!(largest(&mut t), (200.0, 100.0), "‹ the previous");
    key(&mut t, NamedKey::Escape);
    assert_eq!(images(&t).len(), 2, "closed: the thumbnails alone");
}

/// A right-click at `at`'s left.
fn right_click(t: &mut TestingRunner, at: Area) {
    let cursor = (f64::from(at.min_x()) + 10.0, f64::from(at.center().y));
    t.move_cursor(cursor);
    for name in [MouseEventName::MouseDown, MouseEventName::MouseUp] {
        t.send_event(PlatformEvent::Mouse {
            name,
            cursor: cursor.into(),
            button: Some(MouseButton::Right),
        });
        settle(t);
    }
}

/// A right-click on an image, in the chat or attached, offers Copy (not the
/// chat's text menu), which puts that image on the clipboard.
pub fn a_right_click_on_an_image_copies_it(proxy: &LaunchProxy) {
    let (sent, attached) = (png(400, 300), png(120, 90));
    let (panel, platform) = sent_with(proxy, "image-menu", std::slice::from_ref(&sent));
    let p = panel.clone();
    let app = move || ui::app(p.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    let in_chat = decoded(&mut t, 1)[0];
    right_click(&mut t, in_chat);
    shot(&mut t, "image-menu");
    assert!(label_at(&t, "Select All").is_none(), "not the chat's menu");
    press_label(&mut t, "Copy");
    wait_for("the copy", || lock(&platform.image).is_some());
    assert_eq!(lock(&platform.image).as_deref(), Some(&sent[..]));
    assert!(label_at(&t, "Copy").is_none(), "the menu closed");
    *lock(&platform.image) = Some(attached.clone());
    panel.paste_image(true);
    wait_for("the image attached", || panel.ui().images.len() == 1);
    *lock(&platform.image) = None;
    let shown = decoded(&mut t, 2);
    let thumb = (shown.iter())
        .max_by(|a, b| a.min_y().total_cmp(&b.min_y()))
        .copied()
        .expect("the composer's thumbnail, the lowest");
    right_click(&mut t, thumb);
    press_label(&mut t, "Copy");
    wait_for("the copy", || lock(&platform.image).is_some());
    assert_eq!(lock(&platform.image).as_deref(), Some(&attached[..]));
}
