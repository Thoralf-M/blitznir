use super::*;
use crate::platform::{
    Token,
    fake::{FakeRecognizer, Timeline},
};
use std::sync::{Arc, Mutex};

const CFG: SegConfig = SegConfig {
    silence_rms: 0.01,
    max_s: 15.0,
    live: true,
};

/// Consecutive words of `each` seconds from `start`.
fn words_from(text: &str, start: f64, each: f64) -> Vec<(String, f64, f64)> {
    text.split(' ')
        .enumerate()
        .map(|(i, w)| {
            (
                w.to_string(),
                start + i as f64 * each,
                start + (i + 1) as f64 * each,
            )
        })
        .collect()
}

fn timeline(parts: &[Vec<(String, f64, f64)>]) -> Timeline {
    let all: Vec<(&str, f64, f64)> = parts
        .iter()
        .flatten()
        .map(|(w, s, e)| (w.as_str(), *s, *e))
        .collect();
    Timeline::new(&all)
}

/// Feed `pcm` in 0.35 s ticks; returns (tick end time, output) pairs and the final text.
fn run(rec: &mut dyn Recognizer, pcm: &[f32]) -> (Vec<(f32, Out)>, String) {
    let mut seg = Segmenter::new(CFG);
    let mut outs = vec![];
    for (i, chunk) in pcm.chunks(TICK).enumerate() {
        let at = secs((i + 1) * TICK);
        outs.extend(seg.push(rec, chunk).unwrap().into_iter().map(|o| (at, o)));
    }
    let text = seg.finish(rec, &[]).unwrap();
    (outs, text)
}

