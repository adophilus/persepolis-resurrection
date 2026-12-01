# Product

**Persepolis Resurrection** — a modern rebuild of the Persepolis Download Manager
(dormant since Aug 2025), built for the Kiroween 2026 hackathon, Resurrection category.

The product keeps what made Persepolis loved: multi-segment downloads that survive
bad connections, video grabbing, scheduled/queued downloads, all free and open.

We keep the proven engine (aria2 + yt-dlp) and replace the decayed Qt interface with
a fast GPU-rendered Rust app. The rebuild is driven by Kiro: this project's specs in
`.kiro/specs/`, conventions here in `.kiro/steering/`, automation in `.kiro/hooks/`.

## Who it's for

People on unreliable connections who queue large downloads and video playlists —
Persepolis's original community (its issue tracker shows they're still asking).
