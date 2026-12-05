//! A dictation's end: the final pass's text, the phrases taken off it, kept
//! in the history before it is typed.

use super::Session;

impl Session<'_> {
    /// `text` without a missed try of `command` at its end: the model's cut,
    /// else, when `rule` (a command surely ended it), the rule's.
    fn tidy(&self, text: &str, command: &str, rule: bool) -> String {
        let by_model = self.opts.tidy.as_ref().and_then(|t| (t.0)(text, command));
        by_model.unwrap_or_else(|| match rule {
            true => crate::wake::drop_tries(text, command),
            false => text.to_string(),
        })
    }

    /// The end of a dictation no command cut: tries of any command, by the
    /// model alone, and only with a "blitz"-like word near the end ("…nicht
    /// klar, blitz stopp стоп stop" ended by its pause). The rule alone
    /// would cut talk: "The blitz stopped London".
    fn tidy_unsure(&self, text: String, stop: Option<&str>) -> String {
        let all = match stop {
            Some(stop) => stop.to_string(),
            None => self.opts.commands.join(", "),
        };
        let cut = || crate::wake::drop_tries(&text, &all) != text.trim_end();
        match !all.is_empty() && cut() {
            true => self.tidy(&text, &all, false),
            false => text,
        }
    }

    /// `stop`, said to end it, off `text`; when the final pass wrote a
    /// phrase that starts with the wake phrase's word ("blitz") otherwise,
    /// from that word on.
    fn strip(&self, text: &str, stop: &str, command: bool) -> String {
        let cut = crate::wake::strip_tail(text, stop);
        // the configured phrase's word, not the transcript's extra ("hey please")
        let phrase = crate::wake::alternatives(&self.opts.head)
            .next()
            .unwrap_or_default();
        let word = phrase.split_whitespace().last().unwrap_or_default();
        let ours = |p: &str| {
            p.split_whitespace()
                .next()
                .is_some_and(|h| h.eq_ignore_ascii_case(word))
        };
        // a command only: the spotter's stop in "the Blitz stopped London" is talk
        match command
            && cut == text
            && !word.is_empty()
            && crate::wake::alternatives(stop).any(ours)
        {
            true => crate::wake::strip_from(text, word),
            false => cut,
        }
    }

    pub(super) fn finish(&mut self, heard: String) -> String {
        let heard = self.unhead(&heard);
        log::debug!(target: crate::SAID, "final pass: heard {heard:?}, on screen {:?}", self.typer.typed);
        // The final pass corrects content; it never takes words away. If the
        // last decode (often mostly trailing silence) came back shorter than
        // what is on screen, the typed words stay, and the history gets them.
        // Both as heard: a replacement that joins words is no loss. An
        // instruction typed nothing: the final decode, the live text if longer.
        let on_screen = self.heard.trim_end();
        let shorter = heard.split_whitespace().count() < on_screen.split_whitespace().count();
        let text = match (self.opts.instruction, shorter) {
            (true, true) => self.opts.vocab.apply(on_screen).into_owned(),
            (false, _) if !on_screen.is_empty() && (on_screen.starts_with(&heard) || shorter) => {
                self.typer.typed.trim_end().to_string()
            }
            _ => self.opts.vocab.apply(&heard).into_owned(),
        };
        // a stop phrase said to end it was typed with it: the final pass takes it back
        let (stop, command) = crate::lock(&self.opts.stop).clone();
        let whole = text.trim_end().len();
        // and a missed try of it before ("…, blitz ascend send ascend. Blitz
        // send."): checked once, at the end, for the last command cut off
        let mut ended_by = (command && !stop.is_empty()).then(|| stop.clone());
        let text = match stop.is_empty() {
            true => text,
            false => self.strip(&text, &stop, command),
        };
        let tail = &self.opts.tail;
        let text = match !tail.is_empty() && crate::wake::said_last(&text, tail) {
            true => crate::wake::strip_tail(&text, tail),
            false => text,
        };
        let text = self.aside(text);
        let aside = crate::lock(&self.opts.aside).clone();
        log::debug!(target: crate::SAID, "final pass: text {text:?}, instruction {aside:?}");
        let text = match crate::wake::leftover_command(&text, &self.opts.commands) {
            Some((kept, command)) => {
                log::info!("final pass: a command left at the end came off: {command:?}");
                ended_by = Some(command.clone());
                *crate::lock(&self.opts.left) = Some(command);
                kept
            }
            None => text,
        };
        let text = match ended_by {
            Some(command) => self.tidy(&text, &command, true),
            // the spotter's stop ("…take? Blitz stop blitzstopp"), or a pause
            None => self.tidy_unsure(text, (!stop.is_empty()).then_some(stop.as_str())),
        };
        // a cut at the end: its try's first word may stay behind, alone
        let text = match text.trim_end().len() < whole {
            true => crate::textproc::without_stray_word(&text).to_string(),
            false => text,
        };
        let text = match self.opts.end_period {
            true => text,
            false => crate::textproc::without_end_period(&text).to_string(),
        };
        log::debug!(target: crate::SAID, "final pass: final text {text:?}");
        self.keep(&text);
        if self.opts.auto_copy
            && !text.is_empty()
            && let Err(e) = self.platform.set_clipboard(&text)
        {
            log::warn!("auto copy failed: {e}");
        }
        if self.opts.hold {
            return text; // the rewrite types it
        }
        // counts only, never the text: whether a cut reached the screen
        let (back, add) = crate::textproc::typing_diff(&self.typer.typed, &text);
        log::info!(
            "final pass: {} chars on screen, {} final: {back} back, {} typed",
            self.typer.typed.chars().count(),
            text.chars().count(),
            add.chars().count()
        );
        // kept from the screen, only its trailing space goes: the screen then
        // holds exactly `text`, as many characters as a rewrite takes back
        if let Err(e) = self.typer.update(self.platform, &text) {
            log::error!("typing failed: {e}; the text is in the history");
        }
        text
    }

    /// History first; recording.txt is cleared only once the text is safe there.
    pub(super) fn keep(&self, text: &str) {
        let mode = if self.opts.live { "live" } else { "batch" };
        match self.store.add_history(text, mode) {
            Ok(()) => self.recording(""),
            Err(e) => log::error!("cannot save the history: {e}; recording.txt keeps the text"),
        }
    }

    pub(super) fn recording(&self, text: &str) {
        if let Err(e) = self.store.write_recording(text) {
            log::warn!("cannot write recording.txt: {e}");
        }
    }
}
