//! Tells the page whether a person can see the main window. WebView2 goes on drawing a minimised
//! window and one that lies completely under others, a game for example, at the full rate of the
//! screen. The page stops what runs all the time while nobody sees it (`ui/src/lib/seen.ts`).

use std::time::Duration;

use tauri::{Emitter, Manager, WebviewWindow};

use crate::state;

/// The event the page listens to, with true or false.
const EVENT: &str = "seen";
/// How often Fall looks. A window that comes back moves again within this time.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// After this many looks, ten seconds, the page hears again that nobody sees it. It may have
/// missed the first time: it was still loading, or it had just been picked and covered again.
const REMIND_AFTER: u32 = 20;

/// Whether the page has to hear what this look found. `told` is what it heard last, `quiet` how
/// many looks ago.
fn must_tell(seen: bool, told: bool, quiet: u32) -> bool {
    seen != told || (!seen && quiet >= REMIND_AFTER)
}

/// A rectangle on the desktop in pixels. The right and the lower edge lie outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Area {
    fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// What is left of this area under `cover`: up to four pieces that do not overlap.
    fn without(self, cover: Self) -> impl Iterator<Item = Self> {
        let shared = Self {
            left: self.left.max(cover.left),
            top: self.top.max(cover.top),
            right: self.right.min(cover.right),
            bottom: self.bottom.min(cover.bottom),
        };
        let pieces = if shared.is_empty() {
            [Some(self), None, None, None]
        } else {
            [
                Some(Self { bottom: shared.top, ..self }),
                Some(Self { top: shared.bottom, ..self }),
                Some(Self { top: shared.top, bottom: shared.bottom, right: shared.left, ..self }),
                Some(Self { top: shared.top, bottom: shared.bottom, left: shared.right, ..self }),
            ]
        };
        pieces.into_iter().flatten().filter(|piece| !piece.is_empty())
    }
}

/// Whether any pixel of `window` that lies on one of the `screens` is left under `covers`.
fn shows(window: Area, screens: &[Area], covers: impl IntoIterator<Item = Area>) -> bool {
    let mut left: Vec<Area> = screens
        .iter()
        .map(|screen| Area {
            left: window.left.max(screen.left),
            top: window.top.max(screen.top),
            right: window.right.min(screen.right),
            bottom: window.bottom.min(screen.bottom),
        })
        .filter(|part| !part.is_empty())
        .collect();
    for cover in covers {
        if left.is_empty() {
            return false;
        }
        left = left.into_iter().flat_map(|part| part.without(cover)).collect();
    }
    !left.is_empty()
}

/// Looks at `window` until it is gone and tells its page every change.
pub fn follow(window: WebviewWindow) {
    tauri::async_runtime::spawn(async move {
        // It stays the same for the life of the window.
        let Ok(handle) = window.hwnd().map(|handle| handle.0 as isize) else { return };
        // The page starts out as seen.
        let mut told = true;
        let mut quiet = 0;
        let mut failing = false;
        let mut ticks = tokio::time::interval(LOOK_EVERY);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticks.tick().await;
            let Some(seen) = desktop::sees(handle) else { return };
            quiet += 1;
            if !must_tell(seen, told, quiet) {
                // Only a page nobody sees is reminded, so the count means nothing before that.
                quiet = if seen { 0 } else { quiet };
                continue;
            }
            match window.emit_to(window.label(), EVENT, seen) {
                Ok(()) => (told, quiet, failing) = (seen, 0, false),
                Err(error) if !failing => {
                    failing = true;
                    state::warn(window.app_handle(), format!("could not tell the page whether it is seen: {error}"));
                }
                Err(_) => {}
            }
        }
    });
}

