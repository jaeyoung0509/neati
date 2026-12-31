//! The one walk that measures a directory tree.
//!
//! The rules — what is excluded, what is protected, what a link contributes,
//! where the depth ends — are stated once here, whether the walk fans out on
//! the scan's pool or runs on the calling thread. Scheduling is the only
//! difference between the two, so a total never depends on which one ran.

use super::{cancelled_measurement_reason, inspection_issue_for_io, PathMeasurement};
use crate::models::{CancellationProbe, FileSize, ScanGapKind};
use crate::safety::SymlinkGuard;
use crate::scanner::observation::{ScanLimits, TraversalCounters, WalkContext};
use neati_platform::PlatformEnvironment;
use rayon::{Scope, ThreadPool};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

/// The stated path vocabulary of one measurement. Candidate metadata, links,
/// Windows aliases and cancellation remain fresh at every entry.
pub(super) struct MeasurementPolicy {
    pub(super) blacklist: crate::safety::blacklist::PreparedBlacklist,
    exclusions: crate::signatures::exclusions::PreparedExclusions,
    /// See [`WalkContext::permit_application_bundles`].
    permit_application_bundles: bool,
}

impl MeasurementPolicy {
    pub(super) fn new(exclusions: &[String], context: &WalkContext<'_>) -> Self {
        Self {
            blacklist: crate::safety::Blacklist::prepare(context.environment),
            exclusions: crate::signatures::exclusions::PreparedExclusions::new(
                exclusions,
                context.environment,
            ),
            permit_application_bundles: context.permit_application_bundles,
        }
    }

    fn skips(&self, path: &Path) -> bool {
        self.exclusions.is_excluded(path) || self.blacklist.is_blacklisted(path)
    }

    fn protects_bundle(&self, path: &Path, metadata: &fs::Metadata) -> bool {
        !self.permit_application_bundles
            && metadata.is_dir()
            && path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
    }
}

/// One reason a walk did not account for an entry.
///
/// A walk can hit several failures at once, so the reason a scan reports is
/// chosen by the walk's own order — shallowest first, then path, then message
/// — instead of by whichever worker happened to finish first. Two scans of one
/// tree therefore state the same reason, which is what makes a repeat-scan
/// comparison meaningful.
struct FailureRecord {
    depth: usize,
    path: String,
    message: String,
    issue: ScanGapKind,
}

impl FailureRecord {
    fn ranked(&self) -> (usize, &str, &str) {
        (self.depth, self.path.as_str(), self.message.as_str())
    }
}

/// What one directory's own files add up to, folded into the walk's totals
/// once per directory instead of once per entry.
#[derive(Default)]
struct DirectoryTotals {
    logical: u64,
    allocated: u64,
    files: usize,
    skipped: u64,
}

/// One measurement in progress: its rules, its bounds and its totals.
pub(super) struct TreeWalk<'a> {
    policy: &'a MeasurementPolicy,
    environment: &'a PlatformEnvironment,
    cancellation: &'a dyn CancellationProbe,
    limits: ScanLimits,
    counters: &'a TraversalCounters,
    logical: AtomicU64,
    allocated: AtomicU64,
    files: AtomicUsize,
    skipped: AtomicU64,
    /// The first failure in the walk's own order. A walk with none is complete.
    failure: Mutex<Option<FailureRecord>>,
    /// Queued directory tasks that have not finished.
    in_flight: AtomicUsize,
}

impl<'a> TreeWalk<'a> {
    /// Measures the tree under `root`, on `pool` when there is one.
    ///
    /// The walk is bounded twice over: by `max_depth` (how deep it may descend)
    /// and by `max_concurrent_directory_reads` (how many directory tasks may be
    /// outstanding at once). Past the second bound the walk descends inline on
    /// the worker that is already running, so a tree of a million directories
    /// becomes work for four threads rather than a queue of a million tasks.
    pub(super) fn measure(
        root: &Path,
        policy: &'a MeasurementPolicy,
        pool: Option<&ThreadPool>,
        context: &WalkContext<'a>,
    ) -> PathMeasurement {
        let walk = Self {
            policy,
            environment: context.environment,
            cancellation: context.cancellation,
            limits: context.limits,
            counters: context.counters,
            logical: AtomicU64::new(0),
            allocated: AtomicU64::new(0),
            files: AtomicUsize::new(0),
            skipped: AtomicU64::new(0),
            failure: Mutex::new(None),
            in_flight: AtomicUsize::new(0),
        };
        match pool {
            Some(pool) => pool.scope(|scope| walk.descend(Some(scope), root, 0)),
            None => walk.descend(None, root, 0),
        }
        walk.finish()
    }

    fn finish(self) -> PathMeasurement {
        let failure = self
            .failure
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (incomplete_reason, inspection_issue) =
            failure.map(|record| (record.message, record.issue)).unzip();
        PathMeasurement {
            size: FileSize::new(self.logical.into_inner(), Some(self.allocated.into_inner())),
            file_count: self.files.into_inner(),
            complete: incomplete_reason.is_none(),
            incomplete_reason,
            inspection_issue,
            skipped_entries: self.skipped.into_inner(),
        }
    }

