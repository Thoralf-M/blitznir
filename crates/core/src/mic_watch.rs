//! The microphone thread's check that its device still delivers and is still the
//! default input: a USB mic unplugged, the lid closed, a mic plugged in.

use std::time::{Duration, Instant};

/// How often it checks. CoreAudio delivers every ~10 ms, silence too.
const CHECK: Duration = Duration::from_secs(2);
/// A default input that stays silent (the built-in mic of a closed lid) is
/// reopened ever more rarely, up to this: every 4 s it logged 752 warnings
/// in a night.
const RETRY_MAX: Duration = Duration::from_secs(64);

pub struct Watch {
    default: Option<String>,
    heard: Instant,
    checked: Instant,
    /// How long silence lasts before a reopen; doubles while the same
    /// default stays silent.
    retry: Duration,
}

/// A reopen on the default input, and why (None: said already, quietly).
pub type Reopen = Option<&'static str>;

impl Watch {
    pub fn new(default: Option<String>, at: Instant) -> Watch {
        Watch {
            default,
            heard: at,
            checked: at,
            retry: CHECK,
        }
    }

    pub fn heard(&mut self, at: Instant) {
        (self.heard, self.retry) = (at, CHECK);
    }

    /// A check is due: ask the system for its default input now.
    pub fn due(&self, at: Instant) -> bool {
        at.duration_since(self.checked) >= CHECK
    }

    /// `default`, the system's default input now: reopen on it if the
    /// device went silent or is no longer the default.
    pub fn check(&mut self, default: Option<String>, at: Instant) -> Option<Reopen> {
        self.checked = at;
        let same = default == self.default;
        if same && at.duration_since(self.heard) < self.retry {
            return None;
        }
        let why = match (same, self.retry == CHECK) {
            (false, _) => Some("is no longer the default input"),
            (true, true) => Some("stopped delivering"),
            (true, false) => None,
        };
        self.default = default;
        self.retry = if same {
            (self.retry * 2).min(RETRY_MAX)
        } else {
            CHECK
        };
        self.heard = at;
        Some(why)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    #[test]
    fn a_silent_default_is_reopened_ever_more_rarely_and_said_once() {
        let t0 = Instant::now();
        let mic = || Some("MacBook Pro-Mikrofon".to_string());
        let mut w = Watch::new(mic(), t0);
        let mut at = 0;
        let mut reopens = vec![];
        while at < 200 {
            at += 2;
            if let Some(why) = w.check(mic(), secs(t0, at)) {
                reopens.push((at, why.is_some()));
            }
        }
        let times: Vec<u64> = reopens.iter().map(|r| r.0).collect();
        assert_eq!(times, [2, 6, 14, 30, 62, 126, 190]);
        assert_eq!(reopens.iter().filter(|r| r.1).count(), 1, "logged once");
    }

    #[test]
    fn a_new_default_is_taken_at_the_next_check_and_audio_resets_the_wait() {
        let t0 = Instant::now();
        let mut w = Watch::new(Some("built-in".into()), t0);
        assert_eq!(
            w.check(Some("built-in".into()), secs(t0, 2)),
            Some(Some("stopped delivering"))
        );
        assert_eq!(
            w.check(Some("built-in".into()), secs(t0, 4)),
            None,
            "waits 4 s now"
        );
        let webcam = Some("LifeCam".to_string());
        assert_eq!(
            w.check(webcam.clone(), secs(t0, 5)),
            Some(Some("is no longer the default input"))
        );
        w.heard(secs(t0, 6));
        assert_eq!(w.check(webcam.clone(), secs(t0, 7)), None);
        assert_eq!(
            w.check(webcam, secs(t0, 8)),
            Some(Some("stopped delivering"))
        );
        assert!(!w.due(secs(t0, 9)) && w.due(secs(t0, 10)));
    }
}
