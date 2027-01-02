//! `neati clean`: the terminal adapter for the one-button Clean use case.
//!
//! This module decides only what an interface decides: whether this run is
//! approved (`--yes`, or a person answering the prompt), and how the preview
//! and the outcome look as text or `neati.cli/1` JSON. Membership, narrowing
//! and removal belong to `CleanUseCase`.

use super::text::{clean, say};
use std::collections::BTreeSet;
use std::io::IsTerminal;
use std::path::Path;
use std::sync::Arc;

use neati_core::byte_format::format_bytes;
use serde::Serialize;

use crate::models::CleanStatus;
use crate::services::one_button_clean::ports::{
    CleanOutcome, CleanPreview, CleanRequest, CleanUseCase, OneButtonError, UnitOutcome,
};
use crate::services::one_button_clean::selection::{Candidate, Source, UnitKind};
use crate::services::one_button_clean::words;

use super::args::CleanOptions;
use super::output::{confirm, display_path, print_json, Progress};

/// How this run may be approved, beyond `--yes`.
pub trait Approval {
    /// Whether a person can answer a prompt right now.
    fn can_ask(&self) -> bool;
    /// Asks that person; `true` only for an explicit yes.
    fn ask(&self, count: usize, bytes: u64) -> Result<bool, String>;
}

/// A prompt on the controlling terminal: only when stdin and stderr are TTYs.
pub struct TerminalApproval;

impl Approval for TerminalApproval {
    fn can_ask(&self) -> bool {
        std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
    }

    fn ask(&self, count: usize, bytes: u64) -> Result<bool, String> {
        confirm(&format!(
            "\nPermanently remove {count} {} ({})? This cannot be undone. [y/N] ",
            plural(count as u64, "item", "items"),
            format_bytes(bytes)
        ))
    }
}

pub struct CleanRun<'a> {
    pub use_case: &'a dyn CleanUseCase,
    pub approval: &'a dyn Approval,
    pub progress: Arc<Progress>,
    pub home: Option<&'a Path>,
    pub json: bool,
}

impl CleanRun<'_> {
    pub fn run(&self, options: &CleanOptions) -> Result<i32, String> {
        let request = CleanRequest {
            caches: options.caches,
            projects: options.projects,
            // Finished worktrees belong to the project part of the set.
            worktrees: options.projects,
            worktree_inventory: false,
            only: options.only.clone(),
            skip: options.skip.clone(),
            // A terminal run is its own process: there is nothing to reuse,
            // and the preview it shows is the one it executes.
            reuse_current: false,
        };
        let preview =
            tauri::async_runtime::block_on(self.use_case.preview(request, self.progress.clone()));
        self.progress.clear();
        let preview = preview.map_err(|error| refusal(&error, self.home))?;

        // Only a person at a terminal is asked. An agent, a pipe or `--json`
        // without `--yes` always gets the preview and nothing else.
        let interactive = !options.yes && !options.dry_run && !self.json && self.approval.can_ask();
        if !self.json {
            print_plan(&preview, self.home);
        }
        let approved = options.yes
            || (interactive
                && !preview.chosen.is_empty()
                && self
                    .approval
                    .ask(preview.chosen.len(), preview.total_bytes)?);

        if !approved {
            if self.json {
                print_json("clean", CleanJson::new(&preview, None))?;
            } else if !preview.chosen.is_empty() {
                say!("\nNothing was removed.");
                if !interactive {
                    say!("{}", how_to_remove(&preview, options));
                }
            }
            return Ok(0);
        }

        let outcome =
            tauri::async_runtime::block_on(self.use_case.execute(&preview, self.progress.clone()));
        self.progress.clear();
        let outcome = outcome.map_err(|error| error.to_string())?;
        let exit_code = i32::from(outcome.left().next().is_some());
        if self.json {
            print_json("clean", CleanJson::new(&preview, Some(&outcome)))?;
        } else {
            say!("");
            for line in outcome_lines(&outcome) {
                say!("{line}");
            }
        }
        Ok(exit_code)
    }
}

// --- `neati.cli/1` JSON: owned by this adapter, not by the use case ---------