/// What Windows knows about the desktop. Reading only.
#[cfg(windows)]
mod desktop {
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetWindowRgnBox, HDC, HMONITOR, RGN_ERROR};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GW_HWNDPREV, GWL_EXSTYLE, GetLayeredWindowAttributes, GetWindow, GetWindowLongPtrW, IsIconic, IsWindow,
        IsWindowVisible, LWA_ALPHA, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };

    use super::{Area, shows};

    /// More windows above ours than any desktop has. The order can change while it is read, so the
    /// walk needs an end of its own.
    const MOST_WINDOWS: usize = 4096;

    /// Whether a person can see the window, or `None` once it is gone.
    pub fn sees(window: isize) -> Option<bool> {
        let window = window as HWND;
        // SAFETY: each call takes a window handle by value and only reads. Windows answers for a
        // handle that has become invalid with a failure, which ends the look below.
        unsafe {
            if IsWindow(window) == 0 {
                return None;
            }
            if IsWindowVisible(window) == 0 || IsIconic(window) != 0 || cloaked(window) {
                return Some(false);
            }
        }
        // A window whose place cannot be read counts as seen: a wrong guess may cost power, never a
        // picture that stands still in front of somebody.
        let Some(place) = frame(window) else { return Some(true) };
        Some(shows(place, &screens(), above(window).filter(|other| hides(*other)).filter_map(frame)))
    }

    /// The windows that lie above `window`, the nearest first.
    fn above(window: HWND) -> impl Iterator<Item = HWND> {
        // SAFETY: as in `sees`. A null handle ends the walk.
        let next = |from: HWND| Some(unsafe { GetWindow(from, GW_HWNDPREV) }).filter(|other| !other.is_null());
        std::iter::successors(next(window), move |from| next(*from)).take(MOST_WINDOWS)
    }

    /// Whether `window` is there and nothing can be seen through it.
    fn hides(window: HWND) -> bool {
        // SAFETY: as in `sees`. `shape` lives on this stack for the length of the call.
        unsafe {
            let mut shape = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            IsWindowVisible(window) != 0
                && IsIconic(window) == 0
                && is_solid(GetWindowLongPtrW(window, GWL_EXSTYLE) as u32, opacity(window))
                && GetWindowRgnBox(window, &mut shape) == RGN_ERROR
                && !cloaked(window)
        }
    }

    /// Whether a window with this extended style is one no pixel shines through. Windows does not
    /// tell which pixels of a layered window, or of one that is drawn without a bitmap of its own,
    /// are see-through. Chrome and Electron programs are such windows and are solid; overlays are
    /// too and are not, but those stay on top of everything, let the mouse through or have no full
    /// `opacity`. A terminal with a see-through background is taken for solid.
    pub(super) fn is_solid(style: u32, opacity: Option<u8>) -> bool {
        if style & WS_EX_TRANSPARENT != 0 {
            return false;
        }
        let layered = style & WS_EX_LAYERED != 0;
        let doubtful = layered || style & WS_EX_NOREDIRECTIONBITMAP != 0;
        !doubtful || (style & WS_EX_TOPMOST == 0 && (!layered || opacity == Some(u8::MAX)))
    }

    /// The opacity a layered window has as a whole; `None` without one, or with a colour that is
    /// cut out.
    fn opacity(window: HWND) -> Option<u8> {
        let (mut alpha, mut kind) = (0, 0);
        // SAFETY: both pointers live on this stack for the length of the call, and the colour may
        // be left out.
        let known = unsafe { GetLayeredWindowAttributes(window, std::ptr::null_mut(), &mut alpha, &mut kind) };
        (known != 0 && kind == LWA_ALPHA).then_some(alpha)
    }

    /// On another virtual desktop, or a Store app that sleeps.
    fn cloaked(window: HWND) -> bool {
        let mut value = 0u32;
        attribute(window, DWMWA_CLOAKED as u32, &mut value) && value != 0
    }

    /// The window without the invisible border Windows adds for the mouse.
    fn frame(window: HWND) -> Option<Area> {
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        attribute(window, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut rect).then(|| area(&rect))
    }

    /// Reads one attribute of the window manager into `value`; false when it has none.
    fn attribute<T>(window: HWND, which: u32, value: &mut T) -> bool {
        // SAFETY: the pointer and the size describe `value`, which outlives the call, and both
        // callers pass the plain type Windows documents for the attribute.
        let answer =
            unsafe { DwmGetWindowAttribute(window, which, (value as *mut T).cast::<c_void>(), size_of::<T>() as u32) };
        answer == 0
    }

    fn area(rect: &RECT) -> Area {
        Area { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom }
    }

    fn screens() -> Vec<Area> {
        unsafe extern "system" fn add(_: HMONITOR, _: HDC, rect: *mut RECT, list: LPARAM) -> windows_sys::core::BOOL {
            // SAFETY: Windows calls this only during `EnumDisplayMonitors` below, with a valid
            // rectangle and the list that call was given.
            unsafe { (*(list as *mut Vec<Area>)).push(area(&*rect)) };
            1
        }
        let mut list: Vec<Area> = Vec::new();
        // SAFETY: `list` outlives the call, which runs `add` on this thread before it returns.
        unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(add), &raw mut list as LPARAM) };
        list
    }
}

#[cfg(not(windows))]
mod desktop {
    pub fn sees(_: isize) -> Option<bool> {
        Some(true)
    }
}
