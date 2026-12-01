//! `[wake] fix` (hands-free's side: shared's hands/fix.rs): what Blitznir
//! typed, edited by the model as a dictated instruction says, previewed in
//! the box by the text (ui/fix.rs). Only Confirm changes the text: said,
//! clicked, or Return in the clicked box. "cancel", Esc, its x, a key or a
//! click elsewhere (the revert box's rules) or [`ANSWER`] without one drop
//! it. Confirm applies it only while the field still shows the text it
//! edited: else the box says why and nothing changes.

use super::{Panel, spawn};
use crate::ui::{fix::Preview, revert::BoxKind};
use blitznir::hands::{Ask, Fix};
use blitznir_core::{llm::CancellationToken, lock, platform::Focus, tasks, textproc::diff};
use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

/// How long a preview waits for its answer: 10 s closed it while the
/// owner still read the diff and said "confirm"; 30 s felt long idle.
pub const ANSWER: Duration = Duration::from_secs(20);

/// A fix asked of the model, until it is applied or dropped.
pub struct Fixing {
    id: u64,
    to: Focus,
    /// What Blitznir typed, which the edit replaces.
    typed: String,
    /// What it was asked to do: more said goes on it.
    instruction: String,
    /// The preview is up: before it, "confirm" has nothing to confirm.
    shown: bool,
    cancel: CancellationToken,
    /// Tells hands-free what it typed now.
    done: Box<dyn FnOnce(String) + Send>,
}

