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

#[test]
fn from_a_fix_phrase_on_nothing_is_typed_and_what_was_comes_off() {
    let e = env();
    let typed = Arc::new(Mutex::new(String::new()));
    let t2 = typed.clone();
    e.platform.on_type(move |s| {
        t2.lock().unwrap().push_str(s);
        Ok(())
    });
    // "Blitz" alone a while first: typed live before "edit" comes
    let mut w = words_from("Hello my name is Anna. Blitz", 0.0, 0.6);
    w.extend(words_from("edit translate it.", 5.0, 0.6));
    let t = Timeline::new(&w);
    let pcm = t.audio(8.0);
    let o = Opts {
        fix: "blitz fix, blitz edit".into(),
        ..opts(true)
    };
    let text = session(&e, &mut t.recognizer(), pcm, &o);
    assert_eq!(text, "Hello my name is Anna.");
    assert_eq!(e.platform.screen(), "Hello my name is Anna.");
    assert_eq!(crate::lock(&o.aside).as_deref(), Some("translate it."));
    let typed = typed.lock().unwrap();
    assert!(typed.contains("Blitz"), "the case: typed before edit came");
    assert!(!typed.contains("translate"), "the instruction never typed");
}
