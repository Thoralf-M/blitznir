//! The final pass's last check: a command still at a dictation's end, where
//! neither the stop phrase's cut nor a command said on its own took it off
//! ("…a note. Blitz Send sind." went out as typed).

use super::{
    alternatives,
    sound::{distance, heard_as, letters, sound},
};

/// `text` without a command left at its end, said as a sentence of its own
/// (at the start, or after a sentence's end or a comma): a command's words,
/// its first spelt within a letter (by sound only in Cyrillic: "pilots",
/// "plates", "Plätze" sound like "blitz"), the rest `heard_as`; one more word
/// only if it says its last again ("Blitz Send sind."). Anything else
/// stays: "Watch for the blitz stop sign", "Die Blitze sind hell".
pub fn strip_leftover(text: &str, commands: &[String]) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let phrases = (commands.iter()).flat_map(|c| alternatives(c));
    let found = phrases.filter_map(|p| {
        let want: Vec<&str> = p.split_whitespace().collect();
        let last = *want.last()?;
        [want.len(), want.len() + 1].into_iter().find_map(|k| {
            let tail = words.get(words.len().checked_sub(k)?..)?;
            let said = |(i, w): (usize, &&str)| match want.get(i) {
                Some(&p) if i == 0 => spelt(w, p),
                Some(&p) => later(w, p),
                None => later(w, last), // the last said again
            };
            let alone =
                words.len() == k || words[words.len() - k - 1].ends_with(['.', '!', '?', ',']);
            (want.len() >= 2 && alone && tail.iter().enumerate().all(said)).then_some(tail[0])
        })
    });
    let Some(first) = found.max_by_key(|w| w.len()).map(|w| w.as_ptr()) else {
        return text.to_string();
    };
    let at = first as usize - text.as_ptr() as usize;
    text[..at]
        .trim_end_matches(|c: char| c.is_whitespace() || ",;:-–".contains(c))
        .to_string()
}

/// A command's later word: as an accent leaves it, by sound in Cyrillic.
fn later(said: &str, want: &str) -> bool {
    heard_as(said, want) || (!said.is_ascii() && sound(said) == sound(want))
}

/// A command's first word as written, not as it sounds (but in Cyrillic).
pub fn spelt(said: &str, head: &str) -> bool {
    let (s, h) = (letters(said), letters(head));
    !s.is_empty() && (distance(&s, &h) <= 1 || (!said.is_ascii() && sound(&s) == sound(&h)))
}

#[cfg(test)]
mod tests {
    use super::strip_leftover;

    fn commands() -> Vec<String> {
        [
            "blitz stop",
            "blitz send",
            "blitz scratch, blitz delete",
            "blitz edit",
        ]
        .map(String::from)
        .to_vec()
    }

    #[test]
    fn a_command_left_at_the_end_comes_off() {
        let c = commands();
        for (text, kept) in [
            ("Write a note. Blitz Send sind.", "Write a note."),
            ("Write a note, blitz send", "Write a note"),
            ("Fix the bug. Blitz delete.", "Fix the bug."),
            ("Blitz stop.", ""),
            ("Schreib das. Блиц, стоп.", "Schreib das."),
        ] {
            assert_eq!(strip_leftover(text, &c), kept, "{text}");
        }
    }

    #[test]
    fn talk_stays() {
        let c = commands();
        for text in [
            "The blitz was over.",
            "London in the Blitz.",
            "We sent it. Blitz.",
            "Watch for the blitz stop sign",
            "He said: Blitz, sende es.",
            "Die Blitze sind hell.",
            "Die Plätze sind frei.",
            "The pilots stop working.",
            "The bullets stop here.",
            "We need plates, send them.",
            "Call the blitz end zone",
            "Blitz scratch pad",
            "The blitz edition",
        ] {
            assert_eq!(strip_leftover(text, &c), text, "{text}");
        }
    }
}
