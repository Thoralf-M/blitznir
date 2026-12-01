//! `[wake]`, hands-free: the ear (shared's wake.rs) feeds core's
//! [`Listener`]; what it decides goes to the dictator and the platform. The
//! dictator's notes say when a dictation starts and ends. One thread, so
//! the listener's state needs no lock. The tray app and `blitznir listen`
//! both run it.

mod commands;
mod ear;
mod fix;

use crate::{
    audio::Source,
    session::{Dictator, Note},
    wake::{self, Ear, Heard},
};
use blitznir_core::{
    SAID,
    config::{Config, Paths, Wake},
    dictation::Phase,
    platform::Platform,
    wake::{Act, Kind, Listener},
};
use commands::After;
pub use commands::Order;
pub use fix::{Ask, Fix};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Sender},
    },
    thread,
    time::Instant,
};

enum Msg {
    Heard(Heard),
    /// A dictation started (by the wake phrase or a hotkey).
    Started,
    /// It ended; `typed`: `text` went onto the screen.
    Ended {
        typed: bool,
        text: String,
    },
    /// No dictation runs (one that never started ends without a text).
    Idle,
    Config(Box<Config>),
    /// Work for this thread from another: a fix's instruction heard, or done.
    Run(Box<dyn FnOnce(&mut Driver) + Send>),
}

pub struct Hands {
    tx: Sender<Msg>,
}

