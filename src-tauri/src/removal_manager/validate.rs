//! Every check a reviewed target must pass immediately before it is removed.

use super::*;

/// A reviewed target that passed execution-time validation.
///
/// The type has no constructor outside this module: [`validate_target`]
/// produces it immediately before removal, and it is what [`RemovalExecutor`]
/// passes to the port. Its purpose is to keep the ordering of
/// validate-then-remove structural inside the reviewed-storage context, not to
/// seal the port itself: the port is a raw OS primitive, and the authority is
/// this layer's validation plus the fact that `RemovalExecutor` holds the only
/// production handle to the backend.
#[derive(Debug)]
pub(super) struct ApprovedRemovalTarget<'a> {
    target: &'a RemovalTarget,
}

impl<'a> ApprovedRemovalTarget<'a> {
    fn new(target: &'a RemovalTarget) -> Self {
        Self { target }
    }

    /// The target exactly as it was reviewed.
    pub(super) fn target(&self) -> &'a RemovalTarget {
        self.target
    }

    /// The reviewed path to remove.
    pub(super) fn path(&self) -> &Path {
        &self.target.path
    }
}

/// Revalidates one reviewed target immediately before removal.
///
pub(super) type OwnershipProbe<'a> =
    dyn Fn(&PlatformEnvironment, &Path, &Path) -> crate::models::ArtifactOwnershipEvidence + 'a;

pub(super) fn probe_ownership(
    environment: &PlatformEnvironment,
    project: &Path,
    artifact: &Path,
) -> crate::models::ArtifactOwnershipEvidence {
    neati_platform::artifact_ownership::probe_artifact_ownership(
        environment,
        project,
        artifact,
        &AtomicBool::new(false),
    )
}

/// Scope, symlink components, identity, developer-artifact evidence, and the
/// app-related checks all run here, and the return value is the authority the
/// removal executor accepts, so a target that failed a check cannot reach the port.
pub(super) fn validate_target<'a>(
    environment: &PlatformEnvironment,
    target: &'a RemovalTarget,
) -> Result<ApprovedRemovalTarget<'a>, String> {
    validate_target_with_probe(environment, target, &probe_ownership)
}

/// A project build output or dependency store is removed only while no
/// process has files open in it (#494, #504). Unknown refuses: the check must
/// prove the folder idle.
pub(super) fn build_output_use_refusal(
    target: &RemovalTarget,
    open_files: &dyn neati_platform::open_files::OpenFileProbe,
) -> Result<(), String> {
    let RemovalScope::DeveloperArtifact { kind, .. } = &target.scope else {
        return Ok(());
    };
    if !crate::developer_artifacts::preselection::checks_use_before_removal(*kind) {
        return Ok(());
    }
    match crate::developer_artifacts::preselection::refusal_before_removal(
        open_files.observe(&target.path),
    ) {
        Some(reason) => Err(reason.into()),
        None => Ok(()),
    }
}

/// What cleanup rules chose is removed only while they still take it (#504).
pub(super) fn rules_refusal(
    target: &RemovalTarget,
    rules: Option<&crate::developer_artifacts::preselection::Recheck<'_>>,
) -> Result<(), String> {
    match (&target.scope, rules) {
        (
            RemovalScope::DeveloperArtifact {
                kind, project_root, ..
            },
            Some(rules),
        ) => match rules.refusal(*kind, &target.path, project_root) {
            Some(reason) => Err(reason.into()),
            None => Ok(()),
        },
        _ => Ok(()),
    }
}

