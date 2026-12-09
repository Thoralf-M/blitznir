//! The speech model's pure parts (Cohere Transcribe 2): which languages may come out, and word end
//! times from its CTC head by Viterbi forced alignment. The model itself runs in shared's stt/.

/// The languages the model writes, as its `<|xx|>` prompt tokens name them.
pub const LANGUAGES: [&str; 14] = [
    "ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Latin,
    Greek,
    Arabic,
    /// Han and kana: Chinese and Japanese.
    Cjk,
    Hangul,
}

fn script_of_language(code: &str) -> Script {
    match code {
        "el" => Script::Greek,
        "ar" => Script::Arabic,
        "ja" | "zh" => Script::Cjk,
        "ko" => Script::Hangul,
        _ => Script::Latin,
    }
}

fn script_of_letter(c: char) -> Option<Script> {
    match c as u32 {
        0x41..=0x24F | 0x1E00..=0x1EFF => Some(Script::Latin),
        0x370..=0x3FF | 0x1F00..=0x1FFF => Some(Script::Greek),
        0x600..=0x6FF | 0x750..=0x77F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => Some(Script::Arabic),
        0x3040..=0x30FF
        | 0x31F0..=0x31FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF66..=0xFF9F
        | 0x20000..=0x2FA1F => Some(Script::Cjk),
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => Some(Script::Hangul),
        _ => None,
    }
}

/// Every letter of `text` is in a script one of `languages` is written in. With the language
/// left to the model, a grunt came out as Japanese "うん。" (23 of 1168 of the owner's clips):
/// such text is dropped.
pub fn fits(text: &str, languages: &[String]) -> bool {
    let allowed: Vec<Script> = languages.iter().map(|l| script_of_language(l)).collect();
    text.chars()
        .filter(|c| c.is_alphabetic())
        .all(|c| script_of_letter(c).is_some_and(|s| allowed.contains(&s)))
}

/// Unicode's combining marks (category M) in the blocks Latin, Greek and Cyrillic text uses:
/// kept like letters, as the reference keeps every category but punctuation, symbols, other.
fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// The text as the CTC head's vocabulary spells it (Transformers' Cohere ASR v2 processor,
/// after NFKC): case folded, no punctuation, symbols or control characters, single spaces. A
/// decimal point stays between digits; `spaces` false (a tokenizer piece): no spaces, every
/// decimal point stays.
pub fn ctc_text(text: &str, spaces: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_whitespace() {
            if spaces && !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        if c.is_control() {
            continue;
        }
        if !c.is_alphanumeric() && !is_mark(c) {
            let digits = i > 0
                && i + 1 < chars.len()
                && chars[i - 1].is_numeric()
                && chars[i + 1].is_numeric();
            if matches!(c, '.' | '\u{66B}') && (digits || !spaces) {
                out.push('.');
            }
            continue;
        }
        // Python's casefold: to_lowercase plus the folds that differ from it
        for l in c.to_lowercase() {
            match l {
                'ß' => out.push_str("ss"),
                'ς' => out.push('σ'),
                l => out.push(l),
            }
        }
    }
    out.trim().to_string()
}

/// For each target (a CTC label index; `blank` is the blank's), the frame after its last frame
/// on the best path through `logits` (frames × labels, row-major); None when the frames are too
/// few. Each frame's own constant drops out of the comparison, so raw logits do.
pub fn ctc_ends(
    logits: &[f32],
    labels: usize,
    targets: &[usize],
    blank: usize,
) -> Option<Vec<usize>> {
    let frames = logits.len() / labels.max(1);
    if targets.is_empty() || frames == 0 {
        return (targets.is_empty()).then(Vec::new);
    }
    // states: blank, t0, blank, t1, …, blank
    let states = 2 * targets.len() + 1;
    let label = |s: usize| {
        if s.is_multiple_of(2) {
            blank
        } else {
            targets[s / 2]
        }
    };
    let skip = |s: usize| s >= 2 && s % 2 == 1 && targets[s / 2] != targets[s / 2 - 1];
    let mut prev = vec![f32::NEG_INFINITY; states];
    prev[0] = logits[blank];
    prev[1] = logits[label(1)];
    let mut back = vec![0_u8; frames * states];
    for f in 1..frames {
        let row = &logits[f * labels..(f + 1) * labels];
        let mut cur = vec![f32::NEG_INFINITY; states];
        for s in 0..states {
            let mut best = (prev[s], 0);
            if s >= 1 && prev[s - 1] > best.0 {
                best = (prev[s - 1], 1);
            }
            if skip(s) && prev[s - 2] > best.0 {
                best = (prev[s - 2], 2);
            }
            cur[s] = best.0 + row[label(s)];
            back[f * states + s] = best.1;
        }
        prev = cur;
    }
    let mut s = if prev[states - 1] >= prev[states - 2] {
        states - 1
    } else {
        states - 2
    };
    if !prev[s].is_finite() {
        return None;
    }
    let mut ends = vec![0; targets.len()];
    for f in (0..frames).rev() {
        if s % 2 == 1 && ends[s / 2] == 0 {
            ends[s / 2] = f + 1;
        }
        s -= usize::from(back[f * states + s]);
    }
    Some(ends)
}

#[cfg(test)]
mod tests;
