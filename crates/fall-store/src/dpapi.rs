//! Windows DPAPI: `CryptProtectData` and `CryptUnprotectData`, current-user scope, no UI
//! (`CRYPTPROTECT_UI_FORBIDDEN`), the output freed with `LocalFree`. Only this module has
//! `unsafe`, each block with a SAFETY comment.
//!
//! Error texts name the Windows error only, never the input or output bytes.

use fall_model::Result;

/// Encrypts `plain` for the current Windows user.
pub fn protect(plain: &[u8]) -> Result<Vec<u8>> {
    imp::protect(plain)
}

/// Decrypts what [`protect`] produced. Fails for another user or another machine.
pub fn unprotect(cipher: &[u8]) -> Result<Vec<u8>> {
    imp::unprotect(cipher)
}

#[cfg(windows)]
mod imp {
    use std::ptr;

    use fall_model::{FallError, Result};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    pub(super) fn protect(plain: &[u8]) -> Result<Vec<u8>> {
        let input = input_blob(plain)?;
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() };
        // SAFETY: `input` points at `plain`, which outlives the call. Its `pbData` was cast from
        // a shared slice to `*mut`, which is sound because DPAPI only reads its input. The description, entropy, reserved and prompt pointers may be null. `output` is a
        // valid, zeroed blob that DPAPI fills on success.
        let ok = unsafe {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(FallError::Crypto(format!(
                "Windows refused to encrypt it ({})",
                std::io::Error::last_os_error()
            )));
        }
        Ok(take_output(output, false))
    }

    pub(super) fn unprotect(cipher: &[u8]) -> Result<Vec<u8>> {
        let input = input_blob(cipher)?;
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() };
        // SAFETY: as in `protect`. The description out-pointer is null, so DPAPI allocates
        // nothing for it and there is nothing extra to free.
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(FallError::Crypto(format!(
                "Windows refused to decrypt it ({})",
                std::io::Error::last_os_error()
            )));
        }
        Ok(take_output(output, true))
    }

    fn input_blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
        let length = u32::try_from(bytes.len()).map_err(|_| FallError::Crypto("the data is too large".to_owned()))?;
        // DPAPI takes the input through a `*mut` field but never writes to it.
        Ok(CRYPT_INTEGER_BLOB { cbData: length, pbData: bytes.as_ptr().cast_mut() })
    }

    /// Copies DPAPI's output into a `Vec` and frees the buffer. With `wipe`, DPAPI's buffer is
    /// zeroed before it is freed. The decrypted token's copy becomes the buffer of an
    /// `AccessToken`, which wipes it on drop.
    fn take_output(output: CRYPT_INTEGER_BLOB, wipe: bool) -> Vec<u8> {
        if output.pbData.is_null() {
            return Vec::new();
        }
        let length = output.cbData as usize;
        // SAFETY: after a successful call `pbData` points at `cbData` bytes that DPAPI
        // allocated with LocalAlloc and that nothing else references.
        let bytes = unsafe { std::slice::from_raw_parts(output.pbData, length) }.to_vec();
        if wipe {
            // SAFETY: the same `length` bytes as above, still allocated and not shared.
            unsafe { ptr::write_bytes(output.pbData, 0, length) };
        }
        // SAFETY: the buffer came from LocalAlloc inside DPAPI and is freed exactly once here.
        // LocalFree's return value only reports a failure to free, which leaves nothing to do.
        unsafe { LocalFree(output.pbData.cast()) };
        bytes
    }
}

#[cfg(not(windows))]
mod imp {
    use fall_model::{FallError, Result};

    pub(super) fn protect(_plain: &[u8]) -> Result<Vec<u8>> {
        Err(unavailable())
    }

    pub(super) fn unprotect(_cipher: &[u8]) -> Result<Vec<u8>> {
        Err(unavailable())
    }

    fn unavailable() -> FallError {
        FallError::Crypto("Windows DPAPI is only available on Windows".to_owned())
    }
}