pub(super) fn validate_target_with_probe<'a>(
    environment: &PlatformEnvironment,
    target: &'a RemovalTarget,
    ownership_probe: &OwnershipProbe<'_>,
) -> Result<ApprovedRemovalTarget<'a>, String> {
    match &target.scope {
        RemovalScope::LargeFile { .. } => {
            if !is_allowed_large_file_path(environment, &target.path) {
                return Err(
                    "Skipped because the file moved outside the approved Large Files scope."
                        .to_string(),
                );
            }
            let root = allowed_large_file_root(environment, &target.path).ok_or_else(|| {
                "Skipped because the file has no approved Large Files root.".to_string()
            })?;
            validate_no_symlink_components(&target.path, &root, environment)?;
        }
        RemovalScope::AppBundle => {
            let Some(root) = application_root_for_path(environment, &target.path) else {
                return Err("Skipped because the app moved outside Applications.".to_string());
            };
            validate_no_symlink_components(&target.path, &root, environment)?;
            if is_application_running(&target.path) {
                return Err("Skipped because the reviewed application is running.".to_string());
            }
        }
        RemovalScope::AppRelated => {
            if Blacklist::is_blacklisted_with(&target.path, environment) {
                return Err("Skipped because the path is protected by neati.".to_string());
            }
            let root = app_data_root_for_path(environment, &target.path).ok_or_else(|| {
                "Skipped because related data moved outside the approved Library scope.".to_string()
            })?;
            validate_no_symlink_components(&target.path, &root, environment)?;
        }
        RemovalScope::DeveloperArtifact {
            workspace_root,
            workspace_identity,
            project_root,
            project_identity,
            artifact_relative,
            marker_identities,
            kind,
            framework_fingerprint,
            framework_snapshot,
            stale_units,
            by_hand,
        } => {
            // A trim names its exact units and nothing else does (#537).
            let trims = *kind == crate::models::DeveloperArtifactKind::CargoStaleUnits;
            if trims != !stale_units.is_empty()
                || stale_units.iter().any(|unit| {
                    crate::developer_artifacts::cargo_units::unit_kind(&unit.relative).is_none()
                })
            {
                return Err(
                    "Skipped because the reviewed build units do not match the plan.".into(),
                );
            }
            if crate::developer_artifacts::preselection::is_build_output(*kind) {
                let now = crate::developer_artifacts::by_hand::in_output(&target.path, *kind);
                if !now.is_within(by_hand) {
                    return Err(match now.names() {
                        Some(_) => "Skipped because it now also holds files that no build wrote. Scan again to see them.",
                        None => "Skipped because neati can no longer look through all of it, and it may hold files that no build wrote.",
                    }
                    .into());
                }
            }
            if crate::developer_artifacts::framework_generated_kind(*kind).is_some() {
                let snapshot = framework_snapshot
                    .as_ref()
                    .ok_or("A typed framework snapshot is missing; scan again.")?;
                if snapshot.path != target.path || snapshot.root != *project_root {
                    return Err(
                        "The framework snapshot is outside the reviewed target scope.".into(),
                    );
                }
            }
            validate_developer_artifact_target(
                environment,
                target,
                workspace_root,
                workspace_identity,
                project_root,
                project_identity,
                artifact_relative,
                marker_identities,
                *kind,
                framework_fingerprint.as_deref(),
                ownership_probe,
            )?;
        }
    }

    let current = identity_from_path(&target.path)
        .ok_or_else(|| "Skipped because the item disappeared or became a symlink.".to_string())?;
    if target.identity.is_unknown() || current.is_unknown() {
        return Err("Skipped because the item has an unverifiable zero identity.".to_string());
    }
    // A trim never removes its build folder, and every build changes that
    // folder's own times; it binds the same folder, and each unit carries its
    // own reviewed identity (#537).
    let trims = matches!(
        &target.scope,
        RemovalScope::DeveloperArtifact {
            kind: crate::models::DeveloperArtifactKind::CargoStaleUnits,
            ..
        }
    );
    let unchanged = if trims {
        current.entity() == target.identity.entity()
    } else {
        current == target.identity
    };
    if !unchanged {
        return Err("Skipped because of a change since the scan.".to_string());
    }

    match &target.scope {
        RemovalScope::LargeFile { approved_parent } => {
            if target.path.parent() != Some(approved_parent.as_path()) {
                return Err(
                    "Skipped because the file moved outside the reviewed scope.".to_string()
                );
            }
            if target.path.is_dir() {
                return Err("Large Files only moves reviewed files, not directories.".to_string());
            }
        }
        RemovalScope::AppBundle => {
            if target.path.extension().and_then(|value| value.to_str()) != Some("app") {
                return Err(
                    "Skipped because the reviewed app bundle is no longer an app.".to_string(),
                );
            }
        }
        RemovalScope::AppRelated => {
            if !is_allowed_app_data_path(environment, &target.path) {
                return Err(
                    "Skipped because related data moved outside the approved Library scope."
                        .to_string(),
                );
            }
        }
        RemovalScope::DeveloperArtifact { .. } => {
            if !target.path.is_dir() {
                return Err(
                    "Skipped because the developer artifact is no longer a directory.".to_string(),
                );
            }
        }
    }
    Ok(ApprovedRemovalTarget::new(target))
}

