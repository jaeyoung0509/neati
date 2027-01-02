//! `neati scan` and `neati projects`: read-only views of what Clean sees.
//!
//! Both are a preview of the one-button use case, restricted to one source,
//! rendered with the inventory the set was chosen from. They never execute.

use super::text::{clean, say};
use std::collections::HashSet;
use std::sync::Arc;

use neati_core::byte_format::format_bytes;
use serde::Serialize;

use crate::models::{CleanupEligibility, ScanGap, ScanGapKind};
use crate::services::one_button_clean::ports::{
    CleanPreview, CleanRequest, CleanUseCase, ProjectInventory,
};
use crate::services::one_button_clean::selection::{
    artifact_reference, cache_reference, category_label, UnitKind,
};

use super::clean::{kind_json, plural, RefusalJson};
use super::output::{display_path, print_json, Progress};

pub struct Inventory<'a> {
    pub use_case: &'a dyn CleanUseCase,
    pub progress: Arc<Progress>,
    pub home: Option<&'a std::path::Path>,
    pub json: bool,
}

impl Inventory<'_> {
    fn preview(&self, caches: bool) -> Result<CleanPreview, String> {
        self.preview_parts(CleanRequest {
            caches,
            projects: !caches,
            worktrees: false,
            ..CleanRequest::default()
        })
    }

    fn preview_parts(&self, request: CleanRequest) -> Result<CleanPreview, String> {
        let preview =
            tauri::async_runtime::block_on(self.use_case.preview(request, self.progress.clone()));
        self.progress.clear();
        preview.map_err(|error| error.to_string())
    }

    pub fn caches(&self, all: bool) -> Result<i32, String> {
        let preview = self.preview(true)?;
        let Some(scan) = &preview.caches else {
            return Err("The cache scan did not run.".to_string());
        };
        let ready: HashSet<&str> = preview
            .chosen
            .iter()
            .map(|candidate| candidate.reference.as_str())
            .collect();
        let mut items: Vec<ScanEntry> = scan
            .categories
            .iter()
            .flat_map(|category| category.items.iter())
            .map(|item| (cache_reference(&item.id), item))
            .filter(|(reference, _)| all || ready.contains(reference.as_str()))
            .map(|(reference, item)| ScanEntry {
                ready: ready.contains(reference.as_str()),
                reference,
                name: item.name.clone(),
                category: category_label(item.category),
                path: item.path.clone(),
                observed_bytes: item.observed_bytes(),
                cleanable_bytes: item.cleanable_bytes(),
                eligibility: item.disposition.eligibility,
                reason: item.disposition.reason.clone(),
            })
            .collect();
        items.sort_by_key(|item| std::cmp::Reverse(item.observed_bytes));
        let report = ScanJson {
            scan_id: scan.scan_id.clone(),
            observed_bytes: scan.total_bytes,
            ready_bytes: preview.total_bytes,
            ready_items: preview.chosen.len(),
            reviewable_bytes: preview.review.bytes,
            reviewable_items: preview.review.items,
            complete: scan.incomplete_reasons.is_empty(),
            incomplete_reasons: scan.incomplete_reasons.clone(),
            items,
        };
        if self.json {
            print_json("scan", report)?;
        } else {
            print_caches(&report, &scan.gaps, all, self.home);
        }
        Ok(0)
    }

    pub fn projects(&self, all: bool) -> Result<i32, String> {
        let preview = self.preview(false)?;
        let inventory = preview.projects.clone().unwrap_or_default();
        let ready: HashSet<&str> = preview
            .chosen
            .iter()
            .map(|candidate| candidate.reference.as_str())
            .collect();
        let mut items: Vec<ProjectEntry> = inventory
            .result
            .iter()
            .flat_map(|result| result.items.iter())
            .map(|item| {
                let reference = artifact_reference(&item.path, item.kind);
                ProjectEntry {
                    ready: ready.contains(reference.as_str()),
                    reference,
                    project: item.project_name.clone(),
                    kind: kind_json(UnitKind::Build(item.kind)),
                    label: item.kind.label(),
                    path: item.path.clone(),
                    bytes: item.allocated_bytes,
                    clean_inclusion: item.clean_inclusion,
                    project_last_activity: item.project_last_activity,
                    status: item.status,
                    rebuild_hint: item.rebuild_hint.clone(),
                }
            })
            .filter(|entry| all || entry.ready)
            .collect();
        items.sort_by_key(|item| std::cmp::Reverse(item.bytes));
        let report = ProjectsJson {
            folders: &inventory.folders,
            refused: inventory.refused.iter().map(RefusalJson::from).collect(),
            ready_bytes: preview.total_bytes,
            ready_items: preview.chosen.len(),
            items,
        };
        if self.json {
            print_json("projects", report)?;
        } else {
            print_projects(&report, &inventory, all, self.home);
        }
        Ok(0)
    }
}

