use crate::app_state::AppState;
use crate::messages::{decode_base64, IncomingBlob, MessageItem};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PastedFilePayload {
    pub name: String,
    pub mime: Option<String>,
    pub data_base64: String,
}

async fn ensure_http_server_running(state: &State<'_, AppState>) {
    let status = state.http_server.status().await;
    if !status.running {
        let port = state
            .settings
            .read()
            .expect("settings lock")
            .preferred_port;
        let _ = state
            .http_server
            .start(
                port,
                state.share_manager.clone(),
                state.message_manager.clone(),
                state.settings.clone(),
            )
            .await;
    }
}

#[tauri::command]
pub fn list_messages(state: State<'_, AppState>) -> Result<Vec<MessageItem>, String> {
    Ok(state.message_manager.list_messages())
}

#[tauri::command]
pub async fn push_message(
    state: State<'_, AppState>,
    content: String,
) -> Result<MessageItem, String> {
    let item = state
        .message_manager
        .push_message(content)
        .map_err(|e| e.to_string())?;

    ensure_http_server_running(&state).await;
    Ok(item)
}

#[tauri::command]
pub async fn push_message_files(
    state: State<'_, AppState>,
    content: Option<String>,
    paths: Vec<String>,
) -> Result<MessageItem, String> {
    let item = state
        .message_manager
        .push_files(content, paths)
        .map_err(|e| e.to_string())?;

    ensure_http_server_running(&state).await;
    Ok(item)
}

#[tauri::command]
pub async fn push_message_blobs(
    state: State<'_, AppState>,
    content: Option<String>,
    files: Vec<PastedFilePayload>,
) -> Result<MessageItem, String> {
    let mut blobs = Vec::with_capacity(files.len());
    for f in files {
        let data = decode_base64(&f.data_base64).map_err(|e| e.to_string())?;
        blobs.push(IncomingBlob {
            name: f.name,
            mime: f.mime,
            data,
        });
    }

    let item = state
        .message_manager
        .push_blobs_from(content, blobs, "desktop".to_string())
        .map_err(|e| e.to_string())?;

    ensure_http_server_running(&state).await;
    Ok(item)
}

#[tauri::command]
pub fn delete_message(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .message_manager
        .delete_message(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_messages(state: State<'_, AppState>) -> Result<(), String> {
    state
        .message_manager
        .clear_messages()
        .map_err(|e| e.to_string())
}

fn resolve_existing_message_file(
    state: &State<'_, AppState>,
    msg_id: &str,
    file_id: &str,
) -> Result<PathBuf, String> {
    let disk_path = state
        .message_manager
        .resolve_file(msg_id, file_id)
        .ok_or_else(|| "文件不存在或已删除".to_string())?;
    if !disk_path.exists() {
        return Err("本地文件不存在或已被移除".to_string());
    }
    Ok(disk_path)
}

async fn copy_file_safely(src: &Path, dest: &Path) -> Result<(), String> {
    if dest.as_os_str().is_empty() {
        return Err("保存路径不能为空".to_string());
    }
    if let (Ok(src_canon), Ok(dest_canon)) = (std::fs::canonicalize(src), std::fs::canonicalize(dest))
    {
        if src_canon == dest_canon {
            return Ok(());
        }
    }
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| format!("创建目标目录失败：{e}"))?;
        }
    }
    tokio::fs::copy(src, dest)
        .await
        .map_err(|e| format!("保存文件失败：{e}"))?;
    Ok(())
}

#[tauri::command]
pub fn open_message_file(
    app: AppHandle,
    state: State<'_, AppState>,
    msg_id: String,
    file_id: String,
) -> Result<(), String> {
    let disk_path = resolve_existing_message_file(&state, &msg_id, &file_id)?;
    app.opener()
        .open_path(disk_path.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("打开文件失败：{e}"))
}

#[tauri::command]
pub fn reveal_message_file(
    app: AppHandle,
    state: State<'_, AppState>,
    msg_id: String,
    file_id: String,
) -> Result<(), String> {
    let disk_path = resolve_existing_message_file(&state, &msg_id, &file_id)?;
    app.opener()
        .reveal_item_in_dir(&disk_path)
        .map_err(|e| format!("打开文件所在目录失败：{e}"))
}

#[tauri::command]
pub async fn save_message_file(
    state: State<'_, AppState>,
    msg_id: String,
    file_id: String,
    dest_path: String,
) -> Result<(), String> {
    let disk_path = resolve_existing_message_file(&state, &msg_id, &file_id)?;
    let dest = PathBuf::from(dest_path.trim());
    copy_file_safely(&disk_path, &dest).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_copy_file_safely_and_same_path_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("hello.txt");
        let dst = tmp.path().join("nested").join("saved.txt");
        std::fs::write(&src, b"lan-station-content").unwrap();

        copy_file_safely(&src, &dst).await.unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"lan-station-content");

        // Saving onto the exact same path must not truncate the file
        copy_file_safely(&src, &src).await.unwrap();
        assert_eq!(std::fs::read(&src).unwrap(), b"lan-station-content");
    }
}
