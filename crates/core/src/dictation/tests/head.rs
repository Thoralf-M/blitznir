//! A dictation the wake phrase started: the phrase, as its first live ticks mishear it, is
//! never typed, and a dictation of a word or two still is.

use super::*;

/// What was typed, piece by piece, and the text, when each decode of the clip up to second i + 1
/// hears `ticks[i]` (the last one from there on).
fn typed(ticks: &'static [&'static str]) -> (Vec<String>, String) {
    let e = env();
    let log = Arc::new(Mutex::new(vec![]));
    let l = log.clone();
    e.platform.on_type(move |s| {
        l.lock().unwrap().push(s.to_string());
        Ok(())
    });
    let mut rec = FakeRecognizer::new(move |pcm| {
        let i = (pcm.len() / 16_000).min(ticks.len() - 1);
        let words = ticks[i].split(' ').enumerate();
        Ok(words
            .map(|(i, w)| Token::new(&format!(" {w}"), 0.1 * (i + 1) as f32))
            .collect())
    });
    let o = Opts {
        head: "hey blitz".into(),
        ..opts(true)
    };
    let text = session(&e, &mut rec, vec![0.1; 16_000 * 5], &o);
    let log = log.lock().unwrap().clone();
    (log, text)
}

#[test]
fn the_wake_phrase_never_flashes_in_the_field() {
    let (log, text) = typed(&[
        "Hey",
        "Heblitz.",
        "Hey, please",
        "Hey Blitz! Um",
        "Hey Blitz! Um if I say",
    ]);
    assert_eq!(text, "Um if I say");
    assert_eq!(
        log.concat(),
        "Um if I say",
        "nothing typed and taken back: {log:?}"
    );
}

#[test]
fn a_dictation_as_short_as_the_wake_phrase_is_typed_at_its_end() {
    let (log, text) = typed(&["Yes", "Yes please."]);
    assert_eq!(
        (text.as_str(), log.concat().as_str()),
        ("Yes please.", "Yes please.")
    );
}
