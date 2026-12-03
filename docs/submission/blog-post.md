# Bonus Blog draft — for dev.to (or Hashnode/Medium)

Title: **I resurrected a dead download manager with an AI that reviews my code**

Paste into dev.to (sign in with GitHub), add tags: `rust`, `kiro`, `hackathon`,
`opensource`. Must mention Kiroween 2026 — the title/intro does. Publish during
the submission period, then put the URL in the submission form.

---

Persepolis Download Manager was one of those tools people loved without thinking
about it: 64-segment downloads that survived terrible connections, video
grabbing, scheduled queues, completely free. Then it went quiet. Last release
July 2025, last commit August, and its issue tracker is still collecting bug
reports nobody answers — crashes on macOS Tahoe, a broken Windows build, an
out-of-memory bug on large downloads.

For the [Kiroween 2026 hackathon](https://kiroween.devpost.com) I entered the
Resurrection category: bring dead technology back to life. Persepolis was the
obvious pick, because of one asymmetry — its Qt interface was dead, but the
engine underneath it, aria2, still works perfectly. The resurrection kept the
living organ and replaced the skin.

**What I built:** a GPU-rendered Rust UI ([gpui](https://github.com/zed-industries/zed)'s
framework) that talks to aria2 over JSON-RPC. Multi-segment downloads, live
progress, pause/resume, Persepolis's classic download-window scheduling, and
yt-dlp resolution for video pages. Three of the original project's top open
bugs are fixed by architecture rather than patches: progress is never buffered
in app memory (that's the 4.5GB OOM), file renaming is explicit (the mystery
`_1` suffixes), and the engine binaries are pinned with errors surfaced in the
UI (the "all downloads error" drift). Repo:
https://github.com/adophilus/persepolis-resurrection

**How Kiro changed the way I worked.** I've used AI autocomplete for a while;
this was different, because Kiro owned the *process*. I wrote the spec and
constraints, Kiro turned them into a milestone checklist. It implemented the
first milestones itself. For the later milestones it planned, I built, and then
Kiro reviewed my diff against its own plan — and caught two real bugs my tests
missed: a removed download could still be auto-resumed by the scheduler, and
the schedule input literally couldn't accept "22:00" because of an off-by-one
in the colon insertion. A reviewer that reads the spec you agreed on first is
a different tool from one that just completes your code.

The three-day constraint taught the same lesson the old Persepolis maintainers
knew: the fastest way to finish is to refuse to rewrite what already works.

Built for the Kiroween 2026 hackathon, Resurrection category. Repo:
https://github.com/adophilus/persepolis-resurrection

---

Checklist before publishing:
- [ ] dev.to publish (public URL)
- [ ] URL pasted into Devpost submission form (Bonus Blog lane)
- [ ] Social post published + its URL in the form (Social Blitz lane)
- [ ] Demo video public on YouTube + link in the form
