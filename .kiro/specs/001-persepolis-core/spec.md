# Spec 001 — Persepolis core: Rust UI over aria2

**Status:** in-progress · **Category:** Resurrection (Kiroween 2026) · **Created:** 2026-12-01

## Why

Persepolis Download Manager (7.5k★) has been dormant since August 2025. Its Qt UI
crashes on modern systems (issues #1115, #1127, #1133) while the download engine it
wraps, aria2, still works perfectly. The resurrection keeps the living part (aria2)
and replaces the dead part (the desktop interface).

## Goal

A GPU-rendered Rust desktop app (gpui) that talks to aria2c over its JSON-RPC
websocket and restores the core Persepolis workflow:

1. Add a download (URL → job, with options: filename, folder, connections)
2. Watch downloads (list with progress, speed, ETA, pause/resume/remove)
3. Schedule (start/stop times for queued jobs — Persepolis's signature feature)
4. Grab videos (URL detection hands off to bundled yt-dlp, result fed back as an
   aria2 job)
5. AI command bar (natural language → job options, powered by a local Kiro CLI call)

## Non-goals

- Browser integration / native messaging (v2)
- Windows and macOS packaging (demo targets Linux; roadmap item)
- BitTorrent/Metalink UI surfaces (aria2 supports them; UI panels are v2)

## Architecture rules

- aria2c is a spawned subprocess with `--enable-rpc`, single instance per app run.
- The UI is a thin client: no download logic in Rust beyond RPC plumbing. Progress
  comes from aria2 events/polling, never buffered in-app (fixes the #1130 OOM class).
- `--auto-file-renaming=false`, explicit overwrite prompt (fixes #1068).
- aria2 and yt-dlp are pinned, bundled binaries (fixes #1131 dependency drift).
- All UI code lives in `src/ui/`, all RPC in `src/rpc/`. No mixing.

## Milestones

- [ ] M1: `cargo run` opens a gpui window; can add a URL and download a file to
      completion with live progress
- [ ] M2: pause/resume/remove; download list persists across restarts
- [ ] M3: scheduling panel; yt-dlp handoff
- [ ] M4: AI command bar; `.kiro/hooks` clean on `cargo clippy`

## Acceptance

- Add `https://speed.hetzner.de/100MB.bin` → completes, resumable, restart-safe
- A 3-minute demo script recorded from this app runs without a crash
