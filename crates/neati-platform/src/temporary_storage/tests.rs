use super::usage::*;
use super::*;

#[test]
fn usage_states_preserve_positive_partial_and_negative_observations() {
    assert_eq!(
        classify_usage(Some(1), b"", b"").state,
        TemporaryUsageState::NoUseDetected
    );
    assert_eq!(
        classify_usage(Some(0), b"p42\ncnode\nfcwd\nn/fixture\n", b"").state,
        TemporaryUsageState::InUse
    );
    assert_eq!(
        classify_usage(
            Some(0),
            b"p42\ncnode\nf3\nn/fixture/.cargo-lock\n",
            b"partial"
        )
        .state,
        TemporaryUsageState::InUse
    );
    assert_eq!(
        classify_usage(Some(1), b"", b"permission denied").state,
        TemporaryUsageState::UnableToDetermine
    );
    assert!(classify_usage(Some(1), b"", b"")
        .limitation
        .contains("not proof"));
}

/// A person may accept that nobody knows, never that a program uses it.
#[cfg(unix)]
#[test]
fn a_cut_answer_proves_use_and_never_that_there_is_none() {
    use std::os::unix::process::ExitStatusExt;
    let cut = |stdout: &[u8], stderr: &[u8]| {
        let part = std::process::Output {
            status: std::process::ExitStatus::from_raw(0),
            stdout: stdout.to_vec(),
            stderr: stderr.to_vec(),
        };
        usage_from(
            Err(crate::SubprocessError::Incomplete(
                "lsof".into(),
                Box::new(part),
            )),
            &[6],
        )
    };
    // It breaks off in the middle of the second name.
    let named = cut(b"p42\ncnode\nf3\nn/fixture/a\nf4\nn/fixt", b"");
    assert_eq!(named.state, TemporaryUsageState::InUse);
    assert!(named.evidence[0].contains("node"), "{named:?}");
    assert_eq!(
        cut(b"", b"lsof: WARNING").state,
        TemporaryUsageState::UnableToDetermine
    );
    // Only the handle neati looks through itself was read.
    let own = format!("p{}\ncneati\nf6r\nn/fixture\n", std::process::id());
    assert_eq!(
        cut(own.as_bytes(), b"").state,
        TemporaryUsageState::UnableToDetermine
    );
    assert_eq!(
        usage_from(
            Err(crate::SubprocessError::Timeout(
                "lsof".into(),
                std::time::Duration::from_secs(3)
            )),
            &[]
        )
        .state,
        TemporaryUsageState::UnableToDetermine
    );
}

#[test]
fn unsupported_platform_reports_unknown_use_without_inspecting_real_roots() {
    let env = PlatformEnvironment::simulated(crate::PathFlavor::Windows)
        .with_platform(PlatformKind::Windows);
    let observation = observe_temporary_use(&env, Path::new("C:\\fixture\\unit"));
    assert_eq!(observation.state, TemporaryUsageState::UnableToDetermine);
    assert!(observation.evidence[0].contains("no implemented"));
}

