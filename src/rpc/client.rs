use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use futures::{SinkExt, StreamExt};
use parking_lot::{Mutex, RwLock};
use serde_json::json;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, error, info, warn};

use crate::{
    persistence::DownloadRegistry,
    rpc::types::{
        Aria2StatusResult, JobGid, JobState, JsonRpcRequest, JsonRpcResponse, ProgressSnapshot,
        ScheduleWindow,
    },
    rpc::ytdlp,
};

/// Commands the UI sends to the background worker.
#[derive(Debug)]
pub enum Aria2Command {
    /// `options` is an aria2 addUri options object (possibly empty), built from
    /// AI-parsed download options when present (spec 001 M4-5).
    AddUri {
        url: String,
        options: serde_json::Value,
    },
    Pause {
        gid: JobGid,
    },
    Resume {
        gid: JobGid,
    },
    Remove {
        gid: JobGid,
    },
    SetSchedule {
        sched: Option<ScheduleWindow>,
    },
}

/// A poll-driven client that keeps a snapshot table in shared memory so the UI
/// can read it without blocking on async.  Progress is never accumulated in a
/// buffer – each poll overwrites the previous snapshot (spec 001 / issue #1130).
#[derive(Clone)]
pub struct Aria2Client {
    tx: mpsc::Sender<Aria2Command>,
    /// Latest known snapshot for each GID.  UI reads this directly.
    pub snapshots: Arc<RwLock<HashMap<JobGid, ProgressSnapshot>>>,
    /// Shared download registry for persistence.
    registry: Arc<Mutex<DownloadRegistry>>,
}

