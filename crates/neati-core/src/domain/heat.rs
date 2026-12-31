//! Whether this Mac is too hot, in the system's own words (#624).

use serde::{Deserialize, Serialize};

/// How much heat holds this Mac back, as the operating system judges it.
///
/// This is not a temperature. A chip may run warm for hours without a problem,
/// so a number of degrees is never turned into one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum HeatLevel {
    /// Nothing is held back.
    Normal,
    /// Background work may be held back.
    Warm,
    /// The system slows work down to cool the machine.
    Hot,
    /// The system slows work down a lot.
    Critical,
}
