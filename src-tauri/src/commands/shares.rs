use crate::app_state::AppState;
use crate::shares::{CreateShareInput, ShareStatus, ShareSummaryDto, TransferSessionDto};
use tauri::State;

#[tauri::command]
pub async fn create_share(
    state: State<'_, AppState>,
    input: CreateShareInput,
) -> Result<ShareSummaryDto, String> {
    let summary = state
        .share_manager
        .create_share(input)
        .map_err(|e| e.to_string())?;

    // Auto-start HTTP server when creating a share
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

    Ok(summary)
}

#[tauri::command]
pub fn list_shares(state: State<'_, AppState>) -> Result<Vec<ShareSummaryDto>, String> {
    Ok(state.share_manager.list_shares())
}

#[tauri::command]
pub fn set_share_status(
    state: State<'_, AppState>,
    id: String,
    status: ShareStatus,
) -> Result<ShareSummaryDto, String> {
    state
        .share_manager
        .set_share_status(&id, status)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_share(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .share_manager
        .delete_share(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_transfers(state: State<'_, AppState>) -> Result<Vec<TransferSessionDto>, String> {
    let (list, _) = state.share_manager.snapshot_transfers(500);
    Ok(list)
}

#[tauri::command]
pub fn clear_finished_transfers(state: State<'_, AppState>) -> Result<(), String> {
    state.share_manager.clear_finished_transfers();
    Ok(())
}
