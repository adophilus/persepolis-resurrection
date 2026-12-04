//! Kiro CLI bridge for the AI command bar (spec 001 M4).
//!
//! M4-1 probe results (confirmed on this machine, kiro-cli 3.8.0):
//! - The binary is `kiro-cli` (there is no bare `kiro` command).
//! - Non-interactive single-shot query:
//!     `kiro-cli chat --no-interactive --trust-workspace "<prompt>"`
//!   stdout carries the answer text; exit code 0 on success.
//! - `kiro ask` does not exist in this build.

use std::process::Stdio;
use std::time::Duration;

use anyhow::{anyhow, Context};
use tracing::{info, warn};

/// Invoke the Kiro CLI with `prompt` and return its text response.
/// Flags confirmed in M4-1. Times out after 30 seconds.
///
/// The prompt is wrapped so kiro replies in the `key: value` shape that
/// [`parse_options`] understands.
pub async fn ask_kiro(prompt: &str) -> anyhow::Result<String> {
    // The caller runs on gpui's executor (not tokio) — tokio's async process
    // spawn panics outside a tokio runtime, so the work is spawned onto a
    // dedicated runtime instead.
    static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    let rt = RT.get_or_init(|| tokio::runtime::Runtime::new().expect("tokio runtime"));
    rt.spawn(ask_kiro_inner(prompt.to_string()))
        .await
        .context("kiro worker crashed")?
}

async fn ask_kiro_inner(prompt: String) -> anyhow::Result<String> {
    let wrapped = format!(
        "You are translating a download request into options. Reply with ONLY \
         these lines that apply, no other text: connections: <number>, \
         folder: <path>, filename: <name>. Request: {prompt}"
    );
    let fut = tokio::process::Command::new("kiro-cli")
        .args(["chat", "--no-interactive", "--trust-workspace", &wrapped])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();

    let out = tokio::time::timeout(Duration::from_secs(30), fut)
        .await
        .map_err(|_| anyhow!("kiro timed out"))?
        .context("spawning kiro-cli")?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let last = err.lines().last().unwrap_or("kiro-cli failed");
        return Err(anyhow!("{last}"));
    }

    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        return Err(anyhow!("kiro returned an empty response"));
    }
    info!("kiro responded: {text:.120}");
    Ok(text)
}

/// Structured download options parsed out of a kiro-cli response.
#[derive(Debug, Default, Clone)]
pub struct AiDownloadOptions {
    /// From "connections: N" or "split: N".
    pub connections: Option<u8>,
    /// From "folder: <path>" or "dir: <path>". `~` expanded to home.
    pub folder: Option<String>,
    /// From "filename: <name>" or "out: <name>".
    pub filename: Option<String>,
}

impl AiDownloadOptions {
    pub fn is_empty(&self) -> bool {
        self.connections.is_none() && self.folder.is_none() && self.filename.is_none()
    }

    /// One-line human summary, e.g. "8 connections · ~/Videos · lecture.mp4".
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(n) = self.connections {
            parts.push(format!("{n} connections"));
        }
        if let Some(ref f) = self.folder {
            parts.push(f.clone());
        }
        if let Some(ref n) = self.filename {
            parts.push(n.clone());
        }
        parts.join(" · ")
    }

    /// aria2 addUri options object. Empty object when nothing was parsed.
    ///
    /// `connections` maps to BOTH `split` (total) and `max-connection-per-server`
    /// (per-host) – with a single mirror, `split` alone does nothing.
    pub fn to_aria2_options(&self) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        if let Some(n) = self.connections {
            let n = n.min(16); // aria2 hard cap for max-connection-per-server
            obj.insert("split".into(), n.into());
            obj.insert("max-connection-per-server".into(), n.into());
        }
        if let Some(ref f) = self.folder {
            obj.insert("dir".into(), f.clone().into());
        }
        if let Some(ref n) = self.filename {
            obj.insert("out".into(), n.clone().into());
        }
        serde_json::Value::Object(obj)
    }
}

