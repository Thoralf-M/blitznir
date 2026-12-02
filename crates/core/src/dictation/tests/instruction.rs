//! An edit's instruction, dictated after the edit phrase said alone.

use super::*;

/// An edit's instruction dictated alone, the final decode the same as the
/// live text: the instruction is that text, not the empty screen.
#[test]
fn an_instruction_the_final_pass_heard_as_live_is_kept() {
    let e = env();
    let w = words_from("Blitz edit translate to English", 0.0, 0.6);
    let t = Timeline::new(&w);
    let pcm = t.audio(6.0);
    let o = Opts {
        fix: "blitz edit, blitz fix".into(),
        instruction: true,
        ..opts(true)
    };
    let text = session(&e, &mut t.recognizer(), pcm, &o);
    assert_eq!(text, "");
    assert_eq!(e.platform.screen(), "", "nothing typed");
    assert_eq!(
        crate::lock(&o.aside).as_deref(),
        Some("translate to English")
    );
}

/// The edit that stuck: "blitz send" said to end the instruction, then
/// "blitz" again; only "translate to English" is the instruction.
#[test]
fn an_instruction_ended_by_a_send_said_again_is_only_its_words() {
    let e = env();
    let w = words_from("Blitz edit translate to English Blitz send blitz", 0.0, 0.6);
    let t = Timeline::new(&w);
    let pcm = t.audio(7.0);
    let o = Opts {
        fix: "blitz edit, blitz fix".into(),
        instruction: true,
        commands: vec![
            "scratch that, blitz delete".into(),
            "blitz send, blitz end".into(),
        ],
        ..opts(true)
    };
    session(&e, &mut t.recognizer(), pcm, &o);
    assert_eq!(
        crate::lock(&o.aside).as_deref(),
        Some("translate to English")
    );
    // hands-free learns the send ended it: its late utterance is no new send
    assert_eq!(
        crate::lock(&o.left).as_deref(),
        Some("blitz send, blitz end")
    );
}

/// "Blitz edit, blitz send" with no words between: no instruction, and the
/// send is recorded as what ended it (hands-free then presses no Return).
#[test]
fn an_instruction_that_is_only_a_send_is_empty_and_its_send_recorded() {
    let e = env();
    let w = words_from("Blitz edit blitz send", 0.0, 0.6);
    let t = Timeline::new(&w);
    let pcm = t.audio(5.0);
    let o = Opts {
        fix: "blitz edit, blitz fix".into(),
        instruction: true,
        commands: vec!["blitz send, blitz end".into()],
        ..opts(true)
    };
    session(&e, &mut t.recognizer(), pcm, &o);
    assert_eq!(crate::lock(&o.aside).as_deref(), Some(""));
    assert_eq!(
        crate::lock(&o.left).as_deref(),
        Some("blitz send, blitz end")
    );
}
