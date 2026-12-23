use super::{
    command_tail, drop_last_sentence, is_command, said_accented, said_accented_alone, said_apart,
};

#[test]
fn hey_blitz_said_with_an_accent_is_heard() {
    // as the speech model wrote the owner's "hey blitz", the spotter right
    for t in [
        "Эй, плит.",
        "Эй, брит.",
        "Хей, брит.",
        "Эй, блит.",
        "Эй, блюд.",
        "Хейплет.",
        "Хейбрид.",
        "Hablit.",
        "Hey Blitz.",
        "Hey, Blitz!",
        "Хей, плит.",
    ] {
        assert!(said_accented(t, "hey blitz"), "{t}");
    }
    for t in [
        "Блин, чтоб",
        "Let's compute.",
        "These days will end.",
        "Concept that you need I'm a superhero",
        "Also ich kann auch eben 10 plus 10.",
        "We played blitz chess all night long.",
    ] {
        assert!(!said_accented(t, "hey blitz"), "{t}");
    }
    // with no spotter's word: the "hey" too
    assert!(said_accented_alone("Хейплет.", "hey blitz"));
    assert!(said_accented_alone("Эй, плит.", "hey blitz"));
    // the spotter missed it, the utterance's transcript had it
    assert!(said_accented_alone("Эй, блют.", "hey blitz"));
    for t in ["Blitz.", "Plot.", "Blood."] {
        assert!(
            said_accented(t, "hey blitz") && !said_accented_alone(t, "hey blitz"),
            "{t}"
        );
    }
}

#[test]
fn a_send_heard_doubled_at_the_end_still_ends_it() {
    use super::{command_tail_loose as loose, command_tail_quiet as quiet};
    // only in an edit's instruction (loose)
    assert!(loose("Make it formal. Blitzzent send.", SEND).is_some());
    let heard = loose("Delete everything. A blitz ascend send.", SEND);
    assert_eq!(heard.as_deref(), Some("blitz ascend send"));
    assert!(command_tail("Make it formal. Blitzzent send.", SEND).is_none());
    // a dictation after a pause: "blitz" itself, nothing heard doubled
    for t in [
        "Ich weiß nicht, wo die Blitze sind.",
        "Bilder mit Blitzlicht sind",
        "Das Wetter heute: Gewitter und Blitz am Ende",
        "Thanks. Blitzkrieg is sent.",
    ] {
        assert!(quiet(t, SEND).is_none(), "{t}");
    }
    assert!(quiet("…den Änderungen Blitz sind.", SEND).is_some());
    for t in ["The blitz was loud. Then send.", "Blitz send it to Anna."] {
        assert!(command_tail(t, SEND).is_none(), "{t}");
    }
}

#[test]
fn a_commands_blitz_is_no_wake_phrase() {
    let cmds = ["blitz stop", SEND, SCRATCH];
    // as the speech model re-heard a dictation's end after its stop
    for t in [
        "So, mal jetzt ackern, mal gucken, wie viele Liegestütze ich habe. Blitz, stopp! Was? Ja, das wurde hier wieder aufgenommen.",
        "Ja, das wurde hier wieder aufgenommen. Ein Blitzstopp.",
        "Ja, das wurde hier wieder aufgenommen. Blitzstopp. Blitzstopp. Warum wird denn das?",
        "Gut. Blitz, stopp. Was? Ja.",
        "Blitz send.",
    ] {
        assert!(!said_apart(t, "hey blitz", &cmds), "{t}");
    }
    for t in [
        "Hey Blitz, write a note.",
        "Blitz, write a note.",
        "Blitz, stopp. Hey Blitz, noch mal.",
        "Hey Blitz, send Anna a note.",
        "Hey Blitz, stop the music.",
        "Hey Blitz, delete the last mail.",
        "Hey Blitz, edit the note.",
    ] {
        assert!(said_apart(t, "hey blitz", &cmds), "{t}");
    }
}

const SEND: &str = "blitz send";
const SCRATCH: &str = "blitz scratch, blitz delete";

#[test]
fn a_command_is_a_whole_utterance_as_an_accent_leaves_it() {
    // as the speech model wrote a German speaker's takes
    for t in [
        "Blitz send.",
        "blitz send",
        "Blitz, send.",
        "Blitz... send.",
        "Blitz Ascend.",
        "Blitzsend.",
        "Ein Blitz send.",
    ] {
        assert!(is_command(t, SEND), "{t}");
    }
    assert!(
        is_command("Und blitzt delete.", SCRATCH),
        "a breath's word first"
    );
    for t in [
        "Blitz Ascent.",
        "Blitz sind.",
        "Blitz, delete.",
        "Blitz scrutch.",
    ] {
        assert!(is_command(t, SEND) || is_command(t, SCRATCH), "{t}");
    }
    assert!(!is_command("anything", ""));
}

