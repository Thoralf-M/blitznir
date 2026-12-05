//! A dictation no command cut (ended by its pause): a "blitz"-like word near
//! its end asks the model about missed tries; without one, nothing is asked.

use super::*;
use crate::dictation::Tidy;
use std::sync::atomic::{AtomicUsize, Ordering};

fn ended_by_pause(said: &str, asked: &Arc<AtomicUsize>) -> String {
    let e = env();
    let w = words_from(said, 0.0, 0.6);
    let t = Timeline::new(&w);
    let pcm = t.audio(8.0);
    let n = asked.clone();
    let o = Opts {
        commands: vec!["blitz stop".into(), "blitz send, blitz end".into()],
        // the model as logged: the try starts at word 7 of the end
        tidy: Some(Tidy(Arc::new(move |text, command| {
            n.fetch_add(1, Ordering::SeqCst);
            crate::tasks::tidy_cut(text, "7", command)
        }))),
        ..opts(true)
    };
    session(&e, &mut t.recognizer(), pcm, &o)
}

#[test]
fn tries_left_by_a_pause_ending_come_off_by_the_model() {
    let asked = Arc::new(AtomicUsize::new(0));
    let text = ended_by_pause("Es ist immer noch nicht klar blitz stopp stop", &asked);
    assert_eq!(text, "Es ist immer noch nicht klar");
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[test]
fn an_end_without_a_blitz_like_word_asks_nothing() {
    let asked = Arc::new(AtomicUsize::new(0));
    let text = ended_by_pause("Das ist ein ganz normaler Test heute Abend", &asked);
    assert_eq!(text, "Das ist ein ganz normaler Test heute Abend");
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

/// The spotter's stop cut off, as logged: "A", the try's first word as
/// heard, stayed alone after the last sentence.
#[test]
fn a_lone_word_a_stop_cut_left_goes_too() {
    let e = env();
    let t = Timeline::new(&words_from("It could be better. A blitz stop.", 0.0, 0.6));
    let o = opts(true);
    *crate::lock(&o.stop) = ("blitz stop".into(), false);
    let text = session(&e, &mut t.recognizer(), t.audio(8.0), &o);
    assert_eq!(text, "It could be better.");
    assert_eq!(e.platform.screen(), text);
}
