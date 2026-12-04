use gpui::{
    div, prelude::*, px, rgb, AnyElement, Context, Focusable, InteractiveElement, IntoElement,
    SharedString, StatefulInteractiveElement, Styled,
};

use super::main_window::{MainWindow, ACCENT, BASE, BORDER, SUBTEXT, SURFACE, TEXT};
use crate::rpc::types::ScheduleWindow;
use crate::rpc::Aria2Client;

/// Which field is being typed into (None = URL input owns the keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleField {
    Start,
    End,
    /// The AI command bar (spec 001 M4): keyboard input routes to `ai_input`.
    AiBar,
}

/// Local edit state for the schedule panel's two time fields.
#[derive(Debug, Default)]
pub struct ScheduleUiState {
    pub start: String,
    pub end: String,
    pub focused: Option<ScheduleField>,
}

impl ScheduleUiState {
    /// Push a character into the focused schedule field, capped at "HH:MM".
    /// The AI bar owns free-form text and is routed separately.
    pub fn push_char(&mut self, ch: char) {
        let field = match self.focused {
            Some(ScheduleField::Start) => &mut self.start,
            Some(ScheduleField::End) => &mut self.end,
            _ => return,
        };
        let ok = ch.is_ascii_digit() || (ch == ':' && field.len() == 2);
        if ok && field.len() < 5 {
            field.push(ch);
        }
    }

    pub fn pop_char(&mut self) {
        match self.focused {
            Some(ScheduleField::Start) => {
                self.start.pop();
            }
            Some(ScheduleField::End) => {
                self.end.pop();
            }
            _ => {}
        }
    }
}

/// Sidebar schedule block: On/Off switch, the two time fields (click a
/// field, type "HH:MM", press Enter) and one status sentence.
pub fn render_schedule_panel(
    client: &Aria2Client,
    sched: &ScheduleUiState,
    cx: &mut Context<MainWindow>,
) -> AnyElement {
    let active = client.schedule();
    let enabled = active.as_ref().map(|s| s.enabled).unwrap_or(false);
    let (w_start, w_end) = active
        .as_ref()
        .map(|s| (s.start.clone(), s.end.clone()))
        .unwrap_or_else(|| (sched.start.clone(), sched.end.clone()));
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
                    start: this.sched_state.start.clone(),
                    end: this.sched_state.end.clone(),
                }),
            };
            this.client.set_schedule(next);
            cx.notify();
        }))
        .child(knob);

    let field = |label: &'static str,
                 value: &str,
                 field: ScheduleField,
                 focused: Option<ScheduleField>,
                 cx: &mut Context<MainWindow>| {
        let is_focused = focused == Some(field);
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
                    .bg(rgb(SURFACE))
                    .border_1()
                    .border_color(rgb(if is_focused { ACCENT } else { BORDER }))
                    .rounded_lg()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(if value.is_empty() { SUBTEXT } else { TEXT }))
                    .on_click(cx.listener(move |this, _e, window, cx| {
                        this.sched_state.focused = Some(field);
                        window.focus(&this.focus_handle(cx));
                        cx.notify();
                    }))
                    .child(SharedString::from(if value.is_empty() {
                        "HH:MM".to_string()
                    } else {
                        value.to_string()
                    })),
            )
    };

    let start_field = field(
        "Start",
        &sched.start,
        ScheduleField::Start,
        sched.focused,
        cx,
    );
    let end_field = field("End", &sched.end, ScheduleField::End, sched.focused, cx);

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
