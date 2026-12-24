//! What Windows shows of Fall while its window is closed: the tray icon with a coloured dot, its
//! tooltip and its Pause item, and the progress on the taskbar button.
//!
//! [`presence`] turns a snapshot into what to show and is pure. [`follow`] runs beside the
//! engine and passes on only what changed.

mod icon;
mod taskbar;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Utc};
use fall_engine::{Snapshot, rules};
use fall_model::Drop;
use fall_model::dto::{MinerState, WatchMode, WatchReason};
use fall_model::time::is_unset;
use tauri::image::Image;
use tauri::menu::MenuItem;
use tauri::tray::TrayIcon;
use tauri::window::{ProgressBarState, ProgressBarStatus};
use tauri::{AppHandle, Manager, WebviewWindow, Wry};

use crate::state::{self, AppState};
use crate::tray;
use crate::window::MAIN_WINDOW;

/// What Fall is doing, as far as a glance at the tray needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// A drop is mined.
    Mining,
    /// A channel is watched for channel points.
    Points,
    /// Stopped by hand.
    Paused,
    /// Something keeps Fall from working.
    Problem,
    /// Nothing to do now, or not yet.
    Waiting,
}

/// The progress on the taskbar button, in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    None,
    Normal(u8),
    Paused(u8),
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presence {
    pub activity: Activity,
    pub tooltip: String,
    pub progress: Progress,
}

/// Longest tooltip in UTF-16 units. Windows has room for 127 and drops the rest without a word.
const TOOLTIP_MAX: usize = 126;
/// What every tooltip starts with.
const TOOLTIP_START: &str = "Fall: ";
const ELLIPSIS: &str = "...";

/// What to show for `snapshot`. The channel and the drop decide before the engine's own state,
/// which reads "fetching" for a second in every minute.
pub fn presence(snapshot: &Snapshot, now: DateTime<Utc>) -> Presence {
    let game = snapshot.campaign.as_ref().map_or("", |campaign| campaign.game.name.as_str());
    let (activity, tooltip, progress) = if snapshot.stopped {
        let percent = paused_drop(snapshot, now).and_then(percent);
        (Activity::Paused, tooltip("paused", "", ""), percent.map_or(Progress::None, Progress::Paused))
    } else if snapshot.token_rejected {
        (Activity::Problem, tooltip("not signed in", "", ""), Progress::Error)
    } else if snapshot.state == MinerState::Error {
        let reason = if snapshot.last_error.is_empty() { &snapshot.detail } else { &snapshot.last_error };
        (Activity::Problem, tooltip("", reason, ""), Progress::Error)
    } else {
        match (snapshot.watch_mode, &snapshot.drop) {
            (WatchMode::Drops, Some(drop)) => {
                let left = format!(", {}", time_left(drop));
                (Activity::Mining, tooltip("", game, &left), percent(drop).map_or(Progress::None, Progress::Normal))
            }
            (WatchMode::Drops, None) => (Activity::Mining, tooltip("", game, ""), Progress::None),
            (WatchMode::Points, _) => {
                let channel = snapshot.channel.as_ref().map_or("a channel", |c| c.display_name.as_str());
                (Activity::Points, tooltip("watching ", channel, " for points"), Progress::None)
            }
            (WatchMode::None, _) => (Activity::Waiting, waiting(snapshot, game), Progress::None),
        }
    };
    Presence { activity, tooltip, progress }
}

/// Why nothing is watched.
fn waiting(snapshot: &Snapshot, game: &str) -> String {
    let reason = if !snapshot.booted {
        "starting"
    } else if !snapshot.signed_in {
        "not signed in"
    } else if snapshot.identity.is_none() {
        "connecting to Twitch"
    } else if is_unset(snapshot.last_refresh) {
        "reading the drop campaigns"
    } else if snapshot.watch_reason == WatchReason::Waiting {
        "none of your channels is live"
    } else if !game.is_empty() {
        return tooltip("no live channel for ", game, " yet");
    } else {
        "no drop to earn right now"
    };
    tooltip(reason, "", "")
}

