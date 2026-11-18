//! Find in a chat: where a query occurs in its pieces (the paragraphs the
//! chat's selection runs over), as selection points.

use super::select::{Piece, Point};

/// Where `query` occurs in `pieces`, ignoring case, in order: each match's
/// start and end as (piece, UTF-16 offset). A match stays in its piece; a
/// blank query finds nothing.
pub fn find(pieces: &[Piece], query: &str) -> Vec<(Point, Point)> {
    let q: Vec<char> = query.trim().chars().flat_map(char::to_lowercase).collect();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (k, p) in pieces.iter().enumerate() {
        // each char lowered, with the UTF-16 offset of the char it came from
        let mut low = Vec::new();
        let mut at = 0;
        for c in p.text.chars() {
            low.extend(c.to_lowercase().map(|l| (l, at)));
            at += c.len_utf16();
        }
        let end = |i: usize| low.get(i).map_or(at, |&(_, o)| o);
        let mut i = 0;
        while i + q.len() <= low.len() {
            if low[i..i + q.len()]
                .iter()
                .map(|&(c, _)| c)
                .eq(q.iter().copied())
            {
                out.push(((k, low[i].1), (k, end(i + q.len()))));
                i += q.len();
            } else {
                i += 1;
            }
        }
    }
    out
}

/// One run's `text`, starting at UTF-16 offset `from` of its paragraph,
/// cut at the edges of `marks` (UTF-16 ranges over the paragraph): each part
/// and whether a mark holds it, so a marked part can be drawn apart.
pub fn cut(text: &str, from: usize, marks: &[(usize, usize)]) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut at = from;
    for c in text.chars() {
        let marked = marks.iter().any(|&(a, b)| a <= at && at < b);
        match out.last_mut() {
            Some((part, m)) if *m == marked => part.push(c),
            _ => out.push((c.to_string(), marked)),
        }
        at += c.len_utf16();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(texts: &[&str]) -> Vec<Piece> {
        let piece = |t: &&str| Piece {
            text: t.to_string(),
            sep: "\n",
        };
        texts.iter().map(piece).collect()
    }

    #[test]
    fn every_match_in_order_ignoring_case() {
        let p = pieces(&["Coffee, coffee", "no", "COFFEE beans"]);
        let found = find(&p, "coffee");
        assert_eq!(
            found,
            vec![((0, 0), (0, 6)), ((0, 8), (0, 14)), ((2, 0), (2, 6))]
        );
        assert_eq!(find(&p, "  Coffee "), found, "the query trimmed");
    }

    #[test]
    fn offsets_are_utf16_and_case_folds_beyond_ascii() {
        // the emoji is two UTF-16 units: the match starts after them
        let p = pieces(&["👋 Über Straße", "über"]);
        assert_eq!(find(&p, "über"), vec![((0, 3), (0, 7)), ((1, 0), (1, 4))]);
        assert_eq!(find(&p, "STRASSE"), vec![], "no fold of ß to ss");
        assert_eq!(find(&p, "straße"), vec![((0, 8), (0, 14))]);
    }

    #[test]
    fn nothing_for_a_blank_query_or_across_pieces() {
        let p = pieces(&["shop", "ping"]);
        assert!(find(&p, "  ").is_empty());
        assert!(
            find(&p, "shopping").is_empty(),
            "a match stays in its piece"
        );
        assert_eq!(find(&p, "pp"), vec![], "the p of each piece is no match");
        assert_eq!(
            find(&pieces(&["aaa"]), "aa"),
            vec![((0, 0), (0, 2))],
            "no overlap"
        );
    }

    #[test]
    fn a_run_is_cut_at_the_marks_edges() {
        let marks = [(2, 5), (8, 9)];
        // a run from offset 0: "ab" "cde" "fgh" "i" "j"
        let parts = cut("abcdefghij", 0, &marks);
        let want = [
            ("ab", false),
            ("cde", true),
            ("fgh", false),
            ("i", true),
            ("j", false),
        ];
        let want: Vec<_> = want.iter().map(|&(t, m)| (t.to_string(), m)).collect();
        assert_eq!(parts, want);
        // the same run starting at offset 4 of its paragraph
        let late = cut("xyz", 4, &marks);
        assert_eq!(
            late,
            vec![("x".to_string(), true), ("yz".to_string(), false)]
        );
        assert_eq!(cut("no", 0, &[]), vec![("no".to_string(), false)]);
        assert!(cut("", 3, &marks).is_empty());
    }

    #[test]
    fn cut_counts_utf16_as_the_marks_do() {
        // the emoji is two units: the mark (2, 3) is the space after it
        assert_eq!(
            cut("👋 x", 0, &[(2, 3)]),
            vec![
                ("👋".to_string(), false),
                (" ".to_string(), true),
                ("x".to_string(), false)
            ]
        );
    }
}
