//! The activity strip above the composer: the last message and what shows
//! there.

use super::Ui;
use std::time::{Duration, Instant};

/// A confirmation above the composer (Copied, Deleted …) stands this long;
/// an error stands until the next message or its x.
pub const NOTE_FOR: Duration = Duration::from_secs(2);

/// The last message and when it was said: a confirmation, or an error.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    pub text: String,
    pub at: Option<Instant>,
    pub error: bool,
}

impl Note {
    /// A confirmation: gone after [`NOTE_FOR`].
    pub fn set(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.at = Some(Instant::now());
        self.error = false;
    }

    /// An error: stands until the next message or a clear.
    pub fn fail(&mut self, text: impl Into<String>) {
        self.set(text);
        self.error = true;
    }

    pub fn clear(&mut self) {
        *self = Note::default();
    }

    /// An error, or a confirmation said less than [`NOTE_FOR`] before `now`.
    pub fn fresh(&self, now: Instant) -> bool {
        !self.text.is_empty()
            && (self.error || self.at.is_some_and(|at| now.duration_since(at) < NOTE_FOR))
    }

    /// How long a fresh confirmation still stands; None for an error.
    pub fn stale_in(&self, now: Instant) -> Option<Duration> {
        let at = self.at.filter(|_| !self.error && self.fresh(now))?;
        Some(NOTE_FOR.saturating_sub(now - at))
    }
}

/// How the activity strip says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// A job running, a confirmation: small grey text.
    Quiet,
    /// The picked model may not take the attached images.
    Warn,
    /// Critical text with an x that dismisses it.
    Error,
}

/// The line above the composer; none, and it takes no room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strip {
    pub text: String,
    pub tone: Tone,
}

/// The picked model has the eye.
fn sees(ui: &Ui) -> bool {
    let (endpoint, model) = &ui.picked;
    ui.models
        .iter()
        .any(|r| r.vision && &r.endpoint == endpoint && &r.model == model)
}

/// The activity strip, the first that holds: an error, a fresh confirmation,
/// the running job, the selection still being copied, or the warning that
/// the picked model may not take the attached images; else nothing.
pub fn strip_for(ui: &Ui, now: Instant) -> Option<Strip> {
    let say = |text: &str, tone| {
        Some(Strip {
            text: text.into(),
            tone,
        })
    };
    let note = &ui.status;
    if note.error && note.fresh(now) {
        return say(&note.text, Tone::Error);
    }
    if note.fresh(now) {
        return say(&note.text, Tone::Quiet);
    }
    if ui.busy.is_some() {
        return say(&ui.doing, Tone::Quiet);
    }
    if ui.selection.is_none() && ui.shown && !ui.settings {
        return say("Copying the selection…", Tone::Quiet);
    }
    if !ui.images.is_empty() && !ui.settings && !sees(ui) {
        return say("The picked model may not accept images", Tone::Warn);
    }
    None
}