#[test]
fn final_probe_excludes_only_its_exact_owned_inspection_fds() {
    let own = b"p42\ncNeati\nf6\nn/fixture/project\n";
    for code in [0, 1] {
        assert_eq!(
            classify_usage_with_inspection_handles(Some(code), own, b"", Some(42), &[6]).state,
            TemporaryUsageState::NoUseDetected
        );
    }
    assert_eq!(
        classify_usage_with_inspection_handles(Some(0), own, b"permission denied", Some(42), &[6])
            .state,
        TemporaryUsageState::UnableToDetermine
    );
    assert_eq!(
        classify_usage_with_inspection_handles(
            Some(0),
            b"p42\ncNeati\nfcwd\nn/fixture/project\n",
            b"",
            Some(42),
            &[6]
        )
        .state,
        TemporaryUsageState::InUse
    );
    assert_eq!(
        classify_usage_with_inspection_handles(Some(0), own, b"", Some(42), &[7]).state,
        TemporaryUsageState::InUse
    );
    assert_eq!(
        classify_usage_with_inspection_handles(
            Some(0),
            b"p43\ncowner\nf6\nn/fixture/project\n",
            b"",
            Some(42),
            &[6]
        )
        .state,
        TemporaryUsageState::InUse
    );
    for malformed in [
        b"p42\ncNeati\nf6\nn/fixture/project\nunknown-field\n".as_slice(),
        b"p42\ncNeati\nf6\nn/fixture/project\nf7\n".as_slice(),
        b"p42\ncNeati\nf6\nn/fixture/project\np43\ncowner\n".as_slice(),
        b"p42\nf6\nn/fixture/project\n".as_slice(),
        b"p42\ncNeati\nf6\nn/fixture/\xff\n".as_slice(),
        b"p42\ncNeati\nf6\nn/fixture/project".as_slice(),
    ] {
        assert_eq!(
            classify_usage_with_inspection_handles(Some(1), malformed, b"", Some(42), &[6]).state,
            TemporaryUsageState::UnableToDetermine,
            "an incomplete field stream cannot establish idle"
        );
    }
    assert_eq!(
        classify_usage_with_inspection_handles(
            Some(1),
            b"p42\ncNeati\nf6invalid\nn/fixture/project\n",
            b"",
            Some(42),
            &[6]
        )
        .state,
        TemporaryUsageState::InUse
    );
    assert_eq!(
        classify_usage_with_inspection_handles(
            Some(1),
            b"p42\ncNeati\nf6r\nn/fixture/project\nf7\nn/fixture/project/.next\n",
            b"",
            Some(42),
            &[6, 7]
        )
        .state,
        TemporaryUsageState::NoUseDetected
    );
}

#[cfg(unix)]
fn fixture_environment(root: &Path) -> PlatformEnvironment {
    PlatformEnvironment::simulated(crate::PathFlavor::Posix)
        .with_platform(PlatformKind::Macos)
        .with_temp_dir(root)
        .with_current_user_id(unsafe { libc::geteuid() })
}

#[cfg(unix)]
#[test]
fn temporary_boundaries_refuse_roots_links_foreign_ownership_and_cancelled_estimates() {
    use std::os::unix::fs::symlink;
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let unit = root.join("unclassified");
    std::fs::create_dir(&unit).unwrap();
    std::fs::write(unit.join("payload"), b"fixture").unwrap();
    let env = fixture_environment(&root);
    let cancel = AtomicBool::new(false);
    assert!(snapshot_temporary_unit(&env, &root, &root, &cancel)
        .blocked_reason
        .is_some());
    let clean = snapshot_temporary_unit(&env, &root, &unit, &cancel);
    assert!(clean.blocked_reason.is_none());
    assert_eq!(clean.logical_bytes, Some(7));
    let foreign = env
        .clone()
        .with_current_user_id(unsafe { libc::geteuid() }.wrapping_add(1));
    let blocked = snapshot_temporary_unit(&foreign, &root, &unit, &cancel);
    assert!(blocked.blocked_reason.unwrap().contains("another user"));
    assert_eq!(blocked.allocated_bytes, None);
    let cancelled = snapshot_temporary_unit(&env, &root, &unit, &AtomicBool::new(true));
    assert!(cancelled.partial);
    assert_eq!(cancelled.allocated_bytes, None);
    symlink(fixture.path().join("outside"), unit.join("link")).unwrap();
    assert!(recheck_temporary_unit(&env, &clean, &cancel).is_err());
    // The unit itself may never be a link.
    symlink(&unit, root.join("alias")).unwrap();
    assert!(
        snapshot_temporary_unit(&env, &root, &root.join("alias"), &cancel)
            .blocked_reason
            .is_some()
    );
}

