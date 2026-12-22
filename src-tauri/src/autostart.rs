//! "Start Fall with Windows": one value under the current user's Run key. The registry is the
//! only record of the choice, so the toggle stays true to it when the value is removed by hand
//! or the exe moves.

use std::path::Path;

use fall_store::name_for;

/// The argument the Run value passes, so a start at sign-in opens in the tray.
pub const AUTOSTART_ARG: &str = "--autostart";
/// Key under `HKEY_CURRENT_USER` that Windows reads at sign-in.
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// The Run value for `exe`: the path in quotes, since it may hold spaces, then the argument.
pub fn run_value(exe: &Path) -> String {
    format!("\"{}\" {AUTOSTART_ARG}", exe.display())
}

/// Whether this process was started by the Run value.
pub fn started_by_autostart(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == AUTOSTART_ARG)
}

/// Whether a stored Run value starts `exe`. Windows paths ignore case.
fn starts(stored: Option<&str>, exe: &Path) -> bool {
    stored.is_some_and(|value| value.eq_ignore_ascii_case(&run_value(exe)))
}

/// Whether the Run value of the app with `identifier` starts the running exe. The value has the
/// same name as the data folder, so a test build never touches the entry of the real Fall.
pub fn is_enabled(identifier: &str) -> Result<bool, String> {
    let exe = current_exe()?;
    Ok(starts(registry::read(RUN_KEY, name_for(identifier))?.as_deref(), &exe))
}

/// Writes the Run value for the running exe, or removes it.
pub fn set_enabled(identifier: &str, enabled: bool) -> Result<(), String> {
    if enabled {
        registry::write(RUN_KEY, name_for(identifier), &run_value(&current_exe()?))
    } else {
        registry::delete(RUN_KEY, name_for(identifier))
    }
}

fn current_exe() -> Result<std::path::PathBuf, String> {
    std::env::current_exe().map_err(|error| format!("Fall could not find its own program file: {error}"))
}

#[cfg(windows)]
mod registry {
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, ERROR_UNSUPPORTED_TYPE, WIN32_ERROR,
    };
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    };

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn failed(action: &str, code: WIN32_ERROR) -> String {
        format!("Windows refused to {action} the startup entry (error {code})")
    }

    /// How often a read starts over when the value grew between asking its size and reading it.
    const READ_TRIES: usize = 3;

    /// The text of a string value, or `None` when it does not exist or is not a string (a value
    /// edited by hand reads as off, and turning the toggle on overwrites it).
    pub fn read(key: &str, name: &str) -> Result<Option<String>, String> {
        let (key, name) = (wide(key), wide(name));
        for _ in 0..READ_TRIES {
            let mut bytes = 0u32;
            // SAFETY: both names are NUL-terminated and outlive the call; a null buffer asks
            // only for the size, which Windows writes into `bytes`.
            let code = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut bytes,
                )
            };
            if code != ERROR_SUCCESS {
                return absent_or_failed(code);
            }
            let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
            // SAFETY: `buffer` holds at least `bytes` bytes and outlives the call.
            let code = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    buffer.as_mut_ptr().cast::<c_void>(),
                    &mut bytes,
                )
            };
            match code {
                ERROR_SUCCESS => {
                    let text = String::from_utf16_lossy(&buffer);
                    return Ok(Some(text.trim_end_matches('\0').to_owned()));
                }
                ERROR_MORE_DATA => continue,
                other => return absent_or_failed(other),
            }
        }
        Err(failed("read", ERROR_MORE_DATA))
    }

    fn absent_or_failed(code: WIN32_ERROR) -> Result<Option<String>, String> {
        if code == ERROR_FILE_NOT_FOUND || code == ERROR_UNSUPPORTED_TYPE {
            Ok(None)
        } else {
            Err(failed("read", code))
        }
    }

    /// Writes a string value, creating the key when it is missing.
    pub fn write(key: &str, name: &str, value: &str) -> Result<(), String> {
        let (key, name, data) = (wide(key), wide(name), wide(value));
        let bytes = u32::try_from(data.len() * 2).map_err(|_| "the startup entry is too long".to_owned())?;
        // SAFETY: the three buffers are NUL-terminated, outlive the call, and `bytes` is the
        // size of `data` including its NUL, as REG_SZ requires.
        let code = unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, data.as_ptr().cast(), bytes)
        };
        if code == ERROR_SUCCESS { Ok(()) } else { Err(failed("write", code)) }
    }

    /// Deletes a value; one that is already gone is not an error.
    pub fn delete(key: &str, name: &str) -> Result<(), String> {
        let (key, name) = (wide(key), wide(name));
        // SAFETY: both names are NUL-terminated and outlive the call.
        let code = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        if code == ERROR_SUCCESS || code == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(failed("remove", code)) }
    }
}

#[cfg(not(windows))]
mod registry {
    const UNSUPPORTED: &str = "Starting with the system is only available on Windows";

    pub fn read(_key: &str, _name: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    pub fn write(_key: &str, _name: &str, _value: &str) -> Result<(), String> {
        Err(UNSUPPORTED.to_owned())
    }

    pub fn delete(_key: &str, _name: &str) -> Result<(), String> {
        Ok(())
    }
}
