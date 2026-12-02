//! IDM-parity presentation models (0.4.0). Pure Rust, no Slint dependency,
//! so the stable-id/comparator/persistence logic is unit-testable in both
//! GUI compile modes. These models never touch engine order, admission or
//! routing; they only project the already-admitted task list for display.

pub mod columns;
pub mod commands;
pub mod detail_book;
pub mod draft;
