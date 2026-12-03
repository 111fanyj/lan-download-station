use crate::app_state::AppState;
use crate::messages::MessageItem;
use tauri::State;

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
