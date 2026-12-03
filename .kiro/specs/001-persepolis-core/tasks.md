# Tasks — Spec 001 M3 + M4

**Spec:** `.kiro/specs/001-persepolis-core/spec.md`  
**Branch target:** `main`  
**Run all cargo commands via:** `nix develop -c cargo …`  
**After every `.rs` edit:** `just check` must pass before moving to the next task.

---

## Milestone M3 — Scheduling panel + yt-dlp handoff

### M3-1  Add `chrono` to Cargo.toml and `yt-dlp` to flake.nix

**Cargo.toml:** Add `chrono = { version = "0.4", features = ["serde"] }` to
`[dependencies]`. `tokio` already carries `process` through `features = ["full"]`.

**flake.nix:** Add `yt-dlp` to the `packages` list in `devShells.default` so
`yt-dlp` is on PATH inside `nix develop`. This is required for M3-9; adding it
here keeps the flake edit isolated.

**Done when:** `just check` passes; `nix develop -c yt-dlp --version` prints a
version line.

---

### M3-2  Define schedule types in `src/rpc/types.rs`

Add two new public types (no UI, no RPC yet):

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleWindow {
    pub start: chrono::NaiveTime,  // e.g. 23:00 — download starts
    pub stop:  chrono::NaiveTime,  // e.g. 07:00 — download stops
                                   // if stop < start the window wraps midnight
    pub days:  ScheduleDays,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ScheduleDays {
    Every,
    Weekdays,
    Custom(u8),  // bits 0–6 = Mon–Sun
}
```

**Done when:** `just check` passes; no UI or RPC code changed.

---

### M3-3  Persist schedule in `DownloadRegistry`

The schedule is a global app setting (one active window at a time), not a
per-job attribute. In `src/persistence.rs`:

- Add `pub active_schedule: Option<ScheduleWindow>` as a top-level field on
  `DownloadRegistry` (not on `PersistedJob`).
- Annotate it `#[serde(default)]` so existing `downloads.json` files load
  without error.
- Add `pub fn set_schedule(&mut self, w: Option<ScheduleWindow>)` and
  `pub fn get_schedule(&self) -> Option<&ScheduleWindow>` convenience methods.

**Done when:** `just check` passes; `DownloadRegistry::load()` can still
deserialize a file written by M2 without the new field.

---

### M3-4  Add scheduler field and stub setter to `Aria2Client`

In `src/rpc/client.rs`:

- Add `active_schedule: Arc<Mutex<Option<ScheduleWindow>>>` to `Aria2Client`.
- Initialise it to `Arc::new(Mutex::new(None))` in `connect`.
- Add `pub fn get_active_schedule(&self) -> Option<ScheduleWindow>` (clones out of
  the mutex for the UI to read without holding the lock).

Do **not** add enforcement logic here; that is M3-5. The setter is added in M3-6
after the enforcement tick exists, so it has something to wake.

**Done when:** `just check` passes.

---

### M3-5  Implement schedule enforcement in the poll loop

Inside the `tokio::spawn` poll loop in `Aria2Client::connect`, add a second
`tokio::time::interval` ticker at **30-second** resolution. On each tick:

1. Lock `active_schedule` briefly to read a clone; drop the lock immediately.
2. If `None`, skip.
3. If `Some(window)`, call `chrono::Local::now().time()` and determine whether the
   current time is in the **stop zone** (download should be paused) or the **start
   zone** (download should be running):
   - Stop zone: `start ≤ now < stop` when `start ≤ stop` (same day), or
     `now ≥ start || now < stop` when `start > stop` (midnight-wrapping).
   - Invert the predicate for the start zone.
4. Send `aria2.pauseAll` (stop zone) or `aria2.unpauseAll` (start zone) via the
   existing WebSocket sink. Log the action at `info!` level.

Idempotent RPC is fine: aria2 silently ignores `pauseAll` on an already-paused
queue and `unpauseAll` on a running one.

**Done when:** `just check` passes; the new tick branch compiles with no clippy
warnings.

---

### M3-6  Add `Aria2Command::SetSchedule` and the public setter

In `src/rpc/client.rs`:

- Add `SetSchedule { window: Option<ScheduleWindow> }` to `Aria2Command`.
- In the command-match arm, write `window` into `active_schedule` (the mutex added
  in M3-4).
- Add `pub fn set_schedule_cmd(&self, window: Option<ScheduleWindow>)` to
  `Aria2Client`, mirroring `add_uri` / `pause` / `resume` / `remove`.

**Done when:** `just check` passes.

---

### M3-7  Add schedule panel UI in `src/ui/schedule_panel.rs`

Create `src/ui/schedule_panel.rs`. The file needs:

```rust
use crate::rpc::{Aria2Client, types::ScheduleWindow, types::ScheduleDays};
use crate::ui::main_window::MainWindow;  // needed for Context<MainWindow>
```

Expose one function:

```rust
pub fn render_schedule_panel(
    client: &Aria2Client,
    schedule_start: &str,
    schedule_stop: &str,
    schedule_days: &ScheduleDays,
    schedule_enabled: bool,
    cx: &mut gpui::Context<MainWindow>,
) -> impl gpui::IntoElement
```

Passing individual fields instead of a `&MainWindow` avoids a borrow-of-self
conflict when the caller renders inside `Render::render`.

The panel renders:
- An "Enable schedule" toggle that calls `client.set_schedule_cmd(None)` when
  turned off, or submits the current form values when turned on.
- Two `HH:MM` text inputs for start and stop (display only — the user types into
  `MainWindow`'s `schedule_start` / `schedule_stop` string fields via `on_key_down`).
- A day-selector row: **Every** / **Weekdays** / **Custom** buttons; Custom
  unhides M–S individual toggles.
- An **Apply** button that parses the two time strings, builds a `ScheduleWindow`,
  and calls `client.set_schedule_cmd(Some(window))`.

Add to `MainWindow`:
  `schedule_start: String`, `schedule_stop: String`,
  `schedule_days: ScheduleDays`, `schedule_enabled: bool`.

Add a `FocusedField` enum to `main_window.rs`:
  `enum FocusedField { UrlBar, ScheduleStart, ScheduleStop }`.
Route `on_key_down` through it so printable characters go to the focused field.
The URL bar behaviour is unchanged when `focused_field == UrlBar`.

Declare `pub mod schedule_panel;` in `src/ui/mod.rs`.

**Done when:** `just check` passes; the panel is visually present (gated behind
the toggle added in M3-8) and Apply does not panic on well-formed time strings.

---

### M3-8  Wire schedule panel into `MainWindow::render` and restore on startup

In `src/ui/main_window.rs`:

- Add `show_schedule: bool` to `MainWindow`.
- Add a **📅 Schedule** toggle button in the header row; clicking it flips
  `show_schedule` via `cx.listener`.
- When `show_schedule` is true, render `schedule_panel::render_schedule_panel`
  between the URL bar and the download list.
- When Apply is pressed, also persist: `registry.lock().set_schedule(Some(window));
  registry.lock().save();` — this requires passing the registry `Arc` into
  `MainWindow`. Add an `Arc<Mutex<DownloadRegistry>>` field `registry` to
  `MainWindow` and thread it in from `open_main_window`.
- In `MainWindow::new`, read `registry.lock().get_schedule().cloned()` and, if
  `Some`, call `client.set_schedule_cmd(Some(window))` to restore the schedule
  without user action.

**Done when:** `just check` passes; the schedule panel toggles; Apply persists the
window to `downloads.json`; a fresh app start with an existing session file
restores the last schedule.

---

### M3-9  Implement yt-dlp URL detection and resolution

Create `src/rpc/ytdlp.rs`:

```rust
/// True if the URL requires yt-dlp to get a direct media link.
/// Matches hosts: youtube.com, youtu.be, vimeo.com, dailymotion.com,
/// twitch.tv, twitter.com, x.com, tiktok.com, instagram.com.
pub fn needs_ytdlp(url: &str) -> bool { … }

/// Spawn `yt-dlp --get-url --no-playlist --no-warnings <url>`.
/// Returns one direct URL per line (playlists are not expanded here).
/// Falls back gracefully: on any error returns Err(e).
pub async fn resolve_url(url: &str) -> anyhow::Result<Vec<String>> { … }
```

For `needs_ytdlp`: parse `url` with `url::Url::parse` (add `url = "2"` to
`Cargo.toml`), extract the host, check against the list. Return `false` on parse
failure (treat as direct).

For `resolve_url`: `tokio::process::Command::new("yt-dlp")` with args
`["--get-url", "--no-playlist", "--no-warnings", url]`. Capture stdout. Split on
newlines, filter blanks, return. Non-zero exit → `Err`.

Declare `pub mod ytdlp;` in `src/rpc/mod.rs`.

**Done when:** `just check` passes. Calling `needs_ytdlp("https://youtube.com/watch?v=X")` returns `true`; `needs_ytdlp("https://speed.hetzner.de/100MB.bin")` returns `false`.

---

### M3-10  Wire yt-dlp into `Aria2Command::AddUri`

In the `AddUri` match arm inside `Aria2Client`'s background task:

- If `ytdlp::needs_ytdlp(&url)`:
  - Await `ytdlp::resolve_url(&url)`.
  - On `Ok(urls)`: submit each URL as a separate `aria2.addUri` RPC call, then
    update the registry with each new URL (status `"waiting"`).
  - On `Err(e)`: log `error!("yt-dlp failed: {e}, falling back to direct")` and
    submit the original URL unchanged.
- Otherwise: existing direct-submit path unchanged.

No changes to the public `add_uri` signature.

**Done when:** `just check` passes.

---

### M3-11  Commit M3

Run `just check` (must be clean). Run `nix develop -c cargo build`. Commit all
staged changes:

```
feat(spec-001-M3): scheduling panel + yt-dlp handoff
```

---

## Milestone M4 — AI command bar + final polish

### M4-1  Probe kiro CLI interface

Before writing any code, run:

```bash
kiro --help 2>&1 | head -40
kiro ask --help 2>&1 | head -40
```

Record the actual flag names for non-interactive mode and single-shot query.
Update M4-2's implementation to use those flags. If `kiro` is not on PATH inside
`nix develop`, add it; if it cannot be added, the AI bar falls back to a
stub that returns a fixed hint string (document that in the task notes before
proceeding).

**Done when:** the actual invocation syntax is confirmed and written down in a
comment at the top of `src/rpc/ai.rs`.

---

### M4-2  Implement kiro-cli invocation in `src/rpc/ai.rs`

Create `src/rpc/ai.rs`:

```rust
/// Invoke kiro CLI with `prompt` and return its text response.
/// Exact flags determined in M4-1.
/// Times out after 30 seconds.
pub async fn ask_kiro(prompt: &str) -> anyhow::Result<String>
```

Use `tokio::process::Command` to spawn `kiro` with the flags established in M4-1.
Capture stdout. Wrap the entire `.await` in `tokio::time::timeout(Duration::from_secs(30), …)`.
On timeout, return `Err(anyhow::anyhow!("kiro timed out"))`.
On non-zero exit code, return `Err` with the stderr content.

Declare `pub mod ai;` in `src/rpc/mod.rs`.

**Done when:** `just check` passes.

---

### M4-3  Add AI result parsing in `src/rpc/ai.rs`

Add a typed result struct and parser to `src/rpc/ai.rs` (keep parsing out of the
UI layer per the steering rule):

```rust
#[derive(Debug, Default, Clone)]
pub struct AiDownloadOptions {
    pub connections: Option<u8>,   // from "connections: N" or "split: N"
    pub folder:      Option<String>, // from "folder: <path>" or "dir: <path>"
    pub filename:    Option<String>, // from "filename: <name>" or "out: <name>"
}

/// Parse a kiro-cli response string into structured download options.
/// Best-effort: unrecognised text is ignored.
pub fn parse_options(response: &str) -> AiDownloadOptions { … }
```

Use `str::contains` / simple substring search rather than pulling in a regex crate.
Expand `~` in folder paths to the home directory using `dirs_next::home_dir`.

**Done when:** `just check` passes.

---

### M4-4  Add AI command bar UI in `src/ui/ai_bar.rs`

Create `src/ui/ai_bar.rs`:

```rust
use crate::rpc::ai::AiDownloadOptions;
use crate::ui::main_window::MainWindow;

pub fn render_ai_bar(
    ai_input: &str,
    ai_result: Option<&str>,
    ai_options: Option<&AiDownloadOptions>,
    ai_pending: bool,
    cx: &mut gpui::Context<MainWindow>,
) -> impl gpui::IntoElement
```

The bar renders:
- A text input showing `ai_input` (labelled "✦ Ask Kiro").
- An "Ask" button, opacity 0.5 and non-interactive when `ai_pending`.
- When `ai_result` is `Some`, a result box below the input (wrapping text,
  muted text colour).
- When `ai_options` is `Some` and any field is populated, a one-line summary
  below the result: e.g. "→ 8 connections · ~/Videos · lecture.mp4".

Extend `FocusedField` (added in M3-7) with `AiBar` so keyboard input routes to
`ai_input` when that field is focused.

Add to `MainWindow`:
  `ai_input: String`, `ai_result: Option<String>`, `ai_pending: bool`,
  `ai_options: Option<AiDownloadOptions>`.

Declare `pub mod ai_bar;` in `src/ui/mod.rs`.

**Done when:** `just check` passes.

---

### M4-5  Wire AI bar into `MainWindow::render` and dispatch

In `src/ui/main_window.rs`:

- Render `ai_bar::render_ai_bar` below the URL bar (always visible).
- When the "Ask" button is clicked and `!ai_pending`:
  1. Set `this.ai_pending = true`; `cx.notify()`.
  2. `cx.spawn(async move |view, cx| { … })` — capture `ai_input`.
  3. Inside the task: call `rpc::ai::ask_kiro(&ai_input).await`.
  4. On `Ok(text)`: call `rpc::ai::parse_options(&text)` to get
     `AiDownloadOptions`; write both back to `this` via `view.update`.
  5. On `Err(e)`: write `format!("Error: {e}")` to `this.ai_result`.
  6. Set `this.ai_pending = false`; `cx.notify()`.

- Extend `Aria2Command::AddUri` to carry `options: serde_json::Value`. Build
  the options object from `MainWindow`'s `ai_options` state when present:
  `{"split": N, "dir": path, "out": name}`. Pass an empty object `{}` from all
  other call sites (the URL bar Add button, keyboard Enter) so existing behaviour
  is unchanged.

- Thread the options object through to the `aria2.addUri` params in the RPC call.

**Done when:** `just check` passes; the bar is visible; Ask dispatches kiro-cli
(error shown gracefully if `kiro` is absent); parsed options are shown in the
summary line; adding a URL while options are set includes them in the RPC call.

---

### M4-6  Final clippy + fmt sweep

Run `just check`. Fix every warning reported by clippy, including:
- Any `#[allow(dead_code)]` on items now genuinely used (remove the allow).
- Any remaining `#[allow(dead_code)]` on intentionally exported-but-unused items
  (keep, but add a comment explaining why).
- Unused imports introduced during M3/M4.
- Any `unreachable_patterns` or exhaustiveness issues from new enum variants.

**Done when:** `just check` exits 0 with zero warnings on a clean run.

---

### M4-7  Commit M4

Run `nix develop -c cargo build`. Then commit:

```
feat(spec-001-M4): AI command bar + final clippy pass
```

---

## Acceptance checklist (gate before demo)

- [ ] `https://speed.hetzner.de/100MB.bin` → job appears, progress updates,
      completes, survives a restart.
- [ ] Pause and resume the same job mid-download; remove it.
- [ ] Set a schedule window that starts within 2 minutes → jobs pause/resume
      automatically at the boundary (visible in `RUST_LOG=info` output).
- [ ] Paste a YouTube URL → yt-dlp resolves it, aria2 downloads the video.
- [ ] Type "8 connections, save to ~/Videos" in the AI bar → summary line appears;
      adding a URL includes `{"split":8,"dir":"/home/…/Videos"}` in the RPC call.
- [ ] `just check` exits 0 on a clean checkout.
