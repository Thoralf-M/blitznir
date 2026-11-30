use super::*;

#[test]
fn the_translate_tip_says_what_a_press_will_translate() {
    let mut ui = Ui {
        selection: Some("Guten Morgen".into()),
        ..Ui::default()
    };
    assert!(translate_tip(&ui).starts_with("Translate the selection"));
    ui.selection = Some(String::new());
    assert!(translate_tip(&ui).starts_with("Select text"), "nothing yet");
    ui.composer.set("Ein Nest");
    assert!(translate_tip(&ui).starts_with("Translate what you typed"));
}
