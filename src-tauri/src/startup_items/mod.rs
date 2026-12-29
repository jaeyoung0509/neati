//! What opens at login (#611): reading launchd's folders and answering for
//! each item whose it is and whether it is on.
//!
//! Reading is all that happens here. The service in
//! `services::startup_items` owns turning an item off or on and removing a
//! leftover. macOS keeps its own "Open at Login" list where only an
//! administrator can read it, so this inventory never claims to be complete.

pub mod definition;
pub mod inventory;
pub mod launchd;
pub mod signer;
