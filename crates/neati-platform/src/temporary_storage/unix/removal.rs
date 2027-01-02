//! Stages the reviewed unit, checks it again, then removes it permanently.
use super::*;
use crate::RemovalError;

type FinalFrameworkChecks<'a> = (
    &'a dyn Fn(&Path) -> Result<(), String>,
    &'a dyn Fn() -> Result<(), String>,
);

fn bind_original_locator(
    reviewed: &TemporaryUnitSnapshot,
    held_root: &File,
    held_parent: &File,
    uid: u32,
) -> Result<File, String> {
    let root = open_root(&reviewed.root)?;
    let entity = identity(
        &root
            .metadata()
            .map_err(|_| "Temporary root became unreadable")?,
    );
    if !entity.same_entity(reviewed.root_identity)
        || !entity.same_entity(identity(
            &held_root
                .metadata()
                .map_err(|_| "Held root became unreadable")?,
        ))
    {
        return Err("The temporary root pathname changed at the final boundary.".into());
    }
    let parent_path = reviewed
        .path
        .parent()
        .ok_or("Temporary roots are never targets")?;
    let relative = parent_path
        .strip_prefix(&reviewed.root)
        .map_err(|_| "The reviewed parent left its root")?;
    let mut cursor = root
        .try_clone()
        .map_err(|_| "The temporary root could not be rebound")?;
    let mut count = 0;
    for component in relative.components() {
        let std::path::Component::Normal(name) = component else {
            return Err("Ambiguous reviewed parent components are refused.".into());
        };
        cursor = open_child(&cursor, name, true)?;
        let metadata = cursor
            .metadata()
            .map_err(|_| "A reviewed ancestor became unreadable")?;
        if reviewed.ancestors.get(count) != Some(&identity(&metadata))
            || metadata.uid() != uid
            || metadata.mode() & 0o022 != 0
        {
            return Err("A reviewed ancestor pathname changed at the final boundary.".into());
        }
        count += 1;
    }
    if count != reviewed.ancestors.len()
        || !identity(
            &cursor
                .metadata()
                .map_err(|_| "Reviewed parent unavailable")?,
        )
        .same_entity(identity(
            &held_parent
                .metadata()
                .map_err(|_| "Held parent unavailable")?,
        ))
    {
        return Err("The reviewed parent changed at the final boundary.".into());
    }
    Ok(root)
}

fn remove_empty_stage(root: &File, name: &std::ffi::OsStr, stage: &File) -> bool {
    let Ok(current) = open_child(root, name, true) else {
        return false;
    };
    let (Ok(current), Ok(held)) = (current.metadata(), stage.metadata()) else {
        return false;
    };
    if !identity(&current).same_entity(identity(&held)) {
        return false;
    }
    let Ok(name) = CString::new(name.as_bytes()) else {
        return false;
    };
    // Only the held root's verified, empty stage may be removed. Never
    // resolve a raw absolute path that a concurrent actor could replace.
    unsafe { libc::unlinkat(root.as_raw_fd(), name.as_ptr(), libc::AT_REMOVEDIR) == 0 }
}

fn descriptor_path(file: &File) -> Option<PathBuf> {
    let mut bytes = [0u8; libc::PATH_MAX as usize];
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPATH, bytes.as_mut_ptr()) } != 0 {
        return None;
    }
    let end = bytes.iter().position(|byte| *byte == 0)?;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(&bytes[..end])))
}

fn restore_reviewed_object(
    stage: &File,
    parent: &File,
    destination: &CStr,
    reviewed: FileIdentity,
) -> bool {
    // If the staged leaf was renamed/replaced, restore only the accepted
    // identity. A substitute must never be moved to the original path.
    let Ok((children, truncated)) = names(stage, 512) else {
        return false;
    };
    if truncated {
        return false;
    }
    let mut accepted_name = None;
    for name in children {
        let Ok(file) = open_child(stage, &name, false) else {
            continue;
        };
        let Ok(metadata) = file.metadata() else {
            continue;
        };
        if !identity(&metadata).same_entity(reviewed) {
            continue;
        }
        if accepted_name.is_some() {
            return false;
        }
        accepted_name = CString::new(name.as_bytes()).ok();
    }
    accepted_name.is_some_and(|name| unsafe {
        libc::renameatx_np(
            stage.as_raw_fd(),
            name.as_ptr(),
            parent.as_raw_fd(),
            destination.as_ptr(),
            libc::RENAME_EXCL,
        ) == 0
    })
}

