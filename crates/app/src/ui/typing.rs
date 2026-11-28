//! Typing while a sidebar list has the keys (ui/sidebar/step.rs): a key
//! that writes (a character with no ⌘ or Ctrl, nor Alt but on macOS, where
//! Option types characters; or Backspace) moves the focus to the composer
//! and is sent to the window again once the composer has it, so it lands
//! at the composer's caret as if typed there. Freya's Input keeps its caret
//! to itself: text put in from here would leave the caret before it, and
//! the next key would land in front. Keys typed meanwhile wait in line,
//! the ones reaching the composer itself too (composer.rs), so none
//! overtakes another: also not one sent again but not arrived yet (a key
//! typed as they went out reached the composer first; macOS CI: "ih").

use crate::panel::Panel;
use freya::prelude::*;
use freya_core::accessibility::ime::is_ime_role;
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// A key for the window again.
pub type Typed = (Key, Code, Modifiers);

/// Sends a key to the panel's window again: through the event loop, or a
/// test's own (tests/ui.rs, where the loop never runs).
#[derive(Clone)]
pub struct Resend(pub Rc<dyn Fn(Typed)>);

/// The composer, and the keys typed for it while it takes the focus.
#[derive(Clone)]
pub(super) struct TypeTo {
    composer: AccessibilityId,
    resend: Resend,
    held: Rc<RefCell<Vec<Typed>>>,
    /// Sent again, not arrived yet, oldest first; when they went out.
    flying: Rc<RefCell<(VecDeque<Typed>, Option<Instant>)>>,
}

/// The composer takes the focus within a frame or two; after this many
/// frames (none in Settings) the keys are dropped.
const FRAME: Duration = Duration::from_millis(16);
const FRAMES: usize = 30;
/// Keys sent again that have not arrived by then never will (the window
/// went): the line behind them goes on.
const LOST: Duration = Duration::from_millis(500);

pub(super) fn use_type_to(panel: &Arc<Panel>, composer: AccessibilityId) {
    let panel = panel.clone();
    use_provide_context(move || {
        let resend = try_consume_context::<Resend>()
            .unwrap_or_else(|| Resend(Rc::new(move |(k, c, m)| panel.resend_key(k, c, m))));
        TypeTo {
            composer,
            resend,
            held: Rc::default(),
            flying: Rc::default(),
        }
    });
}

/// Whether `e` writes in a text field: a character without ⌘, Ctrl or
/// Alt (Shift makes capitals), or Backspace.
pub fn writes(e: &KeyboardEventData) -> bool {
    let chord = match cfg!(target_os = "macos") {
        true => Modifiers::CONTROL | Modifiers::META,
        // AltGr comes as Ctrl+Alt: a shortcut's, never text, here
        false => Modifiers::CONTROL | Modifiers::ALT | Modifiers::META,
    };
    match &e.key {
        Key::Character(_) => !e.modifiers.intersects(chord),
        Key::Named(NamedKey::Backspace) => e.modifiers.is_empty(),
        _ => false,
    }
}

/// Whether the window's keys go to `id` now: its focus asked for is set at
/// once, the node keys go to only as the next frame is laid out (the
/// focused node's accessibility data goes with that).
fn has_keys(id: AccessibilityId) -> bool {
    let window = Platform::get().current_window();
    let committed = is_ime_role(window.focused_accessibility_node.peek().role());
    *window.focused_accessibility_id.peek() == id && committed
}

impl TypeTo {
    /// A key reaching the composer while others still wait for it or are
    /// on their way: in line behind them (true), not typed now. One of
    /// those on their way arriving is typed (false); the last of them
    /// sends the line behind it.
    pub fn hold(&self, e: &KeyboardEventData) -> bool {
        if !writes(e) {
            return false;
        }
        let typed = (e.key.clone(), e.code, e.modifiers);
        let mut flying = self.flying.borrow_mut();
        if flying.1.is_some_and(|at| at.elapsed() > LOST) {
            *flying = (VecDeque::new(), None);
        }
        if flying.0.front() == Some(&typed) {
            flying.0.pop_front();
            if flying.0.is_empty() {
                flying.1 = None;
                drop(flying);
                // the composer has the keys already: what waited goes now
                self.fly(self.held.take());
            }
            return false;
        }
        let waiting = !flying.0.is_empty() || !self.held.borrow().is_empty();
        if waiting {
            self.held.borrow_mut().push(typed);
        }
        waiting
    }

    /// Send `keys` again, in order, and expect them back.
    fn fly(&self, keys: Vec<Typed>) {
        if keys.is_empty() {
            return;
        }
        let mut flying = self.flying.borrow_mut();
        flying.0.extend(keys.iter().cloned());
        flying.1 = Some(Instant::now());
        drop(flying);
        keys.into_iter().for_each(|k| (self.resend.0)(k));
    }

    /// The composer takes the focus and then `e`, after any held before it.
    pub fn send(&self, e: &KeyboardEventData) {
        let first = self.held.borrow().is_empty();
        (self.held.borrow_mut()).push((e.key.clone(), e.code, e.modifiers));
        if !first {
            return; // the waiting task sends it in turn
        }
        let me = self.clone();
        me.composer.request_focus();
        spawn(async move {
            for _ in 0..FRAMES {
                timer(FRAME).await;
                if has_keys(me.composer) {
                    me.fly(me.held.take());
                    return;
                }
            }
            me.held.borrow_mut().clear();
        });
    }
}