impl Aria2Client {
    /// Connects to `ws://127.0.0.1:{port}/jsonrpc` and starts the background
    /// poll loop.  Returns immediately; the background task runs for the
    /// lifetime of the application.
    pub async fn connect(
        port: u16,
        registry: Arc<Mutex<DownloadRegistry>>,
    ) -> anyhow::Result<Self> {
        let url = format!("ws://127.0.0.1:{port}/jsonrpc");
        info!("Connecting to aria2 RPC at {url}");

        let (ws_stream, _) = connect_async(&url).await?;
        let (mut ws_tx, mut ws_rx) = ws_stream.split();

        let (cmd_tx, mut cmd_rx) = mpsc::channel::<Aria2Command>(64);
        let cmd_tx_bg = cmd_tx.clone();
        let snapshots: Arc<RwLock<HashMap<JobGid, ProgressSnapshot>>> =
            Arc::new(RwLock::new(HashMap::new()));
        let snapshots_bg = Arc::clone(&snapshots);
        let registry_bg = Arc::clone(&registry);

        // Background task: drives the WebSocket and polls aria2 every second.
        tokio::spawn(async move {
            let mut poll_interval = tokio::time::interval(Duration::from_millis(1000));
            let mut schedule_interval = tokio::time::interval(Duration::from_secs(5));
            // Jobs we paused because of the schedule window – the only ones we
            // may auto-resume, so user-paused jobs stay paused (spec 001 M3).
            let mut auto_paused: HashSet<JobGid> = HashSet::new();

            loop {
                tokio::select! {
                    // Handle commands from the UI.
                    Some(cmd) = cmd_rx.recv() => {
                        match cmd {
                            Aria2Command::AddUri { url, options } => {
                                // Video page URLs need yt-dlp resolution first
                                // (spec 001 M3): resolve in the background, then
                                // re-enter this arm with the direct media URL.
                                if ytdlp::is_video_url(&url) {
                                    info!("Video URL – resolving with yt-dlp: {url}");
                                    let tx = cmd_tx_bg.clone();
                                    let registry_res = Arc::clone(&registry_bg);
                                    tokio::spawn(async move {
                                        let resolved = match ytdlp::resolve_direct_urls(&url).await {
                                            Ok(uris) if !uris.is_empty() => uris[0].clone(),
                                            Ok(_) => {
                                                warn!("yt-dlp returned no URLs; using page URL");
                                                url.clone()
                                            }
                                            Err(e) => {
                                                warn!("yt-dlp failed ({e}); using page URL");
                                                url.clone()
                                            }
                                        };
                                        {
                                            let mut reg = registry_res.lock();
                                            reg.upsert(resolved.clone(), None, "waiting".into());
                                            reg.save();
                                        }
                                        if tx.send(Aria2Command::AddUri { url: resolved, options: serde_json::json!({}) }).await.is_err() {
                                            error!("Command channel closed during yt-dlp resolution");
                                        }
                                    });
                                } else {
                                    // Record the URL immediately so it appears in the
                                    // registry even before aria2 acknowledges the GID.
                                    {
                                        let mut reg = registry_bg.lock();
                                        reg.upsert(url.clone(), None, "waiting".into());
                                        reg.save();
                                    }
                                    // Base options per issue #1068, merged with any
                                    // AI-parsed options (split/dir/out).
                                    let mut params_obj = serde_json::Map::new();
                                    params_obj.insert(
                                        "auto-file-renaming".into(),
                                        "false".into(),
                                    );
                                    if let Some(extra) = options.as_object() {
                                        for (k, v) in extra {
                                            params_obj.insert(k.clone(), v.clone());
                                        }
                                    }
                                    let req = JsonRpcRequest::new(
                                        "aria2.addUri",
                                        json!([[url], params_obj]),
                                    );
                                    let msg = serde_json::to_string(&req).unwrap();
                                    debug!("→ aria2.addUri {url}");
                                    if let Err(e) = ws_tx.send(Message::Text(msg.into())).await {
                                        error!("WS send error: {e}");
                                    }
                                }
                            }
                            Aria2Command::Pause { gid } => {
                                let req = JsonRpcRequest::new("aria2.pause", json!([gid]));
                                let msg = serde_json::to_string(&req).unwrap();
                                debug!("→ aria2.pause {gid}");
                                if let Err(e) = ws_tx.send(Message::Text(msg.into())).await {
                                    error!("WS send error: {e}");
                                }
                            }
                            Aria2Command::Resume { gid } => {
                                let req = JsonRpcRequest::new("aria2.unpause", json!([gid]));
                                let msg = serde_json::to_string(&req).unwrap();
                                debug!("→ aria2.unpause {gid}");
                                if let Err(e) = ws_tx.send(Message::Text(msg.into())).await {
                                    error!("WS send error: {e}");
                                }
                            }
                            Aria2Command::Remove { gid } => {
                                // Drop the registry row too – no ghost entries on restart.
                                registry_bg.lock().remove_by_gid(&gid);
                                // Also forget this GID from auto_paused so the schedule tick
                                // won't try to unpause a deleted job (review finding #1).
                                auto_paused.remove(&gid);
                                let req = JsonRpcRequest::new("aria2.remove", json!([gid]));
                                let msg = serde_json::to_string(&req).unwrap();
                                debug!("→ aria2.remove {gid}");
                                if let Err(e) = ws_tx.send(Message::Text(msg.into())).await {
                                    error!("WS send error: {e}");
                                }
                            }
                            Aria2Command::SetSchedule { sched } => {
                                let mut reg = registry_bg.lock();
                                let label = sched
                                    .as_ref()
                                    .map(|s| s.label())
                                    .unwrap_or_else(|| "off".into());
                                info!("Schedule set: {label}");
                                reg.schedule = sched;
                                reg.save();
                            }
                        }
                    }

                    // Poll progress: request tellActive + tellWaiting + tellStopped each tick.
                    _ = poll_interval.tick() => {
                        let fields = json!(["gid","status","totalLength","completedLength",
                                           "downloadSpeed","connections","files","errorMessage"]);
                        let req_active = JsonRpcRequest::new(
                            "aria2.tellActive",
                            json!([fields]),
                        );
                        let req_waiting = JsonRpcRequest::new(
                            "aria2.tellWaiting",
                            json!([0, 100, fields]),
                        );
                        let req_stopped = JsonRpcRequest::new(
                            "aria2.tellStopped",
                            json!([0, 100, fields]),
                        );
                        for req in [req_active, req_waiting, req_stopped] {
                            let msg = serde_json::to_string(&req).unwrap();
                            if let Err(e) = ws_tx.send(Message::Text(msg.into())).await {
                                error!("WS poll send error: {e}");
                                break;
                            }
                        }
                    }

                    // Schedule enforcement: pause active jobs outside the window,
                    // resume only jobs we auto-paused (never user-paused ones).
                    _ = schedule_interval.tick() => {
                        let sched = registry_bg.lock().schedule.clone();
                        match sched.filter(|s| s.enabled) {
                            Some(s) if s.contains_now() => {
                                for gid in auto_paused.drain() {
                                    debug!("schedule: resuming {gid} (window open)");
                                    let req = JsonRpcRequest::new("aria2.unpause", json!([gid]));
                                    let msg = serde_json::to_string(&req).unwrap();
                                    let _ = ws_tx.send(Message::Text(msg.into())).await;
                                }
                            }
                            Some(s) => {
                                let active: Vec<JobGid> = snapshots_bg
                                    .read()
                                    .values()
                                    .filter(|snap| snap.status == JobState::Active)
                                    .map(|snap| snap.gid.clone())
                                    .collect();
                                for gid in active {
                                    if auto_paused.insert(gid.clone()) {
                                        debug!("schedule: pausing {gid} (outside {}–{})", s.start, s.end);
                                        let req = JsonRpcRequest::new("aria2.pause", json!([gid]));
                                        let msg = serde_json::to_string(&req).unwrap();
                                        let _ = ws_tx.send(Message::Text(msg.into())).await;
                                    }
                                }
                            }
                            None => auto_paused.clear(),
                        }
                    }

                    // Handle incoming messages from aria2.
                    Some(msg_result) = ws_rx.next() => {
                        match msg_result {
                            Ok(Message::Text(text)) => {
                                match serde_json::from_str::<JsonRpcResponse>(&text) {
                                    Ok(resp) => {
                                        if let Some(result) = resp.result {
                                            Self::ingest_result(result, &snapshots_bg, &registry_bg);
                                        } else if let Some(err) = resp.error {
                                            warn!("aria2 RPC error: {err}");
                                        }
                                    }
                                    Err(e) => {
                                        // aria2 also sends event notifications (no "id")
                                        debug!("Non-response message ({e}): {text:.200}");
                                    }
                                }
                            }
                            Ok(Message::Ping(d)) => {
                                let _ = ws_tx.send(Message::Pong(d)).await;
                            }
                            Ok(Message::Close(_)) => {
                                warn!("aria2 closed WebSocket");
                                break;
                            }
                            Err(e) => {
                                error!("WS recv error: {e}");
                                break;
                            }
                            _ => {}
                        }
                    }

                    else => break,
                }
            }
            warn!("aria2 background loop exited");
        });

        Ok(Self {
            tx: cmd_tx,
            snapshots,
            registry,
        })
    }

