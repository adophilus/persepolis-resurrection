# AGENTS.md — Persepolis Resurrection

Operating brief for AI agents working on this repo. Read fully before acting.

## What this is

A hackathon project: **Persepolis Download Manager resurrected** for
[Kiroween 2026](https://kiroween.devpost.com) (Resurrection category — "bring
dead technology back to life"). Persepolis (upstream
[persepolisdm/persepolis](https://github.com/persepolisdm/persepolis), GPL-3.0,
7.5k★) went dormant in Aug 2025. This project keeps its proven **aria2 + yt-dlp**
engine and replaces the dead Qt UI with a **Rust + gpui** desktop app.

- Public repo: https://github.com/adophilus/persepolis-resurrection
- Upstream fork (for issue references): https://github.com/adophilus/persepolis
- **Submission deadline: Friday Dec 4, 2026, 23:00 WAT** (Devpost).
- The `.kiro/` directory (spec, tasks, steering, hooks) is a **judged evidence
  trail** — Kiro planned/implemented/reviewed per the workflow below. Do not
  delete or rewrite it as "cleanup". Commit history deliberately alternates
  Kiro-authored and human-authored commits; preserve that shape.

## Machine topology

All reachable over a VPN mesh; user `adophilus` everywhere; ssh keys work
between all pairs (verified: contabo→zenith, contabo→nadir, zenith→contabo).

| Machine | Host | Role | Notes |
|---|---|---|---|
| **contabo** | `contabo.vpn` (10.100.0.1) | Dev driver, NixOS VPS, UTC | Warm `target/`, `gh` authed, **kiro-cli 3.8.1 signed in**, pi sessions live here. Root shell: tmux session `hackathons`, window 2 (`sudo su`). |
| **zenith** | `zenith.vpn` (10.100.0.2) | **Home Linux laptop, Hyprland/Wayland — the only machine with a display** | The GUI app runs and demos get recorded here. kiro-cli installed (`~/.bun/bin/kiro-cli`), grim/wtype/ydotool/hyprctl present, wf-recorder NOT installed. |
| **nadir** | `nadir.vpn` | Home Mac desktop, macOS 15.8.3, Intel (x86_64-darwin) | Repo synced; **cannot build**: gpui's build compiles Metal shaders and the `metal` tool only ships in full Xcode (~12GB, not installed; Command Line Tools are insufficient). Don't try to build here without installing Xcode first. |

Shell gotcha: zenith and nadir default to **fish**. Wrap remote commands in
`bash -c "..."`; fish expands `$var` inside double quotes and uses `$status`
not `$?`.

## How to launch, run, see, and drive the app

**The app needs a display. Build anywhere; run on zenith.** contabo has no GUI.

### Build
```bash
cd ~/.projects/personal/hackathons/2026/12/kiroween-2026/persepolis-resurrection
nix develop -c cargo build      # cold ~10-30 min, warm ~1 min; just check = fmt+clippy
```

### Run (on zenith, from ssh)
```bash
cd ~/.projects/personal/hackathons/2026/12/kiroween-2026/persepolis-resurrection
nohup bash -c 'export DISPLAY=:0 XDG_SESSION_TYPE=wayland \
  XDG_RUNTIME_DIR=/run/user/$(id -u) \
  DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus; \
  nix develop -c env RUST_LOG=info ./target/debug/persepolis > /tmp/app.log 2>&1' &
```
All four env vars are required — without them gpui can't reach the Wayland
session and the process dies **silently**. The `env RUST_LOG=info` prefix is
load-bearing: `nix develop -c ./binary` (no `env`) fails silently too. The
`nix develop` wrapper takes ~20s to eval before the binary execs, so wait
before checking `pgrep -x persepolis`.

The app spawns its own `aria2c` (from the nix shell) with `--enable-rpc`, a
session file, and `--auto-file-renaming=false`, then talks JSON-RPC over
websocket to it. Logs (spawns, RPC, yt-dlp resolution, schedule enforcement)
go to stdout → `/tmp/app.log`.

### See it (three ways, cheapest first)
1. **You're at the machine** — the window opens on zenith's Hyprland desktop.
2. **Screenshot over ssh** (no permissions needed):
   ```bash
   export HYPRLAND_INSTANCE_SIGNATURE=$(ls /run/user/$(id -u)/hypr/ | head -1)
   export XDG_RUNTIME_DIR=/run/user/$(id -u)
   hyprctl dispatch focuswindow <address>   # keyboard focus
   grim /tmp/shot.png                       # captures the focused output
   scp zenith.vpn:/tmp/shot.png .           # then view the png (pi reads images)
   ```
   The signature **changes on every reboot** — re-derive via `ls`, never cache.
3. **Orca computer use** (`orca computer ...` on zenith) — accessibility tree,
   clicks, typing. Already permitted on zenith. (macOS nadir variant exists but
   is irrelevant — no build.)

### Drive it (input injection over ssh)
- **Focus:** `hyprctl dispatch focuswindow <addr>` — required before any typing.
- **Type:** `wtype "text"` then `wtype -k Return` (wtype is installed; needs the
  same env vars).
- **Find the window:** gpui sets **no class/title on Wayland**, so in
  `hyprctl clients` it's the entry with an empty class — matched by
  `hyprctl clients | grep "^Window .* -> :"`.
- **Clicks:** NOT possible without `ydotoold` + uinput access (needs the sudo
  password; not yet set up). Buttons (Pause/Resume/Remove/schedule toggle/Ask)
  are clicked by the human. Keyboard works for URL entry + Enter only.
- **Focus wars:** Hyprland hands keyboard focus to whatever the human's mouse
  last clicked. Tell the human to keep hands off before injecting keystrokes,
  or your `wtype` input silently lands in their app.
- **Center/move/resize:** `hyprctl dispatch centerwindow`,
  `movetoworkspacesilent <ws>,<addr>`, `resizewindowpixel exact W H,<addr>`
  (floating windows only; new windows arrive tiled).

## Dev loop (contabo → zenith)

contabo is the editing/CI machine; zenith is the display machine.
```bash
# on contabo: edit, commit, push
git push
# on zenith:
git fetch origin && git merge --ff-only origin/main   # NOT plain `git pull` —
                       # it intermittently reports up-to-date when it isn't
nix develop -c cargo build
# then relaunch as above
```
`just check` = fmt + clippy `-D warnings`; `just run` = cargo run; `just test`.
The clippy gate is strict (warnings deny); fmt every edit batch.

## Architecture (already implemented — don't regress)

- gpui UI is a **thin client**: it renders snapshots and sends commands. No
  download logic in the UI layer. All RPC in `src/rpc/`, all windows in `src/ui/`.
- `aria2c` is spawned with `--enable-rpc --auto-file-renaming=false
  --save-session=...`; the UI polls `tellActive/tellWaiting/tellStopped` once a
  second into a fixed-size snapshot map. **Never buffer download data in app
  memory** (that's upstream bug #1130's OOM class).
- Video URLs (youtube/vimeo/dailymotion/twitch hosts) are resolved by bundled
  `yt-dlp` (`-f b -g --no-playlist`) then re-submitted to aria2 as direct URLs.
- `--auto-file-renaming=false` + surfaced errors (upstream #1068/#1131 fixes —
  the UI shows aria2's raw errorMessage on failed rows).
- AI command bar: `src/rpc/ai.rs::ask_kiro` wraps the prompt, shells
  `kiro-cli chat --no-interactive --trust-workspace`, parses
  `connections/folder/filename` lines into aria2 options (`split` +
  `max-connection-per-server`, `dir`, `out`). **Runs on a dedicated tokio
  runtime** (`ai.rs`) — gpui's executor is smol-based and `tokio::process`
  panics outside tokio. Don't "simplify" that wrapper away.
- Keyboard input requires the root `FocusHandle` to be focused at window open
  (`open_main_window` does `handle.focus(window)`). Removing that line makes
  every keystroke silently dead — that bug shipped once (cbc8991 fixed it).
- Flex chain gotcha: long single-line text inflates flex min-content width and
  pushes rows past the viewport. `min_w(px(0.))` on flex_1 columns + `w_full()`
  on long text lines keeps wrapping (4ce02c4). The sidebar auto-hides below
  760px viewport width (responsive via `window.viewport_size()` in render).
- flake: dev shell works on Linux and macOS; Linux GPU/X11 libs are guarded
  behind `stdenv.isLinux` (wayland/mesa refuse darwin eval). Rust toolchain is
  pinned via `rust-toolchain.toml` (stable).

## Project state as of Dec 4

- M1–M4 complete (window+RPC+progress, pause/resume/remove+persistence,
  schedule panel+enforcement+yt-dlp, AI command bar). 8 tests green, clippy
  `-D warnings` clean, fresh GitHub clone verified reproducible.
- Kiroween's judged checklist has been run once live on zenith: add URL →
  progress → Complete; error rows surface aria2 errors; registry persists.
- **Remaining for submission** (human-in-the-loop steps are marked):
  1. Rehearse + record the demo video on zenith per
     `docs/submission/demo-script.md` (needs: clean relaunch first — fresh
     aria2 session gives an empty list; use
     `https://proof.ovh.net/files/10Mb.dat` as the test URL — speed.hetzner.de
     fails DNS from zenith; publish public on YouTube). *Human: screen record
     + upload.*
  2. Publish the X post (`docs/submission/social-post.md` — must literally
     start with #KiroweenHackathon26). *Human: X account.*
  3. Publish the blog post (`docs/submission/blog-post.md`, dev.to via GitHub
     sign-in). *Human: account.*
  4. Submit the Devpost form — prepared answers in
     `docs/submission/devpost-answers.md`; repo URL
     https://github.com/adophilus/persepolis-resurrection . *Human: Devpost
     account.*
- Known-untested surfaces: Pause/Resume/Remove/schedule-toggle/Ask buttons
  (click-only; code-reviewed, never hand-exercised — first rehearsal step).
- Kiro credits: kiro-cli on contabo is signed in; sign-in on zenith is
  interactive (`kiro-cli`, browser flow) and was last done Dec 3.

## Demo baseline (read before demoing/recording)

The verified demo state is git tag **`demo-baseline` = 4ce02c4** (plus
`5cd8674`, docs-only, runtime-identical). Verified on zenith: app builds,
launches, downloads complete end-to-end, errors surface, sidebar + palette +
responsive behavior all visually confirmed.

If `origin/main` has moved past it (another agent committing), do NOT demo
from an unverified HEAD. Either:
1. `git fetch && git checkout demo-baseline && nix develop -c cargo build`
   and run from the tag, or
2. quickly re-verify the new HEAD with the launch + screenshot loop above,
   then demo from it.

The running instance on zenith (built from 4ce02c4-era code) is expected to
stay alive; if it's gone, relaunch per "Run" above. Note: zenith rebooting
changes HYPRLAND_INSTANCE_SIGNATURE — re-derive via
`ls /run/user/$(id -u)/hypr/`.
