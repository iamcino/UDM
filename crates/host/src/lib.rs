//! OS adapters for UDM.
//!
//! The Native Messaging bridge stays in the `UDM-host` binary and does not
//! call this library. `UDM` and `UDM-cli` can call [`installed_zone`] later,
//! when a schedule is saved.

pub mod autostart;
mod elevation;
pub mod reg;
pub mod scope;
mod zone;

pub use zone::{installed_zone, InstalledZone, ZoneCapture, ZoneError};