#[derive(Serialize)]
struct CleanJson<'a> {
    dry_run: bool,
    total_bytes: u64,
    items: Vec<CandidateJson<'a>>,
    /// Found but left for review in the app; the CLI never removes these.
    review_in_app: CountJson,
    project_folders: FoldersJson<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<OutcomeJson<'a>>,
}

impl<'a> CleanJson<'a> {
    fn new(preview: &'a CleanPreview, outcome: Option<&'a CleanOutcome>) -> Self {
        let projects = preview.projects.as_ref();
        Self {
            dry_run: outcome.is_none(),
            total_bytes: preview.total_bytes,
            items: preview.chosen.iter().map(CandidateJson::from).collect(),
            review_in_app: CountJson {
                items: preview.review.items,
                bytes: preview.review.bytes,
            },
            project_folders: FoldersJson {
                saved: projects
                    .map(|inventory| inventory.folders.as_slice())
                    .unwrap_or_default(),
                refused: projects
                    .map(|inventory| inventory.refused.iter().map(RefusalJson::from).collect())
                    .unwrap_or_default(),
            },
            result: outcome.map(OutcomeJson::from),
        }
    }
}

#[derive(Serialize)]
struct CandidateJson<'a> {
    #[serde(rename = "ref")]
    reference: &'a str,
    source: &'static str,
    name: &'a str,
    kind: String,
    path: &'a str,
    bytes: u64,
}

impl<'a> From<&'a Candidate> for CandidateJson<'a> {
    fn from(candidate: &'a Candidate) -> Self {
        Self {
            reference: &candidate.reference,
            source: match candidate.source {
                Source::Cache => "cache",
                Source::Project => "project",
                Source::Worktree => "worktree",
            },
            name: &candidate.name,
            kind: kind_json(candidate.kind),
            path: &candidate.path,
            bytes: candidate.bytes,
        }
    }
}

/// The `kind` of `neati.cli/1`. Scripts compare it, so it keeps its spelling,
/// `c make build`, while a person reads [`UnitKind::label`].
pub(super) fn kind_json(kind: UnitKind) -> String {
    match kind {
        UnitKind::Build(build) => serde_json::to_value(build)
            .ok()
            .and_then(|value| value.as_str().map(|name| name.replace('_', " ")))
            .unwrap_or_else(|| "build output".to_string()),
        UnitKind::Cache(_) | UnitKind::Worktree => kind.label().to_string(),
    }
}

#[derive(Serialize)]
struct CountJson {
    items: u64,
    bytes: u64,
}

#[derive(Serialize)]
struct FoldersJson<'a> {
    saved: &'a [String],
    refused: Vec<RefusalJson<'a>>,
}

#[derive(Serialize)]
pub(super) struct RefusalJson<'a> {
    path: &'a str,
    reason: &'a str,
}

impl<'a> From<&'a crate::models::DeveloperWorkspaceRefusal> for RefusalJson<'a> {
    fn from(refusal: &'a crate::models::DeveloperWorkspaceRefusal) -> Self {
        Self {
            path: &refusal.path,
            reason: &refusal.reason,
        }
    }
}

/// Every unit is in exactly one of these: `removed` counts the ones that are
/// gone completely, and the lists name the ones that are still there.
#[derive(Serialize)]
struct OutcomeJson<'a> {
    reclaimed_bytes: u64,
    removed: u64,
    partial: Vec<LeftJson<'a>>,
    skipped: u64,
    skipped_items: Vec<LeftJson<'a>>,
    failed: Vec<LeftJson<'a>>,
}

impl<'a> From<&'a CleanOutcome> for OutcomeJson<'a> {
    fn from(outcome: &'a CleanOutcome) -> Self {
        let named = |status| outcome.with(status).map(LeftJson::from).collect();
        Self {
            reclaimed_bytes: outcome.reclaimed_bytes,
            removed: outcome.count(CleanStatus::Success),
            partial: named(CleanStatus::Partial),
            skipped: outcome.count(CleanStatus::Skipped),
            skipped_items: named(CleanStatus::Skipped),
            failed: named(CleanStatus::Failed),
        }
    }
}

#[derive(Serialize)]
struct LeftJson<'a> {
    #[serde(rename = "ref")]
    reference: &'a str,
    name: &'a str,
    message: &'a str,
}

