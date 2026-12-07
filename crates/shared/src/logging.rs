//! log:: lines as `[time LEVEL target] message` on stderr and, for the
//! daemon, in `blitznir.log` too. RUST_LOG=debug (a bare level) shows more,
//! and other crates' info lines too. Lines with the [`SAID`] target quote
//! speech and text: they go only to the debug log ([`DebugLog`]), and only
//! while `[log] debug` is on.

mod clips;

use std::{
    fs::{File, OpenOptions, Permissions},
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver},
    },
    thread,
};

/// The log file is emptied on start once it is bigger than this.
const MAX_LOG_BYTES: u64 = 5 << 20;
/// The debug log is emptied once it reaches this, while it runs.
const MAX_DEBUG_BYTES: u64 = 20 << 20;
/// What Settings' Debug log page reads of the debug log: its end.
const SHOWN_BYTES: usize = 256 << 10;

/// The target of lines that quote what was said: `log::debug!(target: SAID, …)`.
pub use blitznir_core::SAID;

/// The debug log while it runs: its file, opened at the first line.
struct Debug {
    path: PathBuf,
    file: Option<File>,
    /// Which utterance clips stay (core's `wake::Keeper`).
    keeper: blitznir_core::wake::Keeper,
}

struct Logger {
    file: Option<Mutex<File>>,
    /// RUST_LOG is set: every crate's lines at its level, not only ours.
    all: bool,
    /// The level of the ordinary lines (the debug log's raise the max).
    level: log::LevelFilter,
    debug: DebugLog,
}

/// The debug log's switch: the logger holds one, [`init`] hands out
/// another, for the daemon to turn it on and hands-free to save clips.
#[derive(Clone)]
pub struct DebugLog {
    on: Arc<Mutex<Option<Debug>>>,
    /// The ordinary lines' level, the max again once it is off.
    level: log::LevelFilter,
}

/// Our crates' targets: `blitznir::…` (this crate), `blitznir_core::…`, `blitznir_app::…`.
fn ours(target: &str) -> bool {
    target.starts_with("blitznir")
}

impl log::Log for Logger {
    /// Other crates only warn and worse by default: on Linux the tree has
    /// `tracing`'s log bridge on, and Freya's renderer alone then writes
    /// ~80 info lines a second (seen on the VM), zbus and ort more.
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        if m.target() == SAID {
            return blitznir_core::lock(&self.debug.on).is_some();
        }
        m.level() <= self.level && (self.all || m.level() <= log::Level::Warn || ours(m.target()))
    }

    fn log(&self, r: &log::Record<'_>) {
        if !self.enabled(r.metadata()) {
            return;
        }
        if r.target() == SAID {
            return self.said(r);
        }
        let line = format!(
            "[{} {:5} {}] {}\n",
            blitznir_core::now_stamp(),
            r.level(),
            r.target(),
            r.args()
        );
        let _ = std::io::stderr().write_all(line.as_bytes());
        if let Some(f) = &self.file {
            let _ = blitznir_core::lock(f).write_all(line.as_bytes());
        }
    }

    fn flush(&self) {}
}

impl Logger {
    /// A line for the debug log; its file emptied once too big.
    fn said(&self, r: &log::Record<'_>) {
        let mut debug = blitznir_core::lock(&self.debug.on);
        let Some(d) = debug.as_mut() else { return };
        if d.file.is_none() {
            d.file = open(&d.path, MAX_DEBUG_BYTES).ok();
        }
        let Some(f) = d.file.as_mut() else { return };
        if f.metadata().is_ok_and(|m| m.len() > MAX_DEBUG_BYTES) {
            let _ = f.set_len(0);
        }
        // to the millisecond: how long a step after the words took
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let ms = now.map_or(0, |d| d.subsec_millis());
        let _ = writeln!(f, "[{}.{ms:03}] {}", blitznir_core::now_stamp(), r.args());
    }
}

