use std::time::Duration;

use gpui::{
    actions, div, prelude::*, px, rgb, size, App, Bounds, Context, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyBinding, KeyDownEvent, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions,
};

use crate::rpc::ai::AiDownloadOptions;
use crate::rpc::types::{JobState, ScheduleWindow};
use crate::rpc::{Aria2Client, ProgressSnapshot};
use crate::ui::ai_bar::render_ai_bar;
use crate::ui::schedule_panel::{render_schedule_panel, ScheduleField, ScheduleUiState};

// ── Actions ──────────────────────────────────────────────────────────────────

actions!(persepolis, [SubmitUrl, BackspaceChar, Quit]);

// ── Colour palette (resurrected-terminal base) ──────────────────────────────────

pub(crate) const BASE: u32 = 0x121110; // sidebar / app chrome
pub(crate) const BG: u32 = 0x191714; // main surface
pub(crate) const SURFACE: u32 = 0x221F1B; // cards / inputs
pub(crate) const ACCENT: u32 = 0xE8813A; // pumpkin
pub(crate) const SUCCESS: u32 = 0x9CC25F; // phosphor
pub(crate) const ERROR: u32 = 0xEC6A62; // blood
pub(crate) const TEXT: u32 = 0xE8E0D0; // bone
pub(crate) const SUBTEXT: u32 = 0xA89E8C; // warm gray
pub(crate) const ACCENT_DIM: u32 = 0x3A2A1D; // selected / hover tint
pub(crate) const BORDER: u32 = 0x33302A;

// ── MainWindow ───────────────────────────────────────────────────────────────

/// Sidebar library filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Filter {
    All,
    Active,
    Done,
}

pub struct MainWindow {
    pub(crate) client: Aria2Client,
    url_input: String,
    filter: Filter,
    focus: FocusHandle,
    /// Cached snapshot list, refreshed every poll tick.
    downloads: Vec<ProgressSnapshot>,
    /// Schedule panel edit state (spec 001 M3).
    pub(crate) sched_state: ScheduleUiState,
    /// AI command bar state (spec 001 M4).
    pub(crate) ai_input: String,
    pub(crate) ai_result: Option<String>,
    pub(crate) ai_options: Option<AiDownloadOptions>,
    pub(crate) ai_pending: bool,
}

impl Focusable for MainWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl MainWindow {
    pub fn new(client: Aria2Client, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();

        // Poll aria2 progress every 500ms and trigger a UI redraw.
        {
            let client = client.clone();
            cx.spawn(async move |view, cx| {
                loop {
                    // Use gpui's smol-based timer, not tokio's.
                    cx.background_executor()
                        .timer(Duration::from_millis(500))
                        .await;
                    let snapshots = client.current_snapshots();
                    let result = view.update(cx, |this, cx| {
                        this.downloads = snapshots;
                        cx.notify();
                    });
                    if result.is_err() {
                        // View dropped – window closed.
                        break;
                    }
                }
            })
            .detach();
        }

        // Seed the schedule fields from the persisted window, if any.
        let (sched_start, sched_end) = client
            .schedule()
            .map(|s| (s.start, s.end))
            .unwrap_or_else(|| ("22:00".to_string(), "06:00".to_string()));

        Self {
            client,
            url_input: String::new(),
            filter: Filter::All,
            focus,
            downloads: Vec::new(),
            sched_state: ScheduleUiState {
                start: sched_start,
                end: sched_end,
                focused: None,
            },
            ai_input: String::new(),
            ai_result: None,
            ai_options: None,
            ai_pending: false,
        }
    }

