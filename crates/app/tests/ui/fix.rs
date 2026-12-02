//! `[wake] fix`: the model's edit of the field's text is previewed, and
//! only Confirm puts it in; cancel or the box ending unanswered change
//! nothing; an empty edit leaves nothing half done.

use super::kit::*;
use blitznir::hands::{Ask, Fix};
use blitznir_app::panel::Panel;
use blitznir_core::{
    lock,
    platform::{Focus, Platform, fake::FakePlatform},
    textproc::diff,
};
use freya::prelude::LaunchProxy;
use std::sync::{Arc, Mutex};

const TYPED: &str = "We meet on Monday at noon. See you there.";
/// A panel over a field holding [`TYPED`], its model answering `edit`.
fn fixing(proxy: &LaunchProxy, name: &str, edit: &'static str) -> (Arc<Panel>, Arc<FakePlatform>) {
    let mut fake = FakePlatform::new();
    fake.mouse = Some((400.0, 400.0)); // the box goes above it
    let platform = Arc::new(fake);
    platform.type_text(TYPED).expect("typed");
    let cfg = local_config(&answering_endpoint(edit));
    (
        panel_over(proxy, name, &[], platform.clone(), cfg),
        platform,
    )
}

/// The fix phrase heard with `instruction`: what `done` was told, once.
fn ask(panel: &Arc<Panel>, instruction: &str) -> Arc<Mutex<Option<String>>> {
    let told = Arc::new(Mutex::new(None));
    let to = told.clone();
    panel.fix(Fix::Ask(Ask {
        to: Focus(Some(1)),
        typed: Ok(TYPED.into()),
        instruction: instruction.into(),
        done: Box::new(move |t| *lock(&to) = Some(t)),
    }));
    told
}

/// "confirm" puts the edit in, only what changed, and tells hands-free.
pub fn a_confirmed_fix_types_the_edit(proxy: &LaunchProxy) {
    let edit = "We meet on Tuesday at noon. See you there.";
    let (panel, platform) = fixing(proxy, "fix-confirm", edit);
    let told = ask(&panel, "Monday, I meant Tuesday");
    wait_for("the preview", || panel.fix_waiting());
    assert_eq!(platform.screen(), TYPED, "nothing changes before confirm");
    assert!(panel.fix(Fix::Answer(true)), "confirm taken");
    wait_for("the edit typed", || platform.screen() == edit);
    wait_for("hands-free told", || lock(&told).as_deref() == Some(edit));
    assert!(!panel.fix(Fix::Answer(true)), "nothing left to confirm");
}

/// "cancel", or the box ending unanswered (its time, a key), change
/// nothing; a "confirm" after that is no fix's.
pub fn a_cancelled_or_unanswered_fix_changes_nothing(proxy: &LaunchProxy) {
    let (panel, platform) = fixing(proxy, "fix-cancel", "We meet.");
    ask(&panel, "delete all but the first three words");
    wait_for("the preview", || panel.fix_waiting());
    assert!(panel.fix(Fix::Answer(false)), "cancel taken");
    assert!(!panel.fix(Fix::Answer(true)), "nothing to confirm");
    assert_eq!(platform.screen(), TYPED, "unchanged");
    // the box's timer and any key end it as end_revert does
    ask(&panel, "delete all but the first three words");
    wait_for("the preview", || panel.fix_waiting());
    panel.end_revert(None);
    assert!(!panel.fix_waiting(), "gone with its box");
    assert!(!panel.fix(Fix::Answer(true)), "nothing to confirm");
    assert_eq!(platform.screen(), TYPED, "unchanged");
}

/// "delete everything": the model's [EMPTY] previews all of it struck and,
/// confirmed, takes all Blitznir typed back.
pub fn deleting_everything_strikes_it_all_then_empties_it(proxy: &LaunchProxy) {
    let (panel, platform) = fixing(proxy, "fix-empty", "[EMPTY]");
    ask(&panel, "delete everything");
    wait_for("the preview", || panel.fix_waiting());
    assert!(panel.fix(Fix::Answer(true)));
    wait_for("all of it taken back", || platform.screen().is_empty());
}

