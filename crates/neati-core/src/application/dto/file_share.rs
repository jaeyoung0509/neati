//! A share (#580) and an inbox (#636) as the window sees them.
//!
//! File names cross, paths never do, and a likely secret crosses as a kind and
//! a count. The link itself crosses once a share runs, because the person has
//! to send it.

use crate::domain::share::{ShareEnd, ShareTerms};
use serde::{Deserialize, Serialize};

/// Why a file deserves a second look before it is shared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ShareFileWarning {
    /// The name is one that usually holds a key, a token or a password.
    pub credential_name: bool,
    /// Likely secrets found in the content; never their values.
    pub likely_secrets: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ShareFile {
    pub name: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub size_bytes: u64,
    /// `None` when nothing was noticed.
    pub warning: Option<ShareFileWarning>,
    /// The file is longer than the part that was checked for secrets.
    pub partly_checked: bool,
}

/// A picked entry that cannot be shared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ShareRefusedFile {
    pub name: String,
    pub reason: String,
}

/// Files the person picked, held open by the backend behind an id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ShareSelection {
    #[specta(type = String)]
    pub id: uuid::Uuid,
    pub files: Vec<ShareFile>,
    pub refused: Vec<ShareRefusedFile>,
}

/// Exactly what starting would do. The id starts it once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ShareConfirmation {
    #[specta(type = String)]
    pub id: uuid::Uuid,
    pub terms: ShareTerms,
    pub files: Vec<ShareFile>,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub total_bytes: u64,
    /// Starting needs the person to accept the warnings.
    pub needs_secret_consent: bool,
}

/// One file of the running share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SharedFileProgress {
    pub name: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub size_bytes: u64,
    /// Downloads begun, out of the terms' limit.
    pub started: u32,
    /// Requests that sent the file through to its end. The recipient may
    /// still have lost the last part on the way.
    pub completed: u32,
    /// The file on disk changed, so it is no longer handed out.
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ActiveShare {
    pub terms: ShareTerms,
    pub url: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub seconds_left: u64,
    pub files: Vec<SharedFileProgress>,
    /// Transfers running right now.
    pub transfers: u32,
}

/// What can be shared from here, and what is shared now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct FileShareStatus {
    /// `cloudflared` was found, so a public share can be offered.
    pub tunnel_available: bool,
    /// The command that installs it, for the person to run.
    pub tunnel_install_command: String,
    /// This Mac's address on its private network, when it has one.
    pub local_address: Option<String>,
    /// A share is being started.
    pub starting: bool,
    pub active: Option<ActiveShare>,
    /// Why the last share ended, until another one starts.
    pub last_end: Option<ShareEnd>,
}

/// The folder the person picked for received files (#636), held open behind an
/// id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct InboxSelection {
    #[specta(type = String)]
    pub id: uuid::Uuid,
    /// The folder in words, for the person who picked it.
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct InboxFile {
    /// The name it has in the folder.
    pub name: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub size_bytes: u64,
}

/// An inbox that takes files right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ActiveInbox {
    pub url: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub seconds_left: u64,
    pub folder: String,
    /// Files that arrived whole, oldest first.
    pub files: Vec<InboxFile>,
    /// Uploads running right now.
    pub arriving: u32,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub arriving_bytes: u64,
    /// Bytes of those uploads that are here already.
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub arrived_bytes: u64,
}

/// What the last inbox took in, until another one starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EndedInbox {
    pub end: ShareEnd,
    pub folder: String,
    pub files: Vec<InboxFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct FileInboxStatus {
    /// This Mac's address on its private network, when it has one.
    pub local_address: Option<String>,
    pub active: Option<ActiveInbox>,
    pub last: Option<EndedInbox>,
}
