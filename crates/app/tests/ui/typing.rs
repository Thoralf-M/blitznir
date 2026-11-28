//! Typing while a sidebar list has the keys goes to the composer
//! (ui/typing.rs).

use super::{
    arrows::{chats, click_row, focused},
    kit::*,
};
use blitznir_app::{
    panel::Panel,
    ui::{
        self,
        typing::{Resend, Typed},
    },
};
use freya::prelude::{LaunchProxy, Size2D};
use freya_testing::prelude::*;
use std::{cell::RefCell, rc::Rc, sync::Arc};

/// The keys the UI sends to its window again: the event loop's part, which
/// never runs here, is the test's.
type Sent = Rc<RefCell<Vec<Typed>>>;

/// [`chats`] in a UI whose keys sent again land in [`Sent`].
fn chats_resending(proxy: &LaunchProxy, name: &str) -> (Arc<Panel>, TestingRunner, Sent) {
    let chats = chats();
    let panel = panel(proxy, name, &chats);
    let (p, sent) = (panel.clone(), Sent::default());
    let app = move || ui::app(p.clone());
    let to = sent.clone();
    let resend = move |r: &mut freya_core::runner::Runner| {
        r.provide_root_context(|| Resend(Rc::new(move |k| to.borrow_mut().push(k))));
    };
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), resend, 1.0);
    settle(&mut t);
    (panel, t, sent)
}

/// `text` typed as one key, then the keys sent again delivered.
fn type_key(t: &mut TestingRunner, sent: &Sent, text: &str, modifiers: Modifiers) {
    let key = Key::Character(text.into());
    let (code, name) = (Code::Unidentified, KeyboardEventName::KeyDown);
    t.send_event(PlatformEvent::Keyboard {
        name,
        key,
        code,
        modifiers,
    });
    settle(t);
    for (key, code, modifiers) in sent.take() {
        t.send_event(PlatformEvent::Keyboard {
            name,
            key,
            code,
            modifiers,
        });
        settle(t);
    }
}

/// A press on a chat row, then "hi" typed: the composer holds it, with the
/// key focus. From the list ⌘, still opens Settings, and is typed nowhere.
pub fn typing_in_the_list_goes_to_the_composer(proxy: &LaunchProxy) {
    let (panel, mut t, sent) = chats_resending(proxy, "arrows-typing");
    let first = panel.ui().chats[0].name.clone();
    click_row(&mut t, &first);
    type_key(&mut t, &sent, "h", Modifiers::default());
    type_key(&mut t, &sent, "i", Modifiers::default());
    assert_eq!(panel.ui().composer.text, "hi", "both keys in the composer");
    let (_, field) = paragraph_with(&t, "hi").expect("the composer's text");
    let focus = focused(&mut t).expect("a focus");
    assert!(focus.contains(field.center()), "the composer has the keys");
    click_row(&mut t, &first);
    let command = if cfg!(target_os = "macos") {
        Modifiers::META
    } else {
        Modifiers::CONTROL
    };
    type_key(&mut t, &sent, ",", command);
    assert!(panel.ui().settings, "⌘, opened Settings");
    assert_eq!(panel.ui().composer.text, "hi", "and typed nothing");
}