fn commits(outs: &[(f32, Out)]) -> Vec<(f32, String)> {
    outs.iter()
        .filter_map(|(t, o)| {
            if let Out::Committed(c) = o {
                Some((*t, c.clone()))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn silence_is_never_decoded() {
    let t = Timeline::new(&[]);
    let mut rec = t.recognizer();
    let (outs, text) = run(&mut rec, &t.audio(5.0));
    assert_eq!(rec.calls, 0);
    assert_eq!(text, "");
    assert!(commits(&outs).is_empty());
}

#[test]
fn batch_decodes_only_where_a_segment_ends_and_commits_the_same_text() {
    let text: Vec<String> = (0..34).map(|i| format!("w{i}")).collect();
    let t = timeline(&[
        words_from("a b c d e f g h", 0.0, 0.4),
        words_from(&text.join(" "), 4.0, 0.5),
    ]);
    let mut live = t.recognizer();
    let (_, live_text) = run(&mut live, &t.audio(22.0));
    let mut batch = t.recognizer();
    let mut seg = Segmenter::new(SegConfig { live: false, ..CFG });
    for chunk in t.audio(22.0).chunks(TICK) {
        seg.push(&mut batch, chunk).unwrap();
    }
    assert_eq!(seg.finish(&mut batch, &[]).unwrap(), live_text);
    assert!(
        batch.calls <= 4,
        "a pause, a cap, the end: {} decodes",
        batch.calls
    );
    assert!(live.calls > 40);
}

/// Keeps the fake's words, previews each as "x" (the third preview fails); counts the previews.
struct TwoPass(FakeRecognizer, usize);

impl Recognizer for TwoPass {
    fn transcribe(&mut self, pcm: &[f32]) -> Result<Vec<Token>> {
        self.0.transcribe(pcm)
    }

    fn preview(&mut self, pcm: &[f32]) -> Result<Vec<Token>> {
        self.1 += 1;
        if self.1 == 3 {
            return Err(crate::Error::Stt("ORT".into()));
        }
        let x = |t: Token| Token::new(" x", t.end_s);
        Ok(self.0.transcribe(pcm)?.into_iter().map(x).collect())
    }
}

#[test]
fn live_ticks_preview_a_failed_preview_is_skipped_and_only_the_kept_text_is_transcribed() {
    let t = timeline(&[words_from("a b c d e f g h", 0.0, 0.4)]);
    let mut rec = TwoPass(t.recognizer(), 0);
    let (outs, text) = run(&mut rec, &t.audio(5.0));
    assert_eq!(commits(&outs)[0].1, "a b c d e f g h ");
    assert_eq!(text, "a b c d e f g h");
    assert!(rec.1 > 5 && rec.0.calls - rec.1 <= 2, "the cut and the end");
}

#[test]
fn a_pause_cuts_once_the_segment_is_3_s_long() {
    // a 0.8 s pause at 1.0 s is too early to cut; the one at 4.2 s cuts
    let t = timeline(&[
        words_from("a b", 0.0, 0.5),
        words_from("c d e f g h", 1.8, 0.4),
        words_from("i j", 5.0, 0.4),
    ]);
    let mut rec = t.recognizer();
    let (outs, text) = run(&mut rec, &t.audio(6.5));
    let c = commits(&outs);
    assert_eq!(c[0].1, "a b c d e f g h ");
    assert!(c[0].0 >= 4.7 && c[0].0 < 5.1, "first cut at {}", c[0].0);
    assert_eq!(text, "a b c d e f g h i j");
}

#[test]
fn the_hard_cap_cuts_mid_speech_and_re_feeds_from_the_last_word() {
    let text: Vec<String> = (0..34).map(|i| format!("w{i}")).collect();
    let t = timeline(&[words_from(&text.join(" "), 0.0, 0.5)]);
    let starts = Arc::new(Mutex::new(vec![]));
    let (t2, s2) = (t.clone(), starts.clone());
    let mut rec = FakeRecognizer::new(move |pcm| {
        s2.lock().unwrap().push(Timeline::offset(pcm));
        Ok(t2.tokens(pcm))
    });
    let (outs, final_text) = run(&mut rec, &t.audio(18.0));
    let c = commits(&outs);
    assert!((c[0].0 - 15.05).abs() < 1e-3, "cap cut at {}", c[0].0);
    assert_eq!(
        c[0].1,
        format!("{} ", text[..26].join(" ")),
        "words ending ≤ 13.05 s"
    );
    let starts = starts.lock().unwrap();
    assert!(
        starts.iter().any(|s| (s - 12.0).abs() < 1e-3),
        "the next segment starts 1 s before w25's end (13.0 s): {starts:?}"
    );
    assert_eq!(final_text, text.join(" "));
    for (_, o) in &outs {
        if let Out::Target(target) = o {
            assert!(
                final_text.starts_with(target.trim_end()),
                "{target:?} is not settled text"
            );
        }
    }
}

/// A word spoken across the cap's cut (w26, 13.0–13.5 s, the cut at
/// 13.05 s) is not committed, and a buffer that starts inside it hears only
/// its end: the model drops such a fragment ("…auch anschauen blitz send"
/// typed "anschauen", then lost it). The next segment starts where the last
/// committed word ended, so it hears the word whole.
#[test]
fn a_word_across_the_cap_cut_is_heard_whole_after_it() {
    let text: Vec<String> = (0..34).map(|i| format!("w{i}")).collect();
    let t = timeline(&[words_from(&text.join(" "), 0.0, 0.5)]);
    let t2 = t.clone();
    let mut rec = FakeRecognizer::new(move |pcm| {
        let start = Timeline::offset(pcm);
        let begun = |w: &(String, f64, f64)| w.1 + 1e-6 < start;
        let fragment: Vec<String> = t2
            .words()
            .filter(|w| begun(w))
            .map(|w| w.0.clone())
            .collect();
        Ok(t2
            .tokens(pcm)
            .into_iter()
            .filter(|tok| !fragment.iter().any(|f| tok.text.trim() == f))
            .collect())
    });
    let (_, final_text) = run(&mut rec, &t.audio(18.0));
    assert_eq!(final_text, text.join(" "));
}

/// Music, no new words: the model re-hears one old word just past the cut
/// on every decode. The segment still shrinks at each cap cut and never
/// outgrows the cap, or every tick would decode all of it.
#[test]
fn a_word_reheard_in_music_never_grows_the_segment() {
    let t = Timeline::new(&[("la", 0.0, 40.0)]);
    let longest = Arc::new(Mutex::new(0.0_f32));
    let l2 = longest.clone();
    let mut rec = FakeRecognizer::new(move |pcm| {
        let mut l = l2.lock().unwrap();
        *l = l.max(secs(pcm.len()));
        Ok(vec![Token::new(" la", 1.1_f32.min(secs(pcm.len())))])
    });
    run(&mut rec, &t.audio(40.0));
    let longest = *longest.lock().unwrap();
    assert!(longest < CFG.max_s + 0.5, "a {longest} s segment");
}

#[test]
fn overlap_duplicates_are_skipped_by_time_then_by_text() {
    // voice 0–3 s, a pause, voice again: the cut at 3.5 s re-feeds 1.5–3.5 s, skip = 2.0 s
    let t = Timeline::new(&[("x", 0.0, 3.0), ("y", 3.8, 4.2)]);
    let mut rec = FakeRecognizer::new(|pcm| {
        let (start, dur) = (Timeline::offset(pcm), secs(pcm.len()));
        let script: &[(&str, f32)] = if start == 0.0 {
            &[(" Hello", 1.0), (" big", 2.0), (" world", 2.9)]
        } else if (start - 1.5).abs() < 1e-3 {
            // "Hello" and "world" end before the cut (1.5 s into the segment):
            // dropped by time. "again" is new.
            &[(" Hello", 0.3), (" world", 1.8), (" again", 2.05)]
        } else {
            &[]
        };
        Ok(script
            .iter()
            .filter(|(_, e)| *e <= dur)
            .map(|(w, e)| Token::new(w, *e))
            .collect())
    });
    let (outs, text) = run(&mut rec, &t.audio(6.0));
    assert_eq!(commits(&outs)[0], (3.5, "Hello big world ".to_string()));
    assert_eq!(text, "Hello big world again");
}

/// "Hello there this is done." then "Next words." after `pause_s`; a decode
/// that hears the next words keeps the first dot only if `with_next` (a
/// real model punctuates by what follows: a sentence end, or a hesitation).
fn dotted(pause_s: f64, with_next: bool) -> String {
    let first = words_from("Hello there this is done.", 0.0, 0.64);
    let next_at = 3.2 + pause_s;
    let second = words_from("Next words.", next_at, 0.6);
    let end = next_at + 1.2 + 1.0;
    let t = timeline(&[first, second]);
    let pcm = t.audio(end);
    let mut rec = FakeRecognizer::new(move |pcm| {
        let mut toks = t.tokens(pcm);
        let hears_next = Timeline::offset(pcm) + f64::from(secs(pcm.len())) > next_at;
        if hears_next && !with_next {
            // the first sentence's dot, as its own token or on its word
            let first_end = (next_at - Timeline::offset(pcm)) as f32;
            toks.retain(|tok| !(tok.text == "." && tok.end_s < first_end));
            for tok in &mut toks {
                tok.text = tok.text.replace("done.", "done");
            }
        }
        Ok(toks)
    });
    run(&mut rec, &pcm).1
}

#[test]
fn a_sentence_dot_survives_a_long_pause() {
    assert_eq!(dotted(1.6, false), "Hello there this is done. Next words.");
}

#[test]
fn a_hesitation_dot_is_dropped() {
    assert_eq!(dotted(0.7, false), "Hello there this is done next words.");
}

#[test]
fn a_short_pause_keeps_the_dot_the_next_decode_writes() {
    assert_eq!(dotted(0.7, true), "Hello there this is done. Next words.");
}

#[test]
fn a_lone_dot_before_any_words_ends_no_sentence() {
    // a breath heard as "." alone, a long pause, then the first words
    let t = timeline(&[
        words_from(".", 0.0, 3.2),
        words_from("Next words.", 4.8, 0.6),
    ]);
    let (outs, text) = run(&mut t.recognizer(), &t.audio(7.2));
    assert_eq!(text, "Next words.");
    for (_, o) in &outs {
        if let Out::Target(target) = o {
            assert!(!target.starts_with('.'), "typed {target:?}");
        }
    }
}

#[test]
fn tokens_are_grouped_into_words() {
    let w = words(vec![
        Token::new(" Sch", 0.16),
        Token::new("öne", 0.48),
        Token::new(" ", 1.2),
        Token::new("Ö", 1.44),
        Token::new(".", 3.0),
    ]);
    let got: Vec<(&str, f32)> = w.iter().map(|w| (w.text.as_str(), w.end_s)).collect();
    assert_eq!(got, [(" Schöne", 0.48), (" Ö.", 3.0)]);
}

#[test]
fn the_last_dot_survives_a_stop_right_after_the_pause_cut() {
    // voice 0–3.2 s, stop at 4.2 s: the pause cut at 3.85 s strips the dot
    // and re-feeds 1.85–3.85 s. The recognizer puts the dot 0.5 s after the
    // word, still before the cut: the last decode has nothing new, and the
    // dot held back at the cut ends the text.
    let t = Timeline::new(&[("x", 0.0, 3.2)]);
    let mut rec = FakeRecognizer::new(|pcm| {
        let (start, dur) = (Timeline::offset(pcm), secs(pcm.len()));
        let script: &[(&str, f32)] = if start == 0.0 {
            &[(" Hello", 1.0), (" there", 2.0), (" done", 3.0), (".", 3.2)]
        } else if (start - 1.85).abs() < 1e-3 {
            &[(" done", 1.2), (".", 1.7)]
        } else {
            &[]
        };
        Ok(script
            .iter()
            .filter(|(_, e)| *e <= dur)
            .map(|(w, e)| Token::new(w, *e))
            .collect())
    });
    let (outs, text) = run(&mut rec, &t.audio(4.2));
    assert_eq!(commits(&outs)[0], (3.85, "Hello there done ".to_string()));
    assert_eq!(text, "Hello there done.");
}

/// The real one (Phonon through a speaker, a 0.8 s pause): the re-fed
/// boundary word comes back as "done." ending just before the cut (0.1 s).
/// With the next words heard it keeps its dot; written
/// without one (a hesitation), the sentence goes on.
fn reheard(dot: bool) -> String {
    // voice 0–3.2 s and 3.9–5.5 s: the pause cut at 3.85 s re-feeds from 1.85 s
    let t = Timeline::new(&[("x", 0.0, 3.2), ("y", 3.9, 5.5)]);
    let mut rec = FakeRecognizer::new(move |pcm| {
        let (start, dur) = (Timeline::offset(pcm), secs(pcm.len()));
        let script: &[(&str, f32)] = match (start == 0.0, dot) {
            (true, _) => &[(" Hello", 1.0), (" there", 2.0), (" done", 3.0), (".", 3.2)],
            (false, true) => &[
                (" done", 1.5),
                (".", 1.9),
                (" Next", 2.9),
                (" words", 3.4),
                (".", 3.5),
            ],
            (false, false) => &[(" done", 1.5), (" next", 2.9), (" words", 3.4), (".", 3.5)],
        };
        Ok(script
            .iter()
            .filter(|(_, e)| *e <= dur)
            .map(|(w, e)| Token::new(w, *e))
            .collect())
    });
    run(&mut rec, &t.audio(5.8)).1
}

#[test]
fn a_reheard_dot_just_before_the_cut_ends_the_sentence() {
    assert_eq!(reheard(true), "Hello there done. Next words.");
    assert_eq!(reheard(false), "Hello there done next words.");
}

/// Live through a speaker: "…at 5 30" committed at a pause cut, then the
/// stop's last decode re-heard the overlap and wrote the time anew, ending
/// 0.2 s before the cut: "at 5 30 5.30", which no textual overlap
/// check catches. After a pause cut only words past the cut are new.
#[test]
fn a_word_reheard_after_a_pause_cut_is_not_typed_twice() {
    // voice 0–3.2 s, stop at 4.2 s: the pause cut at 3.85 s re-feeds from 1.85 s
    let t = Timeline::new(&[("x", 0.0, 3.2)]);
    let mut rec = FakeRecognizer::new(|pcm| {
        let (start, dur) = (Timeline::offset(pcm), secs(pcm.len()));
        let script: &[(&str, f32)] = if start == 0.0 {
            &[(" Anna", 1.0), (" at", 2.0), (" 5", 2.6), (" 30", 3.1)]
        } else {
            &[(" at", 0.2), (" 5.30", 1.8)]
        };
        Ok(script
            .iter()
            .filter(|(_, e)| *e <= dur)
            .map(|(w, e)| Token::new(w, *e))
            .collect())
    });
    let (_, text) = run(&mut rec, &t.audio(4.2));
    assert_eq!(text, "Anna at 5 30");
}
