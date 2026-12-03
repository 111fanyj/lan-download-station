use crate::server::archive::serve_archive;
use crate::server::auth::PinAuthGuard;
use crate::server::directory::{
    list_directory_entries, render_directory_html, render_pin_page_html, render_portal_html,
    render_single_file_html,
};
use crate::server::stream::serve_file;
use crate::shares::{Share, ShareManager};
use crate::storage::sqlite::AppSettings;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};

#[derive(Clone)]
pub struct HttpAppState {
    pub manager: Arc<ShareManager>,
    pub auth_guard: Arc<PinAuthGuard>,
    pub settings: Arc<RwLock<AppSettings>>,
}

#[derive(Deserialize)]
pub struct DirQuery {
    pub path: Option<String>,
}

#[derive(Deserialize)]
pub struct FileQuery {
    pub download: Option<String>,
}

#[derive(Deserialize)]
pub struct PinForm {
    pub pin: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShareStatDto {
    display_name: String,
    is_single_file: bool,
    total_files: Option<u64>,
    total_bytes: Option<u64>,
}

pub fn build_router(state: HttpAppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/", get(portal_page))
        .route("/{token}", get(share_index))
        .route("/{token}/", get(share_index))
        .route("/{token}/auth", post(submit_pin))
        .route("/{token}/f/{*path}", get(serve_share_file).head(serve_share_file))
        .route("/{token}/archive", get(serve_share_archive))
        .route("/{token}/api/list", get(api_list))
        .route("/{token}/api/stat", get(api_stat))
        .with_state(state)
}

async fn healthz() -> &'static str {
    "ok"
}

async fn portal_page(State(state): State<HttpAppState>) -> Html<String> {
    let public_shares = state.manager.list_public_shares();
    Html(render_portal_html(&public_shares))
}

fn resolve_active_share(state: &HttpAppState, token: &str) -> Result<Share, Response> {
    let Some(share) = state.manager.get_by_token(token) else {
        return Err((StatusCode::NOT_FOUND, "分享不存在或已失效").into_response());
    };
    if !share.is_accessible() {
        return Err((StatusCode::FORBIDDEN, "分享已暂停、过期或达到下载上限").into_response());
    }
    Ok(share)
}

async fn share_index(
    State(state): State<HttpAppState>,
    Path(token): Path<String>,
    Query(query): Query<DirQuery>,
    headers: HeaderMap,
) -> Response {
    let share = match resolve_active_share(&state, &token) {
        Ok(s) => s,
        Err(r) => return r,
    };

    if !state.auth_guard.is_authorized(&headers, &share) {
        return Html(render_pin_page_html(&share, None)).into_response();
    }

    if share.is_single_file() {
        return Html(render_single_file_html(&share)).into_response();
    }

    let hide_sys = state
        .settings
        .read()
        .expect("settings lock")
        .hide_system_files;
    let rel_raw = query.path.unwrap_or_default();
    match list_directory_entries(&share, &rel_raw, hide_sys) {
        Ok((rel, entries)) => Html(render_directory_html(&share, &rel, &entries)).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn submit_pin(
    State(state): State<HttpAppState>,
    Path(token): Path<String>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Form(form): Form<PinForm>,
) -> Response {
    let share = match resolve_active_share(&state, &token) {
        Ok(s) => s,
        Err(r) => return r,
    };

    let client_ip = addr.ip().to_string();
    if state.auth_guard.is_locked(&client_ip, &share.id) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Html(render_pin_page_html(&share, Some("尝试次数过多，请 1 分钟后再试"))),
        )
            .into_response();
    }

    let Some(ref expected_hash) = share.pin_hash else {
        return Redirect::to(&format!("/{token}")).into_response();
    };

    if ShareManager::hash_value(form.pin.trim()) == *expected_hash {
        state.auth_guard.record_success(&client_ip, &share.id);
        let cookie_name = PinAuthGuard::cookie_name(&share.id);
        let cookie_val = state.auth_guard.expected_cookie_value(&share);
        let cookie = format!("{cookie_name}={cookie_val}; Path=/{token}; HttpOnly; SameSite=Lax");
        let mut res = Redirect::to(&format!("/{token}")).into_response();
        if let Ok(val) = HeaderValue::from_str(&cookie) {
            res.headers_mut().insert(header::SET_COOKIE, val);
        }
        res
    } else {
        state.auth_guard.record_failure(&client_ip, &share.id);
        (
            StatusCode::UNAUTHORIZED,
            Html(render_pin_page_html(&share, Some("PIN 码错误，请重试"))),
        )
            .into_response()
    }
}

