use super::observation::{NoRootProgress, ScanLimits, TraversalCounters, WalkContext};
use crate::models::{CancellationProbe, FileSize, NeverCancelled, ScanGapKind};
use neati_platform::PlatformEnvironment;
use rayon::ThreadPool;
use std::fs;
use std::path::Path;
use tree_walk::{file_size, MeasurementPolicy, TreeWalk};

mod tree_walk;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathMeasurement {
    pub size: FileSize,
    pub file_count: usize,
    pub complete: bool,
    pub incomplete_reason: Option<String>,
    pub inspection_issue: Option<ScanGapKind>,
    /// Entries the walk did not account for: excluded, blacklisted, protected,
    /// unreadable, or beyond the depth limit. A size that skipped entries must
    /// never be presented as a complete measurement.
    pub skipped_entries: u64,
}

impl PathMeasurement {
    pub fn new(
        size: FileSize,
        file_count: usize,
        complete: bool,
        incomplete_reason: Option<String>,
    ) -> Self {
        Self {
            size,
            file_count,
            complete,
            incomplete_reason,
            inspection_issue: None,
            skipped_entries: 0,
        }
    }

    pub fn complete(size: FileSize, file_count: usize) -> Self {
        Self {
            size,
            file_count,
            complete: true,
            incomplete_reason: None,
            inspection_issue: None,
            skipped_entries: 0,
        }
    }

    pub fn incomplete(size: FileSize, file_count: usize, reason: impl Into<String>) -> Self {
        Self {
            size,
            file_count,
            complete: false,
            incomplete_reason: Some(reason.into()),
            inspection_issue: Some(ScanGapKind::Unknown),
            skipped_entries: 0,
        }
    }

    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            size: FileSize::default(),
            file_count: 0,
            complete: false,
            incomplete_reason: Some(reason.into()),
            inspection_issue: Some(ScanGapKind::Unknown),
            // The requested root itself could not be measured. Callers may
            // replace this when they have a more precise subtree count.
            skipped_entries: 1,
        }
    }

    pub fn with_inspection_issue(mut self, issue: ScanGapKind) -> Self {
        self.inspection_issue = Some(issue);
        self
    }

    /// Records how many entries the walk did not measure.
    pub fn with_skipped_entries(mut self, skipped_entries: u64) -> Self {
        self.skipped_entries = skipped_entries;
        self
    }
}

#[cfg(windows)]
pub fn get_allocated_size(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{GetLastError, NO_ERROR};
    use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};

    let path_text = path.to_string_lossy();
    let wide: Vec<u16> = if path_text.starts_with(r"\\?\") {
        path.as_os_str().encode_wide().chain([0]).collect()
    } else if let Some(unc_path) = path_text.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{}", unc_path)
            .encode_utf16()
            .chain([0])
            .collect()
    } else if path.as_os_str().encode_wide().count() > 240 {
        format!(r"\\?\{}", path.display())
            .encode_utf16()
            .chain([0])
            .collect()
    } else {
        path.as_os_str().encode_wide().chain([0]).collect()
    };

    let mut high: u32 = 0;
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    if low == INVALID_FILE_SIZE {
        let err = unsafe { GetLastError() };
        if err != NO_ERROR {
            return None;
        }
    }
    Some(((high as u64) << 32) | (low as u64))
}

/// The measurement port an owner-scoped provider reads through.
///
/// The provider reports what its units occupy, and the allocated size of a
/// file is a platform fact this module already implements. The port exists so a
/// provider measures through the same rule the scan does instead of deriving a
/// second one that could disagree with the totals it is compared against.
pub struct SizeCalculatorMeasurement;