pub(in crate::temporary_storage) fn remove_permanently(
    environment: &PlatformEnvironment,
    reviewed: &TemporaryUnitSnapshot,
    accept_unknown_usage: bool,
    final_owner_scope: Option<&Path>,
    backend: &dyn crate::removal::RemovalBackend,
) -> Result<(), RemovalError> {
    remove_permanently_with_probe(
        environment,
        reviewed,
        accept_unknown_usage,
        final_owner_scope,
        backend,
        &observe_with_inspection_handles,
    )
}

pub(in crate::temporary_storage) fn remove_permanently_with_probe(
    environment: &PlatformEnvironment,
    reviewed: &TemporaryUnitSnapshot,
    accept_unknown_usage: bool,
    final_owner_scope: Option<&Path>,
    backend: &dyn crate::removal::RemovalBackend,
    final_probe: &dyn Fn(&PlatformEnvironment, &Path, &[i32]) -> TemporaryUsageObservation,
) -> Result<(), RemovalError> {
    remove_permanently_with_final_check(
        environment,
        reviewed,
        accept_unknown_usage,
        final_owner_scope,
        backend,
        final_probe,
        None,
    )
}

/// Opens the reviewed root and the unit's folder while both are still the ones
/// that were reviewed. Only looks.
fn open_reviewed(
    environment: &PlatformEnvironment,
    reviewed: &TemporaryUnitSnapshot,
    final_owner_scope: Option<&Path>,
) -> Result<(u32, File, File), String> {
    if final_owner_scope.is_some_and(|scope| {
        (scope == reviewed.root && reviewed.framework.is_none())
            || scope == reviewed.path
            || !scope.starts_with(&reviewed.root)
            || !reviewed.path.starts_with(scope)
    }) {
        return Err("The generated owner-use scope is outside its reviewed ancestry.".into());
    }
    let uid = environment
        .current_user_id()
        .ok_or("Current user unavailable")?;
    recheck_temporary_unit(environment, reviewed, &AtomicBool::new(false))?;
    let root = open_root(&reviewed.root)?;
    let parent = open_root(
        reviewed
            .path
            .parent()
            .ok_or("The temporary root itself is never a target")?,
    )?;
    if !identity(
        &root
            .metadata()
            .map_err(|_| "Temporary root became unreadable")?,
    )
    .same_entity(reviewed.root_identity)
    {
        return Err("The temporary root changed after review.".into());
    }
    bind_original_locator(reviewed, &root, &parent, uid)?;
    Ok((uid, root, parent))
}

