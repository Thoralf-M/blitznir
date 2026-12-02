//! Hands-free's side of the fix box (shared's hands/fix.rs): its messages
//! and the box's Done. Words said while an edit is up change it again,
//! each change on the latest edit, as often as one likes.

use super::Fixing;
use crate::panel::Panel;
use blitznir::hands::{Ask, Fix};
use blitznir_core::lock;
use std::sync::{Arc, atomic::Ordering};

impl Panel {
    /// The box's Done: the instruction being said ends now.
    pub fn finish_fix(&self) {
        if let Some(Some(done)) = lock(&self.fix_listening).clone() {
            done();
        }
    }

    /// The pause that ends a dictated instruction (`[wake] edit_quiet_s`).
    pub fn fix_pause(&self) -> std::time::Duration {
        std::time::Duration::from_secs_f32(self.cfg().wake.edit_quiet_s)
    }

    /// Whether the box's Done has an instruction to end: one dictated.
    pub fn fix_finishes(&self) -> bool {
        matches!(*lock(&self.fix_listening), Some(Some(_)))
    }

    /// Hands-free's fix: asked, or answered by voice. Whether it took it
    /// (an answer with no fix of ours is any other utterance).
    pub fn fix(self: &Arc<Self>, f: Fix) -> bool {
        match f {
            Fix::Ask(ask) => {
                let listened = lock(&self.fix_listening).take().is_some();
                if self.fix_dropped.swap(false, Ordering::SeqCst) && listened {
                    log::info!("fix: its box was closed while it listened: not asked");
                    return true;
                }
                self.fix_ask(ask);
                true
            }
            Fix::Ending(said) => {
                log::debug!(target: blitznir_core::SAID, "edit box: ending with {said:?}");
                if let Some(done) = lock(&self.fix_listening).as_mut() {
                    *done = None; // nothing left for Done to end
                }
                let up = (lock(&self.fixing).as_ref()).map(|f| {
                    (
                        f.to,
                        Some(f.id),
                        f.edited.clone().unwrap_or_else(|| f.typed.clone()),
                    )
                });
                let (to, id, text) = up.unwrap_or_else(|| {
                    let to = self.platform.focused_app();
                    (
                        to,
                        None,
                        self.platform.text_before_caret(&to).unwrap_or_default(),
                    )
                });
                self.fix_working(to, (&said, &text), id, "Got it: editing\u{2026}");
                true
            }
            Fix::Heard(said) => {
                *lock(&self.fix_said) = said;
                true
            }
            Fix::Listening(done) => {
                log::debug!(target: blitznir_core::SAID, "edit box: listening");
                *lock(&self.fix_listening) = Some(done);
                self.fix_dropped.store(false, Ordering::SeqCst);
                lock(&self.fix_said).clear();
                self.set_dictating(false); // the chat's field wave: its words go to the box
                // an edit up: the change is said over its latest version
                let up = (lock(&self.fixing).as_ref()).map(|f| {
                    (
                        f.to,
                        f.id,
                        f.edited.clone().unwrap_or_else(|| f.typed.clone()),
                    )
                });
                if let Some((to, id, latest)) = up {
                    self.fix_working(
                        to,
                        ("", &latest),
                        Some(id),
                        "Listening for a change\u{2026}",
                    );
                    return true;
                }
                let to = self.platform.focused_app();
                let field = self.platform.text_before_caret(&to).unwrap_or_default();
                self.fix_working(to, ("", &field), None, "Listening for what to fix…");
                true
            }
            Fix::More(None) => {
                let Some((to, id, said, typed)) = (lock(&self.fixing).as_ref())
                    .map(|f| (f.to, f.id, f.instruction.clone(), f.typed.clone()))
                else {
                    return false;
                };
                self.fix_working(to, (&said, &typed), Some(id), "Listening for more…");
                true
            }
            Fix::More(Some(words)) => self.refine(words),
            Fix::Up => lock(&self.fixing).is_some(),
            Fix::Answer(true) => self.confirm_fix(),
            Fix::Answer(false) => self.cancel_fix(),
        }
    }

    /// More words for the edit up: asked on its latest edit, which the box
    /// shows against what was typed. None said (the box only listened):
    /// its preview again.
    fn refine(self: &Arc<Self>, words: String) -> bool {
        lock(&self.fix_listening).take();
        if words.trim().is_empty() {
            let back = (lock(&self.fixing).as_ref())
                .map(|f| (f.id, f.edited.clone(), f.instruction.clone()));
            if let Some((id, Some(edited), instruction)) = back {
                self.preview_fix(id, &edited, &instruction);
            }
            return true;
        }
        let Some(f): Option<Fixing> = lock(&self.fixing).take() else {
            return false;
        };
        f.cancel.cancel();
        log::info!(
            "fix: changed again on its latest edit, {} chars",
            words.chars().count()
        );
        let ask = Ask {
            to: f.to,
            typed: Ok(f.typed),
            instruction: words,
            done: f.done,
        };
        self.ask_fix(ask, false, f.edited);
        true
    }
}
