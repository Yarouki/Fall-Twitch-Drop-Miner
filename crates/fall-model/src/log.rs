//! Log levels, the entry shape the UI reads, and the handle every crate logs through.
//!
//! The ring buffer and the log file live in `fall-log`. A log line never contains a token.

use std::fmt;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Levels the UI expects, most severe first. `Ord` follows that order, so a threshold
/// keeps every entry with `level <= threshold`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogLevel {
    Error,
    Warning,
    Info,
    /// Per-beat detail.
    Call,
}

impl LogLevel {
    /// The level as the UI and the log file write it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warning => "WARNING",
            Self::Info => "INFO",
            Self::Call => "CALL",
        }
    }
}

impl fmt::Display for LogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One log line as the UI reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    /// Strictly increasing, starting at 1.
    pub id: i64,
    pub time: DateTime<Utc>,
    pub level: LogLevel,
    pub message: String,
}

/// Where log lines go. Implementations must never block the caller.
pub trait LogSink: Send + Sync {
    fn write(&self, level: LogLevel, message: String);
}

/// A cheap, cloneable logging handle.
#[derive(Clone)]
pub struct Logger {
    sink: Arc<dyn LogSink>,
}

impl Logger {
    pub fn new(sink: Arc<dyn LogSink>) -> Self {
        Self { sink }
    }

    pub fn log(&self, level: LogLevel, message: impl Into<String>) {
        self.sink.write(level, message.into());
    }

    pub fn error(&self, message: impl Into<String>) {
        self.log(LogLevel::Error, message);
    }

    pub fn warn(&self, message: impl Into<String>) {
        self.log(LogLevel::Warning, message);
    }

    pub fn info(&self, message: impl Into<String>) {
        self.log(LogLevel::Info, message);
    }

    pub fn call(&self, message: impl Into<String>) {
        self.log(LogLevel::Call, message);
    }
}

impl fmt::Debug for Logger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Logger")
    }
}
