//! The wake phrase's "hey", and missed tries of a command at a dictation's end.

#[test]
fn the_wake_phrase_needs_its_hey() {
    use crate::wake::hey_first;
    for t in ["Hey, Blitz.", "Hablit.", "Эй, плит.", "hey blitz write"] {
        assert!(hey_first(t), "{t}");
    }
    for t in [
        "Komplitz delete.",
        "Ein Blitz Google Chrom.",
        "Blitz undo the last command.",
    ] {
        assert!(!hey_first(t), "{t}");
    }
}

#[test]
fn tries_of_the_command_before_it_come_off() {
    use crate::wake::drop_tries;
    let send = "blitz send, blitz end";
    assert_eq!(
        drop_tries("Try the mobile run, blitz ascend send ascend.", send),
        "Try the mobile run"
    );
    assert_eq!(
        drop_tries("Try the mobile run.", send),
        "Try the mobile run."
    );
    assert_eq!(
        drop_tries("and is not limited, glitzcent dezent.", send),
        "and is not limited"
    );
    // further back it is talk
    assert_eq!(
        drop_tries("The blitz was loud and then it rained all day.", send),
        "The blitz was loud and then it rained all day."
    );
}
