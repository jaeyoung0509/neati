//! Command-line tools and Rust toolchains, as the window sees them (#614).

use serde::{Deserialize, Serialize};

/// A Homebrew tool with a newer version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ToolUpdate {
    /// Names this tool to the backend until the next check.
    pub id: String,
    pub name: String,
    pub installed: String,
    pub newer: String,
    /// The person installed it; otherwise another tool brought it along.
    pub asked_for: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct UnneededTool {
    pub name: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
}

/// Tools other tools brought along and nothing needs any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct UnneededTools {
    /// Names exactly this list to the backend, once.
    pub id: String,
    pub tools: Vec<UnneededTool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ToolReport {
    /// False when Homebrew is not on this Mac; the rest is empty then.
    pub homebrew: bool,
    /// Homebrew's list of versions was brought up to date for this answer.
    pub refreshed: bool,
    pub updates: Vec<ToolUpdate>,
    /// Outdated tools the person pinned to their version.
    pub pinned: u32,
    pub unneeded: Option<UnneededTools>,
}

/// Why a toolchain stays, or that it may go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToolchainUse {
    /// What `cargo` and `rustc` use when nothing else is asked for.
    Default,
    /// A folder is set to it, or a project's own file names it.
    Project { name: String },
    /// Another program's Rust, linked here. rustup does not own it.
    Linked,
    /// Not every saved project could be looked at, so one may ask for it.
    Unknown,
    /// Nothing neati could see asks for it.
    Free,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct RustToolchain {
    pub id: String,
    pub name: String,
    #[serde(with = "crate::ipc_numeric::u64")]
    #[specta(type = u64)]
    pub bytes: u64,
    pub used_by: ToolchainUse,
}