    /// Non-blocking command dispatch – logs if the channel is full.
    pub fn add_uri(&self, url: String, options: serde_json::Value) {
        if self
            .tx
            .try_send(Aria2Command::AddUri { url, options })
            .is_err()
        {
            error!("Command channel full – add_uri dropped");
        }
    }

    pub fn pause(&self, gid: JobGid) {
        if self.tx.try_send(Aria2Command::Pause { gid }).is_err() {
            error!("Command channel full – pause dropped");
        }
    }

    pub fn resume(&self, gid: JobGid) {
        if self.tx.try_send(Aria2Command::Resume { gid }).is_err() {
            error!("Command channel full – resume dropped");
        }
    }

    pub fn remove(&self, gid: JobGid) {
        if self.tx.try_send(Aria2Command::Remove { gid }).is_err() {
            error!("Command channel full – remove dropped");
        }
    }

    /// Snapshot list for the UI.  Cloning the values is cheap; the map is
    /// replaced atomically on each poll, never grown unboundedly.
    pub fn current_snapshots(&self) -> Vec<ProgressSnapshot> {
        self.snapshots.read().values().cloned().collect()
    }

    /// Current persisted schedule, if any.
    pub fn schedule(&self) -> Option<ScheduleWindow> {
        self.registry.lock().schedule.clone()
    }

    /// Replace the schedule (None clears it).  Persisted by the background task.
    pub fn set_schedule(&self, sched: Option<ScheduleWindow>) {
        if self
            .tx
            .try_send(Aria2Command::SetSchedule { sched })
            .is_err()
        {
            error!("Command channel full – set_schedule dropped");
        }
    }

    // ── private ──────────────────────────────────────────────────────────────

    /// Ingest a JSON-RPC result, which may be an array (tellActive/tellWaiting/
    /// tellStopped) or a single string (addUri returning a GID).
    fn ingest_result(
        result: serde_json::Value,
        snapshots: &Arc<RwLock<HashMap<JobGid, ProgressSnapshot>>>,
        registry: &Arc<Mutex<DownloadRegistry>>,
    ) {
        match result {
            serde_json::Value::Array(arr) => {
                let mut reg_dirty = false;
                {
                    let mut reg = registry.lock();
                    for item in arr {
                        match serde_json::from_value::<Aria2StatusResult>(item) {
                            Ok(status) => {
                                // Update registry with GID and current status so
                                // it survives restarts.
                                let url = status
                                    .files
                                    .first()
                                    .and_then(|f| f.uris.first())
                                    .map(|u| u.uri.clone())
                                    .unwrap_or_default();
                                if !url.is_empty() {
                                    reg.upsert(
                                        url,
                                        Some(status.gid.clone()),
                                        status.status.clone(),
                                    );
                                    reg_dirty = true;
                                }
                                let snap = status.into_snapshot();
                                snapshots.write().insert(snap.gid.clone(), snap);
                            }
                            Err(e) => debug!("Could not parse status item: {e}"),
                        }
                    }
                }
                if reg_dirty {
                    registry.lock().save();
                }
            }
            serde_json::Value::String(gid) => {
                info!("aria2 accepted job, GID = {gid}");
            }
            other => debug!("Unhandled RPC result: {other:.200}"),
        }
    }
}
