//! The SSE lines of a streamed chat completion, and whether what they add
//! up to is a whole answer. Only a whole one may reach the user's selection:
//! a cut-off rewrite pasted over it replaces text the clipboard no longer has.

use crate::{Error, Result, tasks};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

/// One SSE line.
#[derive(Debug, PartialEq)]
pub(super) enum Line {
    Skip,
    Done,
    Delta {
        content: String,
        reasoning: String,
        /// Set on the last chunk: "stop", "length", …
        finish: Option<String>,
    },
    /// An error the server sent inside the stream, after its 200.
    Failed(String),
}

pub(super) fn parse_line(raw: &str) -> Line {
    let Some(data) = raw.trim().strip_prefix("data:") else {
        return Line::Skip;
    };
    let data = data.trim();
    if data == "[DONE]" {
        return Line::Done;
    }
    let Ok(v) = serde_json::from_str::<Value>(data) else {
        return Line::Skip;
    };
    if !v["error"].is_null() {
        return Line::Failed(error_message(&v).unwrap_or_else(|| v["error"].to_string()));
    }
    let choice = &v["choices"][0];
    let text = |k: &str| choice["delta"][k].as_str().unwrap_or_default().to_string();
    // llama.cpp / LM Studio say reasoning_content, oMLX says reasoning
    let reasoning = [text("reasoning_content"), text("reasoning")]
        .into_iter()
        .find(|s| !s.is_empty());
    Line::Delta {
        content: text("content"),
        reasoning: reasoning.unwrap_or_default(),
        finish: choice["finish_reason"].as_str().map(str::to_owned),
    }
}

/// `{"error": {"message": …}}` or `{"error": "…"}`: the server's own words.
pub(super) fn error_message(v: &Value) -> Option<String> {
    let e = &v["error"];
    e["message"]
        .as_str()
        .or_else(|| e.as_str())
        .map(str::to_owned)
}

/// The fence's whole line, whatever language it names (c++, c#,
/// objective-c); in a fence of one line, its letters ("```json{…}```").
static FENCE_OPEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^```(?:[^\n`]*\n|[a-zA-Z]*)").expect("constant regex"));
static FENCE_CLOSE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\n?```$").expect("constant regex"));

/// Strip the wrappers a chat model likes to put around a bare answer: a code
/// fence, then one pair of the SAME quote character.
pub(super) fn strip_wrappers(text: &str) -> String {
    let mut text = text.trim().to_string();
    if text.starts_with("```") {
        let open = FENCE_OPEN.replace(&text, "").into_owned();
        text = FENCE_CLOSE.replace(&open, "").trim().to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    if let [first, .., last] = chars[..]
        && first == last
        && "\"'“”".contains(first)
    {
        return chars[1..chars.len() - 1]
            .iter()
            .collect::<String>()
            .trim()
            .to_string();
    }
    text
}

/// How one streamed attempt ended.
#[derive(Debug, PartialEq)]
pub(super) enum Ended {
    /// "stop", or no finish_reason and a proper [DONE].
    Whole,
    /// "length": the token budget ran out mid-answer.
    Budget,
    /// An error in the stream, another finish_reason, or no [DONE].
    Broken(String),
    /// Its reasoning repeated itself ([`super::looping::Watch`]): dropped.
    Looped,
    /// The user stopped its thinking: dropped, to answer from the trace.
    Stopped,
}

/// The stream's last finish_reason, and whether [DONE] came.
pub(super) fn ended(finish: Option<&str>, done: bool) -> Ended {
    match finish {
        Some("stop") => Ended::Whole,
        None if done => Ended::Whole,
        Some("length") => Ended::Budget,
        None => Ended::Broken("the stream ended before the answer did".into()),
        Some(other) => Ended::Broken(format!("the model stopped early ({other})")),
    }
}

/// Turns `body` into the next try for an answer that ran out of tokens, or
/// false when none is left: first `ceiling` as budget, then — if it was
/// asked to think — the same without thinking, `reasoning` (the starved
/// try's) in its system message as notes ([`tasks::add_notes`]). A trace
/// that `looped` (or was stopped) skips the budget: more of it cannot end a loop.
/// Qwen-style reasoners loop ("Wait, I'll check…") past any budget:
/// Sage-A1.5 on one chat question filled 8192 tokens in 7 of 8 runs at
/// every reasoning_effort, its last 4000 chars repeating earlier text.
/// An answer without thinking beats an error.
pub(super) fn escalate(body: &mut Value, reasoning: &str, looped: bool, ceiling: usize) -> bool {
    let budget = body["max_tokens"].as_u64().unwrap_or(0) as usize;
    let n = reasoning.chars().count();
    if !looped && budget < ceiling {
        log::warn!(
            "no answer at max_tokens={budget} ({n} chars of reasoning) — retrying with max_tokens={ceiling}"
        );
        body["max_tokens"] = ceiling.into();
        return true;
    }
    if body["chat_template_kwargs"]["enable_thinking"] == true {
        let why = if looped { "looped" } else { "still thinking" };
        log::warn!("{why} at max_tokens={budget} ({n} chars) — answering without thinking");
        body["chat_template_kwargs"]["enable_thinking"] = false.into();
        if !reasoning.trim().is_empty() {
            tasks::add_notes(body, super::looping::unlooped(reasoning));
        }
        return true;
    }
    false
}

