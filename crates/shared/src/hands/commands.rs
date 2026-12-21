//! What hands-free does on a command: Return, the last sentence taken
//! back, the edit phrase's rewrite or the agent's chat opened, the agent
//! stopped, and spotting one said at a
//! dictation's end.

use super::Driver;
use blitznir_core::wake::{Act, Kind, is_command};
use std::{
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

/// What hands-free asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    /// The agent phrase: its chat opened, in front, before the dictation
    /// into it starts (returns once it is; false: it is not, none starts).
    Agent,
    /// The edit phrase: all of the app in front selected and the panel's
    /// rewrite open on it, in front, before the dictation of its instruction
    /// starts (as `Agent`).
    Edit,
    /// The stop phrase with no dictation running: a running agent stops.
    Stop,
    /// The send phrase pressed Return: the dictation went out, its rewrite
    /// box has nothing left to offer.
    Sent,
    /// The send phrase with our own window in front: the panel's Return in
    /// its composer runs (whether it did; false: Return is pressed as ever).
    Submit,
    /// The close phrase: Blitznir's panel and boxes hide.
    Close,
    /// `[wake] goto`: the place these words name comes to the front.
    Goto(String),
    /// The help phrase: the note lists what can be said.
    Help,
    /// "Close" said alone: the note goes, if it shows (nothing else does).
    CloseNote,
    /// What the ear heard and nothing came of, or (while the debug log saves
    /// clips) kept: for the command log, so a miss shows whether the words
    /// came through at all.
    Heard(String),
}

/// A command said at a dictation's end, done once it is typed.
#[derive(Clone, Copy)]
pub(super) enum After {
    Scratch,
    Send,
    Fix,
    Close,
}

/// A command's words reach the live text this long after its pause at most.
const ALONE: Duration = Duration::from_secs(3);
/// Closes the edit box while its instruction is said ("cancel" alone may be
/// a word of it: "remove the cancel").
const BOX_CANCEL: &str = "blitz cancel";
/// No word for this long ends a command's sentence without an utterance's
/// end: past a breath between sentences, well short of `[wake] quiet_s`.
const QUIET: Duration = Duration::from_millis(1500);
/// How long the field may take to show a dictation's last Backspaces.
const SETTLE_STEP: Duration = Duration::from_millis(50);
const SETTLE_TRIES: usize = 10;
/// The stop phrase's utterance follows the dictation it ended by this much at most.
const STOPPED: Duration = Duration::from_secs(3);

impl Driver {
    /// Whether ours ends in the stop phrase, or in a command said on its own
    /// (an utterance between pauses just ended): then what it is, and what
    /// the final pass takes off.
    pub(super) fn said_at_end(&mut self, now: Instant) -> bool {
        let Some((w, _)) = &self.on else {
            return false;
        };
        let live = self.dictator.live_text();
        // said into the edit box: "blitz cancel" or the stop phrase closes it
        let closes = self.fixing.in_box()
            && [BOX_CANCEL, w.stop.as_str(), w.close.as_str()]
                .iter()
                .any(|p| !p.trim().is_empty() && blitznir_core::wake::said_last(&live, p));
        if closes {
            self.fixing.cancel = true;
            return true;
        }
        if !w.stop.trim().is_empty() && blitznir_core::wake::said_last(&live, &w.stop) {
            return true;
        }
        // said on its own: an utterance ended, or, where noise keeps the
        // speech detector from closing it, no word followed for a while
        let quiet = (self.dictator.words_at()).is_some_and(|t| t.elapsed() >= QUIET);
        if !quiet && !self.alone.is_some_and(|t| now.duration_since(t) < ALONE) {
            return false;
        }
        // not the edit phrase: the dictation goes on, its words the
        // instruction, live in the box
        // in the edit box the scratch phrase clears the instruction said so
        // far (fix.rs), and the dictation of it goes on
        let commands = match self.fixing.in_box() {
            true => vec![(&w.send, After::Send)],
            false => vec![
                (&w.scratch, After::Scratch),
                (&w.send, After::Send),
                (&w.close, After::Close),
            ],
        };
        use blitznir_core::wake::{command_tail, command_tail_loose, command_tail_quiet};
        let find = match (quiet, self.fixing.in_box()) {
            (true, true) => command_tail_loose,
            (true, false) => command_tail_quiet,
            (false, _) => command_tail,
        };
        // the scratch phrase once quiet: by ear, or heard doubled, as the
        // owner says it again when nothing happens ("Blitz delet delete.",
        // "blitzdelete delete." stayed typed); it only takes text back
        let find = |setting: &str, then: &After| match (quiet, then) {
            (true, After::Scratch) => command_tail_loose(&live, setting),
            _ => find(&live, setting),
        };
        let Some((tail, setting, then)) = commands
            .into_iter()
            .find_map(|(setting, then)| find(setting, &then).map(|t| (t, setting, then)))
        else {
            return false;
        };
        log::info!("wake: command at the dictation's end: {tail:?}");
        self.cut = Some((format!("{tail}, {setting}"), then));
        self.alone = None;
        if self.fixing.in_box() && matches!(then, After::Send) {
            self.show_ending();
        }
        true
    }

