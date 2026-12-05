mod persistence;
mod rpc;
mod ui;

use std::{process::Stdio, sync::Arc, time::Duration};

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

    let session_path = aria2_session_path();
    info!("aria2 session file: {:?}", session_path);

    // Load the download registry for persistence.
    let registry = Arc::new(parking_lot::Mutex::new(
        persistence::DownloadRegistry::load(),
    ));

    // Spawn aria2c synchronously so we can wait for it to boot before
    // starting the UI.  We store the child in a thread that waits on it,
    // ensuring no zombie process is left behind.
    let aria2_child = spawn_aria2(ARIA2_RPC_PORT, &session_path);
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
        let registry = Arc::clone(&registry);
        rt.block_on(async {
            retry_connect(ARIA2_RPC_PORT, 10, Duration::from_millis(300), registry).await
        })
    };

    // Keep the runtime alive for the duration of the process.
    let _rt_guard = Arc::clone(&rt);

    // Open the gpui application.  gpui uses its own (smol-based) async
    // executor for UI tasks; the tokio runtime lives beside it on separate
    // threads.
    Application::new().run(move |cx| {
        gpui_component::init(cx);
        gpui_component::Theme::change(gpui_component::ThemeMode::Dark, None, cx);
        apply_palette(cx);
        open_main_window(client, cx);
        cx.activate(true);
    });
}

/// Force our dark palette onto gpui-component's theme so inputs match the app.
fn apply_palette(cx: &mut gpui::App) {
    use gpui::{rgb, Hsla};
    let c = |v: u32| -> Hsla { rgb(v).into() };
    let t = gpui_component::Theme::global_mut(cx);
    t.background = c(0x191714);
    t.foreground = c(0xE8E0D0);
    t.border = c(0x33302A);
    t.input = c(0x33302A);
    t.primary = c(0xE8813A);
    t.primary_foreground = c(0x121110);
    t.caret = c(0xE8813A);
    t.muted = c(0x221F1B);
    t.secondary = c(0x221F1B);
    t.selection = c(0x3A2A1D);
    t.popover = c(0x221F1B);
}

/// Returns the path aria2 should use for its session save/restore file.
fn aria2_session_path() -> std::path::PathBuf {
    dirs_next::data_local_dir()
        .unwrap_or_else(|| {
            dirs_next::home_dir()
                .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
                .join(".local/share")
        })
        .join("persepolis-resurrection")
        .join("aria2.session")
}

/// Spawn `aria2c`.  Uses whichever `aria2c` is first on PATH (provided by the
/// nix shell).  Returns the child so the caller can decide when to drop it.
fn spawn_aria2(port: u16, session_path: &std::path::Path) -> std::process::Child {
    info!("Spawning aria2c on port {port}");

    let download_dir = dirs_next::download_dir()
        .or_else(dirs_next::home_dir)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/tmp".to_string());

    if let Some(parent) = session_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    // Build session-related args: always save the session on exit so the next
    // launch can restore downloads in progress.  If a session file already
    // exists, resume from it.
    let session_path_str = session_path.to_string_lossy().into_owned();
    let mut args = vec![
        "--enable-rpc".to_string(),
        "--rpc-listen-all=false".to_string(),
        format!("--rpc-listen-port={port}"),
        "--rpc-allow-origin-all".to_string(),
        // Hard rules from spec 001 / issue #1068
        "--auto-file-renaming=false".to_string(),
        "--dir".to_string(),
        download_dir,
        "--quiet=true".to_string(),
        // Persist downloads across restarts (M2)
        format!("--save-session={session_path_str}"),
        "--save-session-interval=30".to_string(),
    ];

    if session_path.exists() {
        info!("Resuming from session file {:?}", session_path);
        args.push(format!("--input-file={session_path_str}"));
    }

    let child = std::process::Command::new("aria2c")
        .args(&args)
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
async fn retry_connect(
    port: u16,
    attempts: u32,
    delay: Duration,
    registry: Arc<parking_lot::Mutex<persistence::DownloadRegistry>>,
) -> Aria2Client {
    for attempt in 1..=attempts {
        match Aria2Client::connect(port, registry.clone()).await {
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
