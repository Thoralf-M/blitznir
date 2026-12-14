//! Translate: a text in `[translate] home` becomes `other`, anything else
//! becomes `home`. lingua picks the direction and the model only translates:
//! told to decide the language itself, Qwen4 left a lone German word German
//! (Falten, Haus, Ja., 15 of 15) and its own Rewrite frame kept "Haus" 2 of 3;
//! named the target, without the frame, 42 of 42.

use super::{budget, fill};
use crate::config::{Config, Translate};
use lingua::{Language, LanguageDetectorBuilder};
use serde_json::{Value, json};

/// The instruction once the target language is known.
pub const TRANSLATE_INTO: &str = "Translate the text into {target}. Preserve the meaning, tone, \
formatting and level of formality. Output only the translation, nothing else.";

/// For a `[translate]` pair lingua is not built with: the model decides.
/// Qwen4 translated 36 of 36 sentences this way, but no lone German word.
pub const TRANSLATE_PROMPT: &str = "First decide silently whether the text is {home}. If it is {home}, \
translate it into {other}. If it is in any other language, translate it into {home}. Never output \
the text in its original language. Preserve the meaning, tone, formatting and level of formality. \
Output only the translation, nothing else.";

/// Translate's instruction for `text`: [`TRANSLATE_INTO`] where lingua
/// knows both languages and there is text, else [`TRANSLATE_PROMPT`].
pub fn translate_instruction(t: &Translate, text: &str) -> String {
    match target(t, text) {
        Some(to) => fill(TRANSLATE_INTO, &[("target", to)]),
        None => fill(TRANSLATE_PROMPT, &[("home", &t.home), ("other", &t.other)]),
    }
}

/// `other` when the text reads as `home`, else `home`. Only those two are
/// compared: among six languages lingua took "Kleid" for Dutch, and a
/// third language is "not home" either way.
fn target<'a>(t: &'a Translate, text: &str) -> Option<&'a str> {
    let home: Language = t.home.trim().parse().ok()?;
    let other: Language = t.other.trim().parse().ok()?;
    if home == other || text.trim().is_empty() {
        return None;
    }
    let found = LanguageDetectorBuilder::from_languages(&[home, other])
        .build()
        .detect_language_of(text);
    Some(if found == Some(home) {
        &t.other
    } else {
        &t.home
    })
}

/// The request of a translation of `text`, on its own: inside the Rewrite
/// frame (a dictation clean-up that keeps the author's language) lone words
/// stayed untranslated. No [vocabulary] spellings line: with it "Haus" came
/// back as reasoning about that list (3 of 3), without it "House" 3 of 3.
pub fn translate_body(cfg: &Config, model: &str, text: &str) -> Value {
    let i = translate_instruction(&cfg.translate, text);
    let ask = fill(&i, &[("text", text)]);
    json!({
        "model": model,
        "messages": [{"role": "user", "content": ask}],
        "temperature": 0.4,
        "top_p": 0.9,
        "max_tokens": budget(1024, text),
        "chat_template_kwargs": {"enable_thinking": false},
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lingua_picks_the_direction() {
        let t = Translate::default();
        for (text, to) in [
            ("Falten", "English"),
            ("Sommersprossen", "English"),
            ("Haus", "English"),
            ("Ja.", "English"),
            ("Die Sonne scheint heute.", "English"),
            ("braids", "German"),
            ("make her dress dark red", "German"),
            ("Bonjour, comment ça va ?", "German"),
        ] {
            assert_eq!(target(&t, text), Some(to), "{text:?}");
        }
    }

    #[test]
    fn the_model_decides_without_lingua_or_text() {
        let t = Translate {
            home: "Klingon".into(),
            ..Translate::default()
        };
        assert_eq!(target(&t, "Haus"), None);
        assert_eq!(target(&Translate::default(), "  "), None);
        assert!(translate_instruction(&t, "Haus").starts_with("First decide"));
    }

    #[test]
    fn the_body_asks_only_for_the_translation() {
        let body = translate_body(&Config::default(), "m", "Falten");
        let ask = body["messages"][0]["content"].as_str().unwrap();
        assert_eq!(
            ask,
            "Translate the text into English. Preserve the meaning, tone, formatting and level of formality. Output only the translation, nothing else.\n\nTEXT:\nFalten"
        );
        assert_eq!(body["chat_template_kwargs"]["enable_thinking"], false);
    }
}