impl Hands {
    /// Listening at once if `[wake] enabled`; the model is downloaded first
    /// (17 MB, once).
    pub fn start(
        paths: &Paths,
        cfg: &Config,
        platform: Arc<dyn Platform>,
        dictator: Arc<Dictator>,
        (source, debug): (Source, crate::logging::DebugLog),
        flash: impl Fn(&'static str) + Send + 'static,
        order: impl Fn(Order) -> bool + Send + 'static,
    ) -> std::io::Result<Arc<Hands>> {
        let (tx, rx) = mpsc::channel();
        let mut d = Driver {
            dir: wake::model_dir(paths),
            source,
            platform,
            dictator,
            flash: Box::new(flash),
            order: Box::new(order),
            tx: tx.clone(),
            ear: None,
            on: None,
            listener: Listener::new(&cfg.wake),
            ours: false,
            woke: false,
            feed: None,
            last: None,
            alone: None,
            heard: String::new(),
            cut: None,
            then: None,
            fixing: fix::Fixing::default(),
            debug,
        };
        // its first download must not hold up the caller (the app's start)
        let _ = tx.send(Msg::Config(Box::new(cfg.clone())));
        thread::Builder::new().name("hands".into()).spawn(move || {
            for msg in rx {
                d.on(msg);
            }
        })?;
        Ok(Arc::new(Hands { tx }))
    }

    /// The dictator's note: a dictation's start and end.
    pub fn note(&self, note: &Note) {
        let msg = match note {
            Note::Phase(Phase::Live | Phase::Batch) => Msg::Started,
            Note::Phase(Phase::Idle) => Msg::Idle,
            Note::Dictated(text, shown) => Msg::Ended {
                typed: *shown && !text.trim().is_empty(),
                text: text.clone(),
            },
            _ => return,
        };
        let _ = self.tx.send(msg);
    }

    /// config.toml was saved.
    pub fn configure(&self, cfg: &Config) {
        let _ = self.tx.send(Msg::Config(Box::new(cfg.clone())));
    }
}

struct Driver {
    dir: PathBuf,
    /// What the ear hears: the microphone (a WAV for `blitznir listen --wav`).
    source: Source,
    platform: Arc<dyn Platform>,
    dictator: Arc<Dictator>,
    /// A short message for the tray.
    flash: Box<dyn Fn(&'static str) + Send>,
    /// What the app does on the edit phrase, and on a send.
    order: Box<dyn Fn(Order) -> bool + Send>,
    tx: Sender<Msg>,
    ear: Option<Ear>,
    /// The `[wake]` and `[dictation] silence_rms` the ear listens with; None: off.
    on: Option<(Wake, f32)>,
    listener: Listener,
    /// The next dictation to start is the wake phrase's.
    ours: bool,
    /// The one running is: a send phrase may follow it.
    woke: bool,
    /// The frames from the wake phrase just heard, for the dictation it starts.
    feed: Option<mpsc::Receiver<Vec<f32>>>,
    /// The last hands-free dictation's app and text, for "scratch that"
    /// after it ended.
    last: Option<(blitznir_core::platform::Focus, String)>,
    /// When an utterance between pauses last ended in a dictation of ours:
    /// the live text may end in a command now.
    alone: Option<Instant>,
    /// The wake phrase as the transcript that just caught it wrote it.
    heard: String,
    /// A command said at the dictation's end: what the final pass takes off,
    /// and what to do then (moved to `then` once that end is pressed).
    cut: Option<(String, After)>,
    /// What to do once it ended: the command said at its end.
    then: Option<After>,
    /// `[wake] fix`: the app's side, what was typed, an instruction heard.
    fixing: fix::Fixing,
    /// Saves what the ear heard while the debug log runs.
    debug: crate::logging::DebugLog,
}

impl Driver {
    fn on(&mut self, msg: Msg) {
        let now = Instant::now();
        let act = match msg {
            Msg::Heard(Heard::Hit(kind @ Kind::Wake, clip, _)) if !self.confirmed(kind, &clip) => {
                let wav = self.debug.clip("rejected", &clip);
                log::debug!(target: SAID, "spotter: {kind:?} not confirmed ({wav:?})");
                None
            }
            Msg::Heard(Heard::Hit(kind, clip, feed)) => {
                let wav = self.debug.clip("hit", &clip);
                log::debug!(target: SAID, "spotter: {kind:?} ({wav:?})");
                self.feed = feed;
                self.heard.clear(); // its feed starts 0.8 s before the hit, not at the phrase
                self.listener.hit(kind, now)
            }
            Msg::Heard(Heard::Utterance(c, feed, whole)) => self.utterance(&c, feed, whole, now),
            Msg::Heard(Heard::Block(loud)) => self.block(loud, now),
            Msg::Started => self.started(now),
            Msg::Ended { typed, text } => {
                self.ended(typed, text, now);
                None
            }
            Msg::Idle => {
                self.listener.idle();
                None
            }
            Msg::Config(cfg) => {
                self.configure(&cfg);
                None
            }
            Msg::Run(f) => {
                f(self);
                None
            }
        };
        match act {
            Some(Act::Start) if self.fix_more_from_wake() => {}
            Some(Act::Start) => {
                // set first: the dictator's note of the start comes through this thread
                self.ours = true;
                let heard = std::mem::take(&mut self.heard);
                let started =
                    (self.feed.take()).is_some_and(|f| self.dictator.start_if_idle(f, &heard));
                self.ours = started;
                if started {
                    log::info!("wake: dictation started by the wake phrase");
                }
            }
            Some(Act::Stop { said })
                if matches!(self.dictator.phase(), Phase::Live | Phase::Batch) =>
            {
                if let (true, Some((w, _))) = (said, &self.on) {
                    // a command's cut and deed go together, or neither
                    let cut = self.cut.take();
                    self.then = cut.as_ref().map(|c| c.1);
                    self.dictator
                        .stopped_by(cut.as_ref().map_or(&w.stop, |c| &c.0), cut.is_some());
                }
                log::info!(
                    "wake: dictation ended by the {}",
                    match (said, self.then) {
                        (true, Some(_)) => "command said at its end",
                        (true, None) => "stop phrase",
                        (false, _) => "pause",
                    }
                );
                self.dictator.press(true);
            }
            Some(Act::Send(to)) => self.send(to),
            _ => {}
        }
        self.feed = None; // a wake phrase's frames nothing started with
    }

