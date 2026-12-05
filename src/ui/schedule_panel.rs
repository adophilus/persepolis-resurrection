use gpui::{
    div, prelude::*, px, rgb, AnyElement, Context, Entity, InteractiveElement, IntoElement,
    SharedString, StatefulInteractiveElement, Styled,
};
use gpui_component::input::{Input, InputState};

use super::main_window::{MainWindow, ACCENT, BASE, BORDER, SUBTEXT, SURFACE, TEXT};
use crate::rpc::types::ScheduleWindow;
use crate::rpc::Aria2Client;

/// Sidebar schedule block: On/Off switch, the two time fields (click a
/// field, type "HH:MM", press Enter) and one status sentence.
pub fn render_schedule_panel(
    client: &Aria2Client,
    start_state: &Entity<InputState>,
    end_state: &Entity<InputState>,
    cx: &mut Context<MainWindow>,
) -> AnyElement {
    let active = client.schedule();
    let enabled = active.as_ref().map(|s| s.enabled).unwrap_or(false);
    let (w_start, w_end) = active
        .as_ref()
        .map(|s| (s.start.clone(), s.end.clone()))
        .unwrap_or_default();
    let status = if enabled {
        format!("Downloads run only between {w_start} and {w_end}")
    } else {
        "Runs any time".to_string()
    };

    let knob = div()
        .w(px(16.0))
        .h(px(16.0))
        .rounded_full()
        .bg(rgb(if enabled { BASE } else { SUBTEXT }));
    let switch = div()
        .id("schedule-toggle")
        .w(px(38.0))
        .h(px(22.0))
        .px(px(2.0))
        .flex()
        .items_center()
        .when(enabled, |d| d.justify_end())
        .rounded_full()
        .border_1()
        .border_color(rgb(if enabled { ACCENT } else { BORDER }))
        .bg(rgb(if enabled { ACCENT } else { SURFACE }))
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
        .on_click(cx.listener(move |this, _e, _w, cx| {
            let next = match this.client.schedule() {
                Some(mut s) => {
                    s.enabled = !s.enabled;
                    Some(s)
                }
                None => Some(ScheduleWindow {
                    enabled: true,
                    start: this.start_state.read(cx).value().trim().to_string(),
                    end: this.end_state.read(cx).value().trim().to_string(),
                }),
            };
            this.client.set_schedule(next);
            cx.notify();
        }))
        .child(knob);

    let field = |label: &'static str, state: &Entity<InputState>| {
        let id = SharedString::from(format!("sched-{}", label.to_lowercase()));
        div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_xs().text_color(rgb(SUBTEXT)).child(label))
            .child(
                div()
                    .id(id)
                    .w_full()
                    .h(px(34.0))
                    .px_2()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .bg(rgb(SURFACE))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .rounded_lg()
                    .text_xs()
                    .child(Input::new(state).appearance(false).bordered(false)),
            )
    };

    let start_field = field("Start", start_state);
    let end_field = field("End", end_state);

    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT))
                        .child("SCHEDULE"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(if enabled { ACCENT } else { SUBTEXT }))
                                .child(if enabled { "On" } else { "Off" }),
                        )
                        .child(switch),
                ),
        )
        .child(
            div()
                .flex()
                .items_end()
                .gap_2()
                .child(start_field)
                .child(
                    div()
                        .flex_none()
                        .h(px(34.0))
                        .flex()
                        .items_center()
                        .text_xs()
                        .text_color(rgb(SUBTEXT))
                        .child("to"),
                )
                .child(end_field),
        )
        .child(
            div()
                .w_full()
                .text_xs()
                .text_color(rgb(SUBTEXT))
                .child(SharedString::from(status)),
        )
        .into_any_element()
}
