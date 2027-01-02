/// An executor whose pre-removal use check states an idle build folder,
/// so removal verdicts never depend on how fast lsof answers (#494).
fn idle_executor(backend: Arc<dyn neati_platform::RemovalBackend>) -> RemovalExecutor {
    RemovalExecutor::new(backend).with_open_file_probe(Arc::new(
        neati_platform::open_files::FixedOpenFileProbe(
            neati_platform::open_files::OpenFileState::Idle,
        ),
    ))
}

use super::*;
use crate::models::FileIdentity;
use neati_platform::description::KnownFolder;
use neati_platform::path_algebra::PathFlavor;
use neati_platform::paths::SimulatedPaths;
use std::collections::HashMap;

fn ownership_fixture() -> (
    tempfile::TempDir,
    PlatformEnvironment,
    DeveloperArtifactInventory,
) {
    artifact_fixture(|project| {
        std::fs::create_dir_all(project.join("target/assets")).unwrap();
        std::fs::write(project.join("Cargo.toml"), "[package]\nname='fixture'\n").unwrap();
        std::fs::write(project.join("target/assets/output.bin"), b"generated").unwrap();
    })
}

/// A workspace with one project laid out by `layout` and one artifact.
fn artifact_fixture(
    layout: impl FnOnce(&Path),
) -> (
    tempfile::TempDir,
    PlatformEnvironment,
    DeveloperArtifactInventory,
) {
    let (temp, environment, inventory) = workspace_fixture(|root| layout(&root.join("project")));
    assert_eq!(inventory.records.len(), 1);
    assert_eq!(
        inventory.records.values().next().unwrap().artifact.status,
        DeveloperArtifactStatus::Complete
    );
    (temp, environment, inventory)
}

/// A workspace laid out by `layout`, scanned.
fn workspace_fixture(
    layout: impl FnOnce(&Path),
) -> (
    tempfile::TempDir,
    PlatformEnvironment,
    DeveloperArtifactInventory,
) {
    let temp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(temp.path())
        .unwrap()
        .join("workspace");
    layout(&root);
    std::fs::write(temp.path().join("outside-sentinel"), b"authored outside").unwrap();
    let git = if cfg!(windows) {
        PathBuf::from(r"C:\Program Files\Git\cmd\git.exe")
    } else {
        PathBuf::from("/usr/bin/git")
    };
    let environment = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(temp.path())
        .with_temp_dir(temp.path())
        .with_tool("git", git);
    let workspace = crate::developer_artifacts::DeveloperWorkspaceRecord {
        workspace: crate::models::DeveloperWorkspace {
            id: "fixture-workspace".into(),
            name: "Fixture".into(),
            display_path: root.to_string_lossy().into_owned(),
            path: root.to_string_lossy().into_owned(),
        },
        path: root.clone(),
        identity: identity_from_path(&root).unwrap(),
        created_at: unix_timestamp(),
        whole_home: false,
    };
    let inventory = crate::developer_artifacts::DeveloperArtifactScanner::scan_workspaces(
        &environment,
        &[workspace],
        crate::developer_artifacts::FolderAccess::NotGated,
        Arc::new(AtomicBool::new(false)),
        |_| {},
    )
    .unwrap();
    (temp, environment, inventory)
}

fn fixture_git(environment: &PlatformEnvironment, root: &Path, args: &[&str]) {
    let git = environment.tool("git").unwrap().path().unwrap();
    let output = std::process::Command::new(git)
        .current_dir(root)
        .args(["-c", "core.fsmonitor="])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn fresh_authored_content_at_planning_and_final_boundary_never_reaches_trash() {
    for mutation in [
        "tracked",
        "keypair",
        "git-directory",
        "git-file",
        "corrupt-repository",
    ] {
        let (temp, environment, inventory) = ownership_fixture();
        let record = inventory.records.values().next().unwrap();
        fixture_git(&environment, &record.project_root, &["init", "-q"]);
        fixture_git(
            &environment,
            &record.project_root,
            &["add", "--", "Cargo.toml"],
        );
        let ids = [record.artifact.id.clone()];
        let plan = RemovalPlanner::from_developer_artifacts(&environment, &inventory, &ids)
            .unwrap_or_else(|error| {
                panic!(
                    "{mutation}: initial generated plan refused: {error}; fresh ownership: {:?}",
                    probe_ownership(&environment, &record.project_root, &record.path)
                )
            });
        let root_identity = identity_from_path(&record.path).unwrap();
        match mutation {
            "tracked" => fixture_git(
                &environment,
                &record.project_root,
                &["add", "--", "target/assets/output.bin"],
            ),
            "keypair" => {
                std::fs::write(record.path.join("assets/example-keypair.json"), b"not read")
                    .unwrap()
            }
            "git-directory" => std::fs::create_dir(record.path.join("assets/.git")).unwrap(),
            "git-file" => {
                std::fs::write(record.path.join("assets/.git"), "gitdir: /outside\n").unwrap()
            }
            "corrupt-repository" => std::fs::write(
                record.project_root.join(".git/index"),
                "malformed index metadata",
            )
            .unwrap(),
            _ => unreachable!(),
        }
        assert_eq!(
            identity_from_path(&record.path).unwrap(),
            root_identity,
            "descendant changes leave the root identity unchanged"
        );
        let again = RemovalPlanner::from_developer_artifacts(&environment, &inventory, &ids);
        assert!(
            again.unwrap().targets.is_empty(),
            "{mutation} must revoke planning authority"
        );
        let backend = Arc::new(neati_platform::MockRemovalBackend::new());
        let result = idle_executor(backend.clone()).execute(&environment, plan);
        assert_eq!(result.removed_count, 0, "{mutation}");
        assert_eq!(result.skipped_count, 1, "{mutation}");
        assert!(
            backend.removed().is_empty(),
            "{mutation} must not reach the Trash port"
        );
        assert_eq!(
            std::fs::read(temp.path().join("outside-sentinel")).unwrap(),
            b"authored outside"
        );
        assert!(record.path.join("assets/output.bin").is_file());
    }
}

/// A workspace with one Cargo project for each name, scanned.
fn cargo_projects(
    names: &[&str],
) -> (
    tempfile::TempDir,
    PlatformEnvironment,
    DeveloperArtifactInventory,
) {
    workspace_fixture(|root| {
        for name in names {
            std::fs::create_dir_all(root.join(name).join("target/assets")).unwrap();
            std::fs::write(root.join(name).join("Cargo.toml"), "[package]\n").unwrap();
            std::fs::write(root.join(name).join("target/assets/output.bin"), b"built").unwrap();
        }
    })
}

fn project<'a>(
    inventory: &'a DeveloperArtifactInventory,
    name: &str,
) -> &'a DeveloperArtifactRecord {
    inventory
        .records
        .values()
        .find(|record| record.project_root.ends_with(name))
        .unwrap()
}