    /// A short utterance, or any while a send phrase could follow: the
    /// transcript has a phrase right where the spotter missed it (a
    /// speaker's clear "hey blitz" five times in a row).
    fn utterance(
        &mut self,
        clip: &[f32],
        mut feed: Option<mpsc::Receiver<Vec<f32>>>,
        whole: bool,
        now: Instant,
    ) -> Option<Act> {
        let w = self.on.as_ref()?.0.clone();
        let armed = self.listener.armed(now);
        if !armed && self.dictator.phase() != Phase::Idle {
            // dictating: the live text has it; a command ends ours
            self.alone = self.woke.then_some(now);
            return None;
        }
        // a long one, nothing armed: only its start is heard, and only an
        // edit phrase there ("blitz edit, translate it…") takes it further
        let edit_only = !armed && !whole && self.fixing.awaiting.is_none();
        if edit_only {
            let edits = w.fix_in_dictation();
            let head = &clip[..clip.len().min(crate::wake::CLIP * 3 / 2)];
            let head = (!edits.is_empty())
                .then(|| self.dictator.transcribe(head))
                .flatten();
            log::debug!(target: SAID, "long utterance, its start: {head:?}");
            let opens =
                head.is_some_and(|h| blitznir_core::wake::fix_instruction(&h, &edits).is_some());
            if !opens {
                return None;
            }
            log::info!("wake: a long utterance opens with the edit phrase");
        }
        let Some(text) = self.dictator.transcribe(clip) else {
            log::info!("wake: an utterance the speech model could not take");
            return None;
        };
        let wav = self.debug.clip("utterance", clip);
        log::debug!(target: SAID, "utterance (whole {whole}, armed {armed}): {text:?} ({wav:?})");
        use blitznir_core::wake::{command_like, is_command, said};
        if self.fix(&text, whole, &mut feed) {
            if std::mem::take(&mut self.fixing.dictate) {
                log::info!("wake: the edit phrase alone: its instruction dictated");
                self.start_instruction();
                return self.listener.hit(Kind::Wake, now);
            }
            return None;
        }
        if edit_only {
            return None;
        }
        // a command is all of it (`whole`): a longer one's clip is only its end
        let armed = armed && whole;
        // the take-back first, and any time: it removes the sentence before
        // the caret, dictated or not; a send only after a dictation of ours
        if whole && is_command(&text, &w.scratch) {
            log::info!("wake: scratch phrase in {text:?}");
            self.scratch_back(self.listener.armed(now));
            return None;
        }
        if let Some(act) = self.edit_phrase(&text, whole, &mut feed, now) {
            return act;
        }
        if whole && is_command(&text, &w.send) {
            log::info!("wake: send phrase in {text:?}");
            return match armed {
                // after a dictation of ours: into its app; else wherever the keys are
                true => self.listener.hit(Kind::Send, now),
                false => self.send_here(&text, &w.send),
            };
        }
        // "Blitz end.": a command misheard (or a send with nothing to send),
        // no wake phrase: a dictation of "End" helps no one
        let cmds = [w.scratch.as_str(), w.send.as_str()];
        if whole && command_like(&text, &cmds) && !command_like(&text, &[&w.wake]) {
            log::info!("wake: no command now in {text:?}");
            return None;
        }
        if said(&text, &w.wake) {
            log::info!("wake: wake phrase in {text:?}");
            self.feed = feed;
            // its clip goes to the dictation: the phrase comes off as written here
            self.heard = blitznir_core::wake::said_prefix(&text, &w.wake).unwrap_or_default();
            return self.listener.hit(Kind::Wake, now);
        }
        if armed {
            log::info!("wake: send armed, heard {text:?}: no phrase");
        }
        None
    }

    /// A dictation started (by the wake phrase or a hotkey).
    fn started(&mut self, now: Instant) -> Option<Act> {
        // nothing of the last one carries over
        (self.cut, self.then, self.alone) = (None, None, None);
        self.woke = std::mem::take(&mut self.ours);
        self.listener.started(self.woke, now);
        None
    }

    /// A dictation ended: a wake-started one that typed `text` arms the
    /// send phrase (and "scratch that" after it).
    fn ended(&mut self, typed: bool, text: String, now: Instant) {
        let arm = std::mem::take(&mut self.woke) && typed;
        let to = self.platform.focused_app();
        let asked = self.fixing.asked;
        let text = self.typed(typed, text, to);
        let fix_asked = self.fixing.asked != asked;
        self.last = arm.then_some((to, text));
        self.listener.ended(to, arm, now);
        // only the final pass caught it (the live text never had it): its
        // cut is made, so its deed too
        let left = self.dictator.take_left();
        let after = self.then.take().or_else(|| {
            let (w, _) = self.on.as_ref()?;
            let left = left?;
            log::info!("wake: command taken off at the end: {left:?}");
            match left {
                c if c == w.send => Some(After::Send),
                c if c == w.scratch => Some(After::Scratch),
                c if c == w.fix || c == w.edit => Some(After::Fix),
                _ => None,
            }
        });
        match after {
            Some(After::Scratch) => self.scratch_back(true),
            Some(After::Fix) => self.fix_next(),
            // "…blitz edit, translate it, blitz send": the send phrase only
            // ended the instruction (go now); Return would send the unedited text
            Some(After::Send) if fix_asked => {
                log::info!(
                    "wake: send phrase after a fix's instruction: it ended it, nothing sent"
                );
            }
            Some(After::Send) => match self.listener.hit(Kind::Send, now) {
                Some(Act::Send(to)) => self.send(to),
                _ => log::info!("wake: send phrase at the end, but nothing typed to send"),
            },
            None => {}
        }
    }
}
