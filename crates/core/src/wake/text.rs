//! The dictation's text around the phrases: a stop phrase said last or the
//! wake phrase's end heard first taken off, and the speech model's check
//! of a wake phrase the spotter heard.

use super::{
    alternatives,
    sound::{bones, distance, letters, opens, sound},
};
use command::{command, words};
pub use command::{
    command_like, command_start, command_tail, command_tail_loose, command_tail_quiet, drop_tries,
    ends_like, head_like, is_command,
};

mod command;

/// `text` without a stop phrase it ends with (said to end the dictation,
/// and typed with it), nor the commas or spaces before it. Close enough
/// counts: the dictation's model may spell it a little differently, or
/// join its words ("Blitzstopp."), then within a letter.
pub fn strip_tail(text: &str, stop: &str) -> String {
    let letters = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let spans: Vec<(usize, &str)> = text
        .split_whitespace()
        .map(|w| (w.as_ptr() as usize - text.as_ptr() as usize, w))
        .collect();
    for phrase in alternatives(stop) {
        let n = phrase.split_whitespace().count();
        let want = letters(phrase);
        for k in (1..=n.min(spans.len())).rev() {
            let tail = &spans[spans.len() - k..];
            let said: String = tail.iter().map(|(_, w)| letters(w)).collect();
            let near = if k == n {
                (want.chars().count() / 3).max(1)
            } else {
                1
            };
            if distance(&said, &want) <= near {
                let cut = &text[..tail[0].0];
                return cut
                    .trim_end_matches(|c: char| c.is_whitespace() || ",;:-–".contains(c))
                    .to_string();
            }
        }
    }
    text.to_string()
}

/// `text` up to the last of its last four words that starts as `word` does
/// ("blitz"): a command the final pass wrote otherwise than the live text
/// ("Blitzdelete delete."); `text` as it was when none does.
pub fn strip_from(text: &str, word: &str) -> String {
    let head = letters(word);
    let words: Vec<&str> = text.split_whitespace().collect();
    let starts = |w: &&&str| {
        let w = letters(w);
        !head.is_empty() && w.get(..head.len()).is_some_and(|p| distance(p, &head) <= 1)
    };
    let Some(w) = words[words.len().saturating_sub(4)..]
        .iter()
        .rev()
        .find(starts)
    else {
        return text.to_string();
    };
    let at = w.as_ptr() as usize - text.as_ptr() as usize;
    text[..at]
        .trim_end_matches(|c: char| c.is_whitespace() || ",;:-–".contains(c))
        .to_string()
}

/// `text` without the end of the wake phrase it starts with: a dictation
/// the wake phrase started hears from just before the spotter fired, so
/// its first words can be "blitz," or "hey blitz,". Its first letter is
/// then upper case if the text's was.
/// The words `text` starts with that say `setting` (the fewest), as the
/// transcript wrote them: "Hey please," of "Hey please, write a note.", for
/// the dictation the wake phrase starts to take off as heard.
pub fn said_prefix(text: &str, setting: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let most = alternatives(setting)
        .map(|p| p.split_whitespace().count())
        .max()?;
    (1..=most.min(words.len())).find_map(|k| {
        let head = words[..k].join(" ");
        said(&head, setting).then(|| {
            words[..k]
                .iter()
                .map(|w| letters(w))
                .collect::<Vec<_>>()
                .join(" ")
        })
    })
}

