use super::*;
use crate::audio::Stats;
use blitznir_core::{config::Paths, platform::fake::FakePlatform};
use std::time::Instant;

#[test]
fn a_stuck_audio_thread_never_keeps_the_hotkeys_dead() {
    let dir = std::env::temp_dir().join(format!("blitznir-session-{}", std::process::id()));
    let store = Arc::new(Store::new(Paths::new(&dir), 10).unwrap());
    let (tx, notes) = mpsc::channel();
    let d = Dictator::new(
        Arc::new(FakePlatform::new()),
        store,
        Config::default(),
        Source::Mic,
        move |n| drop(tx.send(n)),
    );
    d.set(Phase::Finishing, None);
    // a microphone thread that never returns until the test ends
    let (release, stuck) = mpsc::channel::<()>();
    let recorder = Recorder(thread::spawn(move || {
        let _ = stuck.recv();
        Stats::default()
    }));
    let t0 = Instant::now();
    d.wrap_up(
        ("live", true),
        "Hallo.".into(),
        recorder,
        Duration::from_millis(100),
    );
    assert!(
        t0.elapsed() < Duration::from_secs(5),
        "never waits on the thread"
    );
    assert_eq!(d.phase(), Phase::Idle);
    assert_eq!(dictation::step(d.phase(), true), Step::Start { live: true });
    let got: Vec<Note> = notes.try_iter().collect();
    let want = [
        Note::Phase(Phase::Finishing),
        Note::Phase(Phase::Idle),
        Note::Dictated("Hallo.".into(), true),
    ];
    assert_eq!(got, want);
    drop(release);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_silent_microphone_is_still_reported() {
    let dir = std::env::temp_dir().join(format!("blitznir-silent-{}", std::process::id()));
    let store = Arc::new(Store::new(Paths::new(&dir), 10).unwrap());
    let (tx, notes) = mpsc::channel();
    let d = Dictator::new(
        Arc::new(FakePlatform::new()),
        store,
        Config::default(),
        Source::Mic,
        move |n| drop(tx.send(n)),
    );
    let zeros = Stats {
        samples: 16_000,
        ..Stats::default()
    };
    let recorder = Recorder(thread::spawn(move || zeros));
    d.wrap_up(
        ("batch", true),
        String::new(),
        recorder,
        Duration::from_secs(2),
    );
    let got: Vec<Note> = notes.try_iter().collect();
    assert_eq!(got.last(), Some(&Note::Flash("Microphone silent")));
    std::fs::remove_dir_all(&dir).unwrap();
}