    /// Reads a directory now, or queues it when there is a pool and the walk is
    /// below its stated number of outstanding tasks.
    ///
    /// The permit is released when the task finishes, so the bound counts work
    /// that has been accepted and not yet completed rather than work that was
    /// merely requested. At the bound the walk descends on the worker that is
    /// already running: retained work stays proportional to the bound rather
    /// than to the tree.
    fn descend<'scope>(&'scope self, scope: Option<&Scope<'scope>>, dir: &Path, depth: usize) {
        if let Some(scope) = scope {
            let outstanding = self.in_flight.fetch_add(1, Ordering::AcqRel) + 1;
            if outstanding <= self.limits.max_concurrent_directory_reads {
                // Only accepted work is counted: an inline descent is not work
                // waiting for a worker, so the peak states how much queued work
                // the walk held rather than how deep it recursed.
                self.counters
                    .observe_outstanding_directory_tasks(outstanding as u64);
                let dir = dir.to_path_buf();
                scope.spawn(move |scope| {
                    self.read_directory(Some(scope), &dir, depth);
                    self.in_flight.fetch_sub(1, Ordering::AcqRel);
                });
                return;
            }
            self.in_flight.fetch_sub(1, Ordering::AcqRel);
        }
        self.read_directory(scope, dir, depth);
    }

    /// Reads one directory and accounts for everything in it.
    fn read_directory<'scope>(
        &'scope self,
        scope: Option<&Scope<'scope>>,
        dir: &Path,
        depth: usize,
    ) {
        // A cancelled scan stops at the next directory boundary: the bytes
        // already observed are kept and reported as an incomplete measurement
        // rather than silently becoming a smaller total.
        if self.stopped(dir, depth) {
            return;
        }
        self.counters.directory_read();
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) => {
                self.fail_io(depth, dir, &error, "Failed to read directory");
                return;
            }
        };

        let mut totals = DirectoryTotals::default();
        for entry in entries {
            if self.stopped(dir, depth) {
                break;
            }
            self.counters.visit_entry();
            match entry {
                Ok(entry) => self.account(scope, &entry.path(), depth, &mut totals),
                Err(error) => {
                    self.fail_io(depth, dir, &error, "Failed to read directory entry in");
                }
            }
        }
        self.fold(&totals);
    }

    /// Accounts for one entry of a directory at `depth`.
    fn account<'scope>(
        &'scope self,
        scope: Option<&Scope<'scope>>,
        path: &Path,
        depth: usize,
        totals: &mut DirectoryTotals,
    ) {
        if self.policy.skips(path) {
            totals.skipped += 1;
            return;
        }
        // Classify and measure the same observation; links contribute only
        // their own bytes and reparse-query errors make the scan partial.
        let observed = fs::symlink_metadata(path).and_then(|metadata| {
            SymlinkGuard::is_symlink_from_metadata(path, &metadata)
                .map(|is_link| (metadata, is_link))
        });
        let (metadata, is_link) = match observed {
            Ok(observed) => observed,
            Err(error) => {
                self.fail_io(depth, path, &error, "Failed to read metadata for");
                return;
            }
        };
        if is_link || metadata.is_file() {
            let size = file_size(path, &metadata);
            totals.logical += size.logical;
            totals.allocated += size.allocated.unwrap_or(size.logical);
            totals.files += 1;
        } else if self.policy.protects_bundle(path, &metadata) {
            self.fail(
                depth,
                path,
                format!(
                    "Protected application bundle encountered in {}",
                    path.display()
                ),
                ScanGapKind::SafetyProtected,
            );
        } else if metadata.is_dir() {
            if depth < self.limits.max_depth {
                self.descend(scope, path, depth + 1);
            } else {
                self.fail(
                    depth,
                    path,
                    format!(
                        "Directory depth limit of {} exceeded at {}",
                        self.limits.max_depth,
                        path.display()
                    ),
                    ScanGapKind::DepthLimit,
                );
            }
        }
    }

    /// Whether the scan was cancelled, recording that this directory was cut
    /// short when it was.
    fn stopped(&self, dir: &Path, depth: usize) -> bool {
        let cancelled = self.cancellation.is_cancelled();
        if cancelled {
            self.fail(
                depth,
                dir,
                cancelled_measurement_reason(dir),
                ScanGapKind::Cancelled,
            );
        }
        cancelled
    }

    fn fold(&self, totals: &DirectoryTotals) {
        self.logical.fetch_add(totals.logical, Ordering::Relaxed);
        self.allocated
            .fetch_add(totals.allocated, Ordering::Relaxed);
        self.files.fetch_add(totals.files, Ordering::Relaxed);
        self.skipped.fetch_add(totals.skipped, Ordering::Relaxed);
    }

    fn fail_io(&self, depth: usize, path: &Path, error: &std::io::Error, what: &str) {
        self.fail(
            depth,
            path,
            format!("{what} {}: {error}", path.display()),
            inspection_issue_for_io(self.environment, path, error),
        );
    }

    /// Records one entry the walk could not account for, and why.
    ///
    /// Failures are counted here rather than in a directory's totals: a failure
    /// can end a directory before its totals are folded, so this is the one
    /// place where every failure is counted exactly once. Deliberate skips (an
    /// exclusion, a blacklist match) are not failures; the directory that
    /// observed them counts them.
    fn fail(&self, depth: usize, path: &Path, message: String, issue: ScanGapKind) {
        self.skipped.fetch_add(1, Ordering::Relaxed);
        let record = FailureRecord {
            depth,
            path: path.to_string_lossy().into_owned(),
            message,
            issue,
        };
        let mut first = self
            .failure
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if first
            .as_ref()
            .is_none_or(|current| record.ranked() < current.ranked())
        {
            *first = Some(record);
        }
    }
}

/// The logical and allocated bytes of one file or link, from the metadata its
/// classification already read.
pub(super) fn file_size(path: &Path, metadata: &fs::Metadata) -> FileSize {
    let logical = metadata.len();
    #[cfg(unix)]
    let allocated = {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        metadata.blocks() * 512
    };
    #[cfg(windows)]
    let allocated = super::get_allocated_size(path).unwrap_or(logical);
    #[cfg(not(any(unix, windows)))]
    let allocated = {
        let _ = path;
        logical
    };
    FileSize::new(logical, Some(allocated))
}
