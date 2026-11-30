//! `[wake] fix`: the text Blitznir typed, edited as a dictated instruction
//! says ("delete the last 10 words", "the part about X, I meant Y"). The
//! whole text comes back, which the preview compares with what is there.

use crate::llm::MAX_TOKENS_CEILING;
use serde_json::{Value, json};

pub const FIX_PROMPT: &str = "\
Rewrite the TEXT so that it follows the INSTRUCTION. Both were dictated; the \
instruction is never part of the text. Apply the instruction fully (it may \
delete, replace, rewrite or translate parts), and copy every part it does \
not mention unchanged.

Output ONLY the resulting text. If nothing is left, output exactly [EMPTY].

INSTRUCTION:
{instruction}

TEXT:
{text}";

/// What the model answers for a text it deleted whole: an empty answer is
/// one it never gave (the stream reports "the model returned nothing").
const EMPTY: &str = "[EMPTY]";

/// The request for `text` edited by `instruction`; `again`: a retry,
/// sampled (near-greedy, Inkling echoed one instruction 8 of 8 times).
pub fn fix_body(model: &str, text: &str, instruction: &str, again: bool) -> Value {
    let ask = FIX_PROMPT
        .replace("{instruction}", instruction.trim())
        .replace("{text}", text);
    json!({
        "model": model,
        "messages": [{"role": "user", "content": ask}],
        // an edit to the letter: anything but the asked change is a fault
        "temperature": if again { 0.7 } else { 0.1 },
        "top_p": 0.9,
        "max_tokens": tokens(text),
        "chat_template_kwargs": {"enable_thinking": false},
    })
}

/// The answer's budget: about the text again (a token is 2 to 4
/// characters; Cyrillic the fewest), and the tasks' reasoning headroom for
/// a model that thinks anyway (Inkling, the owner's): enough for a clear
/// instruction, one cap and no second try with 16k (a vague one took 8.6k
/// chars of thinking and a minute).
fn tokens(text: &str) -> usize {
    MAX_TOKENS_CEILING.min(64 + text.chars().count() * 2 / 3 + super::REASONING_HEADROOM)
}

/// The edited text from the model's `answer` to a fix of `typed`: empty
/// for [`EMPTY`]; else with the space `typed` started with (a dictation
/// after another typed its own), which the model drops.
pub fn fix_result(typed: &str, answer: &str) -> String {
    let answer = answer.trim();
    if answer == EMPTY || answer.is_empty() {
        return String::new();
    }
    let lead = &typed[..typed.len() - typed.trim_start().len()];
    format!("{lead}{answer}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::tests::{block, prompts_md};

    #[test]
    fn the_prompt_is_verbatim_and_filled() {
        assert_eq!(FIX_PROMPT, block(&prompts_md(), "## Fix", "```text", 0));
        let body = fix_body("m", "Hello there.", " delete the last word ", false);
        let ask = body["messages"][0]["content"].as_str().unwrap();
        assert!(ask.ends_with("INSTRUCTION:\ndelete the last word\n\nTEXT:\nHello there."));
        assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
        // about the text again plus the reasoning headroom: 12 chars, 72 + 2048
        assert_eq!(body["max_tokens"], 72 + 2048);
    }

    #[test]
    fn an_empty_answer_is_an_empty_text() {
        assert_eq!(fix_result("Hello.", "[EMPTY]"), "");
        assert_eq!(fix_result(" Hello there.", "Hello."), " Hello.");
        assert_eq!(fix_result("Hello there.", " Hi there. \n"), "Hi there.");
    }
}
