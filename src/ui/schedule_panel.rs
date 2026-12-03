use gpui::{
    div, prelude::*, px, rgb, AnyElement, Context, InteractiveElement, IntoElement, SharedString,
    StatefulInteractiveElement, Styled,
};

use super::main_window::{MainWindow, ACCENT, BG, BORDER, SUBTEXT, SUCCESS, SURFACE, TEXT};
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
    /// Push a character into the focused field, capped at "HH:MM" length.
    pub fn push_char(&mut self, ch: char) {
        let field = match self.focused {
            Some(ScheduleField::Start) => &mut self.start,
            Some(ScheduleField::End) => &mut self.end,
            _ => return,
        };
        // Colon allowed after two digits (position 2), not 1 (review finding #2).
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

/// Render the schedule panel: status line, enable/disable toggle, and the two
/// time fields.  Click a field to focus it, type "HH:MM", press Enter to apply.
pub fn render_schedule_panel(
    client: &Aria2Client,
    sched: &ScheduleUiState,
    cx: &mut Context<MainWindow>,
) -> AnyElement {
    let active = client.schedule();
    let enabled = active.as_ref().map(|s| s.enabled).unwrap_or(false);
    let status = active
        .as_ref()
        .map(|s| s.label())
        .unwrap_or_else(|| "off".to_string());

    // Toggle button behaviour: flip `enabled`, or create a window from the
    // draft fields if none exists yet.
    let toggle_label = if enabled { "Disable" } else { "Enable" };
    let toggle_btn = div()
        .id("schedule-toggle")
        .px_2()
        .py_1()
        .text_xs()
        .font_weight(gpui::FontWeight::BOLD)
        .rounded_md()
        .cursor_pointer()
        .bg(if enabled { rgb(BORDER) } else { rgb(SUCCESS) })
        .text_color(if enabled { rgb(TEXT) } else { rgb(BG) })
        .hover(|s| s.opacity(0.85))
        .on_click(cx.listener(move |this, _e, _w, _cx| {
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
        }))
        .child(toggle_label);

    let field = |label: &'static str,
                 value: &str,
                 field: ScheduleField,
                 focused: Option<ScheduleField>,
                 cx: &mut Context<MainWindow>| {
        let is_focused = focused == Some(field);
        let id = SharedString::from(format!("sched-{}", label.to_lowercase()));
        div()
            .id(id)
            .px_3()
            .py_1()
            .min_w(px(72.0))
            .bg(rgb(SURFACE))
            .border_1()
            .border_color(rgb(if is_focused { ACCENT } else { BORDER }))
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .text_color(rgb(if value.is_empty() { SUBTEXT } else { TEXT }))
            .on_click(cx.listener(move |this, _e, _w, _cx| {
                this.sched_state.focused = Some(field);
            }))
            .child(SharedString::from(if value.is_empty() {
                "HH:MM".to_string()
            } else {
                value.to_string()
            }))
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
        .p_3()
        .bg(rgb(SURFACE))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded_md()
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(TEXT))
                        .child("Schedule"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(if enabled { SUCCESS } else { SUBTEXT }))
                                .child(SharedString::from(status)),
                        )
                        .child(toggle_btn),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(SUBTEXT))
                        .child("Download only between"),
                )
                .child(start_field)
                .child(div().text_xs().text_color(rgb(SUBTEXT)).child("and"))
                .child(end_field),
        )
        .child(
            div()
                .text_xs()
                .text_color(rgb(SUBTEXT))
                .child("click a field · type HH:MM · Enter applies"),
        )
        .into_any_element()
}
