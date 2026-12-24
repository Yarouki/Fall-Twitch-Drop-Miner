//! Main window behaviour: closing hides to the tray, mining continues, and a page never opens
//! a second webview. A window that stays in the tray is taken down after a minute, because the
//! browser behind it needs 100 to 190 MB and the miner about 16. The next look builds it anew, in the
//! same place and on the same page.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tauri::webview::NewWindowResponse;
use tauri::webview::ScrollBarStyle;
use tauri::{AppHandle, Manager, Url, Webview, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent};
use tauri_plugin_opener::OpenerExt;

use crate::state::{self, AppState};
use crate::{presence, sight, startup};

/// Label of the main window in `tauri.conf.json`.
pub const MAIN_WINDOW: &str = "main";
/// Host of the address Tauri serves the interface from.
const OWN_HOST: &str = "tauri.localhost";
/// Scroll bars lie over the page, so the light of the game reaches the edge of the window.
/// Windows shares one browser between all windows of the app and refuses a second style.
pub const SCROLL_BARS: ScrollBarStyle = ScrollBarStyle::FluentOverlay;
/// How long the hidden window stays ready. A person who closes it and thinks again has it back
/// at once.
const KEEP_READY: Duration = Duration::from_secs(60);
/// How long a new window waits for the old one to be gone, and how often it looks.
const OLD_WINDOW_LIMIT: Duration = Duration::from_secs(3);
const OLD_WINDOW_LOOK: Duration = Duration::from_millis(20);

/// Goes up with every show and every hide, so a rest that was planned before does not come true.
static WISHES: AtomicU64 = AtomicU64::new(0);
/// The window is taken down, or was never built: a start with Windows stays in the tray.
static RESTING: AtomicBool = AtomicBool::new(false);
/// A new window is on its way, so a second click asks for no second one.
static BUILDING: AtomicBool = AtomicBool::new(false);
/// How the window was when it was taken down.
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// What the next window takes over from the last one.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    /// Left, top, right and bottom of the window when it is neither maximised nor minimised, in
    /// the numbers Windows keeps for it.
    place: [i32; 4],
    maximized: bool,
    /// The part of the address that names the page, such as `#/points`.
    page: String,
}

/// Fall starts without a window.
pub fn rest() {
    RESTING.store(true, Ordering::Release);
}

/// `CloseRequested` on the main window: `prevent_close` and hide. The login window closes
/// normally.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != MAIN_WINDOW {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        hide_main(window.app_handle());
    }
}

/// Hides the main window in the tray. The page is hidden as well as the window around it:
/// WebView2 is not told that its window is gone, so the page would go on polling and drawing
/// at full speed for as long as Fall runs.
fn hide_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let page: &Webview = window.as_ref();
    if let Err(error) = window.hide().and_then(|()| page.hide()) {
        state::warn(app, format!("could not hide the window: {error}"));
    }
    rest_later(app.clone());
}

/// Takes the window down once it was hidden for [`KEEP_READY`]. An open sign-in window keeps it:
/// the page is what waits for its answer.
fn rest_later(app: AppHandle) {
    let wish = WISHES.fetch_add(1, Ordering::AcqRel) + 1;
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(KEEP_READY).await;
            if WISHES.load(Ordering::Acquire) != wish {
                return;
            }
            let signing_in = app.try_state::<AppState>().is_some_and(|state| state.login_open.load(Ordering::Acquire));
            if signing_in {
                continue;
            }
            let handle = app.clone();
            // On the main thread, where the clicks on the tray arrive too: a click is either before
            // this or finds the window resting. An event loop that is gone has no window left.
            let _ = app.run_on_main_thread(move || {
                if WISHES.load(Ordering::Acquire) == wish {
                    take_down(&handle);
                }
            });
            return;
        }
    });
}

fn take_down(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let kept = keep(&window).inspect_err(|error| state::warn(app, format!("the window forgets its place: {error}")));
    *KEPT.lock().unwrap_or_else(PoisonError::into_inner) = kept.ok();
    match window.destroy() {
        Ok(()) => {
            rest();
            if let Some(state) = app.try_state::<AppState>() {
                state.logs.unsubscribe_all();
            }
        }
        Err(error) => state::warn(app, format!("the window stays in memory: {error}")),
    }
}

fn keep(window: &WebviewWindow) -> Result<Kept, Box<dyn std::error::Error>> {
    let (place, maximized) = placement::read(window.hwnd()?.0 as isize)?;
    Ok(Kept { place, maximized, page: page_of(&window.url()?) })
}

