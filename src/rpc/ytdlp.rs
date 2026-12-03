use std::process::Stdio;

use anyhow::{bail, Context};
use tracing::info;
use url::Url;

/// Hosts whose page URLs point at videos, not files.  aria2 can't fetch these
/// directly – they need yt-dlp to resolve a media stream first (spec 001 M3,
/// Persepolis issue #1131 class: engine drift made video downloads fail
/// silently; we surface the failure instead).
const VIDEO_HOSTS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "vimeo.com",
    "dailymotion.com",
    "twitch.tv",
];

/// Whether this URL is a video page that needs yt-dlp resolution.
pub fn is_video_url(url: &str) -> bool {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_lowercase()))
        .map(|host| {
            VIDEO_HOSTS
                .iter()
                .any(|v| host == *v || host.ends_with(&format!(".{v}")))
        })
        .unwrap_or(false)
}

/// Resolve a video page URL to a direct media stream URL via yt-dlp.
/// `-f b` prefers the best single progressive file (audio + video muxed),
/// so aria2 downloads one complete file without DASH-merging.
pub async fn resolve_direct_urls(page_url: &str) -> anyhow::Result<Vec<String>> {
    let out = tokio::process::Command::new("yt-dlp")
        .args(["--no-playlist", "-f", "b", "-g", page_url])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .context("spawning yt-dlp")?;

    if !out.status.success() {
        // The last stderr line carries the actual yt-dlp error.
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().last().unwrap_or("yt-dlp failed");
        bail!("{last}");
    }

    let urls: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    info!("yt-dlp resolved {} URI(s)", urls.len());
    Ok(urls)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_video_hosts() {
        for url in [
            "https://www.youtube.com/watch?v=x",
            "https://youtu.be/x",
            "https://m.youtube.com/watch?v=x",
            "https://vimeo.com/12345",
        ] {
            assert!(is_video_url(url), "should detect {url}");
        }
        for url in [
            "https://speed.hetzner.de/100MB.bin",
            "https://example.com/watch?v=x",
            "not a url",
        ] {
            assert!(!is_video_url(url), "should not detect {url}");
        }
    }
}
