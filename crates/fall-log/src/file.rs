//! The daily log file: `fall-YYYY-MM-DD.log` (local date), lines
//! `<RFC 3339 time> <LEVEL> <message>`, entries at or above a threshold (default INFO;
//! `FALL_LOG_LEVEL` = error, warning, info or call). Files older than 14 days are deleted at
//! start and whenever a new day's file opens, because Fall runs in the tray for weeks. A write
//! failure is reported once to stderr and never stops the app.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{Duration, Local, NaiveDate, SecondsFormat};
use fall_model::{FallError, LogEntry, LogLevel, Result};

/// Days of log files kept.
pub const RETENTION_DAYS: u32 = 14;
/// Environment variable that sets the file threshold.
pub const LEVEL_ENV: &str = "FALL_LOG_LEVEL";

const FILE_PREFIX: &str = "fall-";
const FILE_SUFFIX: &str = ".log";
const DATE_FORMAT: &str = "%Y-%m-%d";

/// Appends lines to the day's file. Owned by the hub's writer thread.
#[derive(Debug)]
pub struct FileSink {
    dir: PathBuf,
    threshold: LogLevel,
    current: Option<(NaiveDate, File)>,
    /// The day the folder was last pruned for, so a file that keeps failing to open does not
    /// list the folder on every line.
    pruned_day: Option<NaiveDate>,
    failure_reported: bool,
}

impl FileSink {
    /// Creates the folder, deletes files past retention.
    pub fn open(dir: &Path, threshold: LogLevel) -> Result<Self> {
        // io::Error's text names no path, so the error stays free of the user's folder name.
        std::fs::create_dir_all(dir)
            .map_err(|error| FallError::Io(format!("the log folder could not be created: {error}")))?;
        let today = Local::now().date_naive();
        prune(dir, today);
        Ok(Self { dir: dir.to_path_buf(), threshold, current: None, pruned_day: Some(today), failure_reported: false })
    }

    /// The lowest level the file keeps.
    pub fn threshold(&self) -> LogLevel {
        self.threshold
    }

    /// Writes one entry when it passes the threshold.
    pub fn write(&mut self, entry: &LogEntry) {
        if entry.level > self.threshold {
            return;
        }
        let day = entry.time.with_timezone(&Local).date_naive();
        if let Err(error) = self.append(day, &format_line(entry)) {
            // Drop the handle so the next line tries to open the file again.
            self.current = None;
            if !self.failure_reported {
                self.failure_reported = true;
                eprintln!("Fall could not write its log file: {error}");
            }
        }
    }

    fn append(&mut self, day: NaiveDate, line: &str) -> std::io::Result<()> {
        let file = match &mut self.current {
            Some((open_day, file)) if *open_day == day => file,
            _ => {
                if self.pruned_day != Some(day) {
                    prune(&self.dir, day);
                    self.pruned_day = Some(day);
                }
                let file = OpenOptions::new().create(true).append(true).open(self.dir.join(file_name(day)))?;
                &mut self.current.insert((day, file)).1
            }
        };
        file.write_all(line.as_bytes())
    }
}

/// `<local RFC 3339 time> <LEVEL> <message>` plus a newline. Control characters inside the
/// message (line breaks, escape sequences) become spaces, so one entry is always one plain line.
fn format_line(entry: &LogEntry) -> String {
    let time = entry.time.with_timezone(&Local).to_rfc3339_opts(SecondsFormat::Millis, false);
    let message: String = entry.message.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    format!("{time} {} {message}\n", entry.level)
}

fn file_name(day: NaiveDate) -> String {
    format!("{FILE_PREFIX}{}{FILE_SUFFIX}", day.format(DATE_FORMAT))
}

fn file_day(name: &str) -> Option<NaiveDate> {
    let date = name.strip_prefix(FILE_PREFIX)?.strip_suffix(FILE_SUFFIX)?;
    NaiveDate::parse_from_str(date, DATE_FORMAT).ok()
}

/// Deletes Fall's log files dated more than [`RETENTION_DAYS`] before `today`. Other files
/// in the folder are left alone. Failures are ignored: an old file that stays is harmless.
fn prune(dir: &Path, today: NaiveDate) {
    let cutoff = today - Duration::days(i64::from(RETENTION_DAYS));
    let Ok(listing) = std::fs::read_dir(dir) else {
        return;
    };
    for item in listing.flatten() {
        let name = item.file_name();
        let expired = name.to_str().and_then(file_day).is_some_and(|day| day < cutoff);
        if expired {
            let _ = std::fs::remove_file(item.path());
        }
    }
}

/// The threshold `raw` (the value of [`LEVEL_ENV`]) names, and a warning when the text names
/// no level, so the app can put that warning into the log itself. Missing or blank text means
/// INFO without a warning.
pub fn parse_threshold(raw: Option<&str>) -> (LogLevel, Option<String>) {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return (LogLevel::Info, None);
    };
    match text.to_ascii_lowercase().as_str() {
        "error" => (LogLevel::Error, None),
        "warn" | "warning" => (LogLevel::Warning, None),
        "info" => (LogLevel::Info, None),
        "call" => (LogLevel::Call, None),
        _ => (
            LogLevel::Info,
            Some(format!(
                "{LEVEL_ENV}={text:?} is not error, warning, info or call, so the log file keeps info, warnings and errors"
            )),
        ),
    }
}
