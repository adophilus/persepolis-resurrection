# Technology

- **UI:** Rust, stable toolchain (pinned in `rust-toolchain.toml`), GUI via **gpui**
  (Zed's framework). All UI code is a thin client: render state, send commands.
- **Engine:** `aria2c` spawned with `--enable-rpc`; the app talks JSON-RPC over its
  websocket. **Never buffer download progress in app memory** — stream/poll and drop
  (Persepolis issue #1130 was a multi-GB OOM caused by buffering).
- **Video:** `yt-dlp` resolves URLs to direct media URLs/playlist entries; results are
  handed to aria2 as normal jobs.
- **Dev environment:** Nix flake (`nix develop`). Linux is the demo target; Windows/macOS
  packaging is roadmap, not scope.
- **Commands:** `just build`, `just check` (fmt + clippy), `just run`.

## Hard rules

- No download logic outside the RPC layer. If a fix tempts you to reimplement aria2
  behavior in Rust, configure aria2 instead.
- Pin engine binaries; never assume system versions (Persepolis issue #1131 was
  dependency drift).
- `--auto-file-renaming=false`; overwrite asks the user (issue #1068).
