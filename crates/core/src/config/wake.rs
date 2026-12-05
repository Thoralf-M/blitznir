//! `[wake]`: hands-free dictation (core's wake.rs): the phrases and timings.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Wake {
    pub enabled: bool,
    pub wake: String,
    pub stop: String,
    pub send: String,
    pub scratch: String,
    pub fix: String,
    pub edit: String,
    /// Said on its own (or at a dictation's end): Blitznir's panel and boxes hide.
    pub close: String,
    /// Said on its own: the app before this one in front, as ⌘Tab.
    pub switch: String,
    /// Said on its own before a place ("blitz Spotify", "blitz next tab"):
    /// the picked model chooses where among the apps and tabs (places.rs).
    pub goto: String,
    /// Said on its own: the note lists what can be said.
    pub help: String,
    /// While a dictation the wake phrase started runs, the system volume
    /// goes to this percent of itself (music talking over the speaker's
    /// commands: "Blitzstock" for "blitz stop"); 0 or 100: untouched.
    pub duck: u8,
    pub quiet_s: f32,
    /// The pause that ends an edit's instruction (shorter: a few words,
    /// the box up and waiting).
    pub edit_quiet_s: f32,
    pub send_within_s: f32,
    pub agent: String,
    pub agent_model: String,
    pub agent_stop: String,
}

impl Default for Wake {
    fn default() -> Self {
        Self {
            enabled: false,
            wake: "hey blitz".into(),
            // "all done" reached the speech model from a German speaker as
            // "Und dann": the "blitz" the wake phrase trains carries better
            stop: "blitz stop".into(),
            send: "blitz send, blitz end".into(),
            // "scratch that" alone reached the speech model as "scratch set
            // it", "Sketch that", "Scratch thread"; after "blitz" it stands out
            scratch: "blitz scratch, blitz delete".into(),
            // the old fix phrase's setting: its phrases join the edit phrase's
            fix: String::new(),
            edit: "blitz edit, blitz fix".into(),
            // said to an agent, "close Blitznir" closed the app in front: its
            // panel hides while the agent works
            close: "blitz close".into(),
            switch: "blitz switch".into(),
            goto: "blitz".into(),
            help: "blitz help".into(),
            duck: 50,
            quiet_s: 4.0,
            edit_quiet_s: 2.5,
            send_within_s: 120.0,
            agent: String::new(),
            agent_model: String::new(),
            agent_stop: String::new(),
        }
    }
}

impl Wake {
    /// The edit phrases: said in a dictation, at its end or alone, then
    /// an instruction; an old config's `fix` phrases join them. Empty: off.
    pub fn fix_in_dictation(&self) -> String {
        let all = [self.edit.trim(), self.fix.trim()];
        all.into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Its command phrases, while it listens: the final pass takes one off a
    /// dictation's end that nothing else did.
    pub fn commands(&self) -> Vec<String> {
        let all = [
            &self.stop,
            &self.send,
            &self.scratch,
            &self.fix,
            &self.edit,
            &self.close,
            &self.switch,
            &self.help,
            &self.agent,
        ];
        match self.enabled {
            true => all
                .into_iter()
                .filter(|c| !c.trim().is_empty())
                .cloned()
                .collect(),
            false => Vec::new(),
        }
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        if self.duck > 100 {
            return Err(format!("[wake] duck = {}: 0 to 100 (percent)", self.duck));
        }
        if !(1.0..=30.0).contains(&self.quiet_s) {
            return Err("wake.quiet_s must be between 1 and 30".into());
        }
        if !(1.0..=30.0).contains(&self.edit_quiet_s) {
            return Err("wake.edit_quiet_s must be between 1 and 30".into());
        }
        if !(0.0..=3600.0).contains(&self.send_within_s) {
            return Err("wake.send_within_s must be between 0 and 3600".into());
        }
        if !self.enabled {
            return Ok(()); // a phrase it cannot use waits until it is on
        }
        if self.wake.trim().is_empty() {
            return Err("wake.wake: the phrase that starts a dictation".into());
        }
        crate::wake::keywords(self).map(drop)
    }
}