impl<'a> From<&'a UnitOutcome> for LeftJson<'a> {
    fn from(unit: &'a UnitOutcome) -> Self {
        Self {
            reference: &unit.reference,
            name: &unit.name,
            message: &unit.message,
        }
    }
}

// --- Text ------------------------------------------------------------------

/// Why there is no preview. A unit that lies inside another one is in no list
/// the person saw, so its place says more than its reference.
fn refusal(error: &OneButtonError, home: Option<&Path>) -> String {
    let OneButtonError::LeftOutInside(held) = error else {
        return error.to_string();
    };
    let place = |unit: &Candidate| {
        format!(
            "{} [{}]",
            display_path(&unit.path, home),
            clean(&unit.reference)
        )
    };
    let mut lines: Vec<String> = held
        .iter()
        .map(|held| {
            format!(
                "{} was left out, but it lies inside {}, which would be removed whole.",
                place(&held.left_out),
                place(&held.within)
            )
        })
        .collect();
    let around: BTreeSet<&str> = held
        .iter()
        .map(|held| held.within.reference.as_str())
        .collect();
    lines.push(format!(
        "Nothing was removed. To keep both, add --skip {}.",
        around.into_iter().collect::<Vec<_>>().join(",")
    ));
    lines.join("\n")
}

/// The most references one printed command names.
const MOST_NAMED: usize = 12;

/// How to remove what was just listed. The command names the units, so what
/// turns up between the two runs is not removed unseen. A list too long to
/// spell out keeps the options of this run instead, never fewer of them.
fn how_to_remove(preview: &CleanPreview, options: &CleanOptions) -> String {
    if preview.chosen.len() > MOST_NAMED {
        return "To permanently remove what is ready, run the same command with --yes.".to_string();
    }
    let mut command = "neati clean --yes".to_string();
    for folder in &options.folders {
        command.push_str(" --folder ");
        command.push_str(&shell_word(folder));
    }
    if !options.projects {
        command.push_str(" --caches-only");
    }
    if !options.caches {
        command.push_str(" --projects-only");
    }
    command.push_str(" --only ");
    let references: Vec<&str> = preview
        .chosen
        .iter()
        .map(|unit| unit.reference.as_str())
        .collect();
    command.push_str(&references.join(","));
    format!("To permanently remove exactly these, run:\n\n  {command}")
}

