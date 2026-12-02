//! A command said on its own or at a dictation's end: its words, close
//! enough, run together or heard doubled.

use crate::wake::{
    alternatives,
    sound::{heard_as, letters, opens, sound},
};

/// Whether an utterance said on its own is a command of `setting`: its
/// words, all of them and no more ("Blitz, send.", "Blitz Ascend."); the
/// first within a letter of the phrase's, the rest `heard_as`. A command is
/// never searched for inside a sentence: Dragon too takes one only between
/// pauses, and every search for one ("scratch pad", "Blitz sent") cut text.
pub fn is_command(utterance: &str, setting: &str) -> bool {
    let words = words(utterance);
    alternatives(setting).any(|p| command(&words, p))
}

/// Whether an utterance said on its own has a command of `settings`'s shape:
/// as many words, the first within a letter of its first, or sounding so.
/// "Blitz end." for "blitz send" is a command missed, not the wake phrase:
/// the wake check's ear for "Blitz…" started a dictation that typed "End".
/// Longer is a wake phrase whose "hey" went missing ("Blitz, write a note.").
pub fn command_like(utterance: &str, settings: &[&str]) -> bool {
    let words = words(utterance);
    let shaped = |p: &&str| {
        let want: Vec<&str> = p.split_whitespace().collect();
        let (Some(said), Some(head)) = (words.first(), want.first()) else {
            return false;
        };
        words.len() == want.len() && want.len() >= 2 && opens(said, head)
    };
    settings
        .iter()
        .flat_map(|s| alternatives(s))
        .any(|p| shaped(&p))
}

/// `text`'s last words when they are a command of `setting` (said after a
/// pause, the end of a dictation): as `strip_tail` takes them back.
pub fn command_tail(text: &str, setting: &str) -> Option<String> {
    tail_command(text, setting, (true, false))
}

/// [`command_tail`] once quiet followed it: a sentence of its own or not
/// (the model wrote "…den Änderungen Blitz sind." over a pause), its first
/// word "blitz" exactly: "…wo die Blitze sind." and a pause pressed Return.
pub fn command_tail_quiet(text: &str, setting: &str) -> Option<String> {
    tail_command(text, setting, (false, false))
}

/// [`command_tail_quiet`] in an edit's instruction, where talk that sounds
/// like the command is rare: a first word "blitz" by ear, or heard doubled.
pub fn command_tail_loose(text: &str, setting: &str) -> Option<String> {
    tail_command(text, setting, (false, true))
}

fn tail_command(text: &str, setting: &str, (own_sentence, loose): (bool, bool)) -> Option<String> {
    let words = words(text);
    alternatives(setting)
        .find_map(|p| {
            // its words, or fewer run together ("…a note. Blitzsend")
            (1..=p.split_whitespace().count()).rev().find_map(|n| {
                let start = words.len().checked_sub(n)?;
                // a sentence of its own: "…say blitz send." is talk about it
                // a comma is not: "I told him, blitz send."
                let own =
                    !own_sentence || start == 0 || words[start - 1].ends_with(['.', '!', '?', '…']);
                let tail = &words[start..];
                let head = p.split_whitespace().next().map(letters);
                let exact = loose || own_sentence || n == 1 || head == Some(letters(tail[0]));
                (own && exact && command(tail, p)).then(|| {
                    tail.iter()
                        .map(|w| letters(w))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
            })
        })
        .or_else(|| loose.then(|| doubled(&words, setting)).flatten())
}

/// A two-word command at the very end heard doubled: its first word with
/// more stuck on, or one garbled word between ("…make it formal. Blitzzent
/// send.", the owner's "…delete everything. A blitz ascend send").
fn doubled(words: &[&str], setting: &str) -> Option<String> {
    alternatives(setting).find_map(|p| {
        let want: Vec<String> = p.split_whitespace().map(letters).collect();
        let [head, last] = want.as_slice() else {
            return None;
        };
        (2..=3).find_map(|m| {
            let start = words.len().checked_sub(m)?;
            let tail = &words[start..];
            let inside = tail[..m - 1].iter().any(|w| w.ends_with(['.', '!', '?']));
            let first = letters(tail[0]);
            let fits = first.starts_with(head.as_str()) && heard_as(tail[m - 1], last);
            (!inside && fits).then(|| {
                tail.iter()
                    .map(|w| letters(w))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
        })
    })
}

pub(super) fn words(text: &str) -> Vec<&str> {
    let real = |w: &&str| w.chars().any(char::is_alphanumeric);
    text.split_whitespace().filter(real).collect()
}

pub(super) fn command(words: &[&str], phrase: &str) -> bool {
    let want: Vec<&str> = phrase.split_whitespace().collect();
    // no sentence end inside ("Blitz. Ende."); a pause ("Blitz... send.") is none
    let ends = |w: &&str| w.ends_with(['.', '!', '?']) && !w.ends_with("..");
    if words.iter().rev().skip(1).any(ends) {
        return false;
    }
    let all: String = words.iter().map(|w| letters(w)).collect();
    if words.len() < want.len() {
        return all == letters(phrase) || joined(&all, &want);
    }
    let Some(head) = want.first().filter(|_| words.len() == want.len()) else {
        return false;
    };
    let heard = |i: usize| {
        let (said, w) = (words[i], want[i]);
        // not "Blitz end." (an s gone into the z): one space from "Blitzend",
        // how "hey blitz" came out. By sound only in Cyrillic ("Дилит" for
        // "delete"): a Latin word's sound alone let "Blitz sound." send
        heard_as(said, w) || (!said.is_ascii() && sound(said) == sound(w))
    };
    opens(words[0], head) && (1..want.len()).all(heard)
}

/// A two-word command run together in one breath: its first word, then one
/// sounding as its second ("Blitzdelit." for "blitz delete" started a
/// dictation as "hey blitz"). "Blitzend", how "hey blitz" came out, is none.
fn joined(all: &str, want: &[&str]) -> bool {
    let [head, second] = want else {
        return false;
    };
    // the first word whole, by letters or sound: one letter off, "blit" and
    // "zend" made "Blitzend" a send
    let (first, rest) = (letters(head), sound(second));
    let starts = |p: &str| p == first || sound(p) == sound(&first);
    (1..all.len())
        .filter(|&k| all.is_char_boundary(k))
        .any(|k| starts(&all[..k]) && !rest.is_empty() && sound(&all[k..]) == rest)
}
