//! Sign-in and sign-out of the one Twitch account.

use std::sync::atomic::{AtomicBool, Ordering};

use fall_engine::views;
use fall_model::dto::{SignInInfo, SignInResult, SignOutResult};
use fall_model::{FallError, Profile};
use tauri::{AppHandle, State};

use super::{CommandResult, message};
use crate::login;
use crate::state::AppState;

/// Waits for the boot: the interface picks the sign-in screen or the app from the first
/// answer, and the snapshot before the boot does not know about a stored token yet.
#[tauri::command]
pub async fn get_sign_in(state: State<'_, AppState>) -> CommandResult<SignInInfo> {
    state.engine.booted().await.map_err(message)?;
    Ok(views::sign_in_info(&state.engine.snapshot()))
}

/// The display name and picture of the signed-in account. The interface asks once per sign-in.
#[tauri::command]
pub async fn get_profile(state: State<'_, AppState>) -> CommandResult<Profile> {
    state.engine.profile().await.map_err(message)
}

/// Opens the login window, waits for the token, then `engine.sign_in` (validate, store,
/// connect). A second call while the window is open focuses it.
#[tauri::command]
pub async fn twitch_sign_in(app: AppHandle, state: State<'_, AppState>) -> CommandResult<SignInResult> {
    let Some(open) = LoginOpen::claim(&state.login_open) else {
        login::focus(&app);
        return Err(message(FallError::SignInOpen));
    };
    let token = login::capture_token(&app, &state.log).await;
    // The window is gone once the token is in hand; a click during validation may open a new
    // one rather than be told about a window that no longer exists.
    drop(open);
    let identity = state.engine.sign_in(token.map_err(message)?).await.map_err(message)?;
    Ok(SignInResult { ok: true, login: identity.login, user_id: identity.user_id })
}

#[tauri::command]
pub async fn twitch_sign_out(state: State<'_, AppState>) -> CommandResult<SignOutResult> {
    state.engine.sign_out().await.map_err(message)
}

/// Holds `AppState::login_open` for one sign-in and clears it when dropped, so a failed or
/// cancelled sign-in never leaves the flag set.
pub struct LoginOpen<'a>(&'a AtomicBool);

impl<'a> LoginOpen<'a> {
    /// `None` when a login window is already open.
    pub fn claim(flag: &'a AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).ok().map(|_| Self(flag))
    }
}

impl Drop for LoginOpen<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