#[derive(Serialize)]
struct ScanEntry {
    #[serde(rename = "ref")]
    reference: String,
    name: String,
    category: &'static str,
    path: String,
    observed_bytes: u64,
    cleanable_bytes: u64,
    eligibility: CleanupEligibility,
    /// In the one-button Clean set.
    ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

#[derive(Serialize)]
struct ScanJson {
    scan_id: String,
    observed_bytes: u64,
    ready_bytes: u64,
    ready_items: usize,
    reviewable_bytes: u64,
    reviewable_items: u64,
    complete: bool,
    incomplete_reasons: Vec<String>,
    items: Vec<ScanEntry>,
}

#[derive(Serialize)]
struct ProjectEntry {
    #[serde(rename = "ref")]
    reference: String,
    project: String,
    kind: String,
    /// What a person reads for `kind`.
    #[serde(skip)]
    label: &'static str,
    path: String,
    bytes: u64,
    /// In the one-button Clean set: what the person's cleanup rules include
    /// and an exact check proved idle (#494, #504).
    ready: bool,
    /// Why it is in the set or left for review.
    clean_inclusion: crate::models::CleanInclusion,
    /// When its project was last worked on (seconds since the epoch), when a
    /// rule needed to know.
    #[serde(skip_serializing_if = "Option::is_none")]
    project_last_activity: Option<u64>,
    status: crate::models::DeveloperArtifactStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    rebuild_hint: Option<String>,
}

#[derive(Serialize)]
struct ProjectsJson<'a> {
    folders: &'a [String],
    refused: Vec<RefusalJson<'a>>,
    ready_bytes: u64,
    ready_items: usize,
    items: Vec<ProjectEntry>,
}

/// What a kind of inspection gap means, once per kind (#571).
fn gap_label(kind: ScanGapKind) -> &'static str {
    match kind {
        ScanGapKind::FullDiskAccess => {
            "may need Full Disk Access (System Settings > Privacy & Security)"
        }
        ScanGapKind::PermissionDenied => "access was denied",
        ScanGapKind::ToolMissing => "required tool is not installed",
        ScanGapKind::UnsupportedAdapter => "not supported by this inspection",
        ScanGapKind::SafetyProtected => "protected by the safety policy",
        ScanGapKind::OwnerStateUnknown => "owning app's activity could not be verified",
        ScanGapKind::DepthLimit => "scan limit reached",
        ScanGapKind::Cancelled => "not finished before the scan stopped",
        ScanGapKind::IoError => "could not be read",
        ScanGapKind::Unknown => "could not be fully inspected",
    }
}

/// The gaps of a partial scan, one line per kind. `--json` lists every reason.
fn gap_lines(gaps: &[ScanGap]) -> Vec<String> {
    let mut gaps: Vec<&ScanGap> = gaps.iter().filter(|gap| gap.count > 0).collect();
    gaps.sort_by_key(|gap| std::cmp::Reverse(gap.count));
    gaps.iter()
        .map(|gap| {
            format!(
                "{} {}: {}",
                gap.count,
                plural(gap.count, "location", "locations"),
                gap_label(gap.kind)
            )
        })
        .collect()
}

fn print_caches(report: &ScanJson, gaps: &[ScanGap], all: bool, home: Option<&std::path::Path>) {
    say!(
        "Caches: {} found, {} ready to clean in {} {}.",
        format_bytes(report.observed_bytes),
        format_bytes(report.ready_bytes),
        report.ready_items,
        plural(report.ready_items as u64, "item", "items")
    );
    if report.reviewable_items > 0 {
        say!(
            "{} more ({}) to review in the app.",
            report.reviewable_items,
            format_bytes(report.reviewable_bytes)
        );
    }
    if !report.complete {
        say!("Partial scan: some locations could not be fully inspected.");
        for line in gap_lines(gaps) {
            say!("  · {line}");
        }
    }
    if !report.items.is_empty() {
        say!();
    }
    for item in &report.items {
        say!(
            "  {:>9}  {:<10} {} · {}",
            format_bytes(item.observed_bytes),
            if item.ready {
                "ready"
            } else {
                eligibility_label(item.eligibility)
            },
            clean(&item.name),
            item.category
        );
        say!(
            "                        {}  [{}]",
            display_path(&item.path, home),
            item.reference
        );
        if all && !item.ready {
            if let Some(reason) = &item.reason {
                say!("                        {reason}");
            }
        }
    }
    if !all {
        say!("\n`neati scan --all` lists every location found, with the reason it is not ready.");
    }
}