/// No instruction, or only the phrase again: no model is asked, the box
/// says what to say at once ("cancel" closes it); one with an instruction
/// asks for about the text's length again and no thinking, once.
pub fn a_fix_without_an_instruction_asks_no_model(proxy: &LaunchProxy) {
    let mut fake = FakePlatform::new();
    fake.mouse = Some((400.0, 400.0));
    let platform = Arc::new(fake);
    platform.type_text(TYPED).expect("typed");
    let (url, bodies) = capturing_endpoint("We meet on Monday.");
    let panel = panel_over(proxy, "fix-empty-ask", &[], platform, local_config(&url));
    for said in ["", " ", "…"] {
        ask(&panel, said);
        assert!(!panel.fix_waiting());
        assert!(
            panel.fix(Fix::Answer(false)),
            "{said:?}: its box, closed by cancel"
        );
    }
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(lock(&bodies).is_empty(), "no model asked");
    ask(&panel, "delete the last sentence");
    wait_for("the preview", || panel.fix_waiting());
    let sent = lock(&bodies)[0].clone();
    let want = 64 + TYPED.chars().count() * 2 / 3 + blitznir_core::tasks::REASONING_HEADROOM;
    assert!(
        sent.contains(&format!("\"max_tokens\":{want}")),
        "the text's length again, plus the reasoning headroom: {sent}"
    );
    assert!(sent.contains("\"enable_thinking\":false"), "{sent}");
    assert_eq!(lock(&bodies).len(), 1);
}

/// Text that changed since Blitznir typed it is never touched: the box
/// says so instead.
pub fn a_fix_over_changed_text_is_refused(proxy: &LaunchProxy) {
    let edit = "We meet on Tuesday at noon. See you there.";
    let (panel, platform) = fixing(proxy, "fix-moved", edit);
    ask(&panel, "Monday, I meant Tuesday");
    wait_for("the preview", || panel.fix_waiting());
    platform.type_text(" Bye.").expect("typed on");
    assert!(panel.fix(Fix::Answer(true)));
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(platform.screen(), format!("{TYPED} Bye."), "untouched");
}

/// The box: the text before, what went marked red, over the text after,
/// what came marked green; Confirm and Cancel in it; an empty edit all
/// marked gone (`UI_SHOTS`).
pub fn the_fix_box_shows_the_edit_struck_and_new(proxy: &LaunchProxy) {
    use blitznir_app::ui::fix::{Preview, app};
    use freya::prelude::{Paragraph, Size2D};
    use freya_testing::prelude::*;
    let edit = "We meet on Tuesday at noon. See you there.";
    for (name, new) in [("fix-box", edit), ("fix-box-empty", "")] {
        let panel = panel(proxy, name, &[]);
        let preview = Preview {
            instruction: "Monday, I meant Tuesday".into(),
            parts: diff::words(TYPED, new),
            note: None,
            working: false,
            subject: String::new(),
        };
        // the size the app gives it: a fixed one hid the field's cost
        let (w, h) = blitznir_app::panel::fix_box_size(&preview.text());
        let (w, h) = (w as f32, h as f32);
        let view = move || app(panel.clone(), preview.clone());
        let (mut t, ()) = TestingRunner::new(view, Size2D::new(w, h), |_| {}, 1.0);
        settle(&mut t);
        shot(&mut t, name);
        // the edit's two boxes: before (what went marked) and after (what came)
        // a box's text, its marked ranges, its height
        type Side = (String, Vec<(usize, usize)>, f32);
        let sides: Vec<Side> = t
            .find_many(|node, e| {
                Paragraph::try_downcast(e).map(|p| {
                    let text: String = p.spans.iter().map(|s| &*s.text).collect();
                    (text, p.highlights.clone(), node.layout().area.height())
                })
            })
            .into_iter()
            .filter(|(text, _, _)| text.contains("noon") || text == "(empty)")
            .collect();
        let marked = |(text, marks, _): &Side| -> String {
            let units: Vec<u16> = text.encode_utf16().collect();
            marks
                .iter()
                .map(|&(a, b)| String::from_utf16_lossy(&units[a..b]))
                .collect()
        };
        let before = sides
            .iter()
            .find(|s| s.0 == TYPED)
            .expect("the text before");
        // squeezed by the instruction field, the edit once showed no line
        assert!(before.2 >= 14.0, "{name}: the edit shows, {:?}", before.2);
        match new {
            "" => assert_eq!(marked(before), TYPED, "{name}: all of it gone"),
            _ => {
                assert_eq!(marked(before), "Monday", "{name}: the word taken out");
                let after = sides.iter().find(|s| s.0 == new).expect("the text after");
                assert_eq!(marked(after), "Tuesday", "{name}: the word put in");
            }
        }
        for button in ["Confirm", "Cancel"] {
            let at = label_where(&t, |l| l == button).expect("the button");
            assert!(
                at.max_x() <= w && at.max_y() <= h,
                "{name}: {button} in the box"
            );
        }
    }
}

