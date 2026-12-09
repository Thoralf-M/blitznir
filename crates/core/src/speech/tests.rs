use super::*;

fn langs(l: &[&str]) -> Vec<String> {
    l.iter().map(|s| s.to_string()).collect()
}

#[test]
fn german_and_english_fit_latin_languages() {
    let de_en = langs(&["de", "en"]);
    assert!(fits("Hey Blitz, größer und schöner. Blitz send.", &de_en));
    assert!(fits("", &de_en));
    assert!(fits("1, 2, 3 — 50 %", &de_en));
}

#[test]
fn japanese_or_cyrillic_does_not_fit_german_and_english() {
    let de_en = langs(&["de", "en"]);
    assert!(!fits("うん。", &de_en));
    assert!(!fits("Blitzstock блитшок.", &de_en));
    assert!(fits("うん。", &langs(&["ja"])));
}

#[test]
fn ctc_text_drops_punctuation_and_case_but_keeps_decimals() {
    assert_eq!(ctc_text("Hey  Blitz, Send!", true), "hey blitz send");
    assert_eq!(ctc_text("Version 2.5.", true), "version 2.5");
    assert_eq!(ctc_text("Größe", true), "grösse");
    assert_eq!(ctc_text("a.b c", false), "a.bc");
}

/// Logits that make the path obvious: frame f strongly prefers `best[f]`.
fn logits(best: &[usize], labels: usize) -> Vec<f32> {
    let mut l = vec![0.0; best.len() * labels];
    for (f, &b) in best.iter().enumerate() {
        l[f * labels + b] = 10.0;
    }
    l
}

#[test]
fn ctc_ends_follow_the_frames_each_label_wins() {
    // labels 0, 1; blank 2: blank blank 0 0 blank 1 blank
    let l = logits(&[2, 2, 0, 0, 2, 1, 2], 3);
    assert_eq!(ctc_ends(&l, 3, &[0, 1], 2), Some(vec![4, 6]));
}

#[test]
fn ctc_ends_split_a_repeated_label_by_a_blank() {
    // "aa" needs a blank between its two a's
    let l = logits(&[0, 1, 0, 1], 2);
    assert_eq!(ctc_ends(&l, 2, &[0, 0], 1), Some(vec![1, 3]));
}

#[test]
fn ctc_ends_fail_on_too_few_frames() {
    let l = logits(&[0], 2);
    assert_eq!(ctc_ends(&l, 2, &[0, 0], 1), None);
    assert_eq!(ctc_ends(&l, 2, &[], 1), Some(vec![]));
}
