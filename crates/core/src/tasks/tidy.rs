//! A dictation a command ended: whether its last words hold a missed try of
//! that command, misheard ("…the mobile run, blitz ascend send ascend",
//! "…not limited, glitzcent dezent"). The model reads the end numbered and
//! names the first word of the try, 0 for none; no thinking. The final pass
//! cuts from there (core's dictation/finish.rs), else falls back to
//! `wake::drop_tries`.

use serde_json::{Value, json};

/// How far before the word the model names its try may start.
const SNAP: usize = 3;

/// The words of the end the model sees.
pub const TIDY_WORDS: usize = 10;

pub const TIDY_PROMPT: &str = "\
A user dictated text by voice and ended it with the voice command \"{command}\". \
Speech recognition often mishears the command, so a missed try of it may sit at the \
end of the text, garbled: \"blitz ascend send ascend\", \"glitzcent dezent\", \
\"blitzent blitzend\". You get the text's last words, numbered. Answer with the \
number of the FIRST word of such a missed try, or 0 if every word belongs to what \
the user meant to write. A word that fits the sentence is never a try.";

/// The request: `text`'s last [`TIDY_WORDS`] words, numbered from 1.
pub fn tidy_body(model: &str, text: &str, command: &str) -> Value {
    let words: Vec<&str> = text.split_whitespace().collect();
    let from = words.len().saturating_sub(TIDY_WORDS);
    let numbered: Vec<String> = (words[from..].iter().enumerate())
        .map(|(i, w)| format!("{}. {w}", i + 1))
        .collect();
    let system = super::fill(TIDY_PROMPT, &[("command", command)]);
    json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": format!("{}\nAnswer with the number only.", numbered.join("\n"))},
        ],
        "temperature": 0.0,
        "max_tokens": 8 + super::REASONING_HEADROOM,
        "chat_template_kwargs": {"enable_thinking": false},
    })
}

/// `text` cut by the model's `answer`: from the word it names on, with the
/// commas and spaces before it. None: no number in range (the caller's
/// rule decides then).
pub fn tidy_cut(text: &str, answer: &str, command: &str) -> Option<String> {
    let digits: String = (answer.chars())
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    let n: usize = digits.parse().ok()?;
    let text = text.trim_end();
    let spans: Vec<usize> = text
        .split_whitespace()
        .map(|w| w.as_ptr() as usize - text.as_ptr() as usize)
        .collect();
    let from = spans.len().saturating_sub(TIDY_WORDS);
    if n == 0 {
        return Some(text.to_string());
    }
    if n > spans.len() - from {
        return None;
    }
    // the model names the try's place, often a word late ("send" for the
    // "blitz" before it): back to its "blitz"-like word, up to SNAP words
    let heads: Vec<&str> = crate::wake::alternatives(command)
        .filter_map(|p| p.split_whitespace().next())
        .collect();
    let named = from + n - 1;
    let words: Vec<&str> = text.split_whitespace().collect();
    let at = (named.saturating_sub(SNAP).max(from)..=named)
        .find(|&i| crate::wake::head_like(words[i], &heads))
        .unwrap_or(named);
    Some(
        text[..spans[at]]
            .trim_end_matches(|c: char| c.is_whitespace() || ",;:-–".contains(c))
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_goes_numbered_and_the_answer_cuts_there() {
        let text = "Try the mobile run, blitz ascend send ascend.";
        let body = tidy_body("m", text, "blitz send");
        let user = body["messages"][1]["content"].as_str().unwrap_or_default();
        assert!(
            user.starts_with("1. Try\n") && user.contains("5. blitz"),
            "{user}"
        );
        assert_eq!(
            tidy_cut(text, "6", "blitz send").as_deref(),
            Some("Try the mobile run")
        );
        assert_eq!(tidy_cut(text, "0", "blitz send").as_deref(), Some(text));
        assert_eq!(
            tidy_cut(text, "9", "blitz send"),
            None,
            "out of range: the rule decides"
        );
        assert_eq!(tidy_cut(text, "none", "blitz send"), None);
    }

    /// Logged dictations, each with the number the model gave for it.
    #[test]
    fn logged_tries_cut_at_their_blitz_and_clean_ends_stay() {
        let cases = [
            (
                "make sure it's complete and works for all the cases and is not limited, glitzcent dezent.",
                "9",
                "make sure it's complete and works for all the cases and is not limited",
            ),
            (
                "No, the volume is still the same. Increase it to 30% roughly, blitzent blitzend",
                "9",
                "No, the volume is still the same. Increase it to 30% roughly",
            ),
            (
                "Open the settings and change the theme, plitz sent.",
                "8",
                "Open the settings and change the theme",
            ),
            (
                "The Blitz was loud yesterday and the music stopped.",
                "0",
                "The Blitz was loud yesterday and the music stopped.",
            ),
        ];
        for (text, answer, want) in cases {
            assert_eq!(
                tidy_cut(text, answer, "blitz send").as_deref(),
                Some(want),
                "{text}"
            );
        }
    }
}
