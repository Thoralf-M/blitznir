//! The edit box driven as hands-free drives it: the instruction dictated
//! (Listening, Ending, Ask), changed by voice (More), its time running out.

use super::kit::*;
use blitznir::hands::{Ask, Fix};
use blitznir_core::{
    keys::KeyEvent,
    platform::{Focus, Platform, fake::FakePlatform},
};
use freya::prelude::LaunchProxy;
use std::{sync::Arc, time::Instant};

const TYPED: &str = "Das ist jetzt nochmal ein Test";

/// "delete everything", changed twice by voice, never answered: the box
/// ends after its time as one never changed does. The owner saw it at
/// "0 s" still up, its Confirm still there: a screenshot of it had pinned it.
pub fn a_changed_edit_ends_after_its_time(proxy: &LaunchProxy) {
    let mut fake = FakePlatform::new();
    fake.mouse = Some((400.0, 400.0));
    let platform = Arc::new(fake);
    platform.type_text(TYPED).expect("typed");
    let cfg = local_config(&answering_endpoint("[EMPTY]"));
    let panel = panel_over(proxy, "fix-voice-time", &[], platform.clone(), cfg);
    let done: blitznir::hands::Done = Arc::new(|| {});
    assert!(panel.fix(Fix::Listening(Some(done))));
    assert!(panel.fix(Fix::Ending("Delete everything.".into())));
    panel.fix(Fix::Ask(Ask {
        to: Focus(Some(1)),
        typed: Ok(TYPED.into()),
        instruction: "Delete everything.".into(),
        done: Box::new(|_| {}),
    }));
    wait_for("the preview", || panel.fix_waiting());
    for change in ["mind test delete everything", "Delete everything. Confirm."] {
        assert!(panel.fix(Fix::More(Some(change.into()))), "{change}");
        wait_for("the changed preview", || panel.fix_waiting());
    }
    panel.saw(KeyEvent::Screenshot); // the owner's ⌘⇧4 of the box
    let shown = Instant::now();
    let time = blitznir_app::panel::box_time(blitznir_app::ui::revert::BoxKind::Revert, true);
    while panel.fix_waiting() && shown.elapsed() < time * 2 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        !panel.fix_waiting(),
        "still up {:?} after its preview",
        shown.elapsed()
    );
    assert!(!panel.fix(Fix::Answer(true)), "nothing left to confirm");
    assert_eq!(platform.screen(), TYPED, "unchanged");
}

/// The model changed nothing: the edit is still open, words said now try
/// it again, and the box says so (Retry alone hid that speech works).
pub fn a_changed_nothing_box_says_it_still_listens(proxy: &LaunchProxy) {
    use blitznir_app::ui::fix::{Preview, app};
    use freya::prelude::Size2D;
    use freya_testing::prelude::*;
    let mut fake = FakePlatform::new();
    fake.mouse = Some((400.0, 400.0));
    let platform = Arc::new(fake);
    platform.type_text(TYPED).expect("typed");
    let cfg = local_config(&answering_endpoint(TYPED)); // the same text back
    let panel = panel_over(proxy, "fix-nothing", &[], platform.clone(), cfg);
    panel.fix(Fix::Ask(Ask {
        to: Focus(Some(1)),
        typed: Ok(TYPED.into()),
        instruction: "Keep the sentences".into(),
        done: Box::new(|_| {}),
    }));
    wait_for("the model's answer", || {
        panel.fix_open() && !panel.fix_waiting()
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(panel.fix_open(), "the edit stays open for more words");
    let preview = Preview {
        instruction: "Keep the sentences".into(),
        parts: vec![],
        note: Some("The model changed nothing.".into()),
        working: false,
        subject: String::new(),
    };
    let (w, h) = blitznir_app::panel::fix_box_size(&preview.text());
    let view = move || app(panel.clone(), preview.clone());
    let (mut t, ()) = TestingRunner::new(view, Size2D::new(w as f32, h as f32), |_| {}, 1.0);
    settle(&mut t);
    shot(&mut t, "fix-box-nothing");
    assert!(
        label_at(&t, "Listening: say what to change instead").is_some(),
        "says it listens"
    );
    assert!(
        label_where(&t, |l| l.starts_with("Say it differently")).is_some(),
        "the hint"
    );
    assert!(label_at(&t, "Retry").is_some(), "Retry stays");
}

/// "blitz edit" on a field that hides its text opened the rewrite on all
/// of it and dictated "Delete everything" into the composer: the send
/// phrase then runs the rewrite with it, as Return there would. The owner's
/// "blitz send" only showed "Sent": the Return posted to our own window
/// never reached the composer. Another app in front: no rewrite, its
/// Return goes out as ever.
pub fn the_send_phrase_runs_the_panels_rewrite(proxy: &LaunchProxy) {
    use blitznir::hands::Order;
    use blitznir_app::panel::{Mode, view::Busy};
    use std::sync::atomic::Ordering;
    let platform = Arc::new(FakePlatform::new());
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "send-rewrite", &[], platform.clone(), cfg);
    panel.open(Mode::Rewrite, Some(TYPED.into()));
    wait_for("the selection", || panel.ui().selection.is_some());
    wait_for("the panel", || panel.ui().shown);
    panel.set_composer("Delete everything".into());
    assert!(!panel.order(Order::Submit), "another app in front");
    assert!(panel.ui().busy.is_none());
    if !cfg!(target_os = "macos") {
        return; // only the window's focus tells there, and no window is made here
    }
    platform.ours_in_front.store(true, Ordering::SeqCst);
    assert!(
        panel.order(Order::Submit),
        "ours in front: the panel's Return"
    );
    wait_for("the rewrite", || panel.ui().busy == Some(Busy::Rewrite));
    assert!(!panel.order(Order::Submit), "busy: no second job");
    panel.escape();
}

/// "blitz delete" dictated into our own composer: the take-back sets it
/// there, as Backspaces posted to our own window never reached it (the
/// owner's "Scratched" with the text still there); ⌘Z brings it back. A
/// composer changed since it was read (cleared, sent) is left alone.
pub fn the_scratch_phrase_takes_back_in_the_composer(proxy: &LaunchProxy) {
    use blitznir_app::panel::Mode;
    let cfg = local_config(&silent_endpoint());
    let panel = panel_over(proxy, "scratch-own", &[], fake(), cfg);
    let set = |read: &str| Some((read.to_string(), "Kept.".to_string()));
    assert_eq!(panel.own_field(set("Kept. Gone.")), None, "no panel shown");
    panel.open(Mode::Chat, Some(String::new()));
    wait_for("the panel", || panel.ui().shown);
    panel.set_composer("Kept. Gone.".into());
    assert_eq!(panel.own_field(None).as_deref(), Some("Kept. Gone."));
    assert_eq!(panel.own_field(set("Old. Text.")), None, "changed since");
    assert_eq!(panel.ui().composer.text, "Kept. Gone.");
    assert_eq!(
        panel.own_field(set("Kept. Gone.")).as_deref(),
        Some("Kept.")
    );
    assert_eq!(panel.ui().composer.text, "Kept.");
    assert!(panel.undo_composer(false), "⌘Z takes the take-back back");
    assert_eq!(panel.ui().composer.text, "Kept. Gone.");
}
