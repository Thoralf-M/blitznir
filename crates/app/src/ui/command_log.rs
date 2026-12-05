//! The history's Command log: one row under the lists, and its page in the
//! band's place, what hands-free heard and did, one line each (core's
//! store/commands.rs), read again every second while it shows; Delete, Back.

use super::{
    form::card,
    select::Selectable,
    style::{Look, Palette, button, button_if, font, head, pressable, use_palette},
};
use crate::panel::Panel;
use freya::prelude::*;
use std::{sync::Arc, time::Duration};

const REREAD: Duration = Duration::from_secs(1);

/// The row under the history's lists that opens the page.
pub fn row(p: &Palette, panel: &Arc<Panel>) -> impl IntoElement {
    let opens = panel.clone();
    let b = button(p, Look::Tool)
        .padding((1.0, 2.0))
        .child(head(p, "Command log"));
    rect()
        .width(Size::fill())
        .padding((4.0, 1.0, 1.0, 6.0))
        .child(pressable(b, move |_| opens.show_commands(true)))
}

#[derive(PartialEq)]
pub struct CommandLog;

impl Component for CommandLog {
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
                    let now = reader.command_log_text();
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
        let (deletes, back) = (panel.clone(), panel.clone());
        let b = |text: &str| button_if(&p, Look::Plain, true).child(label().text(text.to_string()));
        let head_row = rect()
            .width(Size::fill())
            .horizontal()
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(10.0)
            .child(
                rect().width(Size::flex(1.0)).child(
                    label()
                        .text("Command log: what hands-free heard, and what it did")
                        .color(p.muted)
                        .max_lines(1),
                ),
            )
            .child(pressable(b("Delete"), move |_| {
                deletes.delete_command_log()
            }))
            .child(pressable(b("Back"), move |_| back.show_commands(false)));
        let shown = text.read();
        let body = match shown.is_empty() {
            true => Selectable::new().width(Size::fill()).span(
                Span::new("Nothing yet: say \"blitz\" and a command, e.g. \"blitz Spotify\".")
                    .color(p.muted),
            ),
            false => Selectable::new()
                .width(Size::fill())
                .font_family("monospace")
                .font_size(font::CODE)
                .span(shown.clone()),
        };
        rect()
            .width(Size::fill())
            .height(Size::flex(1.0))
            .padding((12.0, 16.0, 12.0, 16.0))
            .child(
                card(&p)
                    .height(Size::fill())
                    .spacing(10.0)
                    .content(Content::flex())
                    .child(head_row)
                    .child(
                        ScrollView::new_controlled(scroll)
                            .width(Size::fill())
                            .height(Size::flex(1.0))
                            .child(body),
                    ),
            )
    }
}