/// `text` as one word of a command line.
fn shell_word(text: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._/@+-".contains(c);
    if !text.is_empty() && text.chars().all(plain) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

fn unit_line(unit: &Candidate) -> String {
    format!(
        "  {:>9}  {} · {}",
        format_bytes(unit.bytes),
        clean(&unit.name),
        unit.kind.label()
    )
}

fn print_plan(preview: &CleanPreview, home: Option<&Path>) {
    if preview.chosen.is_empty() {
        say!("Nothing is ready to clean.");
    } else {
        say!(
            "Ready to clean: {} in {} {}",
            format_bytes(preview.total_bytes),
            preview.chosen.len(),
            plural(preview.chosen.len() as u64, "item", "items")
        );
        say!("These are permanently removed; they are rebuilt or re-downloaded when needed.\n");
        for candidate in &preview.chosen {
            say!("{}", unit_line(candidate));
            say!(
                "             {}  [{}]",
                display_path(&candidate.path, home),
                clean(&candidate.reference)
            );
        }
    }
    if preview.review.items > 0 {
        say!(
            "\nNot removed here: {} more {} ({}) to review in the app.",
            preview.review.items,
            plural(preview.review.items, "item", "items"),
            format_bytes(preview.review.bytes)
        );
    }
    if let Some(projects) = &preview.projects {
        if projects.folders.is_empty() {
            say!("\nProject build folders are not scanned: no project folder is saved. Add one in neati (Apps & projects → Projects) or pass --folder ~/code.");
        }
        for refusal in &projects.refused {
            say!(
                "\nProject folder {} was not scanned: {}",
                display_path(&refusal.path, home),
                refusal.reason
            );
        }
    }
}

/// What the run took, then every unit that is still there and why.
fn outcome_lines(outcome: &CleanOutcome) -> Vec<String> {
    let mut lines = vec![match words::taken(
        outcome.count(CleanStatus::Success),
        outcome.count(CleanStatus::Partial),
    ) {
        Some(taken) => format!(
            "Removed {taken}, {} reclaimed.",
            format_bytes(outcome.reclaimed_bytes)
        ),
        None => "Nothing was removed.".to_string(),
    }];
    for (status, ending) in words::LEFT {
        lines.extend(outcome.with(status).map(|unit| {
            format!(
                "{ending}: {} [{}] — {}",
                clean(&unit.name),
                clean(&unit.reference),
                clean(&unit.message)
            )
        }));
    }
    lines
}

pub(super) fn plural(count: u64, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 {
        one
    } else {
        many
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::args::{self, Command, Parsed};
    use crate::models::{Category, DeveloperArtifactKind};
    use crate::services::one_button_clean::ports::ReviewSummary;
    use crate::services::one_button_clean::selection::{narrow, Held};

    fn unit(reference: &str, source: Source, path: &str) -> Candidate {
        Candidate {
            reference: reference.to_string(),
            source,
            name: reference.to_string(),
            kind: UnitKind::Worktree,
            path: path.to_string(),
            bytes: 1,
            backend_id: reference.to_string(),
        }
    }

    #[test]
    fn a_person_reads_the_name_of_a_kind_and_a_script_its_old_value() {
        for (kind, read, stated) in [
            (
                DeveloperArtifactKind::CMakeBuild,
                "CMake build",
                "c make build",
            ),
            (DeveloperArtifactKind::DotnetObj, ".NET obj", "dotnet obj"),
            (
                DeveloperArtifactKind::CargoTarget,
                "Rust build output",
                "cargo target",
            ),
            (
                DeveloperArtifactKind::NodeModules,
                "Node dependencies",
                "node modules",
            ),
            (
                DeveloperArtifactKind::CargoStaleUnits,
                "Old Rust build units",
                "cargo stale units",
            ),
        ]
        .map(|(kind, read, stated)| (UnitKind::Build(kind), read, stated))
        .into_iter()
        .chain([
            (
                UnitKind::Cache(Category::Developer),
                "Developer tools",
                "Developer tools",
            ),
            (UnitKind::Worktree, "worktree", "worktree"),
        ]) {
            let unit = Candidate {
                kind,
                ..unit("app", Source::Project, "/Users/me/code/app/build")
            };
            assert_eq!(unit_line(&unit), format!("        1 B  app · {read}"));
            assert_eq!(
                serde_json::to_value(CandidateJson::from(&unit)).unwrap(),
                serde_json::json!({
                    "ref": "app",
                    "source": "project",
                    "name": "app",
                    "kind": stated,
                    "path": "/Users/me/code/app/build",
                    "bytes": 1,
                })
            );
        }
    }

    fn members() -> Vec<Candidate> {
        vec![
            unit("npm", Source::Cache, "/Users/me/.npm"),
            unit("brew", Source::Cache, "/Users/me/Library/Caches/Homebrew"),
            unit("project:aa", Source::Project, "/Users/me/code/app/target"),
        ]
    }

    /// The preview a run with `options` shows, by the use case's own rule.
    fn preview(options: &CleanOptions, members: Vec<Candidate>) -> CleanPreview {
        let scanned = members
            .into_iter()
            .filter(|unit| match unit.source {
                Source::Cache => options.caches,
                _ => options.projects,
            })
            .collect();
        let selected = narrow(scanned, &options.only, &options.skip).expect("known references");
        CleanPreview {
            total_bytes: 0,
            chosen: selected.chosen,
            covered: selected.covered,
            review: ReviewSummary::default(),
            caches: None,
            projects: None,
            worktrees: None,
        }
    }

    /// Text and JSON say the same about a run: one unit of each ending.
    #[test]
    fn each_ending_has_its_own_line_and_its_own_list() {
        let outcome = crate::services::one_button_clean::fixtures::one_of_each();
        assert_eq!(
            outcome_lines(&outcome),
            [
                "Removed 1 item and part of 1 more, 1 GB reclaimed.",
                "Partly removed: half [ref:half] — Stopped midway.",
                "Left alone: kept [ref:kept] — A build is using it.",
                "Not removed: stuck [ref:stuck] — Permission denied.",
            ]
        );
        let json = serde_json::to_value(OutcomeJson::from(&outcome)).expect("serializes");
        assert_eq!(json["removed"], 1);
        assert_eq!(json["partial"][0]["ref"], "ref:half");
        assert_eq!(json["skipped"], 1);
        assert_eq!(json["skipped_items"][0]["ref"], "ref:kept");
        assert_eq!(json["failed"][0]["ref"], "ref:stuck");
        for list in ["partial", "skipped_items", "failed"] {
            assert_eq!(json[list].as_array().expect("a list").len(), 1, "{list}");
        }
        assert_eq!(
            outcome_lines(&CleanOutcome::default()),
            ["Nothing was removed."]
        );
    }

    fn options(words: &[&str]) -> CleanOptions {
        let words: Vec<String> = ["clean"]
            .iter()
            .chain(words)
            .map(|word| word.to_string())
            .collect();
        match args::parse(&words) {
            Parsed::Run(invocation) => match invocation.command {
                Command::Clean(options) => options,
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    }

    fn references(preview: &CleanPreview) -> Vec<String> {
        preview
            .chosen
            .iter()
            .map(|unit| unit.reference.clone())
            .collect()
    }

    #[test]
    fn the_printed_command_removes_what_was_listed_and_nothing_newer() {
        for words in [
            &[][..],
            &["--dry-run"],
            &["--only", "npm"],
            &["--skip", "npm,project:aa"],
            &["--caches-only"],
            &["--projects-only"],
            &["--folder", "/Volumes/Work/code"],
        ] {
            let shown = options(words);
            let listed = preview(&shown, members());
            let text = how_to_remove(&listed, &shown);
            let command: Vec<&str> = text
                .lines()
                .last()
                .expect("a command")
                .split_whitespace()
                .collect();
            assert_eq!(command[..2], ["neati", "clean"], "{text}");
            let printed = options(&command[2..]);
            assert!(printed.yes, "{text}");
            assert_eq!(printed.folders, shown.folders, "{text}");
            // A cache and a project turned up between the two runs.
            let mut later = members();
            later.push(unit("new", Source::Cache, "/Users/me/.new"));
            later.push(unit(
                "project:bb",
                Source::Project,
                "/Users/me/code/b/target",
            ));
            let removed = preview(&printed, later);
            assert_eq!(references(&removed), references(&listed), "{text}");
        }
    }

    #[test]
    fn a_long_list_is_not_spelled_out_and_keeps_the_options() {
        let many = (0..=MOST_NAMED)
            .map(|index| {
                unit(
                    &format!("cache-{index}"),
                    Source::Cache,
                    &format!("/c/{index}"),
                )
            })
            .collect();
        let shown = options(&["--caches-only"]);
        let text = how_to_remove(&preview(&shown, many), &shown);
        assert!(text.contains("the same command with --yes"), "{text}");
        assert!(!text.contains("neati clean"), "{text}");
    }

    #[test]
    fn a_folder_is_one_word_of_the_printed_command() {
        assert_eq!(shell_word("/Users/me/code"), "/Users/me/code");
        assert_eq!(shell_word("/Users/me/my code"), "'/Users/me/my code'");
        assert_eq!(shell_word("~/it's $(id)"), r"'~/it'\''s $(id)'");
        assert_eq!(shell_word(""), "''");
    }

    #[test]
    fn a_refusal_shows_where_both_folders_are() {
        let error = OneButtonError::LeftOutInside(vec![Held {
            left_out: unit("project:aa", Source::Project, "/Users/me/code/app/target"),
            within: unit("worktree:bb", Source::Worktree, "/Users/me/code/app"),
        }]);
        assert_eq!(
            refusal(&error, Some(Path::new("/Users/me"))),
            "~/code/app/target [project:aa] was left out, but it lies inside \
             ~/code/app [worktree:bb], which would be removed whole.\n\
             Nothing was removed. To keep both, add --skip worktree:bb."
        );
        let unknown = OneButtonError::UnknownReferences(vec!["typo".to_string()]);
        assert_eq!(refusal(&unknown, None), unknown.to_string());
    }
}