/// Somebody works in one project while the others are cleaned.
#[test]
fn a_folder_that_changed_since_the_scan_stays_and_the_others_still_go() {
    let (_temp, environment, inventory) = cargo_projects(&["worked-on", "finished", "noted"]);
    let record = |name: &str| project(&inventory, name);
    let (worked_on, finished, noted) = (record("worked-on"), record("finished"), record("noted"));
    std::fs::write(
        worked_on.project_root.join("Cargo.toml"),
        "[package]\nname = 'new'\n",
    )
    .unwrap();
    std::fs::write(noted.path.join("plan.md"), "only here").unwrap();
    let id = |record: &DeveloperArtifactRecord| record.artifact.id.clone();

    let both = [id(worked_on), id(finished)];
    let plan = RemovalPlanner::from_developer_artifacts(&environment, &inventory, &both).unwrap();
    let preview = plan.preview(300);
    assert_eq!(preview.item_count, 1);
    assert_eq!(preview.allocated_size, finished.artifact.allocated_bytes);
    assert_eq!(preview.left_out.len(), 1);
    assert_eq!(preview.left_out[0].item_id, id(worked_on));
    assert!(preview.left_out[0].message.contains("changed"));

    let backend = Arc::new(neati_platform::MockRemovalBackend::new());
    let result = idle_executor(backend.clone()).execute(&environment, plan);
    assert_eq!(backend.removed(), vec![finished.path.clone()]);
    assert_eq!((result.removed_count, result.skipped_count), (1, 1));
    assert_eq!(result.items[1], preview.left_out[0]);

    // Without any that can go, each of them still says why it stays.
    let stay = [id(worked_on), id(noted)];
    let plan = RemovalPlanner::from_developer_artifacts(&environment, &inventory, &stay).unwrap();
    assert!(plan.targets.is_empty());
    let result = idle_executor(backend.clone()).execute(&environment, plan);
    assert_eq!((result.removed_count, result.skipped_count), (0, 2));
    assert!(result.items[0].message.contains("Cargo.toml"));
    assert!(result.items[1].message.contains("no build wrote"));
    assert_eq!(backend.removed().len(), 1);
    // What no scan could have offered still refuses the whole plan.
    let unknown = [id(finished), "forged".to_string()];
    assert!(RemovalPlanner::from_developer_artifacts(&environment, &inventory, &unknown).is_err());
}

/// `cargo clean` ran meanwhile. That is what was asked for, so the folder was
/// neither removed by neati nor kept.
#[test]
fn a_folder_that_is_gone_is_neither_removed_nor_kept() {
    let (_temp, environment, inventory) =
        cargo_projects(&["gone", "going", "finished", "unplugged"]);
    let record = |name: &str| project(&inventory, name);
    let ids = ["gone", "going", "finished", "unplugged"].map(|it| record(it).artifact.id.clone());
    std::fs::remove_dir_all(&record("gone").path).unwrap();
    // The project is missing with it, as on a disk that is not connected.
    std::fs::remove_dir_all(&record("unplugged").project_root).unwrap();

    let plan = RemovalPlanner::from_developer_artifacts(&environment, &inventory, &ids).unwrap();
    assert_eq!(plan.targets.len(), 2);
    assert_eq!(plan.left_out[0], RemovalItemResult::gone(ids[0].clone()));
    assert_eq!(plan.left_out[1].item_id, ids[3]);
    assert!(!plan.left_out[1].already_gone);

    std::fs::remove_dir_all(&record("going").path).unwrap();
    let backend = Arc::new(neati_platform::MockRemovalBackend::new());
    let result = idle_executor(backend.clone()).execute(&environment, plan);
    assert_eq!(backend.removed(), vec![record("finished").path.clone()]);
    assert_eq!((result.removed_count, result.skipped_count), (1, 1));
    assert_eq!((result.failed_count, result.partial_count), (0, 0));
    let gone: Vec<&str> = result
        .items
        .iter()
        .filter(|item| item.already_gone)
        .map(|item| item.item_id.as_str())
        .collect();
    assert_eq!(gone, [&ids[1], &ids[0]]);
}

