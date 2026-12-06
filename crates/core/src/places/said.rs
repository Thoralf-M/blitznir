//! The fixed presses said as they are: no model asked.

use super::Press;

/// The fixed presses by their exact words (EN/DE), asked before the model:
/// no list to gather (~1 s) and no label to confuse ("nach oben" went to the
/// top three times as entries were added). Anything else goes to the model.
const SAID: &[(&str, Press)] = &[
    ("pause", Press::PlayPause),
    ("play", Press::PlayPause),
    ("music", Press::PlayPause),
    ("play music", Press::PlayPause),
    ("musik", Press::PlayPause),
    ("weiter", Press::PlayPause),
    ("weiter spielen", Press::PlayPause),
    ("continue", Press::PlayPause),
    ("resume", Press::PlayPause),
    ("stop music", Press::PlayPause),
    ("stopp musik", Press::PlayPause),
    ("musik stopp", Press::PlayPause),
    ("next song", Press::NextTrack),
    ("next track", Press::NextTrack),
    ("skip", Press::NextTrack),
    ("nächstes lied", Press::NextTrack),
    ("nächster song", Press::NextTrack),
    ("previous song", Press::PreviousTrack),
    ("previous track", Press::PreviousTrack),
    ("vorheriges lied", Press::PreviousTrack),
    ("letztes lied", Press::PreviousTrack),
    ("scroll up", Press::ScrollUp),
    ("up", Press::ScrollUp),
    ("nach oben", Press::ScrollUp),
    ("hoch", Press::ScrollUp),
    ("scroll hoch", Press::ScrollUp),
    ("scroll down", Press::ScrollDown),
    ("down", Press::ScrollDown),
    ("nach unten", Press::ScrollDown),
    ("runter", Press::ScrollDown),
    ("scroll runter", Press::ScrollDown),
    ("scroll ab", Press::ScrollDown),
    ("to the top", Press::Top),
    ("top", Press::Top),
    ("ganz nach oben", Press::Top),
    ("ganz oben", Press::Top),
    ("to the bottom", Press::Bottom),
    ("bottom", Press::Bottom),
    ("ganz nach unten", Press::Bottom),
    ("ganz unten", Press::Bottom),
    ("enter", Press::Enter),
    ("return", Press::Enter),
    ("volume up", Press::VolumeUp),
    ("louder", Press::VolumeUp),
    ("lauter", Press::VolumeUp),
    ("volume hoch", Press::VolumeUp),
    ("volume rauf", Press::VolumeUp),
    ("volume down", Press::VolumeDown),
    ("quieter", Press::VolumeDown),
    ("leiser", Press::VolumeDown),
    ("volume ab", Press::VolumeDown),
    ("volume runter", Press::VolumeDown),
    ("undo", Press::Undo),
    ("revert", Press::Undo),
    ("rückgängig", Press::Undo),
    ("mach rückgängig", Press::Undo),
    ("zurück", Press::Undo),
];

/// The press `words` say exactly (case and punctuation aside).
pub fn press_said(words: &str) -> Option<Press> {
    let said = words
        .to_lowercase()
        .replace(|c: char| !c.is_alphanumeric() && c != ' ', "");
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    SAID.iter().find(|(p, _)| *p == said).map(|(_, k)| *k)
}