    /// The edit phrase said on its own, on a field that hides its text:
    /// the panel's rewrite opens on all of it and a dictation of its
    /// instruction starts, as the wake phrase's would (`feed` has the
    /// phrase, taken off as heard); the agent phrase opens its chat and
    /// starts a dictation into it the same way; the stop phrase stops the
    /// agent. None: none was said.
    pub(super) fn agent(
        &mut self,
        text: &str,
        whole: bool,
        feed: &mut Option<Receiver<Vec<f32>>>,
        now: Instant,
    ) -> Option<Option<Act>> {
        let w = &self.on.as_ref()?.0;
        // said on its own, no dictation to start: Blitznir away, or the app
        // before in front (fast: an agent took seconds to think it through)
        if whole && is_command(text, &w.switch) {
            log::info!("wake: switch phrase in {text:?}");
            if let Err(e) = self.platform.switch_app() {
                log::warn!("wake: switch: {e}");
            }
            return Some(None);
        }
        if whole && is_command(text, &w.help) {
            log::info!("wake: help phrase in {text:?}");
            (self.order)(Order::Help);
            return Some(None);
        }
        if whole && is_command(text, &w.close) {
            log::info!("wake: close phrase in {text:?}");
            (self.order)(Order::Close);
            return Some(None);
        }
        if whole && is_command(text, "close") {
            log::info!("wake: \"close\" alone in {text:?}: the note goes");
            (self.order)(Order::CloseNote);
            return Some(None);
        }
        let opens = [(Order::Agent, &w.agent), (Order::Edit, &w.edit)];
        let opens = (opens.into_iter())
            .find(|(_, p)| !p.trim().is_empty() && is_command(text, p))
            .map(|(o, _)| o);
        if !whole || !(opens.is_some() || is_command(text, &w.stop)) {
            return None;
        }
        let Some(order) = opens else {
            if !self.just_stopped(now) {
                log::info!("wake: stop phrase in {text:?}, no dictation: the agent stops");
                (self.order)(Order::Stop);
            }
            return Some(None);
        };
        log::info!("wake: {order:?} phrase in {text:?}");
        if !(self.order)(order) {
            log::info!("wake: its window is not in front: no dictation");
            return Some(None);
        }
        self.feed = feed.take();
        // as the wake phrase's: its words' letters, taken off the dictation
        self.heard = blitznir_core::wake::heard_whole(text);
        Some(self.listener.hit(Kind::Wake, now))
    }

    /// The spotter's stop phrase with no dictation running: a running agent
    /// stops (its utterance may say so too: twice is once). Not checked by the speech
    /// model: its clip of a clear "Blitz stop." read "Let's stop.", and a
    /// stop heard wrongly costs at most an agent's turn.
    pub(super) fn stop_agent(&self) -> Option<Act> {
        if self.just_stopped(Instant::now()) {
            return None;
        }
        log::info!("wake: stop phrase, no dictation: an agent stops");
        (self.order)(Order::Stop);
        None
    }

    /// The press that ends a dictation; `said`: the stop phrase ended it.
    pub(super) fn press_stop(&mut self, said: bool, now: Instant) {
        self.stopped = said.then_some(now);
        self.dictator.press(true);
    }

    /// The stop phrase that just ended a dictation, heard once more.
    fn just_stopped(&self, now: Instant) -> bool {
        self.stopped
            .is_some_and(|t| now.duration_since(t) < STOPPED)
    }

    pub(super) fn idle(&self) -> bool {
        self.dictator.phase() == blitznir_core::dictation::Phase::Idle
    }

