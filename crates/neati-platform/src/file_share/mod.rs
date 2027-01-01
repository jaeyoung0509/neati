//! The operating-system half of sending files (#580) and receiving them
//! (#636): files and one folder held open, a private network address, bounded
//! listeners and the tunnel process.
//!
//! The rules (what a request may name, which bytes it may have, how a download
//! counts) are `neati_core::domain::share`. Nothing here logs: an error value
//! never carries a name, a path, a token or an address, and the caller decides
//! what to record.

pub mod files;
pub mod inbox;
#[cfg(target_os = "macos")]
pub mod inbox_folder;
#[cfg(not(target_os = "macos"))]
#[path = "inbox_folder_unavailable.rs"]
pub mod inbox_folder;
pub mod listener;
pub mod network;
mod serving;
#[cfg(unix)]
pub mod tunnel;

pub use files::{OpenRefusal, PickedFile};
pub use inbox::{FolderRefusal, InboxListener, InboxProgress, ReceivedFile};
pub use inbox_folder::InboxFolder;
pub use listener::{ShareListener, ShareOffer, ShareProgress};
pub use network::private_address;
pub use serving::ListenerEnd;
#[cfg(unix)]
pub use tunnel::{Tunnel, TunnelError};
