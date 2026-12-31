use super::observation::{NoRootProgress, ScanLimits, TraversalCounters};
use super::observation::{SignatureScan, WalkContext};
use super::size::{describe_inspection_error, inspection_issue_for_io};
use crate::models::ScanGapKind;
use crate::models::{
    classify_structured_state, AgeObservation, CacheSizeSemantics, CleanStrategy, CleanupOwnership,
    CleanupUnit, EligibilityGate, EntryKind, FileSize, NeatiError, ObservationQuality, PathFacts,
    ScanItem, Signature, StaleEntryObservation, StructuredStateKind,
};
use crate::safety::SymlinkGuard;
use crate::scanner::{PathMeasurement, SizeCalculator};
use crate::signatures::SignatureLoader;
use neati_platform::PlatformEnvironment;
use rayon::ThreadPool;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

pub struct DirectoryScanner;

/// Pure path-policy vocabulary reused during one tree observation. Fresh
/// metadata and cancellation checks stay at every recursive entry; this value
/// has no filesystem identity or cleanup authorization in it.
struct TreeObservationPolicy {
    blacklist: crate::safety::blacklist::PreparedBlacklist,
    exclusions: crate::signatures::exclusions::PreparedExclusions,
}

impl TreeObservationPolicy {
    fn new(exclusions: &[String], environment: &PlatformEnvironment) -> Self {
        Self {
            blacklist: crate::safety::Blacklist::prepare(environment),
            exclusions: crate::signatures::exclusions::PreparedExclusions::new(
                exclusions,
                environment,
            ),
        }
    }
}

#[derive(Default)]
struct SignatureTimings {
    root_expansion: Duration,
    policy_preparation: Duration,
    tree_measurement: Duration,
    child_enumeration: Duration,
    metadata_and_links: Duration,
    age_evaluation: Duration,
    size_accounting: Duration,
    use_checks: Duration,
    child_classification: Duration,
    traversal: Duration,
    measured_aged_children: bool,
}

impl SignatureTimings {
    fn spans(self, signature: &Signature) -> Vec<neati_core::domain::scan::ScanSpan> {
        let mut phases = vec![
            ("root_expansion", self.root_expansion),
            ("use_checks", self.use_checks),
        ];
        if self.measured_aged_children {
            phases.extend([
                ("aged.policy_preparation", self.policy_preparation),
                ("aged.tree_measurement", self.tree_measurement),
                ("aged.metadata_and_links", self.metadata_and_links),
                ("aged.age_evaluation", self.age_evaluation),
                ("aged.size_accounting", self.size_accounting),
                ("aged.traversal_and_policy", self.traversal),
                ("aged.child_classification", self.child_classification),
                (
                    "aged.enumeration_and_classification",
                    self.child_enumeration,
                ),
            ]);
        }
        phases
            .into_iter()
            .map(|(phase, duration)| neati_core::domain::scan::ScanSpan {
                source_id: format!("{}.{}", signature.id, phase),
                duration_ms: duration.as_millis().min(u128::from(u64::MAX)) as u64,
            })
            .collect()
    }
}

/// One concrete root a catalog pattern authorizes.
///
/// `key` is the part of the path the pattern did not spell out — the matched
/// application, package, or profile — so two matches of one pattern never share
/// an item identity. A literal pattern produces one root with no key, and its
/// identity is exactly what it has always been.
struct SignatureRoot {
    path: std::path::PathBuf,
    key: Option<String>,
}

mod aged_children;
mod aged_measurement;
mod root_scan;
mod tree_stats;
use root_scan::RootScan;
pub use tree_stats::TreeStats;
use tree_stats::TreeStatsWalk;

fn unix_seconds(time: SystemTime) -> Option<u64> {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_secs())
}

/// What the filesystem states about a candidate, in the terms the shared rule
/// uses: the entry kind, whether it is executable, and whether the name alone
/// already marks it as structured state.
struct CandidateFacts {
    entry_kind: EntryKind,
    structured_state: Option<StructuredStateKind>,
}

