//! `[wake] agent`: its phrase opens a new chat on `agent_model`, a model
//! that acts on the screen itself behind an OpenAI-compatible API, and a
//! dictation fills it; the send phrase sends it. The panel hides while the
//! agent works, so it sees and drives the app that was in front, and comes
//! back with the answer. The stop phrase (or the tray's Stop) cancels, which
//! closes the stream: the agent's server stops its run on that.

use super::{Mode, Panel, job::Work, spawn, view::Busy};
use blitznir_core::{
    config::{Config, Endpoint},
    lock,
};
use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

/// The hidden panel's window lets go of the front before the app comes back.
const HIDE_SETTLE: Duration = Duration::from_millis(150);
/// The stop command runs only this soon after an agent turn started: the
/// stop phrase also ends ordinary dictations.
const STOP_WITHIN: Duration = Duration::from_secs(30 * 60);
/// The longest the stop command is waited for (Hermes' `gateway stop` takes ~2 s).
const STOP_WAIT: Duration = Duration::from_secs(10);

impl Panel {
    /// A new chat on the agent's model; whether it is in front.
    pub(super) fn open_agent(self: &Arc<Self>) -> bool {
        if lock(&self.view).job.busy() {
            log::info!("agent: a job runs; no new chat");
            return false;
        }
        self.open_now(Mode::Chat, Some(String::new()));
        self.open_chat("");
        let model = self.cfg().wake.agent_model;
        let mut v = lock(&self.view);
        v.agent = Some(v.chat.id.clone());
        let by = model.split_once('/').map_or(model.as_str(), |(ep, _)| ep);
        v.chat.name = format!("{by}: new task");
        v.ui.selection = Some(String::new()); // nothing selected goes with it
        v.ui.status
            .set(format!("{model}: say what to do, then the send phrase"));
        self.sync_chat(&mut v);
        drop(v);
        self.notify();
        self.wait_front()
    }

    /// The agent's last chat, its turn over (the tray offers its answer).
    pub fn agent_result(&self) -> Option<String> {
        let running = self.agent_running();
        lock(&self.view).agent.clone().filter(|_| !running)
    }

    /// The tray's Show computer use result: the panel on the agent's chat.
    pub fn show_agent_result(self: &Arc<Self>) {
        let Some(id) = self.agent_result() else {
            return;
        };
        let me = self.clone();
        let open = move || {
            me.open_now(Mode::Chat, Some(String::new()));
            me.open_chat(&id);
        };
        if let Err(e) = spawn("agent-result", open) {
            log::error!("agent: {e}");
        }
    }

    /// An agent's turn runs (the tray offers Stop).
    pub fn agent_running(&self) -> bool {
        let v = lock(&self.view);
        // `asked` outlives an answered turn: the running job must be a chat's
        v.ui.busy == Some(Busy::Chat) && v.agent.is_some() && v.asked == v.agent
    }

    /// The stop phrase or the tray's Stop: the agent's running turn
    /// cancelled, the panel back.
    pub fn stop_agent(self: &Arc<Self>) {
        let running = self.agent_running();
        if !running {
            // its server may still run a turn this one gave up on
            self.run_stop_command();
            return log::info!("agent: stop phrase, but no agent runs here");
        }
        log::info!("agent: stopped by the stop phrase");
        self.cancel();
        self.show();
        self.say("Stopped");
    }

    /// `[wake] agent_stop`, within [`STOP_WITHIN`] of an agent turn: its
    /// server may run on after the stream closed (Hermes 0.22.5 did, 4 min).
    fn run_stop_command(&self) {
        let Some(run) = self.stop_command() else {
            return;
        };
        if let Err(e) = spawn("agent-stop", run) {
            log::error!("agent: {e}");
        }
    }

    /// The agent's endpoint and model when the open chat is its own: opened
    /// by its phrase, or asked with the agent's model picked (no voice).
    pub(super) fn agent_target(&self, cfg: &Config) -> Option<Result<(Endpoint, String), String>> {
        let state = self.store.state();
        let picked = format!("{}/{}", state.endpoint, state.model);
        let mut v = lock(&self.view);
        if !cfg.wake.agent_model.is_empty() && picked == cfg.wake.agent_model {
            v.agent = Some(v.chat.id.clone());
        }
        (v.agent.as_ref() == Some(&v.chat.id)).then(|| agent_model(cfg, &state.model))
    }

