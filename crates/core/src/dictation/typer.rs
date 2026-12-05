//! Keeping the focused field in sync with a dictation's text: what is typed,
//! and the live corrections allowed.

use super::Opts;
use crate::{
    Result,
    platform::Platform,
    textproc::{divergence, typing_diff},
};
use std::time::Instant;

/// Live corrections are at most this many characters of backspace.
const MAX_CORRECTION: usize = 30;

/// Keeps the focused field in sync with the evolving text.
#[derive(Default)]
pub(super) struct Typer {
    pub(super) typed: String,
    last: Option<Instant>,
    /// Typed once before the first text, never counted in `typed`: a space
    /// when the field ends in a word ("und" + "Es ist" came out "undEs"),
    /// so no correction, final pass or revert ever takes it back.
    lead: &'static str,
}

impl Typer {
    /// A typer for a field whose text before the caret is `before`.
    pub(super) fn after(before: Option<&str>) -> Self {
        let joins = |c: char| c.is_alphanumeric() || ".,;:!?)]}\"'”»…%".contains(c);
        let lead = match before.and_then(|b| b.chars().last()) {
            Some(c) if joins(c) => " ",
            _ => "",
        };
        Typer {
            lead,
            ..Typer::default()
        }
    }

    pub(super) fn update(&mut self, p: &dyn Platform, target: &str) -> Result<()> {
        if target == self.typed {
            return Ok(());
        }
        if self.typed.is_empty() && !target.is_empty() && !self.lead.is_empty() {
            p.type_text(std::mem::take(&mut self.lead))?;
        }
        let (back, text) = typing_diff(&self.typed, target);
        if back > 0 {
            // what left the screen: a word lost at a segment's cut shows here
            let n = self.typed.chars().count();
            let gone: String = self.typed.chars().skip(n.saturating_sub(back)).collect();
            log::debug!(target: crate::SAID, "typed: took back {gone:?}, typed {text:?}");
        }
        p.wait_modifiers_released();
        p.backspace(back)?;
        // the shared prefix is what the screen holds, should typing fail now
        self.typed = target[..target.len() - text.len()].to_string();
        p.type_text(text)?;
        self.typed = target.to_string();
        Ok(())
    }

    /// Live mode, a fix phrase said: the text up to it, `kept`, shrinking
    /// the screen's text if need be (what was typed from the phrase on).
    pub(super) fn cut(&mut self, p: &dyn Platform, kept: &str) -> Result<bool> {
        self.update(p, kept)?;
        self.last = Some(Instant::now());
        Ok(true)
    }

    /// Live mode: type `target` unless that shrinks the text or is a big
    /// correction — allowed only once nothing reached the screen for a while.
    /// True if it was typed.
    pub(super) fn offer(
        &mut self,
        p: &dyn Platform,
        target: &str,
        now: Instant,
        o: &Opts,
    ) -> Result<bool> {
        let since = self.last.map(|t| now.saturating_duration_since(t));
        if since.is_some_and(|s| s < o.type_every) {
            return Ok(false);
        }
        let stale = since.is_none_or(|s| s > o.stale_after);
        let grows = target.chars().count() >= self.typed.chars().count();
        let small =
            target.starts_with(&self.typed) || divergence(target, &self.typed) <= MAX_CORRECTION;
        let typed = grows && (small || stale);
        if typed {
            self.update(p, target)?;
            self.last = Some(now);
        }
        Ok(typed)
    }
}
