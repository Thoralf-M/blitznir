//! A dictation after text in the field: a space between them when the
//! field ends in a word, none when it ends in a space, live and batch.

use super::*;
use crate::platform::Platform;

fn after(before: &str, live: bool) -> String {
    let e = env();
    e.platform.type_text(before).unwrap();
    let (t, pcm) = speech();
    let text = session(&e, &mut t.recognizer(), pcm, &opts(live));
    assert_eq!(text, SPOKEN, "the dictation itself has no space");
    e.platform.screen()
}

#[test]
fn a_dictation_after_a_word_gets_a_space_first() {
    for live in [true, false] {
        assert_eq!(after("und", live), format!("und {SPOKEN}"), "live {live}");
        assert_eq!(after("Done.", live), format!("Done. {SPOKEN}"));
        assert_eq!(
            after("und ", live),
            format!("und {SPOKEN}"),
            "no second space"
        );
        assert_eq!(
            after("(", live),
            format!("({SPOKEN}"),
            "none after an opening bracket"
        );
    }
}
