//! The login window: Twitch's real login page in a second webview. The token is read from
//! the redirect and never typed or pasted.
//!
//! The window gets no capability (`capabilities/default.json` names only `main`), so the
//! Twitch page cannot call Fall. No full address seen here is ever logged, only the host of
//! a blocked page: the redirect carries the token in its fragment.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use fall_model::{AccessToken, FallError, Logger};
use tauri::webview::{NewWindowResponse, PageLoadPayload};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tokio::sync::oneshot;

/// Label of the login window.
pub const LOGIN_WINDOW: &str = "login";
/// Title of the login window.
pub const LOGIN_TITLE: &str = "Sign in to Twitch";
/// Twitch's login form is narrow and tall; this shows it without scrolling.
const LOGIN_WIDTH: f64 = 520.0;
const LOGIN_HEIGHT: f64 = 760.0;

/// How long the sign-in window waits for Twitch's redirect. `FallError::SignInTimedOut`
/// names the same 10 minutes.
pub const SIGN_IN_LIMIT: Duration = Duration::from_secs(10 * 60);
/// The one non-Twitch address the login window may load: WebView2 starts a window on it.
const BLANK_PAGE: &str = "about:blank";
/// Twitch's own domain. The login window loads `https` pages on it or its subdomains only.
const TWITCH_DOMAIN: &str = "twitch.tv";

/// What the login window does with one address.
#[derive(Debug)]
pub enum Navigation {
    /// A page of Twitch's login flow: let it load.
    Allow,
    /// Not an `https` page of Twitch: never loaded in a window that holds a sign-in. `host`
    /// is all of the address that may be logged (empty when there is none), so the log
    /// shows whether Twitch's login needs another host.
    Block { host: String },
    /// The redirect that carries the token: stop it and hand over what it held.
    Finish(Result<AccessToken, FallError>),
}

impl Navigation {
    /// The answer `on_navigation` gives: `false` cancels the navigation.
    pub fn allows(&self) -> bool {
        matches!(self, Self::Allow)
    }
}

/// Decides one top-level address. Only `about:blank` and `https` pages on `twitch.tv` or a
/// subdomain load; everything else is blocked before the token check runs. Among Twitch's
/// pages, the token redirect ends the flow. Frames, such as a captcha, are not top-level
/// navigations and never reach this check.
pub fn decide(url: &Url) -> Navigation {
    if url.as_str() == BLANK_PAGE {
        return Navigation::Allow;
    }
    let host = url.host_str().unwrap_or_default();
    let on_twitch = host == TWITCH_DOMAIN || host.strip_suffix(TWITCH_DOMAIN).is_some_and(|rest| rest.ends_with('.'));
    if url.scheme() != "https" || !on_twitch {
        Navigation::Block { host: host.to_owned() }
    } else if fall_twitch::auth::is_token_redirect(url) {
        Navigation::Finish(fall_twitch::auth::parse_token(url.as_str()))
    } else {
        Navigation::Allow
    }
}

/// The one place the outcome goes. `on_navigation`, `on_page_load` and the window's
/// `Destroyed` event all report here; the first report wins and the rest are ignored.
#[derive(Clone)]
struct OutcomeSlot(Arc<Mutex<Option<oneshot::Sender<Outcome>>>>);

/// What the login window ends with.
type Outcome = Result<AccessToken, FallError>;

impl OutcomeSlot {
    fn new(sender: oneshot::Sender<Outcome>) -> Self {
        Self(Arc::new(Mutex::new(Some(sender))))
    }

    fn deliver(&self, outcome: Outcome) {
        // A poisoned lock still holds a valid Option; taking from it is safe.
        let sender = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
        if let Some(sender) = sender {
            // The receiver is gone only when `capture_token` itself was dropped; nobody is
            // left to tell.
            let _ = sender.send(outcome);
        }
    }
}

