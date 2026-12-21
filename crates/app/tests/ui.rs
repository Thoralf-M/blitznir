//! The panel's UI headless (freya-testing): its real components over core's Fake platform and
//! made-up chats in a temporary data dir. No window, nothing on the screen, no input to or from
//! anything else. Its own main: the panel needs a LaunchProxy, and macOS makes the event loop
//! behind one only on the main thread (the loop never runs).
// a test runner's report is its output: the app's no-println rule is for the app
#![allow(clippy::print_stdout)]

#[path = "ui/arrows.rs"]
mod arrows;
#[path = "ui/buttons.rs"]
mod buttons;
#[path = "ui/chat.rs"]
mod chat;
#[path = "ui/chat_find.rs"]
mod chat_find;
#[path = "ui/dictation.rs"]
mod dictation;
#[path = "ui/find.rs"]
mod find;
#[path = "ui/fix.rs"]
mod fix;
#[path = "ui/fix_voice.rs"]
mod fix_voice;
#[path = "ui/images.rs"]
mod images;
#[path = "ui/jobs.rs"]
mod jobs;
#[path = "ui/kit.rs"]
mod kit;
#[path = "ui/look.rs"]
mod look;
#[path = "ui/pages.rs"]
mod pages;
#[path = "ui/quick.rs"]
mod quick;
#[path = "ui/reasoning.rs"]
mod reasoning;
#[path = "ui/record.rs"]
mod record;
#[path = "ui/retry.rs"]
mod retry;
#[path = "ui/select.rs"]
mod select;
#[path = "ui/side.rs"]
mod side;
#[path = "ui/suggest.rs"]
mod suggest;
#[path = "ui/thinking.rs"]
mod thinking;
#[path = "ui/trace.rs"]
mod trace;
#[path = "ui/typing.rs"]
mod typing;
#[path = "ui/view.rs"]
mod view;

use blitznir_app::ui;
use blitznir_core::{platform::fake::FakePlatform, store::State};
use freya::{
    prelude::{LaunchProxy, NativeEvent, Size2D},
    winit::event_loop::EventLoop,
};
use freya_testing::prelude::*;
use kit::*;
use std::sync::Arc;

