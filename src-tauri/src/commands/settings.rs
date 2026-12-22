//! Settings commands.

use fall_model::{PointsSettings, PointsSettingsPatch, Settings, SettingsPatch};
use tauri::{AppHandle, State};

use super::{CommandResult, message};
use crate::autostart;
use crate::release;
use crate::state::AppState;

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CommandResult<Settings> {
    Ok(state.engine.snapshot().settings.clone())
}

#[tauri::command]
pub async fn update_settings(state: State<'_, AppState>, patch: SettingsPatch) -> CommandResult<Settings> {
    state.engine.update_settings(patch).await.map_err(message)
}

#[tauri::command]
pub async fn get_points_settings(state: State<'_, AppState>) -> CommandResult<PointsSettings> {
    Ok(state.engine.snapshot().points_settings.clone())
}

#[tauri::command]
pub async fn update_points_settings(
    state: State<'_, AppState>,
    patch: PointsSettingsPatch,
) -> CommandResult<PointsSettings> {
    state.engine.update_points_settings(patch).await.map_err(message)
}

/// The newest released version, or null when there is none. Asks GitHub on every call; the
/// interface asks once a day.
#[tauri::command]
pub async fn get_latest_version(state: State<'_, AppState>) -> CommandResult<Option<String>> {
    release::latest().await.map_err(|error| {
        state.log.info(format!("could not ask GitHub for a newer version: {error}"));
        "GitHub did not answer.".to_owned()
    })
}

/// Whether Windows starts Fall at sign-in, read from the Run key each time.
#[tauri::command]
pub async fn get_autostart(app: AppHandle) -> CommandResult<bool> {
    autostart::is_enabled(&app.config().identifier)
}

/// Adds or removes Fall's Run value, then answers what the registry now says.
#[tauri::command]
pub async fn set_autostart(app: AppHandle, enabled: bool) -> CommandResult<bool> {
    let identifier = &app.config().identifier;
    autostart::set_enabled(identifier, enabled)?;
    autostart::is_enabled(identifier)
}