/// The drop a pause interrupted. A stop forgets the drop and keeps the campaign, and the
/// campaign says which drop comes next.
fn paused_drop(snapshot: &Snapshot, now: DateTime<Utc>) -> Option<&Drop> {
    snapshot.campaign.as_ref().and_then(|campaign| rules::earnable_drop(campaign, now))
}

/// How far a drop is, 0 to 100; `None` for a drop that needs no minutes.
fn percent(drop: &Drop) -> Option<u8> {
    let needed = Some(drop.required_minutes).filter(|minutes| *minutes > 0)?;
    u8::try_from(drop.current_minutes.clamp(0, needed) * 100 / needed).ok()
}

/// `34 min left`, and from an hour on `2 h 15 min left`.
fn time_left(drop: &Drop) -> String {
    let left = (drop.required_minutes - drop.current_minutes).max(0);
    match (left / 60, left % 60) {
        (0, minutes) => format!("{minutes} min left"),
        (hours, 0) => format!("{hours} h left"),
        (hours, minutes) => format!("{hours} h {minutes} min left"),
    }
}

/// `Fall: `, `before`, `name` and `after`, with `name` on one line and cut where it would not
/// fit.
fn tooltip(before: &str, name: &str, after: &str) -> String {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let room = TOOLTIP_MAX.saturating_sub(units(TOOLTIP_START) + units(before) + units(after));
    format!("{TOOLTIP_START}{before}{}{after}", shorten(&name, room))
}

/// The length Windows counts.
fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

fn shorten(text: &str, room: usize) -> String {
    if units(text) <= room {
        return text.to_owned();
    }
    let mut left = room.saturating_sub(units(ELLIPSIS));
    let fits = |c: &char| {
        let fits = c.len_utf16() <= left;
        left = left.saturating_sub(c.len_utf16());
        fits
    };
    let kept: String = text.chars().take_while(fits).collect();
    format!("{kept}{ELLIPSIS}")
}

/// Which parts differ from what is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Changes {
    tooltip: bool,
    icon: bool,
    menu: bool,
    progress: bool,
}

impl Changes {
    fn between(shown: Option<&Presence>, next: &Presence) -> Self {
        Self {
            tooltip: shown.is_none_or(|shown| shown.tooltip != next.tooltip),
            icon: shown.is_none_or(|shown| dot(shown.activity) != dot(next.activity)),
            menu: shown.is_none_or(|shown| menu_text(shown.activity) != menu_text(next.activity)),
            progress: shown.is_none_or(|shown| shown.progress != next.progress),
        }
    }

    fn any(self) -> bool {
        self.tooltip || self.icon || self.menu || self.progress
    }
}

/// The colour of the dot; no dot while Fall waits.
fn dot(activity: Activity) -> Option<icon::Rgb> {
    match activity {
        Activity::Mining | Activity::Points => Some(icon::GREEN),
        Activity::Paused => Some(icon::AMBER),
        Activity::Problem => Some(icon::RED),
        Activity::Waiting => None,
    }
}

/// The tray item that stops and starts mining.
fn menu_text(activity: Activity) -> &'static str {
    if activity == Activity::Paused { tray::RESUME_TEXT } else { tray::PAUSE_TEXT }
}

fn progress_bar(progress: Progress) -> ProgressBarState {
    let (status, percent) = match progress {
        // Without a percent: Windows takes one as the start of a normal progress.
        Progress::None => (ProgressBarStatus::None, None),
        Progress::Normal(percent) => (ProgressBarStatus::Normal, Some(percent)),
        Progress::Paused(percent) => (ProgressBarStatus::Paused, Some(percent)),
        // The whole button turns red.
        Progress::Error => (ProgressBarStatus::Error, Some(100)),
    };
    ProgressBarState { status: Some(status), progress: percent.map(u64::from) }
}

