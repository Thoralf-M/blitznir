//! `[wake] goto`: "blitz Spotify", "blitz next tab", "blitz zu Discord". The
//! platform lists where it can go (its apps, a browser's tabs) and the model
//! picks one by number: no code per command, the places are data. Measured on
//! 72 spoken commands (EN/DE, loose, misheard): Sage picked right on 65–66, in
//! 70–150 ms with the instructions cached.

/// A move within the window in front.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Next,
    Previous,
    First,
    Last,
}

/// A browser's tab, by its window's and its own position (1-based, as
/// AppleScript counts).
#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub browser: String,
    pub window: usize,
    pub index: usize,
    pub title: String,
    pub url: String,
    pub active: bool,
}

/// What a [`Place::Press`] does: the media keys, the page moved, Return.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Press {
    PlayPause,
    NextTrack,
    PreviousTrack,
    ScrollUp,
    ScrollDown,
    Top,
    Bottom,
    Enter,
    VolumeUp,
    VolumeDown,
    Undo,
}

const PRESSES: [Press; 11] = [
    Press::PlayPause,
    Press::NextTrack,
    Press::PreviousTrack,
    Press::ScrollUp,
    Press::ScrollDown,
    Press::Top,
    Press::Bottom,
    Press::Enter,
    Press::VolumeUp,
    Press::VolumeDown,
    Press::Undo,
];

#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Step(Step),
    /// A key or a scroll, sent to whatever is in front (media keys: to
    /// whatever plays).
    Press(Press),
    /// An app with a window: its process's name, and its file's
    /// ("Code", "Visual Studio Code").
    App {
        process: String,
        file: String,
    },
    Tab(Tab),
}

/// Where the platform can go now, and the app in front.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Places {
    pub front: String,
    pub list: Vec<Place>,
}

/// The first option's number: numbers that never equal a tab's position
/// ("tab 11" picked option 11 when they started at 1: 38 of 48 right, 42 from 101).
pub const FIRST_ID: usize = 101;
const ORDINALS: [&str; 20] = [
    "first",
    "second",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "eighth",
    "ninth",
    "tenth",
    "eleventh",
    "twelfth",
    "thirteenth",
    "fourteenth",
    "fifteenth",
    "sixteenth",
    "seventeenth",
    "eighteenth",
    "nineteenth",
    "twentieth",
];
/// The option that does nothing.
pub const NONE: &str = "none: not a command, or nothing below matches";

impl Places {
    /// The options as the model reads them, numbered from [`FIRST_ID`]: the
    /// tab steps, none, the play/pause key, then the list. Site first, position last as a word.
    pub fn options(&self) -> Vec<(usize, String)> {
        let steps = [Step::Next, Step::Previous, Step::First, Step::Last];
        let mut labels: Vec<String> = steps.iter().map(|s| label(&Place::Step(*s))).collect();
        labels.push(NONE.into());
        labels.extend(PRESSES.iter().map(|k| label(&Place::Press(*k))));
        labels.extend(self.list.iter().map(label));
        (labels.into_iter().enumerate())
            .map(|(i, l)| (FIRST_ID + i, l))
            .collect()
    }

    /// The place option `id` names; None: none, or no such option.
    pub fn pick(&self, id: usize) -> Option<Place> {
        let steps = [Step::Next, Step::Previous, Step::First, Step::Last];
        match id.checked_sub(FIRST_ID)? {
            i @ 0..4 => Some(Place::Step(steps[i])),
            4 => None,
            i if i < 5 + PRESSES.len() => Some(Place::Press(PRESSES[i - 5])),
            i => self.list.get(i - 5 - PRESSES.len()).cloned(),
        }
    }
}

