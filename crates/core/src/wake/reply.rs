//! What an utterance heard while an edit's preview is up says to it.

use super::{
    CANCEL, CONFIRM, alternatives, command_like, find_fix,
    text::{after_command, command_spans},
};

/// An utterance's word to a shown edit.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    /// Apply it (`true`) or close it.
    Answer(bool),
    /// The instruction's own speech heard again, nothing after it.
    Echo,
    /// Words that change it.
    Words,
}

/// `text` said while an edit's preview is up. A send or confirm applies
/// it, the last of them said decides; "Blitz Send. Blitz Send." and
/// "Confirm Blitz sent." were each taken for a change of the edit. A bare
/// "confirm" or "cancel" counts only said alone: "remove the cancel part"
/// changes the edit. The speech detector hands over the instruction's
/// speech again ("…Blitz edit. Delete everything. Blitz Send. Confirm."):
/// only what came after its send counts.
pub fn box_reply(text: &str, send: &str, stop: &str, edits: &str) -> Reply {
    let tail = match find_fix(text, edits) {
        Some((_, instruction)) => match after_command(&instruction, send) {
            Some(after) => after,
            None => return Reply::Echo,
        },
        None => text.to_string(),
    };
    // each phrase on its own: (it, a yes, a bare word)
    let phrases: Vec<(&str, bool, bool)> = [
        (CONFIRM, true),
        (send, true),
        (CANCEL, false),
        (stop, false),
    ]
    .into_iter()
    .flat_map(|(s, yes)| alternatives(s).map(move |p| (p, yes, !p.trim().contains(' '))))
    .collect();
    let all: Vec<&str> = phrases.iter().map(|p| p.0).collect();
    let (rest, said) = command_spans(&tail, &all);
    let alone = !rest.chars().any(char::is_alphanumeric);
    // "Blitz sent": a send by its shape, there is nothing else to say "Blitz" to here
    let misheard = !alone && command_like(&rest, &[send]);
    let last = said
        .iter()
        .rev()
        .map(|&(_, c, _)| phrases[c])
        .find(|p| alone || misheard || !p.2);
    match last {
        Some((_, yes, _)) => Reply::Answer(yes),
        None if misheard => Reply::Answer(true),
        None if alone => Reply::Echo,
        None => Reply::Words,
    }
}

#[cfg(test)]
mod tests {
    use super::{Reply, box_reply};

    const SEND: &str = "blitz send, blitz end"; // the default
    const STOP: &str = "blitz stop";
    const EDITS: &str = "blitz edit, blitz fix";

    #[test]
    fn a_send_or_confirm_anywhere_applies_the_preview() {
        // as heard with an edit's preview up
        for t in [
            "Blitz Send. Blitz Send.",
            "Confirm Blitz sent.",
            "Blitz Send Confirm. Blitz Send.",
            "Confirm. Blitz send. Blitz send.",
            "Delete everything. Blitz send. Blitz send. Blitz send. Confirm.",
            "Das ist immer noch nicht so gut erkannt. Blitz edit. Delete everything. Blitz Send. Confirm.",
            "mind test blitz edit delete everything blitz send blitz send blitz send",
        ] {
            assert_eq!(box_reply(t, SEND, STOP, EDITS), Reply::Answer(true), "{t}");
        }
        assert_eq!(
            box_reply("Blitz send. Cancel.", SEND, STOP, EDITS),
            Reply::Answer(false)
        );
        assert_eq!(
            box_reply("Blitz stop.", SEND, STOP, EDITS),
            Reply::Answer(false)
        );
    }

    #[test]
    fn the_instruction_heard_again_is_nothing_and_new_words_change_it() {
        let echo = "Das ist ein Test. Blitz edit. Delete everything. Blitz Send.";
        assert_eq!(box_reply(echo, SEND, STOP, EDITS), Reply::Echo);
        assert_eq!(
            box_reply("Blitz edit, delete everything", SEND, STOP, EDITS),
            Reply::Echo
        );
        // a bare "cancel" or "confirm" in a change is a word of it
        for change in [
            "Make it a bit shorter please.",
            "Remove the cancel part.",
            "Don't cancel the meeting, just say it moves.",
            "Add a line asking Anna to confirm.",
        ] {
            assert_eq!(
                box_reply(change, SEND, STOP, EDITS),
                Reply::Words,
                "{change}"
            );
        }
        assert_eq!(
            box_reply("Cancel.", SEND, STOP, EDITS),
            Reply::Answer(false)
        );
        assert_eq!(
            box_reply("Confirm.", SEND, STOP, EDITS),
            Reply::Answer(true)
        );
        // a send run together before the confirm, the instruction heard again
        for t in [
            "Delete everything. Blitz edit. Delete everything. Blitzsend. Confirm.",
            "Blitz edit. Shorter. Blitzend. Confirm.",
        ] {
            assert_eq!(box_reply(t, SEND, STOP, EDITS), Reply::Answer(true), "{t}");
        }
    }
}
