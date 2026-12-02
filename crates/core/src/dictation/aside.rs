//! A dictation's fix (edit) phrase: the final pass stops the text before
//! it, and what follows is its instruction, set aside for hands-free.

use super::Session;

impl Session<'_> {
    /// `text` up to a fix phrase said in it, what follows it set aside in
    /// `Opts::aside` (all of it for an edit's instruction); else `text`.
    pub(super) fn aside(&self, text: String) -> String {
        // the fix phrase and what follows: its instruction, never typed (the
        // screen's text may have lost it to keep_screen: then as heard)
        let instruction = self.opts.instruction.then(|| {
            // the phrase that started it may lead it: off, as said again
            let said = crate::wake::split_fix(&text, &self.opts.fix).map(|(_, i)| i);
            (Some(String::new()), said.unwrap_or_else(|| text.clone()))
        });
        let split = instruction.or_else(|| {
            (!self.opts.fix.is_empty())
                .then(|| {
                    let fix = |t: &str| crate::wake::split_fix(t, &self.opts.fix);
                    fix(&text)
                        .map(|(kept, i)| (Some(kept), i))
                        .or_else(|| fix(&self.heard).map(|(_, i)| (None, i)))
                })
                .flatten()
        });
        match split {
            Some((kept, instruction)) => {
                // "…, blitz send" ended the instruction: a command, not its
                // words; hands-free learns which (its late echo is no new one)
                let instruction =
                    match crate::wake::leftover_command(&instruction, &self.opts.commands) {
                        Some((kept, command)) => {
                            *crate::lock(&self.opts.left) = Some(command);
                            kept
                        }
                        None => instruction,
                    };
                log::info!(
                    "final pass: a fix phrase, its instruction {} chars",
                    instruction.len()
                );
                *crate::lock(&self.opts.aside) = Some(instruction);
                // found only as heard: the text up to it as heard, not the screen's
                kept.unwrap_or_else(|| {
                    let heard = self.opts.vocab.apply(&self.heard).into_owned();
                    self.before_fix(&heard).unwrap_or(text)
                })
            }
            None => text,
        }
    }

    /// `text` up to a fix phrase said in it; None: none said.
    pub(super) fn before_fix(&self, text: &str) -> Option<String> {
        if self.opts.instruction {
            return Some(String::new()); // all of it the instruction
        }
        if self.opts.fix.is_empty() {
            return None;
        }
        crate::wake::split_fix(text, &self.opts.fix).map(|(kept, _)| kept)
    }
}
