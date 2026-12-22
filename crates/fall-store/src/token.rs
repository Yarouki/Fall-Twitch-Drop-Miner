//! The one token row, encrypted with DPAPI. The plain token exists only in memory.

use chrono::{DateTime, Utc};
use fall_model::store::StoredToken;
use fall_model::{AccessToken, FallError, Result};
use rusqlite::{Connection, OptionalExtension, params};

use crate::convert::{sql_error, time_column, time_text};
use crate::dpapi;

pub fn load(connection: &Connection) -> Result<Option<StoredToken>> {
    let row = connection
        .query_row("SELECT ciphertext, updated_at FROM token WHERE id = 1", [], |row| {
            Ok((row.get::<_, Vec<u8>>(0)?, time_column(row, 1)?))
        })
        .optional()
        .map_err(sql_error)?;
    let Some((cipher, updated_at)) = row else {
        return Ok(None);
    };
    let plain = dpapi::unprotect(&cipher)?;
    // The error names neither the bytes nor their position: either could leak the token.
    let text = String::from_utf8(plain).map_err(|_| FallError::Crypto("the decrypted token is not text".to_owned()))?;
    Ok(Some(StoredToken { token: AccessToken::new(text), updated_at }))
}

pub fn save(connection: &mut Connection, token: &AccessToken, at: DateTime<Utc>) -> Result<()> {
    let cipher = dpapi::protect(token.expose().as_bytes())?;
    connection
        .execute(
            "INSERT INTO token (id, ciphertext, updated_at) VALUES (1, ?1, ?2)
             ON CONFLICT(id) DO UPDATE SET ciphertext = excluded.ciphertext, updated_at = excluded.updated_at",
            params![cipher, time_text(at)],
        )
        .map_err(sql_error)?;
    Ok(())
}

pub fn delete(connection: &mut Connection) -> Result<()> {
    connection.execute("DELETE FROM token WHERE id = 1", []).map_err(sql_error)?;
    Ok(())
}
