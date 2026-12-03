//! IDM-parity presentation models (0.4.0). Pure Rust, no Slint dependency,
//! so the stable-id/comparator/persistence and intake logic is unit-testable
//! in both GUI compile modes. The display models never touch engine order,
//! admission or routing; they only project the already-admitted task list.
//! The intake models (draft, clipboard) build reviewed requests but never
//! touch the network themselves.

pub mod batch;
pub mod clipboard;
pub mod columns;
pub mod commands;
pub mod detail_book;
pub mod draft;
