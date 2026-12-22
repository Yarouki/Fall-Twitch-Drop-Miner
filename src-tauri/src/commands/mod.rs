//! Tauri commands. Names, arguments and answers match `ui/src/lib/api.ts`. A failure is
//! `Err(String)` with the error's sentence.

pub mod auth;
pub mod logs;
pub mod miner;
pub mod points;
pub mod settings;

use fall_model::FallError;

/// What every command returns.
pub type CommandResult<T> = Result<T, String>;

/// The error's Display sentence, the only text the UI shows.
pub fn message(error: FallError) -> String {
    error.to_string()
}

/// A limit the UI may leave out. Absent or zero means the default.
pub fn limit_or(limit: Option<u32>, default: u32) -> u32 {
    match limit {
        Some(0) | None => default,
        Some(limit) => limit,
    }
}
