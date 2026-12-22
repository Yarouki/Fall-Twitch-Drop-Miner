//! Mining commands.

use fall_engine::views;
use fall_model::dto::{
    ActionResult, CampaignsResponse, ChannelFacesResponse, ClaimsResponse, GameSearchResponse, GamesResponse,
    MinerStateResult, Statistics, Status,
};
use fall_model::store::ClaimCounts;
use tauri::State;

use super::{CommandResult, limit_or, message};
use crate::state::AppState;

/// Default `get_claims` limit.
pub const CLAIMS_DEFAULT_LIMIT: u32 = 50;
/// Most claims one `get_claims` reads. The claims table has no row cap, so the UI's number
/// must not decide how much is loaded into memory. The collection page asks for this many.
pub const CLAIMS_MAX: u32 = 2_000;

/// How many claims `get_claims` reads.
pub fn claims_limit(limit: Option<u32>) -> u32 {
    limit_or(limit, CLAIMS_DEFAULT_LIMIT).min(CLAIMS_MAX)
}

#[tauri::command]
pub async fn get_status(state: State<'_, AppState>) -> CommandResult<Status> {
    let snapshot = state.engine.snapshot();
    let now = state.clock.now();
    let (today_from, today_to) = state.clock.local_day(now);
    // The status poll must not go blank because of one number, so a failed count is logged,
    // shows as zero, and the rest of the status still arrives.
    let counts = match state.store.claim_counts(today_from, today_to).await {
        Ok(counts) => counts,
        Err(error) => {
            state.log.warn(format!("could not count claims: {error}"));
            ClaimCounts::default()
        }
    };
    Ok(views::status(&snapshot, counts, now))
}

#[tauri::command]
pub async fn get_campaigns(state: State<'_, AppState>) -> CommandResult<CampaignsResponse> {
    Ok(views::campaigns(&state.engine.snapshot(), state.clock.now()))
}

#[tauri::command]
pub async fn get_games(state: State<'_, AppState>) -> CommandResult<GamesResponse> {
    Ok(views::games(&state.engine.snapshot()))
}

/// Every Twitch game whose name matches `query`, not only those with a campaign.
#[tauri::command]
pub async fn search_games(state: State<'_, AppState>, query: String) -> CommandResult<GameSearchResponse> {
    let games = state.engine.search_games(&query).await.map_err(message)?;
    Ok(GameSearchResponse { games })
}

/// Name and picture of any channels, by ID and by login, at most 100 of each.
#[tauri::command]
pub async fn get_channel_faces(
    state: State<'_, AppState>,
    ids: Vec<String>,
    logins: Vec<String>,
) -> CommandResult<ChannelFacesResponse> {
    let channels = state.engine.channel_faces(ids, logins).await.map_err(message)?;
    Ok(ChannelFacesResponse { channels })
}

#[tauri::command]
pub async fn get_claims(state: State<'_, AppState>, limit: Option<u32>) -> CommandResult<ClaimsResponse> {
    let records = state.store.recent_claims(claims_limit(limit)).await.map_err(message)?;
    Ok(views::claims(records, &state.engine.snapshot()))
}

/// Watch time and claimed drops of the last `days` local days, clamped to 1..=365.
#[tauri::command]
pub async fn get_statistics(state: State<'_, AppState>, days: u32) -> CommandResult<Statistics> {
    state.engine.statistics(days).await.map_err(message)
}

#[tauri::command]
pub async fn miner_start(state: State<'_, AppState>) -> CommandResult<MinerStateResult> {
    state.engine.start().await.map_err(message)?;
    Ok(MinerStateResult { state: "running" })
}

#[tauri::command]
pub async fn miner_stop(state: State<'_, AppState>) -> CommandResult<MinerStateResult> {
    state.engine.stop().await.map_err(message)?;
    Ok(MinerStateResult { state: "stopped" })
}

#[tauri::command]
pub async fn miner_refresh(state: State<'_, AppState>) -> CommandResult<ActionResult> {
    state.engine.reload().await.map_err(message)?;
    Ok(ActionResult::OK)
}

#[tauri::command]
pub async fn watch_channel(state: State<'_, AppState>, id: String) -> CommandResult<ActionResult> {
    state.engine.watch_channel(id).await.map_err(message)?;
    Ok(ActionResult::OK)
}
