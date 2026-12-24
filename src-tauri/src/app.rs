//! The Tauri builder: plugins, setup, window events and the command list.

use tauri::{App, Manager, RunEvent};

use crate::{autostart, commands, presence, startup, state, tray, window};

/// Builds and runs the app. Single instance first, so a second start only shows the window.
pub fn run() {
    let built = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // Windows may run the Run value while Fall already runs; that start stays quiet.
            if !autostart::started_by_autostart(args.into_iter()) {
                window::show_main(app);
            }
        }))
        .plugin(tauri_plugin_opener::init())
        // Tauri panics on a setup that fails (store, log, tray), so the box has to come first.
        .setup(|app| setup(app).inspect_err(|error| startup::show_failure(&startup::failure_text(error))))
        .on_window_event(window::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::miner::get_status,
            commands::miner::get_campaigns,
            commands::miner::get_games,
            commands::miner::search_games,
            commands::miner::get_channel_faces,
            commands::miner::get_claims,
            commands::miner::get_statistics,
            commands::miner::miner_start,
            commands::miner::miner_stop,
            commands::miner::miner_refresh,
            commands::miner::watch_channel,
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::settings::get_points_settings,
            commands::settings::update_points_settings,
            commands::settings::get_autostart,
            commands::settings::get_latest_version,
            commands::settings::set_autostart,
            commands::logs::get_logs,
            commands::logs::subscribe_logs,
            commands::logs::unsubscribe_logs,
            commands::auth::get_sign_in,
            commands::auth::get_profile,
            commands::auth::twitch_sign_in,
            commands::auth::twitch_sign_out,
            commands::points::get_points_status,
            commands::points::get_channel_balances,
            commands::points::get_balance_history,
            commands::points::get_predictions,
            commands::points::next_idle_channel,
            commands::points::watch_for_points,
            commands::points::back_to_drops,
            commands::points::get_followed_channels,
        ])
        .build(tauri::generate_context!());

    match built {
        Ok(app) => app.run(|_handle, event| {
            // The window is taken down while Fall rests in the tray. Only the tray's Exit, which
            // names a code, ends the program.
            if let RunEvent::ExitRequested { code: None, api, .. } = event {
                api.prevent_exit();
            }
        }),
        Err(error) => startup::show_failure(&startup::failure_text(&error)),
    }
}

/// Opens the store and the log, spawns the engine, manages `AppState`, builds the window and the
/// tray and lets both follow the engine.
fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let app_state = tauri::async_runtime::block_on(state::init(&handle))?;
    app.manage(app_state);
    // A start at Windows sign-in stays in the tray and needs no window yet; any other start shows it.
    if autostart::started_by_autostart(std::env::args()) {
        window::rest();
    } else {
        window::build_main(&handle)?;
    }
    let (icon, pause) = tray::install(&handle)?;
    presence::follow(&handle, icon, pause);
    Ok(())
}
