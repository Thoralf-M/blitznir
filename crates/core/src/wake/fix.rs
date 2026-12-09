//! `[wake] fix`: its phrase at an utterance's start, the instruction after
//! it, and the words that answer the preview of what the model made of it.

use super::{
    alternatives,
    sound::{distance, latin},
};

/// Said alone while a fix's preview shows: apply it. Unlike "cancel" in
/// sound, and rare as a whole utterance in a dictation.
pub const CONFIRM: &str = "confirm, blitz confirm";
/// Said alone while a fix's preview shows: drop it.
pub const CANCEL: &str = "cancel, blitz cancel";

/// Where `text` last says one of `setting`'s phrases: the text before it
/// (commas and spaces before it off, and the phrase said alone just before
/// it: "Blitz fix. Blitz fix, …"), and the instruction after it ("" for the
/// phrase alone, or only its words again: "Блиц фикс fix"). A phrase is one
/// to three words whose [`key`]s, run together, are within a letter of its
/// own: "Bits edit", "Blitzedith", "Глиц фикс", "blitzfix"; "the blitz
/// fixture", "Blitz fixes", "edit the file" are two off or more. Loose on
/// purpose: a fix only shows a preview, and "cancel" drops one heard wrongly
/// ("Blitz six, …" is one). The last one counts: a retry follows a miss.
pub fn find_fix(text: &str, setting: &str) -> Option<(String, String)> {
    let words: Vec<(usize, &str, String)> = (text.split_whitespace())
        .map(|w| (w.as_ptr() as usize - text.as_ptr() as usize, w, key(w)))
        .filter(|w| !w.2.is_empty())
        .collect();
    let phrases: Vec<String> = alternatives(setting).map(key).collect();
    let near = |said: &[(usize, &str, String)]| {
        let said = squash(&said.iter().map(|w| w.2.as_str()).collect::<String>());
        phrases
            .iter()
            .any(|p| distance(&said, p) <= p.chars().count() / 6)
    };
    let (i, n) = (0..words.len()).rev().find_map(|i| {
        let n = (1..=3).find(|&n| i + n <= words.len() && near(&words[i..i + n]))?;
        Some((i, n))
    })?;
    let (at, last) = (words[i + n - 1].0, words[i + n - 1].1);
    let rest = text[at + last.len()..].trim_start_matches(|c: char| !c.is_alphanumeric());
    let instruction = match bare(rest, setting) {
        true => String::new(),
        false => rest.trim_end().to_string(),
    };
    let kept =
        text[..words[i].0].trim_end_matches(|c: char| c.is_whitespace() || ",;:-–".contains(c));
    let kept = match find_fix(kept, setting) {
        Some((before, again)) if again.is_empty() => before,
        _ => kept.to_string(),
    };
    Some((kept, instruction))
}

/// [`find_fix`] from the first phrase on: the text before it, and every
/// part after it, the phrase said again taken out ("…Blitz edit translate
/// it, blitz edit to English" is "translate it to English"). A dictation's
/// split: the phrase said again while its instruction is dictated never
/// moves what stays in the field.
pub fn split_fix(text: &str, setting: &str) -> Option<(String, String)> {
    let (mut kept, last) = find_fix(text, setting)?;
    let mut parts = vec![last];
    while let Some((before, part)) = find_fix(&kept, setting) {
        parts.push(part);
        kept = before;
    }
    let parts: Vec<String> = (parts.into_iter().rev())
        .filter(|p| !p.is_empty())
        .collect();
    Some((kept, parts.join(" ")))
}

/// The instruction after `setting`'s phrase said alone at `text`'s start:
/// an utterance of its own ("Blitz fix, delete the last word"), or None.
/// One short word before it is a breath the model wrote ("Ein Blitz-Edit?",
/// "And blitz edit."), as [`is_command`](super::is_command) takes it; a
/// sentence of its own before it ("Ja. Blitz edit.") is not.
pub fn fix_instruction(text: &str, setting: &str) -> Option<String> {
    let breath = |kept: &str| {
        !kept.contains(char::is_whitespace)
            && super::sound::letters(kept).chars().count() <= 4
            && !kept.ends_with(['.', '!', '?'])
            && !super::hey_first(text)
    };
    find_fix(text, setting)
        .filter(|(kept, _)| kept.is_empty() || breath(kept))
        .map(|(_, instruction)| instruction)
}

/// Whether `text` is only words of `setting`'s phrases (or nothing): the
/// phrase or its start said, no instruction yet (a live decode had just
/// "Blitz" for a moment).
pub fn phrase_only(text: &str, setting: &str) -> bool {
    bare(text, setting)
}

/// Whether `rest` is only words of `setting`'s phrases (or nothing): the
/// phrase's last word said again, no instruction.
fn bare(rest: &str, setting: &str) -> bool {
    let ours: Vec<String> = alternatives(setting)
        .flat_map(str::split_whitespace)
        .map(key)
        .collect();
    rest.split_whitespace()
        .map(key)
        .all(|w| w.is_empty() || ours.contains(&w))
}

