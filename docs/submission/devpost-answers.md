# Devpost submission form — prepared answers

Paste-adapt these into the Kiroween 2026 submission form. All claims match the
public repo evidence (commits authored by both Kiro and me).

---

**Which category are you entering?**
Resurrection.

**What did you build? (2–3 sentences)**
Persepolis Download Manager — the beloved open-source download manager — has been
dormant since mid-2025 while its issue queue keeps filling with unanswered crash
reports. I resurrected it by keeping its battle-tested aria2 multi-segment engine
and rebuilding its dead Qt interface as a fast, GPU-accelerated Rust app, fixing
its top crashers (out-of-memory downloads, duplicate filenames, dependency rot)
along the way. The whole rebuild was driven by Kiro — spec, plan, build, review —
with an AI command layer that turns plain language into download jobs.

**Which Kiro surfaces did you use (IDE, CLI, Web, Crew)? How did they differ?**
Kiro CLI (3.8, v3 engine) end to end, driven headless in a terminal inside the
project directory. The CLI's auto-approving agent mode made long unattended
build-and-fix cycles practical, and its session transcripts, committed alongside
the code, gave an auditable trail of every decision. Crew wasn't used — the
project needed one deep, spec-anchored workflow, not a distributed agent team.

**Spec-driven development: how did you structure the spec, and how did it compare
to vibe coding?**
`.kiro/specs/001-persepolis-core/` holds a spec (why, goals, non-goals,
architecture rules, milestones with acceptance criteria) and a `tasks.md` with 18
ordered, checkboxed tasks. The architecture rules are the heart: "the engine
stays aria2 — configure it, never reimplement it", "never buffer download
progress in app memory", "surface engine errors in the UI". Those three rules are
also the fixes for the original project's top three open bugs. Compared to vibe
coding: the spec made the work delegable and reviewable. Kiro implemented
milestones M1–M2 directly from the spec; for M3–M4 Kiro planned, a second pair of
hands implemented against its checklist, and Kiro reviewed the result — and its
review caught two real bugs (a removed download that the scheduler would
auto-resume, and a schedule input that couldn't accept "22:00"), which it then
fixed. Every commit references the spec it implements, so the trail is checkable
in public: https://github.com/adophilus/persepolis-resurrection

**Steering docs: how did you use them, what made the biggest difference?**
Three steering files (product, tech, structure) in `.kiro/steering/`. The biggest
difference came from one tech-steering rule: "no download logic outside the RPC
layer — if a fix tempts you to reimplement aria2 behavior, configure aria2
instead." Every time a fix drifted toward reimplementing engine behavior, the
steering file pulled it back to configuration. That's why the resurrected app
inherits the engine's reliability instead of fighting it.

**Agent hooks: what workflows did you automate?**
One hook, defined in `.kiro/hooks/rust-checks.kiro.hooks.json`: after any edit to
`src/**/*.rs`, run `just check` (cargo fmt + cargo clippy with -D warnings) and
fix problems in the edited files before finishing. It kept every milestone
commit warning-clean, and it caught a formatting regression that survived an
otherwise-complete session.

**MCP: how did extending Kiro's capabilities help?**
We deliberately kept this build native: the upstream issue backlog was triaged
with the GitHub CLI and mirrored into `docs/upstream-issues.md`, and Kiro's own
tools (file edits, shell, web fetch for docs) covered the rest. The extension
point that mattered was the AI command bar inside the product itself — the app
shells out to `kiro-cli chat --no-interactive` to turn plain language into aria2
options, so Kiro is a runtime dependency of the product, not just of the
development.

**Demo video:** (paste YouTube URL)

**Social Blitz post URL:** (paste post URL)

**Bonus Blog post URL:** (paste dev.to URL)

---

GitHub repo: https://github.com/adophilus/persepolis-resurrection
