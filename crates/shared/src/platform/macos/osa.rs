//! What AppleScript reaches: the output volume (`[wake] duck`), and the apps
//! and Chrome tabs `[wake] goto` lists and goes to. One `osascript` call each
//! (~130 ms), held to [`WAIT`]: Chrome stops answering Apple Events while a
//! video is full screen.

use blitznir_core::{
    Result,
    places::{Place, Places, Step, Tab},
};
use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const WAIT: Duration = Duration::from_secs(3);
/// Between fields; never in a title or a URL.
const SEP: &str = "|~|";

/// The script's output, or None: it failed or ran past [`WAIT`].
fn run(script: &str) -> Option<String> {
    let mut child = (Command::new("/usr/bin/osascript").args(["-e", script]))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let until = Instant::now() + WAIT;
    while child.try_wait().ok()?.is_none() {
        if Instant::now() >= until {
            log::warn!("osascript: no answer in {WAIT:?}");
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    Some(out.trim().to_owned())
}

/// AppleScript's output volume (0–100): what the menu bar's slider moves;
/// "missing value" on a device without volume control.
pub(super) fn volume() -> Option<f32> {
    let level: f32 = run("output volume of (get volume settings)")?
        .parse()
        .ok()?;
    Some(level / 100.0)
}

pub(super) fn set_volume(volume: f32) -> Result<bool> {
    let level = (volume.clamp(0.0, 1.0) * 100.0).round();
    Ok(run(&format!("set volume output volume {level}")).is_some())
}

/// The apps with a window, the one in front and Chrome's tabs (Chrome only
/// if it runs: a `tell` would start it).
pub(super) fn places() -> Places {
    let script = format!(
        r#"set out to ""
tell application "System Events"
  set out to "front{SEP}" & (name of first application process whose frontmost is true) & linefeed
  repeat with p in (every application process whose background only is false)
    set f to ""
    try
      set f to name of (application file of p)
    end try
    set out to out & "app{SEP}" & (name of p) & "{SEP}" & f & linefeed
  end repeat
end tell
if application id "com.google.Chrome" is running then
  tell application id "com.google.Chrome"
    set wi to 0
    repeat with w in windows
      set wi to wi + 1
      set ti to 0
      set act to active tab index of w
      repeat with t in tabs of w
        set ti to ti + 1
        set out to out & "tab{SEP}" & wi & "{SEP}" & ti & "{SEP}" & (ti = act) & "{SEP}" & (URL of t) & "{SEP}" & (title of t) & linefeed
      end repeat
    end repeat
  end tell
end if
return out"#
    );
    run(&script).map_or_else(Places::default, |out| parse(&out))
}

fn parse(out: &str) -> Places {
    let mut places = Places::default();
    for line in out.lines() {
        let f: Vec<&str> = line.split(SEP).collect();
        match f.as_slice() {
            ["front", name] => places.front = (*name).to_owned(),
            ["app", process, file] => places.list.push(Place::App {
                process: (*process).to_owned(),
                file: file.strip_suffix(".app").unwrap_or(file).to_owned(),
            }),
            ["tab", w, i, active, url, title @ ..] => {
                let (Ok(window), Ok(index)) = (w.parse(), i.parse()) else {
                    continue;
                };
                places.list.push(Place::Tab(Tab {
                    browser: "Chrome".into(),
                    window,
                    index,
                    title: title.join(SEP),
                    url: (*url).to_owned(),
                    active: *active == "true",
                }));
            }
            _ => {}
        }
    }
    places
}

/// AppleScript's string literal of `s`.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

pub(super) fn go_to(place: &Place) -> Result<bool> {
    let script = match place {
        Place::Press(k) => {
            super::keys::press(*k);
            return Ok(true);
        }
        // the keys browsers and editors take, sent to whatever is in front
        Place::Step(step) => {
            let key = match step {
                Step::Next => "key code 48 using {control down}",
                Step::Previous => "key code 48 using {control down, shift down}",
                Step::First => "keystroke \"1\" using {command down}",
                Step::Last => "keystroke \"9\" using {command down}",
            };
            format!("tell application \"System Events\" to {key}")
        }
        Place::App { process, .. } => format!(
            "tell application \"System Events\" to set frontmost of process {} to true",
            quoted(process)
        ),
        Place::Tab(t) => format!(
            "tell application id \"com.google.Chrome\"
  set active tab index of window {w} to {i}
  set index of window {w} to 1
  activate
end tell",
            w = t.window,
            i = t.index
        ),
    };
    Ok(run(&script).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scripts_lines_become_places() {
        let out = "front|~|Code\napp|~|Code|~|Visual Studio Code.app\n\
                   tab|~|1|~|2|~|true|~|https://x.org/|~|A |~| B\nnoise";
        let p = parse(out);
        assert_eq!(p.front, "Code");
        assert_eq!(p.list.len(), 2);
        assert!(matches!(&p.list[0], Place::App { file, .. } if file == "Visual Studio Code"));
        assert!(
            matches!(&p.list[1], Place::Tab(t) if t.index == 2 && t.active && t.title == "A |~| B")
        );
        assert_eq!(quoted(r#"a"b"#), r#""a\"b""#);
    }
}
