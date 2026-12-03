use gpui::{
    div, prelude::*, px, rgb, Context, InteractiveElement, IntoElement, SharedString,
    StatefulInteractiveElement, Styled,
};

use super::main_window::{MainWindow, ACCENT, BG, BORDER, SUBTEXT, SURFACE, TEXT};
use super::schedule_panel::ScheduleField;
use crate::rpc::ai::AiDownloadOptions;

/// The AI command bar (spec 001 M4): type what you want, Kiro turns it into
/// download options, shown as a summary line and applied to the next download.
pub fn render_ai_bar(
    ai_input: &str,
    ai_result: Option<&str>,
    ai_options: Option<&AiDownloadOptions>,
    ai_pending: bool,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let input_text = SharedString::from(if ai_input.is_empty() {
        "e.g. \"8 connections, save to ~/Videos\"".to_string()
    } else {
        ai_input.to_string()
    });

    let ask_btn = div()
        .id("ai-ask-btn")
        .px_4()
        .py_2()
        .text_sm()
        .font_weight(gpui::FontWeight::BOLD)
        .rounded_md()
        .cursor_pointer()
        .bg(rgb(ACCENT))
        .text_color(rgb(BG))
        .when(ai_pending, |d| {
            d.opacity(0.5).cursor_default().bg(rgb(BORDER))
        })
        .when(!ai_pending, |d| {
            d.hover(|s| s.opacity(0.85))
                .on_click(cx.listener(|this, _e, _w, cx| this.dispatch_ask(cx)))
        })
        .child(if ai_pending { "Asking…" } else { "Ask" });

    let mut bar = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_sm()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(rgb(TEXT))
                .child("✦ Ask Kiro"),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .id("ai-input")
                        .flex_1()
                        .h(px(36.0))
                        .px_3()
                        .py_2()
                        .bg(rgb(SURFACE))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .rounded_md()
                        .text_sm()
                        .cursor_pointer()
                        .text_color(rgb(if ai_input.is_empty() { SUBTEXT } else { TEXT }))
                        .on_click(cx.listener(|this, _e, _w, _cx| {
                            this.sched_state.focused = Some(ScheduleField::AiBar);
                        }))
                        .child(input_text),
                )
                .child(ask_btn),
        );

    if let Some(result) = ai_result {
        bar = bar.child(
            div()
                .px_3()
                .py_2()
                .bg(rgb(SURFACE))
                .border_1()
                .border_color(rgb(BORDER))
                .rounded_md()
                .text_xs()
                .text_color(rgb(SUBTEXT))
                .child(SharedString::from(result.to_string())),
        );
    }

    if let Some(opts) = ai_options {
        if !opts.is_empty() {
            bar = bar.child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(rgb(if ai_pending { SUBTEXT } else { ACCENT }))
                    .child(SharedString::from(format!("→ {}", opts.summary()))),
            );
        }
    }

    bar
}