fn print_projects(
    report: &ProjectsJson,
    inventory: &ProjectInventory,
    all: bool,
    home: Option<&std::path::Path>,
) {
    if report.folders.is_empty() {
        say!(
            "No project folder is saved. Add one in neati (Apps & projects → Projects), or pass --folder ~/code."
        );
        return;
    }
    say!(
        "Project folders: {}",
        report
            .folders
            .iter()
            .map(|folder| display_path(folder, home))
            .collect::<Vec<_>>()
            .join(", ")
    );
    for refusal in &inventory.refused {
        say!(
            "  not scanned: {} — {}",
            display_path(&refusal.path, home),
            refusal.reason
        );
    }
    say!(
        "Ready to clean under your rules: {} in {} {}.\n",
        format_bytes(report.ready_bytes),
        report.ready_items,
        plural(report.ready_items as u64, "folder", "folders")
    );
    for item in &report.items {
        say!(
            "  {:>9}  {:<8} {} · {}",
            format_bytes(item.bytes),
            if item.ready { "ready" } else { "review" },
            clean(&item.project),
            item.label
        );
        say!(
            "                      {}  [{}]",
            display_path(&item.path, home),
            item.reference
        );
        if all && !item.ready {
            say!(
                "                      {}",
                inclusion_reason(item.clean_inclusion)
            );
        }
    }
    if !all {
        say!("\n`neati projects --all` also lists dependency folders and other output that needs review in the app, with the reason.");
    }
}

fn eligibility_label(eligibility: CleanupEligibility) -> &'static str {
    match eligibility {
        CleanupEligibility::AutoCleanable => "ready",
        CleanupEligibility::Reviewable => "review",
        CleanupEligibility::Recent => "recent",
        CleanupEligibility::PolicyGated => "off",
        CleanupEligibility::Advisory => "advisory",
        CleanupEligibility::Blocked => "protected",
    }
}

/// Why a project item is or is not in the one-button set, for the terminal.
fn inclusion_reason(inclusion: crate::models::CleanInclusion) -> &'static str {
    use crate::models::CleanInclusion as Inclusion;
    match inclusion {
        Inclusion::Included => "Included by your cleanup rules.",
        Inclusion::NotOffered => "Always reviewed in the app.",
        Inclusion::NotVerified => "Its size or generated-only ownership was not fully verified.",
        Inclusion::HoldsOtherFiles => "It also holds files that no build wrote.",
        Inclusion::RuleOff => "Dependency folders of inactive projects are off in Settings.",
        Inclusion::NoLockfile => "No lockfile beside it, so a reinstall might not reproduce it.",
        Inclusion::RecentlyActive => "The project was worked on within your rule's period.",
        Inclusion::ActivityUnknown => "When the project was last worked on could not be observed.",
        Inclusion::InUse => "A running process has files open in it.",
        Inclusion::UseUnknown => "neati could not confirm that nothing is using it.",
        Inclusion::TrimRuleOff => "Old Cargo build units are off in Settings.",
        Inclusion::CoveredByWholeOutput => "The whole build folder is already in Clean.",
    }
}

#[derive(Serialize)]
struct WorktreesJson<'a> {
    repositories: u32,
    idle_days: u16,
    /// Whether finished worktrees are in `neati clean`.
    in_clean: bool,
    refused: &'a [String],
    items: &'a [crate::models::WorktreeItem],
}

