//! The operating-system half of sending files (#580): files held open, a
//! private network address, a bounded listener and the tunnel process.
//!
//! The rules (what a request may name, which bytes it may have, how a download
//! counts) are `neati_core::domain::share`. Nothing here logs: an error value
//! never carries a name, a path, a token or an address, and the caller decides
//! what to record.

pub mod files;
pub mod listener;
pub mod network;
#[cfg(unix)]
pub mod tunnel;

pub use files::{OpenRefusal, PickedFile};
pub use listener::{ListenerEnd, ShareListener, ShareOffer, ShareProgress};
pub use network::private_address;
#[cfg(unix)]
pub use tunnel::{Tunnel, TunnelError};
