//! Settings' Debug log page: its switch, Delete, where the audio clips go,
//! and the log
//! itself below, read again every second while the page shows and opened
//! at its end, the newest lines.

use super::{
    form::card,
    select::Selectable,
    style::{Look, button_if, font, pressable},
    theme::{Palette, use_palette},
};
use crate::panel::Panel;
use freya::prelude::*;
use std::{sync::Arc, time::Duration};

/// How often the shown log is read again.
const REREAD: Duration = Duration::from_secs(1);

#[derive(PartialEq)]
pub struct DebugLog {
    /// `[log] debug`.
    pub on: bool,
}

impl Component for DebugLog {
    fn render(&self) -> impl IntoElement {
        let p = use_palette();
        let panel = use_consume::<Arc<Panel>>();
        let mut text = use_state(String::new);
        let mut scroll = use_scroll_controller(ScrollConfig::default);
        let reader = panel.clone();
        use_hook(move || {
            spawn(async move {
                let mut first = true;
                loop {
                    let now = reader.debug_log_text();
                    if *text.peek() != now {
                        text.set(now);
                        if std::mem::take(&mut first) {
                            // after the layout that holds it
                            timer(Duration::from_millis(32)).await;
                            scroll.scroll_to(ScrollPosition::End, Direction::Vertical);
                        }
                    }
                    timer(REREAD).await;
                }
            });
        });
        let flip = panel.clone();
        let switch = Switch::new(WritableSetter::new(self.on, move |on: bool| {
            flip.set_debug_log(on);
        }));
        let said = match self.on {
            true => {
                "On: what you say and the hands-free decisions go to debug.log, the audio to debug-audio"
            }
            false => {
                "Off. On, it writes what you say and the hands-free decisions to debug.log, the audio to debug-audio"
            }
        };
        let deletes = panel.clone();
        let delete = pressable(
            button_if(&p, Look::Plain, true).child(label().text("Delete")),
            move |_| deletes.delete_debug_log(),
        );
        let head = rect()
            .width(Size::fill())
            .horizontal()
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(10.0)
            .child(switch)
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .child(label().text(said).color(p.muted).max_lines(2)),
            )
            .child(delete);
        let shown = text.read();
        let body = match shown.is_empty() {
            true => Selectable::new()
                .width(Size::fill())
                .span(Span::new("Nothing logged yet: switch it on, then dictate.").color(p.muted)),
            false => Selectable::new()
                .width(Size::fill())
                .font_family("monospace")
                .font_size(font::CODE)
                .span(shown.clone()),
        };
        card(&p)
            .height(Size::flex(1.0))
            .spacing(10.0)
            .content(Content::flex())
            .child(head)
            .child(clips(&p, &panel))
            .child(
                ScrollView::new_controlled(scroll)
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .child(body),
            )
    }
}

/// The audio clips' folder: the log names each clip, the files are there.
fn clips(p: &Palette, panel: &Arc<Panel>) -> impl IntoElement {
    let opens = panel.clone();
    let open = pressable(
        button_if(p, Look::Plain, true).child(label().text("Show")),
        move |_| opens.open_debug_clips(),
    );
    let says = format!(
        "Audio clips: {} (the log names each clip)",
        panel.debug_clips_dir()
    );
    rect()
        .width(Size::fill())
        .horizontal()
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(10.0)
        .child(
            rect().width(Size::flex(1.0)).child(
                Selectable::new()
                    .width(Size::fill())
                    .span(Span::new(says).color(p.muted)),
            ),
        )
        .child(open)
}