impl CandidateFacts {
    fn read(path: &std::path::Path, metadata: &fs::Metadata) -> Self {
        let entry_kind = if metadata.is_dir() {
            EntryKind::Directory
        } else if metadata.is_file() {
            EntryKind::File
        } else {
            EntryKind::Other
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let structured_state = classify_structured_state(
            PathFacts::new(&name, entry_kind)
                .executable(crate::safety::stale::is_executable(metadata)),
        );
        Self {
            entry_kind,
            structured_state,
        }
    }
}

/// Windows may report a missing child when its existing parent is a file.
/// Keep that blocked namespace observable instead of treating it as absent.
fn qualify_manual_ancestor_error(error: NeatiError) -> Option<NeatiError> {
    let NeatiError::Missing(missing_path) = &error else {
        return Some(error);
    };
    let Some(parent) = Path::new(missing_path).parent() else {
        return Some(error);
    };
    let io_error = |error: std::io::Error| match error.kind() {
        std::io::ErrorKind::PermissionDenied => {
            NeatiError::PermissionDenied(parent.display().to_string())
        }
        _ => NeatiError::Io(error.to_string()),
    };
    let metadata = match fs::symlink_metadata(parent) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => return Some(io_error(error)),
    };
    match SymlinkGuard::is_symlink_from_metadata(parent, &metadata) {
        Ok(true) => Some(NeatiError::SymlinkEscape(format!(
            "Path ancestor is a symlink or reparse escape: {}",
            parent.display()
        ))),
        Ok(false) if metadata.is_dir() => None,
        Ok(false) => Some(NeatiError::Io(format!(
            "Path ancestor is not a directory: {}",
            parent.display()
        ))),
        Err(error) => Some(io_error(error)),
    }
}

impl DirectoryScanner {
    /// Scan with explicit owner observations and default traversal bounds.
    pub fn scan_signature(
        signature: &Signature,
        environment: &PlatformEnvironment,
        cancellation: &dyn crate::models::CancellationProbe,
        running_apps: &crate::applications::RunningApplications,
    ) -> Vec<ScanItem> {
        // A walk nobody is watching: default bounds, counters nobody reads, no
        // progress listener. It behaves exactly like a watched walk.
        let counters = TraversalCounters::default();
        let context = WalkContext::new(
            environment,
            cancellation,
            ScanLimits::default(),
            &counters,
            &NoRootProgress,
        );
        Self::scan_signature_with_context(
            signature,
            None,
            &context,
            EligibilityGate::Open,
            running_apps,
        )
        .items
    }

