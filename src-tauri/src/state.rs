//! What every command reads: the engine handle, the store, the log hub and the clock.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use fall_engine::consts::REFRESH_INTERVAL;
use fall_engine::{EngineDeps, EngineHandle};
use fall_log::file::{LEVEL_ENV, parse_threshold};
use fall_log::{FileSink, LogHub};
use fall_model::{Clock, FallError, Logger, Store, SystemClock};
use fall_pubsub::WsPubSubFactory;
use fall_store::{DataPaths, SqliteStore};
use fall_twitch::HttpConnector;
use tauri::{AppHandle, Manager};

/// Managed Tauri state. Commands never lock engine internals; they message the engine or
/// read its snapshot.
pub struct AppState {
    pub engine: EngineHandle,
    pub store: Arc<dyn Store>,
    pub logs: Arc<LogHub>,
    pub clock: Arc<dyn Clock>,
    pub log: Logger,
    /// A login window is open; a second `twitch_sign_in` focuses it instead.
    pub login_open: AtomicBool,
}

/// `DataPaths::discover`, `SqliteStore::open`, `LogHub` with the daily file in
/// its `logs` folder, then `fall_engine::spawn` with `HttpConnector`,
/// `WsPubSubFactory` and `SystemClock`. Logs one boot line with the version.
pub async fn init(app: &AppHandle) -> Result<AppState, FallError> {
    let paths = DataPaths::discover(&app.config().identifier)?;
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);

    let logs = LogHub::new(clock.clone());
    let log = Logger::new(logs.clone());
    // The log file is the bug report of a tray app, but a folder Fall cannot write must not
    // keep the miner from starting; the ring buffer and the Logs page still work.
    let (threshold, level_warning) = parse_threshold(std::env::var(LEVEL_ENV).ok().as_deref());
    let file = FileSink::open(&paths.logs(), threshold);
    let file_error = match file {
        Ok(sink) => {
            logs.attach_file(sink);
            None
        }
        Err(error) => Some(error),
    };

    log.info(format!("Fall {} started", app.package_info().version));
    if let Some(warning) = level_warning {
        log.warn(warning);
    }
    if let Some(error) = file_error {
        log.warn(format!("the log file is off: {error}"));
    }

    let store: Arc<dyn Store> = match SqliteStore::open(&paths) {
        Ok(store) => Arc::new(store),
        Err(error) => {
            log.error(format!("could not open the database: {error}"));
            return Err(error);
        }
    };

    let engine = fall_engine::spawn(EngineDeps {
        connector: Arc::new(HttpConnector),
        pubsub: Arc::new(WsPubSubFactory::new(log.clone())),
        store: store.clone(),
        clock: clock.clone(),
        log: log.clone(),
        refresh_interval: REFRESH_INTERVAL,
    });

    Ok(AppState { engine, store, logs, clock, log, login_open: AtomicBool::new(false) })
}

/// Logs a WARNING through the app's logger, or to stderr before `AppState` exists. For the
/// window and tray hooks, which have nowhere to return an error to.
pub fn warn(app: &AppHandle, message: String) {
    match app.try_state::<AppState>() {
        Some(state) => state.log.warn(message),
        None => eprintln!("Fall: {message}"),
    }
}
