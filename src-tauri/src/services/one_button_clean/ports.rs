//! The one-button Clean use case's ports.
//!
//! [`CleanUseCase`] is the driving port an interface adapter calls.
//! [`CacheCleanup`] and [`ProjectCleanup`] are the driven ports the use case
//! needs; `crate::composition` binds them to the in-process services, and
//! tests bind them to fakes.

use std::collections::HashSet;
use std::sync::Arc;

use crate::models::{
    CleanStatus, DeveloperArtifactScanResult, DeveloperWorkspaceRefusal, ScanResult,
    WorktreeInventory,
};
use crate::services::ports::{ActivityPort, PortFuture};

use super::selection::{narrow, Candidate, Covered, Held, Refusal};

/// Which parts of the one-button set a run covers, and how it is narrowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanRequest {
    pub caches: bool,
    pub projects: bool,
    /// Finished worktrees the person's rule includes (#505). Scanned only
    /// while that rule is on, unless `worktree_inventory` asks for the list.
    pub worktrees: bool,
    /// Scan worktrees even with the rule off, to list them (`neati worktrees`).
    pub worktree_inventory: bool,
    /// Use an inventory the process already holds while it is still valid for
    /// cleanup, instead of scanning again. The window sets this, because its
    /// own scan just ran; a terminal run starts with nothing to reuse.
    pub reuse_current: bool,
    /// Keep only these references. Empty keeps the whole set.
    pub only: Vec<String>,
    /// Leave these references out.
    pub skip: Vec<String>,
}

impl Default for CleanRequest {
    fn default() -> Self {
        Self {
            caches: true,
            projects: true,
            worktrees: true,
            worktree_inventory: false,
            reuse_current: false,
            only: Vec::new(),
            skip: Vec::new(),
        }
    }
}

/// The saved project folders and what scanning them found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectInventory {
    pub folders: Vec<String>,
    pub refused: Vec<DeveloperWorkspaceRefusal>,
    /// `None` when no folder could be scanned.
    pub result: Option<DeveloperArtifactScanResult>,
}

/// Units that were found but are left for review in the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReviewSummary {
    pub items: u64,
    pub bytes: u64,
}

/// What a run would remove, from fresh scans. Executing it is the approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanPreview {
    pub chosen: Vec<Candidate>,
    /// Members that lie inside a chosen unit and go with it.
    pub covered: Vec<Covered>,
    pub total_bytes: u64,
    pub review: ReviewSummary,
    /// The whole cache inventory the set was chosen from, when scanned.
    pub caches: Option<ScanResult>,
    /// The whole project inventory the set was chosen from, when scanned.
    pub projects: Option<ProjectInventory>,
    pub worktrees: Option<WorktreeInventory>,
}

impl CleanPreview {
    /// This preview with only `references` left in it, from the same scans,
    /// for an interface where a person picks units on screen (#582). A
    /// reference outside the set refuses, as `--only` does, and what the
    /// person left out is as safe as with `--skip`. Unlike an absent
    /// `--only`, no reference means no unit, never the whole set.
    pub fn narrowed_to(&self, references: &[String]) -> Result<Self, OneButtonError> {
        let kept: HashSet<&String> = references.iter().collect();
        let left_out: Vec<String> = self
            .chosen
            .iter()
            .map(|unit| &unit.reference)
            .filter(|reference| !kept.contains(reference))
            .cloned()
            .collect();
        let chosen = narrow(self.chosen.clone(), references, &left_out)?.chosen;
        Ok(Self {
            total_bytes: chosen.iter().map(|unit| unit.bytes).sum(),
            covered: self
                .covered
                .iter()
                .filter(|inner| kept.contains(&inner.within))
                .cloned()
                .collect(),
            chosen,
            review: self.review,
            caches: self.caches.clone(),
            projects: self.projects.clone(),
            worktrees: self.worktrees.clone(),
        })
    }
}

/// How one chosen unit ended, and what there is to say about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitOutcome {
    pub reference: String,
    pub name: String,
    pub status: CleanStatus,
    pub message: String,
}

impl UnitOutcome {
    pub fn of(unit: &Candidate, status: CleanStatus, message: impl Into<String>) -> Self {
        Self {
            reference: unit.reference.clone(),
            name: unit.name.clone(),
            status,
            message: message.into(),
        }
    }
}

/// What a run did to the units it was to remove. Each of them ended in exactly
/// one way; one that was already gone is not in the list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CleanOutcome {
    pub reclaimed_bytes: u64,
    pub units: Vec<UnitOutcome>,
}

impl CleanOutcome {
    pub fn with(&self, status: CleanStatus) -> impl Iterator<Item = &UnitOutcome> {
        self.units.iter().filter(move |unit| unit.status == status)
    }

