use chrono::NaiveTime;
use serde::{Deserialize, Serialize};

/// aria2 global identifier for a download job (a hex string like "2089b05ebe9222b0").
pub type JobGid = String;

/// A daily download window (Persepolis's signature scheduling feature).
/// Times are "HH:MM" 24h local.  A window whose start is later than its end
/// wraps midnight (e.g. 22:00–06:00).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ScheduleWindow {
    pub enabled: bool,
    pub start: String,
    pub end: String,
}

impl ScheduleWindow {
    /// Parse an "HH:MM" string.  Returns None for anything else.
    pub fn parse_hhmm(s: &str) -> Option<NaiveTime> {
        NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
    }

    /// Whether the current local time falls inside the window.
    /// Malformed times mean the window never applies.
    pub fn contains_now(&self) -> bool {
        let (Some(start), Some(end)) = (Self::parse_hhmm(&self.start), Self::parse_hhmm(&self.end))
        else {
            return false;
        };
        let now = chrono::Local::now().naive_local().time();
        if start <= end {
            now >= start && now < end
        } else {
            // Overnight window: 22:00–06:00 contains 23:00 and 03:00.
            now >= start || now < end
        }
    }

    pub fn label(&self) -> String {
        format!(
            "{}–{}{}",
            self.start,
            self.end,
            if self.enabled { "" } else { " (disabled)" }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hhmm() {
        assert!(ScheduleWindow::parse_hhmm("22:00").is_some());
        // chrono's %H is lenient about zero-padding – fine for typed input.
        assert!(ScheduleWindow::parse_hhmm("0:30").is_some());
        assert!(ScheduleWindow::parse_hhmm("25:00").is_none());
        assert!(ScheduleWindow::parse_hhmm("nope").is_none());
    }

    #[test]
    fn window_around_now_applies() {
        let now = chrono::Local::now().naive_local().time();
        let before = (now - chrono::Duration::minutes(1))
            .format("%H:%M")
            .to_string();
        let after = (now + chrono::Duration::minutes(1))
            .format("%H:%M")
            .to_string();
        let w = ScheduleWindow {
            enabled: true,
            start: before,
            end: after,
        };
        assert!(w.contains_now());

        // Malformed window never applies.
        let bad = ScheduleWindow {
            enabled: true,
            start: "nope".into(),
            end: "06:00".into(),
        };
        assert!(!bad.contains_now());
    }
}

/// Point-in-time snapshot of one download's state, polled from aria2.
/// Never stored cumulatively – the UI always gets the latest snapshot only,
/// preventing the OOM class described in Persepolis issue #1130.
#[derive(Debug, Clone)]
pub struct ProgressSnapshot {
    pub gid: JobGid,
    pub status: JobState,
    pub filename: String,
    pub total_bytes: u64,
    pub completed_bytes: u64,
    pub download_speed: u64, // bytes/sec
    pub connections: u32,
    /// aria2's errorMessage for failed jobs, surfaced in the UI
    /// (spec 001 / upstream issue #1131: never fail silently).
    pub error_message: Option<String>,
}

impl ProgressSnapshot {
    /// Progress as a fraction 0.0–1.0, or 0 if total is unknown.
    pub fn fraction(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            self.completed_bytes as f32 / self.total_bytes as f32
        }
    }

    /// Human-readable speed string, e.g. "1.4 MB/s".
    pub fn speed_str(&self) -> String {
        format_bytes_per_sec(self.download_speed)
    }

    /// Estimated seconds remaining, None if speed is 0 or size unknown.
    pub fn eta_secs(&self) -> Option<u64> {
        if self.download_speed == 0 || self.total_bytes == 0 {
            return None;
        }
        let remaining = self.total_bytes.saturating_sub(self.completed_bytes);
        Some(remaining / self.download_speed)
    }

    /// ETA as text ("2h 05m", "3m 07s", "42s"), or "—" when unknown.
    pub fn eta_str(&self) -> String {
        match self.eta_secs() {
            None => "—".to_string(),
            Some(s) if s >= 3600 => format!("{}h {:02}m", s / 3600, (s % 3600) / 60),
            Some(s) if s >= 60 => format!("{}m {:02}s", s / 60, s % 60),
            Some(s) => format!("{s}s"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Active,
    Waiting,
    Paused,
    Error,
    Complete,
    Removed,
}

impl JobState {
    pub fn from_str(s: &str) -> Self {
        match s {
            "active" => Self::Active,
            "waiting" => Self::Waiting,
            "paused" => Self::Paused,
            "error" => Self::Error,
            "complete" => Self::Complete,
            "removed" => Self::Removed,
            _ => Self::Waiting,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Active => "Downloading",
            Self::Waiting => "Queued",
            Self::Paused => "Paused",
            Self::Error => "Error",
            Self::Complete => "Complete",
            Self::Removed => "Removed",
        }
    }
}

// Re-export kept for API symmetry with client.rs (importers can alias either name).
#[allow(dead_code)]
pub type JobStatus = ProgressSnapshot;

// ── JSON-RPC wire types ──────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct JsonRpcRequest<P: Serialize> {
    pub jsonrpc: &'static str,
    pub id: String,
    pub method: String,
    pub params: P,
}

impl<P: Serialize> JsonRpcRequest<P> {
    pub fn new(method: impl Into<String>, params: P) -> Self {
        Self {
            jsonrpc: "2.0",
            id: uuid::Uuid::new_v4().to_string(),
            method: method.into(),
            params,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct JsonRpcResponse {
    /// Present on responses, absent on aria2 event notifications – unused for now.
    #[allow(dead_code)]
    pub id: Option<String>,
    pub result: Option<serde_json::Value>,
    pub error: Option<serde_json::Value>,
}

/// aria2.tellStatus response (partial – only fields we need)
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Aria2StatusResult {
    pub gid: String,
    pub status: String,
    pub total_length: String,
    pub completed_length: String,
    pub download_speed: String,
    pub connections: String,
    pub files: Vec<Aria2FileInfo>,
    pub error_message: Option<String>,
}

impl Aria2StatusResult {
    pub fn into_snapshot(self) -> ProgressSnapshot {
        let filename = self
            .files
            .first()
            .and_then(|f| {
                if f.path.is_empty() {
                    f.uris.first().map(|u| u.uri.clone())
                } else {
                    Some(f.path.clone())
                }
            })
            .unwrap_or_default();

        ProgressSnapshot {
            gid: self.gid,
            status: JobState::from_str(&self.status),
            filename,
            total_bytes: self.total_length.parse().unwrap_or(0),
            completed_bytes: self.completed_length.parse().unwrap_or(0),
            download_speed: self.download_speed.parse().unwrap_or(0),
            connections: self.connections.parse().unwrap_or(0),
            error_message: self.error_message.filter(|m| !m.is_empty()),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Aria2FileInfo {
    pub path: String,
    pub uris: Vec<Aria2UriInfo>,
}

#[derive(Debug, Deserialize)]
pub struct Aria2UriInfo {
    pub uri: String,
}

// ── Helpers ──────────────────────────────────────────────────────────────────

fn format_bytes_per_sec(bps: u64) -> String {
    const K: u64 = 1024;
    const M: u64 = K * 1024;
    const G: u64 = M * 1024;
    if bps >= G {
        format!("{:.1} GB/s", bps as f64 / G as f64)
    } else if bps >= M {
        format!("{:.1} MB/s", bps as f64 / M as f64)
    } else if bps >= K {
        format!("{:.1} KB/s", bps as f64 / K as f64)
    } else {
        format!("{} B/s", bps)
    }
}

#[cfg(test)]
mod eta_tests {
    use super::*;

    fn snap(total: u64, done: u64, speed: u64) -> ProgressSnapshot {
        ProgressSnapshot {
            gid: "g".into(),
            status: JobState::Active,
            filename: String::new(),
            total_bytes: total,
            completed_bytes: done,
            download_speed: speed,
            connections: 1,
            error_message: None,
        }
    }

    #[test]
    fn eta_formats() {
        assert_eq!(snap(1000, 0, 0).eta_str(), "—");
        assert_eq!(snap(0, 0, 10).eta_str(), "—");
        assert_eq!(snap(420, 0, 10).eta_str(), "42s");
        assert_eq!(snap(1870, 0, 10).eta_str(), "3m 07s");
        assert_eq!(snap(75_000, 0, 10).eta_str(), "2h 05m");
    }
}