/// The page an address of the interface shows, for the address of the next window.
fn page_of(url: &Url) -> String {
    url.fragment().map(|page| format!("#{page}")).unwrap_or_default()
}

/// Gives a new window the place and the size of the last one.
fn put_back(window: &WebviewWindow, kept: &Kept) -> tauri::Result<()> {
    let (app, handle, place) = (window.app_handle().clone(), window.hwnd()?.0 as isize, kept.place);
    window.run_on_main_thread(move || {
        if let Err(error) = placement::write(handle, place) {
            state::warn(&app, format!("the window lost its place: {error}"));
        }
    })?;
    if kept.maximized { window.maximize() } else { Ok(()) }
}

/// Where Windows puts a window once it is neither maximised nor minimised. The place on the screen
/// would be the whole screen for a maximised window and far outside for a minimised one.
#[cfg(windows)]
mod placement {
    use std::io;

    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, SW_HIDE, SW_SHOWMAXIMIZED, SetWindowPlacement, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
    };

    const NOWHERE: POINT = POINT { x: -1, y: -1 };

    fn empty() -> WINDOWPLACEMENT {
        WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            flags: 0,
            showCmd: SW_HIDE as u32,
            ptMinPosition: NOWHERE,
            ptMaxPosition: NOWHERE,
            rcNormalPosition: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        }
    }

    /// The place, and whether the window is maximised or would be after a look at the taskbar.
    pub fn read(window: isize) -> io::Result<([i32; 4], bool)> {
        let mut found = empty();
        // SAFETY: `found` lives on this stack and names its own length, as Windows asks. A handle
        // that is gone is answered with a failure.
        if unsafe { GetWindowPlacement(window as HWND, &mut found) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let RECT { left, top, right, bottom } = found.rcNormalPosition;
        let maximized = found.showCmd == SW_SHOWMAXIMIZED as u32 || found.flags & WPF_RESTORETOMAXIMIZED != 0;
        Ok(([left, top, right, bottom], maximized))
    }

    /// Puts a hidden window there and leaves it hidden. Windows moves a place that lies on no
    /// screen, because one was unplugged, back to where a person can see it.
    pub fn write(window: isize, [left, top, right, bottom]: [i32; 4]) -> io::Result<()> {
        let place = WINDOWPLACEMENT { rcNormalPosition: RECT { left, top, right, bottom }, ..empty() };
        // SAFETY: as in `read`.
        if unsafe { SetWindowPlacement(window as HWND, &place) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

/// Builds the main window from its entry in `tauri.conf.json` (marked `create: false`, so
/// Tauri does not build it first). A request for a new window, from `window.open`, a middle
/// click or a link the opener script did not take, is always denied: an `https` address goes
/// to the default browser instead, and any other scheme is not opened at all. The window itself
/// stays on Fall's own pages, whatever a page or a frame in it asks for, and saves no file.
pub fn build_main(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN_WINDOW)
        .cloned()
        .ok_or("tauri.conf.json has no main window")?;
    if let Some(kept) = kept.as_ref().filter(|kept| !kept.page.is_empty()) {
        config.url = WebviewUrl::App(kept.page.clone().into());
    }
    let handle = app.clone();
    let guard = app.clone();
    let dev = tauri::is_dev().then(|| app.config().build.dev_url.clone()).flatten();
    let developing = tauri::is_dev();
    let window = WebviewWindowBuilder::from_config(app, &config)?
        // A window with a place of its own shows once it is there.
        .visible(kept.is_none())
        // Fall is a program and not a page: nothing of the browser that draws it answers.
        // Copy, paste, select all and undo in a field still do.
        .browser_accelerator_keys(developing)
        .devtools(developing)
        .general_autofill_enabled(false)
        .scroll_bar_style(SCROLL_BARS)
        .on_navigation(move |url| {
            let own = is_own_page(url, dev.as_ref());
            if !own {
                state::warn(&guard, format!("the window stayed on Fall instead of {}", host_of(url)));
            }
            own
        })
        .on_download(|_, _| false)
        .on_new_window(move |url, _features| {
            open_outside(&handle, &url);
            NewWindowResponse::Deny
        })
        .build()?;
    if !developing {
        remove_context_menu(app, &window);
    }
    RESTING.store(false, Ordering::Release);
    presence::attach(&window);
    if let Some(kept) = &kept {
        if let Err(error) = put_back(&window, kept) {
            state::warn(app, format!("the window lost its place: {error}"));
        }
        window.show()?;
    }
    sight::follow(window);
    Ok(())
}

/// Held while a window is built. Dropping it lets the next click build one, also after a panic.
struct Building;

impl Building {
    /// `None` while another click is building already.
    fn claim() -> Option<Self> {
        (!BUILDING.swap(true, Ordering::AcqRel)).then_some(Self)
    }
}

impl Drop for Building {
    fn drop(&mut self) {
        BUILDING.store(false, Ordering::Release);
    }
}

/// Builds the window that was taken down and shows it. Not on the main thread, which has to answer
/// while a web view is made.
fn rebuild(app: AppHandle) {
    let Some(building) = Building::claim() else {
        return;
    };
    tauri::async_runtime::spawn_blocking(move || {
        // The label is free once the event loop has seen the old window go.
        let waiting = std::time::Instant::now();
        while app.get_webview_window(MAIN_WINDOW).is_some() && waiting.elapsed() < OLD_WINDOW_LIMIT {
            std::thread::sleep(OLD_WINDOW_LOOK);
        }
        let built = build_main(&app).map_err(|error| error.to_string());
        // Before the message box, so another click can try again behind it.
        drop(building);
        match (built, app.get_webview_window(MAIN_WINDOW)) {
            (Ok(()), Some(window)) => {
                if let Err(error) = window.set_focus() {
                    state::warn(&app, format!("the window opened behind the others: {error}"));
                }
            }
            (Ok(()), None) => {}
            (Err(error), _) => {
                state::warn(&app, format!("could not open the window: {error}"));
                // The page with the log is in the window that did not open.
                startup::show_failure(&startup::window_failure_text(&error));
            }
        }
    });
}

/// Turns off the browser's right-click menu, in the frames of the window as well.
#[cfg(windows)]
fn remove_context_menu(app: &AppHandle, window: &WebviewWindow) {
    let log = app.clone();
    let asked = window.with_webview(move |webview| {
        // SAFETY: plain COM calls on interfaces that live as long as the web view, on the
        // thread that owns it: `with_webview` runs this closure there.
        let done = unsafe {
            webview
                .controller()
                .CoreWebView2()
                .and_then(|core| core.Settings())
                .and_then(|settings| settings.SetAreDefaultContextMenusEnabled(false))
        };
        if let Err(error) = done {
            state::warn(&log, format!("the right-click menu stays: {error}"));
        }
    });
    if let Err(error) = asked {
        state::warn(app, format!("the right-click menu stays: {error}"));
    }
}

#[cfg(not(windows))]
fn remove_context_menu(_: &AppHandle, _: &WebviewWindow) {}

/// Whether the main window may show `url`: the interface, and in development its dev server.
/// Frames, such as the Twitch player, are not top-level navigations and never reach this.
fn is_own_page(url: &Url, dev: Option<&Url>) -> bool {
    let own = url.scheme() == "https" && url.host_str() == Some(OWN_HOST);
    own || dev.is_some_and(|dev| url.origin() == dev.origin())
}

/// The part of an address the log may hold.
fn host_of(url: &Url) -> &str {
    url.host_str().unwrap_or(url.scheme())
}

/// Only an `https` address leaves Fall, and only to the default browser. Fall's own address
/// exists nowhere but in its window.
pub fn opens_in_browser(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str() != Some(OWN_HOST)
}

fn open_outside(app: &AppHandle, url: &Url) {
    if !opens_in_browser(url) {
        // The rest of an address a page made up is not worth keeping.
        state::warn(app, format!("a link to {} ({}) was not opened", host_of(url), url.scheme()));
        return;
    }
    if let Err(error) = app.opener().open_url(url.as_str(), None::<&str>) {
        state::warn(app, format!("could not open the link in the browser: {error}"));
    }
}

/// Shows, unminimises and focuses the main window (tray "Show", second instance).
pub fn show_main(app: &AppHandle) {
    WISHES.fetch_add(1, Ordering::AcqRel);
    if RESTING.load(Ordering::Acquire) {
        return rebuild(app.clone());
    }
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let page: &Webview = window.as_ref();
    let shown =
        page.show().and_then(|()| window.show()).and_then(|()| window.unminimize()).and_then(|()| window.set_focus());
    if let Err(error) = shown {
        state::warn(app, format!("could not show the window: {error}"));
    }
}