/// Opens `fall_twitch::auth::login_url()` in a new window and waits for the token. The
/// `on_navigation` hook stops the token redirect; `on_page_load` checks the loaded address
/// the same way, in case WebView2 reports the redirect only once it lands. Closing the
/// window first is `FallError::SignInCancelled`. The window is closed before this returns.
pub async fn capture_token(app: &AppHandle, log: &Logger) -> Result<AccessToken, FallError> {
    // The address is a constant built by fall-twitch, so a parse failure is a bug there; it
    // still ends as the window error rather than a panic.
    let login_url =
        Url::parse(&fall_twitch::auth::login_url()).map_err(|error| FallError::Window(error.to_string()))?;
    let (sender, receiver) = oneshot::channel();
    let slot = OutcomeSlot::new(sender);

    let window = build_window(app, login_url, &slot, log).map_err(|error| FallError::Window(error.to_string()))?;
    let closed = slot.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            closed.deliver(Err(FallError::SignInCancelled));
        }
    });
    log.info("sign-in window opened");

    // Every sender lives in the window's hooks; if they all drop without a report, the
    // window is gone, which is a cancel.
    // A sign-in left open for good would hold `login_open` and this command forever; the
    // limit also covers a window destroyed before its `Destroyed` hook was registered.
    let outcome = match tokio::time::timeout(SIGN_IN_LIMIT, receiver).await {
        Ok(received) => received.unwrap_or(Err(FallError::SignInCancelled)),
        Err(_) => Err(FallError::SignInTimedOut),
    };
    // `destroy` skips `CloseRequested`; the window may already be gone after a user close.
    if let Err(error) = window.destroy() {
        log.call(format!("sign-in window was already closed: {error}"));
    }
    match &outcome {
        Ok(_) => log.info("sign-in window returned a token"),
        Err(error) => log.info(format!("sign-in window closed without a token: {error}")),
    }
    outcome
}

/// Focuses the open login window, if there is one.
pub fn focus(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LOGIN_WINDOW) else {
        return;
    };
    if let Err(error) = window.unminimize().and_then(|()| window.set_focus()) {
        crate::state::warn(app, format!("could not focus the sign-in window: {error}"));
    }
}

fn build_window(app: &AppHandle, login_url: Url, slot: &OutcomeSlot, log: &Logger) -> tauri::Result<WebviewWindow> {
    let navigation = slot.clone();
    let popup_log = log.clone();
    let log = log.clone();
    let page_load = slot.clone();
    WebviewWindowBuilder::new(app, LOGIN_WINDOW, WebviewUrl::External(login_url))
        .title(LOGIN_TITLE)
        .inner_size(LOGIN_WIDTH, LOGIN_HEIGHT)
        .center()
        .focused(true)
        // InPrivate: Twitch's session cookies never reach the disk profile the main window
        // uses, so they do not outlive the window or a sign-out, and the next sign-in asks
        // for the account again.
        .incognito(true)
        .scroll_bar_style(crate::window::SCROLL_BARS)
        .on_navigation(move |url| {
            let decision = decide(url);
            let allowed = decision.allows();
            match decision {
                Navigation::Finish(outcome) => navigation.deliver(outcome),
                // The host only: the full address could carry a token in its fragment.
                Navigation::Block { host } if host.is_empty() => {
                    log.info("sign-in window blocked a page without a host")
                }
                Navigation::Block { host } => log.info(format!("sign-in window blocked a page on {host}")),
                Navigation::Allow => {}
            }
            allowed
        })
        // A popup would be a window outside every check here, so none opens. The host is
        // logged, which shows whether Twitch's login wants one.
        .on_new_window(move |url, _features| {
            let host = url.host_str().unwrap_or("no host");
            popup_log.info(format!("sign-in window refused a popup on {host}"));
            NewWindowResponse::Deny
        })
        .on_page_load(move |_window, payload: PageLoadPayload<'_>| {
            if let Navigation::Finish(outcome) = decide(payload.url()) {
                page_load.deliver(outcome);
            }
        })
        .build()
}
