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
pub fn box_reply(text: &str, (send, stop, edits): (&str, &str, &str), asked: &str) -> Reply {
    let fix = find_fix(text, edits);
    // the edit phrase said again: the instruction's own speech, re-heard
    // (maybe written another way: "into" for "to"), never a new change
    let echo = fix.is_some();
    let tail = match fix {
        Some((_, instruction)) => after_command(&instruction, send).unwrap_or(instruction),
        None => text.to_string(),
    };
    // the instruction asked, heard again at the start ("Translate to English.
    // Confirm. Confirm."): what follows it is the answer; an instruction its
    // pause ended has no send to count from
    let tail = past_asked(&tail, asked);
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
    // "Blitz confirm.": the commands' "blitz" before a bare word is no
    // change of the edit (taken for one, it went on to the go-to, whose
    // model pressed Return and sent the chat message unedited)
    let head = send.split_whitespace().next().unwrap_or_default();
    let rest_words: Vec<&str> = rest.split_whitespace().collect();
    let only_head =
        matches!(rest_words.as_slice(), [w] if !head.is_empty() && super::opens(w, head));
    let alone = only_head || !rest.chars().any(char::is_alphanumeric);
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
        None if alone || echo => Reply::Echo,
        None => Reply::Words,
    }
}

/// `text` without the start of `asked` it opens with, word by word in
/// order, at least two words of it (all of a one-word instruction): any
/// word of it alone took "Confirm." for the instruction "…asking Anna to
/// confirm" and "Blitz" for "Write Blitz in capitals".
fn past_asked(text: &str, asked: &str) -> String {
    let key = |w: &str| -> String {
        w.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let known: Vec<String> = asked.split_whitespace().map(key).collect();
    let words: Vec<&str> = text.split_whitespace().collect();
    let same = words
        .iter()
        .zip(&known)
        .take_while(|(w, k)| key(w) == **k)
        .count();
    let skip = if same >= known.len().min(2) { same } else { 0 };
    words[skip..].join(" ")
}

#[cfg(test)]
mod tests {
    use super::{Reply, box_reply};

    const SEND: &str = "blitz send, blitz end"; // the default
    const STOP: &str = "blitz stop";
    const EDITS: &str = "blitz edit, blitz fix";
    /// The instruction the box shows the edit of.
    const ASKED: &str = "delete everything";

    #[test]
    fn blitz_before_confirm_or_cancel_answers() {
        let r = |t: &str| box_reply(t, ("blitz send", "blitz stop", "blitz edit"), "");
        assert_eq!(r("Blitz confirm."), Reply::Answer(true));
        assert_eq!(r("Blitz, cancel."), Reply::Answer(false));
        assert_eq!(r("remove the cancel part"), Reply::Words);
    }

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
            assert_eq!(
                box_reply(t, (SEND, STOP, EDITS), ASKED),
                Reply::Answer(true),
                "{t}"
            );
        }
        assert_eq!(
            box_reply("Blitz send. Cancel.", (SEND, STOP, EDITS), ASKED),
            Reply::Answer(false)
        );
        assert_eq!(
            box_reply("Blitz stop.", (SEND, STOP, EDITS), ASKED),
            Reply::Answer(false)
        );
    }

    #[test]
    fn a_command_is_one_whatever_words_the_instruction_has() {
        let reply = |t, asked| box_reply(t, (SEND, STOP, EDITS), asked);
        assert_eq!(
            reply("Confirm.", "Add a line asking Anna to confirm."),
            Reply::Answer(true)
        );
        assert_eq!(
            reply("Cancel.", "Remove the cancel part."),
            Reply::Answer(false)
        );
        assert_eq!(
            reply("Blitz send.", "Write Blitz in capitals."),
            Reply::Answer(true)
        );
        assert_eq!(
            reply("Blitz stop.", "Write Blitz in capitals."),
            Reply::Answer(false)
        );
    }

    #[test]
    fn an_instruction_its_pause_ended_heard_again_with_a_confirm_applies() {
        // as the speech detector handed them over, the box up for "translate to English"
        let asked = "translate to English.";
        for t in [
            "Hey Blitz, das ist ein Test. Blitz Edit. Translate to English. Confirm.",
            "Translate to English. Confirm. Confirm. Confirm. Confirm.",
        ] {
            assert_eq!(
                box_reply(t, (SEND, STOP, EDITS), asked),
                Reply::Answer(true),
                "{t}"
            );
        }
        let again = "Hey Blitz, das ist ein Test. Blitz Edit. Translate to English.";
        assert_eq!(box_reply(again, (SEND, STOP, EDITS), asked), Reply::Echo);
        // re-heard written another way: the phrase says it is the old speech
        let other = "Test. Blitz edit. Translate into English.";
        assert_eq!(box_reply(other, (SEND, STOP, EDITS), asked), Reply::Echo);
        let more = "Translate to English and make it shorter.";
        assert_eq!(box_reply(more, (SEND, STOP, EDITS), asked), Reply::Words);
    }

    #[test]
    fn the_instruction_heard_again_is_nothing_and_new_words_change_it() {
        let echo = "Das ist ein Test. Blitz edit. Delete everything. Blitz Send.";
        assert_eq!(box_reply(echo, (SEND, STOP, EDITS), ASKED), Reply::Echo);
        assert_eq!(
            box_reply("Blitz edit, delete everything", (SEND, STOP, EDITS), ASKED),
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
                box_reply(change, (SEND, STOP, EDITS), ASKED),
                Reply::Words,
                "{change}"
            );
        }
        assert_eq!(
            box_reply("Cancel.", (SEND, STOP, EDITS), ASKED),
            Reply::Answer(false)
        );
        assert_eq!(
            box_reply("Confirm.", (SEND, STOP, EDITS), ASKED),
            Reply::Answer(true)
        );
        // a send run together before the confirm, the instruction heard again
        for t in [
            "Delete everything. Blitz edit. Delete everything. Blitzsend. Confirm.",
            "Blitz edit. Shorter. Blitzend. Confirm.",
        ] {
            assert_eq!(
                box_reply(t, (SEND, STOP, EDITS), ASKED),
                Reply::Answer(true),
                "{t}"
            );
        }
    }
}
