//! One pass over a unit's tree: its size, its file count, its newest change and
//! how much of it is stale. The pass fails closed: whatever it could not read
//! makes the result incomplete, with the first reason stated.

use super::*;
use crate::safety::StaleEntryPolicy;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeStats {
    /// Bytes in files whose *own* age satisfies the stale-entry policy, when the
    /// caller supplied one. Zero when it did not.
    pub stale_bytes: u64,
    /// How many files that subset holds.
    pub stale_file_count: u64,
    pub logical: u64,
    pub allocated: u64,
    pub file_count: usize,
    pub newest_mtime: Option<SystemTime>,
    pub complete: bool,
    pub incomplete_reason: Option<String>,
    pub inspection_issue: Option<ScanGapKind>,
    /// Entries the walk did not account for: excluded, blacklisted, protected,
    /// unreadable, or beyond the depth limit.
    pub skipped_entries: u64,
}

impl TreeStats {
    pub(super) fn size(&self) -> FileSize {
        FileSize::new(self.logical, Some(self.allocated))
    }

    pub(super) fn newest_modified_seconds(&self) -> Option<u64> {
        self.newest_mtime.and_then(unix_seconds)
    }

    /// Counts an entry the walk could not account for. The first reason stays:
    /// it is the one nearest to where the walk began to miss things.
    fn miss(&mut self, issue: ScanGapKind, reason: impl FnOnce() -> String) {
        self.complete = false;
        self.skipped_entries += 1;
        if self.incomplete_reason.is_none() {
            self.incomplete_reason = Some(reason());
            self.inspection_issue = Some(issue);
        }
    }

    fn absorb(&mut self, child: TreeStats) {
        if !child.complete {
            self.complete = false;
            if self.incomplete_reason.is_none() {
                self.incomplete_reason = child.incomplete_reason;
                self.inspection_issue = child.inspection_issue;
            }
        }
        self.logical += child.logical;
        self.allocated += child.allocated;
        self.file_count += child.file_count;
        self.stale_bytes += child.stale_bytes;
        self.stale_file_count += child.stale_file_count;
        self.skipped_entries += child.skipped_entries;
        // `None` orders before every time, so the newest known one wins.
        self.newest_mtime = self.newest_mtime.max(child.newest_mtime);
    }
}

/// Exclusive local work inside the already single-pass age/size traversal.
/// One aggregate per signature is emitted; paths and per-entry events are not.
#[derive(Default)]
pub(super) struct TreePhaseTimings {
    pub(super) metadata_and_links: Duration,
    pub(super) age_evaluation: Duration,
    pub(super) size_accounting: Duration,
}

/// One tree measurement in progress.
pub(super) struct TreeStatsWalk<'a> {
    pub(super) context: &'a WalkContext<'a>,
    pub(super) policy: &'a TreeObservationPolicy,
    pub(super) phases: TreePhaseTimings,
}

impl<'a> TreeStatsWalk<'a> {
    pub(super) fn new(context: &'a WalkContext<'a>, policy: &'a TreeObservationPolicy) -> Self {
        Self {
            context,
            policy,
            phases: TreePhaseTimings::default(),
        }
    }

    pub(super) fn measure(
        &mut self,
        path: &Path,
        stale_policy: Option<StaleEntryPolicy>,
    ) -> TreeStats {
        self.entry(path, 0, stale_policy)
    }