    /// Send the AI bar's text to kiro-cli and surface parsed options.
    pub(crate) fn dispatch_ask(&mut self, cx: &mut Context<Self>) {
        if self.ai_pending {
            return;
        }
        let prompt = self.ai_input.trim().to_string();
        if prompt.is_empty() {
            return;
        }
        self.ai_pending = true;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let outcome = crate::rpc::ai::ask_kiro(&prompt).await;
            let _ = view.update(cx, |this, cx| {
                match outcome {
                    Ok(text) => {
                        let opts = crate::rpc::ai::parse_options(&text);
                        this.ai_result = Some(text);
                        this.ai_options = if opts.is_empty() { None } else { Some(opts) };
                    }
                    Err(e) => {
                        this.ai_result = Some(format!("Error: {e}"));
                        this.ai_options = None;
                    }
                }
                this.ai_pending = false;
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let url_input = self.url_input.clone();
        let all_downloads = self.downloads.clone();
        let focus = self.focus.clone();
        let url_focus = self.focus.clone();
        let filter = self.filter;
        // Responsive: hide the sidebar on narrow windows (gpui re-renders on
        // resize, so this acts as a breakpoint).
        let show_sidebar = window.viewport_size().width > px(760.0);

        let active_n = all_downloads
            .iter()
            .filter(|s| s.status == JobState::Active)
            .count();
        let done_n = all_downloads
            .iter()
            .filter(|s| s.status == JobState::Complete)
            .count();
        let total_speed: u64 = all_downloads
            .iter()
            .filter(|s| s.status == JobState::Active)
            .map(|s| s.download_speed)
            .sum();
        let speed_str = if active_n > 0 {
            format_bytes_per_sec(total_speed)
        } else {
            "0 B/s".to_string()
        };
        let all_n = all_downloads.len();
        let downloads: Vec<ProgressSnapshot> = all_downloads
            .into_iter()
            .filter(|s| match filter {
                Filter::All => true,
                Filter::Active => s.status == JobState::Active,
                Filter::Done => s.status == JobState::Complete,
            })
            .collect();

        let filter_row = |id: &'static str,
                          label: &'static str,
                          count: usize,
                          which: Filter,
                          cx: &mut Context<Self>| {
            let selected = filter == which;
            div()
                .id(id)
                .w_full()
                .h(px(34.0))
                .px_3()
                .flex()
                .items_center()
                .justify_between()
                .rounded_lg()
                .text_sm()
                .cursor_pointer()
                .when(selected, |d| {
                    d.bg(rgb(ACCENT_DIM))
                        .text_color(rgb(TEXT))
                        .font_weight(gpui::FontWeight::MEDIUM)
                })
                .when(!selected, |d| {
                    d.text_color(rgb(SUBTEXT))
                        .hover(|s| s.text_color(rgb(TEXT)))
                })
                .on_click(cx.listener(move |this, _e, _w, cx| {
                    this.filter = which;
                    cx.notify();
                }))
                .child(label)
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(SUBTEXT))
                        .child(SharedString::from(count.to_string())),
                )
        };
        let filters = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(section_label("LIBRARY"))
            .child(filter_row("filter-all", "All", all_n, Filter::All, cx))
            .child(filter_row(
                "filter-active",
                "Active",
                active_n,
                Filter::Active,
                cx,
            ))
            .child(filter_row("filter-done", "Done", done_n, Filter::Done, cx));

        let stat = |label: &'static str, value: String, color: u32| {
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(SUBTEXT))
                        .child(label.to_uppercase()),
                )
                .child(
                    div()
                        .text_lg()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(rgb(color))
                        .child(SharedString::from(value)),
                )
        };

        let ai_focused = self.sched_state.focused == Some(ScheduleField::AiBar);

        div()
            .id("root")
            .key_context("persepolis")
            .track_focus(&focus)
            .on_action(cx.listener(|this, _: &SubmitUrl, _window, cx| {
                // Enter in a schedule field applies the window instead of adding.
                if this.sched_state.focused == Some(ScheduleField::AiBar) {
                    this.dispatch_ask(cx);
                    this.sched_state.focused = None;
                    cx.notify();
                    return;
                }
                if this.sched_state.focused.is_some() {
                    let start = this.sched_state.start.trim().to_string();
                    let end = this.sched_state.end.trim().to_string();
                    if ScheduleWindow::parse_hhmm(&start).is_some()
                        && ScheduleWindow::parse_hhmm(&end).is_some()
                    {
                        this.client.set_schedule(Some(ScheduleWindow {
                            enabled: true,
                            start,
                            end,
                        }));
                    }
                    this.sched_state.focused = None;
                    cx.notify();
                    return;
                }
                let url = this.url_input.trim().to_string();
                if !url.is_empty() {
                    let options = this
                        .ai_options
                        .as_ref()
                        .map(|o| o.to_aria2_options())
                        .unwrap_or_else(|| serde_json::json!({}));
                    this.client.add_uri(url, options);
                    this.url_input.clear();
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &BackspaceChar, _window, cx| {
                if this.sched_state.focused == Some(ScheduleField::AiBar) {
                    this.ai_input.pop();
                } else if this.sched_state.focused.is_some() {
                    this.sched_state.pop_char();
                } else {
                    this.url_input.pop();
                }
                cx.notify();
            }))
            .on_action(cx.listener(|_this, _: &Quit, _window, cx| {
                cx.quit();
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                // Capture printable characters into whichever field owns input.
                let key = &event.keystroke.key;
                if key.chars().count() == 1 && !event.keystroke.modifiers.control {
                    if let Some(ch) = key.chars().next() {
                        if !ch.is_control() {
                            match this.sched_state.focused {
                                Some(ScheduleField::AiBar) => this.ai_input.push(ch),
                                Some(_) => this.sched_state.push_char(ch),
                                None => this.url_input.push(ch),
                            }
                            cx.notify();
                        }
                    }
                }
            }))
            .flex()
            .flex_row()
            .size_full()
            .bg(rgb(BASE))
            .text_color(rgb(TEXT))
            // ── Sidebar (hidden below 760px) ──
            .when(show_sidebar, |d| {
                d.child(
                    div()
                        .w(px(230.0))
                        .flex_none()
                        .h_full()
                        .flex()
                        .flex_col()
                        .gap_5()
                        .px_4()
                        .py_5()
                        .bg(rgb(BASE))
                        .border_r_1()
                        .border_color(rgb(BORDER))
                        // Brand
                        .child(
                            div()
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(rgb(ACCENT))
                                        .child("Persepolis"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(SUBTEXT))
                                        .child("resurrected · Kiroween 2026"),
                                ),
                        )
                        .child(filters)
                        .child(divider())
                        .child(render_schedule_panel(&self.client, &self.sched_state, cx))
                        .child(divider())
                        .child(render_ai_bar(
                            &self.ai_input,
                            self.ai_result.as_deref(),
                            self.ai_options.as_ref(),
                            self.ai_pending,
                            ai_focused,
                            cx,
                        ))
                        .child(div().flex_1())
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(SUBTEXT))
                                .child("ctrl-q to quit"),
                        ),
                )
            })
            // ── Main column ──
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .bg(rgb(BG))
                    .px_6()
                    .py_5()
                    .gap_4()
                    // Header: title + live stats
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_end()
                            .gap_4()
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(rgb(TEXT))
                                    .child("Downloads"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_6()
                                    .child(stat("Speed", speed_str, ACCENT))
                                    .child(stat("Running", active_n.to_string(), TEXT))
                                    .child(stat("Done", done_n.to_string(), TEXT)),
                            ),
                    )
                    // URL toolbar
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .id("url-input")
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .h(px(40.0))
                                    .px_3()
                                    .flex()
                                    .items_center()
                                    .overflow_hidden()
                                    .bg(rgb(SURFACE))
                                    .border_1()
                                    .border_color(rgb(if self.sched_state.focused.is_none() {
                                        ACCENT
                                    } else {
                                        BORDER
                                    }))
                                    .cursor_text()
                                    .on_click(cx.listener(move |this, _e, window, cx| {
                                        this.sched_state.focused = None;
                                        window.focus(&url_focus);
                                        cx.notify();
                                    }))
                                    .rounded_lg()
                                    .text_sm()
                                    .text_color(if url_input.is_empty() {
                                        rgb(SUBTEXT)
                                    } else {
                                        rgb(TEXT)
                                    })
                                    .child(if url_input.is_empty() {
                                        SharedString::from("Paste a URL and press Enter")
                                    } else {
                                        SharedString::from(url_input.clone())
                                    }),
                            )
                            .child(
                                div()
                                    .id("add-btn")
                                    .h(px(40.0))
                                    .px_5()
                                    .flex()
                                    .items_center()
                                    .bg(rgb(ACCENT))
                                    .text_color(rgb(BG))
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .rounded_lg()
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.85))
                                    .on_click(cx.listener(|this, _event, _window, _cx| {
                                        let url = this.url_input.trim().to_string();
                                        if !url.is_empty() {
                                            let options = this
                                                .ai_options
                                                .as_ref()
                                                .map(|o| o.to_aria2_options())
                                                .unwrap_or_else(|| serde_json::json!({}));
                                            this.client.add_uri(url, options);
                                            this.url_input.clear();
                                        }
                                    }))
                                    .child("Add Download"),
                            ),
                    )
                    // Download list
                    .child(
                        div()
                            .id("download-list")
                            .flex()
                            .flex_col()
                            .gap_2()
                            .flex_1()
                            .min_h(px(0.0))
                            .overflow_y_scroll()
                            .children(if downloads.is_empty() {
                                vec![empty_state().into_any_element()]
                            } else {
                                let client = self.client.clone();
                                downloads
                                    .into_iter()
                                    .map(|snap| {
                                        render_job_row(snap, client.clone()).into_any_element()
                                    })
                                    .collect()
                            }),
                    ),
            )
    }
}

