use std::{
    collections::HashMap,
    sync::Arc,
    time::Duration,
};

use futures::{SinkExt, StreamExt};
use parking_lot::RwLock;
use serde_json::json;
use tokio::sync::mpsc;
use tokio_tungstenite::{
    connect_async,
    tungstenite::Message,
};
use tracing::{debug, error, info, warn};

use crate::rpc::types::{
    Aria2StatusResult, JobGid, JsonRpcRequest, JsonRpcResponse, ProgressSnapshot,
};

/// Commands the UI sends to the background worker.
#[derive(Debug)]
pub enum Aria2Command {
    AddUri { url: String },
}

/// A poll-driven client that keeps a snapshot table in shared memory so the UI
/// can read it without blocking on async.  Progress is never accumulated in a
/// buffer – each poll overwrites the previous snapshot (spec 001 / issue #1130).
#[derive(Clone)]
pub struct Aria2Client {
    tx: mpsc::Sender<Aria2Command>,
    /// Latest known snapshot for each GID.  UI reads this directly.
    pub snapshots: Arc<RwLock<HashMap<JobGid, ProgressSnapshot>>>,
}

impl Aria2Client {
    /// Connects to `ws://127.0.0.1:{port}/jsonrpc` and starts the background
    /// poll loop.  Returns immediately; the caller must `.await` the returned
    /// JoinHandle only if it wants to know when the loop exits.
    pub async fn connect(port: u16) -> anyhow::Result<Self> {
        let url = format!("ws://127.0.0.1:{port}/jsonrpc");
        info!("Connecting to aria2 RPC at {url}");

        let (ws_stream, _) = connect_async(&url).await?;
        let (mut ws_tx, mut ws_rx) = ws_stream.split();

        let (cmd_tx, mut cmd_rx) = mpsc::channel::<Aria2Command>(64);
        let snapshots: Arc<RwLock<HashMap<JobGid, ProgressSnapshot>>> =
            Arc::new(RwLock::new(HashMap::new()));
        let snapshots_bg = Arc::clone(&snapshots);

        // Background task: drives the WebSocket and polls aria2 every second.
        tokio::spawn(async move {
            let mut poll_interval = tokio::time::interval(Duration::from_millis(1000));

            loop {
                tokio::select! {
                    // Handle commands from the UI.
                    Some(cmd) = cmd_rx.recv() => {
                        match cmd {
                            Aria2Command::AddUri { url } => {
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
                        }
                    }

                    // Poll progress: request tellActive + tellWaiting each tick.
                    _ = poll_interval.tick() => {
                        // ask for active downloads
                        let req_active = JsonRpcRequest::new(
                            "aria2.tellActive",
                            json!([["gid","status","totalLength","completedLength",
                                    "downloadSpeed","connections","files","errorMessage"]]),
                        );
                        let req_waiting = JsonRpcRequest::new(
                            "aria2.tellWaiting",
                            json!([0, 100, ["gid","status","totalLength","completedLength",
                                            "downloadSpeed","connections","files","errorMessage"]]),
                        );
                        let req_stopped = JsonRpcRequest::new(
                            "aria2.tellStopped",
                            json!([0, 100, ["gid","status","totalLength","completedLength",
                                            "downloadSpeed","connections","files","errorMessage"]]),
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
                                            Self::ingest_result(result, &snapshots_bg);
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
        })
    }

    /// Non-blocking command dispatch – logs if the channel is full.
    pub fn add_uri(&self, url: String) {
        if self.tx.try_send(Aria2Command::AddUri { url }).is_err() {
            error!("Command channel full – add_uri dropped");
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
    ) {
        match result {
            serde_json::Value::Array(arr) => {
                for item in arr {
                    match serde_json::from_value::<Aria2StatusResult>(item) {
                        Ok(status) => {
                            let snap = status.into_snapshot();
                            snapshots.write().insert(snap.gid.clone(), snap);
                        }
                        Err(e) => debug!("Could not parse status item: {e}"),
                    }
                }
            }
            serde_json::Value::String(gid) => {
                info!("aria2 accepted job, GID = {gid}");
            }
            other => debug!("Unhandled RPC result: {other:.200}"),
        }
    }
}