    /// An agent's turn (`agent`): the panel out of its way, the app it was
    /// opened over in front, and the panel back once it ends, however.
    pub(super) fn agent_turn(&self, agent: bool, work: Box<Work>) -> Box<Work> {
        if !agent {
            return work;
        }
        self.hide();
        lock(&self.view).agent_at = Some(Instant::now());
        let (platform, prev) = (self.platform.clone(), lock(&self.view).prev);
        let back = move || {
            thread::sleep(HIDE_SETTLE);
            if !platform.refocus(&prev) {
                log::warn!("agent: {:?} never came to the front", prev.0);
            }
        };
        if let Err(e) = spawn("agent-front", back) {
            log::error!("agent: {e}");
        }
        Box::new(move |me: &Panel, cancel| {
            me.tray.refresh(); // the job is marked busy by now: its menu offers Stop
            me.tray.working(Some("Computer use…"));
            let out = work(me, cancel);
            me.tray.working(None);
            // the panel stays away: a video it started is what to look at now;
            // the tray says how it went, its menu shows the answer
            match (&out, cancel.is_cancelled()) {
                (_, true) => me.run_stop_command(), // the stop phrase or Stop: its server too
                (Ok(_), false) => me.tray.flash("Computer use done"),
                // failed (its endpoint down, say): the panel back, the error in it
                (Err(_), false) => {
                    me.tray.flash("Computer use failed");
                    if let Some(p) = me.me.upgrade() {
                        p.show();
                    }
                }
            }
            out
        })
    }
}

impl Panel {
    /// The stop command, to run, if one is set and an agent turn started
    /// within [`STOP_WITHIN`].
    fn stop_command(&self) -> Option<impl FnOnce() + Send + 'static> {
        let cmd = self.cfg().wake.agent_stop;
        let recent = (lock(&self.view).agent_at).is_some_and(|t| t.elapsed() < STOP_WITHIN);
        (!cmd.trim().is_empty() && recent).then_some(move || {
            let mut child = match std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(&cmd)
                .spawn()
            {
                Ok(child) => child,
                Err(e) => return log::error!("agent: stop command: {e}"),
            };
            // quitting waits for it: one that hangs must not hang the quit
            let started = Instant::now();
            while started.elapsed() < STOP_WAIT {
                match child.try_wait() {
                    Ok(Some(status)) => return log::info!("agent: stop command ran: {status}"),
                    Ok(None) => thread::sleep(Duration::from_millis(50)),
                    Err(e) => return log::error!("agent: stop command: {e}"),
                }
            }
            let _ = child.kill();
            let _ = child.wait(); // reaped: no zombie until Blitznir exits
            log::warn!("agent: stop command still running after {STOP_WAIT:?}: killed");
        })
    }

    /// Blitznir quits: an agent's running turn would run on in its server
    /// (quitting was taken for a stop, and was none), so its stop command
    /// runs, waited for.
    pub fn quit_agent(&self) {
        if self.agent_running()
            && let Some(run) = self.stop_command()
        {
            log::info!("agent: quitting mid-turn: the stop command runs");
            run();
        }
    }
}

/// `[wake] agent_model`: an endpoint's name, a slash, its model; `*` for
/// the model `picked` at the top right, which the agent then thinks with
/// (it asked for one its server had unloaded: "model … not found").
fn agent_model(cfg: &Config, picked: &str) -> Result<(Endpoint, String), String> {
    let (name, model) = (cfg.wake.agent_model.split_once('/'))
        .ok_or("[wake] agent_model: an endpoint's name, a slash, its model")?;
    let ep = (cfg.endpoints.iter().find(|e| e.name == name))
        .ok_or_else(|| format!("[wake] agent_model: no endpoint {name:?} in config.toml"))?;
    let model = match model {
        "*" if ep.models.iter().any(|m| m == picked) || picked.is_empty() => {
            return Err("Pick the model the agent should think with at the top right".into());
        }
        "*" => picked,
        m => m,
    };
    Ok((ep.clone(), model.to_string()))
}
