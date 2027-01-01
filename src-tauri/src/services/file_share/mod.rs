//! Sending files from this Mac: the workflow the window drives (#580).
//!
//! Pick, confirm, run, end. [`desk::ShareDesk`] owns every step and the one
//! running share. It reaches the system dialog, the network and the tunnel
//! only through the ports in `crate::file_share`, which are bound in
//! `composition/interfaces.rs`.
//!
//! Invariants: nothing listens until a person starts a confirmed share; a
//! share runs on exactly the files and terms its confirmation named; stopping,
//! expiry, a lost tunnel and quitting each end the listener and the tunnel;
//! the window submits ids and answers, never a path.
//!
//! [`inbox::InboxDesk`] is the other direction (#636): pick a folder, start, end.
//! It takes files from this Mac's private network only and never through a
//! tunnel. The link is its only key, and one inbox runs at a time.

pub mod desk;
pub mod inbox;
#[cfg(all(test, target_os = "macos"))]
mod inbox_tests;
#[cfg(test)]
mod tests;
