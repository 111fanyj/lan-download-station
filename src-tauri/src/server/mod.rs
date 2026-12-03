pub mod archive;
pub mod auth;
pub mod directory;
pub mod range;
pub mod routes;
pub mod stream;

use crate::error::{AppError, AppResult};
use crate::messages::MessageManager;
use crate::server::auth::PinAuthGuard;
use crate::server::routes::{build_router, HttpAppState};
use crate::shares::ShareManager;
use crate::storage::sqlite::AppSettings;
use serde::Serialize;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, RwLock};
use tokio::net::TcpListener;
use tokio::sync::{oneshot, Mutex};
use tokio::task::JoinHandle;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatusDto {
    pub running: bool,
    pub port: Option<u16>,
    pub last_error: Option<String>,
}

struct RunningServer {
    port: u16,
    shutdown_tx: oneshot::Sender<()>,
    handle: JoinHandle<()>,
}

pub struct HttpServerController {
    inner: Mutex<Option<RunningServer>>,
    last_error: RwLock<Option<String>>,
}

impl HttpServerController {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
            last_error: RwLock::new(None),
        }
    }

    pub async fn status(&self) -> ServerStatusDto {
        let guard = self.inner.lock().await;
        ServerStatusDto {
            running: guard.is_some(),
            port: guard.as_ref().map(|s| s.port),
            last_error: self.last_error.read().expect("err lock").clone(),
        }
    }

    pub async fn start(
        &self,
        preferred_port: u16,
        manager: Arc<ShareManager>,
        message_manager: Arc<MessageManager>,
        settings: Arc<RwLock<AppSettings>>,
    ) -> AppResult<ServerStatusDto> {
        let mut guard = self.inner.lock().await;
        if let Some(ref existing) = *guard {
            return Ok(ServerStatusDto {
                running: true,
                port: Some(existing.port),
                last_error: None,
            });
        }

        let (listener, bound_port) = bind_available_port(preferred_port).await?;
        let app_state = HttpAppState {
            manager,
            message_manager,
            auth_guard: Arc::new(PinAuthGuard::new()),
            settings,
        };
        let router = build_router(app_state);

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let handle = tokio::spawn(async move {
            let make_svc = router.into_make_service_with_connect_info::<SocketAddr>();
            let server = axum::serve(listener, make_svc).with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            });
            if let Err(err) = server.await {
                tracing::error!(?err, "HTTP server exited with error");
            }
        });

        *self.last_error.write().expect("err lock") = None;
        *guard = Some(RunningServer {
            port: bound_port,
            shutdown_tx,
            handle,
        });

        tracing::info!(port = bound_port, "LAN HTTP server started");
        Ok(ServerStatusDto {
            running: true,
            port: Some(bound_port),
            last_error: None,
        })
    }

    pub async fn stop(&self) -> ServerStatusDto {
        let existing = self.inner.lock().await.take();
        if let Some(srv) = existing {
            let _ = srv.shutdown_tx.send(());
            let _ = srv.handle.await;
            tracing::info!(port = srv.port, "LAN HTTP server stopped");
        }
        ServerStatusDto {
            running: false,
            port: None,
            last_error: self.last_error.read().expect("err lock").clone(),
        }
    }
}

async fn bind_available_port(preferred_port: u16) -> AppResult<(TcpListener, u16)> {
    let start_port = if preferred_port == 0 {
        41000
    } else {
        preferred_port
    };
    let end_port = start_port.saturating_add(99).max(41999);

    for port in start_port..=end_port {
        let addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port));
        if let Ok(listener) = TcpListener::bind(addr).await {
            return Ok((listener, port));
        }
    }

    // Fallback to OS-assigned ephemeral port
    let fallback = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0));
    let listener = TcpListener::bind(fallback)
        .await
        .map_err(|e| AppError::Network(format!("无法绑定局域网端口: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| AppError::Network(e.to_string()))?
        .port();
    Ok((listener, port))
}
