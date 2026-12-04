use gpui::{
    div, prelude::*, px, rgb, Context, Focusable, InteractiveElement, IntoElement, SharedString,
    StatefulInteractiveElement, Styled,
};

use super::main_window::{MainWindow, ACCENT, BASE, BORDER, SUBTEXT, SUCCESS, SURFACE, TEXT};
use super::schedule_panel::ScheduleField;
use crate::rpc::ai::AiDownloadOptions;

/// The AI command bar (spec 001 M4), compact variant for the sidebar:
/// type what you want, Kiro turns it into download options, shown as a
/// small key/value card and applied to the next download.
pub fn render_ai_bar(
    ai_input: &str,
    ai_result: Option<&str>,
    ai_options: Option<&AiDownloadOptions>,
    ai_pending: bool,
    focused: bool,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let input_text = SharedString::from(if ai_input.is_empty() {
        "e.g. \"8 conn, ~/Videos\"".to_string()
    } else {
        ai_input.to_string()
    });

    let ask_btn = div()
        .id("ai-ask-btn")
        .w_full()
        .h(px(34.0))
        .text_sm()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .rounded_lg()
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(ACCENT))
        .text_color(rgb(BASE))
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
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT))
                .child("ASK KIRO"),
        )
        .child(
            div()
                .id("ai-input")
                .w_full()
                .min_h(px(34.0))
                .px_2()
                .py_2()
                .bg(rgb(SURFACE))
                .border_1()
                .border_color(rgb(if focused { ACCENT } else { BORDER }))
                .rounded_lg()
                .text_xs()
                .cursor_pointer()
                .text_color(rgb(if ai_input.is_empty() { SUBTEXT } else { TEXT }))
                .on_click(cx.listener(|this, _e, window, cx| {
                    this.sched_state.focused = Some(ScheduleField::AiBar);
                    window.focus(&this.focus_handle(cx));
                    cx.notify();
                }))
                .child(input_text),
        )
        .child(ask_btn);

    match ai_options.filter(|o| !o.is_empty()) {
        Some(opts) => {
            let row = |k: &'static str, v: Option<String>| {
                div()
                    .flex()
                    .justify_between()
                    .gap_3()
                    .text_xs()
                    .child(div().flex_none().text_color(rgb(SUBTEXT)).child(k))
                    .child(
                        div()
                            .min_w(px(0.0))
                            .text_color(rgb(if v.is_some() { SUCCESS } else { SUBTEXT }))
                            .child(SharedString::from(v.unwrap_or_else(|| "—".to_string()))),
                    )
            };
            bar = bar.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .px_3()
                    .py_2()
                    .bg(rgb(SURFACE))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .rounded_lg()
                    .child(row("Connections", opts.connections.map(|c| c.to_string())))
                    .child(row("Folder", opts.folder.clone()))
                    .child(row("Filename", opts.filename.clone())),
            );
            bar = bar.child(div().w_full().text_xs().text_color(rgb(SUBTEXT)).child(
                SharedString::from(format!("Applies to the next download: {}", opts.summary())),
            ));
        }
        None => {
            if let Some(result) = ai_result {
                bar = bar.child(
                    div()
                        .w_full()
                        .text_xs()
                        .text_color(rgb(SUBTEXT))
                        .child(SharedString::from(result.to_string())),
                );
            }
        }
    }

    bar
}
