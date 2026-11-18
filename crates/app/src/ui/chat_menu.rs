//! The chat's text as any app's: ⌘C and ⌘A, and a right-click menu with
//! Copy, Select All and Find in Chat. The menu takes the selected text as
//! it opens: the click on one of its items clears the selection first.

use super::{answer::Selection, chat_find::ChatFind, keys::command};
use crate::panel::Panel;
use blitznir_core::markdown::select;
use freya::prelude::*;
use std::sync::Arc;

impl Selection {
    /// The selected text, if any.
    pub fn text(&self) -> Option<String> {
        let (a, b) = (*self.sel.peek())?;
        Some(select::selected(&self.pieces.borrow(), a, b)).filter(|t| !t.is_empty())
    }

    /// The whole chat selected; false: it has no text.
    pub fn select_all(&self) -> bool {
        let pieces = self.pieces.borrow();
        let Some(last) = pieces.len().checked_sub(1) else {
            return false;
        };
        let mut sel = self.sel;
        sel.set(Some(((0, 0), (last, select::len16(&pieces[last].text)))));
        true
    }

    /// ⌘C copies the selection, ⌘A selects the chat: true = taken.
    pub fn key(&self, e: &Event<KeyboardEventData>, panel: &Arc<Panel>) -> bool {
        let Key::Character(c) = &e.key else {
            return false;
        };
        if !command(e.modifiers) {
            return false;
        }
        match c.as_str() {
            "c" => self.text().is_some_and(|text| {
                panel.copy(text, "Copied".into());
                true
            }),
            "a" => self.select_all(),
            _ => false,
        }
    }
}

/// The right-click menu at the pointer.
pub fn open(s: &Selection, panel: &Arc<Panel>, find: ChatFind) {
    let text = s.text();
    let item = |name: &'static str, mut act: Box<dyn FnMut()>| {
        MenuButton::new()
            .on_press(move |_| {
                act();
                ContextMenu::close();
            })
            .child(name)
    };
    let (copied, panel, all, query) = (text.clone(), panel.clone(), s.clone(), text);
    let copy = copied.map(|t| {
        item(
            "Copy",
            Box::new(move || panel.copy(t.clone(), "Copied".into())),
        )
    });
    let select_all = item(
        "Select All",
        Box::new(move || {
            all.select_all();
        }),
    );
    let find_it = item("Find in Chat", Box::new(move || find.show(query.clone())));
    ContextMenu::open_from_down(
        Menu::new()
            .maybe_child(copy)
            .child(select_all)
            .child(find_it),
    );
}