/// What the model reads for `p`, and the tray shows once it is gone to.
pub fn label(p: &Place) -> String {
    match p {
        Place::Step(Step::Next) => "next tab".into(),
        Place::Step(Step::Previous) => "previous tab".into(),
        Place::Step(Step::First) => "first tab".into(),
        Place::Step(Step::Last) => "last tab".into(),
        // the words in each: "music" alone went to the Spotify app; "nach oben" to
        // the top while its label held "ganz nach oben" or "ganz oben" (52 of 52 as written)
        Place::Press(k) => match k {
            Press::PlayPause => {
                "play/pause key (\"music\", \"pause\", \"play\"): play or pause what is playing"
            }
            Press::NextTrack => {
                "next song (\"next song\", \"nächstes Lied\", \"skip\"): the next track"
            }
            Press::PreviousTrack => {
                "previous song (\"previous song\", \"vorheriges Lied\"): the track before"
            }
            Press::ScrollUp => {
                "scroll up (\"scroll up\", \"nach oben\", \"hoch\", \"up\"): the page up a bit"
            }
            Press::ScrollDown => {
                "scroll down (\"scroll down\", \"nach unten\", \"runter\", \"scroll ab\"): the page down a bit"
            }
            Press::Top => "to the very top (\"to the top\", \"Seitenanfang\", \"Anfang\"): the page's start",
            Press::Bottom => "to the very bottom (\"to the bottom\", \"Seitenende\", \"Ende\"): the page's end",
            Press::Enter => "Enter key (\"enter\", \"return\"): press Return",
            Press::VolumeUp => "volume up (\"louder\", \"lauter\", \"volume up\"): the sound louder",
            Press::VolumeDown => "volume down (\"quieter\", \"leiser\", \"volume down\"): the sound quieter",
            Press::Undo => "undo (\"undo\", \"revert\", \"rückgängig\"): take the last change back (Cmd+Z)",
        }
        .into(),
        Place::App { process, file } if file != process => format!("app: {file} ({process})"),
        Place::App { process, .. } => format!("app: {process}"),
        Place::Tab(t) => {
            let title: String = t.title.chars().take(90).collect();
            let front = if t.window == 1 { " (front window)" } else { "" };
            let nth = ORDINALS
                .get(t.index - 1)
                .map_or(format!("tab {}", t.index), |o| format!("{o} tab"));
            let active = if t.active { ", active" } else { "" };
            format!(
                "{} tab: {title} — {} window {}{front}, {nth}{active}",
                site(&t.url),
                t.browser,
                t.window
            )
        }
    }
}

/// "open.spotify.com/…" → "spotify.com": what a person calls the site.
fn site(url: &str) -> &str {
    let host = url.split("://").nth(1).unwrap_or(url);
    let host = host.split(['/', '?', '#']).next().unwrap_or(host);
    ["www.", "web.", "app.", "open."]
        .iter()
        .fold(host, |h, p| h.strip_prefix(p).unwrap_or(h))
}

/// Whether a word of `text` sounds like `word`: said to us, though nothing
/// came of it (the tray says what was heard).
pub fn mentions(text: &str, word: &str) -> bool {
    let Some(head) = word.split_whitespace().next() else {
        return false;
    };
    text.split_whitespace().any(|w| crate::wake::opens(w, head))
}

/// What follows `head` run into `first` ("Blitzmusik." → "musik."), "" for a
/// tail of two letters or fewer; None: it does not start so.
fn glued<'a>(first: &'a str, head: &str) -> Option<&'a str> {
    let n = head.chars().count();
    let (start, tail) = first.split_at(first.char_indices().nth(n)?.0);
    if start.to_lowercase() != head.to_lowercase() {
        return None;
    }
    let letters = tail.chars().filter(|c| c.is_alphanumeric()).count();
    Some(if letters <= 2 { "" } else { tail })
}

/// "Blitz, tab 2." with `word` "blitz": "tab 2"; None: it does not open
/// with the word, or nothing follows it.
pub fn command(text: &str, word: &str) -> Option<String> {
    let head = word.split_whitespace().next()?;
    // a short word before it the model wrote for a breath or a sound ("Ein
    // Blitz switchte Google Chrome."), never the wake phrase's "hey"
    let mut words = text.split_whitespace().peekable();
    let filler = |w: &str| {
        w.chars().filter(|c| c.is_alphabetic()).count() <= 4 && !w.ends_with(['.', '!', '?'])
    };
    if let (Some(&f), true) = (words.peek(), !crate::wake::hey_first(text))
        && filler(f)
        && !crate::wake::opens(f, head)
        && text
            .split_whitespace()
            .nth(1)
            .is_some_and(|s| crate::wake::opens(s, head) || glued(s, head).is_some())
    {
        words.next();
    }
    let first = words.next()?;
    if word.split_whitespace().count() != 1 {
        return None;
    }
    // said fast, run together: "Blitzmusik.", "Blitzplay Musik."; a short
    // tail is the word misheard ("Blitzen Musik."), not a word of its own
    let glued = (!crate::wake::opens(first, head))
        .then(|| glued(first, head))
        .flatten();
    if glued.is_none() && !crate::wake::opens(first, head) {
        return None;
    }
    let rest = glued.into_iter().chain(words).collect::<Vec<_>>().join(" ");
    let rest = rest.trim_matches(|c: char| !c.is_alphanumeric());
    (!rest.is_empty()).then(|| rest.to_owned())
}