/// A word spelt as it sounds, so the speech model's spellings of one word
/// meet: in Latin letters (Cyrillic transliterated), lower case, letters
/// and digits only, z/tz/ts as s, c/ck/q as k, x as ks, w as v, y as i,
/// doubles once: "Блиц", "Blitz", "blits" are all "blis".
fn key(word: &str) -> String {
    let latin: String = (word.chars())
        .flat_map(char::to_lowercase)
        .map(latin)
        .collect::<String>()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    let mut s = latin;
    for (from, to) in [("tz", "s"), ("ts", "s"), ("z", "s"), ("ck", "k")] {
        s = s.replace(from, to);
    }
    for (from, to) in [("c", "k"), ("q", "k"), ("x", "ks"), ("w", "v"), ("y", "i")] {
        s = s.replace(from, to);
    }
    squash(&s)
}

/// `s` with each run of one letter as one.
fn squash(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// Whether a field's text before the caret ends in what Blitznir typed,
/// any space as a space: web fields show a typed space as a no-break one,
/// and a line end as "\r\n" or "\n". Char for char, so Backspace counts
/// hold. Err: how many chars matched from the end, for the log.
pub fn shows(field: &str, ours: &str) -> Result<(), usize> {
    let norm = |c: char| if c.is_whitespace() { ' ' } else { c };
    let field = field.replace("\r\n", "\n");
    let mut f = field.chars().rev().map(norm);
    for (n, o) in ours.chars().rev().map(norm).enumerate() {
        if f.next() != Some(o) {
            return Err(n);
        }
    }
    Ok(())
}

/// What Blitznir typed into a field, `text` just now: with `prev`, what it
/// typed there before, when the field shows both in a row (only space
/// between); else `text` alone. `field`: the field's text up to the caret,
/// None when it will not say (then only the last dictation counts).
pub fn ours_in(field: Option<&str>, prev: Option<&str>, text: &str) -> String {
    let (Some(field), Some(prev)) = (field, prev.map(str::trim_end)) else {
        return text.to_string();
    };
    let Some(before) = field.strip_suffix(text) else {
        return text.to_string();
    };
    let head = before.trim_end();
    match head.strip_suffix(prev) {
        Some(rest) if !prev.is_empty() => field[rest.len()..].to_string(),
        _ => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phrase_said_again_in_its_instruction_keeps_the_split() {
        let (kept, said) = split_fix(
            "Hello there. Blitz edit translate it, blitz edit to English",
            "blitz edit",
        )
        .unwrap();
        assert_eq!(kept, "Hello there.");
        assert_eq!(said, "translate it to English");
        assert_eq!(split_fix("No phrase here", "blitz edit"), None);
    }

    #[test]
    fn a_field_shows_ours_whatever_its_spaces() {
        assert_eq!(
            shows("Hi. Das\u{a0}ist ein Test", "Das ist ein Test"),
            Ok(())
        );
        assert_eq!(shows("a\r\nb c", "a\nb c"), Ok(()));
        assert_eq!(shows("Das ist ein Tst", "ein Test"), Err(2));
    }
    use crate::wake::is_command;

    const FIX: &str = "blitz fix";

    fn fix(t: &str) -> Option<(String, String)> {
        find_fix(t, &crate::config::Wake::default().fix_in_dictation())
    }

    #[test]
    fn the_phrase_as_the_speech_model_wrote_it_opens_a_fix() {
        // the owner's own takes of "blitz fix", said alone
        for t in [
            "Блиц фикс",
            "blitzfix",
            "Блиц фикс fix",
            "Blitz fix.",
            "Глиц фикс",
            "Блиц, fix",
            "Blitz, fix.",
            "Блицфикс.",
        ] {
            assert_eq!(fix_instruction(t, FIX).as_deref(), Some(""), "{t}");
        }
    }

    #[test]
    fn a_breath_word_before_the_phrase_still_opens_a_fix() {
        // Cohere's takes of the owner's "blitz edit" alone
        let edit = "blitz edit";
        for t in ["Ein Blitz-Edit?", "Ein Blitz-Edit.", "And blitz edit."] {
            assert_eq!(fix_instruction(t, edit).as_deref(), Some(""), "{t}");
        }
        for t in [
            "Ja. Blitz edit.",
            "Then I said blitz edit.",
            "Hey blitz, edit the file",
        ] {
            assert_eq!(fix_instruction(t, edit), None, "{t}");
        }
    }

    #[test]
    fn the_rest_of_the_utterance_is_the_instruction() {
        let cases = [
            (
                "Blitz fix, delete the last 10 words.",
                "delete the last 10 words.",
            ),
            ("Блиц фикс delete everything", "delete everything"),
            (
                "blitzfix the part mentioning Monday, I meant Tuesday",
                "the part mentioning Monday, I meant Tuesday",
            ),
            ("Blitz fix. Fix the typo.", "Fix the typo."),
            ("Blitz fix. Blitz fix, delete it", "delete it"),
        ];
        for (t, want) in cases {
            assert_eq!(fix_instruction(t, FIX).as_deref(), Some(want), "{t}");
        }
    }

    #[test]
    fn a_dictation_can_say_the_phrase_and_its_instruction() {
        let cases = [
            // the owner's dictations, said on without a pause
            (
                "Das ist ein Test auf Deutsch. The second sentence is in English. \
                 Blitz edit. Makes a first sentence also in English",
                "Das ist ein Test auf Deutsch. The second sentence is in English.",
                "Makes a first sentence also in English",
            ),
            (
                "Und das ist ein Test. And now in English. Blitzfix translates the first sentence",
                "Und das ist ein Test. And now in English.",
                "translates the first sentence",
            ),
            (
                "A note, Блиц фикс delete the last word.",
                "A note",
                "delete the last word.",
            ),
            (
                "A note blitz fix delete the note",
                "A note",
                "delete the note",
            ),
            ("Blitz fix, delete everything.", "", "delete everything."),
            // its transcripts in the replayed recordings (scripts/edit-audio)
            (
                "Wir treffen uns morgen früh im Büro. Blitz Edith übersetze den ersten Satz",
                "Wir treffen uns morgen früh im Büro.",
                "übersetze den ersten Satz",
            ),
            (
                "Das Wetter ist heute schön und Blitzedith. Translate the sentence to English",
                "Das Wetter ist heute schön und",
                "Translate the sentence to English",
            ),
            (
                "Ein Test. Bits edit, translate it",
                "Ein Test.",
                "translate it",
            ),
            // a miss, then the retry: the retry counts
            (
                "Moved to Thursday blitz edit. Blitz Edit add that it starts after lunch",
                "Moved to Thursday",
                "add that it starts after lunch",
            ),
        ];
        for (t, kept, instruction) in cases {
            let want = Some((kept.to_string(), instruction.to_string()));
            assert_eq!(fix(t), want, "{t}");
        }
        // said alone twice at the end (its instruction the next utterance):
        // both tries are the tail
        assert_eq!(
            fix("Lunch is at noon, blitz fix. Blitzfix"),
            Some(("Lunch is at noon".into(), String::new()))
        );
        // heard live, before its instruction comes
        assert_eq!(
            fix("Ein Test. Blitz edit."),
            Some(("Ein Test.".into(), String::new()))
        );
    }

    #[test]
    fn talk_opens_no_fix() {
        for t in [
            "Фикс",
            "Fix.",
            "fix the bug",
            "the blitz fixture is broken",
            "Blitzfixture.",
            "Blitz fixed it.",
            "Blitz fixes the text automatically.",
            "I need to edit this file before lunch.",
            "We need a quick fix for this bug, then we edit the docs.",
            "This edit is fine, the fix is ready.",
            "Please edit the list, fix the typos, and send it.",
            "Blitz is fast. Der Blitz hat eingeschlagen.",
            "",
        ] {
            assert_eq!(fix(t), None, "{t}");
        }
        assert_eq!(find_fix("Blitz fix.", ""), None, "off");
    }

    #[test]
    fn confirm_and_cancel_are_whole_utterances() {
        for t in ["Confirm.", "confirm", "Blitz, confirm.", "Конфирм."] {
            assert!(is_command(t, CONFIRM), "{t}");
            assert!(!is_command(t, CANCEL), "{t}");
        }
        for t in ["Cancel.", "cancel", "Blitz cancel."] {
            assert!(is_command(t, CANCEL), "{t}");
            assert!(!is_command(t, CONFIRM), "{t}");
        }
        for t in ["Confirmed.", "Please confirm.", "Cancel it.", "Cancelled."] {
            assert!(!is_command(t, CONFIRM) && !is_command(t, CANCEL), "{t}");
        }
    }

    /// Mid-dictation, the phrase is the live text's end, nothing after it
    /// yet: found, with an empty instruction (hands-free opens the box then).
    #[test]
    fn the_phrase_at_the_live_text_end_is_found_before_its_instruction() {
        let found = super::split_fix("Das ist ein Test. Blitz Edit", "blitz edit, blitz fix");
        assert_eq!(found, Some(("Das ist ein Test.".into(), String::new())));
    }

    #[test]
    fn the_phrase_or_its_start_alone_is_no_instruction() {
        let only = |live| super::phrase_only(live, "blitz edit, blitz fix");
        assert!(only("Blitz "));
        assert!(only("Blitz Edit."));
        assert!(only(""));
        assert!(!only("Blitz edit translate this"));
        assert!(!only("translate"));
    }

    #[test]
    fn what_was_typed_in_a_row_counts_together() {
        let f = Some("Dear Sam, Hello there. How are you?");
        assert_eq!(
            ours_in(f, Some("Hello there."), "How are you?"),
            "Hello there. How are you?"
        );
        // something typed between: only the last dictation is ours for sure
        let f = Some("Hello there. Hm How are you?");
        assert_eq!(
            ours_in(f, Some("Hello there."), "How are you?"),
            "How are you?"
        );
        assert_eq!(ours_in(None, Some("Hello."), "Bye."), "Bye.");
        assert_eq!(ours_in(Some("x Bye."), None, "Bye."), "Bye.");
    }
}
