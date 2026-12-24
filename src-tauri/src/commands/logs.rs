//! Log commands.

use fall_log::buffer::BUFFER_CAPACITY;
use fall_model::LogEntry;
use fall_model::dto::LogsResponse;
use tauri::State;
use tauri::ipc::Channel;
use tokio::sync::mpsc;

use super::CommandResult;
use crate::state::AppState;

#[tauri::command]
pub async fn get_logs(state: State<'_, AppState>, after: i64, limit: u32) -> CommandResult<LogsResponse> {
    // The ring buffer holds no more than this, so a larger limit means "all".
    let limit = usize::try_from(limit).unwrap_or(BUFFER_CAPACITY).min(BUFFER_CAPACITY);
    Ok(LogsResponse { entries: state.logs.entries(after, limit) })
}

/// Sends the backlog, then live entries, on `on_event` (JS `onEvent`) from a spawned task;
/// a failed `Channel::send` ends the task and unsubscribes. Returns the subscription ID.
#[tauri::command]
pub async fn subscribe_logs(state: State<'_, AppState>, after: i64, on_event: Channel<LogEntry>) -> CommandResult<u64> {
    let (id, backlog, live) = state.logs.subscribe(after);
    let hub = state.logs.clone();
    tauri::async_runtime::spawn(async move {
        forward(backlog, live, |entry| on_event.send(entry)).await;
        hub.unsubscribe(id);
    });
    Ok(id)
}

#[tauri::command]
pub async fn unsubscribe_logs(state: State<'_, AppState>, id: u64) -> CommandResult<()> {
    state.logs.unsubscribe(id);
    Ok(())
}

/// Sends the backlog, then every live entry, until the hub closes the queue or a send fails.
/// A window that is taken down ends its streams itself (`window::take_down`), because a send to a
/// page that is gone does not fail.
pub async fn forward<E>(
    backlog: Vec<LogEntry>,
    mut live: mpsc::Receiver<LogEntry>,
    mut send: impl FnMut(LogEntry) -> Result<(), E>,
) {
    for entry in backlog {
        if send(entry).is_err() {
            return;
        }
    }
    while let Some(entry) = live.recv().await {
        if send(entry).is_err() {
            return;
        }
    }
}