/// #599: scratch folders hold links into the person's projects. They are
/// recorded as themselves, and changing one revokes the review.
#[cfg(unix)]
#[test]
fn a_nested_link_is_recorded_without_following_it() {
    use std::os::unix::fs::symlink;
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("source"), vec![7; 64 * 1024]).unwrap();
    let unit = root.join("scratch");
    std::fs::create_dir(&unit).unwrap();
    std::fs::write(unit.join("payload"), b"fixture").unwrap();
    symlink(outside.path(), unit.join("project")).unwrap();
    let env = fixture_environment(&root);
    let cancel = AtomicBool::new(false);
    let reviewed = snapshot_temporary_unit(&env, &root, &unit, &cancel);
    assert_eq!(reviewed.blocked_reason, None);
    assert!(!reviewed.partial);
    let link_bytes = outside.path().as_os_str().len() as u64;
    assert_eq!(reviewed.logical_bytes, Some(7 + link_bytes));
    assert!(recheck_temporary_unit(&env, &reviewed, &cancel).is_ok());

    std::fs::write(outside.path().join("later"), b"not part of the unit").unwrap();
    assert!(recheck_temporary_unit(&env, &reviewed, &cancel).is_ok());
    std::fs::remove_file(unit.join("project")).unwrap();
    symlink("elsewhere", unit.join("project")).unwrap();
    assert!(recheck_temporary_unit(&env, &reviewed, &cancel).is_err());
}

#[cfg(unix)]
#[test]
fn a_socket_refuses_the_unit_but_not_its_measurement() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let unit = root.join("u");
    std::fs::create_dir(&unit).unwrap();
    let _listener = std::os::unix::net::UnixListener::bind(unit.join("a")).unwrap();
    std::fs::write(unit.join("payload"), vec![1; 8192]).unwrap();
    let env = fixture_environment(&root);
    let snapshot = snapshot_temporary_unit(&env, &root, &unit, &AtomicBool::new(false));
    assert!(!snapshot.partial);
    assert_eq!(snapshot.logical_bytes, Some(8192));
    assert!(snapshot.blocked_reason.unwrap().contains("socket"));
}

#[cfg(target_os = "macos")]
#[test]
fn removing_a_unit_with_links_leaves_what_they_point_to() {
    use std::os::unix::fs::symlink;
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("source"), b"keep").unwrap();
    let unit = root.join("scratch");
    std::fs::create_dir(&unit).unwrap();
    symlink(outside.path(), unit.join("project")).unwrap();
    symlink(outside.path().join("source"), unit.join("file")).unwrap();
    symlink("missing", unit.join("dangling")).unwrap();
    let env = fixture_environment(&root);
    let reviewed = snapshot_temporary_unit(&env, &root, &unit, &AtomicBool::new(false));
    unix::remove_permanently_with_probe(
        &env,
        &reviewed,
        false,
        None,
        &crate::NativeRemovalBackend,
        &|_, _, _| classify_usage(Some(1), b"", b""),
    )
    .unwrap();
    assert!(!unit.exists());
    assert_eq!(
        std::fs::read(outside.path().join("source")).unwrap(),
        b"keep"
    );
}

#[cfg(unix)]
#[test]
fn an_agent_scratch_folder_is_listed_one_session_at_a_time() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let env = fixture_environment(&root);
    let agent = root.join(format!("claude-{}", env.current_user_id().unwrap()));
    let session = "-Users-me-app/01e1d353-e9f0-4515-98d2-088f0a89f48b";
    for folder in [
        session,
        "-Users-me-app/notes",
        "s/969596447846",
        "bundled/2.1",
    ] {
        std::fs::create_dir_all(agent.join(folder)).unwrap();
    }
    std::fs::write(agent.join("state.json"), b"{}").unwrap();
    std::fs::create_dir(root.join("build")).unwrap();
    std::fs::create_dir(root.join("claude-1")).unwrap();
    symlink("build", root.join("link")).unwrap();
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o700)).unwrap();

    let listed = |found: &TemporaryCandidates| {
        let mut units = found
            .units
            .iter()
            .map(|unit| {
                assert_eq!(unit.root, root);
                let path = unit.path.strip_prefix(&root).unwrap();
                (path.to_string_lossy().into_owned(), unit.kind)
            })
            .collect::<Vec<_>>();
        units.sort_by(|a, b| a.0.cmp(&b.0));
        units
    };
    let name = agent.file_name().unwrap().to_string_lossy().into_owned();
    let found = enumerate_temporary_units(&env);
    assert!(!found.partial, "{:?}", found.notes);
    assert_eq!(found.without_bytes, 1);
    use TemporaryCandidateKind::*;
    let mut expected = vec![
        (format!("{name}/{session}"), AgentSession),
        (format!("{name}/-Users-me-app/notes"), AgentShared),
        (format!("{name}/s/969596447846"), AgentSession),
        (format!("{name}/bundled"), AgentShared),
        (format!("{name}/state.json"), AgentShared),
        ("build".into(), Direct),
        ("claude-1".into(), Direct),
    ];
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(listed(&found), expected);

    // A folder another user could write to is never opened as sessions.
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o777)).unwrap();
    let units = listed(&enumerate_temporary_units(&env));
    assert!(units.contains(&(name, Direct)));
    assert!(units.iter().all(|(_, kind)| *kind == Direct));
}