/// A phrase said on its own as a dictation's head to take off: all its
/// words, as letters (said_prefix's shortest match left the last word of
/// a three-word phrase).
pub fn heard_whole(text: &str) -> String {
    text.split_whitespace()
        .map(letters)
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn strip_head(text: &str, wake: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    // none found: the dictation began after it, mid-breath ("give me…")
    let mut k = head_words(&words, wake).unwrap_or(0);
    // said again, as one does who thinks the first was missed ("Hey Blitz.
    // Hey Blitz, write…"): each repeat off too, if whole or closed by a
    // mark, so "Hey Blitz, Blitz is fast." keeps its "Blitz"
    while k > 0 {
        let rest = &words[k..];
        match head_words(rest, wake) {
            Some(n) if n >= 2 || rest[n - 1].ends_with(['.', ',', '!', '?', ':', ';']) => k += n,
            _ => break,
        }
    }
    let rest = match k {
        0 => text.to_string(),
        _ => words[k..].join(" "),
    };
    let rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
    // it starts a sentence ("…blitz, give me" came out lowercase), unless
    // its first word has capitals of its own ("iPhone")
    let first = rest.split_whitespace().next().unwrap_or_default();
    let upper = !first.chars().any(char::is_uppercase);
    let mut cs = rest.chars();
    match cs.next() {
        Some(c) if upper => c.to_uppercase().chain(cs).collect(),
        _ => rest.to_string(),
    }
}

/// How many of `words` the wake phrase is: the phrase's last k words, the
/// longest the text starts with of any alternative (the edit phrase,
/// heard whole, outlasts the wake phrase's "blitz"), spelt all but
/// exactly; else two words,
/// the second the phrase's last as written, a mark after it ("Okay
/// Blitz,"). Never by sound: that ate "Hey, let's" of "Hey, let's meet".
fn head_words(words: &[&str], wake: &str) -> Option<usize> {
    let longest = alternatives(wake).filter_map(|phrase| {
        let said: Vec<&str> = phrase.split_whitespace().collect();
        (1..=said.len().min(words.len())).rev().find(|&k| {
            // word by word: run together, "Der Blitz" passed for "hey blitz"
            let close = |(w, p): (&&str, &&str)| {
                let p = letters(p);
                distance(&letters(w), &p) <= (p.chars().count() / 3).max(1)
            };
            words[..k].iter().zip(&said[said.len() - k..]).all(close)
        })
    });
    if let Some(k) = longest.max() {
        return Some(k);
    }
    // the whole phrase run together: "Heblitz." of a live text's first words
    let first = letters(words.first()?);
    if alternatives(wake).any(|p| {
        let joined = letters(p);
        p.contains(' ') && distance(&first, &joined) <= joined.chars().count() / 4
    }) {
        return Some(1);
    }
    // the dictation's own spelling: any word, then the last one as written
    // and a mark after it ("Okay Blitz,"); "Der Blitz hat…" has none
    let last = alternatives(wake).next()?.split_whitespace().last()?;
    let w1 = words.get(1)?;
    let marked = w1.ends_with(['.', ',', '!', '?', ':', ';']);
    (marked && distance(&letters(w1), &letters(last)) <= 1).then_some(2)
}

/// Whether `text`, the dictation model's transcript of the moment the
/// spotter fired, says one of `setting`'s phrases close enough: the second
/// opinion (as Siri's bigger model checks its small one). The spotter took
/// "we played blitz" for "hey blitz" with music on; the transcript did not.
pub fn said(text: &str, setting: &str) -> bool {
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect()
        })
        .filter(|w: &String| !w.is_empty())
        .collect();
    alternatives(setting).any(|phrase| {
        let want: String = phrase
            .chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        let n = phrase.split_whitespace().count();
        // a model may join or split a word: windows one shorter and longer too
        // or its most telling word, by sound: a model that took the speaker
        // for another language still wrote "Blitzend" for "hey blitz"
        let telling = phrase.split_whitespace().max_by_key(|w| w.len()).map(sound);
        let telling = telling
            .filter(|t| t.chars().count() >= 3)
            .is_some_and(|t| words.iter().any(|w| sound(w).contains(&t)));
        let spelt = telling
            || (n.saturating_sub(1).max(1)..=n + 1).any(|k| {
                words
                    .windows(k.min(words.len()).max(1))
                    .any(|w| distance(&w.concat(), &want) <= (want.chars().count() / 3).max(1))
            });
        // or said with an accent the model spelt as another language: by
        // sound, over the whole phrase ("Hej plut!" for "hey blitz")
        let key: String = phrase.split_whitespace().map(sound).collect();
        let sounds = n > 1
            && words.len() >= n
            && words.windows(n).any(|w| {
                let heard: String = w.iter().map(|w| sound(w)).collect();
                distance(&heard, &key) <= (key.chars().count() / 4).max(1)
            });
        spelt || sounds
    })
}