impl neati_core::domain::cleanup::OwnerUnitMeasurer for SizeCalculatorMeasurement {
    fn measure(&self, path: &Path) -> neati_core::domain::cleanup::OwnerUnitMeasurement {
        let mut logical = 0u64;
        let mut allocated = 0u64;
        let mut entries = 0u64;
        let mut pending = vec![path.to_path_buf()];
        while let Some(current) = pending.pop() {
            let metadata = match fs::symlink_metadata(&current) {
                Ok(metadata) => metadata,
                Err(error) => {
                    // A path that vanished between enumeration and measurement
                    // is already gone; every other failure is unmeasurable and
                    // is reported as such rather than as zero bytes.
                    if error.kind() == std::io::ErrorKind::NotFound {
                        continue;
                    }
                    return neati_core::domain::cleanup::OwnerUnitMeasurement::partial(
                        logical,
                        allocated,
                        entries,
                        format!("{} could not be measured: {error}", current.display()),
                    );
                }
            };
            if metadata.file_type().is_symlink() {
                logical = logical.saturating_add(metadata.len());
                entries = entries.saturating_add(1);
                continue;
            }
            if metadata.is_dir() {
                match fs::read_dir(&current) {
                    Ok(children) => {
                        for child in children {
                            match child {
                                Ok(child) => pending.push(child.path()),
                                Err(error) => {
                                    return neati_core::domain::cleanup::OwnerUnitMeasurement::partial(
                                        logical,
                                        allocated,
                                        entries,
                                        format!(
                                            "{} could not be read: {error}",
                                            current.display()
                                        ),
                                    )
                                }
                            }
                        }
                    }
                    Err(error) => {
                        return neati_core::domain::cleanup::OwnerUnitMeasurement::partial(
                            logical,
                            allocated,
                            entries,
                            format!("{} could not be read: {error}", current.display()),
                        )
                    }
                }
                continue;
            }
            logical = logical.saturating_add(metadata.len());
            allocated =
                allocated.saturating_add(get_allocated_size(&current).unwrap_or(metadata.len()));
            entries = entries.saturating_add(1);
        }
        neati_core::domain::cleanup::OwnerUnitMeasurement::complete(logical, allocated, entries)
    }
}

/// The bytes `path` occupies on disk, from the metadata its caller already
/// read. Windows states them only for a path, so it asks again there.
pub fn allocated_bytes(path: &Path, metadata: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        let _ = path;
        std::os::unix::fs::MetadataExt::blocks(metadata).saturating_mul(512)
    }
    #[cfg(not(unix))]
    {
        get_allocated_size(path).unwrap_or(metadata.len())
    }
}

#[cfg(not(windows))]
pub fn get_allocated_size(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        fs::symlink_metadata(path)
            .ok()
            .map(|metadata| allocated_bytes(path, &metadata))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// The bytes a before/after measurement pair proves were reclaimed.
///
/// Both sides have to be complete. A measurement that skipped entries cannot be
/// subtracted from another one and reported as an exact amount: the difference
/// between two incomplete numbers looks precise and is not, so the caller is
/// told the amount is unknown instead.
pub fn reclaimed_between(before: &PathMeasurement, after: &PathMeasurement) -> Option<u64> {
    if !before.complete || !after.complete {
        return None;
    }
    Some(
        before
            .size
            .reclaimable()
            .saturating_sub(after.size.reclaimable()),
    )
}

pub(crate) fn describe_inspection_error(
    environment: &PlatformEnvironment,
    path: &Path,
    error: &std::io::Error,
) -> String {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        neati_platform::environment::describe_access_refusal(environment, path, &error.to_string())
    } else {
        error.to_string()
    }
}

/// Classify the OS error at the failed path, before it becomes diagnostic prose.
/// PermissionDenied includes POSIX/ACL and privacy refusals; path shape can only
/// suggest Full Disk Access, not distinguish its cause from file permissions.
pub(crate) fn inspection_issue_for_io(
    environment: &PlatformEnvironment,
    path: &Path,
    error: &std::io::Error,
) -> ScanGapKind {
    match error.kind() {
        std::io::ErrorKind::PermissionDenied
            if neati_platform::environment::refusal_may_be_full_disk_access(environment, path) =>
        {
            ScanGapKind::FullDiskAccess
        }
        std::io::ErrorKind::PermissionDenied => ScanGapKind::PermissionDenied,
        std::io::ErrorKind::Unsupported => ScanGapKind::UnsupportedAdapter,
        _ => ScanGapKind::IoError,
    }
}

fn measurement_for_metadata_error(
    path: &Path,
    error: &std::io::Error,
    environment: &PlatformEnvironment,
) -> PathMeasurement {
    if error.kind() == std::io::ErrorKind::NotFound {
        PathMeasurement::complete(FileSize::default(), 0)
    } else {
        PathMeasurement::unavailable(format!(
            "Could not read metadata for {}: {}",
            path.display(),
            error
        ))
        .with_inspection_issue(inspection_issue_for_io(environment, path, error))
    }
}