impl Inventory<'_> {
    /// Linked worktrees and their state. Removal stays in the app or in
    /// `neati clean` when the person's worktree rule is on.
    pub fn worktrees(&self) -> Result<i32, String> {
        let preview = self.preview_parts(CleanRequest {
            caches: false,
            projects: false,
            worktrees: true,
            worktree_inventory: true,
            ..CleanRequest::default()
        })?;
        let inventory = preview
            .worktrees
            .ok_or_else(|| "The worktree check did not run.".to_string())?;
        if self.json {
            print_json(
                "worktrees",
                WorktreesJson {
                    repositories: inventory.repositories,
                    idle_days: inventory.idle_days,
                    in_clean: inventory.rule_enabled,
                    refused: &inventory.refused,
                    items: &inventory.items,
                },
            )?;
            return Ok(0);
        }
        if inventory.repositories == 0 {
            say!(
                "No repository found in the saved project folders. Add one in neati (Apps & projects → Projects), or pass --folder ~/code."
            );
            return Ok(0);
        }
        let finished: Vec<_> = inventory
            .items
            .iter()
            .filter(|item| item.is_removable())
            .collect();
        say!(
            "{} {} in {} {}; {} finished ({}).",
            inventory.items.len(),
            plural(inventory.items.len() as u64, "worktree", "worktrees"),
            inventory.repositories,
            plural(
                u64::from(inventory.repositories),
                "repository",
                "repositories"
            ),
            finished.len(),
            format_bytes(finished.iter().map(|item| item.allocated_bytes).sum()),
        );
        for reason in &inventory.refused {
            say!("  not read: {reason}");
        }
        if !inventory.items.is_empty() {
            say!();
        }
        for item in &inventory.items {
            say!(
                "  {:>9}  {:<17} {} · {}",
                format_bytes(item.allocated_bytes),
                worktree_state_label(item.state),
                clean(&item.name),
                clean(item.branch.as_deref().unwrap_or("detached")),
            );
            say!(
                "                               {}  [{}]",
                display_path(&item.path, self.home),
                item.id
            );
            if !item.ignored_files.is_empty() {
                say!(
                    "                               only here, and Git ignores it: {}",
                    clean(&item.ignored_files.join(", "))
                );
            }
        }
        say!(
            "\nFinished means no uncommitted or untracked change, a reachable commit, nothing using it, and no work for {} days.",
            inventory.idle_days
        );
        if inventory.rule_enabled {
            say!("Your worktree rule is on: `neati clean` includes finished worktrees.");
        } else {
            say!("Remove finished worktrees in the app (Worktrees), or turn on the worktree rule in Settings.");
        }
        Ok(0)
    }
}

fn worktree_state_label(state: crate::models::WorktreeState) -> &'static str {
    use crate::models::WorktreeState as State;
    match state {
        State::Finished => "finished",
        State::RecentlyActive => "recently active",
        State::ActivityUnknown => "activity unknown",
        State::HasChanges => "has changes",
        State::HasSubmodules => "has submodules",
        State::Locked => "locked",
        State::CommitsOnlyHere => "commits only here",
        State::InUse => "in use",
        State::UseUnknown => "use unknown",
        State::Missing => "missing",
        State::Refused => "not checked",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What people read is not part of `neati.cli/1`.
    #[test]
    fn a_projects_json_holds_the_stated_kind_and_no_name_for_it() {
        let kind = crate::models::DeveloperArtifactKind::CMakeBuild;
        let entry = ProjectEntry {
            reference: "project:aa".into(),
            project: "app".into(),
            kind: kind_json(UnitKind::Build(kind)),
            label: kind.label(),
            path: "/Users/me/code/app/build".into(),
            bytes: 1,
            ready: true,
            clean_inclusion: crate::models::CleanInclusion::Included,
            project_last_activity: None,
            status: crate::models::DeveloperArtifactStatus::Complete,
            rebuild_hint: None,
        };
        assert_eq!(entry.label, "CMake build");
        assert_eq!(
            serde_json::to_value(entry).unwrap(),
            serde_json::json!({
                "ref": "project:aa",
                "project": "app",
                "kind": "c make build",
                "path": "/Users/me/code/app/build",
                "bytes": 1,
                "ready": true,
                "clean_inclusion": "included",
                "status": "complete",
            })
        );
    }

    #[test]
    fn a_partial_scan_names_each_kind_of_gap_once_with_its_count() {
        let gap = |kind, count| ScanGap { kind, count };
        let lines = gap_lines(&[
            gap(ScanGapKind::SafetyProtected, 1),
            gap(ScanGapKind::IoError, 0),
            gap(ScanGapKind::FullDiskAccess, 459),
        ]);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("459 locations: may need Full Disk Access"));
        assert_eq!(lines[1], "1 location: protected by the safety policy");
    }
}
