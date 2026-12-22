//! Main window behaviour: closing hides to the tray, mining continues, and a page never opens
//! a second webview.

use tauri::webview::NewWindowResponse;
use tauri::webview::ScrollBarStyle;
use tauri::{AppHandle, Manager, Url, Webview, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent};
use tauri_plugin_opener::OpenerExt;

use crate::state;

/// Label of the main window in `tauri.conf.json`.
pub const MAIN_WINDOW: &str = "main";
/// Host of the address Tauri serves the interface from.
const OWN_HOST: &str = "tauri.localhost";
/// Scroll bars lie over the page, so the light of the game reaches the edge of the window.
/// Windows shares one browser between all windows of the app and refuses a second style.
pub const SCROLL_BARS: ScrollBarStyle = ScrollBarStyle::FluentOverlay;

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
}

/// Builds the main window from its entry in `tauri.conf.json` (marked `create: false`, so
/// Tauri does not build it first). A request for a new window, from `window.open`, a middle
/// click or a link the opener script did not take, is always denied: an `https` address goes
/// to the default browser instead, and any other scheme is not opened at all. The window itself
/// stays on Fall's own pages, whatever a page or a frame in it asks for, and saves no file.
pub fn build_main(app: &AppHandle, visible: bool) -> Result<(), Box<dyn std::error::Error>> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN_WINDOW)
        .cloned()
        .ok_or("tauri.conf.json has no main window")?;
    let handle = app.clone();
    let guard = app.clone();
    let dev = tauri::is_dev().then(|| app.config().build.dev_url.clone()).flatten();
    let developing = tauri::is_dev();
    let window = WebviewWindowBuilder::from_config(app, &config)?
        .visible(visible)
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
    if !visible {
        hide_main(app);
    }
    Ok(())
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