    fn entry(
        &mut self,
        path: &Path,
        depth: usize,
        stale_policy: Option<StaleEntryPolicy>,
    ) -> TreeStats {
        let environment = self.context.environment;
        let max_depth = self.context.limits.max_depth;
        let mut stats = TreeStats {
            complete: true,
            ..TreeStats::default()
        };
        if self.context.cancellation.is_cancelled() {
            stats.miss(ScanGapKind::Cancelled, || cancelled(path));
            return stats;
        }

        self.context.counters.visit_entry();
        if depth > max_depth {
            stats.miss(ScanGapKind::DepthLimit, || {
                format!(
                    "Directory depth limit of {} exceeded at {}",
                    max_depth,
                    path.display()
                )
            });
            return stats;
        }

        let metadata_started = Instant::now();
        let observation = fs::symlink_metadata(path).and_then(|metadata| {
            SymlinkGuard::is_symlink_from_metadata(path, &metadata)
                .map(|is_link| (metadata, is_link))
        });
        self.phases.metadata_and_links += metadata_started.elapsed();
        let (metadata, is_link) = match observation {
            Ok(observation) => observation,
            Err(error) => {
                stats.miss(inspection_issue_for_io(environment, path, &error), || {
                    format!("Failed to read metadata for {}: {}", path.display(), error)
                });
                return stats;
            }
        };

        // Signed app bundles are protected by macOS App Management (TCC):
        // chmod and deletion inside them fail with EPERM even for the owning
        // user, so generic cleanup can never succeed. Treat any bundle in the
        // tree like an unreadable subtree and fail closed.
        //
        // A signature whose policy permits bundles (owner-guarded build
        // output) measures built products as content. If macOS still refuses
        // one at removal, execution reports that entry as a failure.
        if !self.context.permit_application_bundles
            && metadata.is_dir()
            && path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        {
            stats.miss(ScanGapKind::SafetyProtected, || {
                format!(
                    "Protected application bundle encountered in {}",
                    path.display()
                )
            });
            return stats;
        }

        stats.newest_mtime = metadata.modified().ok();
        // The walk refuses an indirection and accounts for the link itself;
        // `SymlinkGuard` is the same classifier size.rs uses, so a junction is
        // a boundary in both walks rather than only in one.
        if is_link || metadata.is_file() {
            self.account_file(path, &metadata, stale_policy, &mut stats);
        } else if metadata.is_dir() {
            // Nothing inside structured state is stale on its own.
            let stale_policy = stale_policy.filter(|_| {
                CandidateFacts::read(path, &metadata)
                    .structured_state
                    .is_none()
            });
            self.directory(path, depth, stale_policy, &mut stats);
        }
        stats
    }

    fn account_file(
        &mut self,
        path: &Path,
        metadata: &fs::Metadata,
        stale_policy: Option<StaleEntryPolicy>,
        stats: &mut TreeStats,
    ) {
        let size_started = Instant::now();
        stats.logical = metadata.len();
        stats.allocated = allocated_bytes(path, metadata);
        stats.file_count = 1;
        self.phases.size_accounting += size_started.elapsed();

        // The entry's own verdict, from the entry's own facts. The execution
        // guard evaluates the same predicate for the same file, so the estimate
        // and the deletion agree by construction.
        let Some(policy) = stale_policy else {
            return;
        };
        let age_started = Instant::now();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if policy.allows(
            &name,
            crate::safety::stale::entry_kind(metadata),
            crate::safety::stale::is_executable(metadata),
            stats.newest_mtime,
            SystemTime::now(),
        ) {
            stats.stale_bytes = stats.allocated;
            stats.stale_file_count = 1;
        }
        self.phases.age_evaluation += age_started.elapsed();
    }

    fn directory(
        &mut self,
        path: &Path,
        depth: usize,
        stale_policy: Option<StaleEntryPolicy>,
        stats: &mut TreeStats,
    ) {
        let environment = self.context.environment;
        self.context.counters.directory_read();
        let entries = match fs::read_dir(path) {
            Ok(entries) => entries,
            Err(error) => {
                stats.miss(inspection_issue_for_io(environment, path, &error), || {
                    format!(
                        "Failed to read directory {}: {}",
                        path.display(),
                        describe_inspection_error(environment, path, &error)
                    )
                });
                return;
            }
        };
        for entry in entries {
            if self.context.cancellation.is_cancelled() {
                stats.miss(ScanGapKind::Cancelled, || cancelled(path));
                break;
            }
            let child = match entry {
                Ok(entry) => entry.path(),
                Err(error) => {
                    stats.miss(inspection_issue_for_io(environment, path, &error), || {
                        format!(
                            "Failed to read entry in {}: {}",
                            path.display(),
                            describe_inspection_error(environment, path, &error)
                        )
                    });
                    continue;
                }
            };
            // Left out on purpose, so the measurement stays complete.
            if self.policy.blacklist.is_blacklisted(&child)
                || self.policy.exclusions.is_excluded(&child)
            {
                stats.skipped_entries += 1;
                continue;
            }
            stats.absorb(self.entry(&child, depth + 1, stale_policy));
        }
    }
}

fn cancelled(path: &Path) -> String {
    format!("Scan cancelled while measuring {}", path.display())
}

fn allocated_bytes(path: &Path, metadata: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        let _ = path;
        std::os::unix::fs::MetadataExt::blocks(metadata) * 512
    }
    #[cfg(windows)]
    {
        crate::scanner::get_allocated_size(path).unwrap_or(metadata.len())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        metadata.len()
    }
}
