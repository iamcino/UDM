//! OS adapters for UDM.
//!
//! The Native Messaging bridge stays in the `udm-host` binary and does not
//! call this library. `udm` and `udm-cli` can call [`installed_zone`] later,
//! when a schedule is saved.

mod zone;

pub use zone::{installed_zone, InstalledZone, ZoneCapture, ZoneError};
