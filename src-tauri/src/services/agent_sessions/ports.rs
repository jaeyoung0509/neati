//! The agent session library as a driving port (#508, #509).
//!
//! An interface adapter (the CLI, the window's [`super::desk::SessionDesk`])
//! lists sessions, prepares and writes a bundle, and verifies and imports one
//! through [`SessionLibrary`] only. Nothing here names Tauri, a terminal or
//! stdout. Deleting a conversation is its own port, [`DeleteSession`], which
//! only the window is given.

use std::path::PathBuf;
use std::sync::Arc;

use crate::agent_sessions::bundle::{ExportSession, VerifiedBundle};
use crate::agent_sessions::removal::ApprovedSession;
use crate::agent_sessions::SessionCancel;
use crate::models::{
    AgentSessionInventory, SecretFinding, SessionBundleEntry, SessionBundleProject,
    SessionDeleteOutcome, SessionDeletePreview, SessionExportOutcome, SessionImportOutcome,
    SessionKeepOutcome, SessionRemap,
};
use crate::services::ports::PortFuture;

/// Which sessions an export takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionSelection {
    /// Every session on this Mac. What a bundle cannot hold is named in
    /// [`ExportSelection::left_out`].
    All,
    /// Session keys from the inventory, or session ids. An unknown or
    /// ambiguous reference refuses the whole export.
    Only(Vec<String>),
}

/// Chosen sessions resolved to their files, and what the secret scan found.
#[derive(Debug, Clone)]
pub struct ExportSelection {
    pub sessions: Arc<Vec<ExportSession>>,
    pub files: u32,
    pub bytes: u64,
    /// Counts per kind; never a value.
    pub findings: Vec<SecretFinding>,
    /// What "every session" would leave behind, one sentence each.
    pub left_out: Vec<String>,
}

/// What the person allowed an export to do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExportConsent {
    /// The bundle may include likely secrets.
    pub secrets: bool,
    /// The bundle may hold less than every session. "Everything" is often
    /// asked for right before the original goes.
    pub partial: bool,
}

/// A verified bundle and what importing it would do on this machine.
#[derive(Debug, Clone)]
pub struct BundleReview {
    pub bundle: Arc<VerifiedBundle>,
    pub entries: Vec<SessionBundleEntry>,
    pub projects: Vec<SessionBundleProject>,
}

pub trait SessionLibrary: Send + Sync {
    /// The read-only inventory, grouped by project.
    fn inventory(
        &self,
        cancel: SessionCancel,
    ) -> PortFuture<'_, Result<AgentSessionInventory, String>>;

    /// Resolves the selection and counts likely secrets. Writes nothing. A
    /// named session that a bundle cannot hold whole refuses the export.
    fn prepare_export(
        &self,
        selection: SessionSelection,
        cancel: SessionCancel,
    ) -> PortFuture<'_, Result<ExportSelection, String>>;

    /// Writes the bundle to `destination`, which must not exist. Refuses what
    /// `consent` does not cover.
    fn export(
        &self,
        selection: ExportSelection,
        destination: PathBuf,
        consent: ExportConsent,
        cancel: SessionCancel,
    ) -> PortFuture<'_, Result<SessionExportOutcome, String>>;

    /// Reads a bundle and verifies its manifest and every checksum.
    fn open_bundle(
        &self,
        path: PathBuf,
        cancel: SessionCancel,
    ) -> PortFuture<'_, Result<BundleReview, String>>;

    /// Imports a verified bundle; existing files are kept and reported.
    fn import(
        &self,
        review: BundleReview,
        remaps: Vec<SessionRemap>,
        cancel: SessionCancel,
    ) -> PortFuture<'_, Result<SessionImportOutcome, String>>;
}

/// Copies in neati's own folder (#588). The tool's files are never changed.
pub trait KeepSessions: Send + Sync {
    /// Copies the sessions `references` name. One that could not be copied is
    /// reported and does not stop the others.
    fn keep(
        &self,
        references: Vec<String>,
        cancel: SessionCancel,
    ) -> PortFuture<'_, Result<SessionKeepOutcome, String>>;

    /// The bundle behind a kept copy's id, for the ordinary verified import.
    fn copy_path(&self, id: &str) -> Result<PathBuf, String>;
}

/// Deleting one conversation a person named (#588).
pub trait DeleteSession: Send + Sync {
    /// Checks that `key` may be deleted now, freezes its files, and proves the
    /// kept copy the question names.
    fn approve(
        &self,
        key: String,
    ) -> PortFuture<'_, Result<(ApprovedSession, SessionDeletePreview), String>>;

    /// Checks everything again and removes exactly the approved files.
    fn delete(
        &self,
        approved: ApprovedSession,
    ) -> PortFuture<'_, Result<SessionDeleteOutcome, String>>;
}