    pub fn scan_signature_with_context(
        signature: &Signature,
        pool: Option<&ThreadPool>,
        context: &WalkContext<'_>,
        gate: EligibilityGate,
        running_apps: &crate::applications::RunningApplications,
    ) -> SignatureScan {
        let mut items = Vec::new();
        let mut scanned_roots = Vec::new();
        let mut seen_roots = std::collections::HashSet::new();
        let mut selector_incomplete = false;
        let mut timings = SignatureTimings::default();

        // If signature has no explicit file paths (e.g. Docker commands), return early or handle in Docker adapter
        if signature.paths.is_empty() {
            return SignatureScan::new(items);
        }

        let unit_is_root = !signature.unit_kind().is_enumerated_child();

        for (idx, pattern) in signature.paths.iter().enumerate() {
            if context.cancellation.is_cancelled() {
                break;
            }
            let expansion_started = Instant::now();
            let Some(path_buf) = SignatureLoader::expand_path(pattern, context.environment) else {
                timings.root_expansion += expansion_started.elapsed();
                continue;
            };

            // The pattern's traversal is consumed page by page: a namespace
            // larger than one page is walked across pages rather than cut off
            // at the first one, so every parent is evaluated and the tail of a
            // large namespace is reachable. Cancellation stops between pages,
            // and what was covered before it did stays a lower bound the scan
            // reports as one.
            let (roots, failures, incomplete) =
                Self::signature_roots(&path_buf, context.environment, context.cancellation);
            timings.root_expansion += expansion_started.elapsed();
            selector_incomplete |= incomplete;

            items.extend(failures.iter().enumerate().map(|(position, failure)| {
                let branch = RootScan {
                    context,
                    pool,
                    signature,
                    gate,
                    root: &failure.path,
                    index: idx,
                    key: None,
                };
                branch.unreadable_branch(failure, (failures.len() > 1).then_some(position))
            }));

            // One pattern can name many roots (`Application Support/*/GPUCache`),
            // and each root is scanned on its own so nothing about one match
            // decides another. A pattern with no selector yields exactly one
            // root and keeps its historical identity.
            for root in roots {
                if context.cancellation.is_cancelled() {
                    break;
                }
                let root_path = root.path.clone();
                // Catalog exclusions apply to selected roots as well as their
                // contents, so advisory discovery can defer to an exact owner.
                if crate::signatures::exclusions::is_excluded(
                    &root_path,
                    &signature.exclusions,
                    context.environment,
                ) {
                    continue;
                }
                let flavor = context.environment.flavor();
                let key = neati_platform::path_algebra::fold(
                    &neati_platform::path_algebra::normalize(&root_path.to_string_lossy(), flavor),
                    flavor,
                );
                if !seen_roots.insert(key) {
                    continue;
                }
                // The root is reported before it is read: a scan spends its
                // time inside one root, so this is what lets the interface say
                // where it is rather than only that it is running.
                context.progress.root_started(signature, &root_path);
                if context.cancellation.is_cancelled() {
                    break;
                }
                scanned_roots.push(root_path.clone());
                let root = RootScan {
                    context,
                    pool,
                    signature,
                    gate,
                    root: &root_path,
                    index: idx,
                    key: root.key.as_deref(),
                };
                let Some(min_age_days) = signature.min_age_days else {
                    items.push(root.fixed_unit());
                    continue;
                };
                if unit_is_root {
                    items.push(root.aged_unit(min_age_days));
                    continue;
                }
                let started = Instant::now();
                let previous_measurement = timings.tree_measurement;
                let previous_preparation = timings.policy_preparation;
                timings.measured_aged_children = true;
                items.extend(root.aged_children(min_age_days, &mut timings));
                timings.child_enumeration += started
                    .elapsed()
                    .saturating_sub(timings.tree_measurement - previous_measurement)
                    .saturating_sub(timings.policy_preparation - previous_preparation);
            }
        }

        // A keep-newest signature (#480) states which unit its siblings show
        // to be in use. The planner and the execution guard list the siblings
        // again rather than trust this fact.
        if crate::models::retains_newest_version(&signature.id) {
            crate::scanner::retention::annotate(&mut items);
        }

        // A selection is derived from the facts above, so it is applied after
        // every field is set: only an auto-cleanable unit with reclaimable
        // bytes may be pre-selected.
        let use_started = Instant::now();
        // One batched open-file observation for the whole signature instead
        // of one lsof per unit (#493); each unit still gets its own verdict.
        let open_file_paths: Vec<std::path::PathBuf> = items
            .iter()
            .filter(|item| item.risk != crate::models::RiskTier::Manual)
            .filter_map(|item| {
                signature
                    .process_guard_for(Path::new(&item.path), context.environment)
                    .open_file_path()
                    .map(Path::to_path_buf)
            })
            .collect();
        if open_file_paths.len() > 1 {
            running_apps
                .prefetch_open_files(&open_file_paths, &|| context.cancellation.is_cancelled());
        }
        for item in &mut items {
            if item.risk != crate::models::RiskTier::Manual {
                let guard = signature.process_guard_for(Path::new(&item.path), context.environment);
                if !guard.is_empty() {
                    match running_apps.running_executables_with_cancellation(&guard, &|| {
                        context.cancellation.is_cancelled()
                    }) {
                        Some(names) => item.owner_running |= !names.is_empty(),
                        None => {
                            item.quality = ObservationQuality::Unavailable;
                            item.incomplete_reason =
                                Some("Owner process state could not be verified".into());
                            item.inspection_issue = Some(ScanGapKind::OwnerStateUnknown);
                        }
                    }
                }
            }
            let disposition = item.derive_disposition();
            item.disposition = disposition;
            item.is_selected = item.is_pre_selectable();
        }
        timings.use_checks += use_started.elapsed();

        SignatureScan {
            items,
            roots: scanned_roots,
            selector_incomplete,
            spans: timings.spans(signature),
        }
    }