#[test]
fn talk_is_no_command() {
    // each pressed Return or cut text when commands were searched for in sentences
    for t in [
        "Blitz ist Quatsch.",
        "Hi. Blitz send.",
        "Please send.",
        "Bis zum Ende.",
        "Blitz am Ende.",
        "Dr. Blitz sent it.",
        "Blitz, sit.",
        "Split send.",
        "Blitzend.",
        "Blitz end.",
        "Blitz Ende.",
        "Das Ende kam wie ein Blitz. Ende.",
        "Blitz and.",
        "Blitzsender.",
        "Ja. Blitz send.",
        "Der Blitz end.",
    ] {
        assert!(!is_command(t, SEND), "{t}");
    }
    // the default send setting: its short "end" takes no breath's word first
    assert!(!is_command("Der Blitz end.", "blitz send, blitz end"));
    for t in [
        "It's on the scratch pad.",
        "Blitz scratched.",
        "Blitz scratch pad.",
        "Scratch that.",
    ] {
        assert!(!is_command(t, SCRATCH), "{t}");
    }
}

#[test]
fn a_command_ending_a_dictation_comes_off_as_said() {
    let live = "Meet on Tuesday. Blitz, scratch.";
    assert_eq!(
        command_tail(live, SCRATCH).as_deref(),
        Some("blitz scratch")
    );
    assert_eq!(
        command_tail("Meet on Tuesday. Blitz delete", SCRATCH).as_deref(),
        Some("blitz delete")
    );
    assert_eq!(
        command_tail("We rewrote Blitz from scratch.", SCRATCH),
        None
    );
    assert_eq!(command_tail("send", SEND), None);
    // said again when nothing happened: the loose match once quiet takes it
    use super::command_tail_loose as loose;
    assert_eq!(
        loose("Delete. Blitz delet delete.", SCRATCH).as_deref(),
        Some("blitz delet delete")
    );
    assert_eq!(
        loose("Und Blitz delete blitzdelete delete.", SCRATCH).as_deref(),
        Some("blitzdelete delete")
    );
    assert_eq!(
        drop_last_sentence("Hello Anna. Meet on Tuesday."),
        Some("Hello Anna.".into())
    );
}

#[test]
fn the_wake_phrase_comes_off_as_the_transcript_heard_it() {
    use super::strip_head;
    let head = super::said_prefix("Hey please, write a note.", "hey blitz").unwrap();
    assert_eq!(head, "hey please");
    let both = format!("hey blitz, {head}");
    assert_eq!(
        strip_head("Hey please, write a note.", &both),
        "Write a note."
    );
    assert_eq!(
        command_tail("Write a note. Blitzsend", SEND).as_deref(),
        Some("blitzsend")
    );
}

/// What the live text held at two sends that went unnoticed until the
/// dictation's pause: both are a send at its end.
#[test]
fn a_send_misheard_in_a_dictation_still_ends_it() {
    let ends = |live: &str| command_tail(live, SEND).is_some();
    assert!(ends("Nothing was left. Blitz sent. Blitz sent."));
    assert!(ends(
        "Mit den ganzen Änderungen Blitz sind. Send. Blitz send."
    ));
    assert!(ends("Ein Überblick. Blitz sind."));
    // not a sentence of its own, and a lone "send": talk, until quiet follows
    assert!(!ends("Mit den ganzen Änderungen Blitz sind."));
    assert!(!ends("Mit den ganzen Änderungen Blitz sind. Send."));
    let quiet = |live: &str| super::command_tail_quiet(live, SEND).is_some();
    assert!(quiet("Mit den ganzen Änderungen Blitz sind."));
    assert!(!quiet("Mit den ganzen Änderungen Blitz sind. Send."));
    assert!(!quiet("We rewrote the blitz sender."));
}

/// The edit phrase starts a dictation as the wake phrase does: all its
/// words come off, not just the "blitz" the wake phrase's matches.
#[test]
fn the_edit_phrase_comes_off_its_dictation() {
    use super::{heard_whole, strip_head};
    let edit = "blitz edit";
    for said in ["Blitz edit.", "Blitz, edit.", "blitz edit"] {
        assert!(is_command(said, edit), "{said}");
        let head = heard_whole(said);
        let both = format!("hey blitz, {head}"); // as session.rs makes it
        assert_eq!(
            strip_head(&format!("{said} Open the browser."), &both),
            "Open the browser."
        );
    }
}

#[test]
fn a_command_the_final_pass_wrote_otherwise_still_comes_off() {
    use super::strip_from;
    let t = "A note. Normal sentence. Blitzdelete delete.";
    assert_eq!(strip_from(t, "blitz"), "A note. Normal sentence.");
    assert_eq!(strip_from("A note. Plitz Scratch.", "blitz"), "A note.");
    let far = "Blitz is fast. A long sentence goes on here.";
    assert_eq!(strip_from(far, "blitz"), far);
}

