use crate::app_state::AppState;
use crate::server::ServerStatusDto;
use tauri::State;

#[tauri::command]
pub async fn get_server_status(state: State<'_, AppState>) -> Result<ServerStatusDto, String> {
    Ok(state.http_server.status().await)
}

#[tauri::command]
pub async fn start_server(state: State<'_, AppState>) -> Result<ServerStatusDto, String> {
    let port = state
        .settings
        .read()
        .expect("settings lock")
        .preferred_port;
    state
        .http_server
        .start(
            port,
            state.share_manager.clone(),
            state.message_manager.clone(),
            state.settings.clone(),
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stop_server(state: State<'_, AppState>) -> Result<ServerStatusDto, String> {
    Ok(state.http_server.stop().await)
}
