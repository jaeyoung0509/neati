//! The checks an entry passes immediately before it is removed: still inside
//! the approved scope, still the same object, still the person's own.

use super::*;

/// The lexical and canonical boundary captured once before a cleanup walk.
///
/// The canonical root is a value, not a path that gets resolved again while
/// entries are being removed. If an ancestor is renamed or replaced during
/// cleanup, later checks therefore continue to compare against the object the
/// execution guard approved instead of following the replacement.
#[derive(Debug, Clone)]
pub(super) struct VerifiedCleanupScope {
    pub(super) lexical_root: PathBuf,
    pub(super) canonical_root: Option<PathBuf>,
}

impl SafeTreeDeleter {
    /// Applies the existing symlink-target blacklist to the target read from
    /// the verified descriptor. `Ok(false)` means the target vanished and the
    /// link is conservatively retained as a neutral skip.
    #[cfg(unix)]
    pub(super) fn validate_symlink_target_at(
        parent: &fs::File,
        name: &OsStr,
        display_path: &Path,
        environment: &PlatformEnvironment,
    ) -> Result<bool, String> {
        let target = Self::read_link_at(parent, name)
            .map_err(|error| format!("{}: {}", display_path.display(), error))?;
        let resolved = if target.is_absolute() {
            target
        } else {
            display_path
                .parent()
                .unwrap_or_else(|| Path::new(""))
                .join(target)
        };
        Blacklist::validate_with(&resolved, environment).map_err(|error| error.to_string())?;
        let canonical = match fs::canonicalize(&resolved) {
            Ok(canonical) => canonical,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => {
                return Err(format!(
                    "Could not verify symlink target for {}: {}",
                    display_path.display(),
                    error
                ))
            }
        };
        Blacklist::validate_with(&canonical, environment).map_err(|error| error.to_string())?;
        Ok(true)
    }

    #[cfg(unix)]
    pub(super) fn verify_child_identity(
        parent: &fs::File,
        name: &OsStr,
        expected: UnixEntrySnapshot,
        display_path: &Path,
    ) -> Result<bool, String> {
        let current = match Self::metadata_at(parent, name) {
            Ok(current) => current,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => {
                return Err(format!(
                    "Could not re-verify cleanup entry {}: {}",
                    display_path.display(),
                    error
                ))
            }
        };
        if current.device != expected.device
            || current.inode != expected.inode
            || current.file_type_bits() != expected.file_type_bits()
        {
            return Err(format!(
                "Entry changed during cleanup: {}",
                display_path.display()
            ));
        }
        Ok(true)
    }

    /// Confirms that the display pathname still names the directory held by
    /// the descriptor. This is a refusal check, not the traversal primitive:
    /// enumeration and all child opens remain descriptor-relative.
    #[cfg(unix)]
    pub(super) fn verify_directory_path_binding(
        path: &Path,
        directory: &fs::File,
    ) -> Result<(), String> {
        let current = fs::symlink_metadata(path).map_err(|error| {
            format!(
                "Directory changed during cleanup: {} ({})",
                path.display(),
                error
            )
        })?;
        let held = directory.metadata().map_err(|error| {
            format!(
                "Could not re-verify cleanup directory {}: {}",
                path.display(),
                error
            )
        })?;
        if current.file_type().is_symlink()
            || !current.is_dir()
            || current.dev() != held.dev()
            || current.ino() != held.ino()
        {
            return Err(format!(
                "Directory changed during cleanup: {}",
                path.display()
            ));
        }
        Ok(())
    }

    pub(super) fn validate_entry_owner(path: &Path, metadata: &fs::Metadata) -> Result<(), String> {
        #[cfg(unix)]
        {
            let effective_uid = unsafe { libc::geteuid() } as u32;
            if metadata.uid() != effective_uid {
                return Err(format!(
                    "Permission denied: cleanup entry is not owned by the current user: {}",
                    path.display()
                ));
            }
        }

        #[cfg(not(unix))]
        let _ = (path, metadata);

        Ok(())
    }

    pub(super) fn verify_entry_identity(
        path: &Path,
        expected: &fs::Metadata,
    ) -> Result<(), String> {
        let current = fs::symlink_metadata(path).map_err(|error| {
            format!(
                "Could not re-verify cleanup entry {}: {}",
                path.display(),
                error
            )
        })?;

        #[cfg(unix)]
        if current.dev() != expected.dev() || current.ino() != expected.ino() {
            return Err(format!("Entry changed during cleanup: {}", path.display()));
        }

        if current.file_type() != expected.file_type() {
            return Err(format!("Entry changed during cleanup: {}", path.display()));
        }
        Ok(())
    }

