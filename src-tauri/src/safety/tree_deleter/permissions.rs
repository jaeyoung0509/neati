//! Owner permissions added for the walk, and put back when a folder stays.

use super::*;

/// Records the directory identity and mode before cleanup temporarily adds the
/// owner permissions needed to remove a read-only tree.
#[derive(Debug, Default)]
pub(super) struct PermissionSnapshot {
    #[cfg(unix)]
    pub(super) original_mode: Option<u32>,
    #[cfg(unix)]
    pub(super) directory: Option<fs::File>,
    #[cfg(unix)]
    pub(super) device: u64,
    #[cfg(unix)]
    pub(super) inode: u64,
    #[cfg(windows)]
    pub(super) directory: Option<WindowsDeleteHandle>,
}

impl SafeTreeDeleter {
    /// Opens a child directory relative to the verified parent and compares the
    /// resulting descriptor with the no-follow metadata observed for that same
    /// basename before applying temporary owner permissions. `None` when the
    /// directory is gone by now.
    #[cfg(unix)]
    pub(super) fn prepare_directory_at(
        parent: &fs::File,
        name: &OsStr,
        expected: UnixEntrySnapshot,
        display_path: &Path,
    ) -> Result<Option<PermissionSnapshot>, String> {
        let name = Self::child_name_cstring(name).map_err(|error| error.to_string())?;
        let descriptor = unsafe {
            libc::openat(
                parent.as_raw_fd(),
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if descriptor < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::NotFound {
                return Ok(None);
            }
            return Err(format!(
                "Permission denied: could not safely open cleanup directory ({}): {}",
                display_path.display(),
                error
            ));
        }
        let directory = unsafe { fs::File::from_raw_fd(descriptor) };
        let metadata = directory.metadata().map_err(|error| {
            format!(
                "Could not verify cleanup directory {}: {}",
                display_path.display(),
                error
            )
        })?;
        if metadata.dev() != expected.device
            || metadata.ino() != expected.inode
            || !metadata.is_dir()
        {
            return Err(format!(
                "Directory changed during cleanup: {}",
                display_path.display()
            ));
        }

        let effective_uid = unsafe { libc::geteuid() };
        if expected.uid != effective_uid {
            return Err(format!(
                "Permission denied: cleanup directory is not owned by the current user: {}",
                display_path.display()
            ));
        }
        let original_mode = expected.mode & 0o7777;
        let required_mode = original_mode | 0o700;
        if required_mode != original_mode {
            directory
                .set_permissions(fs::Permissions::from_mode(required_mode))
                .map_err(|error| {
                    format!(
                        "Permission denied: could not make cleanup directory writable ({}): {}",
                        display_path.display(),
                        error
                    )
                })?;
        }
        Ok(Some(PermissionSnapshot {
            original_mode: (required_mode != original_mode).then_some(original_mode),
            directory: Some(directory),
            device: expected.device,
            inode: expected.inode,
        }))
    }

    /// Make a user-owned directory traversable and writable for the duration
    /// of recursive deletion. Only missing owner bits are added; group/other
    /// permissions and special bits are preserved.
    pub(super) fn prepare_directory(
        path: &Path,
        expected_metadata: &fs::Metadata,
    ) -> Result<PermissionSnapshot, String> {
        #[cfg(unix)]
        {
            let directory = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
                .open(path)
                .map_err(|error| {
                    format!(
                        "Permission denied: could not safely open cleanup directory ({}): {}",
                        path.display(),
                        error
                    )
                })?;
            let metadata = directory.metadata().map_err(|error| {
                format!(
                    "Could not verify cleanup directory {}: {}",
                    path.display(),
                    error
                )
            })?;
            if metadata.dev() != expected_metadata.dev()
                || metadata.ino() != expected_metadata.ino()
                || !metadata.is_dir()
            {
                return Err(format!(
                    "Directory changed during cleanup: {}",
                    path.display()
                ));
            }

            // fchmod is intentionally limited to a no-follow descriptor for a
            // directory owned by the effective user. neati never escalates
            // privileges or chmods a replacement symlink.
            let effective_uid = unsafe { libc::geteuid() } as u32;
            if metadata.uid() != effective_uid {
                return Err(format!(
                    "Permission denied: cleanup directory is not owned by the current user: {}",
                    path.display()
                ));
            }

            let original_mode = metadata.mode() & 0o7777;
            let required_mode = original_mode | 0o700;
            if required_mode != original_mode {
                directory
                    .set_permissions(fs::Permissions::from_mode(required_mode))
                    .map_err(|error| {
                        format!(
                            "Permission denied: could not make cleanup directory writable ({}): {}",
                            path.display(),
                            error
                        )
                    })?;
            }

            let snapshot = PermissionSnapshot {
                original_mode: (required_mode != original_mode).then_some(original_mode),
                directory: Some(directory),
                device: metadata.dev(),
                inode: metadata.ino(),
            };

            Ok(snapshot)
        }

        #[cfg(not(unix))]
        {
            // Windows holds the same no-follow, non-share-delete handle from
            // identity verification through recursive traversal and final
            // disposition. The verified directory therefore cannot be
            // renamed or replaced while cleanup is in progress.
            let current = fs::symlink_metadata(path).map_err(|error| {
                format!(
                    "Could not verify cleanup directory {}: {}",
                    path.display(),
                    error
                )
            })?;
            if current.file_type().is_symlink() || !current.is_dir() {
                return Err(format!(
                    "Directory changed during cleanup: {}",
                    path.display()
                ));
            }
            #[cfg(windows)]
            {
                let expected_identity = ToctouGuard::capture(path).ok_or_else(|| {
                    format!(
                        "Could not capture cleanup directory identity: {}",
                        path.display()
                    )
                })?;
                let mut directory = WindowsDeleteHandle::open(path)
                    .map_err(|error| format_io_error(path, &error))?;
                if directory.device != expected_identity.entity().device()
                    || directory.inode != expected_identity.entity().inode()
                    || !directory.is_dir
                    || directory.is_reparse_point
                    || expected_metadata.is_dir() != directory.is_dir
                {
                    return Err(format!(
                        "Directory changed during cleanup: {}",
                        path.display()
                    ));
                }
                if let Err(error) = directory.clear_readonly() {
                    return Err(format_io_error(path, &error));
                }
                Ok(PermissionSnapshot {
                    directory: Some(directory),
                })
            }
            #[cfg(not(windows))]
            Ok(PermissionSnapshot::default())
        }
    }

    pub(super) fn restore_directory_permissions(
        path: &Path,
        snapshot: PermissionSnapshot,
        report: &mut TreeDeleteReport,
    ) {
        #[cfg(unix)]
        if let Some(original_mode) = snapshot.original_mode {
            // Restore through the retained descriptor. Resolving `path` here
            // could chmod a replacement, while the handle still identifies
            // exactly the directory whose mode this snapshot changed.
            let Some(directory) = snapshot.directory.as_ref() else {
                return;
            };
            let Ok(metadata) = directory.metadata() else {
                return;
            };
            if !metadata.is_dir()
                || metadata.dev() != snapshot.device
                || metadata.ino() != snapshot.inode
            {
                return;
            }
            if let Err(error) = directory.set_permissions(fs::Permissions::from_mode(original_mode))
            {
                report.errors.push(format!(
                    "Permission denied: could not restore directory permissions ({}): {}",
                    path.display(),
                    error
                ));
            }
        }

        #[cfg(windows)]
        {
            if let Some(ref directory) = snapshot.directory {
                if directory.was_readonly {
                    if let Err(error) = directory.restore_readonly() {
                        report.errors.push(format!(
                            "Could not restore read-only attribute on directory ({}): {}",
                            path.display(),
                            error
                        ));
                    }
                }
            }
        }

        #[cfg(not(any(unix, windows)))]
        {
            let _ = (path, snapshot, report);
        }
    }
}
