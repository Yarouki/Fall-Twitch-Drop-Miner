//! JSON shapes the Tauri commands return. Field names match the types in `ui/src/lib/api.ts`
//! exactly (snake_case, arrays never null). The engine fills them in `fall-engine::views`.

pub mod miner;
pub mod points;
pub mod statistics;

pub use miner::*;
pub use points::*;
pub use statistics::*;
