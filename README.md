# Persepolis Resurrection

Rebuild of the Persepolis Download Manager (dormant since Aug 2025) for
[Kiroween 2026](https://kiroween.devpost.com), Resurrection category.

Keeps the proven aria2 + yt-dlp engine, replaces the decayed Qt interface with a
GPU-rendered Rust app. Built with Kiro (CLI): specs in `.kiro/specs/`, project
conventions in `.kiro/steering/`, automation in `.kiro/hooks/`.

## Development

```sh
nix develop
just build   # cargo build
just check   # fmt + clippy
just run
```

Upstream: https://github.com/persepolisdm/persepolis (GPL-3.0)
