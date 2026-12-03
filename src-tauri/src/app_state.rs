use crate::server::HttpServerController;
use crate::shares::ShareManager;
use crate::storage::sqlite::{AppSettings, SqliteStore};
use std::sync::{Arc, RwLock};

pub struct AppState {
    pub store: Arc<SqliteStore>,
    pub share_manager: Arc<ShareManager>,
    pub http_server: Arc<HttpServerController>,
    pub settings: Arc<RwLock<AppSettings>>,
}