#[allow(clippy::too_many_arguments)]
fn validate_developer_artifact_target(
    environment: &PlatformEnvironment,
    target: &RemovalTarget,
    workspace_root: &Path,
    workspace_identity: &ReviewedFileIdentity,
    project_root: &Path,
    project_identity: &ReviewedFileIdentity,
    artifact_relative: &Path,
    marker_identities: &[(PathBuf, ReviewedFileIdentity)],
    kind: DeveloperArtifactKind,
    framework_fingerprint: Option<&str>,
    ownership_probe: &OwnershipProbe<'_>,
) -> Result<(), String> {
    validate_developer_artifact_scope(
        environment,
        target,
        workspace_root,
        workspace_identity,
        project_root,
        project_identity,
        artifact_relative,
        marker_identities,
        kind,
    )?;
    let ownership = ownership_probe(environment, project_root, &target.path);
    if let Some(reason) = ownership.refusal_message() {
        return Err(reason.into());
    }
    if crate::developer_artifacts::framework_generated_kind(kind).is_some() {
        let expected =
            framework_fingerprint.ok_or("Generated framework evidence is missing; scan again.")?;
        let usage =
            neati_platform::temporary_storage::observe_temporary_use(environment, project_root);
        if usage.state != neati_core::domain::storage::TemporaryUsageState::NoUseDetected {
            return Err(
                "Framework project use is active or unknown; stop the owner and scan again.".into(),
            );
        }
        let current = crate::developer_artifacts::verify_framework_generated_contract(
            environment,
            project_root,
            &target.path,
            kind,
            &AtomicBool::new(false),
        )?;
        if current.as_deref() != Some(expected) {
            return Err("Generated framework contents changed after review; scan again.".into());
        }
    }
    // The probe can take several seconds. Rebind the reviewed roots and
    // markers after it, immediately before issuing the move authority.
    validate_developer_artifact_scope(
        environment,
        target,
        workspace_root,
        workspace_identity,
        project_root,
        project_identity,
        artifact_relative,
        marker_identities,
        kind,
    )
}

#[allow(clippy::too_many_arguments)]
fn validate_developer_artifact_scope(
    environment: &PlatformEnvironment,
    target: &RemovalTarget,
    workspace_root: &Path,
    workspace_identity: &ReviewedFileIdentity,
    project_root: &Path,
    project_identity: &ReviewedFileIdentity,
    artifact_relative: &Path,
    marker_identities: &[(PathBuf, ReviewedFileIdentity)],
    kind: DeveloperArtifactKind,
) -> Result<(), String> {
    if target.path == *workspace_root || target.path == *project_root {
        return Err(
            "Skipped because a project or workspace root is never a cleanup target.".to_string(),
        );
    }
    if Blacklist::is_blacklisted_with(target.path.as_path(), environment) {
        return Err("Skipped because the developer artifact is protected by neati.".to_string());
    }
    if !target.path.starts_with(workspace_root)
        || !project_root.starts_with(workspace_root)
        || !artifact_relative_is_allowed(artifact_relative, kind)
    {
        return Err("Skipped because the artifact moved outside its reviewed scope.".to_string());
    }
    validate_no_symlink_components(target.path.as_path(), workspace_root, environment)?;
    if !same_directory_identity(workspace_root, workspace_identity) {
        return Err("Skipped because the project changed since the scan.".to_string());
    }
    if !same_directory_identity(project_root, project_identity) {
        return Err("Skipped because the project folder was replaced after the scan.".to_string());
    }
    let expected_path = project_root.join(artifact_relative);
    if target.path != expected_path {
        return Err(
            "Skipped because the artifact path no longer matches its reviewed type.".to_string(),
        );
    }
    if marker_identities.is_empty() && kind != DeveloperArtifactKind::GoModuleCache {
        return Err("Skipped because project evidence is missing.".to_string());
    }
    // A Python tool cache may instead be evidenced by the standard cache tag
    // inside itself (#479); no other kind may self-certify.
    if kind != DeveloperArtifactKind::GoModuleCache
        && !marker_identities.iter().any(|(marker, _)| {
            marker.parent() == Some(project_root)
                || crate::developer_artifacts::is_inner_cache_tag(kind, &target.path, marker)
        })
    {
        return Err(
            "Skipped because no marker directly identifies the reviewed project root.".to_string(),
        );
    }
    for (marker, identity) in marker_identities {
        if !marker.starts_with(workspace_root)
            || identity_from_path(marker) != Some(identity.clone())
        {
            return Err(
                "Skipped because the project's own files, such as Cargo.toml or package.json, changed after the scan."
                    .to_string(),
            );
        }
    }
    if kind == DeveloperArtifactKind::GoModuleCache && target.path != project_root.join("pkg/mod") {
        return Err(
            "Skipped because the shared Go module cache is outside its explicit scope.".to_string(),
        );
    }
    Ok(())
}

