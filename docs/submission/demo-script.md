# Demo video script (~3:30, record at your pace)

Upload: public YouTube video. Link goes in the Devpost submission form.

**Before recording:** rehearse once. Have the repo README + a terminal ready.
`RUST_LOG=info` gives visible schedule/yt-dlp lines if you want them in a
second terminal.

| Time | On screen | Say (paraphrase, don't read) |
|------|-----------|------------------------------|
| 0:00–0:20 | Terminal: `git log --oneline` then `ls .kiro/specs .kiro/steering .kiro/hooks` | "This is Persepolis Resurrection — a download manager dead since 2025, brought back for Kiroween's Resurrection category. Everything was driven through Kiro: spec, plan, build, review — you can see the commits reference the spec numbers." |
| 0:20–0:50 | Launch app (`just run` or `cargo run`). Paste `https://speed.hetzner.de/100MB.bin`, hit Add Download | "The original's Qt UI crashed on modern systems. We kept the one part that still worked — the aria2 engine — and rebuilt the interface as a GPU-rendered Rust app. Live progress, right from aria2's RPC." |
| 0:50–1:20 | Add a second URL (any file). Pause it, Resume it, then Remove it | "Pause, resume, remove — and removed jobs don't leave ghosts in the persisted registry." |
| 1:20–2:00 | Schedule panel: click End field, set it 1 minute in the future, Enter. Watch the active download pause when the window closes | "Persepolis's signature feature: download windows. The scheduler pauses active jobs outside the window and only auto-resumes what it auto-paused — your manual pauses are respected." |
| 2:00–2:45 | Paste a YouTube URL → Add. Point at status | "Video pages go through yt-dlp first — it resolves the direct stream and hands it to aria2. If yt-dlp fails, the error surfaces in the UI instead of failing silently. That's the exact bug class that killed the original." |
| 2:45–3:20 | AI bar: type `8 connections, save to ~/Videos`, click Ask. Wait for summary line, then add the speed-test URL again | "The AI command bar: plain language in, aria2 options out. Eight connections means both split and max-connection-per-server, or it wouldn't actually parallelize." |
| 3:20–3:40 | Quit, relaunch. Download list is still there | "Everything persists across restarts — the download list and aria2's own session file." |

**If something breaks on camera:** say "that's the pre-review build" and cut.
Rehearse first so this doesn't happen.