#[allow(clippy::too_many_arguments)]
pub(in crate::temporary_storage) fn remove_permanently_with_final_check(
    environment: &PlatformEnvironment,
    reviewed: &TemporaryUnitSnapshot,
    accept_unknown_usage: bool,
    final_owner_scope: Option<&Path>,
    backend: &dyn crate::removal::RemovalBackend,
    final_probe: &dyn Fn(&PlatformEnvironment, &Path, &[i32]) -> TemporaryUsageObservation,
    final_provenance: Option<FinalFrameworkChecks<'_>>,
) -> Result<(), RemovalError> {
    let (uid, root, parent) =
        open_reviewed(environment, reviewed, final_owner_scope).map_err(RemovalError::Kept)?;
    let stage_name = CString::new(format!(".neati-reviewed-{}", uuid::Uuid::new_v4())).unwrap();
    if unsafe { libc::mkdirat(root.as_raw_fd(), stage_name.as_ptr(), 0o700) } != 0 {
        return Err(RemovalError::Failed(
            "Could not create the private same-volume Trash staging directory.".into(),
        ));
    }
    let stage_path = reviewed
        .root
        .join(std::ffi::OsStr::from_bytes(stage_name.as_bytes()));
    let stage = open_child(
        &root,
        std::ffi::OsStr::from_bytes(stage_name.as_bytes()),
        true,
    )
    .map_err(RemovalError::Failed)?;
    let name = CString::new(reviewed.path.file_name().unwrap().as_bytes()).unwrap();
    let moved = unsafe {
        libc::renameatx_np(
            parent.as_raw_fd(),
            name.as_ptr(),
            stage.as_raw_fd(),
            name.as_ptr(),
            libc::RENAME_EXCL,
        )
    };
    if moved != 0 {
        remove_empty_stage(
            &root,
            std::ffi::OsStr::from_bytes(stage_name.as_bytes()),
            &stage,
        );
        return Err(RemovalError::Failed(
            "The temporary unit could not be staged without overwriting another entry.".into(),
        ));
    }
    let staged_path = stage_path.join(reviewed.path.file_name().unwrap());
    let checked = (|| -> Result<(File, File, File, File), String> {
        let held = open_child(&stage, reviewed.path.file_name().unwrap(), false)?;
        let meta = held
            .metadata()
            .map_err(|_| "The staged unit could not be verified")?;
        if !identity(&meta).same_entity(reviewed.identity) {
            return Err("This was replaced since the scan, so it was kept. Scan again.".into());
        }
        let mut tree = Tree::for_unit(reviewed.framework);
        tree.walk(
            &held,
            Path::new(""),
            0,
            reviewed.identity.device(),
            environment
                .current_user_id()
                .ok_or("Current user unavailable")?,
            &AtomicBool::new(false),
        );
        if tree.refusal().is_some()
            || crate::digest_hex(tree.hash.finalize()) != reviewed.fingerprint
        {
            return Err("This changed since the scan, so it was kept. Scan again.".into());
        }
        // Close our measurement handle before lsof; our own held file or
        // directory must not manufacture an active-owner observation.
        drop(held);
        if let Some((check, _)) = final_provenance {
            check(&staged_path)?;
        }
        let inspection_fds = [root.as_raw_fd(), parent.as_raw_fd(), stage.as_raw_fd()];
        if let Some(scope) = final_owner_scope {
            // Generated scopes retain their complete project-use policy
            // through the final boundary. #397 unknown consent cannot
            // authorize this narrower generated-only operation.
            let owner_use = final_probe(environment, scope, &inspection_fds);
            if owner_use.state != TemporaryUsageState::NoUseDetected {
                return Err(format!("Generated project use is active or unknown at the final boundary; the unit was kept. {}", owner_use.evidence.join(" ")));
            }
        }
        let usage = final_probe(environment, &staged_path, &inspection_fds);
        if usage.state == TemporaryUsageState::InUse {
            return Err(
                "A program started using this, so it was kept. Close it, then scan again.".into(),
            );
        }
        if usage.state == TemporaryUsageState::UnableToDetermine
            && (!accept_unknown_usage || final_owner_scope.is_some())
        {
            return Err(
                "neati could no longer tell whether this is in use, so it was kept. Review it again."
                    .into(),
            );
        }
        let final_held = open_child(&stage, reviewed.path.file_name().unwrap(), false)?;
        let mut final_tree = Tree::for_unit(reviewed.framework);
        final_tree.walk(
            &final_held,
            Path::new(""),
            0,
            reviewed.identity.device(),
            environment
                .current_user_id()
                .ok_or("Current user unavailable")?,
            &AtomicBool::new(false),
        );
        if final_tree.refusal().is_some()
            || crate::digest_hex(final_tree.hash.finalize()) != reviewed.fingerprint
        {
            return Err("This changed during the last check, so it was kept. Scan again.".into());
        }
        if let Some((check_staged, check_metadata)) = final_provenance {
            // The final use probes may outlive an index-only ownership
            // change. Re-derive the original Git namespace and complete
            // generated contract again, even when the held tree matches.
            check_staged(&staged_path)?;
            check_metadata()?;
        }
        let rebound_root = bind_original_locator(reviewed, &root, &parent, uid)?;
        let rebound_stage = open_child(
            &rebound_root,
            std::ffi::OsStr::from_bytes(stage_name.as_bytes()),
            true,
        )?;
        let current_stage = rebound_stage
            .metadata()
            .map_err(|_| "Staging metadata became unreadable")?;
        let held_stage = stage
            .metadata()
            .map_err(|_| "Held staging metadata became unreadable")?;
        if !identity(&current_stage).same_entity(identity(&held_stage))
            || current_stage.uid() != uid
            || current_stage.mode() & 0o077 != 0
        {
            return Err("The private staging pathname changed at the final boundary.".into());
        }
        let rebound_leaf = open_child(&rebound_stage, reviewed.path.file_name().unwrap(), false)?;
        if !identity(
            &rebound_leaf
                .metadata()
                .map_err(|_| "Staged leaf became unreadable")?,
        )
        .same_entity(reviewed.identity)
        {
            return Err("The staged leaf pathname changed at the final boundary.".into());
        }
        Ok((final_held, rebound_leaf, rebound_stage, rebound_root))
    })();
    let outcome = checked.map_err(RemovalError::Kept).and_then(|held| {
        let (final_held, rebound_leaf, rebound_stage, rebound_root) = held;
        backend.remove_checked(&staged_path, reviewed.identity, &|backend_fds| {
            let mut inspection_fds = vec![
                root.as_raw_fd(),
                parent.as_raw_fd(),
                stage.as_raw_fd(),
                final_held.as_raw_fd(),
                rebound_leaf.as_raw_fd(),
                rebound_stage.as_raw_fd(),
                rebound_root.as_raw_fd(),
            ];
            inspection_fds.extend_from_slice(backend_fds);
            if let Some(scope) = final_owner_scope {
                let usage = final_probe(environment, scope, &inspection_fds);
                if usage.state != TemporaryUsageState::NoUseDetected {
                    return Err(
                        "Generated project use became active or unknown during removal inspection"
                            .into(),
                    );
                }
            }
            let usage = final_probe(environment, &staged_path, &inspection_fds);
            if usage.state == TemporaryUsageState::InUse
                || (usage.state == TemporaryUsageState::UnableToDetermine
                    && (!accept_unknown_usage || final_owner_scope.is_some()))
            {
                return Err("Temporary unit use changed during removal inspection".into());
            }
            if let Some((check_staged, check_metadata)) = final_provenance {
                check_staged(&staged_path)?;
                check_metadata()?;
            }
            bind_original_locator(reviewed, &root, &parent, uid)?;
            Ok(())
        })
    });
    if let Err(stopped) = outcome {
        let restored = restore_reviewed_object(&stage, &parent, &name, reviewed.identity);
        let recovery_parent =
            descriptor_path(&parent).unwrap_or_else(|| reviewed.path.parent().unwrap().into());
        let recovery_stage = descriptor_path(&stage).unwrap_or(stage_path.clone());
        let removed_stage = remove_empty_stage(
            &root,
            std::ffi::OsStr::from_bytes(stage_name.as_bytes()),
            &stage,
        );
        if restored {
            return Err(stopped.reworded(|reason| format!(
                "{reason} The remaining reviewed unit was restored at {}. Any entries already permanently removed cannot be restored.{}",
                recovery_parent
                    .join(reviewed.path.file_name().unwrap())
                    .display(),
                if removed_stage {
                    String::new()
                } else {
                    format!(
                        " Unverified staging entries were preserved at {}.",
                        recovery_stage.display()
                    )
                }
            )));
        }
        let misplaced = |reason: String| {
            format!("{reason} The original name is occupied or the accepted object was renamed; inspect {} and {} to restore it manually. No substitute was moved.", recovery_parent.display(), recovery_stage.display())
        };
        return Err(match stopped {
            RemovalError::Stopped(reason) => RemovalError::Stopped(misplaced(reason)),
            // It is not where it was, so it was not simply left alone.
            RemovalError::Kept(reason) | RemovalError::Failed(reason) => {
                RemovalError::Failed(misplaced(reason))
            }
        });
    }
    remove_empty_stage(
        &root,
        std::ffi::OsStr::from_bytes(stage_name.as_bytes()),
        &stage,
    );
    Ok(())
}