/// Return in the box's instruction field is the field's: emptied and
/// Return, it asks nothing and confirms nothing (the box's own Return
/// confirms only from outside the field).
pub fn return_in_the_emptied_instruction_confirms_nothing(proxy: &LaunchProxy) {
    use blitznir_app::ui::fix::{Preview, app};
    use freya::prelude::{Key, NamedKey, Size2D};
    use freya_testing::prelude::*;
    let edit = "We meet on Tuesday at noon. See you there.";
    let (panel, platform) = fixing(proxy, "fix-field-return", edit);
    let said = "Monday, I meant Tuesday";
    ask(&panel, said);
    wait_for("the preview", || panel.fix_waiting());
    let preview = Preview {
        instruction: said.into(),
        parts: diff::words(TYPED, edit),
        note: None,
        working: false,
        subject: String::new(),
    };
    let (w, h) = blitznir_app::panel::fix_box_size(&preview.text());
    let shown = panel.clone();
    let view = move || app(shown.clone(), preview.clone());
    let (mut t, ()) = TestingRunner::new(view, Size2D::new(w as f32, h as f32), |_| {}, 1.0);
    settle(&mut t);
    let (_, at) = paragraph_with(&t, said).expect("the instruction field");
    t.click_cursor((f64::from(at.max_x()) - 2.0, f64::from(at.center().y)));
    settle(&mut t);
    for _ in 0..said.chars().count() + 2 {
        t.press_key(Key::Named(NamedKey::End));
        t.press_key(Key::Named(NamedKey::Backspace));
    }
    settle(&mut t);
    assert!(paragraph_with(&t, said).is_none(), "the field emptied");
    t.press_key(Key::Named(NamedKey::Enter));
    settle(&mut t);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(platform.screen(), TYPED, "nothing typed");
    assert!(
        panel.fix_waiting(),
        "the preview still waits for its answer"
    );
}

/// Working ("Listening for what to fix…", "Fixing…"): the note with the
/// chat's thinking wave behind it, and no Confirm (`UI_SHOTS`).
pub fn the_working_fix_box_waves_behind_its_note(proxy: &LaunchProxy) {
    use blitznir_app::ui::fix::{Preview, app};
    use freya::prelude::Size2D;
    use freya_testing::prelude::*;
    for (name, said, note) in [
        ("fix-box-fixing", "Monday, I meant Tuesday", "Fixing…"),
        ("fix-box-listening", "", "Listening for what to fix…"),
    ] {
        let panel = panel(proxy, name, &[]);
        let preview = Preview {
            instruction: said.into(),
            parts: Vec::new(),
            note: Some(note.into()),
            working: true,
            subject: "We meet on Monday at noon. See you there.".into(),
        };
        let (w, h) = blitznir_app::panel::fix_box_size(&preview.text());
        let (w, h) = (w as f32, h as f32);
        let view = move || app(panel.clone(), preview.clone());
        let (mut t, ()) = TestingRunner::new(view, Size2D::new(w, h), |_| {}, 1.0);
        settle(&mut t);
        animate(&mut t, 700);
        shot(&mut t, name);
        assert!(label_where(&t, |l| l == note).is_some(), "{name}: the note");
        assert!(label_where(&t, |l| l == "Confirm").is_none(), "{name}");
        assert!(label_where(&t, |l| l == "Cancel").is_some(), "{name}");
    }
}

/// Listening for a dictated instruction: Done ends it at once; listening
/// for the next utterance instead (no dictation to end): no Done.
pub fn the_box_done_ends_a_dictated_instruction(proxy: &LaunchProxy) {
    use blitznir::hands::Fix;
    use blitznir_app::ui::fix::{Preview, app};
    use freya_testing::prelude::*;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    for dictated in [true, false] {
        let panel = panel(proxy, "fixdone", &[]);
        let ended = Arc::new(AtomicBool::new(false));
        let e = ended.clone();
        let done: blitznir::hands::Done = Arc::new(move || e.store(true, Ordering::SeqCst));
        panel.fix(Fix::Listening(dictated.then_some(done)));
        let preview = Preview {
            instruction: String::new(),
            parts: Vec::new(),
            note: Some("Listening for what to fix…".into()),
            working: true,
            subject: "We meet on Monday.".into(),
        };
        let (w, h) = blitznir_app::panel::fix_box_size(&preview.text());
        let p = panel.clone();
        let view = move || app(p.clone(), preview.clone());
        let (mut t, ()) = TestingRunner::new(
            view,
            freya::prelude::Size2D::new(w as f32, h as f32),
            |_| {},
            1.0,
        );
        settle(&mut t);
        let shown = label_where(&t, |l| l == "Done").is_some();
        assert_eq!(shown, dictated, "Done only for a dictated instruction");
        // a dictated one shows the time until its pause ends it, not the wave
        let pause = label_where(&t, |l| l.starts_with("Listening; a pause")).is_some();
        assert_eq!(
            pause, dictated,
            "the pause's countdown for a dictated instruction"
        );
        if dictated {
            shot(&mut t, "fix-box-pause");
            assert!(
                label_where(&t, |l| l.ends_with(" s")).is_some(),
                "its seconds"
            );
        }
        if dictated {
            press_label(&mut t, "Done");
            settle(&mut t);
            assert!(ended.load(Ordering::SeqCst), "Done ended the instruction");
        }
        panel.keep_rewrite();
    }
}
