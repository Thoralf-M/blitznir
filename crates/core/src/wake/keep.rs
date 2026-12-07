//! Which of the debug log's utterance clips stay: most are talk or music
//! nothing was said to, and pushed the tries worth tuning on out. A clip
//! stays when its words name a command's first word ("blitz", heard as
//! "Plitz" too), or it came within [`NEAR`] of a command or a spotter hit
//! the speech model refused (a try without it: "Lauter." 5 s before a
//! working "Blitz volume up."). Of the rest every [`SAMPLE`]th stays: the
//! talk a matcher change is checked against for false triggers.

use super::{alternatives, head_like};
use crate::config::Wake;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// How far from a command a clip is kept: the owner's retries of a missed
/// command came 3 to 12 s apart.
pub const NEAR: Duration = Duration::from_secs(20);
/// One in this many unrelated clips stays.
pub const SAMPLE: u32 = 20;

/// Whether `text` names the first word of one of `w`'s commands, or the
/// wake phrase's last ("hey blitz"), by ear.
pub fn names_command(text: &str, w: &Wake) -> bool {
    let firsts = [
        &w.stop, &w.send, &w.scratch, &w.fix, &w.edit, &w.close, &w.switch, &w.goto,
    ];
    let mut heads: Vec<&str> = (firsts.iter())
        .flat_map(|s| alternatives(s))
        .filter_map(|p| p.split_whitespace().next())
        .collect();
    heads.extend(alternatives(&w.wake).filter_map(|p| p.split_whitespace().last()));
    text.split_whitespace().any(|word| head_like(word, &heads))
}

/// The clips waiting to be judged: kept once a command comes near, gone
/// once [`NEAR`] passed without one.
#[derive(Default)]
pub struct Keeper {
    waiting: VecDeque<(Instant, String)>,
    last: Option<Instant>,
    unrelated: u32,
}

impl Keeper {
    /// Clip `name` saved; `named`: its words name a command. The clips to
    /// delete now.
    pub fn saved(&mut self, name: String, named: bool, now: Instant) -> Vec<String> {
        let near = self.last.is_some_and(|t| now.duration_since(t) <= NEAR);
        if !named && !near {
            self.unrelated += 1;
            if !self.unrelated.is_multiple_of(SAMPLE) {
                self.waiting.push_back((now, name));
            }
        }
        self.expired(now)
    }

    /// A command ran (or a spotter hit was refused): the clips waiting
    /// stay, and those of the next [`NEAR`]. The clips to delete now.
    pub fn command(&mut self, now: Instant) -> Vec<String> {
        let gone = self.expired(now);
        self.waiting.clear();
        self.last = Some(now);
        gone
    }

    fn expired(&mut self, now: Instant) -> Vec<String> {
        let mut gone = Vec::new();
        while let Some((t, _)) = self.waiting.front() {
            if now.duration_since(*t) <= NEAR {
                break;
            }
            gone.extend(self.waiting.pop_front().map(|(_, n)| n));
        }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_names_a_command_by_ear() {
        let w = Wake::default();
        assert!(names_command("Plitz Pause.", &w));
        assert!(names_command("Ein Blitzpause.", &w));
        assert!(names_command("hey Blitz, schreib", &w));
        assert!(!names_command("Lauter.", &w));
        assert!(!names_command("Wir gehen heute einkaufen.", &w));
    }

    #[test]
    fn talk_goes_unless_a_command_came_near() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut k = Keeper::default();
        assert!(k.saved("a".into(), false, at(0)).is_empty());
        assert!(k.saved("blitz".into(), true, at(5)).is_empty());
        // "a" waited past NEAR with no command: gone
        assert_eq!(k.saved("b".into(), false, at(25)), ["a"]);
        // a command 10 s after "b": "b" stays, and the clip after it
        assert!(k.command(at(35)).is_empty());
        assert!(k.saved("c".into(), false, at(50)).is_empty());
        assert!(k.saved("d".into(), false, at(80)).is_empty());
        assert_eq!(k.command(at(120)), ["d"]);
    }

    #[test]
    fn one_in_sample_unrelated_stays() {
        let t0 = Instant::now();
        let mut k = Keeper::default();
        let mut gone = 0;
        for i in 0..SAMPLE * 3 {
            gone += k.saved(i.to_string(), false, t0 + NEAR * (2 * i)).len();
        }
        let left = k.waiting.len();
        assert_eq!(
            gone + left,
            (SAMPLE * 3 - 3) as usize,
            "3 of 60 kept as the sample"
        );
    }
}
