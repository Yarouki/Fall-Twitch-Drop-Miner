//! Opening the database and running blocking work off the async runtime.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use fall_model::{FallError, Result};
use rusqlite::Connection;

use crate::convert::{open_error, sql_error};
use crate::migrations;

/// How long SQLite waits for a lock held by another connection.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
/// How long one store call may take before the caller gets an error.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);

/// When SQLite waits until the disk has really written.
#[derive(Debug, Clone, Copy)]
enum Sync {
    /// With every checkpoint only, some times a day. The file stays whole whatever happens, but a
    /// power cut can take back the last writes. A crash of Fall takes back nothing.
    Checkpoint,
    /// With every write as well.
    EveryWrite,
}

fn wait_for_disk(connection: &Connection, sync: Sync) -> rusqlite::Result<()> {
    let value = match sync {
        Sync::Checkpoint => "NORMAL",
        Sync::EveryWrite => "FULL",
    };
    connection.pragma_update(None, "synchronous", value)
}

/// One connection behind a mutex. SQLite in WAL mode with `busy_timeout = 5000`,
/// `foreign_keys = ON` and `synchronous = NORMAL`: waiting for the disk after every write took
/// longer than [`CALL_TIMEOUT`] while other programs kept the disk busy, and held up the calls
/// behind it.
#[derive(Debug, Clone)]
pub struct Db {
    connection: Arc<Mutex<Connection>>,
}

impl Db {
    /// Opens (creating) the file, sets the pragmas and migrates.
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path).map_err(open_error)?)
    }

    fn prepare(mut connection: Connection) -> Result<Self> {
        connection.busy_timeout(BUSY_TIMEOUT).map_err(sql_error)?;
        connection.pragma_update(None, "foreign_keys", true).map_err(sql_error)?;
        // A deleted token row leaves no ciphertext behind in free pages.
        connection.pragma_update(None, "secure_delete", true).map_err(sql_error)?;
        // The pragma answers with the mode it switched to; an in-memory database stays "memory".
        let _mode: String =
            connection.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0)).map_err(sql_error)?;
        migrations::migrate(&mut connection)?;
        wait_for_disk(&connection, Sync::Checkpoint).map_err(sql_error)?;
        Ok(Self { connection: Arc::new(Mutex::new(connection)) })
    }

    /// Runs `work` on the blocking pool with the connection locked. Maps rusqlite and join
    /// errors to `FallError::Store`.
    pub async fn call<T, F>(&self, work: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    {
        self.call_within(CALL_TIMEOUT, work).await
    }

    /// [`Db::call`] for a write that has to survive a power cut: the disk has it before this
    /// returns.
    pub async fn call_durable<T, F>(&self, work: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    {
        self.call(move |connection| {
            wait_for_disk(connection, Sync::EveryWrite).map_err(sql_error)?;
            let result = work(connection);
            // A connection that stays strict is only slower, so this is no reason to call a write
            // that went through a failure.
            let _ = wait_for_disk(connection, Sync::Checkpoint);
            result
        })
        .await
    }

    /// [`Db::call`] with an explicit time limit. When the limit passes, the caller gets an
    /// error at once. Work still waiting for the connection is then skipped, so a timed-out
    /// write does not land later. Work that already started finishes, because SQLite cannot
    /// be stopped halfway through a statement, so a timeout error does not prove that nothing
    /// was written.
    pub(crate) async fn call_within<T, F>(&self, limit: Duration, work: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    {
        let connection = Arc::clone(&self.connection);
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancelled_in_task = Arc::clone(&cancelled);
        let task = tokio::task::spawn_blocking(move || {
            // A panic inside `work` unwinds through any open rusqlite transaction, which rolls
            // back on drop, so a poisoned lock still guards a consistent connection.
            let mut guard = connection.lock().unwrap_or_else(PoisonError::into_inner);
            if cancelled_in_task.load(Ordering::Acquire) {
                return Err(FallError::Cancelled);
            }
            work(&mut guard)
        });
        match tokio::time::timeout(limit, task).await {
            Ok(Ok(result)) => result,
            Ok(Err(error)) => Err(FallError::Store(format!("a database call stopped unexpectedly: {error}"))),
            Err(_) => {
                cancelled.store(true, Ordering::Release);
                Err(FallError::Store(format!("a database call did not finish within {} seconds", limit.as_secs_f32())))
            }
        }
    }
}