fn same_directory_identity(path: &Path, expected: &ReviewedFileIdentity) -> bool {
    let Some(current) = identity_from_path(path) else {
        return false;
    };
    current.same_entity(expected) && path.is_dir()
}

/// The reviewed macOS application root containing `path`, when one does.
///
/// macOS keeps bundles in the environment's reviewed system root and in the
/// stated profile's own `Applications` folder; `/System/Applications` is not a
/// reviewed location. The literals stay macOS-only: another platform has no
/// application bundles to uninstall here.
pub(super) fn application_root_for_path(
    environment: &PlatformEnvironment,
    path: &Path,
) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let parent = path.parent()?;
    application_roots(environment)
        .into_iter()
        .find(|root| parent == root.as_path())
}

fn application_roots(environment: &PlatformEnvironment) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(system_root) = environment.program_files() {
        roots.push(system_root);
    }
    if let Some(home) = environment.user_home() {
        roots.push(home.join("Applications"));
    }
    roots
}

pub(super) fn is_allowed_app_data_path(environment: &PlatformEnvironment, path: &Path) -> bool {
    app_data_root_for_path(environment, path).is_some()
}

/// The reviewed macOS profile-relative data root containing `path`, when one
/// does. The `Library/...` literals are macOS-only, and the profile they hang
/// off comes from the environment rather than the host.
fn app_data_root_for_path(environment: &PlatformEnvironment, path: &Path) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let home = environment.user_home()?;
    const ROOTS: [&str; 10] = [
        "Library/Application Support",
        "Library/Caches",
        "Library/Logs",
        "Library/Preferences",
        "Library/Saved Application State",
        "Library/Containers",
        "Library/Group Containers",
        "Library/Application Scripts",
        "Library/HTTPStorages",
        "Library/WebKit",
    ];
    ROOTS
        .iter()
        .map(|root| home.join(root))
        .find(|root| path.parent() == Some(root.as_path()))
}

pub(super) fn validate_no_symlink_components(
    path: &Path,
    root: &Path,
    environment: &neati_platform::PlatformEnvironment,
) -> Result<(), String> {
    SymlinkGuard::validate_no_symlink_ancestors(path, root, environment)
        .map_err(|_| "Skipped because the reviewed path contains a symbolic link.".to_string())
}

pub(super) fn is_application_running(path: &Path) -> bool {
    // Fail closed: an application bundle that cannot be resolved, or a process
    // list that cannot be read, counts as running so the pre-deletion check never removes an unverifiable app.
    let Ok(canonical) = path.canonicalize() else {
        return true;
    };
    let canonical = neati_platform::NativePlatformPaths::normalize_verbatim_path(&canonical);
    crate::process_list::running_programs()
        .is_none_or(|programs| crate::process_list::runs_inside(&programs, &canonical))
}
