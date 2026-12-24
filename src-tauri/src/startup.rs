//! A message box for a window that did not open, at the start or later from the tray. A release
//! build has no console, so without the box nothing would show on the screen.

/// The sentence the box shows for an error from the Tauri builder or the setup hook.
pub fn failure_text(error: &impl std::fmt::Display) -> String {
    format!("Fall could not start.\n\n{error}")
}

/// The sentence for a window that did not open again. The miner is not touched by it.
pub fn window_failure_text(error: &impl std::fmt::Display) -> String {
    format!("Fall could not open its window. It goes on mining in the tray.\n\n{error}")
}

/// Shows `message` in a native error box and returns once it is closed. Also printed to
/// stderr, which a debug build still has.
pub fn show_failure(message: &str) {
    eprintln!("{message}");
    #[cfg(windows)]
    message_box(message);
}

#[cfg(windows)]
fn message_box(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};

    let text = wide(message);
    let caption = wide("Fall");
    // SAFETY: both pointers point at NUL-terminated UTF-16 buffers that outlive the call, and
    // a null owner window is allowed.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
    }
}

/// UTF-16 with the closing NUL the Windows API expects.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