/// Parse a kiro-cli response into structured download options.
/// Best-effort line scan: unrecognised text is ignored (spec 001 M4-3 –
/// substring search only, no regex crate).
pub fn parse_options(response: &str) -> AiDownloadOptions {
    let mut opts = AiDownloadOptions::default();

    for line in response.lines() {
        let lower = line.to_lowercase();
        // "key: value" or plain language like "use 8 connections" – any number
        // on a line mentioning connections/split counts.
        if lower.contains("connections") || lower.contains("split") {
            if let Some(n) = first_number(line) {
                opts.connections = Some(n.min(16));
                continue;
            }
        }
        if extract_value(&lower, &["folder", "dir"]).is_some() {
            let raw = extract_after_colon(line);
            if !raw.is_empty() {
                opts.folder = Some(expand_tilde(&raw));
                continue;
            }
        }
        if extract_value(&lower, &["filename", "out"]).is_some() {
            let raw = extract_after_colon(line);
            if !raw.is_empty() {
                opts.filename = Some(raw);
            }
        }
    }

    if !opts.is_empty() {
        warn!("parsed AI options: {:?}", opts);
    }
    opts
}

/// If `line` (lowercased) contains any label, return the substring after the
/// label's colon.  Returns None when no label matches.
fn extract_value<'a>(lower_line: &'a str, labels: &[&str]) -> Option<&'a str> {
    labels.iter().find_map(|label| {
        let pos = lower_line.find(*label)?;
        let after = &lower_line[pos + label.len()..];
        after.trim_start().strip_prefix(':').or_else(|| {
            // tolerate "=" as a separator too
            after.trim_start().strip_prefix('=')
        })
    })
}

fn extract_after_colon(original_line: &str) -> String {
    match original_line.split_once(':') {
        Some((_, v)) => v.trim().trim_matches(|c| c == '`' || c == '"').to_string(),
        None => String::new(),
    }
}

fn first_number(s: &str) -> Option<u8> {
    let start = s.char_indices().find(|(_, c)| c.is_ascii_digit())?.0;
    let digits: String = s[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

/// Expand a leading `~` to the user's home directory.
fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix('~') {
        if let Some(home) = dirs_next::home_dir() {
            return format!("{}{}", home.display(), rest);
        }
    }
    path.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_structured_kiro_reply() {
        let opts = parse_options("connections: 8\nfolder: ~/Videos\nfilename: lecture.mp4");
        assert_eq!(opts.connections, Some(8));
        assert!(opts.folder.as_deref().unwrap_or("").ends_with("Videos"));
        assert_eq!(opts.filename.as_deref(), Some("lecture.mp4"));
    }

    #[test]
    fn parses_plain_language_response() {
        // The bridge asks kiro for key: value lines, but tolerate prose anyway.
        let opts = parse_options("Sure! Use 8 connections.");
        assert_eq!(opts.connections, Some(8));
    }

    #[test]
    fn parses_key_value_lines() {
        let opts = parse_options("split: 4\ndir: /tmp/dl");
        assert_eq!(opts.connections, Some(4));
        assert_eq!(opts.folder.as_deref(), Some("/tmp/dl"));
    }

    #[test]
    fn gibberish_yields_empty_options() {
        let opts = parse_options("Sorry, I don't understand the weather today.");
        assert!(opts.is_empty());
        assert!(opts.to_aria2_options().as_object().unwrap().is_empty());
    }

    #[test]
    fn aria2_options_object_shape() {
        let opts = AiDownloadOptions {
            connections: Some(99), // capped at 16
            folder: Some("/tmp".into()),
            filename: Some("f.bin".into()),
        };
        let obj = opts.to_aria2_options();
        assert_eq!(obj["split"], 16);
        assert_eq!(obj["max-connection-per-server"], 16);
        assert_eq!(obj["dir"], "/tmp");
        assert_eq!(obj["out"], "f.bin");
    }
}
