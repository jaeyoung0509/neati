//! Membership and naming of the one-button set. Pure: no I/O, no ports.
//!
//! The backend decides membership — `select_quick_clean_safe_candidates` for
//! caches and `developer_artifacts::preselection` for project build output.
//! This module only names each member with a reference a person or an agent
//! can repeat, and narrows the set. A reference never adds anything: one that
//! is not in this run's set refuses the whole run, because a mistyped `--skip`
//! would otherwise remove the very thing someone asked to keep. So does one
//! that was left out but lies inside a folder the run would remove whole.

use std::collections::{BTreeSet, HashMap, HashSet};

use unicode_normalization::UnicodeNormalization;

use crate::models::{
    Category, DeveloperArtifactKind, DeveloperArtifactScanResult, ScanResult, WorktreeInventory,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Cache,
    Project,
    Worktree,
}

/// What a unit is: a cache of this category, or this build output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    Cache(Category),
    Build(DeveloperArtifactKind),
    Worktree,
}

impl UnitKind {
    /// What a person reads. `--json` states a value of its own (`cli::clean`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Cache(category) => category_label(category),
            Self::Build(kind) => kind.label(),
            Self::Worktree => "worktree",
        }
    }
}

/// One unit the run would remove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// What `--only` and `--skip` accept. Stable across runs for the same
    /// location; it is a name for a backend-chosen unit, never a path.
    pub reference: String,
    pub source: Source,
    pub name: String,
    pub kind: UnitKind,
    pub path: String,
    pub bytes: u64,
    /// The identity the backend plan is built from.
    pub backend_id: String,
}

/// The members of `scan` the backend chose (`chosen_ids`), in scan order.
pub fn cache_candidates(scan: &ScanResult, chosen_ids: &[String]) -> Vec<Candidate> {
    let chosen: HashSet<&String> = chosen_ids.iter().collect();
    scan.categories
        .iter()
        .flat_map(|category| category.items.iter())
        .filter(|item| chosen.contains(&item.id))
        .map(|item| Candidate {
            reference: cache_reference(&item.id),
            source: Source::Cache,
            name: item.name.clone(),
            kind: UnitKind::Cache(item.category),
            path: item.path.clone(),
            bytes: item.cleanable_bytes(),
            backend_id: item.id.clone(),
        })
        .collect()
}

/// The name of a cache unit on a command line. An id ends in the name of the
/// folder it stands for, and any program may name a folder: what a shell would
/// interpret is replaced, because an agent pastes references into commands, and
/// a digest of the real id keeps two units apart.
pub fn cache_reference(id: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._:/@+-".contains(c);
    if !id.starts_with('-') && id.chars().all(plain) {
        return id.to_string();
    }
    let shown: String = id
        .trim_start_matches('-')
        .chars()
        .map(|c| if plain(c) { c } else { '_' })
        .collect();
    format!("{shown}~{}", &crate::hash::sha256_hex(id.as_bytes())[..8])
}

/// The build output the backend preselected. One member may lie inside another;
/// [`narrow`] settles which of them is removed.
pub fn project_candidates(result: &DeveloperArtifactScanResult) -> Vec<Candidate> {
    result
        .items
        .iter()
        .filter(|item| item.selected_by_default)
        .map(|item| Candidate {
            reference: artifact_reference(&item.path, item.kind),
            source: Source::Project,
            name: item.project_name.clone(),
            kind: UnitKind::Build(item.kind),
            path: item.path.clone(),
            bytes: item.allocated_bytes,
            backend_id: item.id.clone(),
        })
        .collect()
}

/// The finished worktrees the person's rule includes. Their ids are already
/// location-derived (`worktree:` + digest), so they are the references.
pub fn worktree_candidates(inventory: &WorktreeInventory) -> Vec<Candidate> {
    inventory
        .items
        .iter()
        .filter(|item| item.selected_by_default && item.is_removable())
        .map(|item| Candidate {
            reference: item.id.clone(),
            source: Source::Worktree,
            name: item.name.clone(),
            kind: UnitKind::Worktree,
            path: item.path.clone(),
            bytes: item.allocated_bytes,
            backend_id: item.id.clone(),
        })
        .collect()
}