/// "It holds files no build wrote" is a claim about what was seen.
#[cfg(unix)]
#[test]
fn a_folder_nobody_can_look_through_any_more_stays_for_that_reason() {
    use std::os::unix::fs::PermissionsExt;
    let (_temp, environment, inventory) = cargo_projects(&["closed"]);
    let record = project(&inventory, "closed");
    let access = |mode| {
        std::fs::set_permissions(&record.path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    access(0o000);
    let ids = [record.artifact.id.clone()];
    let plan = RemovalPlanner::from_developer_artifacts(&environment, &inventory, &ids);
    access(0o755);
    let plan = plan.unwrap();
    assert!(plan.targets.is_empty());
    let message = &plan.left_out[0].message;
    assert!(message.contains("no longer look through"), "{message}");
}

#[test]
fn ordinary_verified_generated_fixture_still_reaches_the_recording_trash_port() {
    let (_temp, environment, inventory) = ownership_fixture();
    let record = inventory.records.values().next().unwrap();
    let plan = RemovalPlanner::from_developer_artifacts(
        &environment,
        &inventory,
        std::slice::from_ref(&record.artifact.id),
    )
    .unwrap();
    let backend = Arc::new(neati_platform::MockRemovalBackend::new());
    let result = idle_executor(backend.clone()).execute(&environment, plan);
    assert_eq!(result.removed_count, 1);
    assert_eq!(backend.removed(), vec![record.path.clone()]);
}

#[test]
fn a_build_output_is_removed_only_while_it_is_proven_idle() {
    use neati_platform::open_files::{FixedOpenFileProbe, OpenFileState};
    for (state, removed) in [
        (OpenFileState::Idle, true),
        (OpenFileState::InUse, false),
        (OpenFileState::Unknown, false),
    ] {
        let (_temp, environment, inventory) = ownership_fixture();
        let record = inventory.records.values().next().unwrap();
        assert_eq!(
            record.artifact.kind,
            crate::models::DeveloperArtifactKind::CargoTarget
        );
        let plan = RemovalPlanner::from_developer_artifacts(
            &environment,
            &inventory,
            std::slice::from_ref(&record.artifact.id),
        )
        .unwrap();
        let backend = Arc::new(neati_platform::MockRemovalBackend::new());
        let result = RemovalExecutor::new(backend.clone())
            .with_open_file_probe(Arc::new(FixedOpenFileProbe(state)))
            .execute(&environment, plan);
        assert_eq!(result.removed_count == 1, removed, "{state:?}");
        assert_eq!(backend.removed().is_empty(), !removed, "{state:?}");
        if !removed {
            assert!(
                result.items[0].message.contains("this folder"),
                "{state:?}: {}",
                result.items[0].message
            );
            assert!(record.path.join("assets/output.bin").is_file());
        }
    }
}

#[test]
fn a_dependency_store_is_removed_only_while_it_is_proven_idle() {
    use neati_platform::open_files::{FixedOpenFileProbe, OpenFileState};
    for (state, removed) in [
        (OpenFileState::Idle, true),
        (OpenFileState::InUse, false),
        (OpenFileState::Unknown, false),
    ] {
        let (_temp, environment, inventory) = artifact_fixture(|project| {
            std::fs::create_dir_all(project.join("node_modules/pkg")).unwrap();
            std::fs::write(project.join("package.json"), "{}").unwrap();
            std::fs::write(project.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
            std::fs::write(project.join("node_modules/pkg/index.js"), b"generated").unwrap();
        });
        let record = inventory.records.values().next().unwrap();
        assert_eq!(
            record.artifact.kind,
            crate::models::DeveloperArtifactKind::NodeModules
        );
        let plan = RemovalPlanner::from_developer_artifacts(
            &environment,
            &inventory,
            std::slice::from_ref(&record.artifact.id),
        )
        .unwrap();
        let backend = Arc::new(neati_platform::MockRemovalBackend::new());
        let result = RemovalExecutor::new(backend.clone())
            .with_open_file_probe(Arc::new(FixedOpenFileProbe(state)))
            .execute(&environment, plan);
        assert_eq!(result.removed_count == 1, removed, "{state:?}");
        assert_eq!(backend.removed().is_empty(), !removed, "{state:?}");
        if !removed {
            assert!(record.path.join("pkg/index.js").is_file(), "{state:?}");
        }
    }
}

#[test]
fn replaced_project_during_probe_cannot_gain_the_old_plan_authority() {
    use neati_platform::RemovalBackend;
    let (temp, environment, inventory) = ownership_fixture();
    let record = inventory.records.values().next().unwrap();
    let plan = RemovalPlanner::from_developer_artifacts(
        &environment,
        &inventory,
        std::slice::from_ref(&record.artifact.id),
    )
    .unwrap();
    let backend = neati_platform::MockRemovalBackend::new();
    let old_project = temp.path().join("original-project");
    let result = RemovalExecutor::execute_with_probe(
        &environment,
        plan,
        |approved| {
            backend.remove_checked(
                approved.path(),
                approved.target().identity.entity(),
                &|_| {
                    validate_target_with_probe(&environment, approved.target(), &probe_ownership)
                        .map(|_| ())
                },
            )
        },
        &|_, project, _| {
            std::fs::rename(project, &old_project).unwrap();
            std::fs::create_dir_all(project.join("target/assets")).unwrap();
            std::fs::write(
                project.join("Cargo.toml"),
                "[package]\nname='replacement'\n",
            )
            .unwrap();
            std::fs::write(
                project.join("target/assets/output.bin"),
                b"replacement content",
            )
            .unwrap();
            crate::models::ArtifactOwnershipEvidence::VerifiedGenerated
        },
    );
    assert_eq!(result.removed_count, 0);
    assert!(backend.removed().is_empty());
    assert!(result.items[0]
        .message
        .contains("project folder was replaced"));
    assert_eq!(
        std::fs::read(old_project.join("target/assets/output.bin")).unwrap(),
        b"generated"
    );
}

#[test]
fn framework_observations_cannot_be_forged_into_plans_or_final_move_authority() {
    let (_temp, environment, mut inventory) = ownership_fixture();
    let record = inventory.records.values().next().unwrap();
    let mut plan = RemovalPlanner::from_developer_artifacts(
        &environment,
        &inventory,
        std::slice::from_ref(&record.artifact.id),
    )
    .unwrap();
    let project = record.project_root.clone();
    let framework = project.join(".next");
    std::fs::create_dir(&framework).unwrap();
    std::fs::write(framework.join("generated.bin"), b"generated").unwrap();
    std::fs::write(
        project.join("package.json"),
        r#"{"dependencies":{"next":"16"}}"#,
    )
    .unwrap();
    let record = inventory.records.values_mut().next().unwrap();
    record.artifact.kind = DeveloperArtifactKind::NextOutput;
    record.artifact.status = DeveloperArtifactStatus::Complete; // deliberately forged
    record.path = framework.clone();
    record.identity = identity_from_path(&framework).unwrap();
    record.artifact_relative = PathBuf::from(".next");
    let selected_id = record.artifact.id.clone();
    let forged = RemovalPlanner::from_developer_artifacts(&environment, &inventory, &[selected_id]);
    assert!(forged.unwrap().targets.is_empty());
    let target = &mut plan.targets[0];
    target.path = framework.clone();
    target.identity = identity_from_path(&framework).unwrap();
    if let RemovalScope::DeveloperArtifact {
        kind,
        artifact_relative,
        ..
    } = &mut target.scope
    {
        *kind = DeveloperArtifactKind::NextOutput;
        *artifact_relative = PathBuf::from(".next");
    }
    let backend = Arc::new(neati_platform::MockRemovalBackend::new());
    let result = idle_executor(backend.clone()).execute(&environment, plan);
    assert_eq!(result.removed_count, 0);
    assert!(backend.removed().is_empty());
    assert_eq!(
        std::fs::read(framework.join("generated.bin")).unwrap(),
        b"generated"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn verified_framework_subtree_binds_fingerprint_and_preserves_deployment_parent() {
    let (temp, environment, mut inventory) = ownership_fixture();
    let environment = environment
        .with_platform(crate::models::PlatformKind::Macos)
        .with_current_user_id(unsafe { libc::geteuid() });
    let record = inventory.records.values_mut().next().unwrap();
    let project = record.project_root.clone();
    let parent = project.join(".next");
    let cache = parent.join("cache/webpack");
    let writer = cache.join("client-development");
    std::fs::create_dir_all(&writer).unwrap();
    std::fs::write(
        parent.join("deployment-offline.html"),
        b"preserved deployment output",
    )
    .unwrap();
    let mut pack = 0x0163_7077u32.to_le_bytes().to_vec();
    pack.extend(1u32.to_le_bytes());
    pack.extend(4i32.to_le_bytes());
    pack.extend([1, 2, 3, 4]);
    std::fs::write(writer.join("index.pack"), &pack).unwrap();
    let manifest = project.join("package.json");
    std::fs::write(&manifest, r#"{"dependencies":{"next":"16"}}"#).unwrap();
    record.path = cache.clone();
    record.identity = identity_from_path(&cache).unwrap();
    record.artifact_relative = PathBuf::from(".next/cache/webpack");
    record.marker_identities = vec![(manifest.clone(), identity_from_path(&manifest).unwrap())];
    record.artifact.kind = DeveloperArtifactKind::NextWebpackCache;
    record.artifact.status = DeveloperArtifactStatus::Complete;
    let id = record.artifact.id.clone();
    let plan = RemovalPlanner::from_developer_artifacts(
        &environment,
        &inventory,
        std::slice::from_ref(&id),
    )
    .unwrap();
    let mut forged = plan.clone();
    if let RemovalScope::DeveloperArtifact {
        framework_fingerprint,
        ..
    } = &mut forged.targets[0].scope
    {
        *framework_fingerprint = None;
    }
    let backend = Arc::new(neati_platform::MockRemovalBackend::new());
    let refused = idle_executor(backend.clone()).execute(&environment, forged);
    assert_eq!(refused.removed_count, 0);
    assert!(backend.removed().is_empty());
    pack[15] = 9;
    std::fs::write(writer.join("index.pack"), &pack).unwrap();
    let changed = idle_executor(backend.clone()).execute(&environment, plan);
    assert_eq!(changed.removed_count, 0);
    assert!(changed.items[0].message.contains("changed"));
    assert!(backend.removed().is_empty());
    assert!(cache.exists());
    let fresh = RemovalPlanner::from_developer_artifacts(&environment, &inventory, &[id]).unwrap();
    let result = RemovalExecutor::execute_with(&environment, fresh, |approved| {
        assert_eq!(approved.path(), cache);
        std::fs::rename(approved.path(), temp.path().join("fixture-reviewed-cache"))
            .map_err(|error| RemovalError::Failed(error.to_string()))
    });
    assert_eq!(result.removed_count, 1);
    assert!(!cache.exists());
    assert_eq!(
        std::fs::read(parent.join("deployment-offline.html")).unwrap(),
        b"preserved deployment output"
    );
}
use std::sync::Arc;

/// A POSIX environment stating exactly the profile the test means.
fn posix_environment(home: &Path) -> PlatformEnvironment {
    PlatformEnvironment::simulated(PathFlavor::Posix).with_roots(Arc::new(
        SimulatedPaths::new()
            .with_flavor(PathFlavor::Posix)
            .with_home(home)
            .with_program_files("/Applications"),
    ))
}

#[test]
fn running_check_fails_closed_for_unresolvable_app_paths() {
    // The pre-deletion check must report "running" when the bundle cannot
    // be resolved instead of allowing deletion.
    assert!(is_application_running(std::path::Path::new(
        "/Applications/NeatiMissingApp_12345.app"
    )));
}

#[cfg(target_os = "macos")]
#[test]
fn personal_documents_are_not_app_data_scope() {
    let temp = tempfile::tempdir().unwrap();
    let environment = posix_environment(temp.path());

    assert!(!is_allowed_app_data_path(
        &environment,
        &temp.path().join("Documents/App Project")
    ));
    assert!(is_allowed_app_data_path(
        &environment,
        &temp.path().join("Library/Caches/com.example.app")
    ));
}

#[cfg(target_os = "macos")]
#[test]
fn app_bundle_must_be_a_direct_child_of_an_application_root() {
    let temp = tempfile::tempdir().unwrap();
    let environment = posix_environment(temp.path());
    assert!(
        application_root_for_path(&environment, Path::new("/Applications/Example.app")).is_some()
    );
    assert!(
        application_root_for_path(&environment, Path::new("/Applications/Nested/Example.app"))
            .is_none()
    );
    assert!(
        application_root_for_path(&environment, Path::new("/System/Applications/Mail.app"))
            .is_none()
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn macos_application_scopes_are_rejected_on_other_platforms() {
    let temp = tempfile::tempdir().unwrap();
    let environment = posix_environment(temp.path());
    for path in [
        "/Applications/Example.app",
        "/Applications/Nested/Example.app",
        "/System/Applications/Mail.app",
        "C:\\Program Files\\Example",
    ] {
        assert!(application_root_for_path(&environment, Path::new(path)).is_none());
        assert!(!is_allowed_app_data_path(&environment, Path::new(path)));
    }

    // A stated profile must not enable macOS scopes on another platform.
    assert!(
        application_root_for_path(&environment, &temp.path().join("Applications/Example.app"))
            .is_none()
    );
    assert!(!is_allowed_app_data_path(
        &environment,
        &temp.path().join("Library/Caches/com.example.app")
    ));
    assert!(!is_allowed_app_data_path(
        &environment,
        &temp.path().join("Documents/App Project")
    ));
}

#[test]
fn application_root_rejects_windows_paths() {
    let temp = tempfile::tempdir().unwrap();
    let environment = posix_environment(temp.path());
    assert!(application_root_for_path(&environment, Path::new("C:\\Program Files\\App")).is_none());
    assert!(application_root_for_path(
        &environment,
        Path::new("C:\\Users\\test\\AppData\\Local\\Programs\\App")
    )
    .is_none());
}

#[test]
fn windows_flavor_refuses_app_uninstall_with_a_reason() {
    let environment = PlatformEnvironment::simulated(PathFlavor::Windows).with_home(
        if PathFlavor::Windows.is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );
    let inspection = AppInspectionRecord {
        inspection: crate::models::AppUninstallInspection {
            inspection_id: "inspection".to_string(),
            app: crate::models::InstalledApp {
                id: "app".to_string(),
                name: "Example".to_string(),
                bundle_id: Some("com.example.Editor".to_string()),
                version: None,
                display_path: "C:\\Program Files\\Example.app".to_string(),
                executable_name: None,
                logical_size: 0,
                allocated_size: 0,
                modified_at: None,
                last_opened_at: None,
                install_source: crate::models::AppInstallSource::ApplicationBundle,
                is_running: false,
                is_system_protected: false,
                quality: crate::models::ObservationQuality::Fresh,
                size_quality: crate::models::ObservationQuality::Fresh,
                incomplete_reason: None,
                skipped_entries: 0,
            },
            related_items: Vec::new(),
            incomplete: false,
            warnings: Vec::new(),
        },
        app_path: PathBuf::from("C:\\Program Files\\Example.app"),
        app_identity: ReviewedFileIdentity::new(FileIdentity::new(1, 1), 0, None),
        related: HashMap::new(),
        created_at: unix_timestamp(),
    };

    let error = RemovalPlanner::from_app_inspection(&environment, &inspection, &[])
        .expect_err("Windows has no app uninstall path");
    assert!(error.contains("not supported on Windows"));
}

#[test]
fn unavailable_app_size_marks_the_trash_plan_as_a_lower_bound() {
    let temp = tempfile::tempdir().unwrap();
    let environment = posix_environment(temp.path());
    let inspection = AppInspectionRecord {
        inspection: crate::models::AppUninstallInspection {
            inspection_id: "inspection".to_string(),
            app: crate::models::InstalledApp {
                id: "app".to_string(),
                name: "Example".to_string(),
                bundle_id: Some("com.example.Editor".to_string()),
                version: None,
                display_path: "/Applications/Example.app".to_string(),
                executable_name: None,
                logical_size: 0,
                allocated_size: 0,
                modified_at: None,
                last_opened_at: None,
                install_source: crate::models::AppInstallSource::ApplicationBundle,
                is_running: false,
                is_system_protected: false,
                quality: crate::models::ObservationQuality::Partial,
                size_quality: crate::models::ObservationQuality::Unavailable,
                incomplete_reason: Some("bundle size unavailable".to_string()),
                skipped_entries: 1,
            },
            related_items: Vec::new(),
            incomplete: true,
            warnings: vec!["bundle size unavailable".to_string()],
        },
        app_path: PathBuf::from("/Applications/Example.app"),
        app_identity: ReviewedFileIdentity::new(FileIdentity::new(1, 1), 0, None),
        related: HashMap::new(),
        created_at: unix_timestamp(),
    };

    let plan = RemovalPlanner::from_app_inspection(&environment, &inspection, &[]).unwrap();
    assert!(plan.preview(300).size_is_lower_bound);
}

#[test]
fn large_file_planner_rejects_forged_item_ids() {
    let inventory = LargeFileInventory {
        scan_id: "scan-1".to_string(),
        records: HashMap::new(),
        created_at: unix_timestamp(),
        entries_scanned: 0,
        skipped_entries: 0,
        truncated: false,
    };
    let error = RemovalPlanner::from_large_files(&inventory, &["forged".to_string()])
        .expect_err("unknown frontend ids must be rejected");
    assert!(error.contains("inventory changed"));
}

#[test]
fn large_file_planner_deduplicates_frontend_ids() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("large.bin");
    std::fs::write(&path, [1, 2, 3]).unwrap();
    let item = crate::models::LargeFileItem {
        id: "item".to_string(),
        name: "large.bin".to_string(),
        display_parent: temp.path().to_string_lossy().to_string(),
        logical_size: 3,
        allocated_size: 3,
        modified_at: None,
        kind: crate::models::LargeFileKind::Other,
        extension: Some("bin".to_string()),
    };
    let record = crate::large_files::LargeFileRecord {
        item,
        path: path.clone(),
        identity: identity_from_path(&path).unwrap(),
    };
    let inventory = LargeFileInventory {
        scan_id: "scan-1".to_string(),
        records: HashMap::from([("item".to_string(), record)]),
        created_at: unix_timestamp(),
        entries_scanned: 1,
        skipped_entries: 0,
        truncated: false,
    };

    let plan =
        RemovalPlanner::from_large_files(&inventory, &["item".to_string(), "item".to_string()])
            .unwrap();
    assert_eq!(plan.targets.len(), 1);
}

#[test]
fn developer_artifact_planner_accepts_complete_and_partial_opaque_candidates() {
    let temp = tempfile::tempdir().unwrap();
    let environment = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(temp.path())
        .with_temp_dir(temp.path());
    let workspace = temp.path().join("workspace");
    let project = workspace.join("project");
    let target = project.join("target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(project.join("Cargo.toml"), "[package]\nname='demo'\n").unwrap();
    let workspace_identity = identity_from_path(&workspace).unwrap();
    let project_identity = identity_from_path(&project).unwrap();
    let target_identity = identity_from_path(&target).unwrap();
    let marker = project.join("Cargo.toml");
    let marker_identity = identity_from_path(&marker).unwrap();
    let artifact = crate::models::DeveloperArtifact {
        id: "artifact".to_string(),
        workspace_id: "workspace-id".to_string(),
        project_name: "project".to_string(),
        ecosystem: crate::models::DeveloperEcosystem::Rust,
        kind: crate::models::DeveloperArtifactKind::CargoTarget,
        path: target.to_string_lossy().into_owned(),
        logical_bytes: 1,
        allocated_bytes: 1,
        file_count: 0,
        newest_mtime: None,
        rebuild_hint: Some("cargo build".to_string()),
        evidence: vec!["Cargo.toml".to_string()],
        ownership: crate::models::ArtifactOwnershipEvidence::VerifiedGenerated,
        status: crate::models::DeveloperArtifactStatus::Complete,
        incomplete_reason: None,
        selected_by_default: false,
        reviewable: false,
        project_last_activity: None,
        clean_inclusion: crate::models::CleanInclusion::NotOffered,
        other_files: Some(Vec::new()),
    };
    let record = crate::developer_artifacts::DeveloperArtifactRecord {
        artifact,
        path: target,
        identity: target_identity,
        workspace_path: workspace,
        workspace_identity,
        project_root: project,
        project_identity,
        artifact_relative: PathBuf::from("target"),
        marker_identities: vec![(marker, marker_identity)],
        stale_units: Vec::new(),
        by_hand: Default::default(),
    };
    let inventory = DeveloperArtifactInventory {
        rules: crate::models::CleanupRules::default(),
        scan_id: "developer-scan".to_string(),
        records: HashMap::from([("artifact".to_string(), record)]),
        workspace_ids: vec!["workspace-id".to_string()],
        created_at: unix_timestamp(),
        discovered_count: 1,
        measured_count: 1,
        skipped_entries: 0,
        cancelled: false,
        truncated: false,
        uninspected: Vec::new(),
    };
    let plan = RemovalPlanner::from_developer_artifacts(
        &environment,
        &inventory,
        &["artifact".to_string(), "artifact".to_string()],
    )
    .unwrap();
    assert_eq!(plan.targets.len(), 1);
    assert!(RemovalPlanner::from_developer_artifacts(
        &environment,
        &inventory,
        &["forged".to_string()]
    )
    .is_err());

    let mut partial_inventory = inventory.clone();
    {
        let partial = partial_inventory.records.get_mut("artifact").unwrap();
        partial.artifact.status = crate::models::DeveloperArtifactStatus::MeasurementIncomplete;
        partial.artifact.incomplete_reason =
            Some("Some entries could not be measured.".to_string());
    }
    assert!(RemovalPlanner::from_developer_artifacts(
        &environment,
        &partial_inventory,
        &["artifact".to_string()]
    )
    .is_ok());

    partial_inventory
        .records
        .get_mut("artifact")
        .unwrap()
        .artifact
        .status = crate::models::DeveloperArtifactStatus::SafetyBlocked;
    assert!(RemovalPlanner::from_developer_artifacts(
        &environment,
        &partial_inventory,
        &["artifact".to_string()]
    )
    .is_err());

    partial_inventory.cancelled = true;
    assert!(RemovalPlanner::from_developer_artifacts(
        &environment,
        &partial_inventory,
        &["artifact".to_string()]
    )
    .is_err());
}

#[test]
fn developer_artifact_execution_rejects_removed_project_evidence() {
    let temp = tempfile::tempdir().unwrap();
    let environment = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        })
        .with_temp_dir(temp.path());
    let workspace = temp.path().join("workspace");
    let project = workspace.join("project");
    let target = project.join("target");
    std::fs::create_dir_all(&target).unwrap();
    let marker = project.join("Cargo.toml");
    std::fs::write(&marker, "[package]\nname='demo'\n").unwrap();
    let marker_identity = identity_from_path(&marker).unwrap();
    let record = crate::developer_artifacts::DeveloperArtifactRecord {
        artifact: crate::models::DeveloperArtifact {
            id: "artifact".to_string(),
            workspace_id: "workspace-id".to_string(),
            project_name: "project".to_string(),
            ecosystem: crate::models::DeveloperEcosystem::Rust,
            kind: crate::models::DeveloperArtifactKind::CargoTarget,
            path: target.to_string_lossy().into_owned(),
            logical_bytes: 1,
            allocated_bytes: 1,
            file_count: 0,
            newest_mtime: None,
            rebuild_hint: Some("cargo build".to_string()),
            evidence: vec!["Cargo.toml".to_string()],
            ownership: crate::models::ArtifactOwnershipEvidence::VerifiedGenerated,
            status: crate::models::DeveloperArtifactStatus::Complete,
            incomplete_reason: None,
            selected_by_default: false,
            reviewable: false,
            project_last_activity: None,
            clean_inclusion: crate::models::CleanInclusion::NotOffered,
            other_files: Some(Vec::new()),
        },
        path: target.clone(),
        identity: identity_from_path(&target).unwrap(),
        workspace_path: workspace.clone(),
        workspace_identity: identity_from_path(&workspace).unwrap(),
        project_root: project.clone(),
        project_identity: identity_from_path(&project).unwrap(),
        artifact_relative: PathBuf::from("target"),
        marker_identities: vec![(marker.clone(), marker_identity)],
        stale_units: Vec::new(),
        by_hand: Default::default(),
    };
    let inventory = DeveloperArtifactInventory {
        rules: crate::models::CleanupRules::default(),
        scan_id: "developer-scan".to_string(),
        records: HashMap::from([("artifact".to_string(), record)]),
        workspace_ids: vec!["workspace-id".to_string()],
        created_at: unix_timestamp(),
        discovered_count: 1,
        measured_count: 1,
        skipped_entries: 0,
        cancelled: false,
        truncated: false,
        uninspected: Vec::new(),
    };
    let plan = RemovalPlanner::from_developer_artifacts(
        &environment,
        &inventory,
        &["artifact".to_string()],
    )
    .unwrap();
    std::fs::remove_file(marker).unwrap();
    let mut move_attempts = 0;

    let result = RemovalExecutor::execute_with(&environment, plan, |_| {
        move_attempts += 1;
        Ok(())
    });
    assert_eq!(move_attempts, 0);
    assert_eq!(result.skipped_count, 1);
    assert!(result.items[0].message.contains("project"));
}

#[test]
fn rust_cleanup_moves_only_target_when_project_is_the_selected_workspace() {
    let temp = tempfile::tempdir().unwrap();
    let environment = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        })
        .with_temp_dir(temp.path());
    let project = temp.path().join("rust-project");
    let source = project.join("src/lib.rs");
    let target = project.join("target");
    let marker = project.join("Cargo.toml");
    let trashed = temp.path().join("trashed-target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(&source, "pub fn source_stays() {}\n").unwrap();
    std::fs::write(&marker, "[package]\nname='demo'\n").unwrap();
    std::fs::write(target.join("output.bin"), [1u8, 2, 3]).unwrap();

    let record = crate::developer_artifacts::DeveloperArtifactRecord {
        artifact: crate::models::DeveloperArtifact {
            id: "artifact".to_string(),
            workspace_id: "workspace-id".to_string(),
            project_name: "rust-project".to_string(),
            ecosystem: crate::models::DeveloperEcosystem::Rust,
            kind: crate::models::DeveloperArtifactKind::CargoTarget,
            path: target.to_string_lossy().into_owned(),
            logical_bytes: 3,
            allocated_bytes: 4096,
            file_count: 1,
            newest_mtime: None,
            rebuild_hint: Some("cargo build".to_string()),
            evidence: vec!["Cargo.toml".to_string()],
            ownership: crate::models::ArtifactOwnershipEvidence::VerifiedGenerated,
            status: crate::models::DeveloperArtifactStatus::Complete,
            incomplete_reason: None,
            selected_by_default: false,
            reviewable: false,
            project_last_activity: None,
            clean_inclusion: crate::models::CleanInclusion::NotOffered,
            other_files: Some(Vec::new()),
        },
        path: target.clone(),
        identity: identity_from_path(&target).unwrap(),
        workspace_path: project.clone(),
        workspace_identity: identity_from_path(&project).unwrap(),
        project_root: project.clone(),
        project_identity: identity_from_path(&project).unwrap(),
        artifact_relative: PathBuf::from("target"),
        marker_identities: vec![(marker.clone(), identity_from_path(&marker).unwrap())],
        stale_units: Vec::new(),
        by_hand: Default::default(),
    };
    let inventory = DeveloperArtifactInventory {
        rules: crate::models::CleanupRules::default(),
        scan_id: "developer-scan".to_string(),
        records: HashMap::from([("artifact".to_string(), record)]),
        workspace_ids: vec!["workspace-id".to_string()],
        created_at: unix_timestamp(),
        discovered_count: 1,
        measured_count: 1,
        skipped_entries: 0,
        cancelled: false,
        truncated: false,
        uninspected: Vec::new(),
    };
    let plan = RemovalPlanner::from_developer_artifacts(
        &environment,
        &inventory,
        &["artifact".to_string()],
    )
    .unwrap();

    let result = RemovalExecutor::execute_with(&environment, plan, |approved| {
        assert_eq!(approved.path(), target);
        std::fs::rename(approved.path(), &trashed)
            .map_err(|error| RemovalError::Failed(error.to_string()))
    });

    assert_eq!(result.removed_count, 1);
    assert!(!target.exists());
    assert!(trashed.join("output.bin").is_file());
    assert!(marker.is_file());
    assert!(source.is_file());
    assert!(project.is_dir());
}

#[test]
fn large_file_trash_scope_comes_from_the_stated_environment() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("profile");
    let documents = home.join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    let file = documents.join("large-video.mov");
    std::fs::write(&file, b"video").unwrap();
    let target = RemovalTarget {
        item_id: "item".to_string(),
        path: file.clone(),
        identity: identity_from_path(&file).unwrap(),
        logical_size: 5,
        allocated_size: 5,
        size_is_lower_bound: false,
        scope: RemovalScope::LargeFile {
            approved_parent: documents.clone(),
        },
    };

    // The fixture paths come from `tempfile`, so they follow the host's
    // separator rules; stating the host flavor keeps the test about the
    // scope decision rather than about path spelling.
    let stated = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(&home)
        .with_known_folder(KnownFolder::Documents, documents.clone());
    assert!(is_allowed_large_file_path(&stated, &file));
    assert!(!is_allowed_large_file_path(
        &stated,
        &documents.join("project/.git/objects/pack.bin")
    ));
    assert!(validate_target(&stated, &target).is_ok());

    // The literal profile spelling is not an approved scope once the
    // platform states the real folder, and then nothing may be deleted.
    let unstated = PlatformEnvironment::simulated(PathFlavor::current()).with_home(&home);
    assert!(!is_allowed_large_file_path(&unstated, &file));
    let error = validate_target(&unstated, &target).unwrap_err();
    assert!(error.contains("Large Files scope"), "{error}");
}

#[cfg(unix)]
#[test]
fn reviewed_targets_reject_symlinked_parent_components() {
    let temp = tempfile::tempdir().unwrap();
    let trusted_root = temp.path().join("trusted");
    let outside = temp.path().join("outside");
    std::fs::create_dir_all(&trusted_root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, trusted_root.join("redirect")).unwrap();
    let target = trusted_root.join("redirect/file.bin");

    let environment = PlatformEnvironment::native();
    let error = validate_no_symlink_components(&target, &trusted_root, &environment).unwrap_err();
    assert!(error.contains("symbolic link"));
}

#[test]
fn app_related_items_are_skipped_when_the_app_bundle_cannot_move() {
    let missing = PathBuf::from("/Applications/Missing Example.app");
    let identity = ReviewedFileIdentity::new(FileIdentity::new(1, 1), 0, None);
    let plan = RemovalPlan {
        id: Uuid::new_v4(),
        created_at: unix_timestamp(),
        inventory_id: "inspection".to_string(),
        targets: vec![
            RemovalTarget {
                item_id: "app".to_string(),
                path: missing,
                identity: identity.clone(),
                logical_size: 0,
                allocated_size: 0,
                size_is_lower_bound: false,
                scope: RemovalScope::AppBundle,
            },
            RemovalTarget {
                item_id: "related".to_string(),
                path: PathBuf::from("/unused"),
                identity,
                logical_size: 0,
                allocated_size: 0,
                size_is_lower_bound: false,
                scope: RemovalScope::AppRelated,
            },
        ],
        chosen_by: None,
        left_out: Vec::new(),
    };
    let environment = PlatformEnvironment::simulated(PathFlavor::Posix).with_home(
        if PathFlavor::Posix.is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        },
    );
    let mut move_attempts = 0;
    let result = RemovalExecutor::execute_with(&environment, plan, |_| {
        move_attempts += 1;
        Ok(())
    });

    assert_eq!(move_attempts, 0);
    assert_eq!(result.skipped_count, 2);
    assert!(result.items[1]
        .message
        .contains("app bundle was not permanently removed"));
}

/// Gone, partly gone, left alone and not removed are four different answers,
/// and each target gets exactly one of them.
#[test]
fn a_run_counts_every_target_once_under_what_became_of_it() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("profile");
    let documents = home.join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    let environment = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(&home)
        .with_known_folder(KnownFolder::Documents, documents.clone());
    let target = |name: &str| {
        let path = documents.join(name);
        std::fs::write(&path, b"video data").unwrap();
        RemovalTarget {
            item_id: name.to_string(),
            identity: identity_from_path(&path).unwrap(),
            path,
            logical_size: 10,
            allocated_size: 4096,
            size_is_lower_bound: false,
            scope: RemovalScope::LargeFile {
                approved_parent: documents.clone(),
            },
        }
    };
    let plan = RemovalPlan {
        id: Uuid::new_v4(),
        created_at: unix_timestamp(),
        inventory_id: "test".to_string(),
        targets: ["gone", "kept", "stuck", "half"].map(target).into(),
        chosen_by: None,
        left_out: Vec::new(),
    };
    let result = RemovalExecutor::execute_with(&environment, plan, |approved| {
        match approved.target().item_id.as_str() {
            "kept" => Err(RemovalError::Kept("It is open now.".into())),
            "stuck" => Err(RemovalError::Failed("It is locked.".into())),
            "half" => Err(RemovalError::Stopped("It stopped midway.".into())),
            _ => Ok(()),
        }
    });

    let ended: Vec<(&str, CleanStatus)> = result
        .items
        .iter()
        .map(|item| (item.item_id.as_str(), item.status))
        .collect();
    assert_eq!(
        ended,
        [
            ("gone", CleanStatus::Success),
            ("kept", CleanStatus::Skipped),
            ("stuck", CleanStatus::Failed),
            ("half", CleanStatus::Partial),
        ]
    );
    assert_eq!(
        (
            result.removed_count,
            result.partial_count,
            result.skipped_count,
            result.failed_count,
        ),
        (1, 1, 1, 1)
    );
    // What the half one gave back is unknown: the sum is "at least this".
    assert_eq!(result.removed_allocated_size, 4096);
    assert!(result.size_is_lower_bound);
}

#[test]
fn a_reviewed_target_that_changed_after_review_is_refused_before_the_move() {
    let dir = tempfile::tempdir().unwrap();
    let documents = dir.path().join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    let reviewed = documents.join("archive.zip");
    std::fs::write(&reviewed, vec![1u8; 32]).unwrap();

    let environment = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(dir.path())
        .with_known_folder(KnownFolder::Documents, &documents);

    // The reviewed identity is a fresh capture taken at review time, then
    // the item is replaced underneath it the way another process would.
    let captured = identity_from_path(&reviewed).unwrap();
    std::fs::write(&reviewed, vec![2u8; 64]).unwrap();

    let item = RemovalTarget {
        item_id: "file".to_string(),
        path: reviewed.clone(),
        identity: captured,
        logical_size: 32,
        allocated_size: 32,
        size_is_lower_bound: false,
        scope: RemovalScope::LargeFile {
            approved_parent: documents.clone(),
        },
    };

    let mut move_attempts = 0;
    let result = RemovalExecutor::execute_with(
        &environment,
        RemovalPlan {
            id: Uuid::new_v4(),
            created_at: unix_timestamp(),
            inventory_id: "inventory".to_string(),
            targets: vec![item],
            chosen_by: None,
            left_out: Vec::new(),
        },
        |_| {
            move_attempts += 1;
            Ok(())
        },
    );

    assert_eq!(
        move_attempts, 0,
        "a target whose identity changed must not reach the Trash adapter"
    );
    assert_eq!(result.skipped_count, 1);
    assert_eq!(result.removed_count, 0);
    assert!(
        result.items[0].message.contains("change since the scan"),
        "unexpected message: {}",
        result.items[0].message
    );
}

#[test]
fn zero_identity_fails_verification() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("workspace");
    let project = workspace.join("project");
    let target = project.join("target");
    std::fs::create_dir_all(&target).unwrap();
    let marker = project.join("Cargo.toml");
    std::fs::write(&marker, "[package]\nname='demo'\n").unwrap();

    let workspace_identity = identity_from_path(&workspace).unwrap();
    let project_identity = identity_from_path(&project).unwrap();
    let marker_identity = identity_from_path(&marker).unwrap();

    let target_item = RemovalTarget {
        item_id: "artifact".to_string(),
        path: target,
        identity: ReviewedFileIdentity::new(FileIdentity::new(0, 0), 7, None),
        logical_size: 7,
        allocated_size: 7,
        size_is_lower_bound: false,
        scope: RemovalScope::DeveloperArtifact {
            workspace_root: workspace,
            workspace_identity: Box::new(workspace_identity),
            project_root: project,
            project_identity: Box::new(project_identity),
            artifact_relative: PathBuf::from("target"),
            marker_identities: vec![(marker, marker_identity)],
            kind: DeveloperArtifactKind::CargoTarget,
            framework_fingerprint: None,
            framework_snapshot: None,
            stale_units: Vec::new(),
            by_hand: Default::default(),
        },
    };
    let environment = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(if PathFlavor::current().is_windows() {
            r"Z:\NeatiFixtureHome"
        } else {
            "/neati-fixture-home"
        })
        .with_temp_dir(dir.path());
    let err = validate_target(&environment, &target_item).unwrap_err();
    assert!(
        err.contains("zero identity"),
        "Expected zero identity rejection, got: {}",
        err
    );
}

#[test]
fn the_shared_plan_store_expires_reviewed_removal_plans_at_the_boundary() {
    use crate::services::{PlanLifecycle, PlanStore};

    let store: PlanStore<RemovalPlan> = PlanStore::new(PlanLifecycle::trash());
    let ttl = store.ttl_seconds();
    let now = unix_timestamp();
    let fresh = RemovalPlan {
        id: Uuid::new_v4(),
        created_at: now - (ttl - 1),
        inventory_id: "test".to_string(),
        targets: vec![],
        chosen_by: None,
        left_out: Vec::new(),
    };
    let stale = RemovalPlan {
        id: Uuid::new_v4(),
        created_at: now - ttl,
        inventory_id: "test".to_string(),
        targets: vec![],
        chosen_by: None,
        left_out: Vec::new(),
    };

    let fresh_id = fresh.id;
    let stale_id = stale.id;
    // The window the interface advertises is the window that is enforced,
    // so a review cannot expire earlier or later than the user was told.
    let preview = RemovalPlan {
        id: Uuid::new_v4(),
        created_at: now,
        inventory_id: "test".to_string(),
        targets: vec![],
        chosen_by: None,
        left_out: Vec::new(),
    }
    .preview(ttl);
    assert_eq!(preview.expires_at, now + ttl);

    store.insert(fresh, now).unwrap();
    store.insert(stale, now).unwrap();

    assert!(store.take_valid(fresh_id, now).is_ok());
    let refused = store
        .take_valid(stale_id, now)
        .expect_err("a plan at its TTL boundary is expired");
    assert!(
        refused.to_string().contains("Trash plan expired"),
        "unexpected message: {refused}"
    );
}

#[test]
fn the_shared_plan_store_caps_reviewed_removal_plans_and_evicts_the_oldest() {
    use crate::services::{PlanLifecycle, PlanStore};

    let store: PlanStore<RemovalPlan> = PlanStore::new(PlanLifecycle::trash());
    let now = unix_timestamp();
    let mut ids = Vec::new();
    for i in 0..65 {
        let plan = RemovalPlan {
            id: Uuid::new_v4(),
            created_at: now + i,
            inventory_id: format!("inv-{i}"),
            targets: vec![],
            chosen_by: None,
            left_out: Vec::new(),
        };
        ids.push(plan.id);
        store.insert(plan, now + i).unwrap();
    }

    // Nothing was consumed, and the store evicted exactly the oldest plan:
    // the newest 64 are still takeable and the first is gone.
    assert!(
        store.take_valid(ids[0], now + 65).is_err(),
        "the oldest plan is the one evicted at capacity"
    );
    assert!(store.take_valid(ids[64], now + 65).is_ok());
    assert!(store.take_valid(ids[1], now + 65).is_ok());
}

#[test]
fn trash_plan_preview_and_result_reflect_size_is_lower_bound() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("profile");
    let documents = home.join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    let file1 = documents.join("video1.mov");
    let file2 = documents.join("video2.mov");
    std::fs::write(&file1, b"vid1").unwrap();
    std::fs::write(&file2, b"vid2").unwrap();

    let environment = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(&home)
        .with_known_folder(KnownFolder::Documents, documents.clone());

    let plan = RemovalPlan {
        id: Uuid::new_v4(),
        created_at: unix_timestamp(),
        inventory_id: "test".to_string(),
        targets: vec![
            RemovalTarget {
                item_id: "target1".to_string(),
                path: file1.clone(),
                identity: identity_from_path(&file1).unwrap(),
                logical_size: 4,
                allocated_size: 4,
                size_is_lower_bound: false,
                scope: RemovalScope::LargeFile {
                    approved_parent: documents.clone(),
                },
            },
            RemovalTarget {
                item_id: "target2".to_string(),
                path: file2.clone(),
                identity: identity_from_path(&file2).unwrap(),
                logical_size: 4,
                allocated_size: 4,
                size_is_lower_bound: true,
                scope: RemovalScope::LargeFile {
                    approved_parent: documents.clone(),
                },
            },
        ],
        chosen_by: None,
        left_out: Vec::new(),
    };

    let preview = plan.preview(300);
    assert!(preview.size_is_lower_bound);

    // If only target1 moves:
    let single_target_plan = RemovalPlan {
        id: Uuid::new_v4(),
        created_at: unix_timestamp(),
        inventory_id: "test".to_string(),
        targets: vec![plan.targets[0].clone()],
        chosen_by: None,
        left_out: Vec::new(),
    };
    let res1 = RemovalExecutor::execute_with(&environment, single_target_plan, |_| Ok(()));
    assert!(!res1.size_is_lower_bound);
    assert_eq!(res1.removed_count, 1);

    // If target2 moves:
    let lower_target_plan = RemovalPlan {
        id: Uuid::new_v4(),
        created_at: unix_timestamp(),
        inventory_id: "test".to_string(),
        targets: vec![plan.targets[1].clone()],
        chosen_by: None,
        left_out: Vec::new(),
    };
    let res2 = RemovalExecutor::execute_with(&environment, lower_target_plan, |_| Ok(()));
    assert!(res2.size_is_lower_bound);
    assert_eq!(res2.removed_count, 1);
}

