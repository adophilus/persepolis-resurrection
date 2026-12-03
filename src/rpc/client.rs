use std::{collections::HashMap, sync::Arc, time::Duration};

use futures::{SinkExt, StreamExt};
use parking_lot::{Mutex, RwLock};
use serde_json::json;
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{debug, error, info, warn};

use crate::{
    persistence::DownloadRegistry,
    rpc::types::{Aria2StatusResult, JobGid, JsonRpcRequest, JsonRpcResponse, ProgressSnapshot},
};

/// Commands the UI sends to the background worker.
#[derive(Debug)]
pub enum Aria2Command {
    AddUri { url: String },
    Pause { gid: JobGid },
    Resume { gid: JobGid },
    Remove { gid: JobGid },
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
    #[allow(dead_code)]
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
        let snapshots: Arc<RwLock<HashMap<JobGid, ProgressSnapshot>>> =
            Arc::new(RwLock::new(HashMap::new()));
        let snapshots_bg = Arc::clone(&snapshots);
        let registry_bg = Arc::clone(&registry);

        // Background task: drives the WebSocket and polls aria2 every second.
        tokio::spawn(async move {
            let mut poll_interval = tokio::time::interval(Duration::from_millis(1000));

            loop {
                tokio::select! {
                    // Handle commands from the UI.
                    Some(cmd) = cmd_rx.recv() => {
                        match cmd {
                            Aria2Command::AddUri { url } => {
                                // Record the URL immediately so it appears in the
                                // registry even before aria2 acknowledges the GID.
                                {
                                    let mut reg = registry_bg.lock();
                                    reg.upsert(url.clone(), None, "waiting".into());
                                    reg.save();
                                }
                                let req = JsonRpcRequest::new(
                                    "aria2.addUri",
                                    json!([[url], {"auto-file-renaming": "false"}]),
                                );
                                let msg = serde_json::to_string(&req).unwrap();
                                debug!("→ aria2.addUri {url}");
                                if let Err(e) = ws_tx.send(Message::Text(msg.into())).await {
                                    error!("WS send error: {e}");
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
                                let req = JsonRpcRequest::new("aria2.remove", json!([gid]));
                                let msg = serde_json::to_string(&req).unwrap();
                                debug!("→ aria2.remove {gid}");
                                if let Err(e) = ws_tx.send(Message::Text(msg.into())).await {
                                    error!("WS send error: {e}");
                                }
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
    pub fn add_uri(&self, url: String) {
        if self.tx.try_send(Aria2Command::AddUri { url }).is_err() {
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
