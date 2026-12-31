//! The size of a bundle or its data, without following a link.

use super::*;

pub(super) const MAX_APP_WALK_DEPTH: usize = 32;

#[cfg(test)]
pub(super) fn measure_path_without_symlinks(path: &Path) -> AppPathMeasurement {
    measure_path_without_symlinks_with(path, &NativeAppFsProbe)
}

pub(super) fn measure_path_without_symlinks_with<P: AppFsProbe>(
    path: &Path,
    probe: &P,
) -> AppPathMeasurement {
    let root_metadata = match probe.symlink_metadata(path) {
        Ok(m) => m,
        Err(e) => {
            return AppPathMeasurement {
                logical_size: 0,
                allocated_size: 0,
                complete: false,
                incomplete_reason: Some(format!(
                    "Could not read root metadata for {}: {e}",
                    path.display()
                )),
                skipped_entries: 1,
            };
        }
    };
    if root_metadata.file_type().is_symlink() {
        return AppPathMeasurement {
            logical_size: 0,
            allocated_size: 0,
            complete: false,
            incomplete_reason: Some(format!(
                "Refusing to follow root symlink: {}",
                path.display()
            )),
            skipped_entries: 1,
        };
    }

    #[cfg(unix)]
    let root_device = root_metadata.dev();
    let mut logical_size = 0u64;
    let mut allocated_size = 0u64;
    let mut complete = true;
    let mut incomplete_reason = None;
    let mut skipped_entries = 0u64;
    let mut stack = vec![(path.to_path_buf(), 0usize)];

    while let Some((current, depth)) = stack.pop() {
        let metadata = match probe.symlink_metadata(&current) {
            Ok(m) => m,
            Err(e) => {
                skipped_entries = skipped_entries.saturating_add(1);
                complete = false;
                if incomplete_reason.is_none() {
                    incomplete_reason = Some(format!(
                        "Could not read metadata for {}: {e}",
                        current.display()
                    ));
                }
                continue;
            }
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        #[cfg(unix)]
        if metadata.dev() != root_device {
            continue;
        }
        if metadata.is_file() {
            logical_size = logical_size
                .saturating_add(metadata.len())
                .min(crate::ipc_numeric::MAX_SAFE_INTEGER);
            allocated_size =
                allocated_size.saturating_add(crate::scanner::allocated_bytes(&current, &metadata));
            continue;
        }
        if metadata.is_dir() {
            if depth >= MAX_APP_WALK_DEPTH {
                skipped_entries = skipped_entries.saturating_add(1);
                complete = false;
                if incomplete_reason.is_none() {
                    incomplete_reason = Some(format!(
                        "Directory depth limit exceeded at {}",
                        current.display()
                    ));
                }
                continue;
            }

            match probe.read_dir(&current) {
                Ok(entries) => {
                    for entry in entries {
                        match entry {
                            Ok(entry) => {
                                stack.push((entry.path(), depth + 1));
                            }
                            Err(e) => {
                                skipped_entries = skipped_entries.saturating_add(1);
                                complete = false;
                                if incomplete_reason.is_none() {
                                    incomplete_reason = Some(format!(
                                        "Could not read directory entry in {}: {e}",
                                        current.display()
                                    ));
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    skipped_entries = skipped_entries.saturating_add(1);
                    complete = false;
                    if incomplete_reason.is_none() {
                        incomplete_reason = Some(format!(
                            "Could not read directory {}: {e}",
                            current.display()
                        ));
                    }
                }
            }
        }
    }

    AppPathMeasurement {
        logical_size,
        allocated_size,
        complete,
        incomplete_reason,
        skipped_entries,
    }
}
