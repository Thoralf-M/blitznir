//! How a word sounds and how far two words are apart: the matching under
//! the wake text rules.

/// A word's rough sound: its consonants, voiced and voiceless alike (b/p,
/// d/t, g/k, z/s, v/w/f), j read as y, no vowels, no doubles.
pub(super) fn sound(word: &str) -> String {
    let mut out = String::new();
    let latin: String = word
        .chars()
        .flat_map(char::to_lowercase)
        .map(latin)
        .collect();
    // a German "th" is an s: "that" said as "set"
    let latin = latin.replace("th", "s");
    // a German "St" is said "scht": "Stopp" reached the speech model as "штоп"
    let latin = latin.replace("sht", "st");
    // an x is said ks: "фикс" for "fix"
    let latin = latin.replace('x', "ks");
    for c in latin.chars() {
        let c = match c {
            'b' => 'p',
            'd' => 't',
            'g' | 'c' | 'q' => 'k',
            'z' => 's',
            'v' | 'w' => 'f',
            'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'j' | 'ä' | 'ö' | 'ü' => continue,
            c if c.is_alphabetic() => c,
            _ => continue,
        };
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// A Cyrillic letter in Latin ones, else the letter: the speech model wrote
/// a German speaker's "hey blitz" as "Хей, плют".
pub(super) fn latin(c: char) -> String {
    const FROM: &str = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя";
    const TO: [&str; 33] = [
        "a", "b", "v", "g", "d", "e", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r",
        "s", "t", "u", "f", "h", "ts", "ch", "sh", "sch", "", "y", "", "e", "yu", "ya",
    ];
    match FROM.chars().position(|f| f == c) {
        Some(i) => TO[i].to_string(),
        None => c.to_string(),
    }
}

/// Whether `said` is a command's later word `want` as an accent leaves it:
/// one sound and one letter off at most, "th" read as s, a last t as d, a
/// leading vowel dropped. "Ascend", "Ascent", "sind" pass for "send"; "ist",
/// "end", "Ende", "wind" do not (but see `command`'s "Blitz end."): "Blitz ist Qursch" once pressed Return.
pub(super) fn heard_as(said: &str, want: &str) -> bool {
    let spell = |w: &str| {
        let s = letters(w).replace("th", "s");
        match s.strip_suffix('t') {
            Some(head) => format!("{head}d"),
            None => s,
        }
    };
    let (a, b) = (spell(said), spell(want));
    let bare = a.trim_start_matches(['a', 'e', 'i', 'o', 'u']);
    // and the same first letter: "end", "hat", "pad" are not "send", "that"
    let near = |x: &str| x.chars().next() == b.chars().next() && distance(x, &b) <= 1;
    let spelt = near(&a) || near(bare);
    spelt && distance(&sound(said), &sound(want)) <= 1
}

pub(super) fn letters(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Edit distance in characters.
pub(super) fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(prev + usize::from(ca != *cb));
            (prev, row[j + 1]) = (row[j + 1], next);
        }
    }
    row[b.len()]
}

/// A command's first word as said: within a letter, or its sound (the speech
/// model wrote "blitz" as "Блиц" and "Плитс" for a speaker it took for Russian).
pub(super) fn opens(said: &str, head: &str) -> bool {
    let (said, head) = (letters(said), letters(head));
    let slack = (head.chars().count() / 4).max(1);
    distance(&said, &head) <= slack || sound(&said) == sound(&head)
}

/// A word's bare bones by ear, for a phrase said with an accent the speech
/// model took for another language: [`sound`], then r as l, no h or k
/// before it, no s after ("hey blitz", "Эй, плит", "Хей, брит", "Хейбрид",
/// "Hablit" are all "plt").
pub(super) fn bones(text: &str) -> String {
    let s: String = sound(text)
        .chars()
        .map(|c| if c == 'r' { 'l' } else { c })
        .collect();
    let mut out = String::new();
    for c in s.chars() {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    let s = out.trim_start_matches(['h', 'k']);
    s.strip_suffix('s').unwrap_or(s).to_string()
}