#[cfg(unix)]
#[test]
fn hard_links_are_measured_once_with_explicit_physical_uncertainty() {
    use std::os::unix::fs::MetadataExt;
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let unit = root.join("unit");
    std::fs::create_dir(&unit).unwrap();
    std::fs::write(unit.join("one"), vec![1; 8192]).unwrap();
    std::fs::hard_link(unit.join("one"), unit.join("two")).unwrap();
    let snapshot = snapshot_temporary_unit(
        &fixture_environment(&root),
        &root,
        &unit,
        &AtomicBool::new(false),
    );
    assert!(snapshot.physical_overlap);
    assert!(snapshot.blocked_reason.is_none());
    assert_eq!(snapshot.logical_bytes, Some(16384));
    assert_eq!(
        snapshot.allocated_bytes,
        Some(std::fs::metadata(unit.join("one")).unwrap().blocks() * 512)
    );
}

#[cfg(unix)]
#[test]
fn positive_framework_contracts_preserve_unknown_executable_and_proxy_layouts() {
    use neati_core::domain::storage::FrameworkGeneratedKind;
    use std::os::unix::fs::PermissionsExt;
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let env = fixture_environment(&root);
    let cancel = AtomicBool::new(false);
    let webpack = root.join(".next/cache/webpack");
    let cache = webpack.join("client-development");
    std::fs::create_dir_all(&cache).unwrap();
    let mut pack = 0x0163_7077u32.to_le_bytes().to_vec();
    pack.extend(1u32.to_le_bytes());
    pack.extend(4i32.to_le_bytes());
    pack.extend([1, 2, 3, 4]);
    std::fs::write(cache.join("index.pack"), &pack).unwrap();
    let first = verify_framework_generated_tree(
        &env,
        &webpack,
        FrameworkGeneratedKind::NextWebpackCache,
        &cancel,
    )
    .unwrap();
    let second = verify_framework_generated_tree(
        &env,
        &webpack,
        FrameworkGeneratedKind::NextWebpackCache,
        &cancel,
    )
    .unwrap();
    assert_eq!(first, second); // Repeated traversal must reset descriptor cursors.
    std::fs::write(cache.join("unknown.pack.gz"), [1]).unwrap();
    assert!(verify_framework_generated_tree(
        &env,
        &webpack,
        FrameworkGeneratedKind::NextWebpackCache,
        &cancel
    )
    .is_err());
    std::fs::remove_file(cache.join("unknown.pack.gz")).unwrap();
    std::fs::set_permissions(
        cache.join("index.pack"),
        std::fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    assert!(verify_framework_generated_tree(
        &env,
        &webpack,
        FrameworkGeneratedKind::NextWebpackCache,
        &cancel
    )
    .is_err());
    let types = root.join(".svelte-kit/types");
    let route = types.join("src/routes");
    std::fs::create_dir_all(&route).unwrap();
    std::fs::write(
        route.join("$types.d.ts"),
        "import type * as Kit from '@sveltejs/kit';\ntype RouteParams = {};\n",
    )
    .unwrap();
    std::fs::write(
        types.join("route_meta_data.json"),
        r#"{"/":["src/routes/+page.svelte"]}"#,
    )
    .unwrap();
    assert!(verify_framework_generated_tree(
        &env,
        &types,
        FrameworkGeneratedKind::SvelteKitTypes,
        &cancel
    )
    .is_ok());
    std::fs::write(route.join("proxy+page.js"), b"unknown proxy format").unwrap();
    assert!(verify_framework_generated_tree(
        &env,
        &types,
        FrameworkGeneratedKind::SvelteKitTypes,
        &cancel
    )
    .is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn framework_final_project_use_and_metadata_changes_restore_the_whole_accepted_unit() {
    use neati_core::domain::storage::FrameworkGeneratedKind;
    for scenario in ["active", "unknown", "marker"] {
        let fixture = tempfile::tempdir().unwrap();
        let base = fixture.path().canonicalize().unwrap();
        let project = base.join("project");
        let target = project.join(".next");
        let cache = target.join("cache/webpack/client-development");
        std::fs::create_dir_all(&cache).unwrap();
        let mut pack = 0x0163_7077u32.to_le_bytes().to_vec();
        pack.extend(1u32.to_le_bytes());
        pack.extend(4i32.to_le_bytes());
        pack.extend([1, 2, 3, 4]);
        std::fs::write(cache.join("index.pack"), &pack).unwrap();
        std::fs::write(
            project.join("package.json"),
            r#"{"dependencies":{"next":"15.5.14"}}"#,
        )
        .unwrap();
        let env = fixture_environment(&base);
        let reviewed = snapshot_framework_unit(
            &env,
            &project,
            &target,
            FrameworkGeneratedKind::NextOutput,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(reviewed.blocked_reason.is_none());
        let expected =
            crate::framework_metadata::observe(&project, FrameworkGeneratedKind::NextOutput)
                .unwrap()
                .fingerprint;
        let backend = crate::MockRemovalBackend::new();
        let project_probed = AtomicBool::new(false);
        let check_metadata = || {
            let current =
                crate::framework_metadata::observe(&project, FrameworkGeneratedKind::NextOutput)?;
            if current.fingerprint != expected {
                return Err("Metadata changed during final use".into());
            }
            Ok(())
        };
        let result = unix::remove_permanently_with_final_check(
            &env,
            &reviewed,
            false,
            Some(&project),
            &backend,
            &|_, scope, _| {
                if scope != project {
                    assert!(project_probed.load(Ordering::Relaxed));
                    assert_eq!(
                        scope.parent().and_then(Path::parent),
                        Some(project.as_path())
                    );
                    return classify_usage(Some(1), b"", b"");
                }
                assert_eq!(
                    scope, project,
                    "the final use scope covers the entire project"
                );
                project_probed.store(true, Ordering::Relaxed);
                match scenario {
                    "active" => classify_usage(Some(0), b"p42\ncnode\nfcwd\nn/project\n", b""),
                    "unknown" => unknown_usage("incomplete fixture owner evidence"),
                    "marker" => {
                        std::fs::write(
                            project.join("next.config.js"),
                            "export default {\"distDir\":\"custom\"};",
                        )
                        .unwrap();
                        classify_usage(Some(1), b"", b"")
                    }
                    _ => unreachable!(),
                }
            },
            Some((&|_| Ok(()), &check_metadata)),
        );
        assert!(result.is_err(), "{scenario}");
        assert!(project_probed.load(Ordering::Relaxed));
        assert!(backend.removed().is_empty(), "{scenario}");
        assert_eq!(
            std::fs::read(cache.join("index.pack")).unwrap(),
            pack,
            "{scenario}"
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn tracking_the_original_output_during_final_use_restores_the_staged_unit() {
    use neati_core::domain::storage::{ArtifactOwnershipEvidence, FrameworkGeneratedKind};
    use std::sync::atomic::AtomicUsize;

    let fixture = tempfile::tempdir().unwrap();
    let base = fixture.path().canonicalize().unwrap();
    let project = base.join("project");
    let target = project.join(".next");
    let relative = ".next/cache/webpack/client-development/index.pack";
    let payload = project.join(relative);
    std::fs::create_dir_all(payload.parent().unwrap()).unwrap();
    let mut pack = 0x0163_7077u32.to_le_bytes().to_vec();
    pack.extend(1u32.to_le_bytes());
    pack.extend(4i32.to_le_bytes());
    pack.extend([1, 2, 3, 4]);
    std::fs::write(&payload, &pack).unwrap();
    std::fs::write(
        project.join("package.json"),
        r#"{"dependencies":{"next":"15.5.14"}}"#,
    )
    .unwrap();
    let git = |arguments: &[&str]| {
        let output = std::process::Command::new("/usr/bin/git")
            .args([
                "-c",
                "core.fsmonitor=",
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "core.untrackedCache=false",
            ])
            .args(arguments)
            .current_dir(&project)
            .env_clear()
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "fixture Git failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    git(&["init", "-q", "--object-format=sha1"]);
    git(&["add", "--", "package.json"]);
    let object = git(&["hash-object", "-w", "--", relative]);
    let object = object.trim();
    assert_eq!(object.len(), 40);
    assert!(object.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let env = fixture_environment(&base).with_tool("git", "/usr/bin/git");
    let reviewed = snapshot_framework_unit(
        &env,
        &project,
        &target,
        FrameworkGeneratedKind::NextOutput,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(reviewed.blocked_reason.is_none());
    let expected = crate::framework_metadata::observe(&project, FrameworkGeneratedKind::NextOutput)
        .unwrap()
        .fingerprint;
    let provenance_checks = AtomicUsize::new(0);
    let final_project_probe = AtomicBool::new(false);
    let check_provenance = |staged: &Path| {
        provenance_checks.fetch_add(1, Ordering::Relaxed);
        let evidence = crate::artifact_ownership::probe_staged_artifact_ownership(
            &env,
            &project,
            &target,
            staged,
            &AtomicBool::new(false),
        );
        if final_project_probe.load(Ordering::Relaxed) {
            assert_eq!(evidence, ArtifactOwnershipEvidence::TrackedContent);
        } else {
            assert_eq!(evidence, ArtifactOwnershipEvidence::VerifiedGenerated);
        }
        evidence
            .refusal_message()
            .map_or(Ok(()), |reason| Err(reason.to_string()))
    };
    let check_metadata = || {
        let current =
            crate::framework_metadata::observe(&project, FrameworkGeneratedKind::NextOutput)?;
        if current.fingerprint != expected {
            return Err("Fixture metadata unexpectedly changed".into());
        }
        Ok(())
    };
    let backend = crate::MockRemovalBackend::new();
    let result = unix::remove_permanently_with_final_check(
        &env,
        &reviewed,
        false,
        Some(&project),
        &backend,
        &|_, scope, _| {
            if scope == project {
                assert!(!final_project_probe.swap(true, Ordering::Relaxed));
                let cacheinfo = format!("100644,{object},{relative}");
                git(&["update-index", "--add", "--cacheinfo", &cacheinfo]);
                assert_eq!(git(&["ls-files", "--", relative]).trim(), relative);
            }
            classify_usage(Some(1), b"", b"")
        },
        Some((&check_provenance, &check_metadata)),
    );
    assert!(final_project_probe.load(Ordering::Relaxed));
    assert!(
        matches!(&result, Err(crate::RemovalError::Kept(reason)) if reason.contains("tracked")),
        "a last check that says no leaves the unit alone: {result:?}"
    );
    assert_eq!(provenance_checks.load(Ordering::Relaxed), 2);
    assert!(backend.removed().is_empty());
    assert_eq!(std::fs::read(payload).unwrap(), pack);
    assert!(std::fs::read_dir(&project).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".neati-reviewed-")));
}

#[cfg(target_os = "macos")]
#[test]
fn a_timestamp_restored_generated_edit_revokes_the_private_snapshot() {
    use neati_core::domain::storage::FrameworkGeneratedKind;
    use std::fs::{File, FileTimes};
    let fixture = tempfile::tempdir().unwrap();
    let base = fixture.path().canonicalize().unwrap();
    let project = base.join("project");
    let target = project.join(".next");
    std::fs::create_dir_all(&target).unwrap();
    let payload = target.join("payload");
    std::fs::write(&payload, b"original").unwrap();
    let env = fixture_environment(&base);
    let reviewed = snapshot_framework_unit(
        &env,
        &project,
        &target,
        FrameworkGeneratedKind::NextOutput,
        &AtomicBool::new(false),
    )
    .unwrap();
    let modified = std::fs::metadata(&payload).unwrap().modified().unwrap();
    std::fs::write(&payload, b"tampered").unwrap();
    File::open(&payload)
        .unwrap()
        .set_times(FileTimes::new().set_modified(modified))
        .unwrap();
    assert_eq!(
        std::fs::metadata(&payload).unwrap().modified().unwrap(),
        modified
    );
    assert!(
        recheck_temporary_unit(&env, &reviewed, &AtomicBool::new(false))
            .unwrap_err()
            .contains("changed")
    );
    assert_eq!(std::fs::read(&payload).unwrap(), b"tampered");
}

#[cfg(target_os = "macos")]
#[test]
fn descriptor_staging_uses_fixture_trash_and_restores_failed_moves() {
    struct FixtureTrash {
        destination: PathBuf,
        fail: bool,
    }
    impl crate::RemovalBackend for FixtureTrash {
        fn remove(
            &self,
            path: &Path,
            _: neati_core::domain::identity::FileIdentity,
        ) -> Result<(), crate::RemovalError> {
            assert!(path
                .parent()
                .unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".neati-reviewed-"));
            if self.fail {
                return Err(crate::RemovalError::Failed("Fixture Trash failure".into()));
            }
            std::fs::rename(path, self.destination.join(path.file_name().unwrap()))
                .map_err(|error| crate::RemovalError::Failed(error.to_string()))
        }
    }
    let fixture = tempfile::tempdir().unwrap();
    let base = fixture.path().canonicalize().unwrap();
    let root = base.join("temporary");
    let trash = base.join("fixture-trash");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&trash).unwrap();
    let unit = root.join("whole-worktree");
    std::fs::create_dir(&unit).unwrap();
    std::fs::write(unit.join("source.rs"), b"unpublished fixture").unwrap();
    let env = fixture_environment(&root);
    let opened = std::fs::File::open(unit.join("source.rs")).unwrap();
    let reviewed = snapshot_temporary_unit(&env, &root, &unit, &AtomicBool::new(false));
    assert!(remove_reviewed_unit(
        &env,
        &reviewed,
        true,
        None,
        &FixtureTrash {
            destination: trash.clone(),
            fail: false
        }
    )
    .is_err());
    assert!(unit.join("source.rs").exists());
    drop(opened);
    let reviewed = snapshot_temporary_unit(&env, &root, &unit, &AtomicBool::new(false));
    assert!(remove_reviewed_unit(
        &env,
        &reviewed,
        true,
        None,
        &FixtureTrash {
            destination: trash.clone(),
            fail: true
        }
    )
    .is_err());
    assert!(unit.join("source.rs").exists());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
    let reviewed = snapshot_temporary_unit(&env, &root, &unit, &AtomicBool::new(false));
    remove_reviewed_unit(
        &env,
        &reviewed,
        true,
        None,
        &FixtureTrash {
            destination: trash.clone(),
            fail: false,
        },
    )
    .unwrap();
    assert!(trash.join("whole-worktree/source.rs").exists());
    assert!(!unit.exists());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
}

#[cfg(target_os = "macos")]
#[test]
fn final_probe_path_replacements_never_reach_trash_or_remove_substitutes() {
    for replacement in ["root", "stage", "ancestor", "leaf"] {
        let fixture = tempfile::tempdir().unwrap();
        let base = fixture.path().canonicalize().unwrap();
        let root = base.join("temporary");
        let project = root.join("project");
        let unit = if replacement == "ancestor" {
            project.join("target")
        } else {
            root.join("unit")
        };
        std::fs::create_dir_all(&unit).unwrap();
        std::fs::write(unit.join("payload"), b"accepted fixture").unwrap();
        let environment = fixture_environment(&root);
        let reviewed = snapshot_temporary_unit(&environment, &root, &unit, &AtomicBool::new(false));
        assert!(reviewed.blocked_reason.is_none());
        let backend = crate::MockRemovalBackend::new();
        let changed = AtomicBool::new(false);
        let substitute_stage = std::cell::RefCell::new(None::<PathBuf>);
        let probe = |_: &PlatformEnvironment, staged: &Path, _: &[i32]| {
            if !changed.swap(true, Ordering::SeqCst) {
                match replacement {
                    "root" => {
                        std::fs::rename(&root, base.join("held-root")).unwrap();
                        std::fs::create_dir(&root).unwrap();
                        std::fs::create_dir(root.join("unit")).unwrap();
                        std::fs::write(root.join("unit/payload"), b"substitute").unwrap();
                        let fake_stage = staged.parent().unwrap();
                        std::fs::create_dir(fake_stage).unwrap();
                        *substitute_stage.borrow_mut() = Some(fake_stage.into());
                    }
                    "stage" => {
                        let original_stage = staged.parent().unwrap();
                        std::fs::rename(original_stage, root.join("held-stage")).unwrap();
                        std::fs::create_dir(original_stage).unwrap();
                        *substitute_stage.borrow_mut() = Some(original_stage.into());
                    }
                    "ancestor" => {
                        std::fs::rename(&project, root.join("held-project")).unwrap();
                        std::fs::create_dir_all(&unit).unwrap();
                        std::fs::write(unit.join("payload"), b"substitute").unwrap();
                    }
                    "leaf" => {
                        std::fs::rename(staged, staged.parent().unwrap().join("accepted-original"))
                            .unwrap();
                        std::fs::create_dir(staged).unwrap();
                        std::fs::write(staged.join("payload"), b"substitute").unwrap();
                        *substitute_stage.borrow_mut() = Some(staged.into());
                    }
                    _ => panic!("Unexpected fixture replacement"),
                }
            }
            let mut observation = unknown_usage("Completed fixture probe");
            observation.state = TemporaryUsageState::NoUseDetected;
            observation
        };
        let outcome = unix::remove_permanently_with_probe(
            &environment,
            &reviewed,
            true,
            (replacement == "ancestor").then_some(project.as_path()),
            &backend,
            &probe,
        );
        assert!(outcome.is_err(), "{replacement}");
        assert!(backend.removed().is_empty(), "{replacement}");
        let accepted = match replacement {
            "root" => base.join("held-root/unit"),
            "ancestor" => root.join("held-project/target"),
            _ => unit.clone(),
        };
        assert_eq!(
            std::fs::read(accepted.join("payload")).unwrap(),
            b"accepted fixture",
            "{replacement}"
        );
        if let Some(substitute) = substitute_stage.borrow().as_ref() {
            assert!(
                substitute.exists(),
                "The substitute must remain: {replacement}"
            );
        }
        if replacement == "root" || replacement == "ancestor" {
            assert_eq!(std::fs::read(unit.join("payload")).unwrap(), b"substitute");
        }
        if replacement == "leaf" {
            assert_eq!(
                std::fs::read(substitute_stage.borrow().as_ref().unwrap().join("payload")).unwrap(),
                b"substitute"
            );
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn generated_final_use_keeps_project_cwd_outside_the_staged_subtree() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path().canonicalize().unwrap();
    let project = root.join("project");
    let target = project.join("target");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("payload"), b"generated fixture").unwrap();
    let environment = fixture_environment(&root);
    let reviewed = snapshot_temporary_unit(&environment, &root, &target, &AtomicBool::new(false));
    let mut owner = std::process::Command::new("/bin/sleep")
        .arg("10")
        .current_dir(&project)
        .spawn()
        .unwrap();
    let usage = observe_temporary_use(&environment, &project);
    let backend = crate::MockRemovalBackend::new();
    let outcome = remove_reviewed_unit(&environment, &reviewed, true, Some(&project), &backend);
    let _ = owner.kill();
    owner.wait().unwrap();
    assert_eq!(usage.state, TemporaryUsageState::InUse);
    assert!(
        matches!(&outcome, Err(crate::RemovalError::Kept(reason)) if reason.contains("Generated project use")),
        "{outcome:?}"
    );
    assert!(backend.removed().is_empty());
    assert!(target.join("payload").exists());
    struct FixtureTrash(PathBuf);
    impl crate::RemovalBackend for FixtureTrash {
        fn remove(
            &self,
            path: &Path,
            _: neati_core::domain::identity::FileIdentity,
        ) -> Result<(), crate::RemovalError> {
            std::fs::rename(path, &self.0)
                .map_err(|error| crate::RemovalError::Failed(error.to_string()))
        }
    }
    let idle_review =
        snapshot_temporary_unit(&environment, &root, &target, &AtomicBool::new(false));
    remove_reviewed_unit(
        &environment,
        &idle_review,
        false,
        Some(&project),
        &FixtureTrash(root.join("fixture-trash-target")),
    )
    .unwrap();
    assert!(!target.exists());
    assert!(root.join("fixture-trash-target/payload").exists());
}