mod said;
pub use said::press_said;

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> Place {
        Place::App {
            process: name.into(),
            file: name.into(),
        }
    }

    fn places() -> Places {
        let tab = |index, title: &str, url: &str| {
            Place::Tab(Tab {
                browser: "Google Chrome".into(),
                window: 1,
                index,
                title: title.into(),
                url: url.into(),
                active: index == 2,
            })
        };
        Places {
            front: "Google Chrome".into(),
            list: vec![
                app("Finder"),
                Place::App {
                    process: "Code".into(),
                    file: "Visual Studio Code".into(),
                },
                tab(1, "Last Whisper", "https://open.spotify.com/track/1"),
                tab(2, "Inbox", "https://mail.google.com/"),
            ],
        }
    }

    #[test]
    fn options_number_from_101_site_first_position_as_a_word() {
        let o = places().options();
        assert_eq!(o[0], (101, "next tab".into()));
        assert_eq!(o[4], (105, NONE.into()));
        assert_eq!(o[5].0, 106);
        assert_eq!(o[16], (117, "app: Finder".into()));
        assert_eq!(o[17].1, "app: Visual Studio Code (Code)");
        assert_eq!(
            o[18].1,
            "spotify.com tab: Last Whisper — Google Chrome window 1 (front window), first tab"
        );
        assert!(o[19].1.ends_with("second tab, active"), "{}", o[19].1);
    }

    #[test]
    fn the_command_is_what_follows_the_word() {
        assert_eq!(command("Blitz, tab 2.", "blitz").as_deref(), Some("tab 2"));
        assert_eq!(
            command("blitz zu Discord wechseln", "blitz").as_deref(),
            Some("zu Discord wechseln")
        );
        // the owner's first tries, as the speech model wrote them
        assert_eq!(
            command("Blitz Spotify.", "blitz").as_deref(),
            Some("Spotify")
        );
        assert_eq!(
            command("Blitz Google Chrom.", "blitz").as_deref(),
            Some("Google Chrom")
        );
        assert_eq!(command("Hey Blitz, write a note.", "blitz"), None);
        assert_eq!(
            command("Ein Blitz switchte Google Chrome.", "blitz").as_deref(),
            Some("switchte Google Chrome")
        );
        assert_eq!(command("Ein Test.", "blitz"), None);
        // both: a breath's word, then the command run together
        assert_eq!(
            command("Ein Blitzpause.", "blitz").as_deref(),
            Some("pause")
        );
        assert_eq!(command("Ein Blitzen.", "blitz"), None);
        assert_eq!(
            command("Ja. Blitzpause.", "blitz"),
            None,
            "a sentence of its own"
        );
        assert_eq!(
            command("Плитс Spotify", "blitz").as_deref(),
            Some("Spotify")
        );
        assert_eq!(command("Blitz.", "blitz"), None);
        // run together, as the owner's fast commands came out
        assert_eq!(command("Blitzmusik.", "blitz").as_deref(), Some("musik"));
        assert_eq!(
            command("Blitzplay Musik.", "blitz").as_deref(),
            Some("play Musik")
        );
        assert_eq!(command("Blitzen Musik.", "blitz").as_deref(), Some("Musik"));
        assert_eq!(command("Blitzpass", "blitz").as_deref(), Some("pass"));
        assert_eq!(command("Blitzen.", "blitz"), None);
        assert_eq!(command("Open Spotify", "blitz"), None);
    }

    #[test]
    fn fixed_presses_by_their_exact_words_the_rest_to_the_model() {
        assert_eq!(press_said("Nach oben."), Some(Press::ScrollUp));
        assert_eq!(press_said("ganz nach oben"), Some(Press::Top));
        assert_eq!(press_said("Lauter!"), Some(Press::VolumeUp));
        assert_eq!(press_said("Next song"), Some(Press::NextTrack));
        assert_eq!(press_said("Weiter."), Some(Press::PlayPause));
        assert_eq!(press_said("Rückgängig."), Some(Press::Undo));
        assert_eq!(press_said("mach lauter"), None);
        // the owner's mix, as said
        assert_eq!(press_said("Volume ab."), Some(Press::VolumeDown));
        assert_eq!(press_said("stopp Musik."), Some(Press::PlayPause));
        assert_eq!(press_said("Spotify"), None);
    }

    #[test]
    fn a_pick_names_its_place_none_and_strangers_nothing() {
        let p = places();
        assert_eq!(p.pick(102), Some(Place::Step(Step::Previous)));
        assert_eq!(p.pick(105), None);
        assert_eq!(p.pick(106), Some(Place::Press(Press::PlayPause)));
        assert_eq!(p.pick(113), Some(Place::Press(Press::Enter)));
        assert_eq!(p.pick(115), Some(Place::Press(Press::VolumeDown)));
        assert_eq!(p.pick(116), Some(Place::Press(Press::Undo)));
        assert_eq!(p.pick(117), Some(app("Finder")));
        assert!(matches!(p.pick(120), Some(Place::Tab(t)) if t.title == "Inbox"));
        assert_eq!(p.pick(121), None);
        assert_eq!(p.pick(7), None);
    }
}
