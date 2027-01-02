//! Files with the same content, as the window sees them (#616).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct IdenticalSearchProgress {
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub files: u64,
    /// Content read to compare it.
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct IdenticalCopy {
    pub name: String,
    /// The folder it is in, to be read by a person.
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct IdenticalGroup {
    /// Names it to the backend until the next search.
    pub id: String,
    /// The size of one of them.
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    /// What sharing one copy gives back.
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub saves: u64,
    pub copies: Vec<IdenticalCopy>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct IdenticalReport {
    pub groups: Vec<IdenticalGroup>,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub files: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum KeptReason {
    Changed,
    Open,
    Different,
    Special,
    Refused,
    /// It was saved or opened while its copy took its place: both stay.
    Beside,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct KeptCopy {
    pub copy: IdenticalCopy,
    pub reason: KeptReason,
    /// The name of the other version in the same folder, when both stay.
    pub other: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct SharedOutcome {
    /// Files that now share one copy with another.
    pub shared: u32,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub saved: u64,
    /// Files that stayed as they were.
    pub kept: Vec<KeptCopy>,
}