/// A short, repeatable name for a project unit. Scan IDs for project output
/// are per scan, so the reference is derived from the location instead.
pub fn project_reference(path: &str) -> String {
    let digest = crate::hash::sha256_hex(path_key(path).as_bytes());
    format!("project:{}", &digest[..12])
}

/// The reference of one project item. A trim of superseded Cargo units shares
/// its build folder's path, so it gets its own location-derived name (#537).
pub fn artifact_reference(path: &str, kind: crate::models::DeveloperArtifactKind) -> String {
    if kind == crate::models::DeveloperArtifactKind::CargoStaleUnits {
        let digest =
            crate::hash::sha256_hex(format!("{}#superseded-units", path_key(path)).as_bytes());
        format!("project:{}", &digest[..12])
    } else {
        project_reference(path)
    }
}

/// What one run removes, out of every member the backend chose.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Selected {
    pub chosen: Vec<Candidate>,
    pub covered: Vec<Covered>,
}

/// A member that lies inside a chosen unit and goes with it. The unit around
/// it already counts its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Covered {
    pub reference: String,
    /// The reference of the chosen unit around it.
    pub within: String,
}

/// A unit that was left out and the chosen one that would take it along.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub left_out: Candidate,
    pub within: Candidate,
}

/// Why references could not be applied. Nothing is chosen then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// They name nothing in this run's set.
    Unknown(Vec<String>),
    /// They leave out units that lie inside a chosen one.
    Held(Vec<Held>),
}

/// Applies `only` and `skip`, and settles members that lie inside each other.
///
/// Every reference must name a member. `skip` leaves a unit out with
/// everything in it, unless `only` names a part of it. A unit that was left
/// out is never lost with the folder around it: that refuses the whole run.
/// Of two chosen units where one lies inside the other, only the outer one is
/// removed, so its bytes count once.
pub fn narrow(
    candidates: Vec<Candidate>,
    only: &[String],
    skip: &[String],
) -> Result<Selected, Refusal> {
    let known: HashSet<&str> = candidates
        .iter()
        .map(|candidate| candidate.reference.as_str())
        .collect();
    let unknown: BTreeSet<&str> = only
        .iter()
        .chain(skip)
        .map(String::as_str)
        .filter(|reference| !known.contains(reference))
        .collect();
    if !unknown.is_empty() {
        return Err(Refusal::Unknown(
            unknown.into_iter().map(str::to_string).collect(),
        ));
    }
    let only: HashSet<&str> = only.iter().map(String::as_str).collect();
    let skip: HashSet<&str> = skip.iter().map(String::as_str).collect();
    let locations: Vec<String> = candidates
        .iter()
        .map(|candidate| location(&candidate.path))
        .collect();
    let is_skipped = |index: usize| skip.contains(candidates[index].reference.as_str());
    let skipped: HashSet<&str> = (0..candidates.len())
        .filter(|index| is_skipped(*index))
        .map(|index| locations[index].as_str())
        .collect();
    let chosen: Vec<usize> = (0..candidates.len())
        .filter(|index| !is_skipped(*index))
        .filter(|index| {
            if only.is_empty() {
                !up_from(&locations[*index]).any(|folder| skipped.contains(folder))
            } else {
                only.contains(candidates[*index].reference.as_str())
            }
        })
        .collect();

    let mut chosen_at: HashMap<&str, usize> = HashMap::new();
    for index in &chosen {
        chosen_at.entry(&locations[*index]).or_insert(*index);
    }
    // The outermost chosen unit that holds a member, other than itself.
    let around = |index: usize| {
        up_from(&locations[index])
            .filter_map(|folder| chosen_at.get(folder).copied())
            .filter(|outer| *outer != index)
            .last()
    };
    let held: Vec<Held> = (0..candidates.len())
        .filter(|index| is_skipped(*index))
        .filter_map(|index| {
            around(index).map(|outer| Held {
                left_out: candidates[index].clone(),
                within: candidates[outer].clone(),
            })
        })
        .collect();
    if !held.is_empty() {
        return Err(Refusal::Held(held));
    }

    let mut selected = Selected::default();
    for index in chosen {
        let candidate = &candidates[index];
        // Two caches are left to the cache planner, which knows which of its
        // rules owns a location.
        let outer = around(index)
            .map(|outer| &candidates[outer])
            .filter(|outer| [candidate.source, outer.source] != [Source::Cache; 2]);
        match outer {
            Some(outer) => selected.covered.push(Covered {
                reference: candidate.reference.clone(),
                within: outer.reference.clone(),
            }),
            None => selected.chosen.push(candidate.clone()),
        }
    }
    Ok(selected)
}

