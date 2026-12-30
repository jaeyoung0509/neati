//! One folder of the disk map, as the window sees it (#615).

use serde::{Deserialize, Serialize};

pub use crate::domain::disk_map::{DiskEntryKind, KnownPlace};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DiskMapProgress {
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub files: u64,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DiskMapStep {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DiskMapItem {
    /// Names it to the backend while this map is the current one.
    pub id: String,
    pub name: String,
    pub kind: DiskEntryKind,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    pub known: Option<KnownPlace>,
    pub opens: bool,
    /// The large things in it, two levels deep.
    pub inside: Vec<DiskMapItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DiskMapFolder {
    /// From the Mac down to this folder; the last one is this folder.
    pub trail: Vec<DiskMapStep>,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    pub known: Option<KnownPlace>,
    pub items: Vec<DiskMapItem>,
    /// Smaller things inside that are not listed.
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub rest_bytes: u64,
    /// Folders below that could not be read, so their size is not here.
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub unread: u64,
    /// In use on the disk and not found by this map: macOS itself, and what
    /// neati may not read. Only for the whole Mac.
    #[serde(with = "crate::ipc_numeric::option_u64")]
    #[specta(type = Option<u64>)]
    pub elsewhere_bytes: Option<u64>,
    /// Unix seconds.
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub measured_at: u64,
}