    pub(super) fn verify_directory_identity(
        path: &Path,
        snapshot: &PermissionSnapshot,
    ) -> Result<(), String> {
        #[cfg(unix)]
        {
            let directory = snapshot.directory.as_ref().ok_or_else(|| {
                format!(
                    "Verified directory handle is unavailable: {}",
                    path.display()
                )
            })?;
            // `File::metadata` is an fstat of the descriptor opened with
            // O_DIRECTORY | O_NOFOLLOW. It verifies the object we hold rather
            // than resolving `path` again after an ancestor may have moved.
            let current = directory.metadata().map_err(|error| {
                format!(
                    "Could not re-verify cleanup directory {}: {}",
                    path.display(),
                    error
                )
            })?;
            if !current.is_dir()
                || current.dev() != snapshot.device
                || current.ino() != snapshot.inode
            {
                return Err(format!(
                    "Directory changed during cleanup: {}",
                    path.display()
                ));
            }
        }

        #[cfg(windows)]
        {
            let directory = snapshot.directory.as_ref().ok_or_else(|| {
                format!(
                    "Verified directory handle is unavailable: {}",
                    path.display()
                )
            })?;
            let is_link = SymlinkGuard::is_symlink_strict(path).map_err(|e| e.to_string())?;
            if is_link {
                return Err(format!(
                    "Directory changed during cleanup: {}",
                    path.display()
                ));
            }
            let current = ToctouGuard::capture(path).ok_or_else(|| {
                format!(
                    "Could not re-verify cleanup directory {}: {}",
                    path.display(),
                    "filesystem identity unavailable"
                )
            })?;
            if !current.is_dir()
                || current.entity().device() != directory.device
                || current.entity().inode() != directory.inode
                || directory.is_reparse_point
            {
                return Err(format!(
                    "Directory changed during cleanup: {}",
                    path.display()
                ));
            }
        }

        #[cfg(not(any(unix, windows)))]
        let _ = (path, snapshot);

        Ok(())
    }

    pub(super) fn capture_verified_scope(root: &Path) -> Result<VerifiedCleanupScope, String> {
        let lexical_root = neati_platform::path_algebra::normalize_lexical(root);
        let is_link = SymlinkGuard::is_symlink_strict(root).map_err(|error| error.to_string())?;
        let canonical_root = if is_link {
            // A final link is removed as a link and never traversed. Following
            // it while capturing the boundary would grant authority over its
            // target, which is exactly what the link rule forbids.
            None
        } else {
            Some(fs::canonicalize(root).map_err(|error| {
                format!(
                    "Could not verify cleanup root {}: {}",
                    root.display(),
                    error
                )
            })?)
        };
        Ok(VerifiedCleanupScope {
            lexical_root,
            canonical_root,
        })
    }

    pub(super) fn validate_verified_scope(
        path: &Path,
        verified_scope: &VerifiedCleanupScope,
    ) -> Result<(), String> {
        Self::validate_lexical_scope(path, verified_scope)?;

        // A final symlink is removed as a link and is never traversed. For all
        // real files/directories, also compare canonical paths so a replaced
        // parent symlink cannot redirect cleanup outside the planned root.
        // Canonicalization failure fails closed on mutation paths.
        let is_link = SymlinkGuard::is_symlink_strict(path).map_err(|error| error.to_string())?;
        if is_link {
            return Ok(());
        }
        let canonical_root = verified_scope.canonical_root.as_ref().ok_or_else(|| {
            format!(
                "Cleanup root changed from a final link to a traversable path: {}",
                path.display()
            )
        })?;
        let canonical_path = fs::canonicalize(path).map_err(|error| {
            format!(
                "Could not verify cleanup path {}: {}",
                path.display(),
                error
            )
        })?;
        if canonical_path.as_path() != canonical_root.as_path()
            && !canonical_path.starts_with(canonical_root)
        {
            return Err(format!(
                "Path escaped the verified cleanup target: {}",
                path.display()
            ));
        }
        Ok(())
    }

    /// Verifies the display spelling remains inside the authorized unit. Unix
    /// descriptor-relative traversal uses this lexical half and relies on the
    /// already-verified descriptor chain, rather than canonicalizing a pathname
    /// that may now name a different object.
    pub(super) fn validate_lexical_scope(
        path: &Path,
        verified_scope: &VerifiedCleanupScope,
    ) -> Result<(), String> {
        let normalized_path = neati_platform::path_algebra::normalize_lexical(path);
        if normalized_path != verified_scope.lexical_root
            && !normalized_path.starts_with(&verified_scope.lexical_root)
        {
            return Err(format!(
                "Path escaped the verified cleanup target: {}",
                path.display()
            ));
        }
        Ok(())
    }
}