async fn serve_share_file(
    State(state): State<HttpAppState>,
    Path((token, rel_path)): Path<(String, String)>,
    Query(query): Query<FileQuery>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    let share = match resolve_active_share(&state, &token) {
        Ok(s) => s,
        Err(r) => return r,
    };

    if !state.auth_guard.is_authorized(&headers, &share) {
        return (StatusCode::UNAUTHORIZED, "需要 PIN 验证").into_response();
    }

    let (disk_path, _) = match ShareManager::resolve_virtual_path(&share, &rel_path) {
        Ok(p) => p,
        Err(e) => return (StatusCode::FORBIDDEN, e.to_string()).into_response(),
    };

    let buf_kb = state
        .settings
        .read()
        .expect("settings lock")
        .read_buffer_kb;
    let force_download = query.download.as_deref() == Some("1");

    serve_file(
        method,
        headers,
        &disk_path,
        &share.id,
        addr.ip().to_string(),
        force_download,
        buf_kb * 1024,
        Arc::clone(&state.manager),
    )
    .await
}

async fn serve_share_archive(
    State(state): State<HttpAppState>,
    Path(token): Path<String>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    axum::extract::RawQuery(raw_query): axum::extract::RawQuery,
    headers: HeaderMap,
) -> Response {
    let share = match resolve_active_share(&state, &token) {
        Ok(s) => s,
        Err(r) => return r,
    };

    if !state.auth_guard.is_authorized(&headers, &share) {
        return (StatusCode::UNAUTHORIZED, "需要 PIN 验证").into_response();
    }

    let mut selected_paths = Vec::new();
    if let Some(q) = raw_query {
        for pair in q.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == "paths" && !v.is_empty() {
                    if let Ok(decoded) = percent_encoding::percent_decode_str(v).decode_utf8() {
                        selected_paths.push(decoded.to_string());
                    }
                }
            }
        }
    }

    let hide_sys = state
        .settings
        .read()
        .expect("settings lock")
        .hide_system_files;

    serve_archive(
        share,
        selected_paths,
        addr.ip().to_string(),
        hide_sys,
        Arc::clone(&state.manager),
    )
    .await
}

async fn api_list(
    State(state): State<HttpAppState>,
    Path(token): Path<String>,
    Query(query): Query<DirQuery>,
    headers: HeaderMap,
) -> Response {
    let share = match resolve_active_share(&state, &token) {
        Ok(s) => s,
        Err(r) => return r,
    };
    if !state.auth_guard.is_authorized(&headers, &share) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    let hide_sys = state
        .settings
        .read()
        .expect("settings lock")
        .hide_system_files;
    match list_directory_entries(&share, query.path.as_deref().unwrap_or(""), hide_sys) {
        Ok((_, entries)) => Json(entries).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

async fn api_stat(
    State(state): State<HttpAppState>,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Response {
    let share = match resolve_active_share(&state, &token) {
        Ok(s) => s,
        Err(r) => return r,
    };
    if !state.auth_guard.is_authorized(&headers, &share) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    Json(ShareStatDto {
        display_name: share.display_name.clone(),
        is_single_file: share.is_single_file(),
        total_files: share.total_files,
        total_bytes: share.total_bytes,
    })
    .into_response()
}