    /// The take-back phrase: the last sentence before the caret comes off.
    pub(super) fn scratch_back(&mut self, armed: bool) {
        let to = self.platform.focused_app();
        // the field's own text, typed or dictated (none while text is selected
        // in it); else, right after a dictation of ours (Linux; a field that
        // will not say), what it typed
        let field = self.settled_field(&to, armed);
        // a Backspace would take a selection, then more; asked only of a field
        // that did not answer: the window's (an Electron page's, an editor's
        // elsewhere in it) refused every take-back in a chat field
        if field.is_none() && self.platform.selected_text(&to).is_some() {
            return log::info!("wake: scratch phrase heard, but text is selected");
        }
        let ours = (self.last.as_ref())
            .filter(|(app, _)| armed && *app == to)
            .map(|(_, t)| t.clone());
        let Some(text) = field.or(ours) else {
            return log::info!("wake: scratch phrase heard, but no text before the caret");
        };
        let Some(kept) = blitznir_core::wake::drop_last_sentence(&text) else {
            return log::info!("wake: scratch phrase heard, but the sentence is too long");
        };
        self.last = Some((to, text));
        if self.take_back(kept) {
            (self.flash)("Scratched");
        }
    }

    /// The field's text before the caret, once it ends as the dictation
    /// that just ended left it: read at once, the final pass's Backspaces
    /// had not landed in VS Code yet ("…last part. Blitz delete" read, so
    /// only "Blitz delete" came off, 7 characters of a 180 sentence).
    fn settled_field(&self, to: &blitznir_core::platform::Focus, armed: bool) -> Option<String> {
        let ours = (self.last.as_ref())
            .filter(|(app, t)| armed && app == to && !t.trim().is_empty())
            .map(|(_, t)| t.trim_end().to_string());
        let mut field = self.field_of(to);
        for _ in 0..SETTLE_TRIES {
            let settled = match (&field, &ours) {
                (Some(f), Some(o)) => f.trim_end().ends_with(o.as_str()),
                _ => true,
            };
            if settled {
                break;
            }
            std::thread::sleep(SETTLE_STEP);
            field = self.field_of(to);
        }
        field
    }

    /// The last dictation's text down to `kept`, backspaced in its app if
    /// that is still in front; whether it was.
    fn take_back(&mut self, kept: String) -> bool {
        let Some((to, text)) = self.last.as_mut() else {
            return false;
        };
        if to.0.is_some() && self.platform.focused_app() != *to {
            log::info!("wake: a command heard, but another app is in front");
            return false;
        }
        // our own composer is set, not typed into: see Panel::own_field
        if to.0.is_none()
            && let Some(own) = &self.fixing.own
            && own(Some((text.clone(), kept.clone()))).is_some()
        {
            log::info!(
                "wake: took back {} characters of our own field",
                text.len() - kept.len()
            );
            *text = kept;
            return true;
        }
        // as the eye counts: by code point an emoji took two Backspaces
        let n = blitznir_core::textproc::backspaces(&text[kept.len()..]);
        if n == 0 {
            log::info!("wake: nothing of ours left to take back");
            return false;
        }
        match self.platform.backspace_into(to, n) {
            Ok(true) => {
                log::info!("wake: took back {n} characters");
                *text = kept;
                true
            }
            Ok(false) => {
                log::warn!("wake: the app did not come back; nothing taken back");
                false
            }
            Err(e) => {
                log::error!("wake: take back: {e}");
                false
            }
        }
    }

    /// The send phrase in `text` with no dictation of ours before it: Return
    /// wherever the keys are, its first word spelt as `send`'s, not only
    /// sounding so ("Plätze sind." passed for "blitz send").
    pub(super) fn send_here(&self, text: &str, send: &str) -> Option<Act> {
        let first = text.split_whitespace().next().unwrap_or_default();
        let heads =
            blitznir_core::wake::alternatives(send).filter_map(|p| p.split_whitespace().next());
        match heads
            .into_iter()
            .any(|h| blitznir_core::wake::spelt(first, h))
        {
            true => self.send(self.platform.focused_app()),
            false => log::info!("wake: {text:?} sounds like the send phrase; nothing sent"),
        }
        None
    }

    /// Return in `to`, the app the dictation went to, if it is still in
    /// front (Linux names no app: wherever the focus is).
    pub(super) fn send(&self, to: blitznir_core::platform::Focus) {
        if to.0.is_some() && self.platform.focused_app() != to {
            log::info!("wake: send phrase heard, but another app is in front: not sent");
            return;
        }
        // our own composer takes the final pass's Backspaces late: a Return
        // before them sent the uncut text and left the cut one behind
        if to.0.is_none() {
            let _ = self.settled_field(&to, true);
            // our panel in front: its Return runs there, no key posted
            if (self.order)(Order::Submit) {
                log::info!("wake: sent in our panel");
                (self.order)(Order::Sent);
                return (self.flash)("Sent");
            }
        }
        match self.platform.send(&to) {
            Ok(true) => {
                log::info!("wake: sent");
                (self.order)(Order::Sent);
                (self.flash)("Sent");
            }
            Ok(false) => log::warn!("wake: the app did not come back; not sent"),
            Err(e) => log::error!("wake: send: {e}"),
        }
    }
}