    pub fn count(&self, status: CleanStatus) -> u64 {
        self.with(status).count() as u64
    }

    /// The units that are still there, whole or in part.
    pub fn left(&self) -> impl Iterator<Item = &UnitOutcome> {
        self.units
            .iter()
            .filter(|unit| unit.status != CleanStatus::Success)
    }
}

/// Why a run did not get as far as removing anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OneButtonError {
    /// `--only`/`--skip` named something outside this run's set.
    UnknownReferences(Vec<String>),
    /// Something that was left out lies inside a unit the run would remove.
    LeftOutInside(Vec<Held>),
    /// The preview being executed is unknown, already used, or too old.
    PreviewExpired,
    /// A scan, plan or removal could not run.
    Unavailable(String),
}

impl std::fmt::Display for OneButtonError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownReferences(references) => write!(
                formatter,
                "Not in this run's Clean set: {}. Nothing was removed. Preview again to see the current references.",
                references.join(", ")
            ),
            Self::LeftOutInside(held) => {
                for Held { left_out, within } in held {
                    write!(
                        formatter,
                        "{} was left out, but it lies inside {}, which would be removed whole. ",
                        left_out.reference, within.reference
                    )?;
                }
                formatter.write_str("Nothing was removed. Leave out both, or neither.")
            }
            Self::PreviewExpired => formatter.write_str(
                "This preview is no longer current. Check again before cleaning.",
            ),
            Self::Unavailable(message) => formatter.write_str(message),
        }
    }
}

impl From<String> for OneButtonError {
    fn from(message: String) -> Self {
        Self::Unavailable(message)
    }
}

impl From<Refusal> for OneButtonError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Unknown(references) => Self::UnknownReferences(references),
            Refusal::Held(held) => Self::LeftOutInside(held),
        }
    }
}

/// Driving port: preview the one-button set, then execute that preview.
pub trait CleanUseCase: Send + Sync {
    fn preview(
        &self,
        request: CleanRequest,
        activity: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<CleanPreview, OneButtonError>>;

    fn execute<'a>(
        &'a self,
        preview: &'a CleanPreview,
        activity: Arc<dyn ActivityPort>,
    ) -> PortFuture<'a, Result<CleanOutcome, OneButtonError>>;
}

/// How one unit of a removal call ended, under its backend id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitReport {
    pub backend_id: String,
    pub status: CleanStatus,
    pub message: String,
}

/// What one removal call through a driven port did, unit by unit. A unit that
/// was already gone is left out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RemovalReport {
    pub reclaimed_bytes: u64,
    pub units: Vec<UnitReport>,
}

/// Driven port: the cache inventory and its reviewed quick-clean removal.
pub trait CacheCleanup: Send + Sync {
    /// The scan this process already published, while it is still valid for
    /// cleanup. `None` means scan.
    fn current(&self) -> Option<ScanResult>;

    /// A complete scan with the person's exclusions.
    fn scan(&self, activity: Arc<dyn ActivityPort>) -> PortFuture<'_, Result<ScanResult, String>>;

    /// The backend-owned one-button membership of `scan`.
    fn one_button_ids(&self, scan: &ScanResult) -> Result<Vec<String>, String>;

    /// Removes exactly `ids` from the scan named `scan_id`; the backend
    /// re-derives every unit before it acts.
    fn remove(
        &self,
        scan_id: String,
        ids: Vec<String>,
        activity: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<RemovalReport, String>>;
}

/// Driven port: build output in the saved project folders.
pub trait ProjectCleanup: Send + Sync {
    /// The project inventory this process already holds, while it is fresh.
    fn current(&self) -> Option<ProjectInventory>;

    fn scan(
        &self,
        activity: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<ProjectInventory, String>>;

    /// Removes exactly `ids` through a one-shot plan; the executor repeats the
    /// ownership and open-file checks before each removal.
    fn remove(
        &self,
        scan_id: String,
        ids: Vec<String>,
        activity: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<RemovalReport, String>>;
}

/// Driven port: linked Git worktrees of the saved project folders (#505).
pub trait WorktreeCleanup: Send + Sync {
    /// Whether the person's worktree rule puts finished worktrees in Clean.
    fn rule_enabled(&self) -> bool;

    /// The published inventory, while it is recent and decided with the rules
    /// in force; `None` asks the caller to scan.
    fn current(&self) -> Option<WorktreeInventory>;

    fn scan(
        &self,
        activity: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<WorktreeInventory, String>>;

    /// Removes the finished worktrees `ids` of scan `scan_id` through Git.
    fn remove(
        &self,
        scan_id: String,
        ids: Vec<String>,
        activity: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<RemovalReport, String>>;
}
