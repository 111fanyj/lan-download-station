use crate::messages::{decode_base64, IncomingBlob, MessageManager};
use crate::server::archive::serve_archive;
use crate::server::auth::{PinAuthGuard, MESSAGE_COOKIE_NAME, MESSAGE_LOCK_KEY};
use crate::server::directory::{
    list_directory_entries, render_directory_html, render_messages_auth_html, render_messages_html,
    render_pin_page_html, render_portal_html, render_single_file_html,
};
use crate::server::stream::serve_file;
use crate::shares::{Share, ShareManager};
use crate::storage::sqlite::AppSettings;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};

#[derive(Clone)]
pub struct HttpAppState {
    pub manager: Arc<ShareManager>,
    pub message_manager: Arc<MessageManager>,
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

#[derive(Deserialize)]
pub struct MessageAuthPayload {
    pub code: String,
}

#[derive(Deserialize)]
pub struct MessageSendPayload {
    pub content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageSendBlobItem {
    pub name: String,
    pub mime: Option<String>,
    pub data_base64: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageSendFilesPayload {
    pub content: Option<String>,
    pub files: Vec<MessageSendBlobItem>,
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
        .route("/messages", get(messages_page))
        .route("/messages/auth", post(submit_message_auth))
        .route("/messages/api/list", get(api_messages_list))
        .route("/messages/api/send", post(api_messages_send))
        .route(
            "/messages/api/send-files",
            post(api_messages_send_files).layer(DefaultBodyLimit::max(128 * 1024 * 1024)),
        )
        .route(
            "/messages/f/{msg_id}/{file_id}",
            get(serve_message_file).head(serve_message_file),
        )
        .route("/messages/events", get(messages_sse))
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

fn is_msg_authorized(state: &HttpAppState, headers: &HeaderMap) -> bool {
    let code = state
        .settings
        .read()
        .expect("settings lock")
        .message_code
        .clone();
    state.auth_guard.is_message_authorized(headers, &code)
}

async fn messages_page(
    State(state): State<HttpAppState>,
    headers: HeaderMap,
) -> Html<String> {
    if !is_msg_authorized(&state, &headers) {
        return Html(render_messages_auth_html());
    }
    let messages = state.message_manager.list_messages();
    Html(render_messages_html(&messages))
}

async fn submit_message_auth(
    State(state): State<HttpAppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(payload): Json<MessageAuthPayload>,
) -> Response {
    let client_ip = addr.ip().to_string();
    if state.auth_guard.is_locked(&client_ip, MESSAGE_LOCK_KEY) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "error": "尝试次数过多，请 1 分钟后再试" })),
        )
            .into_response();
    }

    let expected_code = state
        .settings
        .read()
        .expect("settings lock")
        .message_code
        .clone();

    if payload.code.trim().to_ascii_lowercase() == expected_code {
        state.auth_guard.record_success(&client_ip, MESSAGE_LOCK_KEY);
        let cookie_val = state.auth_guard.expected_message_cookie_value(&expected_code);
        let cookie = format!("{MESSAGE_COOKIE_NAME}={cookie_val}; Path=/; HttpOnly; SameSite=Lax");
        let mut res = (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response();
        if let Ok(val) = HeaderValue::from_str(&cookie) {
            res.headers_mut().insert(header::SET_COOKIE, val);
        }
        res
    } else {
        state.auth_guard.record_failure(&client_ip, MESSAGE_LOCK_KEY);
        (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "访问码错误，请重试" })),
        )
            .into_response()
    }
}

async fn api_messages_list(
    State(state): State<HttpAppState>,
    headers: HeaderMap,
) -> Response {
    if !is_msg_authorized(&state, &headers) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    let messages = state.message_manager.list_messages();
    Json(messages).into_response()
}

async fn api_messages_send(
    State(state): State<HttpAppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(payload): Json<MessageSendPayload>,
) -> Response {
    if !is_msg_authorized(&state, &headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "访问未授权，请先输入访问码" })),
        )
            .into_response();
    }
    let sender = format!("web ({})", addr.ip());
    match state.message_manager.push_message_from(payload.content, sender) {
        Ok(item) => (StatusCode::OK, Json(item)).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn api_messages_send_files(
    State(state): State<HttpAppState>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(payload): Json<MessageSendFilesPayload>,
) -> Response {
    if !is_msg_authorized(&state, &headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "访问未授权，请先输入访问码" })),
        )
            .into_response();
    }
    let mut blobs = Vec::with_capacity(payload.files.len());
    for f in payload.files {
        match decode_base64(&f.data_base64) {
            Ok(data) => blobs.push(IncomingBlob {
                name: f.name,
                mime: f.mime,
                data,
            }),
            Err(e) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
        }
    }
    let sender = format!("web ({})", addr.ip());
    match state
        .message_manager
        .push_blobs_from(payload.content, blobs, sender)
    {
        Ok(item) => (StatusCode::OK, Json(item)).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn serve_message_file(
    State(state): State<HttpAppState>,
    Path((msg_id, file_id)): Path<(String, String)>,
    Query(query): Query<FileQuery>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    if !is_msg_authorized(&state, &headers) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    let Some(disk_path) = state.message_manager.resolve_file(&msg_id, &file_id) else {
        return (StatusCode::NOT_FOUND, "文件不存在或已删除").into_response();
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
        &format!("msg:{msg_id}"),
        addr.ip().to_string(),
        force_download,
        buf_kb * 1024,
        Arc::clone(&state.manager),
    )
    .await
}

async fn messages_sse(
    State(state): State<HttpAppState>,
    headers: HeaderMap,
) -> Response {
    if !is_msg_authorized(&state, &headers) {
        return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
    }
    let initial = state.message_manager.list_messages();
    let initial_json = serde_json::to_string(&initial).unwrap_or_else(|_| "[]".to_string());
    let rx = state.message_manager.subscribe();
    let mgr = Arc::clone(&state.message_manager);

    let stream = futures::stream::unfold(
        (Some(initial_json), rx, mgr),
        |(first, mut rx, mgr)| async move {
            if let Some(json) = first {
                let ev = Event::default().event("messages").data(json);
                return Some((Ok::<Event, std::convert::Infallible>(ev), (None, rx, mgr)));
            }
            loop {
                match rx.recv().await {
                    Ok(()) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        let list = mgr.list_messages();
                        let json =
                            serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
                        let ev = Event::default().event("messages").data(json);
                        return Some((Ok(ev), (None, rx, mgr)));
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
                }
            }
        },
    );

    Sse::new(stream).keep_alive(KeepAlive::default()).into_response()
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

    let (hide_sys, buf_kb) = {
        let s = state.settings.read().expect("settings lock");
        (s.hide_system_files, s.read_buffer_kb)
    };

    serve_archive(
        share,
        selected_paths,
        addr.ip().to_string(),
        hide_sys,
        buf_kb * 1024,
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
