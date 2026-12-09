//! Word end times for Cohere's transcript: its encoder's CTC head (a small graph from
//! rjwittams' export) scores each 80 ms frame, core's Viterbi alignment places the words.
//! The CTC vocabulary is the tokenizer's pieces, normalized and deduplicated in id order,
//! exactly as Transformers' Cohere ASR v2 processor builds it (14964 pieces + blank).

use blitznir_core::{Result, platform::Token, speech};
use std::collections::HashMap;
use tokenizers::{NormalizedString, Normalizer, Tokenizer, normalizers::unicode::NFKC};

/// One encoder frame: 8 feature frames of 10 ms.
const FRAME_S: f32 = 0.08;
const WORD_START: char = '\u{2581}';

/// NFKC, then core's CTC spelling.
fn ctc_text(s: &str, spaces: bool) -> String {
    let mut n = NormalizedString::from(s);
    match NFKC.normalize(&mut n) {
        Ok(()) => speech::ctc_text(n.get(), spaces),
        Err(_) => speech::ctc_text(s, spaces),
    }
}

/// A tokenizer piece as a CTC piece: byte-fallback pieces as they are, else its word-start
/// mark kept and the rest spelled as a piece ("" if nothing is left).
fn ctc_piece(piece: &str) -> String {
    let is_byte = piece.len() == 6 && piece.starts_with("<0x") && piece.ends_with('>');
    if is_byte {
        return piece.to_string();
    }
    let (mark, body) = match piece.strip_prefix(WORD_START) {
        Some(rest) => (WORD_START.to_string(), rest),
        None => (String::new(), piece),
    };
    let body = ctc_text(body, false);
    match body.is_empty() {
        true => String::new(),
        false => mark + &body,
    }
}

pub struct Vocab(HashMap<String, usize>);

impl Vocab {
    pub fn new(tok: &Tokenizer) -> Vocab {
        let special: Vec<u32> = (tok.get_added_tokens_decoder().into_iter())
            .filter(|(_, t)| t.special)
            .map(|(id, _)| id)
            .collect();
        let mut map = HashMap::from([("<unk>".to_string(), 0)]);
        for id in 0..tok.get_vocab_size(true) as u32 {
            let Some(piece) = tok.id_to_token(id).filter(|_| !special.contains(&id)) else {
                continue;
            };
            let p = ctc_piece(&piece);
            if !p.is_empty() && !map.contains_key(&p) {
                map.insert(p, map.len());
            }
        }
        Vocab(map)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// A word's CTC labels: its normalized text tokenized again, piece by piece.
    fn labels(&self, tok: &Tokenizer, word: &str) -> Vec<usize> {
        let text = ctc_text(word, true);
        let Ok(enc) = tok.encode(text.as_str(), false) else {
            return vec![];
        };
        (enc.get_tokens().iter())
            .filter_map(|p| match p.as_str() {
                "<unk>" => Some(0),
                p => self.0.get(&ctc_piece(p)).copied(),
            })
            .collect()
    }
}

/// The generated ids as words (a word starts at a piece with the word-start mark), each a
/// token with a leading space and no time yet.
pub fn words(tok: &Tokenizer, ids: &[u32]) -> Vec<Token> {
    let mut groups: Vec<Vec<u32>> = vec![];
    for &id in ids {
        let starts = tok
            .id_to_token(id)
            .is_some_and(|p| p.starts_with(WORD_START));
        match groups.last_mut() {
            Some(g) if !starts => g.push(id),
            _ => groups.push(vec![id]),
        }
    }
    (groups.iter())
        .filter_map(|g| tok.decode(g, true).ok())
        .map(|w| w.trim().to_string())
        .filter(|w| !w.is_empty())
        .map(|w| Token::new(&format!(" {w}"), 0.0))
        .collect()
}

/// The unique labels to ask the CTC graph for, and each word's labels as indices into them.
pub fn targets(vocab: &Vocab, tok: &Tokenizer, words: &[Token]) -> (Vec<i64>, Vec<Vec<usize>>) {
    let per_word: Vec<Vec<usize>> = words.iter().map(|w| vocab.labels(tok, &w.text)).collect();
    let mut uniq: Vec<usize> = per_word.iter().flatten().copied().collect();
    uniq.sort_unstable();
    uniq.dedup();
    let index = |l: &usize| uniq.binary_search(l).unwrap_or_default();
    let per_word = (per_word.iter())
        .map(|ls| ls.iter().map(index).collect())
        .collect();
    (uniq.into_iter().map(|l| l as i64).collect(), per_word)
}

/// Sets each word's end from the CTC logits (frames × (labels + blank), blank last); a word
/// without labels (a lone dash) ends with the one before it. Leaves the times at 0 when the
/// alignment fails.
pub fn place(
    words: &mut [Token],
    per_word: &[Vec<usize>],
    logits: &[f32],
    labels: usize,
) -> Result<()> {
    let flat: Vec<usize> = per_word.iter().flatten().copied().collect();
    let Some(ends) = speech::ctc_ends(logits, labels + 1, &flat, labels) else {
        log::warn!("word times: the transcript does not fit the audio");
        return Ok(());
    };
    let (mut at, mut end) = (0, 0.0);
    for (w, ls) in words.iter_mut().zip(per_word) {
        if !ls.is_empty() {
            at += ls.len();
            end = ends[at - 1] as f32 * FRAME_S;
        }
        w.end_s = end;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_keep_their_word_start_and_lose_punctuation() {
        assert_eq!(ctc_piece("\u{2581}Blitz,"), "\u{2581}blitz");
        assert_eq!(ctc_piece(","), "");
        assert_eq!(ctc_piece("<0xE3>"), "<0xE3>");
        assert_eq!(ctc_piece("\u{2581}"), "");
    }
}