/// A test: its name, and its body over the shared proxy.
type Test = (&'static str, fn(&LaunchProxy));

/// Every test as (name, body), from its path.
macro_rules! tests {
    ($($test:path),* $(,)?) => {
        [$((stringify!($test), $test as fn(&LaunchProxy))),*]
    };
}

/// Every test, run in this order on the one proxy.
const TESTS: [Test; 124] = tests![
    arrows::the_arrows_step_through_the_chats,
    arrows::a_tab_focused_row_steps_too,
    arrows::history_rows_step_across_their_lists,
    arrows::a_history_row_deletes_from_its_trash,
    arrows::a_tab_focused_history_row_steps_from_itself,
    typing::typing_in_the_list_goes_to_the_composer,
    typing::a_key_typed_while_one_is_sent_again_stays_behind_it,
    arrows::the_arrows_cross_between_chats_and_history,
    retry::a_translation_has_no_retry,
    retry::retry_replaces_the_last_answer,
    retry::a_long_answer_copies_from_its_end,
    retry::a_chat_image_copies_and_shows_as_attached,
    side::the_edge_over_history_drags_its_share,
    side::second_list_under_chats,
    side::edge_stays_put,
    side::a_row_stays_lit_over_its_name,
    view::a_double_click_selects_a_word_a_triple_its_paragraph,
    view::a_drag_selects_a_replacements_before_and_after,
    view::a_drag_in_shown_text_past_the_bottom_scrolls_and_selects_on,
    view::a_drag_past_the_bottom_scrolls_and_selects_on,
    view::a_pressed_image_shows_large,
    images::the_large_view_steps_through_a_messages_images,
    images::a_right_click_on_an_image_copies_it,
    view::send_again_wraps_under_its_note,
    dictation::the_dictation_wave_shows_under_the_composer,
    dictation::the_dictation_wave_can_be_turned_off,
    thinking::the_thinking_wave_shows_while_an_answer_streams,
    quick::a_quick_translation_replaces_the_selection,
    quick::a_mouse_selection_offers_translate,
    quick::a_quick_translation_on_a_page_shows_the_panel,
    buttons::a_buttons_hotkey_runs_that_button,
    buttons::the_button_editor_has_the_hotkey,
    buttons::a_refused_hotkey_stays_with_its_button,
    a_panel_shown_before_any_open_has_its_sidebar,
    jobs::a_cancelled_dictation_rewrite_leaves_the_next_paste_alone,
    jobs::a_cancelled_dictation_rewrite_gives_the_focus_back,
    view::a_slow_scroll_up_near_the_bottom_stays_where_it_went,
    pages::the_settings_switches_are_slim,
    pages::a_settings_help_text_can_be_selected,
    jobs::a_cancelled_batch_rewrite_puts_the_dictation_in,
    jobs::an_open_on_nothing_selected_chats,
    suggest::a_dictation_offers_its_rewrite_on_click,
    suggest::a_suggested_rewrite_leaves_the_dictation_until_taken,
    suggest::a_suggested_batch_rewrite_pastes_the_dictation,
    suggest::the_box_switch_writes_the_setting,
    suggest::the_box_shows_either_text_and_the_switch,
    look::the_note_says_what_was_heard_and_after_a_miss_what_to_say,
    suggest::the_translation_box_writes_out_only_from_a_field,
    quick::translate_in_a_field_shows_and_leaves_the_text,
    record::record_takes_the_pressed_keys_name,
    record::the_form_saves_itself,
    record::a_job_delays_the_autosave,
    pages::settings_scroll_from_the_side_and_the_margins,
    record::settings_search_narrows_the_form,
    record::the_sidebar_keeps_the_chats_and_folds_lists,
    record::the_chats_heading_stays_in_a_short_full_window,
    record::settings_about_names_the_build_and_credits,
    record::settings_debug_log_shows_the_log,
    suggest::a_tall_image_gets_a_narrow_thumbnail,
    suggest::translate_with_nothing_selected_translates_the_field,
    quick::a_quick_translation_on_a_page_shows_the_box,
    record::a_scroll_mid_drag_extends_the_selection,
    select::a_drag_from_beside_the_text_selects,
    select::the_pointer_is_a_beam_only_over_text,
    select::a_drag_up_through_about_selects_its_headings,
    find::the_config_tab_keeps_the_search_and_about,
    buttons::the_composer_tools_never_overlap,
    pages::settings_are_pages_with_advanced_folded,
    pages::command_f_in_the_editor_searches,
    buttons::the_model_tooltip_leaves_the_open_list_alone,
    pages::the_chat_counts_clear_the_scrollbar,
    buttons::a_prompt_edit_goes_to_the_open_button,
    pages::command_f_shows_the_sidebar_and_searches,
    pages::a_search_holds_the_history_open,
    select::tab_goes_from_field_to_field,
    select::an_error_above_the_composer_selects,
    buttons::think_in_the_header_writes_chat_reasoning,
    chat::a_chat_answer_keeps_its_code_fences,
    chat::a_rename_stays_with_its_chat,
    buttons::the_buttons_table_fits_a_narrow_window,
    suggest::a_failed_batch_rewrite_puts_the_dictation_in,
    dictation::the_composer_copy_wraps_as_the_input,
    chat::a_long_title_leaves_the_head_its_delete,
    jobs::a_job_started_mid_paste_stays_busy,
    jobs::a_slow_model_list_never_replaces_a_newer_one,
    jobs::a_rewrite_cut_short_by_a_new_open_keeps_its_prompt,
    jobs::a_rewrite_with_an_image_keeps_the_buttons_prompt,
    jobs::a_rewrites_images_show_in_its_history_row,
    jobs::a_failed_rewrite_keeps_its_prompt_a_cancelled_chat_turn_its_chat,
    jobs::a_saved_layout_reaches_the_platform_at_once,
    jobs::the_desktops_dark_preference_makes_the_panel_dark,
    buttons::a_removal_above_keeps_the_open_prompt,
    chat::a_selection_goes_with_its_chat,
    chat::deleting_the_open_chat_leaves_a_new_chat,
    chat::a_chat_picked_while_the_copy_is_out_still_sends,
    reasoning::an_answers_thinking_opens_and_folds_on_a_press,
    reasoning::opening_a_thinking_row_keeps_the_scroll,
    reasoning::a_long_trace_shows_whole_and_folds_from_its_end,
    reasoning::the_thinking_row_streams_live,
    reasoning::an_open_trace_stays_with_its_chat,
    reasoning::an_open_trace_survives_the_sidebar_folding,
    reasoning::a_cancel_keeps_the_trace,
    trace::a_drag_in_a_trace_selects_on_as_the_chat_scrolls,
    trace::a_traces_copy_copies_it,
    buttons::the_buttons_row_unwraps_once_it_fits,
    pages::a_record_ends_with_settings,
    chat_find::find_in_a_chat_selects_each_match_in_view,
    chat_find::a_right_click_offers_copy_select_all_and_find,
    chat_find::the_bar_goes_with_its_chat_and_keeps_the_keys_typing,
    chat_find::a_folded_thinking_trace_with_a_match_opens_marked,
    look::the_key_screens_in_both_themes,
    fix::the_box_done_ends_a_dictated_instruction,
    fix::a_confirmed_fix_types_the_edit,
    fix::a_cancelled_or_unanswered_fix_changes_nothing,
    fix::deleting_everything_strikes_it_all_then_empties_it,
    fix::a_fix_over_changed_text_is_refused,
    fix::a_fix_without_an_instruction_asks_no_model,
    fix::the_fix_box_shows_the_edit_struck_and_new,
    fix::the_working_fix_box_waves_behind_its_note,
    fix::return_in_the_emptied_instruction_confirms_nothing,
    fix_voice::a_changed_edit_ends_after_its_time,
    fix_voice::a_changed_nothing_box_says_it_still_listens,
    fix_voice::the_send_phrase_runs_the_panels_rewrite,
    fix_voice::the_scratch_phrase_takes_back_in_the_composer,
];

fn main() {
    let Ok(event_loop) = EventLoop::<NativeEvent>::with_user_event().build() else {
        println!("ui tests skipped: no event loop here (no display)");
        return;
    };
    let proxy = LaunchProxy(event_loop.create_proxy());
    // UI_ONLY=<part of a name> runs only the tests named so
    let only = std::env::var("UI_ONLY").unwrap_or_default();
    let picked: Vec<_> = TESTS.iter().filter(|(n, _)| n.contains(&only)).collect();
    for (name, test) in &picked {
        test(&proxy);
        println!("test {name} ... ok");
    }
    println!("ui: {} passed", picked.len());
}

/// The quick action shows the panel when its paste fails, without an open
/// (which lays it out from state.json): the sidebar, model and buttons are
/// there all the same.
fn a_panel_shown_before_any_open_has_its_sidebar(proxy: &LaunchProxy) {
    let cfg = local_config("http://127.0.0.1:9/v1");
    let platform = Arc::new(FakePlatform::new());
    let panel = panel_over(proxy, "first-show", &[long_chat()], platform, cfg);
    let ui = panel.ui();
    assert_eq!(ui.side_width, State::SIDE_DEFAULT);
    assert_eq!(ui.picked, ("mock".to_string(), "m".to_string()));
    assert!(!ui.actions.is_empty(), "the buttons");
    let app = move || ui::app(panel.clone());
    let (mut t, ()) = TestingRunner::new(app, Size2D::new(WINDOW.0, WINDOW.1), |_| {}, 1.0);
    settle(&mut t);
    shot(&mut t, "first-show");
    let (_, at) = paragraph_with(&t, "Which setter pattern?").expect("the chat in the sidebar");
    assert!(
        at.width() > 100.0,
        "a sidebar row as wide as the sidebar: {at:?}"
    );
}
