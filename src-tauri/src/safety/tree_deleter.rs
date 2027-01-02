mod permissions;
#[cfg(unix)]
mod unix;
mod verify;
#[cfg(windows)]
mod windows;

use permissions::PermissionSnapshot;
#[cfg(unix)]
use unix::UnixEntrySnapshot;
use verify::VerifiedCleanupScope;
#[cfg(windows)]
use windows::{format_io_error, push_windows_io_error, WindowsDeleteHandle};

#[cfg(windows)]
use crate::safety::ToctouGuard;
use crate::safety::{Blacklist, SymlinkGuard};
use neati_platform::PlatformEnvironment;
#[cfg(unix)]
use std::ffi::{CStr, CString, OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::ffi::{OsStrExt, OsStringExt};
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
#[cfg(unix)]
use std::os::unix::io::{AsRawFd, FromRawFd};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeDeleteReport {
    pub reclaimed_bytes: u64,
    pub deleted_files: usize,
    pub skipped_files: usize,
    pub errors: Vec<String>,
    /// Policy skips are not mutation failures, but callers still need a stable
    /// explanation when an entire target was deliberately left untouched.
    pub skip_reasons: Vec<String>,
    /// Raw OS error codes recorded alongside `errors`, in push order, so
    /// failure classification can use the code instead of localized text.
    pub os_error_codes: Vec<i32>,
    pub(crate) structured_state_policy: Option<crate::models::StructuredStatePolicy>,
}

impl TreeDeleteReport {
    pub fn is_success(&self) -> bool {
        self.errors.is_empty()
    }
}

pub struct SafeTreeDeleter;

impl SafeTreeDeleter {
    #[cfg(test)]
    fn delete_contents_unchecked(
        root: &Path,
        exclusions: &[String],
        environment: &PlatformEnvironment,
    ) -> TreeDeleteReport {
        Self::delete_contents_with_policy(root, exclusions, environment, None, None)
    }

    fn delete_contents_with_policy(
        root: &Path,
        exclusions: &[String],
        environment: &PlatformEnvironment,
        structured_state_policy: Option<crate::models::StructuredStatePolicy>,
        stale_policy: Option<super::StaleEntryPolicy>,
    ) -> TreeDeleteReport {
        let mut report = TreeDeleteReport {
            structured_state_policy,
            ..Default::default()
        };
        let root_metadata = match fs::symlink_metadata(root) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return report,
            Err(error) => {
                // Only an explicit NotFound is an already-satisfied
                // postcondition. `Path::exists` cannot be used here because it
                // collapses permission and other metadata errors into false.
                report.errors.push(format!("{}: {}", root.display(), error));
                return report;
            }
        };
        let root_is_link = match SymlinkGuard::is_symlink_strict(root) {
            Ok(is_link) => is_link,
            Err(error) => {
                report.errors.push(error.to_string());
                return report;
            }
        };
        if root_is_link || !root_metadata.is_dir() {
            let verified_scope = match Self::capture_verified_scope(root) {
                Ok(scope) => scope,
                Err(error) => {
                    report.errors.push(error);
                    return report;
                }
            };
            Self::delete_entry(
                root,
                &verified_scope,
                exclusions,
                environment,
                stale_policy,
                &mut report,
            );
            return report;
        }

        if let Err(e) = Blacklist::validate_with(root, environment) {
            report.errors.push(e.to_string());
            return report;
        }
        if let Err(e) = SymlinkGuard::validate_canonical_blacklist_strict(root, environment) {
            // A root that vanished after the tolerant metadata read above is
            // already in the desired state, so the empty report is the honest
            // answer rather than a mutation failure.
            if crate::safety::is_already_absent(&e) {
                return report;
            }
            report.errors.push(e.to_string());
            return report;
        }
        let verified_scope = match Self::capture_verified_scope(root) {
            Ok(scope) => scope,
            Err(error) => {
                report.errors.push(error);
                return report;
            }
        };

        let permissions = match Self::prepare_directory(root, &root_metadata) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                report.errors.push(error);
                return report;
            }
        };
        if let Err(error) = Self::verify_directory_identity(root, &permissions) {
            report.errors.push(error);
            Self::restore_directory_permissions(root, permissions, &mut report);
            return report;
        }

        #[cfg(unix)]
        {
            if let Some(ref dir_file) = permissions.directory {
                Self::delete_dir_contents_via_fd(
                    root,
                    dir_file,
                    &verified_scope,
                    exclusions,
                    environment,
                    stale_policy,
                    &mut report,
                );
                Self::restore_directory_permissions(root, permissions, &mut report);
                return report;
            }
        }

        let entries = match fs::read_dir(root) {
            Ok(e) => e,
            Err(e) => {
                report.errors.push(e.to_string());
                Self::restore_directory_permissions(root, permissions, &mut report);
                return report;
            }
        };

        for entry in entries {
            match entry {
                Ok(ent) => Self::delete_entry(
                    &ent.path(),
                    &verified_scope,
                    exclusions,
                    environment,
                    stale_policy,
                    &mut report,
                ),
                Err(e) => report.errors.push(e.to_string()),
            }
        }
        Self::restore_directory_permissions(root, permissions, &mut report);
        report
    }

    #[cfg(test)]
    fn delete_path_unchecked(
        root: &Path,
        exclusions: &[String],
        environment: &PlatformEnvironment,
    ) -> TreeDeleteReport {
        Self::delete_path_with_policy(root, exclusions, environment, None, None)
    }

    fn delete_path_with_policy(
        root: &Path,
        exclusions: &[String],
        environment: &PlatformEnvironment,
        structured_state_policy: Option<crate::models::StructuredStatePolicy>,
        stale_policy: Option<super::StaleEntryPolicy>,
    ) -> TreeDeleteReport {
        let mut report = TreeDeleteReport {
            structured_state_policy,
            ..Default::default()
        };
        match fs::symlink_metadata(root) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return report,
            Err(error) => {
                // Fail closed for every metadata failure except an explicit
                // NotFound; `exists()` would hide access refusals here.
                report.errors.push(format!("{}: {}", root.display(), error));
                return report;
            }
        }
        if let Err(e) = Blacklist::validate_with(root, environment) {
            report.errors.push(e.to_string());
            return report;
        }
        if let Err(e) = SymlinkGuard::validate_canonical_blacklist_strict(root, environment) {
            // A root that vanished during the strict check is already gone, so
            // the empty report is the honest answer rather than a failure.
            if crate::safety::is_already_absent(&e) {
                return report;
            }
            report.errors.push(e.to_string());
            return report;
        }
        let verified_scope = match Self::capture_verified_scope(root) {
            Ok(scope) => scope,
            Err(error) => {
                report.errors.push(error);
                return report;
            }
        };
        Self::delete_entry(
            root,
            &verified_scope,
            exclusions,
            environment,
            stale_policy,
            &mut report,
        );
        report
    }

    /// Mutates the filesystem by deleting directory contents, requiring a verified deletion authority.
    pub fn delete_contents_validated<'a>(
        authority: impl Into<super::FilesystemDeleteAuthority<'a>>,
        environment: &PlatformEnvironment,
    ) -> TreeDeleteReport {
        let auth = authority.into();
        Self::delete_contents_with_policy(
            auth.path(),
            auth.exclusions(),
            environment,
            auth.structured_state_policy(),
            auth.stale_policy(),
        )
    }

    /// Removes the entries under a path whose own age satisfies the policy.
    ///
    /// This is the same walk as [`Self::delete_contents_validated`] with the
    /// entry policy applied: every file is judged on its own timestamp and on
    /// its own classification, directories are descended into (never through a
    /// link) and removed only when they end up empty, and a file that is too
    /// recent or that holds structured state is counted as skipped rather than
    /// as an error.
    pub fn prune_stale_contents_validated<'a>(
        authority: impl Into<super::FilesystemDeleteAuthority<'a>>,
        environment: &PlatformEnvironment,
    ) -> TreeDeleteReport {
        let auth = authority.into();
        let Some(policy) = auth.stale_policy() else {
            let mut report = TreeDeleteReport::default();
            report
                .errors
                .push("A stale-entry cleanup was requested without an age policy".to_string());
            return report;
        };
        Self::delete_contents_with_policy(
            auth.path(),
            auth.exclusions(),
            environment,
            auth.structured_state_policy(),
            Some(policy),
        )
    }

    /// Mutates the filesystem by deleting a path, requiring a verified deletion authority.
    pub fn delete_path_validated<'a>(
        authority: impl Into<super::FilesystemDeleteAuthority<'a>>,
        environment: &PlatformEnvironment,
    ) -> TreeDeleteReport {
        let auth = authority.into();
        Self::delete_path_with_policy(
            auth.path(),
            auth.exclusions(),
            environment,
            auth.structured_state_policy(),
            auth.stale_policy(),
        )
    }

    /// Deletes directory children through one verified descriptor chain.
    /// Enumeration (`readdir`), metadata (`fstatat`), recursive child opens
    /// (`openat`), and mutation (`unlinkat`) all use the same parent handle.
    #[cfg(unix)]
    fn delete_dir_contents_via_fd(
        dir_path: &Path,
        dir_file: &fs::File,
        verified_scope: &VerifiedCleanupScope,
        exclusions: &[String],
        environment: &PlatformEnvironment,
        stale_policy: Option<super::StaleEntryPolicy>,
        report: &mut TreeDeleteReport,
    ) {
        if let Err(error) = Self::verify_directory_path_binding(dir_path, dir_file) {
            report.errors.push(error);
            return;
        }
        let parent_metadata = match dir_file.metadata() {
            Ok(metadata) => metadata,
            Err(error) => {
                report.errors.push(format!(
                    "Could not read cleanup directory {}: {}",
                    dir_path.display(),
                    error
                ));
                return;
            }
        };
        let entries = match Self::read_dir_names(dir_file) {
            Ok(entries) => entries,
            Err(error) => {
                report
                    .errors
                    .push(format!("{}: {}", dir_path.display(), error));
                return;
            }
        };

        for file_name in entries {
            if let Err(error) = Self::verify_directory_path_binding(dir_path, dir_file) {
                report.errors.push(error);
                return;
            }
            let child_path = dir_path.join(&file_name);

            if Self::is_excluded(&child_path, exclusions, environment)
                || Blacklist::is_blacklisted_with(&child_path, environment)
            {
                report.skipped_files += 1;
                continue;
            }

            if let Err(error) = Self::validate_lexical_scope(&child_path, verified_scope) {
                report.errors.push(error);
                continue;
            }

            let metadata = match Self::metadata_at(dir_file, &file_name) {
                Ok(metadata) => metadata,
                // A vanished entry is already in the desired state: the
                // deletion postcondition holds, so it is a neutral skip rather
                // than an error. Nothing was reclaimed.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    report.skipped_files += 1;
                    continue;
                }
                Err(error) => {
                    report
                        .errors
                        .push(format!("{}: {}", child_path.display(), error));
                    continue;
                }
            };

            let name = file_name.to_string_lossy();
            if let Some(structured_state_policy) = report.structured_state_policy {
                let facts = crate::models::PathFacts::new(&name, metadata.entry_kind())
                    .executable(metadata.is_executable());
                if let Some(kind) = crate::models::classify_structured_state(facts) {
                    if !structured_state_policy.permits(kind) {
                        if stale_policy.is_some() {
                            report.skipped_files += 1;
                            continue;
                        }
                        report.errors.push(format!(
                            "{} is {}; refusing structured state",
                            child_path.display(),
                            kind.display_name()
                        ));
                        continue;
                    }
                }
            }

            let effective_uid = unsafe { libc::geteuid() };
            if metadata.uid != effective_uid {
                report.errors.push(format!(
                    "Permission denied: cleanup entry is not owned by the current user: {}",
                    child_path.display()
                ));
                continue;
            }

            if metadata.is_symlink() {
                match Self::validate_symlink_target_at(
                    dir_file,
                    &file_name,
                    &child_path,
                    environment,
                ) {
                    Ok(true) => {}
                    Ok(false) => {
                        report.skipped_files += 1;
                        continue;
                    }
                    Err(error) => {
                        report
                            .errors
                            .push(format!("{}: {}", child_path.display(), error));
                        continue;
                    }
                }
            }

            if metadata.is_symlink() || metadata.is_file() {
                // An entry is removed only when its own age satisfies the
                // policy. A directory is still descended into: its entries are
                // judged one by one, and it disappears only if it ends up empty.
                if let Some(policy) = stale_policy {
                    if !policy.allows(
                        &name,
                        metadata.entry_kind(),
                        metadata.is_executable(),
                        metadata.modified(),
                        std::time::SystemTime::now(),
                    ) {
                        report.skipped_files += 1;
                        continue;
                    }
                }
                match Self::verify_child_identity(dir_file, &file_name, metadata, &child_path) {
                    Ok(true) => {}
                    Ok(false) => {
                        report.skipped_files += 1;
                        continue;
                    }
                    Err(error) => {
                        report.errors.push(error);
                        continue;
                    }
                }
                if let Err(error) = Self::verify_directory_path_binding(dir_path, dir_file) {
                    report.errors.push(error);
                    return;
                }
                let bytes = metadata.allocated_bytes();
                match Self::unlink_via_parent(dir_file, &file_name, false) {
                    Ok(()) => {
                        report.reclaimed_bytes = report.reclaimed_bytes.saturating_add(bytes);
                        report.deleted_files += 1;
                    }
                    // The entry vanished between verification and unlink. It is
                    // already gone, so nothing was reclaimed and nothing failed.
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        report.skipped_files += 1;
                    }
                    Err(e) => {
                        report
                            .errors
                            .push(format!("{}: {}", child_path.display(), e));
                    }
                }
                continue;
            }

            if !metadata.is_directory() {
                continue;
            }
            if metadata.device != parent_metadata.dev() {
                report.errors.push(format!(
                    "{} crosses a mount boundary; refusing recursive cleanup",
                    child_path.display()
                ));
                continue;
            }

            // Recurse with the child's own verified descriptor.
            let child_permissions =
                match Self::prepare_directory_at(dir_file, &file_name, metadata, &child_path) {
                    Ok(Some(snapshot)) => snapshot,
                    // Gone since it was looked at: neutral, like a file.
                    Ok(None) => {
                        report.skipped_files += 1;
                        continue;
                    }
                    Err(error) => {
                        report.errors.push(error);
                        continue;
                    }
                };
            match Self::verify_child_identity(dir_file, &file_name, metadata, &child_path) {
                Ok(true) => {}
                Ok(false) => {
                    report.skipped_files += 1;
                    Self::restore_directory_permissions(&child_path, child_permissions, report);
                    continue;
                }
                Err(error) => {
                    report.errors.push(error);
                    Self::restore_directory_permissions(&child_path, child_permissions, report);
                    continue;
                }
            }
            if let Some(ref child_file) = child_permissions.directory {
                Self::delete_dir_contents_via_fd(
                    &child_path,
                    child_file,
                    verified_scope,
                    exclusions,
                    environment,
                    stale_policy,
                    report,
                );
            }
            if let Err(error) = Self::verify_directory_identity(&child_path, &child_permissions) {
                report.errors.push(error);
                Self::restore_directory_permissions(&child_path, child_permissions, report);
                continue;
            }
            match Self::verify_child_identity(dir_file, &file_name, metadata, &child_path) {
                Ok(true) => {}
                Ok(false) => {
                    report.errors.push(format!(
                        "Directory changed during cleanup: {} is no longer attached to its verified parent",
                        child_path.display()
                    ));
                    Self::restore_directory_permissions(&child_path, child_permissions, report);
                    continue;
                }
                Err(error) => {
                    report.errors.push(error);
                    Self::restore_directory_permissions(&child_path, child_permissions, report);
                    continue;
                }
            }
            if let Err(error) = Self::verify_directory_path_binding(dir_path, dir_file) {
                report.errors.push(error);
                Self::restore_directory_permissions(&child_path, child_permissions, report);
                return;
            }
            // Remove the now-empty child directory relative to the verified
            // parent descriptor. The child's own permissions are restored
            // implicitly by removing it; only restore on failure.
            match Self::unlink_via_parent(dir_file, &file_name, true) {
                Ok(()) => {}
                // The child directory vanished after its contents were walked.
                // It is already gone, so this is neutral and needs no
                // permission restore.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    report.skipped_files += 1;
                }
                Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {
                    Self::record_remaining_directory(&child_path, stale_policy, report);
                    Self::restore_directory_permissions(&child_path, child_permissions, report);
                }
                Err(error) => {
                    report
                        .errors
                        .push(format!("{}: {}", child_path.display(), error));
                    Self::restore_directory_permissions(&child_path, child_permissions, report);
                }
            }
        }
    }

    /// Records a directory that still holds entries after its walk (#574).
    ///
    /// A per-entry policy judges files one by one and promises nothing about
    /// the folders around them: a folder goes only when it ends up empty, and
    /// an entry that could not be removed has already recorded its own error.
    /// Without such a policy the whole directory was authorized, so one that
    /// remains is an incomplete removal.
    fn record_remaining_directory(
        path: &Path,
        stale_policy: Option<super::StaleEntryPolicy>,
        report: &mut TreeDeleteReport,
    ) {
        if stale_policy.is_none() {
            report.errors.push(format!(
                "{}: directory remains after cleanup; retained entries were not removed",
                path.display()
            ));
        }
    }

    fn delete_entry(
        path: &Path,
        verified_scope: &VerifiedCleanupScope,
        exclusions: &[String],
        environment: &PlatformEnvironment,
        stale_policy: Option<super::StaleEntryPolicy>,
        report: &mut TreeDeleteReport,
    ) {
        if Self::is_excluded(path, exclusions, environment)
            || Blacklist::is_blacklisted_with(path, environment)
        {
            report.skipped_files += 1;
            return;
        }

        let metadata = match fs::symlink_metadata(path) {
            Ok(m) => m,
            // A vanished entry is already in the desired state: the deletion
            // postcondition holds, so it is a neutral skip instead of an error.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                report.skipped_files += 1;
                return;
            }
            Err(e) => {
                report.errors.push(format!("{}: {}", path.display(), e));
                return;
            }
        };

        if let Some((kind, _)) = super::structured_state_at(path) {
            if report
                .structured_state_policy
                .is_some_and(|policy| !policy.permits(kind))
            {
                if stale_policy.is_some() {
                    report.skipped_files += 1;
                    return;
                }
                report.errors.push(format!(
                    "{} is {}; refusing structured state",
                    path.display(),
                    kind.display_name()
                ));
                return;
            }
        }

        if let Err(error) = Self::validate_verified_scope(path, verified_scope) {
            report.errors.push(error);
            return;
        }

        // Re-check the canonical location at every recursive entry before any
        // permission change or deletion. Symlink entries are still removed as
        // links, never traversed. Canonicalization failure fails closed.
        if let Err(error) = SymlinkGuard::validate_canonical_blacklist_strict(path, environment) {
            // The entry is gone, so there is nothing to mutate and nothing to
            // report: absence is neutral here too.
            if crate::safety::is_already_absent(&error) {
                report.skipped_files += 1;
                return;
            }
            report.errors.push(format!("{}: {}", path.display(), error));
            return;
        }

        let is_link = match SymlinkGuard::is_symlink_strict(path) {
            Ok(is_link) => is_link,
            Err(error) => {
                report.errors.push(format!("{}: {}", path.display(), error));
                return;
            }
        };

        if let Err(error) = Self::validate_entry_owner(path, &metadata) {
            report.errors.push(error);
            return;
        }

        if is_link || metadata.is_file() {
            if let Err(error) = Self::verify_entry_identity(path, &metadata) {
                report.errors.push(error);
                return;
            }
            // An entry is removed only when its own age satisfies the policy.
            // This path walker and the descriptor-relative one must refuse the
            // same entries, or the guard's promise would depend on which route
            // the filesystem allowed.
            if let Some(policy) = stale_policy {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if !policy.allows(
                    &name,
                    super::stale::entry_kind(&metadata),
                    super::stale::is_executable(&metadata),
                    metadata.modified().ok(),
                    std::time::SystemTime::now(),
                ) {
                    report.skipped_files += 1;
                    return;
                }
            }
            let bytes = crate::scanner::allocated_bytes(path, &metadata);
            #[cfg(unix)]
            {
                // Prefer descriptor-relative unlink via the verified parent.
                // Falls back to path removal only when the parent cannot be
                // opened safely, in which case the error fails closed.
                match Self::remove_file_via_verified_parent(path, &metadata) {
                    Ok(()) => {
                        report.reclaimed_bytes += bytes;
                        report.deleted_files += 1;
                    }
                    // Either the parent or the entry itself vanished after
                    // verification. The deletion postcondition already holds,
                    // so this is a neutral skip: nothing reclaimed, no error.
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        report.skipped_files += 1;
                    }
                    Err(e) => {
                        report.errors.push(format!("{}: {}", path.display(), e));
                    }
                }
                return;
            }
            #[cfg(windows)]
            {
                match Self::delete_windows_entry(path, &metadata) {
                    Ok(()) => {
                        report.reclaimed_bytes += bytes;
                        report.deleted_files += 1;
                    }
                    Err(e) => {
                        push_windows_io_error(report, path, &e);
                    }
                }
                return;
            }
            #[cfg(not(any(unix, windows)))]
            {
                match fs::remove_file(path) {
                    Ok(()) => {
                        report.reclaimed_bytes += bytes;
                        report.deleted_files += 1;
                    }
                    Err(e) => report.errors.push(format!("{}: {}", path.display(), e)),
                }
                return;
            }
        }

        if !metadata.is_dir() {
            return;
        }

        let permissions = match Self::prepare_directory(path, &metadata) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                report.errors.push(error);
                return;
            }
        };
        if let Err(error) = Self::verify_directory_identity(path, &permissions) {
            report.errors.push(error);
            Self::restore_directory_permissions(path, permissions, report);
            return;
        }

        #[cfg(unix)]
        if let Some(ref _dir_file) = permissions.directory {
            Self::delete_dir_contents_via_fd(
                path,
                _dir_file,
                verified_scope,
                exclusions,
                environment,
                stale_policy,
                report,
            );
            if let Err(error) = Self::verify_directory_identity(path, &permissions) {
                report.errors.push(error);
                Self::restore_directory_permissions(path, permissions, report);
                return;
            }
            if let Some(ref directory) = permissions.directory {
                if let Err(error) = Self::verify_directory_path_binding(path, directory) {
                    report.errors.push(error);
                    Self::restore_directory_permissions(path, permissions, report);
                    return;
                }
            }
            // The top-level directory itself is removed relative to its own
            // verified parent so a replaced parent cannot redirect it.
            // `delete_contents` never reaches here for its root (it returns
            // after `delete_dir_contents_via_fd`); `delete_path` removes it.
            let remove_result =
                Self::remove_dir_via_verified_parent(path, permissions.device, permissions.inode);
            match remove_result {
                Ok(()) => {}
                // The directory (or its parent) vanished between the walk and
                // the removal. It is already gone, so this is neutral.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    report.skipped_files += 1;
                }
                Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {
                    Self::record_remaining_directory(path, stale_policy, report);
                    Self::restore_directory_permissions(path, permissions, report);
                }
                Err(error) => {
                    report.errors.push(format!("{}: {}", path.display(), error));
                    Self::restore_directory_permissions(path, permissions, report);
                }
            }
            return;
        }

        let entries = match fs::read_dir(path) {
            Ok(e) => e,
            // The directory vanished after its metadata was read. It is already
            // gone, so the walk treats it as a neutral skip instead of pushing
            // a failure that would fail the whole target closed.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                report.skipped_files += 1;
                return;
            }
            Err(e) => {
                report.errors.push(format!("{}: {}", path.display(), e));
                Self::restore_directory_permissions(path, permissions, report);
                return;
            }
        };

        for entry in entries {
            match entry {
                Ok(ent) => Self::delete_entry(
                    &ent.path(),
                    verified_scope,
                    exclusions,
                    environment,
                    stale_policy,
                    report,
                ),
                Err(e) => report.errors.push(format!("{}: {}", path.display(), e)),
            }
        }

        if let Err(error) = Self::verify_directory_identity(path, &permissions) {
            report.errors.push(error);
            Self::restore_directory_permissions(path, permissions, report);
            return;
        }

        #[cfg(windows)]
        {
            let mut permissions = permissions;
            let remove_result = permissions
                .directory
                .take()
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "verified Windows directory handle is unavailable",
                    )
                })
                .and_then(WindowsDeleteHandle::delete);
            match remove_result {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {
                    Self::record_remaining_directory(path, stale_policy, report);
                    Self::restore_directory_permissions(path, permissions, report);
                }
                Err(error) => {
                    push_windows_io_error(report, path, &error);
                    Self::restore_directory_permissions(path, permissions, report);
                }
            }
        }

        #[cfg(not(windows))]
        match fs::remove_dir(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {
                Self::record_remaining_directory(path, stale_policy, report);
                Self::restore_directory_permissions(path, permissions, report);
            }
            Err(error) => {
                report.errors.push(format!("{}: {}", path.display(), error));
                Self::restore_directory_permissions(path, permissions, report);
            }
        }
    }

    fn is_excluded(path: &Path, exclusions: &[String], environment: &PlatformEnvironment) -> bool {
        crate::signatures::exclusions::is_excluded(path, exclusions, environment)
    }
}

#[cfg(test)]
mod tests;
