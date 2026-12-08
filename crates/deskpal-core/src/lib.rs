//! DeskPal domain core: shared models, input validation and the internal event bus.
//! Kept free of Tauri and SQLite so it can be unit-tested and reused by every crate.

pub mod audio;
pub mod events;
pub mod export;
pub mod hotkeys;
pub mod i18n;
pub mod models;
pub mod pack;
pub mod persona;
pub mod rules;
pub mod scheduler;
pub mod snap;
pub mod social;
pub mod validation;

pub use events::{DomainEvent, EventBus};
pub use validation::ValidationError;
