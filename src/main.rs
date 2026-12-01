mod rpc;
mod ui;

use std::{
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use gpui::Application;
use rpc::Aria2Client;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;
use ui::main_window::open_main_window;

/// Port we tell aria2 to listen on.
const ARIA2_RPC_PORT: u16 = 6800;

fn main() {
    // Initialise logging. `RUST_LOG=debug` shows RPC chatter.
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    // Spawn aria2c synchronously so we can wait for it to boot before
    // starting the UI.  We store the child in a thread that waits on it,
    // ensuring no zombie process is left behind.
    let aria2_child = spawn_aria2(ARIA2_RPC_PORT);
    std::thread::spawn(move || {
        let mut child = aria2_child;
        // Block until aria2 exits (happens when the app exits).
        let _ = child.wait();
    });

    // aria2 needs a brief moment to open its WebSocket listener.
    std::thread::sleep(Duration::from_millis(300));

    // Build a dedicated tokio runtime on a background thread.  It owns the
    // WebSocket connection for the lifetime of the app.
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("persepolis-rpc")
            .build()
            .expect("failed to build tokio runtime"),
    );

    // Connect to aria2.
    let client = {
        let rt = Arc::clone(&rt);
        rt.block_on(async { retry_connect(ARIA2_RPC_PORT, 10, Duration::from_millis(300)).await })
    };

    // Keep the runtime alive for the duration of the process.
    let _rt_guard = Arc::clone(&rt);

    // Open the gpui application.  gpui uses its own (smol-based) async
    // executor for UI tasks; the tokio runtime lives beside it on separate
    // threads.
    Application::new().run(move |cx| {
        open_main_window(client, cx);
        cx.activate(true);
    });
}

/// Spawn `aria2c`.  Uses whichever `aria2c` is first on PATH (provided by the
/// nix shell).  Returns the child so the caller can decide when to drop it.
fn spawn_aria2(port: u16) -> std::process::Child {
    info!("Spawning aria2c on port {port}");

    let download_dir = dirs_next::download_dir()
        .or_else(dirs_next::home_dir)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/tmp".to_string());

    let child = std::process::Command::new("aria2c")
        .args([
            "--enable-rpc",
            "--rpc-listen-all=false",
            &format!("--rpc-listen-port={port}"),
            "--rpc-allow-origin-all",
            // Hard rules from spec 001 / issue #1068
            "--auto-file-renaming=false",
            "--dir",
            &download_dir,
            "--quiet=true",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("aria2c not found – run inside `nix develop`");

    info!("aria2c spawned (PID {})", child.id());
    child
}

/// Retry connecting to aria2 up to `attempts` times, sleeping `delay` between
/// each try.
async fn retry_connect(port: u16, attempts: u32, delay: Duration) -> Aria2Client {
    for attempt in 1..=attempts {
        match Aria2Client::connect(port).await {
            Ok(client) => {
                info!("Connected to aria2 RPC after {attempt} attempt(s)");
                return client;
            }
            Err(e) => {
                if attempt == attempts {
                    error!("Could not connect to aria2 after {attempts} attempts: {e}");
                    panic!("aria2 RPC unavailable: {e}");
                }
                tokio::time::sleep(delay).await;
            }
        }
    }
    unreachable!()
}
