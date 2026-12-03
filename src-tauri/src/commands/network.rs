use crate::app_state::AppState;
use crate::diagnostics::checks::{run_network_diagnostics, DiagnosticItem};
use crate::network::inspector::{list_lan_addresses, NetworkAddressInfo};
use crate::storage::sqlite::{generate_message_code, is_valid_message_code, AppSettings};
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
    mut settings: AppSettings,
) -> Result<AppSettings, String> {
    settings.message_code = settings.message_code.trim().to_ascii_lowercase();
    if !is_valid_message_code(&settings.message_code) {
        return Err("消息流访问码必须为 4 位小写字母或数字".to_string());
    }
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

#[tauri::command]
pub fn regenerate_message_code(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let next = {
        let mut guard = state.settings.write().expect("settings lock");
        guard.message_code = generate_message_code();
        guard.clone()
    };
    state
        .store
        .save_settings(&next)
        .map_err(|e| e.to_string())?;
    Ok(next)
}
