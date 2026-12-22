//! Pure functions from Twitch JSON answers to `fall-model` types.
//!
//! Every input is the `data` object of one GraphQL operation (not the `[{"data": ...}]`
//! envelope), the body of an HTTP answer, or a playlist text. Nothing here does I/O, reads
//! the clock or logs: callers pass `now` where a rule needs it.

pub mod campaign;
pub mod directory;
pub mod drops;
pub mod follows;
pub mod game;
pub mod hls;
pub mod inventory;
pub mod merge;
pub mod playback;
pub mod points;
pub mod search;
pub mod spade;
pub mod stream;
pub mod time;
pub mod validate;
pub mod value;

pub use inventory::{ClaimedBenefits, claimed_benefits, detail_campaign_ids, parse_inventory};