// ── Sidebar helpers ──────────────────────────────────────────────────────────

fn divider() -> impl IntoElement {
    div().h(px(1.0)).w_full().bg(rgb(BORDER))
}

fn section_label(text: &'static str) -> impl IntoElement {
    div()
        .pb_1()
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(rgb(TEXT))
        .child(text)
}

fn empty_state() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_1()
        .gap_1()
        .child(
            div()
                .text_lg()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(rgb(TEXT))
                .child("Nothing downloading yet"),
        )
        .child(
            div()
                .text_sm()
                .text_color(rgb(SUBTEXT))
                .child("Paste a link above — direct URLs, or video links via yt-dlp."),
        )
}

// ── Job row ──────────────────────────────────────────────────────────────────

fn render_job_row(snap: ProgressSnapshot, client: Aria2Client) -> impl IntoElement {
    let pct = (snap.fraction() * 100.0) as u32;
    let speed = snap.speed_str();

    let filename: String = snap
        .filename
        .rsplit('/')
        .next()
        .unwrap_or(&snap.filename)
        .chars()
        .take(120)
        .collect();

    let state_color = match snap.status {
        JobState::Active => ACCENT,
        JobState::Complete => SUCCESS,
        JobState::Error => ERROR,
        _ => SUBTEXT,
    };
    let bar_color = match snap.status {
        JobState::Active => ACCENT,
        JobState::Complete => SUCCESS,
        _ => SUBTEXT,
    };

    let state_label = snap.status.label();
    let gid = snap.gid.clone();
    let status = snap.status;
    let conn = snap.connections;
    let error_msg = snap
        .error_message
        .clone()
        .unwrap_or_else(|| "download failed".to_string());

    let bytes = format!(
        "{} of {}",
        format_bytes(snap.completed_bytes),
        format_bytes(snap.total_bytes)
    );
    // Stats parts; the first is emphasised.
    let mut stats: Vec<String> = vec![format!("{pct}%")];
    match status {
        JobState::Complete => stats.push(format_bytes(snap.total_bytes)),
        JobState::Active => {
            stats.push(bytes);
            stats.push(speed);
            stats.push(format!("ETA {}", snap.eta_str()));
            stats.push(format!("{conn} connections"));
        }
        _ => stats.push(bytes),
    }

    let chip = div()
        .flex_none()
        .flex()
        .items_center()
        .gap_1p5()
        .h(px(20.0))
        .px_2()
        .rounded_full()
        .border_1()
        .border_color(rgb(BORDER))
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(rgb(state_color))
        .child(
            div()
                .w(px(6.0))
                .h(px(6.0))
                .rounded_full()
                .bg(rgb(state_color)),
        )
        .child(state_label);

    let buttons = div()
        .flex_none()
        .flex()
        .gap_2()
        // Pause button – only show if active
        .when(status == JobState::Active, |d| {
            let gid_pause = gid.clone();
            let client_pause = client.clone();
            d.child(
                div()
                    .id(SharedString::from(format!("pause-{}", gid_pause)))
                    .h(px(30.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_color(rgb(TEXT))
                    .rounded_lg()
                    .cursor_pointer()
                    .hover(|s| s.border_color(rgb(SUBTEXT)))
                    .on_click(move |_event, _window, _cx| {
                        client_pause.pause(gid_pause.clone());
                    })
                    .child("Pause"),
            )
        })
        // Resume button – only show if paused
        .when(status == JobState::Paused, |d| {
            let gid_resume = gid.clone();
            let client_resume = client.clone();
            d.child(
                div()
                    .id(SharedString::from(format!("resume-{}", gid_resume)))
                    .h(px(30.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .border_1()
                    .border_color(rgb(ACCENT))
                    .text_color(rgb(ACCENT))
                    .rounded_lg()
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(ACCENT_DIM)))
                    .on_click(move |_event, _window, _cx| {
                        client_resume.resume(gid_resume.clone());
                    })
                    .child("Resume"),
            )
        })
        // Remove button – ghost; always present unless complete
        .when(status != JobState::Complete, |d| {
            let gid_remove = gid.clone();
            let client_remove = client.clone();
            d.child(
                div()
                    .id(SharedString::from(format!("remove-{}", gid_remove)))
                    .h(px(30.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_color(rgb(SUBTEXT))
                    .rounded_lg()
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(ERROR)).border_color(rgb(ERROR)))
                    .on_click(move |_event, _window, _cx| {
                        client_remove.remove(gid_remove.clone());
                    })
                    .child("Remove"),
            )
        });

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_3()
        .p(px(14.0))
        .bg(rgb(SURFACE))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded_lg()
        // Filename + chip + controls
        .child(
            div()
                .w_full()
                .flex()
                .justify_between()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w(px(0.0))
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_sm()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(TEXT))
                                .child(SharedString::from(filename)),
                        )
                        .child(chip),
                )
                .child(buttons),
        )
        .when(status != JobState::Error, |d| {
            d
                // Progress bar
                .child(
                    div()
                        .h(px(6.0))
                        .w_full()
                        .bg(rgb(BORDER))
                        .rounded_full()
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(rgb(bar_color))
                                .w(gpui::relative(snap.fraction())),
                        ),
                )
                // Stats (w_full + wrap lets long lines wrap instead of clipping)
                .child(div().w_full().flex().flex_wrap().gap_x_3().children(
                    stats.into_iter().enumerate().map(|(i, part)| {
                        div()
                            .text_xs()
                            .text_color(rgb(if i == 0 { TEXT } else { SUBTEXT }))
                            .when(i == 0, |d| d.font_weight(gpui::FontWeight::MEDIUM))
                            .child(SharedString::from(part))
                    }),
                ))
        })
        // aria2's error text, surfaced instead of failing silently (issue #1131)
        .when(status == JobState::Error, |d| {
            d.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .w_full()
                            .text_sm()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(ERROR))
                            .child("Download failed"),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_2p5()
                            .py_2()
                            .bg(rgb(BASE))
                            .rounded_md()
                            .overflow_hidden()
                            .text_xs()
                            .line_clamp(2)
                            .text_color(rgb(SUBTEXT))
                            .child(SharedString::from(error_msg)),
                    ),
            )
        })
}

