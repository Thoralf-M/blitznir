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
    let phrases = || (commands.iter()).flat_map(|c| alternatives(c).map(move |p| (c, p)));
    let words: Vec<&str> = (text.split_whitespace())
        .flat_map(|w| unglue(w, phrases().map(|(_, p)| p)))
        .collect();
    let found = phrases().filter_map(|(c, p)| {
        let want: Vec<&str> = p.split_whitespace().collect();
        let last = *want.last()?;
        [want.len(), want.len() + 1]
            .into_iter()
            .find_map(|k| {
                let tail = words.get(words.len().checked_sub(k)?..)?;
                let said = |(i, w): (usize, &&str)| match want.get(i) {
                    Some(&p) if i == 0 => spelt(w, p),
                    Some(&p) => later(w, p),
                    // the last said again, or the first, a retry cut short
                    // ("…blitz send blitz" when nothing seemed to happen)
                    None => later(w, last) || spelt(w, want[0]),
                };
                let alone =
                    words.len() == k || words[words.len() - k - 1].ends_with(['.', '!', '?', ',']);
                // or run on, unmarked, its words exactly: "…are relevant blitz
                // Send" ended a dictation; "Die Blitze sind" is no "blitz send"
                let exact = letters(tail[0]) == letters(want[0])
                    && (k == want.len()
                        || want.get(1).is_some_and(|w| letters(tail[1]) == letters(w)));
                (want.len() >= 2 && (alone || exact) && tail.iter().enumerate().all(said))
                    .then_some(tail[0])
            })
            .map(|w| (w, c))
    });
    let (first, command) = found.max_by_key(|(w, _)| w.len())?;
    let at = first.as_ptr() as usize - text.as_ptr() as usize;
    let kept = text[..at].trim_end_matches(|c: char| c.is_whitespace() || ",;:-–".contains(c));
    // said more than once, as one does who thinks it was missed: each off
    let kept = match super::fix::find_fix(kept, command) {
        Some((before, again)) if again.is_empty() => before,
        _ => kept.to_string(),
    };
    Some((kept, command.clone()))
}

/// A command run into one word, as a retry said fast is written
/// ("…blitz send Blitzend."), the rest spelt exactly ("Blitzende" stays):
/// its head and the rest, slices of `word`.
fn unglue<'a, 'p>(word: &'a str, phrases: impl Iterator<Item = &'p str>) -> Vec<&'a str> {
    for p in phrases {
        let mut want = p.split_whitespace();
        let (Some(head), Some(next)) = (want.next(), want.next()) else {
            continue;
        };
        let (Some(h), Some(rest)) = (word.get(..head.len()), word.get(head.len()..)) else {
            continue;
        };
        if h.eq_ignore_ascii_case(head) && letters(rest) == letters(next) {
            return vec![h, rest];
        }
    }
    vec![word]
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
            "blitz fix",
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
            (
                "What is running right now. Blitzsend.",
                "What is running right now.",
            ),
        ] {
            assert_eq!(strip_leftover(text, &c), kept, "{text}");
        }
    }

    #[test]
    fn a_command_said_again_run_together_comes_off() {
        // the owner's: "blitz send" missed, then "blitz end" said as one word
        let c = ["blitz send, blitz end".to_string()];
        let t = "What is running right now blitz send blitzend";
        let (kept, command) = leftover_command(t, &c).unwrap();
        assert_eq!(kept, "What is running right now");
        assert_eq!(command, c[0]);
        assert_eq!(strip_leftover("Ein Blitzende.", &c), "Ein Blitzende.");
    }

    #[test]
    fn a_fix_said_again_and_again_all_comes_off() {
        // the owner's dictation, its end three tries at "blitz fix"
        let t = "Ein Test auf Deutsch, and now in English. Blitzfix. Блиц фикс fix. Blitz fix";
        let (kept, command) = leftover_command(t, &commands()).unwrap();
        assert_eq!(kept, "Ein Test auf Deutsch, and now in English.");
        assert_eq!(command, "blitz fix");
        assert_eq!(strip_leftover("Fix it. Блиц фикс.", &commands()), "Fix it.");
        // only whole sentences: "Fix the bug." is no phrase said again
        assert_eq!(
            strip_leftover("Fix the bug. Blitz fix", &commands()),
            "Fix the bug."
        );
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