#[test]
fn removal_executor_can_use_mock_removal_backend() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("profile");
    let documents = home.join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    let file = documents.join("video.mov");
    std::fs::write(&file, b"video data").unwrap();

    let environment = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(&home)
        .with_known_folder(KnownFolder::Documents, documents.clone());

    let plan = RemovalPlan {
        id: Uuid::new_v4(),
        created_at: unix_timestamp(),
        inventory_id: "test".to_string(),
        targets: vec![RemovalTarget {
            item_id: "target1".to_string(),
            path: file.clone(),
            identity: identity_from_path(&file).unwrap(),
            logical_size: 10,
            allocated_size: 10,
            size_is_lower_bound: false,
            scope: RemovalScope::LargeFile {
                approved_parent: documents,
            },
        }],
        chosen_by: None,
        left_out: Vec::new(),
    };

    let mock_backend = Arc::new(neati_platform::MockRemovalBackend::new());
    let executor = idle_executor(mock_backend.clone());
    let result = executor.execute(&environment, plan);
    assert_eq!(result.removed_count, 1);
    assert_eq!(result.failed_count, 0);
    assert_eq!(mock_backend.removed(), vec![file]);
}
#[test]
fn native_reviewed_file_removal_deletes_only_the_selected_file() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap().join("profile");
    let documents = home.join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    let file = documents.join("video.mov");
    let sibling = documents.join("source.txt");
    std::fs::write(&file, b"video data").unwrap();
    std::fs::write(&sibling, b"source remains").unwrap();
    let environment = PlatformEnvironment::simulated(PathFlavor::current())
        .with_home(&home)
        .with_known_folder(KnownFolder::Documents, documents.clone());
    let plan = RemovalPlan {
        id: Uuid::new_v4(),
        created_at: unix_timestamp(),
        inventory_id: "fixture".into(),
        targets: vec![RemovalTarget {
            item_id: "selected".into(),
            path: file.clone(),
            identity: identity_from_path(&file).unwrap(),
            logical_size: 10,
            allocated_size: 10,
            size_is_lower_bound: false,
            scope: RemovalScope::LargeFile {
                approved_parent: documents,
            },
        }],
        chosen_by: None,
        left_out: Vec::new(),
    };
    let result =
        idle_executor(Arc::new(neati_platform::NativeRemovalBackend)).execute(&environment, plan);
    assert_eq!(result.removed_count, 1);
    assert_eq!(result.failed_count, 0);
    assert!(!file.exists());
    assert_eq!(std::fs::read(sibling).unwrap(), b"source remains");
    assert_eq!(
        std::fs::read_dir(home.join("Documents")).unwrap().count(),
        1
    );
}

