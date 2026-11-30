//! What changed between two versions of a text, word by word, for the eye
//! (a fix's preview), and as keys: Backspaces, then what to type.

use unicode_segmentation::UnicodeSegmentation;

/// A run of the text in a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Same(String),
    /// In the old text only: struck through.
    Gone(String),
    /// In the new text only.
    New(String),
}

/// Past this many token pairs between the common head and tail the middle
/// is shown as gone, then new: the table grows with their product, and a
/// fix's texts are a dictation or a few, far under it.
const MOST: usize = 250_000;

/// `old` to `new` as runs of words, spaces and marks kept, gone and new:
/// a longest common subsequence over Unicode word bounds.
pub fn words(old: &str, new: &str) -> Vec<Part> {
    let a: Vec<&str> = old.split_word_bounds().collect();
    let b: Vec<&str> = new.split_word_bounds().collect();
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = (a[head..].iter().rev())
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (am, bm) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let mut out = vec![Part::Same(a[..head].concat())];
    if am.len() * bm.len() > MOST {
        out.push(Part::Gone(am.concat()));
        out.push(Part::New(bm.concat()));
    } else {
        out.extend(middle(am, bm));
    }
    out.push(Part::Same(a[a.len() - tail..].concat()));
    phrases(merge(out))
}

/// Words a kept run between two changes may hold and still go with them:
/// a rewritten sentence kept its "the", "is", "to" here and there, and the
/// preview read as a struck word and its new one after every word.
const GLUE: usize = 3;

/// Changes joined across short kept runs between them: one struck phrase,
/// then its new one, as a person reads an edit.
fn phrases(parts: Vec<Part>) -> Vec<Part> {
    let words = |s: &str| s.unicode_words().count();
    let changed = |p: &Part| !matches!(p, Part::Same(_));
    let mut out: Vec<Part> = vec![];
    let (mut gone, mut new) = (String::new(), String::new());
    let mut open = false;
    for (i, p) in parts.iter().enumerate() {
        match p {
            Part::Gone(s) => (gone.push_str(s), open = true).1,
            Part::New(s) => (new.push_str(s), open = true).1,
            Part::Same(s) if open && words(s) <= GLUE && parts[i + 1..].iter().any(changed) => {
                gone.push_str(s);
                new.push_str(s);
            }
            Part::Same(s) => {
                flush(&mut out, &mut gone, &mut new);
                open = false;
                out.push(Part::Same(s.clone()));
            }
        }
    }
    flush(&mut out, &mut gone, &mut new);
    out
}

fn flush(out: &mut Vec<Part>, gone: &mut String, new: &mut String) {
    if !gone.is_empty() {
        out.push(Part::Gone(std::mem::take(gone)));
    }
    if !new.is_empty() {
        out.push(Part::New(std::mem::take(new)));
    }
}

/// The LCS table, walked from the start: the longest common run after
/// each pair of positions.
fn middle(a: &[&str], b: &[&str]) -> Vec<Part> {
    let w = b.len() + 1;
    let mut t = vec![0u32; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            t[i * w + j] = match a[i] == b[j] {
                true => t[(i + 1) * w + j + 1] + 1,
                false => t[(i + 1) * w + j].max(t[i * w + j + 1]),
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push(Part::Same(a[i].into()));
            (i, j) = (i + 1, j + 1);
        } else if j < b.len() && (i == a.len() || t[i * w + j + 1] >= t[(i + 1) * w + j]) {
            out.push(Part::New(b[j].into()));
            j += 1;
        } else {
            out.push(Part::Gone(a[i].into()));
            i += 1;
        }
    }
    out
}

/// Runs of one kind joined, empty ones dropped, a gone run before the new
/// one that takes its place.
fn merge(parts: Vec<Part>) -> Vec<Part> {
    let mut out: Vec<Part> = vec![];
    for p in parts {
        match (out.last_mut(), &p) {
            (_, Part::Same(s) | Part::Gone(s) | Part::New(s)) if s.is_empty() => {}
            (Some(Part::Same(a)), Part::Same(s))
            | (Some(Part::Gone(a)), Part::Gone(s))
            | (Some(Part::New(a)), Part::New(s)) => a.push_str(s),
            _ => out.push(p),
        }
    }
    // "a b c" → "a x c" walks as New x, Gone b: read as b struck, then x
    for i in 1..out.len() {
        if matches!((&out[i - 1], &out[i]), (Part::New(_), Part::Gone(_))) {
            out.swap(i - 1, i);
        }
    }
    out
}

/// The keys that turn `old`, just typed before the caret, into `new`: how
/// many Backspaces (one per character as the eye sees it, as
/// [`super::backspaces`] counts), then what to type.
pub fn keys<'a>(old: &str, new: &'a str) -> (usize, &'a str) {
    let same: usize = (old.graphemes(true))
        .zip(new.graphemes(true))
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len())
        .sum();
    (super::backspaces(&old[same..]), &new[same..])
}

#[cfg(test)]
mod tests {
    use super::{Part::*, *};

    #[test]
    fn a_replaced_word_is_struck_then_new() {
        let d = words("We meet on Monday at noon.", "We meet on Tuesday at noon.");
        assert_eq!(
            d,
            vec![
                Same("We meet on ".into()),
                Gone("Monday".into()),
                New("Tuesday".into()),
                Same(" at noon.".into()),
            ]
        );
    }

    #[test]
    fn a_rewritten_sentence_is_struck_whole_then_new_whole() {
        let d = words(
            "Das ist ein Test auf Deutsch. Second one.",
            "This is a test in German. Second one.",
        );
        assert_eq!(
            d,
            vec![
                Gone("Das ist ein Test auf Deutsch".into()),
                New("This is a test in German".into()),
                Same(". Second one.".into()),
            ]
        );
        // a long kept run between two changes stays as it is
        let d = words(
            "One two three four five six seven.",
            "Uno two three four five six siete.",
        );
        assert_eq!(
            d.iter().filter(|p| matches!(p, Same(_))).count(),
            2,
            "{d:?}"
        );
    }

    #[test]
    fn deleting_everything_strikes_it_all() {
        assert_eq!(words("Hello there.", ""), vec![Gone("Hello there.".into())]);
        assert_eq!(words("", "Hi."), vec![New("Hi.".into())]);
        assert_eq!(words("Same.", "Same."), vec![Same("Same.".into())]);
    }

    #[test]
    fn the_last_words_gone() {
        let d = words("one two three four", "one two");
        assert_eq!(d, vec![Same("one two".into()), Gone(" three four".into())]);
    }

    #[test]
    fn keys_keep_the_common_head() {
        assert_eq!(keys("Hello there.", "Hello."), (7, "."));
        assert_eq!(keys("Hello.", ""), (6, ""));
        assert_eq!(keys("a 👍🏽 b", "a 👍🏽 c"), (1, "c"));
        assert_eq!(keys("x", "x"), (0, ""));
    }
}