pub fn category_label(category: crate::models::Category) -> &'static str {
    match category {
        crate::models::Category::Ai => "AI tools",
        crate::models::Category::Developer => "Developer tools",
        crate::models::Category::Container => "Containers",
        crate::models::Category::Model => "Models",
        crate::models::Category::System => "System",
    }
}

fn path_key(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        trimmed.to_string()
    }
}

/// How two members' places are compared: without case and without the Unicode
/// form, because Git may spell a folder differently from the disk. Where two
/// such names are different folders, the run only becomes more careful.
fn location(path: &str) -> String {
    path_key(path).nfd().flat_map(char::to_lowercase).collect()
}

/// `location` itself, then every folder around it, nearest first.
fn up_from(location: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(location), |inner| {
        inner.rfind('/').map(|end| &inner[..end])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(reference: &str) -> Candidate {
        Candidate {
            reference: reference.to_string(),
            source: Source::Cache,
            name: reference.to_string(),
            kind: UnitKind::Cache(Category::System),
            path: format!("/Users/me/Library/Caches/{reference}"),
            bytes: 1,
            backend_id: reference.to_string(),
        }
    }

    fn references(candidates: &[Candidate]) -> Vec<&str> {
        candidates
            .iter()
            .map(|candidate| candidate.reference.as_str())
            .collect()
    }

    #[test]
    fn no_filters_keep_the_whole_backend_set() {
        let kept = narrow(vec![candidate("a"), candidate("b")], &[], &[]).expect("no filters");
        assert_eq!(references(&kept.chosen), ["a", "b"]);
    }

    #[test]
    fn only_and_skip_narrow_and_never_widen() {
        let set = || vec![candidate("a"), candidate("b"), candidate("c")];
        let only = narrow(set(), &["a".into(), "c".into()], &[]).expect("known refs");
        assert_eq!(references(&only.chosen), ["a", "c"]);
        let skipped = narrow(set(), &[], &["b".into()]).expect("known ref");
        assert_eq!(references(&skipped.chosen), ["a", "c"]);
        let both = narrow(set(), &["a".into(), "b".into()], &["b".into()]).expect("known refs");
        assert_eq!(references(&both.chosen), ["a"]);
    }

    #[test]
    fn an_unknown_reference_refuses_the_whole_run() {
        // A path or a reviewable item's id is not in the set, so it cannot be
        // smuggled in through --only.
        let refused = narrow(vec![candidate("a")], &["/Users/me/Documents".into()], &[]);
        assert!(refused.is_err());
        // A mistyped --skip must not quietly remove what it meant to keep.
        let refused = narrow(vec![candidate("a"), candidate("b")], &[], &["bb".into()]);
        assert_eq!(
            refused.expect_err("unknown skip"),
            Refusal::Unknown(vec!["bb".to_string()])
        );
    }

    #[test]
    fn a_cache_reference_holds_nothing_a_shell_interprets() {
        let plain = "system.intensive.user_app_caches/com.example.app";
        assert_eq!(cache_reference(plain), plain);
        for name in [
            "x/$(id)",
            "x/a b",
            "x/`id`",
            "x/a;id",
            "x/a'b",
            "x/a\nb",
            "-x",
            "x/\u{202e}b",
        ] {
            let reference = cache_reference(name);
            assert!(reference.starts_with('x'), "{reference}");
            assert!(
                reference
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "/_~".contains(c)),
                "{reference}"
            );
            assert_eq!(reference, cache_reference(name));
        }
        assert_ne!(cache_reference("x/a b"), cache_reference("x/a  b"));
    }

    #[test]
    fn project_references_are_stable_and_path_shaped_only_by_hash() {
        let first = project_reference("/Users/me/code/app/target");
        assert_eq!(first, project_reference("/Users/me/code/app/target/"));
        assert_ne!(first, project_reference("/Users/me/code/other/target"));
        assert!(first.starts_with("project:"));
        assert!(!first.contains('/'));
    }

    fn artifact(path: &str, selected_by_default: bool) -> crate::models::DeveloperArtifact {
        crate::models::DeveloperArtifact {
            id: format!("scan-local-{path}"),
            workspace_id: "workspace".to_string(),
            project_name: "app".to_string(),
            ecosystem: crate::models::DeveloperEcosystem::Rust,
            kind: crate::models::DeveloperArtifactKind::CargoTarget,
            path: path.to_string(),
            logical_bytes: 10,
            allocated_bytes: 10,
            file_count: 1,
            newest_mtime: None,
            rebuild_hint: None,
            evidence: Vec::new(),
            ownership: crate::models::ArtifactOwnershipEvidence::VerifiedGenerated,
            status: crate::models::DeveloperArtifactStatus::Complete,
            incomplete_reason: None,
            selected_by_default,
            reviewable: true,
            project_last_activity: None,
            clean_inclusion: crate::models::CleanInclusion::NotOffered,
            other_files: Some(Vec::new()),
        }
    }

    #[test]
    fn only_backend_preselected_build_output_is_offered_once() {
        let result = DeveloperArtifactScanResult {
            scan_id: "scan".to_string(),
            items: vec![
                artifact("/code/app/target/debug", true),
                artifact("/code/app/target", true),
                artifact("/code/app/node_modules", false),
                artifact("/code/lib/target", true),
            ],
            discovered_count: 4,
            measured_count: 4,
            skipped_entries: 0,
            cancelled: false,
            truncated: false,
            uninspected: Vec::new(),
        };
        let offered = narrow(project_candidates(&result), &[], &[]).expect("the whole set");
        let paths: Vec<&str> = offered
            .chosen
            .iter()
            .map(|item| item.path.as_str())
            .collect();
        assert_eq!(paths, ["/code/app/target", "/code/lib/target"]);
        let target = &offered.chosen[0];
        assert_eq!(
            target.kind,
            UnitKind::Build(DeveloperArtifactKind::CargoTarget)
        );
        assert_eq!(target.backend_id, "scan-local-/code/app/target");
        assert_eq!(target.reference, project_reference("/code/app/target"));
        assert_eq!(
            offered.covered,
            [Covered {
                reference: project_reference("/code/app/target/debug"),
                within: target.reference.clone(),
            }]
        );
    }

    fn at(reference: &str, source: Source, path: &str) -> Candidate {
        Candidate {
            source,
            path: path.to_string(),
            ..candidate(reference)
        }
    }

    /// A worktree that holds a build folder that holds another one.
    fn nested() -> Vec<Candidate> {
        vec![
            at("debug", Source::Project, "/code/app/target/debug"),
            at("target", Source::Project, "/code/app/target"),
            at("app", Source::Worktree, "/code/app"),
            at("old", Source::Project, "/code/app-old/target"),
        ]
    }

    fn held(outcome: Result<Selected, Refusal>) -> Vec<(String, String)> {
        match outcome.expect_err("refused") {
            Refusal::Held(held) => held
                .into_iter()
                .map(|held| (held.left_out.reference, held.within.reference))
                .collect(),
            other => panic!("{other:?}"),
        }
    }

    fn pair(left_out: &str, within: &str) -> (String, String) {
        (left_out.to_string(), within.to_string())
    }

    #[test]
    fn a_unit_inside_another_goes_with_the_outermost_one() {
        let all = narrow(nested(), &[], &[]).expect("the whole set");
        assert_eq!(references(&all.chosen), ["app", "old"]);
        let covered: Vec<_> = all
            .covered
            .iter()
            .map(|inner| (inner.reference.as_str(), inner.within.as_str()))
            .collect();
        assert_eq!(covered, [("debug", "app"), ("target", "app")]);
    }

    #[test]
    fn what_was_left_out_is_never_lost_with_the_folder_around_it() {
        let skip = |references: &[&str]| {
            let skip: Vec<String> = references.iter().map(|name| name.to_string()).collect();
            narrow(nested(), &[], &skip)
        };
        assert_eq!(held(skip(&["debug"])), [pair("debug", "app")]);
        // Leaving out the folder the message names is enough.
        let kept = skip(&["debug", "app"]).expect("both are left out");
        assert_eq!(references(&kept.chosen), ["old"]);
        assert!(kept.covered.is_empty());
        // Everything in a folder that was left out stays with it.
        let kept = skip(&["target"]);
        assert_eq!(held(kept), [pair("target", "app")]);
        // Naming only the outer one and leaving out its part is the same.
        let only = narrow(nested(), &["target".into()], &["debug".into()]);
        assert_eq!(held(only), [pair("debug", "target")]);
    }

    #[test]
    fn only_takes_a_part_and_leaves_what_is_around_it() {
        let only = |only: &[&str], skip: &[&str]| {
            let named = |names: &[&str]| -> Vec<String> {
                names.iter().map(|name| name.to_string()).collect()
            };
            narrow(nested(), &named(only), &named(skip)).expect("allowed")
        };
        assert_eq!(references(&only(&["target"], &[]).chosen), ["target"]);
        assert_eq!(references(&only(&["app"], &[]).chosen), ["app"]);
        let both = only(&["target", "app"], &[]);
        assert_eq!(references(&both.chosen), ["app"]);
        assert_eq!(references(&only(&["target"], &["app"]).chosen), ["target"]);
    }

    #[test]
    fn a_place_is_the_same_however_it_is_spelled() {
        // The disk keeps the name as it was typed; Git wrote it in another
        // case and the other Unicode form.
        let set = |worktree: &str| {
            vec![
                at("target", Source::Project, "/code/Caf\u{e9}/target"),
                at("app", Source::Worktree, worktree),
            ]
        };
        for worktree in ["/code/Caf\u{e9}", "/Code/cafe\u{301}/"] {
            let refused = narrow(set(worktree), &[], &["target".into()]);
            assert_eq!(held(refused), [pair("target", "app")], "{worktree}");
        }
        // A longer name is a neighbour, not the folder around it.
        let kept = narrow(set("/code/Caf"), &[], &["target".into()]).expect("neighbours");
        assert_eq!(references(&kept.chosen), ["app"]);
    }

    #[test]
    fn two_caches_are_left_to_the_cache_planner_unless_one_was_left_out() {
        let set = || {
            vec![
                at("all", Source::Cache, "/caches/tool"),
                at("part", Source::Cache, "/caches/tool/part"),
            ]
        };
        let both = narrow(set(), &[], &[]).expect("the whole set");
        assert_eq!(references(&both.chosen), ["all", "part"]);
        let refused = narrow(set(), &[], &["part".into()]);
        assert_eq!(held(refused), [pair("part", "all")]);
    }
}
