//! Fall's log: a ring buffer the UI reads (`get_logs`, `subscribe_logs`) and a daily file in
//! `%APPDATA%\Fall\logs`. [`LogHub`] implements `fall_model::LogSink`; every crate logs through
//! a `fall_model::Logger` built on it. Writing never blocks: a slow subscriber loses entries,
//! never the engine's time.

pub mod buffer;
pub mod file;
pub mod hub;

pub use buffer::LogBuffer;
pub use file::FileSink;
pub use hub::LogHub;