    /// The concrete roots one pattern authorizes, alongside any branches that
    /// failed to enumerate due to permission or I/O errors.
    ///
    /// A literal pattern is its own root; a selector pattern is expanded once,
    /// deterministically, and produces one entry per match with the key that
    /// distinguishes them.
    fn signature_roots(
        expanded: &std::path::Path,
        environment: &PlatformEnvironment,
        cancellation: &dyn crate::models::CancellationProbe,
    ) -> (
        Vec<SignatureRoot>,
        Vec<neati_platform::selector::SelectionFailure>,
        bool,
    ) {
        let text = expanded.to_string_lossy().into_owned();
        if !neati_platform::selector::PathSelector::is_pattern(&text) {
            return (
                vec![SignatureRoot {
                    path: expanded.to_path_buf(),
                    key: None,
                }],
                Vec::new(),
                false,
            );
        }

        let Ok(selector) =
            neati_platform::selector::PathSelector::parse(&text, environment.flavor())
        else {
            // The catalog refuses a malformed selector at load time; a pattern
            // that reaches here is refused rather than treated as a literal
            // directory name.
            crate::diagnostics::log_error(
                "scanner",
                &format!("Refused a malformed catalog pattern: {text}"),
            );
            return (Vec::new(), Vec::new(), false);
        };

        let mut matches = Vec::new();
        let mut failures = Vec::new();
        let mut cursor = None;
        let mut incomplete = false;
        loop {
            let page = match selector.expand_page(environment.flavor(), cursor.as_ref()) {
                Ok(page) => page,
                Err(lost) => {
                    // A position that no longer names the same enumeration is
                    // not resumed into: the scan reports what it could not
                    // cover instead of claiming roots it never inspected.
                    crate::diagnostics::log_error(
                        "scanner",
                        &format!("Could not continue the traversal of `{text}`: {lost}"),
                    );
                    incomplete = true;
                    break;
                }
            };
            matches.extend(page.matches);
            failures.extend(page.failures);
            match page.continuation {
                Some(next) => {
                    cursor = Some(next);
                    if cancellation.is_cancelled() {
                        // Stopping between pages is the only way a traversal
                        // ends early, and the scan says so rather than
                        // presenting a partial enumeration as the whole one.
                        incomplete = true;
                        break;
                    }
                }
                None => break,
            }
        }
        let roots = matches
            .into_iter()
            .map(|path| {
                let key = selector
                    .match_key(&path.to_string_lossy(), environment.flavor())
                    .unwrap_or_default();
                SignatureRoot {
                    path,
                    key: Some(key),
                }
            })
            .collect();
        (roots, failures, incomplete)
    }

    /// Measures directory statistics (size, count, newest mtime) in a single recursive pass.
    /// Marks complete = false if any error, symlink escape, or depth cutoff occurs.
    pub fn measure_tree_stats(
        context: &WalkContext<'_>,
        path: &Path,
        exclusions: &[String],
        stale_policy: Option<crate::safety::StaleEntryPolicy>,
    ) -> TreeStats {
        let policy = TreeObservationPolicy::new(exclusions, context.environment);
        TreeStatsWalk::new(context, &policy).measure(path, stale_policy)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod aged_pool_tests;