/// Package managers link `.bin` and workspace packages into `node_modules`.
/// Those links go with the folder; what they point to stays (#596).
#[cfg(unix)]
#[test]
fn a_dependency_store_with_links_is_removed_without_touching_their_targets() {
    use std::os::unix::fs::symlink;
    let (temp, environment, inventory) = artifact_fixture(|project| {
        let modules = project.join("node_modules");
        std::fs::create_dir_all(modules.join("pkg")).unwrap();
        std::fs::create_dir_all(modules.join(".bin")).unwrap();
        std::fs::create_dir_all(project.join("packages/shared")).unwrap();
        std::fs::write(project.join("packages/shared/index.ts"), b"authored").unwrap();
        std::fs::write(project.join("package.json"), "{}").unwrap();
        std::fs::write(project.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
        std::fs::write(modules.join("pkg/index.js"), b"generated").unwrap();
        symlink("../pkg/index.js", modules.join(".bin/pkg")).unwrap();
        symlink("../packages/shared", modules.join("shared")).unwrap();
    });
    let record = inventory.records.values().next().unwrap();
    assert_eq!(record.artifact.file_count, 3);
    let plan = RemovalPlanner::from_developer_artifacts(
        &environment,
        &inventory,
        std::slice::from_ref(&record.artifact.id),
    )
    .unwrap();
    assert!(!plan.targets[0].size_is_lower_bound);

    let result =
        idle_executor(Arc::new(neati_platform::NativeRemovalBackend)).execute(&environment, plan);

    assert_eq!(result.removed_count, 1, "{:?}", result.items);
    assert!(!record.path.exists());
    assert_eq!(
        std::fs::read(record.project_root.join("packages/shared/index.ts")).unwrap(),
        b"authored"
    );
    assert!(temp.path().join("outside-sentinel").is_file());
}
