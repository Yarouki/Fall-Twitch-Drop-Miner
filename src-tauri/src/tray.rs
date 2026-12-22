//! The tray icon: Show, Pause and Exit. Left click shows the window. `presence` keeps the icon,
//! its tooltip and the Pause item in step with the engine.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::state::AppState;
use crate::window;

pub const MENU_SHOW: &str = "show";
pub const MENU_PAUSE: &str = "pause";
pub const MENU_EXIT: &str = "exit";
/// Text of the Pause item while Fall runs.
pub const PAUSE_TEXT: &str = "Pause";
/// Text of the Pause item while Fall is paused.
pub const RESUME_TEXT: &str = "Resume";
/// ID of the one tray icon.
pub const TRAY_ID: &str = "fall";
/// Tooltip on the tray icon until the engine's first snapshot.
pub const TRAY_TOOLTIP: &str = "Fall";

/// Builds the tray with the default window icon, a menu with Show, Pause and Exit, and the click
/// handler, and hands out the icon and the Pause item. The menu callback is sync: Exit spawns a
/// task on `tauri::async_runtime` that awaits `engine.shutdown()` (PubSub closed) and then calls
/// `app.exit(0)`.
pub fn install(app: &AppHandle) -> tauri::Result<(TrayIcon, MenuItem<Wry>)> {
    let show = MenuItem::with_id(app, MENU_SHOW, "Show", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, MENU_PAUSE, PAUSE_TEXT, true, None::<&str>)?;
    let exit = MenuItem::with_id(app, MENU_EXIT, "Exit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &pause, &exit])?;

    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(TRAY_TOOLTIP)
        .menu(&menu)
        // Left click shows the window; the menu is on the right button.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            if event.id() == MENU_SHOW {
                window::show_main(app);
            } else if event.id() == MENU_PAUSE {
                pause_or_resume(app);
            } else if event.id() == MENU_EXIT {
                exit_app(app);
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                window::show_main(tray.app_handle());
            }
        });
    // The icon is `icons/icon.ico`, embedded in the executable by tauri-build; the same image
    // is the window and taskbar icon.
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    Ok((tray.build(app)?, pause))
}

/// Stops mining, or starts it again when it is stopped.
fn pause_or_resume(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else { return };
    let (engine, log) = (state.engine.clone(), state.log.clone());
    tauri::async_runtime::spawn(async move {
        let stopped = engine.snapshot().stopped;
        let result = if stopped { engine.start().await } else { engine.stop().await };
        if let Err(error) = result {
            log.warn(format!("could not {} from the tray: {error}", if stopped { "resume" } else { "pause" }));
        }
    });
}

/// How long Exit waits for the engine before it ends the process anyway.
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(10);
/// How long Exit waits for the log file writer to catch up before the process ends.
const LOG_FLUSH_LIMIT: Duration = Duration::from_secs(2);

/// Set by the first Exit click, so more clicks start no second shutdown.
static EXITING: AtomicBool = AtomicBool::new(false);

/// Shuts the engine down (PubSub closed, jobs ended), lets the log file writer finish, then
/// ends the process. A shutdown that hangs must not leave the tray unable to quit Fall, so
/// each wait has a limit.
fn exit_app(app: &AppHandle) {
    if EXITING.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(state) = app.try_state::<AppState>() {
            state.log.info("exit requested from the tray");
            if tokio::time::timeout(SHUTDOWN_LIMIT, state.engine.shutdown()).await.is_err() {
                state.log.warn("the miner did not stop within 10 seconds, exiting anyway");
            }
            state.log.info("exiting");
            if !state.logs.flush(LOG_FLUSH_LIMIT).await {
                eprintln!("Fall: the log file writer did not finish within 2 seconds");
            }
        }
        app.exit(0);
    });
}