/// One attempt's result.
pub(super) struct Attempt {
    /// Unwrapped, as its task wants it.
    pub content: String,
    /// The reasoning, as the model wrote it.
    pub reasoning: String,
    pub ended: Ended,
}

impl Attempt {
    /// Out of tokens: cut off, reasoned without answering, or looped. Worth
    /// a retry ([`escalate`]).
    pub fn starved(&self) -> bool {
        matches!(self.ended, Ended::Budget | Ended::Looped | Ended::Stopped)
            || (self.ended == Ended::Whole && self.content.is_empty() && !self.reasoning.is_empty())
    }

    /// The answer, only when it is whole and not empty; `budget` was its
    /// max_tokens. `asked`: the request asked for reasoning (`[llm]
    /// chat_reasoning`), so the advice is to turn that off, not to change
    /// a model that only did as asked.
    pub fn answer(self, budget: usize, asked: bool) -> Result<String> {
        let n = self.reasoning.chars().count();
        let fix = if asked {
            "it thought too long: turn off Think, next to the model ([llm] chat_reasoning)"
        } else {
            "pick a model that does not reason"
        };
        match self.ended {
            Ended::Broken(why) => Err(Error::Llm(why)),
            Ended::Stopped => Err(Error::Llm(format!(
                "the thinking was stopped ({n} chars) and the model gave no answer"
            ))),
            Ended::Looped => Err(Error::Llm(format!(
                "the reasoning went round in circles ({n} chars) and was stopped; {fix}"
            ))),
            Ended::Budget if n > 0 => Err(Error::Llm(format!(
                "the answer was cut off at max_tokens={budget} after {n} chars of reasoning; {fix}"
            ))),
            Ended::Budget => Err(Error::Llm(format!(
                "the answer was cut off at max_tokens={budget}"
            ))),
            Ended::Whole if !self.content.is_empty() => Ok(self.content),
            Ended::Whole if n == 0 => Err(Error::Llm("the model returned nothing".into())),
            // "stop", not "length": the model chose to answer nothing; the
            // budget was not what ran out
            Ended::Whole => Err(Error::Llm(format!(
                "the model returned nothing: it stopped after {n} chars of reasoning without an answer"
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_starved_answer_says_what_to_change() {
        let cut = |asked| {
            let a = Attempt {
                content: "half".into(),
                reasoning: "x".repeat(900),
                ended: Ended::Budget,
            };
            a.answer(8192, asked).unwrap_err().to_string()
        };
        // asked to reason: the setting, not the model, is the thing to change
        assert!(cut(true).contains("turn off Think"), "{}", cut(true));
        assert!(cut(false).contains("pick a model that does not reason"));
    }

    #[test]
    fn sse_lines_parse() {
        assert_eq!(parse_line("event: x"), Line::Skip);
        assert_eq!(parse_line("data:[DONE]\r"), Line::Done);
        let both = r#"data: {"choices":[{"delta":{"content":"a","reasoning_content":"xyz"}}]}"#;
        let delta = |content: &str, reasoning: &str, finish: Option<&str>| Line::Delta {
            content: content.into(),
            reasoning: reasoning.into(),
            finish: finish.map(str::to_owned),
        };
        assert_eq!(parse_line(both), delta("a", "xyz", None));
        let theirs = r#"data: {"choices":[{"delta":{"reasoning":"hm"}}]}"#;
        assert_eq!(parse_line(theirs), delta("", "hm", None));
        assert_eq!(parse_line(r#"data: {"usage":{}}"#), delta("", "", None));
        let last = r#"data: {"choices":[{"delta":{},"finish_reason":"length"}]}"#;
        assert_eq!(parse_line(last), delta("", "", Some("length")));
        let failed = r#"data: {"error":{"message":"out of memory","code":500}}"#;
        assert_eq!(parse_line(failed), Line::Failed("out of memory".into()));
        assert_eq!(
            parse_line(r#"data: {"error":{"code":500}}"#),
            Line::Failed(r#"{"code":500}"#.into())
        );
    }

    #[test]
    fn only_stop_or_a_plain_done_is_whole() {
        assert_eq!(ended(Some("stop"), true), Ended::Whole);
        assert_eq!(ended(Some("stop"), false), Ended::Whole);
        assert_eq!(ended(None, true), Ended::Whole);
        assert_eq!(ended(Some("length"), true), Ended::Budget);
        assert!(matches!(ended(None, false), Ended::Broken(_)));
        assert!(
            matches!(ended(Some("content_filter"), true), Ended::Broken(w) if w.contains("content_filter"))
        );
    }
}