// ── Utilities ────────────────────────────────────────────────────────────────

fn format_bytes(b: u64) -> String {
    const K: u64 = 1024;
    const M: u64 = K * 1024;
    const G: u64 = M * 1024;
    if b == 0 {
        return "?".to_string();
    }
    if b >= G {
        format!("{:.1} GB", b as f64 / G as f64)
    } else if b >= M {
        format!("{:.1} MB", b as f64 / M as f64)
    } else if b >= K {
        format!("{:.0} KB", b as f64 / K as f64)
    } else {
        format!("{b} B")
    }
}

fn format_bytes_per_sec(bps: u64) -> String {
    const K: u64 = 1024;
    const M: u64 = K * 1024;
    const G: u64 = M * 1024;
    if bps >= G {
        format!("{:.1} GB/s", bps as f64 / G as f64)
    } else if bps >= M {
        format!("{:.1} MB/s", bps as f64 / M as f64)
    } else if bps >= K {
        format!("{:.1} KB/s", bps as f64 / K as f64)
    } else {
        format!("{bps} B/s")
    }
}

// ── Window opener ────────────────────────────────────────────────────────────

pub fn open_main_window(client: Aria2Client, cx: &mut App) -> gpui::WindowHandle<MainWindow> {
    // Register key bindings at the application level.
    cx.bind_keys([
        KeyBinding::new("enter", SubmitUrl, Some("persepolis")),
        KeyBinding::new("backspace", BackspaceChar, Some("persepolis")),
        KeyBinding::new("ctrl-q", Quit, Some("persepolis")),
    ]);

    let bounds = Bounds::centered(None, size(px(900.0), px(640.0)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some(SharedString::from("Persepolis")),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            ..Default::default()
        },
        |window, cx| {
            let view = cx.new(|cx| MainWindow::new(client, cx));
            // Focus the root handle, or the window never receives key events
            // (URL entry, bindings) — first-launch bug caught on zenith.
            let handle = view.read(cx).focus_handle(cx);
            handle.focus(window);
            view
        },
    )
    .expect("failed to open main window")
}