#[test]
fn only_a_command_said_as_its_own_sentence_ends_a_dictation() {
    for t in [
        "To send it, say blitz send.",
        "Then I typed blitz send",
        "I told him, blitz send.",
        "Ihre Augen waren blitzend.",
    ] {
        assert_eq!(command_tail(t, SEND), None, "{t}");
    }
    assert_eq!(command_tail("The file was blitz deleted.", SCRATCH), None);
    use super::strip_head;
    for t in [
        "Please find the file attached.",
        "Plus, we need milk.",
        "Built it yesterday.",
        "He played football.",
        "Help, let's go.",
    ] {
        assert_eq!(strip_head(t, "hey blitz"), t);
    }
}

#[test]
fn a_take_back_stops_at_a_line_and_never_takes_a_whole_field() {
    let mail = "Thanks for the gift.\n\nBest regards\nThomas";
    assert_eq!(
        drop_last_sentence(mail).as_deref(),
        Some("Thanks for the gift.\n\nBest regards\n")
    );
    assert_eq!(drop_last_sentence(&"word ".repeat(80)), None);
    assert_eq!(
        drop_last_sentence("一句。二句。").as_deref(),
        Some("一句。")
    );
}

#[test]
fn the_wake_phrase_comes_off_as_the_dictation_wrote_it() {
    use super::strip_head;
    let w = "hey blitz";
    assert_eq!(
        strip_head("Okay Blitz, let's test it.", w),
        "Let's test it."
    );
    for joined in ["Heblitz.", "Heyblitz", "Hablitz,"] {
        assert_eq!(strip_head(&format!("{joined} Um if"), w), "Um if");
    }
    for t in [
        "He played football.",
        "Okay, let's go.",
        "Hey, let's meet tomorrow.",
        "Hey Anna, call me.",
        "Der Blitz hat eingeschlagen.",
    ] {
        assert_eq!(strip_head(t, w), t);
    }
}

#[test]
fn what_follows_the_wake_phrase_starts_a_sentence() {
    use super::strip_head;
    let w = "hey blitz";
    assert_eq!(
        strip_head("blitz, give me three ideas.", w),
        "Give me three ideas."
    );
    assert_eq!(strip_head("Hey Blitz, iPhone notes.", w), "iPhone notes.");
    assert_eq!(
        strip_head("give me three ideas.", w),
        "Give me three ideas."
    );
}

#[test]
fn a_missed_command_is_no_wake_phrase() {
    use super::command_like;
    let cmds = ["blitz scratch, blitz delete", "blitz send"];
    // "Blitz send" with its s gone into the z: a command, not understood
    assert!(command_like("Blitz end.", &cmds));
    assert!(command_like("Blitts end.", &cmds));
    // longer: the wake phrase with its "hey" lost, a dictation after it
    assert!(!command_like("Blitz, write a note.", &cmds));
    assert!(!command_like("Blitz write a note", &cmds));
    // one word, as "hey blitz" came out once: may be the wake phrase
    assert!(!command_like("Blitzend.", &cmds));
    // the wake phrase puts it last, and a dictation may follow at once
    assert!(!command_like("Hey Blitz, write a note.", &cmds));
    assert!(!command_like("Let's delete.", &cmds));
    assert!(!command_like("Blitz", &cmds));
}

#[test]
fn a_command_run_together_or_in_cyrillic_is_one() {
    use super::is_command;
    let scratch = "blitz scratch, blitz delete";
    // one breath, one word: "Blitzdelit." started a dictation as "hey blitz"
    assert!(is_command("Blitzdelit.", scratch));
    assert!(is_command("Blitzdelete", scratch));
    // the speech model took the speaker for Russian
    assert!(is_command("Блиц скретч.", scratch));
    assert!(is_command("Плитс, Дилит.", scratch));
    // not a command: "hey blitz" once came out so; a Latin later word stays strict
    assert!(!is_command("Blitzend.", "blitz send"));
    assert!(!is_command("Blitz sound.", "blitz send"));
    assert!(!is_command("Blitzkrieg.", scratch));
}

/// A German "Stopp" starts with "scht": the speech model wrote "Блиц, штоп."
#[test]
fn a_german_stop_in_cyrillic_is_the_stop_phrase() {
    for said in ["Blitz, stopp.", "Блиц, штоп.", "Blitz stop."] {
        assert!(is_command(said, "blitz stop"), "{said}");
    }
    assert!(!is_command("Блин, чтоб", "blitz stop"));
}

/// The wake phrase said twice or more, as one does who thinks the first
/// was missed: every repeat comes off; a "Blitz" of the text itself stays.
#[test]
fn a_wake_phrase_said_again_comes_off_too() {
    use super::strip_head;
    let w = "hey blitz";
    for t in [
        "Hey Blitz. Hey Blitz, write a note.",
        "Hey Blitz, hey Blitz, hey Blitz. Write a note.",
        "Blitz, hey Blitz write a note.",
        "Hey Blitz. Blitz. Write a note.",
    ] {
        assert_eq!(strip_head(t, w), "Write a note.", "{t}");
    }
    assert_eq!(strip_head("Hey Blitz, Blitz is fast.", w), "Blitz is fast.");
    assert_eq!(strip_head("Hey Blitz, hey you.", w), "Hey you.");
}

mod tries;