impl DebugLog {
    /// Off, for good: a run without the app (the CLI, tests).
    pub fn off() -> Self {
        Self {
            on: Arc::default(),
            level: log::max_level(),
        }
    }

    /// The debug log at `path` runs or not, as `[log] debug` says; set at
    /// start and on each config change.
    pub fn set(&self, path: &Path, on: bool) {
        let mut debug = blitznir_core::lock(&self.on);
        match (on, debug.is_some()) {
            (true, false) => {
                *debug = Some(Debug {
                    path: path.to_path_buf(),
                    file: None,
                    keeper: blitznir_core::wake::Keeper::default(),
                });
            }
            (false, _) => *debug = None,
            (true, true) => {} // its open file kept
        }
        log::set_max_level(match on {
            true => self.level.max(log::LevelFilter::Debug),
            false => self.level,
        });
    }

    /// While it runs: `pcm`, what the ear heard for `kind` ("hit",
    /// "utterance"), saved in [`clips_dir`]; its file name, for the log line.
    pub fn clip(&self, kind: &str, pcm: &[f32]) -> Option<String> {
        let log = (blitznir_core::lock(&self.on).as_ref()).map(|d| d.path.clone())?;
        clips::save(&clips_dir(&log), kind, pcm)
    }

    /// [`clip`](Self::clip) for an utterance: kept only if `named` (its
    /// words name a command), a command comes near, or as the sample.
    pub fn utterance_clip(&self, kind: &str, pcm: &[f32], named: bool) -> Option<String> {
        let name = self.clip(kind, pcm)?;
        let now = std::time::Instant::now();
        self.delete(|k| k.saved(name.clone(), named, now));
        Some(name)
    }

    /// A command ran, or a spotter hit was refused: the utterance clips
    /// around it stay.
    pub fn command(&self) {
        let now = std::time::Instant::now();
        self.delete(|k| k.command(now));
    }

    fn delete(&self, judge: impl FnOnce(&mut blitznir_core::wake::Keeper) -> Vec<String>) {
        let (dir, gone) = {
            let mut on = blitznir_core::lock(&self.on);
            let Some(d) = on.as_mut() else { return };
            (clips_dir(&d.path), judge(&mut d.keeper))
        };
        for name in gone {
            let _ = std::fs::remove_file(dir.join(name));
        }
    }

    /// While it runs: `rx`'s audio passed on and kept, saved as `kind`'s
    /// clip once it ends, so a word lost mid-dictation replays later.
    /// Off: `rx` itself.
    pub fn record(&self, kind: &'static str, rx: Receiver<Vec<f32>>) -> Receiver<Vec<f32>> {
        if blitznir_core::lock(&self.on).is_none() {
            return rx;
        }
        let (tx, out) = mpsc::channel();
        let me = self.clone();
        let keep = move || {
            let mut all = Vec::new();
            for chunk in rx {
                all.extend_from_slice(&chunk);
                if tx.send(chunk).is_err() {
                    break; // the dictation is done reading
                }
            }
            // the dictation's end waits for this channel to close: not for the write
            drop(tx);
            let secs = all.len() as f32 / blitznir_core::segmenter::SAMPLE_RATE as f32;
            let wav = me.clip(kind, &all);
            log::debug!(target: blitznir_core::SAID, "{kind} audio: {secs:.1} s ({wav:?})");
        };
        if let Err(e) = thread::Builder::new().name("record".into()).spawn(keep) {
            log::warn!("{kind} audio not kept: {e}"); // its audio went with the thread
        }
        out
    }
}

/// Where the clips of the debug log at `log` go: debug-audio/ next to it.
pub fn clips_dir(log: &Path) -> PathBuf {
    clips::dir(log)
}

