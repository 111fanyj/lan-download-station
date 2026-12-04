pub mod app_state;
pub mod commands;
pub mod diagnostics;
pub mod error;
pub mod messages;
pub mod network;
pub mod server;
pub mod shares;
pub mod storage;

use crate::app_state::AppState;
use crate::messages::MessageManager;
use crate::server::HttpServerController;
use crate::shares::{ShareManager, ShareSummaryDto, TransferSessionDto};
use crate::storage::sqlite::SqliteStore;
use serde::Serialize;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tauri::{Emitter, Manager};

#[derive(Default)]
struct KeepAwakeGuard {
    #[cfg(target_os = "macos")]
    child: Option<std::process::Child>,
}

impl KeepAwakeGuard {
    fn set_active(&mut self, active: bool) {
        #[cfg(target_os = "macos")]
        {
            if active {
                let alive = self
                    .child
                    .as_mut()
                    .and_then(|c| c.try_wait().ok())
                    .map(|status| status.is_none())
                    .unwrap_or(false);
                if !alive {
                    let pid = std::process::id().to_string();
                    self.child = std::process::Command::new("/usr/bin/caffeinate")
                        .args(["-i", "-w", &pid])
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .ok();
                }
            } else if let Some(mut child) = self.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = active;
        }
    }
}

impl Drop for KeepAwakeGuard {
    fn drop(&mut self) {
        self.set_active(false);
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TelemetryPayload {
    total_speed_bps: u64,
    transfers: Vec<TransferSessionDto>,
    shares: Vec<ShareSummaryDto>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "lan_download_station_lib=info".into()),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir");
            let db_path = app_data_dir.join("lan_download_station.db");

            let store = Arc::new(SqliteStore::open(&db_path).expect("failed to open sqlite"));
            let settings = Arc::new(RwLock::new(
                store.load_settings().unwrap_or_default(),
            ));
            let share_manager =
                Arc::new(ShareManager::new(Some(store.clone())).expect("failed to init shares"));
            let attachments_dir = app_data_dir.join("message_attachments");
            let message_manager = Arc::new(
                MessageManager::with_attachments_dir(Some(store.clone()), attachments_dir)
                    .expect("failed to init messages"),
            );
            let http_server = Arc::new(HttpServerController::new());

            let state = AppState {
                store,
                share_manager: share_manager.clone(),
                message_manager: message_manager.clone(),
                http_server: http_server.clone(),
                settings: settings.clone(),
            };
            app.manage(state);

            // Auto-start HTTP server on launch so QR codes & links work immediately
            let preferred_port = settings.read().expect("settings lock").preferred_port;
            let mgr_start = share_manager.clone();
            let msg_start = message_manager.clone();
            let set_start = settings.clone();
            let srv_start = http_server.clone();
            tauri::async_runtime::spawn(async move {
                let _ = srv_start.start(preferred_port, mgr_start, msg_start, set_start).await;
            });

            // Push aggregated telemetry every 500ms to avoid IPC storm
            let handle = app.handle().clone();
            let settings_tick = settings.clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_millis(500));
                let mut keep_awake = KeepAwakeGuard::default();
                loop {
                    ticker.tick().await;
                    let (transfers, total_speed_bps) = share_manager.snapshot_transfers(500);
                    let should_keep_awake = settings_tick
                        .read()
                        .map(|s| s.keep_awake_on_transfer)
                        .unwrap_or(false)
                        && share_manager.has_active_transfers();
                    keep_awake.set_active(should_keep_awake);
                    let shares = share_manager.list_shares();
                    let _ = handle.emit(
                        "telemetry-tick",
                        TelemetryPayload {
                            total_speed_bps,
                            transfers,
                            shares,
                        },
                    );
                }
            });

            // Push message stream updates immediately to desktop UI (including messages sent from LAN HTML)
            let msg_handle = app.handle().clone();
            let msg_mgr = message_manager.clone();
            tauri::async_runtime::spawn(async move {
                let mut rx = msg_mgr.subscribe();
                loop {
                    match rx.recv().await {
                        Ok(()) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            let list = msg_mgr.list_messages();
                            let _ = msg_handle.emit("messages-updated", list);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::shares::create_share,
            commands::shares::list_shares,
            commands::shares::set_share_status,
            commands::shares::delete_share,
            commands::shares::list_transfers,
            commands::shares::clear_finished_transfers,
            commands::network::get_network_addresses,
            commands::network::run_diagnostics,
            commands::network::get_settings,
            commands::network::update_settings,
            commands::network::regenerate_message_code,
            commands::server::get_server_status,
            commands::server::start_server,
            commands::server::stop_server,
            commands::messages::list_messages,
            commands::messages::push_message,
            commands::messages::push_message_files,
            commands::messages::push_message_blobs,
            commands::messages::delete_message,
            commands::messages::clear_messages,
            commands::messages::open_message_file,
            commands::messages::reveal_message_file,
            commands::messages::save_message_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
