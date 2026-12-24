//! Hearing about a new taskbar button. Windows keeps the progress with the button, and the
//! button goes when the window hides to the tray or Explorer restarts. It tells the window with
//! a message once the next button is there; before that a progress would be lost.

use tauri::WebviewWindow;
use tokio::sync::Notify;

static BUTTON_CREATED: Notify = Notify::const_new();

/// Returns when the window got a new taskbar button. Several in a row count as one.
pub async fn button_created() {
    BUTTON_CREATED.notified().await;
}

/// Listens for the taskbar button message of `window`. Runs on the main thread, which owns the
/// window.
#[cfg(windows)]
pub fn listen(window: &WebviewWindow) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;

    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    // SAFETY: the handle belongs to a live window of this thread, `on_message` has the
    // signature Windows calls and stays valid as long as the program runs.
    let listening = unsafe { SetWindowSubclass(hwnd.0.cast(), Some(on_message), SUBCLASS_ID, 0) };
    if listening == 0 {
        return Err("Windows refused the window hook".to_owned());
    }
    // The first button may have been there before the hook.
    BUTTON_CREATED.notify_one();
    Ok(())
}

#[cfg(not(windows))]
pub fn listen(_window: &WebviewWindow) -> Result<(), String> {
    Ok(())
}

/// Tells this hook apart from the ones the window library installs. Any number will do, since
/// Windows pairs it with the function.
#[cfg(windows)]
const SUBCLASS_ID: usize = 1;

/// The number Windows gave the message `TaskbarButtonCreated` for this session.
#[cfg(windows)]
fn button_message() -> u32 {
    use std::sync::LazyLock;

    use windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;

    static MESSAGE: LazyLock<u32> = LazyLock::new(|| {
        // SAFETY: the name is a NUL-terminated UTF-16 literal.
        unsafe { RegisterWindowMessageW(windows_sys::w!("TaskbarButtonCreated")) }
    });
    *MESSAGE
}

/// Sees every message of the main window and passes all of them on.
#[cfg(windows)]
unsafe extern "system" fn on_message(
    hwnd: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
    id: usize,
    _data: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_NCDESTROY;

    // A failed registration gives 0, which is WM_NULL and never the button message.
    if message != 0 && message == button_message() {
        BUTTON_CREATED.notify_one();
    }
    // SAFETY: Windows calls this on the window's thread with a live handle and the message's own
    // arguments, which go on unchanged. The hook has to go before the window does, and
    // WM_NCDESTROY is the last message the window gets.
    unsafe {
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(on_message), id);
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}
