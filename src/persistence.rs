use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tracing::{debug, error, info, warn};

use crate::rpc::types::ScheduleWindow;

/// A download record persisted to disk.  Stores the original URL and aria2 GID
/// so we can re-add the download on restart if it's incomplete.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedJob {
    pub url: String,
    pub gid: Option<String>,
    pub status: String, // "active", "paused", "complete", "removed"
}

/// List of all downloads, persisted as JSON.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DownloadRegistry {
    pub jobs: Vec<PersistedJob>,
    /// Global download window, persisted so it survives restarts (M3).
    #[serde(default)]
    pub schedule: Option<ScheduleWindow>,
}

impl DownloadRegistry {
    /// Load the registry from the standard location.
    pub fn load() -> Self {
        let path = Self::registry_path();
        match std::fs::read_to_string(&path) {
            Ok(json) => match serde_json::from_str::<DownloadRegistry>(&json) {
                Ok(registry) => {
                    info!(
                        "Loaded {} persisted jobs from {:?}",
                        registry.jobs.len(),
                        path
                    );
                    registry
                }
                Err(e) => {
                    warn!("Failed to parse registry at {:?}: {e}", path);
                    Self::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                debug!("No existing registry at {:?}", path);
                Self::default()
            }
            Err(e) => {
                error!("Failed to read registry at {:?}: {e}", path);
                Self::default()
            }
        }
    }

    /// Save the registry to disk.
    pub fn save(&self) {
        let path = Self::registry_path();
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = std::fs::write(&path, json) {
                    error!("Failed to write registry to {:?}: {e}", path);
                } else {
                    debug!("Saved {} jobs to registry at {:?}", self.jobs.len(), path);
                }
            }
            Err(e) => error!("Failed to serialize registry: {e}"),
        }
    }

    /// Add or update a job in the registry.
    pub fn upsert(&mut self, url: String, gid: Option<String>, status: String) {
        // Try to find by GID if we have one, or by URL.
        let existing = if let Some(ref g) = gid {
            self.jobs.iter_mut().find(|j| j.gid.as_ref() == Some(g))
        } else {
            self.jobs.iter_mut().find(|j| j.url == url)
        };

        if let Some(job) = existing {
            job.gid = gid.or(job.gid.clone());
            job.status = status;
        } else {
            self.jobs.push(PersistedJob { url, gid, status });
        }
    }

    /// Remove a job record by GID (used when the user removes a download).
    pub fn remove_by_gid(&mut self, gid: &str) {
        self.jobs.retain(|j| j.gid.as_deref() != Some(gid));
    }

    /// Standard location for the registry file.
    fn registry_path() -> PathBuf {
        dirs_next::data_local_dir()
            .unwrap_or_else(|| {
                dirs_next::home_dir()
                    .unwrap_or_else(|| PathBuf::from("/tmp"))
                    .join(".local/share")
            })
            .join("persepolis-resurrection")
            .join("downloads.json")
    }
}
