//! Sending files from this Mac (#580) and receiving them (#636): the native half the window's workflow
//! drives. The person picks files in a system dialog, each file is opened once
//! and looked at for likely secrets, and one share at a time is served by the
//! listener and the tunnel in `neati_platform::file_share`.
//!
//! No file name, path, token or public address is logged from here.

pub mod inspect;
pub mod picker;
pub mod transport;