impl Panel {
    /// Hands-free's fix: asked, or answered by voice. Whether it took it
    /// (an answer with no fix of ours is any other utterance).
    pub fn fix(self: &Arc<Self>, f: Fix) -> bool {
        match f {
            Fix::Ask(ask) => {
                let listened = self.fix_listening.swap(false, Ordering::SeqCst);
                if self.fix_dropped.swap(false, Ordering::SeqCst) && listened {
                    log::info!("fix: its box was closed while it listened: not asked");
                    return true;
                }
                self.fix_ask(ask);
                true
            }
            Fix::Heard(said) => {
                *lock(&self.fix_said) = said;
                true
            }
            Fix::Listening => {
                self.fix_listening.store(true, Ordering::SeqCst);
                self.fix_dropped.store(false, Ordering::SeqCst);
                lock(&self.fix_said).clear();
                self.set_dictating(false); // the chat's field wave: its words go to the box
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
            Fix::More(Some(words)) => {
                let Some(said) = lock(&self.fixing).as_ref().map(|f| f.instruction.clone()) else {
                    return false;
                };
                self.refix(format!("{said} {words}").trim().to_string());
                true
            }
            Fix::Answer(true) => self.confirm_fix(),
            Fix::Answer(false) => self.cancel_fix(),
        }
    }

    fn fix_ask(self: &Arc<Self>, ask: Ask) {
        self.ask_fix(ask, false);
    }

    /// [`Panel::fix_ask`]; `again`: a retry, which samples (the same
    /// near-greedy request gives the same answer).
    fn ask_fix(self: &Arc<Self>, ask: Ask, again: bool) {
        // a new one replaces any, and its box
        let old = lock(&self.fixing).take(); // let go before take_fix locks the box
        if let Some(old) = old {
            old.cancel.cancel();
            self.take_fix(Some(old.id));
        }
        let Ask {
            to,
            typed,
            instruction,
            done,
        } = ask;
        let cfg = self.cfg();
        let edits = cfg.wake.fix_in_dictation();
        let phrase = edits.split(',').next().map_or("", str::trim);
        let typed = match typed {
            // the phrase again, a word, noise: no model asked for nothing
            Ok(_) if !instruction.chars().any(char::is_alphanumeric) => Err(format!(
                "Say what to change after \u{201c}{phrase}\u{201d}, e.g. \u{201c}delete the last 10 words\u{201d}."
            )),
            t => t.map_err(str::to_string),
        };
        let (typed, (ep, model)) = match typed.map(|t| (t, self.target(&cfg))) {
            Ok((t, Ok(target))) => (t, target),
            Ok((_, Err(e))) => return self.fix_note(to, &instruction, &e),
            Err(why) => return self.fix_note(to, &instruction, &why),
        };
        let id = self.shots.fetch_add(1, Ordering::SeqCst);
        let cancel = CancellationToken::default();
        let fixing = Fixing {
            id,
            to,
            typed: typed.clone(),
            instruction: instruction.clone(),
            shown: false,
            cancel: cancel.clone(),
            done,
        };
        *lock(&self.fixing) = Some(fixing);
        log::info!(
            "fix: {model} on {}, {} chars, instruction {} chars",
            ep.name,
            typed.chars().count(),
            instruction.chars().count()
        );
        (self.hooks.busy)(Some("Fixing…"));
        self.fix_working(to, (&instruction, &typed), Some(id), "Fixing\u{2026}");
        let me = self.clone();
        let ask = move || {
            let body = tasks::fix_body(&model, &typed, &instruction, again);
            let quiet = &mut |_: &str| {};
            let out = me.block_on(me.client.stream_capped(&ep, body, quiet, &cancel));
            if !lock(&me.view).job.busy() {
                (me.hooks.busy)(None);
            }
            if cancel.is_cancelled() {
                return;
            }
            match out {
                Ok(a) => {
                    let said = blitznir_core::SAID;
                    log::debug!(target: said, "edit: {instruction:?} on {typed:?}, answer {a:?}");
                    me.preview_fix(id, &tasks::fix_result(&typed, &a), &instruction)
                }
                Err(e) => {
                    log::warn!("fix failed: {e}");
                    let why = format!("Fix failed: {}", e.detailed());
                    me.retry_note(to, &instruction, id, &why);
                }
            }
        };
        if let Err(e) = spawn("fix", ask) {
            log::error!("fix: {e}");
            self.drop_fix(Some(id));
        }
    }

    /// Fix `id`'s edit, `edited`, shown against what was typed.
    fn preview_fix(self: &Arc<Self>, id: u64, edited: &str, instruction: &str) {
        let Some((to, typed)) = (lock(&self.fixing).as_ref())
            .filter(|f| f.id == id)
            .map(|f| (f.to, f.typed.clone()))
        else {
            return; // dropped meanwhile
        };
        if edited == typed {
            return self.retry_note(to, instruction, id, "The model changed nothing.");
        }
        let preview = Preview {
            instruction: instruction.into(),
            parts: diff::words(&typed, edited),
            note: None,
            working: false,
            subject: String::new(),
        };
        if !self.fix_box(to, (&typed, edited), Some(id), preview) {
            self.drop_fix(Some(id));
            return self.tray.flash("Fix: no place for its preview");
        }
        // up: from now on a confirm without its box is no answer to it
        if let Some(f) = lock(&self.fixing).as_mut().filter(|f| f.id == id) {
            f.shown = true;
        }
    }

    /// Why there is nothing to confirm, in the box.
    fn fix_note(self: &Arc<Self>, to: Focus, instruction: &str, why: &str) {
        log::info!("fix: {why}");
        self.note_box(to, (instruction, ""), None, (why, false));
    }

    /// Why fix `id` has nothing to confirm, in its box: it stays asked, so
    /// the instruction typed over (or Retry) asks again; Close drops it.
    fn retry_note(self: &Arc<Self>, to: Focus, instruction: &str, id: u64, why: &str) {
        log::info!("fix: {why}");
        self.note_box(to, (instruction, ""), Some(id), (why, false));
    }

    /// What it is doing (`says`) for fix `id` (None: none yet), in the box:
    /// "cancel", Esc or its x drop it.
    /// `subject`: the text it will change, shown under it.
    fn fix_working(
        self: &Arc<Self>,
        to: Focus,
        (instruction, subject): (&str, &str),
        id: Option<u64>,
        says: &str,
    ) {
        self.note_box(to, (instruction, subject), id, (says, true));
    }

    fn note_box(
        self: &Arc<Self>,
        to: Focus,
        (instruction, subject): (&str, &str),
        id: Option<u64>,
        (note, working): (&str, bool),
    ) {
        let preview = Preview {
            instruction: instruction.into(),
            parts: vec![],
            note: Some(note.into()),
            working,
            subject: subject.into(),
        };
        if !self.fix_box(to, ("", ""), id, preview) {
            self.tray.flash("Not fixed: see blitznir.log");
        }
    }

    /// The box by the text in `to` (its selection's or field's bounds, else
    /// the mouse); `id`: the fix it confirms. False: no place for it.
    fn fix_box(
        self: &Arc<Self>,
        to: Focus,
        texts: (&str, &str),
        id: Option<u64>,
        p: Preview,
    ) -> bool {
        let bounds = self.platform.selection_bounds(&to);
        let before = std::mem::replace(&mut lock(&self.view).bounds, bounds);
        // a box without the Replace/Suggest switch, drawn by ui/fix.rs
        let shown = self.offer_box(to, texts, BoxKind::Later, Some((id, p)));
        lock(&self.view).bounds = before; // where the panel's next job aims
        shown
    }

    /// Confirm, said or pressed: the preview's edit typed in place of what
    /// Blitznir typed. Whether a fix took it.
    pub fn confirm_fix(self: &Arc<Self>) -> bool {
        let Some((id, shown)) = lock(&self.fixing).as_ref().map(|f| (f.id, f.shown)) else {
            log::info!("fix: confirm, but no fix is asked");
            return false;
        };
        if !shown {
            log::info!("fix: confirm before the preview: ignored");
            return true; // the model is still at it: too early, never applied later
        }
        let Some((typed, edited, to)) = self.take_fix(Some(id)) else {
            log::info!("fix: confirm, but its box is gone");
            self.drop_fix(Some(id)); // its box went: nothing to confirm
            return false;
        };
        // a new fix asked meanwhile is not this box's
        let Some(fixing) = lock(&self.fixing).take_if(|f| f.id == id) else {
            log::info!("fix: confirm, but another fix replaced it");
            return false;
        };
        log::info!("fix: confirmed, applying");
        let me = self.clone();
        if let Err(e) = spawn("fix-apply", move || {
            me.apply_fix(fixing, (&typed, &edited), to)
        }) {
            log::error!("fix: {e}");
        }
        true
    }

    fn apply_fix(self: &Arc<Self>, f: Fixing, (typed, edited): (&str, &str), to: Focus) {
        let front = self.platform.focused_app(); // none: our box, clicked
        let field = self.platform.text_before_caret(&to);
        if front.0.is_some() && front != to
            || field.is_none_or(|t| blitznir_core::wake::shows(&t, typed).is_err())
        {
            return self.fix_note(
                to,
                "",
                "Not fixed: the text before the caret changed since.",
            );
        }
        let (n, add) = diff::keys(typed, edited);
        let put = self.platform.backspace_into(&to, n).and_then(|back| {
            if back && !add.is_empty() {
                self.platform.type_text(add)?;
            }
            Ok(back)
        });
        match put {
            Ok(true) => {
                log::info!("fix: {n} back, {} typed", add.chars().count());
                (f.done)(edited.to_string());
            }
            Ok(false) => self.tray.flash("Not fixed: the app did not come back"),
            Err(e) => {
                log::error!("fix: {e}");
                self.tray.flash("Fix failed: see blitznir.log");
            }
        }
    }

    /// The instruction typed over in the box: the same text asked again.
    pub fn refix(self: &Arc<Self>, instruction: String) {
        let Some(f) = lock(&self.fixing).take() else {
            return;
        };
        f.cancel.cancel();
        log::info!(
            "fix: asked again, instruction {} chars",
            instruction.chars().count()
        );
        let ask = Ask {
            to: f.to,
            typed: Ok(f.typed),
            instruction,
            done: f.done,
        };
        self.ask_fix(ask, true);
    }

    /// A fix's preview is up, waiting for its answer.
    pub fn fix_waiting(&self) -> bool {
        lock(&self.fixing).as_ref().is_some_and(|f| f.shown)
    }

    /// "cancel" said: the fix asked or shown goes, nothing changed.
    fn cancel_fix(&self) -> bool {
        let Some(f) = lock(&self.fixing).take() else {
            // none asked yet: a box listening for one, or saying why not
            return self.take_fix(None).is_some();
        };
        self.take_fix(Some(f.id)); // its box, if up
        log::info!("fix cancelled");
        f.cancel.cancel();
        true
    }

    /// What was said after the fix phrase so far (the box's field shows it
    /// while it listens).
    pub fn fix_said(&self) -> String {
        lock(&self.fix_said).clone()
    }

    /// Fix `id` (None: any) dropped unapplied: its model stops.
    pub(super) fn drop_fix(&self, id: Option<u64>) {
        let mut fixing = lock(&self.fixing);
        if let Some(f) = fixing.take_if(|f| id.is_none_or(|id| f.id == id)) {
            f.cancel.cancel();
        }
    }
}