/// [`said`] outside `commands`' phrases: the wake phrase's "blitz" by sound
/// is also every command's first word. A whole utterance re-heard after
/// "…ich habe. Blitz, stopp!" started a recording that ended on the same
/// stop, three times in a row.
/// The phrase said whole, its words in a row ("Hey Blitz, send Anna a
/// note."), counts as ever: only "blitz" alone must not be a command's.
pub fn said_apart(text: &str, setting: &str, commands: &[&str]) -> bool {
    let ws = command::words(text);
    let whole = alternatives(setting).any(|p| {
        let want: Vec<&str> = p.split_whitespace().collect();
        want.len() >= 2
            && ws
                .windows(want.len())
                .any(|w| w.iter().zip(&want).all(|(s, p)| opens(s, p)))
    });
    whole || said(&command_spans(text, commands).0, setting)
}

/// `text`'s words after the first of `setting`'s phrases in it; None: not said.
pub fn after_command(text: &str, setting: &str) -> Option<String> {
    let ws = words(text);
    let (_, found) = command_spans(text, &[setting]);
    found.first().map(|&(i, _, k)| ws[i + k..].join(" "))
}

/// `text` without `commands`' phrases wherever said ("Blitz send. Blitz
/// send."), and which were said, in order: (word index, index in
/// `commands`, words it took).
pub fn command_spans(text: &str, commands: &[&str]) -> (String, Vec<(usize, usize, usize)>) {
    let ws = words(text);
    let mut kept = vec![true; ws.len()];
    let mut found = Vec::new();
    for (c, setting) in commands.iter().enumerate() {
        for p in alternatives(setting) {
            // its words, or fewer run together ("Blitzstopp.")
            for k in 1..=p.split_whitespace().count() {
                for i in 0..(ws.len() + 1).saturating_sub(k) {
                    // a sentence end before or after it only: "Blitz, stopp!" mid-utterance
                    let span: Vec<&str> = ws[i..i + k]
                        .iter()
                        .map(|w| w.trim_end_matches(['.', '!', '?', ',']))
                        .collect();
                    if kept[i..i + k].iter().all(|k| *k) && command(&span, p) {
                        kept[i..i + k].fill(false);
                        found.push((i, c, k));
                    }
                }
            }
        }
    }
    found.sort_unstable();
    let rest: Vec<&str> = ws
        .iter()
        .zip(kept)
        .filter_map(|(w, k)| k.then_some(*w))
        .collect();
    (rest.join(" "), found)
}

/// Whether a short transcript (at most a word more than the phrase) is one
/// of `setting`'s phrases by its bones ([`bones`]), exactly: the owner's
/// "hey blitz" came out as "Эй, плит", "Хей, брит", "Хейбрид", "Hablit" and
/// was thrown out each time though the spotter had heard it right.
pub fn said_accented(text: &str, setting: &str) -> bool {
    let ws = command::words(text);
    alternatives(setting).any(|p| {
        let n = p.split_whitespace().count();
        let want = bones(p);
        n >= 2 && want.chars().count() >= 3 && ws.len() <= n + 1 && {
            // the phrase whole, or its end alone ("the first sentence. Hablit.")
            (1..=ws.len()).any(|k| bones(&ws[ws.len() - k..].concat()) == want)
        }
    })
}

