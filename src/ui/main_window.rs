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
pub(crate) const ERROR: u32 = 0xE5534B; // blood
pub(crate) const TEXT: u32 = 0xE8E0D0; // bone
pub(crate) const SUBTEXT: u32 = 0x8F8574; // warm gray
pub(crate) const BORDER: u32 = 0x33302A;

// ── MainWindow ───────────────────────────────────────────────────────────────

pub struct MainWindow {
    pub(crate) client: Aria2Client,
    url_input: String,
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
        let downloads = self.downloads.clone();
        let focus = self.focus.clone();
        // Responsive: hide the sidebar on narrow windows (gpui re-renders on
        // resize, so this acts as a breakpoint).
        let show_sidebar = window.viewport_size().width > px(760.0);

        let active_n = downloads
            .iter()
            .filter(|s| s.status == JobState::Active)
            .count();
        let done_n = downloads
            .iter()
            .filter(|s| s.status == JobState::Complete)
            .count();
        let total_speed: u64 = downloads
            .iter()
            .filter(|s| s.status == JobState::Active)
            .map(|s| s.download_speed)
            .sum();
        let speed_str = if active_n > 0 {
            format_bytes_per_sec(total_speed)
        } else {
            "idle".to_string()
        };

        div()
            .id("root")
            .key_context("persepolis")
            .track_focus(&focus)
            .on_action(cx.listener(|this, _: &SubmitUrl, _window, _cx| {
                // Enter in a schedule field applies the window instead of adding.
                if this.sched_state.focused == Some(ScheduleField::AiBar) {
                    this.dispatch_ask(_cx);
                    this.sched_state.focused = None;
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
            }))
            .on_action(cx.listener(|this, _: &BackspaceChar, _window, _cx| {
                if this.sched_state.focused == Some(ScheduleField::AiBar) {
                    this.ai_input.pop();
                } else if this.sched_state.focused.is_some() {
                    this.sched_state.pop_char();
                } else {
                    this.url_input.pop();
                }
            }))
            .on_action(cx.listener(|_this, _: &Quit, _window, cx| {
                cx.quit();
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, _cx| {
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
                        .w(px(190.0))
                        .h_full()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .p_3()
                        .border_r_1()
                        .border_color(rgb(BORDER))
                        // Brand
                        .child(
                            div()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(rgb(ACCENT))
                                        .child("▲ Persepolis"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(SUBTEXT))
                                        .child("☠ resurrected · Kiroween 2026"),
                                ),
                        )
                        .child(divider())
                        // Filters
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(filter_row("↓ all ", &downloads.len().to_string(), true))
                                .child(filter_row("~ active ", &active_n.to_string(), false))
                                .child(filter_row("☠ done ", &done_n.to_string(), false)),
                        )
                        .child(divider())
                        // Schedule
                        .child(render_schedule_panel(&self.client, &self.sched_state, cx))
                        .child(divider())
                        // AI bar
                        .child(render_ai_bar(
                            &self.ai_input,
                            self.ai_result.as_deref(),
                            self.ai_options.as_ref(),
                            self.ai_pending,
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
                    .p_4()
                    .gap_3()
                    // Header: title + live counters
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(rgb(SUBTEXT))
                                    .child("Download Manager"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_3()
                                    .text_xs()
                                    .text_color(rgb(SUBTEXT))
                                    .child(SharedString::from(format!("↓ {}", speed_str)))
                                    .child(SharedString::from(format!("{} active", active_n)))
                                    .child(SharedString::from(format!("{} done", done_n))),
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
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .h(px(38.0))
                                    .px_3()
                                    .py_2()
                                    .bg(rgb(SURFACE))
                                    .border_1()
                                    .border_color(rgb(BORDER))
                                    .rounded_md()
                                    .text_sm()
                                    .text_color(if url_input.is_empty() {
                                        rgb(SUBTEXT)
                                    } else {
                                        rgb(TEXT)
                                    })
                                    .child(if url_input.is_empty() {
                                        SharedString::from("Paste or type a URL, then press Enter…")
                                    } else {
                                        SharedString::from(url_input.clone())
                                    }),
                            )
                            .child(
                                div()
                                    .id("add-btn")
                                    .px_4()
                                    .py_2()
                                    .bg(rgb(ACCENT))
                                    .text_color(rgb(BG))
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .rounded_md()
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
                    .child(div().flex().flex_col().gap_2().flex_1().children(
                        if downloads.is_empty() {
                            vec![empty_state().into_any_element()]
                        } else {
                            let client = self.client.clone();
                            downloads
                                .into_iter()
                                .map(|snap| render_job_row(snap, client.clone()).into_any_element())
                                .collect()
                        },
                    )),
            )
    }
}

// ── Sidebar helpers ──────────────────────────────────────────────────────────

fn divider() -> impl IntoElement {
    div().h(px(1.0)).w_full().bg(rgb(BORDER))
}

fn filter_row(label: &str, count: &str, active: bool) -> impl IntoElement {
    div()
        .flex()
        .justify_between()
        .px_2()
        .py_1()
        .rounded_md()
        .text_sm()
        .when(active, |d| {
            d.bg(rgb(SURFACE))
                .text_color(rgb(TEXT))
                .font_weight(gpui::FontWeight::MEDIUM)
        })
        .when(!active, |d| d.text_color(rgb(SUBTEXT)))
        .child(SharedString::from(label.to_string()))
        .child(SharedString::from(count.to_string()))
}

fn empty_state() -> impl IntoElement {
    let dim = rgb(SUBTEXT);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .flex_1()
        .gap_1()
        .text_color(dim)
        .child(div().text_base().child("˚ ✦ ˚"))
        .child(div().text_base().child(" (\\____/)"))
        .child(
            div()
                .text_base()
                .child(" ( -ᴥ- )  nothing in the graveyard"),
        )
        .child(div().text_base().child(" /|    |\\  add a URL above"))
        .child(div().text_base().child("  \"  \"    to resurrect one"))
}

// ── Job row ──────────────────────────────────────────────────────────────────

fn render_job_row(snap: ProgressSnapshot, client: Aria2Client) -> impl IntoElement {
    let pct = (snap.fraction() * 100.0) as u32;
    let speed = snap.speed_str();
    let eta = snap.eta_secs().map(format_eta).unwrap_or_default();

    let filename: String = snap
        .filename
        .rsplit('/')
        .next()
        .unwrap_or(&snap.filename)
        .chars()
        .take(60)
        .collect();

    let state_color = match snap.status {
        JobState::Active => rgb(SUCCESS),
        JobState::Complete => rgb(ACCENT),
        JobState::Error => rgb(ERROR),
        _ => rgb(SUBTEXT),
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
        "{}/{}",
        format_bytes(snap.completed_bytes),
        format_bytes(snap.total_bytes)
    );
    let stats_line = match status {
        JobState::Complete => format!("✦ resurrected · {}", format_bytes(snap.total_bytes)),
        JobState::Active => {
            let mut parts = vec![format!("{pct}%"), bytes.clone()];
            if !speed.is_empty() {
                parts.push(speed.clone());
            }
            if !eta.is_empty() {
                parts.push(format!("ETA {eta}"));
            }
            parts.push(format!("{conn} conn"));
            parts.join(" · ")
        }
        JobState::Paused => format!("{pct}% · {bytes} · paused"),
        JobState::Error => "download failed".to_string(),
        _ => format!("{pct}% · {bytes}"),
    };

    div()
        .flex()
        .flex_row()
        .gap_2()
        .bg(rgb(SURFACE))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded_md()
        .overflow_hidden()
        // State stripe
        .child(div().w(px(3.0)).bg(state_color))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w(px(0.0))
                .p_2()
                // Filename + state badge + controls
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(rgb(TEXT))
                                        .child(SharedString::from(filename)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(state_color)
                                        .child(state_label),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                // Pause button – only show if active
                                .when(status == JobState::Active, |d| {
                                    let gid_pause = gid.clone();
                                    let client_pause = client.clone();
                                    d.child(
                                        div()
                                            .id(SharedString::from(format!("pause-{}", gid_pause)))
                                            .px_2()
                                            .py_1()
                                            .text_xs()
                                            .bg(rgb(BORDER))
                                            .text_color(rgb(TEXT))
                                            .rounded_md()
                                            .cursor_pointer()
                                            .hover(|s| s.bg(rgb(0x585B70)))
                                            .on_click(move |_event, _window, _cx| {
                                                client_pause.pause(gid_pause.clone());
                                            })
                                            .child("⏸ Pause"),
                                    )
                                })
                                // Resume button – only show if paused
                                .when(status == JobState::Paused, |d| {
                                    let gid_resume = gid.clone();
                                    let client_resume = client.clone();
                                    d.child(
                                        div()
                                            .id(SharedString::from(format!(
                                                "resume-{}",
                                                gid_resume
                                            )))
                                            .px_2()
                                            .py_1()
                                            .text_xs()
                                            .bg(rgb(SUCCESS))
                                            .text_color(rgb(BG))
                                            .rounded_md()
                                            .cursor_pointer()
                                            .hover(|s| s.opacity(0.85))
                                            .on_click(move |_event, _window, _cx| {
                                                client_resume.resume(gid_resume.clone());
                                            })
                                            .child("▶ Resume"),
                                    )
                                })
                                // Remove button – always present unless complete
                                .when(status != JobState::Complete, |d| {
                                    let gid_remove = gid.clone();
                                    let client_remove = client.clone();
                                    d.child(
                                        div()
                                            .id(SharedString::from(format!(
                                                "remove-{}",
                                                gid_remove
                                            )))
                                            .px_2()
                                            .py_1()
                                            .text_xs()
                                            .bg(rgb(ERROR))
                                            .text_color(rgb(TEXT))
                                            .rounded_md()
                                            .cursor_pointer()
                                            .hover(|s| s.opacity(0.85))
                                            .on_click(move |_event, _window, _cx| {
                                                client_remove.remove(gid_remove.clone());
                                            })
                                            .child("✕ Remove"),
                                    )
                                }),
                        ),
                )
                // Progress bar
                .child(
                    div()
                        .h(px(5.0))
                        .w_full()
                        .bg(rgb(BORDER))
                        .rounded_full()
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(state_color)
                                .w(gpui::relative(snap.fraction())),
                        ),
                )
                // Stats (w_full lets long lines wrap instead of clipping)
                .child(
                    div()
                        .w_full()
                        .text_xs()
                        .text_color(rgb(SUBTEXT))
                        .child(SharedString::from(stats_line)),
                )
                // aria2's error line, surfaced instead of failing silently (issue #1131)
                .when(status == JobState::Error, |d| {
                    d.child(
                        div()
                            .w_full()
                            .text_xs()
                            .text_color(rgb(ERROR))
                            .child(SharedString::from(format!("⚠ {error_msg}"))),
                    )
                }),
        )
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

fn format_eta(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
    } else if secs >= 60 {
        format!("{}m {:02}s", secs / 60, secs % 60)
    } else {
        format!("{secs}s")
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
