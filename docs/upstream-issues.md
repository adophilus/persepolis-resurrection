# Upstream issues this project resolves

Reference: https://github.com/persepolisdm/persepolis (fork: adophilus/persepolis).
These are the top unanswered crashers in the dead UI. Each maps to an architectural
property of the rewrite, not a patch.

## #1068 — files download as `file_1.zip` instead of overwriting/updating

- Upstream behavior: Persepolis reuses aria2 defaults (`--auto-file-renaming=true`),
  so a re-download collides with an existing file and aria2 silently renames it.
- Our fix: spawn aria2 with `--auto-file-renaming=false`; on collision the UI asks
  overwrite vs rename explicitly. Single source of truth for naming, in `src/rpc`.
- Status: spec 001 architecture; verify with a repeat-download test in M2.

## #1130 — 4.5GB RSS OOM on a single 8.4GB download (leak in Persepolis, not aria2)

- Upstream root cause: the Python layer buffers progress/segment data in-process
  for the app's own download path (report is against the built-in downloader, not
  aria2-spawned jobs). RAM-scale growth on a long slow download = accumulation, not
  allocation spike.
- Our fix: the app never owns download data. aria2c is the process doing the work;
  our RPC client polls `tellStatus` snapshots (fixed-size structs) and drops them
  after render. Memory is O(1) in download size by construction.
- Status: architectural guarantee; add an RSS assertion to the demo script.

## #1131 — every download errors (Winget + Scoop builds)

- Upstream root cause: bundled aria2/yt-dlp binaries drift — yt-dlp breaks
  continuously against YouTube changes, and stale bundled versions fail on launch.
  The UI ships dead engines and every job errors.
- Our fix: pinned engine versions in `bin/` with a documented refresh path; job
  errors surface the engine's stderr line in the UI instead of a bare failure, so
  drift is diagnosable in one glance.
- Status: M3 (bundle task in spec 001).