/// [`said_accented`] with no spotter's word for it (an utterance said on
/// its own): the phrase's "hey" heard too, as a word or the start of one
/// ("Hablit.", "Хейплет."); "Blitz." or "Plot." alone is no wake phrase.
pub fn said_accented_alone(text: &str, setting: &str) -> bool {
    let ws = command::words(text);
    let hey = ws.len() >= 2 || hey_first(text);
    hey && said_accented(text, setting)
}

/// Whether `text` opens with a word that may be the wake phrase's "hey"
/// ("Hey", "Hablit", "Эй"): without it, "Komplitz delete.", "Ein Blitz
/// Google Chrom." and "Blitz undo the last command." started dictations.
pub fn hey_first(text: &str) -> bool {
    let ws = command::words(text);
    (ws.first()
        .and_then(|w| w.chars().find(|c| c.is_alphabetic())))
    .is_some_and(|c| "HhХхЭэ".contains(c))
}

/// The spotter's clip of the wake phrase as its last word and more, with
/// no "hey" before it ("Blitzpause.", "Blitz Power."): a go-to's or other
/// command's start, no wake phrase. 5 of a day's 6 spotter hits were.
pub fn end_and_more(text: &str, wake: &str) -> bool {
    // each phrase of two words or more: (its word before the last, its last)
    let pairs: Vec<(String, String)> = (alternatives(wake))
        .filter_map(|p| match p.split_whitespace().collect::<Vec<_>>()[..] {
            [.., a, b] => Some((letters(a), letters(b))),
            _ => None,
        })
        .collect();
    let ws: Vec<String> = words(text).into_iter().map(letters).collect();
    // "hey" (any phrase's word before) right before it, anywhere: "normal
    // reden, hey blitz und dann"
    let hey = |i: usize| {
        i > 0 && (hey_first(&ws[i - 1]) || pairs.iter().any(|(a, _)| opens(&ws[i - 1], a)))
    };
    pairs.iter().any(|(_, end)| {
        let n = end.chars().count();
        ws.iter().enumerate().any(|(i, w)| {
            let head: String = w.chars().take(n).collect();
            let more = w.chars().count() >= n + 2 || i + 1 < ws.len();
            opens(&head, end) && more && !hey(i)
        })
    })
}

/// Whether `text`, a dictation's live transcript, ends with one of
/// `setting`'s phrases all but exactly (one letter off at most): said to
/// end it. The spotter missed a speaker's "all done" the transcript had
/// right; strict, so "well done" is not it. Its words may come joined:
/// Parakeet wrote "Blitz stopp" as "Blitzstopp." and the dictation ran on.
pub fn said_last(text: &str, setting: &str) -> bool {
    let letters = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let words: Vec<&str> = text.split_whitespace().collect();
    alternatives(setting).any(|phrase| {
        let n = phrase.split_whitespace().count().min(words.len());
        (1..=n).any(|k| {
            distance(
                &letters(&words[words.len() - k..].concat()),
                &letters(phrase),
            ) <= 1
        })
    })
}

/// `text` without its last sentence (from the last . ! ? or line break):
/// what the take-back phrase leaves. None when that is over [`LONGEST`]
/// characters: a field without punctuation would go whole.
pub fn drop_last_sentence(text: &str) -> Option<String> {
    let kept = text.trim_end_matches(|c: char| c.is_whitespace() || ",;:-–".contains(c));
    let kept = kept.trim_end_matches(['.', '!', '?', '。', '！', '？']);
    let cut = kept
        .rfind(['.', '!', '?', '。', '！', '？', '\n'])
        .map_or(0, |i| {
            i + kept[i..].chars().next().map_or(1, char::len_utf8)
        });
    (text[cut..].trim().chars().count() <= LONGEST).then(|| text[..cut].to_string())
}

/// The longest sentence the take-back phrase takes back (four lines or so).
pub const LONGEST: usize = 300;

#[cfg(test)]
mod tests;
