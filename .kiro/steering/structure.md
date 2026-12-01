# Project structure

- `.kiro/specs/` — numbered specs; each spec dir is the source of truth for a feature
  slice. Implementation commits reference the spec number.
- `.kiro/steering/` — persistent context files (this directory).
- `.kiro/hooks/` — agent automation (format/lint on edit).
- `src/ui/` — gpui windows, panes, widgets. No RPC types leak in here.
- `src/rpc/` — aria2 JSON-RPC client, job model, events.
- `bin/` — pinned aria2/yt-dlp fetch + bundle logic.
- `flake.nix` / `justfile` — environment and task runner.