/// The debug log's end, for Settings' Debug log page; None if there is none.
pub fn debug_tail(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    // read every second while its page is open: only the end, not 20 MB
    let mut f = File::open(path).ok()?;
    let from = f.metadata().ok()?.len().saturating_sub(SHOWN_BYTES as u64);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::with_capacity(SHOWN_BYTES);
    f.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(match from {
        0 => text.into_owned(),
        // from a line's start, not the middle of one
        _ => text
            .split_once('\n')
            .map_or_else(String::new, |(_, t)| t.to_string()),
    })
}

/// Settings' Delete: the debug log gone (emptied while it is written),
/// its clips too.
pub fn debug_clear(path: &Path) -> std::io::Result<()> {
    clips::clear(&clips::dir(path));
    // emptied, not removed: an open log appends at the new end
    match OpenOptions::new()
        .write(true)
        .open(path)
        .and_then(|f| f.set_len(0))
    {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Private (0600) like every file in the data dir, an existing one too: a
/// line can quote what the user dictated or the settings they saved.
fn open(path: &Path, max: u64) -> std::io::Result<File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let f = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)?;
    f.set_permissions(Permissions::from_mode(0o600))?;
    if f.metadata()?.len() > max {
        f.set_len(0)?;
    }
    Ok(f)
}

/// Install the logger; `file` is where the daemon keeps its log.
pub fn init(file: Option<&Path>) -> DebugLog {
    let (file, failed) = match file.map(|p| open(p, MAX_LOG_BYTES)) {
        Some(Ok(f)) => (Some(Mutex::new(f)), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    let set = std::env::var("RUST_LOG").ok().and_then(|l| l.parse().ok());
    let level = set.unwrap_or(log::LevelFilter::Info);
    let all = set.is_some();
    let logger: &'static Logger = Box::leak(Box::new(Logger {
        file,
        all,
        level,
        debug: DebugLog {
            on: Arc::default(),
            level,
        },
    }));
    let debug = logger.debug.clone();
    // one logger for the life of the process
    if log::set_logger(logger).is_ok() {
        log::set_max_level(level);
    }
    if let Some(e) = failed {
        log::warn!("no log file: {e}");
    }
    debug
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::Log;

    #[test]
    fn other_crates_only_warn_unless_rust_log_asks_for_more() {
        log::set_max_level(log::LevelFilter::Info);
        let meta = |level, target| {
            log::MetadataBuilder::new()
                .level(level)
                .target(target)
                .build()
        };
        let quiet = Logger {
            file: None,
            all: false,
            level: log::LevelFilter::Info,
            debug: DebugLog::off(),
        };
        assert!(quiet.enabled(&meta(log::Level::Info, "blitznir_freya::zap")));
        assert!(quiet.enabled(&meta(log::Level::Info, "blitznir::stt")));
        assert!(!quiet.enabled(&meta(log::Level::Info, "freya_winit::renderer")));
        assert!(quiet.enabled(&meta(log::Level::Warn, "freya_winit::drivers")));
        let all = Logger {
            file: None,
            all: true,
            level: log::LevelFilter::Info,
            debug: DebugLog::off(),
        };
        assert!(
            !all.enabled(&meta(log::Level::Debug, SAID)),
            "off unless switched on"
        );
        assert!(all.enabled(&meta(log::Level::Info, "zbus::connection")));
        assert!(
            !all.enabled(&meta(log::Level::Debug, "blitznir::stt")),
            "still the level"
        );
    }

    #[test]
    fn the_log_is_private_and_emptied_once_too_big() {
        let dir = std::env::temp_dir().join(format!("blitznir-log-{}", std::process::id()));
        let path = dir.join("blitznir.log");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        drop(open(&path, MAX_LOG_BYTES).unwrap());
        assert_eq!(mode(&path), 0o600);
        std::fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
        std::fs::write(&path, vec![b'x'; MAX_LOG_BYTES as usize + 1]).unwrap();
        let mut f = open(&path, MAX_LOG_BYTES).unwrap();
        assert_eq!(mode(&path), 0o600, "a file from before is made private");
        f.write_all(b"line\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "line\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