/// The parts of Windows that show the presence. Used on the main thread, which owns them.
struct Surfaces {
    app: AppHandle,
    tray: TrayIcon,
    pause: MenuItem<Wry>,
    /// The app icon and its variants with a dot, by colour.
    icons: Vec<(Option<icon::Rgb>, Image<'static>)>,
    /// Windows refused the last update, as it does while Explorer starts.
    failing: AtomicBool,
}

impl Surfaces {
    fn new(app: &AppHandle, tray: TrayIcon, pause: MenuItem<Wry>) -> Self {
        let icons = app.default_window_icon().map_or_else(Vec::new, |plain| {
            let with_dot = |colour| {
                let rgba = icon::with_dot(plain.rgba(), plain.width(), colour);
                (Some(colour), Image::new_owned(rgba, plain.width(), plain.height()))
            };
            let dotted = [icon::GREEN, icon::AMBER, icon::RED].map(with_dot);
            std::iter::once((None, plain.clone().to_owned())).chain(dotted).collect()
        });
        Self { app: app.clone(), tray, pause, icons, failing: AtomicBool::new(false) }
    }

    /// Passes the changes on. Only the first failure in a row is logged.
    fn show(&self, next: &Presence, changes: Changes) {
        let icon = self.icons.iter().find(|(colour, _)| *colour == dot(next.activity)).filter(|_| changes.icon);
        let window = self.app.get_webview_window(MAIN_WINDOW).filter(|_| changes.progress);
        let results = [
            ("tooltip", changes.tooltip.then(|| self.tray.set_tooltip(Some(&next.tooltip)))),
            ("tray icon", icon.map(|(_, image)| self.tray.set_icon(Some(image.clone())))),
            ("tray menu", changes.menu.then(|| self.pause.set_text(menu_text(next.activity)))),
            ("taskbar progress", window.map(|window| window.set_progress_bar(progress_bar(next.progress)))),
        ];
        let failure = results.into_iter().find_map(|(what, result)| Some((what, result?.err()?)));
        let failed_before = self.failing.swap(failure.is_some(), Ordering::AcqRel);
        if let Some((what, error)) = failure.filter(|_| !failed_before) {
            state::warn(&self.app, format!("could not update the {what}, trying again: {error}"));
        }
    }
}

/// Hears about every taskbar button of a new main window, so each one gets the progress.
pub fn attach(window: &WebviewWindow) {
    let hooked = window.clone();
    let asked = window.run_on_main_thread(move || {
        if let Err(error) = taskbar::listen(&hooked) {
            state::warn(hooked.app_handle(), format!("the taskbar may show no progress: {error}"));
        }
    });
    if let Err(error) = asked {
        state::warn(window.app_handle(), format!("the taskbar may show no progress: {error}"));
    }
}

/// Keeps the tray and the taskbar in step with the engine until it ends. Called once the tray
/// exists. The main window comes and goes.
pub fn follow(app: &AppHandle, tray: TrayIcon, pause: MenuItem<Wry>) {
    let Some(state) = app.try_state::<AppState>() else { return };
    let (mut snapshots, clock) = (state.engine.subscribe(), state.clock.clone());
    let surfaces = Arc::new(Surfaces::new(app, tray, pause));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut shown: Option<Presence> = None;
        let mut new_button = false;
        loop {
            let snapshot = snapshots.borrow_and_update().clone();
            if surfaces.failing.load(Ordering::Acquire) {
                // The engine publishes at least every 5 seconds, so this tries again soon.
                shown = None;
            }
            let next = presence(&snapshot, clock.now());
            let mut changes = Changes::between(shown.as_ref(), &next);
            changes.progress |= std::mem::take(&mut new_button);
            if changes.any() {
                let (surfaces, next) = (surfaces.clone(), next.clone());
                if app.run_on_main_thread(move || surfaces.show(&next, changes)).is_err() {
                    // The event loop is gone, and the tray with it.
                    return;
                }
            }
            shown = Some(next);
            tokio::select! {
                changed = snapshots.changed() => if changed.is_err() { return },
                () = taskbar::button_created() => new_button = true,
            }
        }
    });
}
