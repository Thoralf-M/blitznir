//! `[wake] goto`'s question: which of the numbered places a spoken command
//! means (places.rs). Instructions first, the live list next, the command
//! last, so a server's prompt cache keeps all but the tail; no thinking (it
//! took 2–23 s for the same picks).

use super::fill;
use crate::places::Places;
use serde_json::{Value, json};

pub const GOTO_PROMPT: &str = "\
You map a spoken voice command (English or German, may be misheard by speech \
recognition) to ONE option. The frontmost app is {front}. 'next/previous/first/last \
tab' act on the frontmost window. Speech is often loose or misheard: pick the option \
it most plausibly means. Pick 'none' only if the speech is not a request to go to \
something, to press or scroll, or nothing listed is even loosely related.

Options:
{options}";

/// The request for the option `command` means.
pub fn goto_body(model: &str, places: &Places, command: &str) -> Value {
    let options: Vec<String> = (places.options().into_iter())
        .map(|(id, label)| format!("{id}. {label}"))
        .collect();
    let system = fill(
        GOTO_PROMPT,
        &[("front", &places.front), ("options", &options.join("\n"))],
    );
    json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": format!("Command: \"{command}\"\nAnswer with the option number only.")},
        ],
        "temperature": 0.0,
        "max_tokens": 8 + super::REASONING_HEADROOM,
        "chat_template_kwargs": {"enable_thinking": false},
    })
}

/// The option number in the model's answer, if it is one of the options.
pub fn goto_pick(answer: &str, places: &Places) -> Option<usize> {
    let digits: String = (answer.chars())
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    let id = digits.parse().ok()?;
    places.options().iter().any(|(i, _)| *i == id).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::Place;

    #[test]
    fn the_command_comes_last_and_only_a_listed_number_counts() {
        let p = Places {
            front: "Finder".into(),
            list: vec![Place::App {
                process: "Finder".into(),
                file: "Finder".into(),
            }],
        };
        let b = goto_body("m", &p, "next tab");
        let sys = b["messages"][0]["content"].as_str().unwrap_or_default();
        assert!(sys.contains("frontmost app is Finder") && sys.ends_with("117. app: Finder"));
        assert!(
            b["messages"][1]["content"]
                .as_str()
                .unwrap_or_default()
                .contains("\"next tab\"")
        );
        assert_eq!(goto_pick("117", &p), Some(117));
        assert_eq!(goto_pick("Option 101.", &p), Some(101));
        assert_eq!(goto_pick("118", &p), None);
        assert_eq!(goto_pick("none", &p), None);
    }
}
