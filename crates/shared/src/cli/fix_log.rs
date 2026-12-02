//! `blitznir listen`'s stand-in for the app's side of `[wake] fix`: no model,
//! a box up from its ask to its answer (as the app's: words said then change
//! it, a send or confirm applies it); each step printed as a tab-separated line for scripts
//! (scripts/edit-audio/run.py reads them).

use crate::hands::{Fix, Hands};
use std::{
    io::Write,
    sync::atomic::{AtomicBool, Ordering},
};

/// One line: `FIX<TAB>step<TAB>fields…`, tabs and line breaks in a field as spaces.
fn line(fields: &[&str]) {
    let clean: Vec<String> = fields
        .iter()
        .map(|f| f.replace(['\t', '\n'], " "))
        .collect();
    let _ = writeln!(std::io::stdout().lock(), "FIX\t{}", clean.join("\t"));
}

/// Logs every fix; "confirm" or "cancel" answers one asked. Confirm stands
/// for the model's edit by leaving the screen's text as it was.
pub fn install(hands: &Hands) {
    let asked = AtomicBool::new(false);
    hands.on_fix(move |f| match f {
        Fix::Heard(said) => {
            line(&["heard", &said]);
            true
        }
        Fix::Listening(_) => {
            line(&["listening"]);
            true
        }
        Fix::Up => asked.load(Ordering::Acquire),
        Fix::Ending(said) => {
            line(&["ending", &said]);
            true
        }
        Fix::More(more) => {
            line(&["more", more.as_deref().unwrap_or("?")]);
            asked.load(Ordering::Acquire)
        }
        Fix::Ask(ask) => {
            let typed = ask.typed.unwrap_or_else(|e| format!("ERR {e}"));
            line(&["ask", &typed, &ask.instruction]);
            asked.store(true, Ordering::Release);
            true
        }
        Fix::Answer(yes) => {
            let word = if yes { "confirm" } else { "cancel" };
            if !asked.swap(false, Ordering::AcqRel) {
                line(&[word, "none"]);
                return false;
            }
            line(&[word, "asked"]);
            true
        }
    });
}
