//! A model that previews apart from the text it keeps.
use super::*;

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
fn a_failed_kept_decode_keeps_the_live_words() {
    struct OnlyLive(FakeRecognizer);
    impl Recognizer for OnlyLive {
        fn transcribe(&mut self, _: &[f32]) -> Result<Vec<Token>> {
            Err(crate::Error::Stt("ORT".into()))
        }
        fn preview(&mut self, pcm: &[f32]) -> Result<Vec<Token>> {
            self.0.transcribe(pcm)
        }
    }
    let t = timeline(&[words_from("a b c d", 0.0, 0.4)]);
    let (_, text) = run(&mut OnlyLive(t.recognizer()), &t.audio(2.5));
    assert_eq!(text, "a b c d");
}
