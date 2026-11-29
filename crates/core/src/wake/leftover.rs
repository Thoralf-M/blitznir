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
    leftover_command(text, commands).map_or_else(|| text.to_string(), |(kept, _)| kept)
}

/// [`strip_leftover`], and which of `commands` came off: what the dictation
/// then does, as a command said at its end would (its cut and deed go
/// together; a "blitz send" only the final pass caught sent nothing).
pub fn leftover_command(text: &str, commands: &[String]) -> Option<(String, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let phrases = (commands.iter()).flat_map(|c| alternatives(c).map(move |p| (c, p)));
    let found = phrases.filter_map(|(c, p)| {
        let want: Vec<&str> = p.split_whitespace().collect();
        let last = *want.last()?;
        [want.len(), want.len() + 1]
            .into_iter()
            .find_map(|k| {
                let tail = words.get(words.len().checked_sub(k)?..)?;
                let said = |(i, w): (usize, &&str)| match want.get(i) {
                    Some(&p) if i == 0 => spelt(w, p),
                    Some(&p) => later(w, p),
                    None => later(w, last), // the last said again
                };
                let alone =
                    words.len() == k || words[words.len() - k - 1].ends_with(['.', '!', '?', ',']);
                // or run on, unmarked, its words exactly: "…are relevant blitz
                // Send" ended a dictation; "Die Blitze sind" is no "blitz send"
                let exact = k == want.len() && letters(tail[0]) == letters(want[0]);
                (want.len() >= 2 && (alone || exact) && tail.iter().enumerate().all(said))
                    .then_some(tail[0])
            })
            .map(|w| (w, c))
    });
    let (first, command) = found.max_by_key(|(w, _)| w.len())?;
    let at = first.as_ptr() as usize - text.as_ptr() as usize;
    let kept = text[..at].trim_end_matches(|c: char| c.is_whitespace() || ",;:-–".contains(c));
    Some((kept.to_string(), command.clone()))
}

/// A command's later word: as an accent leaves it, by sound in Cyrillic, or
/// said twice and written as one ("SendSend").
fn later(said: &str, want: &str) -> bool {
    let w = letters(said);
    let half = w.len().is_multiple_of(2).then(|| w.split_at(w.len() / 2));
    let twice = half.is_some_and(|(a, b)| a == b && heard_as(a, want));
    twice || heard_as(said, want) || (!said.is_ascii() && sound(said) == sound(want))
}

/// A command's first word as written, not as it sounds (but in Cyrillic).
pub fn spelt(said: &str, head: &str) -> bool {
    let (s, h) = (letters(said), letters(head));
    !s.is_empty() && (distance(&s, &h) <= 1 || (!said.is_ascii() && sound(&s) == sound(&h)))
}

#[cfg(test)]
mod tests {
    use super::{leftover_command, strip_leftover};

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
            (
                "run the ones that are relevant blitz Send",
                "run the ones that are relevant",
            ),
            (
                "So I don't know what's left blitz SendSend",
                "So I don't know what's left",
            ),
        ] {
            assert_eq!(strip_leftover(text, &c), kept, "{text}");
        }
    }

    #[test]
    fn it_says_which_command_came_off() {
        let c = commands();
        let (kept, command) = leftover_command("Test one, two. Blitz send.", &c).unwrap();
        assert_eq!(
            (kept.as_str(), command.as_str()),
            ("Test one, two.", "blitz send")
        );
        let scratch = leftover_command("A note. Blitz delete.", &c).unwrap().1;
        assert_eq!(
            scratch, "blitz scratch, blitz delete",
            "the setting, all its phrases"
        );
        assert_eq!(leftover_command("The blitz was over.", &c), None);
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
            "Die Blitze sind",
            "We had a blitz edition",
            "I like the blitz sense",
        ] {
            assert_eq!(strip_leftover(text, &c), text, "{text}");
        }
    }
}
