//! Images as thumbnails: attached to the composer (with a Remove) and in
//! a chat's messages (with a Copy). A press on one shows it large over the
//! window (viewer.rs), among the others of its row; a right-click offers Copy.

use super::{
    icons::{self, icon_button},
    style::{Palette, RADIUS},
};
use crate::panel::{Panel, view::Shot};
use freya::prelude::*;
use std::sync::Arc;

/// A thumbnail's height; its width follows the image's proportions within
/// [`THUMB_W`], so the Remove on its corner sits on the picture itself, not
/// beside an empty frame (a tall screenshot filled a sliver of 160 pt).
const THUMB_H: f32 = 90.0;
const THUMB_W: (f32, f32) = (40.0, 240.0);

/// The image shown large, if any: the window's (`app` provides it).
#[derive(Clone, Copy, PartialEq)]
pub struct Shown(pub State<Option<Large>>);

impl Shown {
    /// The viewer's ‹ and ›, the arrow keys: the row's next image or the
    /// previous one, if one is shown among others.
    pub fn step(self, forward: bool) {
        let Shown(mut shown) = self;
        let next = (shown.peek().as_ref())
            .filter(|l| l.row.len() > 1)
            .map(|l| l.stepped(forward));
        if next.is_some() {
            shown.set(next);
        }
    }
}

/// An image shown large and the row it was pressed in (a message's images,
/// the attached ones): the viewer steps through them.
#[derive(Clone, PartialEq)]
pub struct Large {
    pub row: Vec<Shot>,
    pub at: usize,
}

impl Large {
    pub fn shot(&self) -> Option<&Shot> {
        self.row.get(self.at)
    }

    /// The next image of the row, or the previous one.
    pub fn stepped(&self, forward: bool) -> Large {
        let at = blitznir_core::picture::step(self.at, self.row.len(), forward);
        Large {
            row: self.row.clone(),
            at,
        }
    }
}

/// The right-click menu on an image: Copy, the image as attached.
fn copy_menu(panel: &Arc<Panel>, shot: &Shot) {
    let (panel, shot) = (panel.clone(), shot.clone());
    let copy = MenuButton::new()
        .on_press(move |_| {
            panel.copy_shot(shot.clone());
            ContextMenu::close();
        })
        .child("Copy");
    ContextMenu::open_from_down(Menu::new().child(copy));
}

/// `png`'s size in pixels, from its header alone.
pub(super) fn dims(png: &[u8]) -> Option<(f32, f32)> {
    let reader = image::ImageReader::new(std::io::Cursor::new(png)).with_guessed_format();
    let (w, h) = reader.ok()?.into_dimensions().ok()?;
    Some((w as f32, h.max(1) as f32))
}

/// The width for `png` at [`THUMB_H`].
fn thumb_width(png: &[u8]) -> f32 {
    dims(png).map_or(160.0, |(w, h)| {
        (THUMB_H * w / h).clamp(THUMB_W.0, THUMB_W.1)
    })
}

/// The dark disc on an image's top-right corner: the button reads on any
/// picture.
fn on_corner(button: impl IntoElement) -> Rect {
    // a layer above the picture: on the same one, the image decoded after
    // the disc was laid out painted over the disc (as over viewer.rs's bar)
    rect()
        .layer(Layer::Relative(1))
        .position(Position::new_absolute().top(3.0).right(3.0))
        .corner_radius(99.0)
        .background(Color::from_argb(170, 0, 0, 0))
        .color(Color::WHITE)
        .child(button)
}

/// Attached and stored images, as thumbnails; on their top-right corner,
/// attached ones (`removable`) have a Remove, stored ones a Copy.
pub fn thumbs(
    p: &Palette,
    shots: &[Shot],
    (panel, removable): (&Arc<Panel>, bool),
    Shown(shown): Shown,
) -> Option<Element> {
    if shots.is_empty() {
        return None;
    }
    let thumb = |(at, s): (usize, &Shot)| {
        // covering its box, centred: past the width limits it is cropped,
        // never letterboxed away from the Remove on its corner
        let image = ImageViewer::new((s.id, s.png.clone()))
            .width(Size::fill())
            .height(Size::fill())
            .aspect_ratio(AspectRatio::Max)
            .image_cover(ImageCover::Center)
            .corner_radius(RADIUS);
        let (mut shown, row) = (shown, shots.to_vec());
        let (menu, this) = (panel.clone(), s.clone());
        let image = rect()
            .expanded()
            .on_press(move |_| {
                let row = row.clone();
                shown.set(Some(Large { row, at }));
            })
            .on_secondary_down(move |e: Event<PressEventData>| {
                e.stop_propagation(); // the chat's own menu is for its text
                copy_menu(&menu, &this);
            })
            .child(image);
        let (panel, id, this) = (panel.clone(), s.id, s.clone());
        // white on the dark disc, whatever the picture
        let on_disc = &Palette {
            muted: Color::WHITE,
            ..*p
        };
        let corner = if removable {
            icon_button(on_disc, icons::X, "Remove", true, move |_| {
                panel.remove_image(id)
            })
        } else {
            icon_button(on_disc, icons::COPY, "Copy image", true, move |_| {
                panel.copy_shot(this.clone());
            })
        };
        rect()
            .key(s.id)
            .width(Size::px(thumb_width(&s.png)))
            .height(Size::px(THUMB_H))
            .child(image)
            .child(on_corner(corner))
            .into_element()
    };
    let row = rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::wrap())
        .spacing(6.0)
        .children(shots.iter().enumerate().map(thumb));
    Some(row.into_element())
}
