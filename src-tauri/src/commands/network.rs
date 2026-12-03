use crate::app_state::AppState;
use crate::diagnostics::checks::{run_network_diagnostics, DiagnosticItem};
use crate::network::inspector::{list_lan_addresses, NetworkAddressInfo};
use crate::storage::sqlite::AppSettings;
use tauri::State;

#[tauri::command]
pub fn get_network_addresses() -> Result<Vec<NetworkAddressInfo>, String> {
    Ok(list_lan_addresses())
}

#[tauri::command]
pub async fn run_diagnostics(state: State<'_, AppState>) -> Result<Vec<DiagnosticItem>, String> {
    let status = state.http_server.status().await;
    Ok(run_network_diagnostics(&status))
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.settings.read().expect("settings lock").clone())
}

#[tauri::command]
pub fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    {
        let mut guard = state.settings.write().expect("settings lock");
        *guard = settings.clone();
    }
    state
        .store
        .save_settings(&settings)
        .map_err(|e| e.to_string())?;
    Ok(settings)
}
