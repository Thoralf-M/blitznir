//! `[wake]`, hands-free: the ear (shared's wake.rs) feeds core's
//! [`Listener`]; what it decides goes to the dictator and the platform. The
//! dictator's notes say when a dictation starts and ends. One thread, so
//! the listener's state needs no lock. The tray app and `blitznir listen`
//! both run it.

mod commands;
mod duck;
mod ear;
mod early;
mod edit_end;
mod fix;
mod tried;
mod utterance;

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
pub use fix::{Ask, Done, Fix};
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

/// A command's utterance closes this long after the dictation it ended at
/// most: the speech detector waits for half a second of quiet, far longer
/// over a hissing microphone (a "blitz delete" closed 4 s after its
/// dictation and scratched the field a second time).
const AGAIN: std::time::Duration = std::time::Duration::from_secs(8);

impl Hands {
    /// Listening at once if `[wake] enabled`; the model is downloaded first
    /// (17 MB, once).
    pub fn start(
        paths: &Paths,
        cfg: &Config,
        platform: Arc<dyn Platform>,
        dictator: Arc<Dictator>,
        (source, debug): (Source, crate::logging::DebugLog),
        flash: impl Fn(&str) + Send + 'static,
        order: impl Fn(Order) -> bool + Send + 'static,
    ) -> std::io::Result<Arc<Hands>> {
        let (tx, rx) = mpsc::channel();
        // the volume a ducked dictation found, kept until it is back
        let ducked = paths.state().with_file_name("ducked-volume");
        let ducker = duck::Ducker::start(platform.clone(), ducked);
        // every order but a note is a command: the clips around it stay
        let near = debug.clone();
        let order = move |o: Order| {
            if !matches!(o, Order::Heard(_)) {
                near.command();
            }
            order(o)
        };
        let mut d = Driver {
            ducker,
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
            early: None,
            looked_away: false,
            last: None,
            alone: None,
            blitz: None,
            heard: String::new(),
            cut: None,
            tried: tried::Tried::default(),
            then: None,
            fixing: fix::Fixing::default(),
            debug,
            stopped: None,
            commanded: None,
            turn: crate::turn::EndOfTurn::new(&crate::turn::model_dir(&paths.models())),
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
    flash: Box<dyn Fn(&str) + Send>,
    /// What the app does on the edit and agent phrases, the stop phrase
    /// with no dictation, and a send.
    order: Box<dyn Fn(Order) -> bool + Send>,
    tx: Sender<Msg>,
    /// `[wake] duck`: the volume down while a wake-started dictation runs.
    ducker: duck::Ducker,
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
    /// The frames from the running utterance's start (its first early look):
    /// a spotter hit or the short utterance's end starts from them.
    early: Option<(Instant, mpsc::Receiver<Vec<f32>>)>,
    /// The running utterance's early look heard other words first: no more
    /// looks until the next one.
    looked_away: bool,
    /// The last hands-free dictation's app and text, for "scratch that"
    /// after it ended.
    last: Option<(blitznir_core::platform::Focus, String)>,
    /// When an utterance between pauses last ended in a dictation of ours:
    /// the live text may end in a command now.
    alone: Option<Instant>,
    /// When "blitz" was heard alone: the next utterance, soon enough, is
    /// what follows it ("Blitz … switch to Chrome" over a breath).
    blitz: Option<Instant>,
    /// The wake phrase as the transcript that just caught it wrote it.
    heard: String,
    /// A command said at the dictation's end: what the final pass takes off,
    /// and what to do then (moved to `then` once that end is pressed).
    cut: Option<(String, After)>,
    /// A garbled try of a command at its end, as the model confirmed it.
    tried: tried::Tried,
    /// What to do once it ended: the command said at its end.
    then: Option<After>,
    /// `[wake] fix`: the app's side, what was typed, an instruction heard.
    fixing: fix::Fixing,
    /// Saves what the ear heard while the debug log runs.
    debug: crate::logging::DebugLog,
    /// When the stop phrase last ended a dictation: its utterance comes
    /// after, and is no order to stop an agent.
    stopped: Option<Instant>,
    /// When a send or scratch phrase at its end last ended a dictation: its
    /// utterance, closed after the dictation, is that command again.
    commanded: Option<Instant>,
    /// Hears when an edit's instruction is finished (edit_end.rs).
    turn: crate::turn::EndOfTurn,
}

impl Driver {
    fn on(&mut self, msg: Msg) {
        let now = Instant::now();
        let act = match msg {
            Msg::Heard(Heard::Hit(kind @ Kind::Wake, clip, _)) if !self.confirmed(kind, &clip) => {
                self.rejected(kind, &clip);
                None
            }
            Msg::Heard(Heard::Hit(kind, clip, feed)) => {
                let wav = self.debug.clip("hit", &clip);
                log::debug!(target: SAID, "spotter: {kind:?} ({wav:?})");
                self.feed = self.hit_feed(kind, feed);
                self.heard.clear(); // its feed starts 0.8 s before the hit, not at the phrase
                self.listener.hit(kind, now)
            }
            Msg::Heard(Heard::Utterance(c, feed, whole)) => {
                let feed = self.utterance_feed(feed, whole, now);
                self.utterance(&c, feed, whole, now)
            }
            Msg::Heard(Heard::Early(c, feed)) => self.early(&c, feed, now),
            Msg::Heard(Heard::Block(loud, pcm)) => {
                self.edit_turn(&pcm);
                self.block(loud, now)
            }
            Msg::Started => self.started(now),
            Msg::Ended { typed, text } => {
                self.ended(typed, text, now);
                None
            }
            Msg::Idle => {
                self.ducker.back(); // one that never started has no end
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
        self.act(act, now);
        self.feed = None; // a wake phrase's frames nothing started with
    }

    /// What the listener asked for, done.
    fn act(&mut self, act: Option<Act>, now: Instant) {
        if matches!(
            act,
            Some(Act::Start | Act::Stop { said: true } | Act::Send(_))
        ) {
            self.debug.command();
        }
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
                    let tried = self.tried.stop.take();
                    let said = cut.as_ref().map(|c| &c.0).or(tried.as_ref());
                    self.dictator
                        .stopped_by(said.unwrap_or(&w.stop), said.is_some());
                }
                log::info!(
                    "wake: dictation ended by the {}",
                    match (said, self.then) {
                        (true, Some(_)) => "command said at its end",
                        (true, None) => "stop phrase",
                        (false, _) => "pause",
                    }
                );
                self.press_stop(said, now);
            }
            Some(Act::Send(to)) => self.send(to),
            _ => {}
        }
    }

    /// A dictation started (by the wake phrase or a hotkey).
    fn started(&mut self, now: Instant) -> Option<Act> {
        // nothing of the last one carries over
        (self.cut, self.then, self.alone) = (None, None, None);
        self.tried.reset();
        self.woke = std::mem::take(&mut self.ours);
        self.listener.started(self.woke, now);
        if let Some((w, _)) = self.on.as_ref().filter(|_| self.woke) {
            self.ducker.down(f32::from(w.duck) / 100.0);
        }
        None
    }

    /// A dictation ended: a wake-started one that typed `text` arms the
    /// send phrase (and "scratch that" after it).
    fn ended(&mut self, typed: bool, text: String, now: Instant) {
        self.ducker.back();
        let arm = std::mem::take(&mut self.woke) && typed;
        let to = self.platform.focused_app();
        let asked = self.fixing.asked;
        let (boxed, awaiting) = (self.fixing.in_box(), self.fixing.awaiting);
        // only the final pass caught it (the live text never had it): its
        // cut is made, so its deed too
        let left = self.dictator.take_left();
        let said = |p: fn(&Wake) -> &String| {
            (self.on.as_ref()).is_some_and(|(w, _)| left.as_deref() == Some(p(w).as_str()))
        };
        let scratched = said(|w| &w.scratch);
        let by_send = said(|w| &w.send) || matches!(self.then, Some(commands::After::Send));
        let text = self.typed(typed, text, to, (scratched, by_send));
        // an instruction asked, or none came and the next utterance is it
        let fix_asked = self.fixing.asked != asked || self.fixing.awaiting != awaiting;
        self.last = arm.then_some((to, text));
        self.listener.ended(to, arm, now);
        let after = self.then.take().or_else(|| {
            let (w, _) = self.on.as_ref()?;
            let left = left?;
            log::info!("wake: command taken off at the end: {left:?}");
            match left {
                c if c == w.send => Some(After::Send),
                c if c == w.scratch => Some(After::Scratch),
                c if c == w.fix || c == w.edit => Some(After::Fix),
                c if c == w.close => Some(After::Close),
                _ => None,
            }
        });
        if after.is_some() {
            self.commanded = Some(now);
        }
        match after {
            // said into the edit box: the final pass took it off the
            // instruction; the app's field behind the box is not its target
            Some(After::Scratch) if boxed => {
                log::info!("wake: scratch phrase in an edit's instruction: the field kept");
            }
            Some(After::Scratch) => self.scratch_back(true),
            Some(After::Fix) => self.fix_next(),
            // "…blitz edit, translate it, blitz send": the send phrase only
            // ended the instruction (go now); Return would send the unedited text
            Some(After::Send) if fix_asked || boxed => {
                log::info!(
                    "wake: send phrase after a fix's instruction: it ended it, nothing sent"
                );
            }
            Some(After::Send) => match self.listener.hit(Kind::Send, now) {
                Some(Act::Send(to)) => self.send(to),
                _ => log::info!("wake: send phrase at the end, but nothing typed to send"),
            },
            Some(After::Close) => {
                (self.order)(commands::Order::Close);
            }
            None => {}
        }
    }
}