/// Why a measurement stopped early when the scan was cancelled.
///
/// The text is the same everywhere a cancelled walk can end, so a partial
/// result is attributable to cancellation rather than to a read failure.
fn cancelled_measurement_reason(dir: &Path) -> String {
    format!("Scan cancelled while measuring {}", dir.display())
}

pub struct SizeCalculator;

impl SizeCalculator {
    /// Measures a file or directory, reporting how complete the observation is.
    ///
    /// Exclusions are expanded through the described environment, so a
    /// path-shaped exclusion resolves exactly as the environment states. The
    /// caller receives [`PathMeasurement`] rather than a size pair because a
    /// measurement that skipped entries must be logged, not added up silently.
    pub fn measure_path_full<P: AsRef<Path>>(
        path: P,
        exclusions: &[String],
        environment: &PlatformEnvironment,
    ) -> PathMeasurement {
        Self::measure_path_full_with_cancellation(path, exclusions, environment, &NeverCancelled)
    }

    /// [`Self::measure_path_full`] with the caller's cancellation contract.
    ///
    /// A scan that was cancelled mid-tree returns an incomplete measurement:
    /// the walk stops at the next directory boundary, the bytes already
    /// observed are kept, and the reason says why. Callers that are not part of
    /// a cancellable scan use [`Self::measure_path_full`].
    pub fn measure_path_full_with_cancellation<P: AsRef<Path>>(
        path: P,
        exclusions: &[String],
        environment: &PlatformEnvironment,
        cancellation: &dyn CancellationProbe,
    ) -> PathMeasurement {
        let counters = TraversalCounters::default();
        let context = WalkContext::new(
            environment,
            cancellation,
            ScanLimits::default(),
            &counters,
            &NoRootProgress,
        );
        Self::measure_path_in(path, exclusions, None, &context)
    }

    /// Measures a path and records an incomplete observation in the log.
    ///
    /// Callers that report the number to the user need both the measurement and
    /// the knowledge that it is a lower bound: a walk that could not read part
    /// of the tree used to arrive as an ordinary size. `measure_path_full`
    /// stays available for callers that handle incompleteness themselves.
    pub fn measure_path_logged<P: AsRef<Path>>(
        path: P,
        exclusions: &[String],
        environment: &PlatformEnvironment,
    ) -> PathMeasurement {
        let path = path.as_ref();
        let measurement = Self::measure_path_full(path, exclusions, environment);
        if !measurement.complete {
            crate::diagnostics::log_error(
                "measurement",
                &format!(
                    "Incomplete measurement for {}: {}",
                    path.display(),
                    measurement
                        .incomplete_reason
                        .as_deref()
                        .unwrap_or("unknown boundary")
                ),
            );
        }
        measurement
    }

    /// Measures a path as part of a walk: under its bounds, against its
    /// environment, into its counters, and with its rule about application
    /// bundles. `pool` lets the walk fan out; without one it runs here.
    pub(crate) fn measure_path_in<P: AsRef<Path>>(
        path: P,
        exclusions: &[String],
        pool: Option<&ThreadPool>,
        context: &WalkContext<'_>,
    ) -> PathMeasurement {
        let path = path.as_ref();
        context.counters.visit_entry();
        let policy = MeasurementPolicy::new(exclusions, context);
        if policy.blacklist.is_blacklisted(path) {
            return PathMeasurement::incomplete(
                FileSize::default(),
                0,
                "Protected by system safety blacklist",
            )
            .with_inspection_issue(ScanGapKind::SafetyProtected)
            .with_skipped_entries(1);
        }

        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) => return measurement_for_metadata_error(path, &error, context.environment),
        };

        // A link is measured as the link itself. Reusing the metadata above
        // avoids a second TOCTOU window between classification and accounting,
        // and dangling links remain visible.
        if metadata.file_type().is_symlink() {
            let logical = metadata.len();
            return PathMeasurement::complete(FileSize::new(logical, Some(logical)), 1);
        }
        if metadata.is_file() {
            return PathMeasurement::complete(file_size(path, &metadata), 1);
        }
        if metadata.is_dir() {
            return TreeWalk::measure(path, &policy, pool, context);
        }
        PathMeasurement::complete(FileSize::default(), 0)
    }

    #[cfg(test)]
    fn is_excluded(path: &Path, exclusions: &[String], environment: &PlatformEnvironment) -> bool {
        crate::signatures::exclusions::is_excluded(path, exclusions, environment)
    }
}

#[cfg(test)]
mod tests;
