use super::*;
use crate::models::IdleRule;
use neati_platform::RemovalError;
use std::process::Command;

const NOW: u64 = 2_000_000_000;
/// What Cargo writes into a `target` folder.
const CARGO_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n";

struct Fixture {
    _temp: tempfile::TempDir,
    home: PathBuf,
    code: PathBuf,
    repository: PathBuf,
    environment: PlatformEnvironment,
}

fn git(directory: &Path, args: &[&str]) -> String {
    let output = Command::new("/usr/bin/git")
        .current_dir(directory)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// A repository at `~/code/app` with one commit and ignored build output.
fn fixture() -> Fixture {
    let temp = tempfile::tempdir().unwrap();
    let home = fs::canonicalize(temp.path()).unwrap();
    let code = home.join("code");
    let repository = code.join("app");
    fs::create_dir_all(&repository).unwrap();
    git(&repository, &["init", "-q"]);
    fs::write(repository.join(".gitignore"), "target/\n").unwrap();
    fs::write(repository.join("main.rs"), "fn main() {}\n").unwrap();
    git(&repository, &["add", "."]);
    git(&repository, &["commit", "-q", "-m", "initial"]);
    let environment = PlatformEnvironment::simulated(path_algebra::PathFlavor::current())
        .with_home(&home)
        .with_temp_dir(&home)
        .with_tool("git", PathBuf::from("/usr/bin/git"));
    Fixture {
        _temp: temp,
        home,
        code,
        repository,
        environment,
    }
}

impl Fixture {
    /// Adds a linked worktree on a new branch, with ignored build output.
    fn worktree(&self, name: &str, branch: &str) -> PathBuf {
        let path = self.code.join(name);
        git(
            &self.repository,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                branch,
                path.to_str().unwrap(),
            ],
        );
        fs::create_dir_all(path.join("target/debug")).unwrap();
        fs::write(path.join("target/CACHEDIR.TAG"), CARGO_TAG).unwrap();
        fs::write(path.join("target/debug/app"), [7u8; 4096]).unwrap();
        path
    }

    /// Lets Git ignore `patterns` in every worktree made from here on.
    fn ignoring(&self, patterns: &str) {
        fs::write(self.repository.join(".gitignore"), patterns).unwrap();
        git(&self.repository, &["commit", "-q", "-am", "ignore more"]);
    }

    fn folders(&self) -> Vec<String> {
        vec![self.code.to_string_lossy().into_owned()]
    }
}

fn rules(enabled: bool) -> CleanupRules {
    CleanupRules {
        worktrees: IdleRule {
            enabled,
            idle_days: 14,
        },
        ..CleanupRules::default()
    }
}

fn scan_with(
    fixture: &Fixture,
    rules: CleanupRules,
    days_ago: Option<u64>,
    use_state: OpenFileState,
    working: Vec<PathBuf>,
) -> WorktreeScan {
    let activity = move |_: &Path| days_ago.map(|days| NOW - days * DAY_SECONDS);
    let use_probe = move |paths: &[PathBuf], _: &dyn Fn() -> bool| vec![use_state; paths.len()];
    let working = move || working.clone();
    let observation = Observation {
        now: NOW,
        rules,
        use_probe: &use_probe,
        activity: &activity,
        working_directories: &working,
    };
    scan(
        &fixture.environment,
        &fixture.folders(),
        &observation,
        &|| false,
    )
}

fn only_item(scan: &WorktreeScan) -> &WorktreeItem {
    assert_eq!(scan.inventory.items.len(), 1, "{:?}", scan.inventory);
    &scan.inventory.items[0]
}

#[test]
fn porcelain_entries_keep_their_attributes() {
    let output = b"worktree /r\0HEAD 1111111111111111111111111111111111111111\0branch refs/heads/main\0\0\
worktree /r-a\0HEAD 2222222222222222222222222222222222222222\0detached\0locked agent busy\0\0\
worktree /r-b\0HEAD 3333333333333333333333333333333333333333\0branch refs/heads/b\0prunable gitdir file points to non-existent location\0\0";
    let entries = parse_porcelain(output);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].branch.as_deref(), Some("refs/heads/main"));
    assert_eq!(entries[1].path, PathBuf::from("/r-a"));
    assert!(entries[1].branch.is_none());
    assert!(entries[1].locked);
    assert!(entries[2].prunable);
    assert!(parse_porcelain(b"worktree /bare\0bare\0\0")[0].bare);
}

#[test]
fn a_clean_inactive_worktree_is_finished_and_joins_clean_only_with_the_rule() {
    let fixture = fixture();
    let path = fixture.worktree("app-feature", "feature");

    let off = scan_with(
        &fixture,
        rules(false),
        Some(30),
        OpenFileState::Idle,
        vec![],
    );
    let item = only_item(&off);
    assert_eq!(off.inventory.repositories, 1);
    assert_eq!(item.state, WorktreeState::Finished);
    assert!(!item.selected_by_default);
    assert_eq!(item.branch.as_deref(), Some("feature"));
    assert_eq!(item.path, path.to_string_lossy());
    assert!(item.allocated_bytes >= 4096);

    let on = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    assert!(only_item(&on).selected_by_default);
}

#[test]
fn unique_work_keeps_a_worktree() {
    let fixture = fixture();
    let path = fixture.worktree("app-feature", "feature");

    fs::write(path.join("main.rs"), "fn main() { changed() }\n").unwrap();
    let modified = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    assert_eq!(only_item(&modified).state, WorktreeState::HasChanges);
    assert!(!only_item(&modified).selected_by_default);
    git(&path, &["checkout", "-q", "--", "main.rs"]);

    fs::write(path.join("notes.md"), "only here\n").unwrap();
    let untracked = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    assert_eq!(only_item(&untracked).state, WorktreeState::HasChanges);
    fs::remove_file(path.join("notes.md")).unwrap();

    git(
        &fixture.repository,
        &["worktree", "lock", path.to_str().unwrap()],
    );
    let locked = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    assert_eq!(only_item(&locked).state, WorktreeState::Locked);
}

#[test]
fn a_detached_commit_that_only_lives_here_keeps_the_worktree() {
    let fixture = fixture();
    let path = fixture.code.join("app-detached");
    git(
        &fixture.repository,
        &["worktree", "add", "-q", "--detach", path.to_str().unwrap()],
    );
    let contained = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    assert_eq!(only_item(&contained).state, WorktreeState::Finished);
    assert!(only_item(&contained).branch.is_none());

    fs::write(path.join("main.rs"), "fn main() { only_here() }\n").unwrap();
    git(&path, &["commit", "-q", "-am", "only here"]);
    let unique = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    assert_eq!(only_item(&unique).state, WorktreeState::CommitsOnlyHere);
}

#[test]
fn recent_work_unknown_activity_and_use_keep_a_worktree() {
    let fixture = fixture();
    let path = fixture.worktree("app-feature", "feature");
    let state = |days: Option<u64>, use_state, working: Vec<PathBuf>| {
        only_item(&scan_with(&fixture, rules(true), days, use_state, working)).state
    };
    assert_eq!(
        state(Some(3), OpenFileState::Idle, vec![]),
        WorktreeState::RecentlyActive
    );
    assert_eq!(
        state(None, OpenFileState::Idle, vec![]),
        WorktreeState::ActivityUnknown
    );
    assert_eq!(
        state(Some(30), OpenFileState::Idle, vec![path.join("src")]),
        WorktreeState::RecentlyActive
    );
    assert_eq!(
        state(Some(30), OpenFileState::InUse, vec![]),
        WorktreeState::InUse
    );
    assert_eq!(
        state(Some(30), OpenFileState::Unknown, vec![]),
        WorktreeState::UseUnknown
    );
}

#[test]
fn a_missing_folder_is_reported_and_never_removable() {
    let fixture = fixture();
    let path = fixture.worktree("app-feature", "feature");
    fs::remove_dir_all(&path).unwrap();
    let scan = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    assert_eq!(only_item(&scan).state, WorktreeState::Missing);
    assert!(!only_item(&scan).selected_by_default);
}

/// Runs the removal adapter with fixed observations.
fn remove_with(
    fixture: &Fixture,
    record: &WorktreeRecord,
    days_ago: u64,
    use_state: OpenFileState,
) -> Result<u64, RemovalError> {
    let activity = move |_: &Path| Some(NOW - days_ago * DAY_SECONDS);
    let use_probe = move |paths: &[PathBuf], _: &dyn Fn() -> bool| vec![use_state; paths.len()];
    let observation = Observation {
        now: NOW,
        rules: rules(true),
        use_probe: &use_probe,
        activity: &activity,
        working_directories: &Vec::new,
    };
    removal::remove(&fixture.environment, record, &observation)
}

/// Why a worktree was left alone. Any other ending is a wrong one here: nothing
/// was tried yet.
fn kept(outcome: Result<u64, RemovalError>) -> String {
    match outcome {
        Err(RemovalError::Kept(reason)) => reason,
        other => panic!("expected it to be left alone: {other:?}"),
    }
}

#[test]
fn removal_goes_through_git_and_keeps_the_branch() {
    let fixture = fixture();
    let path = fixture.worktree("app-feature", "feature");
    let scan = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    let record = scan.records.values().next().unwrap().clone();
    assert_eq!(record.item.state, WorktreeState::Finished);

    let reclaimed = remove_with(&fixture, &record, 30, OpenFileState::Idle).unwrap();
    assert_eq!(reclaimed, record.item.allocated_bytes);
    assert!(!path.exists());
    // The branch, its commit and the main checkout stay.
    git(
        &fixture.repository,
        &["rev-parse", "--verify", "-q", "feature"],
    );
    assert!(fixture.repository.join("main.rs").is_file());
    assert!(fixture.home.join("code").is_dir());
    let listed = list_worktrees(&fixture.environment, &fixture.repository).unwrap();
    assert_eq!(listed.len(), 1);
}

/// Git deletes up to the first file it cannot delete, and then forgets the
/// worktree: a scan never finds what is left.
#[cfg(unix)]
#[test]
fn a_removal_git_could_not_finish_says_what_is_left_and_where() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = fixture();
    fixture.ignoring("target/\nnode_modules/\n");
    let path = fixture.worktree("app-feature", "feature");
    let closed = path.join("node_modules/closed");
    fs::create_dir_all(&closed).unwrap();
    fs::write(closed.join("index.js"), "module.exports = 1").unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o555)).unwrap();
    let scan = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    let record = scan.records.values().next().unwrap().clone();

    let outcome = remove_with(&fixture, &record, 30, OpenFileState::Idle);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    let Err(RemovalError::Stopped(reason)) = outcome else {
        panic!("some of it is gone: {outcome:?}");
    };
    assert!(reason.contains(&record.item.path), "{reason}");
    assert!(closed.join("index.js").is_file());
    let listed = list_worktrees(&fixture.environment, &fixture.repository).unwrap();
    assert_eq!(listed.len(), 1, "Git forgot it");
    git(
        &fixture.repository,
        &["rev-parse", "--verify", "-q", "feature"],
    );
}

/// Git says no before it deletes anything.
#[test]
fn a_removal_git_refuses_leaves_all_of_it() {
    let fixture = fixture();
    let path = fixture.worktree("app-feature", "feature");
    let scan = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    let record = scan.records.values().next().unwrap().clone();
    let activity = |_: &Path| Some(NOW - 30 * DAY_SECONDS);
    // Somebody locks it right after the last check.
    let use_probe = |paths: &[PathBuf], _: &dyn Fn() -> bool| {
        git(
            &fixture.repository,
            &["worktree", "lock", path.to_str().unwrap()],
        );
        vec![OpenFileState::Idle; paths.len()]
    };
    let observation = Observation {
        now: NOW,
        rules: rules(true),
        use_probe: &use_probe,
        activity: &activity,
        working_directories: &Vec::new,
    };
    let outcome = removal::remove(&fixture.environment, &record, &observation);
    assert!(
        matches!(outcome, Err(RemovalError::Failed(_))),
        "{outcome:?}"
    );
    assert!(path.join("main.rs").is_file());
    assert!(path.join("target/debug/app").is_file());
}

#[test]
fn removal_rederives_every_fact_before_git_runs() {
    let fixture = fixture();
    let path = fixture.worktree("app-feature", "feature");
    let scan = scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    let record = scan.records.values().next().unwrap().clone();

    // New work after the review.
    fs::write(path.join("notes.md"), "written after the review\n").unwrap();
    let refused = kept(remove_with(&fixture, &record, 30, OpenFileState::Idle));
    assert!(refused.contains("uncommitted or untracked"), "{refused}");
    assert!(path.join("notes.md").is_file());
    fs::remove_file(path.join("notes.md")).unwrap();

    // In use at the last moment.
    let refused = kept(remove_with(&fixture, &record, 30, OpenFileState::InUse));
    assert!(refused.contains("files open"), "{refused}");
    assert!(path.join("target/debug/app").is_file());

    // Replaced by another folder with the same name.
    let moved = fixture.code.join("app-moved");
    fs::rename(&path, &moved).unwrap();
    fs::create_dir_all(&path).unwrap();
    let refused = kept(remove_with(&fixture, &record, 30, OpenFileState::Idle));
    assert!(refused.contains("replaced"), "{refused}");
    assert!(path.is_dir());
    assert!(moved.join("target/debug/app").is_file());
}

#[test]
fn repositories_are_main_checkouts_in_saved_folders_only() {
    let fixture = fixture();
    fixture.worktree("app-feature", "feature");
    let nested = fixture.code.join("group/lib");
    fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "-q"]);
    let (found, refused) = repositories(&fixture.environment, &fixture.folders());
    assert!(refused.is_empty());
    let mut found = found;
    found.sort();
    assert_eq!(found, vec![fixture.repository.clone(), nested]);
}

#[test]
fn only_a_certainly_absent_registry_skips_the_worktree_listing() {
    let fixture = fixture();
    let repository = &fixture.repository;
    // The shortcut agrees with Git before, during and after a linked worktree.
    let linked = || {
        list_worktrees(&fixture.environment, repository)
            .unwrap()
            .len()
            - 1
    };
    assert!(has_no_linked_worktrees(repository));
    assert_eq!(linked(), 0);
    let path = fixture.worktree("app-feature", "feature");
    assert!(!has_no_linked_worktrees(repository));
    assert_eq!(linked(), 1);
    git(
        repository,
        &["worktree", "remove", "--force", path.to_str().unwrap()],
    );
    assert_eq!(linked(), 0);
    // A pointer to another common directory leaves the answer to Git.
    let _ = fs::remove_dir(repository.join(".git/worktrees"));
    assert!(has_no_linked_worktrees(repository));
    fs::write(repository.join(".git/commondir"), "../elsewhere\n").unwrap();
    assert!(!has_no_linked_worktrees(repository));
}

#[test]
fn agent_folders_are_named() {
    let fixture = fixture();
    let codex = fixture.home.join(".codex/worktrees/abc/app");
    assert_eq!(
        agent_of(&fixture.environment, &codex),
        Some(WorktreeAgent::Codex)
    );
    let claude = fixture.code.join("app/.claude/worktrees/task");
    assert_eq!(
        agent_of(&fixture.environment, &claude),
        Some(WorktreeAgent::ClaudeCode)
    );
    assert_eq!(
        agent_of(&fixture.environment, &fixture.code.join("app-wt")),
        None
    );
}

#[test]
fn forgetting_gone_worktrees_prunes_only_their_records() {
    let fixture = fixture();
    let gone = fixture.worktree("app-gone", "gone");
    let kept = fixture.worktree("app-kept", "kept");
    let locked = fixture.worktree("app-locked", "locked");
    git(
        &fixture.repository,
        &["worktree", "lock", locked.to_str().unwrap()],
    );
    fs::remove_dir_all(&gone).unwrap();
    fs::remove_dir_all(&locked).unwrap();

    let forgotten = forget_missing(&fixture.environment, &fixture.repository).unwrap();
    assert_eq!(forgotten, 1);
    let listed = list_worktrees(&fixture.environment, &fixture.repository).unwrap();
    let paths: Vec<&PathBuf> = listed.iter().skip(1).map(|entry| &entry.path).collect();
    assert!(paths.contains(&&kept));
    // A locked worktree may live on a drive that is not mounted: Git keeps it.
    assert!(paths.contains(&&locked));
    assert!(!paths.contains(&&gone));
    assert!(kept.join("target/debug/app").is_file());
    // Its branch stays.
    git(
        &fixture.repository,
        &["rev-parse", "--verify", "-q", "gone"],
    );
    // Nothing left to forget is a no-op.
    assert_eq!(
        forget_missing(&fixture.environment, &fixture.repository).unwrap(),
        0
    );
}

/// Git removes ignored files with a worktree and says nothing about them.
#[test]
fn an_ignored_file_that_exists_only_here_is_named_and_never_cleaned_unasked() {
    let fixture = fixture();
    fixture.ignoring("target/\n.env*\nnotes/\n");
    let path = fixture.worktree("app-wt", "feature/x");
    // A copy of what the main checkout has is no loss; an edited one is.
    fs::write(fixture.repository.join(".env"), "A=1\n").unwrap();
    fs::write(path.join(".env"), "A=1\n").unwrap();
    let scan = || scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    let copied = scan();
    assert_eq!(only_item(&copied).ignored_files, Vec::<String>::new());
    assert!(only_item(&copied).selected_by_default);

    fs::write(path.join(".env"), "A=2\n").unwrap();
    fs::create_dir(path.join("notes")).unwrap();
    fs::write(path.join("notes/today.md"), "only here").unwrap();
    let edited = scan();
    let item = only_item(&edited);
    assert_eq!(item.state, WorktreeState::Finished);
    assert_eq!(item.ignored_files, [".env", "notes/"]);
    assert!(!item.selected_by_default);

    // A removal agreed to before they existed does not take them, and neither
    // does one agreed to before another note joined them.
    let remove = |scan: &WorktreeScan| {
        let record = scan.records.values().next().unwrap();
        remove_with(&fixture, record, 30, OpenFileState::Idle)
    };
    assert!(kept(remove(&copied)).contains("Git ignores"));
    fs::write(path.join("notes/tomorrow.md"), "only here, too").unwrap();
    assert!(kept(remove(&edited)).contains("Git ignores"));
    assert!(path.join("notes/today.md").is_file());
    remove(&scan()).unwrap();
    assert!(!path.exists());
}

/// The name of a folder does not say who put a file in it.
#[test]
fn a_persons_file_in_a_build_folder_is_named_like_any_other() {
    let fixture = fixture();
    fixture.ignoring("target/\nbuild/\ndist/\nvendor/*\n!vendor/patches/\n*.local\n");
    let path = fixture.worktree("app-wt", "feature/x");
    let scan = || scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    for (file, text) in [
        ("web/dist/index.html", "<p>built</p>"),
        ("web/dist/assets/index-B1x.js", "built()"),
        ("web/dist/README.md", "copied by the build"),
        ("web/README.md", "copied by the build"),
    ] {
        fs::create_dir_all(path.join(file).parent().unwrap()).unwrap();
        fs::write(path.join(file), text).unwrap();
    }
    git(&path, &["add", "web/README.md"]);
    git(&path, &["commit", "-q", "-m", "docs"]);
    let built = scan();
    assert_eq!(only_item(&built).ignored_files, Vec::<String>::new());
    assert!(only_item(&built).selected_by_default);

    for file in [
        "build/notes/today.md",
        "web/dist/plan.md",
        "target/keys.local",
        "vendor/mine.txt",
    ] {
        fs::create_dir_all(path.join(file).parent().unwrap()).unwrap();
        fs::write(path.join(file), "only here").unwrap();
    }
    let with_notes = scan();
    let item = only_item(&with_notes);
    assert_eq!(item.state, WorktreeState::Finished);
    assert_eq!(
        item.ignored_files,
        [
            "build/notes/today.md",
            "target/keys.local",
            "vendor/mine.txt",
            "web/dist/plan.md"
        ]
    );
    assert!(!item.selected_by_default);

    // What was agreed to is that file as it was, in a build folder as well.
    let record = with_notes.records.values().next().unwrap();
    fs::write(path.join("web/dist/plan.md"), "only here, and longer").unwrap();
    let refused = kept(remove_with(&fixture, record, 30, OpenFileState::Idle));
    assert!(refused.contains("Git ignores"), "{refused}");
    assert!(path.join("web/dist/plan.md").is_file());
    let record = built.records.values().next().unwrap();
    assert!(remove_with(&fixture, record, 30, OpenFileState::Idle).is_err());
    assert!(path.join("build/notes/today.md").is_file());
}

/// An environment or installed packages are nobody's own file, and neither is
/// the file that says what they are.
#[test]
fn installed_packages_are_no_loss_and_a_clone_among_them_is() {
    let fixture = fixture();
    fixture.ignoring("target/\n.venv/\nvendor/\ndeps/\nnode_modules/\n");
    fs::write(fixture.repository.join("mix.exs"), "").unwrap();
    git(&fixture.repository, &["add", "mix.exs"]);
    // With one package of this folder in Git, it lists the others one by one.
    let patched = fixture.repository.join("docs/node_modules/patched");
    fs::create_dir_all(&patched).unwrap();
    fs::write(patched.join("index.js"), "patched()").unwrap();
    git(&fixture.repository, &["add", "-f", "docs/node_modules"]);
    git(&fixture.repository, &["commit", "-q", "-m", "a patch"]);
    let path = fixture.worktree("app-wt", "feature/x");
    for (file, text) in [
        (".venv/pyvenv.cfg", "command = python -m venv here"),
        (".venv/lib/python3.12/site-packages/flask/app.py", "pass"),
        ("vendor/autoload.php", "<?php"),
        ("vendor/acme/lib/README.md", "installed"),
        ("web/node_modules/@acme/lib/index.js", "installed()"),
        ("docs/node_modules/@acme/lib/index.js", "installed()"),
        ("docs/node_modules/react/index.js", "installed()"),
    ] {
        fs::create_dir_all(path.join(file).parent().unwrap()).unwrap();
        fs::write(path.join(file), text).unwrap();
    }
    // Mix clones by itself what a project takes from Git, onto no branch.
    let icons = path.join("deps/heroicons");
    fs::create_dir_all(&icons).unwrap();
    git(&icons, &["init", "-q"]);
    let origin = fixture.repository.to_str().unwrap();
    git(&icons, &["fetch", "-q", origin, "HEAD"]);
    git(&icons, &["checkout", "-q", "FETCH_HEAD"]);
    let scan = || scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
    let installed = scan();
    assert_eq!(only_item(&installed).ignored_files, Vec::<String>::new());
    assert!(only_item(&installed).selected_by_default);

    // `pip install -e git+…` and `composer install --prefer-source` clone what
    // somebody works on, and nothing stops a person from doing it by hand.
    let clones = [
        ".venv/src/flask/",
        "docs/node_modules/@acme/own/",
        "docs/node_modules/left-pad/",
        "vendor/acme/own/",
        "web/node_modules/@acme/own/",
    ];
    for clone in clones {
        fs::create_dir_all(path.join(clone)).unwrap();
        git(&path.join(clone), &["init", "-q"]);
    }
    let with_clones = scan();
    assert_eq!(only_item(&with_clones).ignored_files, clones);
    assert!(!only_item(&with_clones).selected_by_default);
    let record = installed.records.values().next().unwrap();
    let refused = kept(remove_with(&fixture, record, 30, OpenFileState::Idle));
    assert!(refused.contains("Git ignores"), "{refused}");
}

/// A listing that was cut reads like a shorter one. The file that would have
/// kept the worktree is in the part nobody saw.
#[test]
fn a_listing_git_could_not_hand_over_whole_keeps_the_worktree() {
    /// `!! `, a name of this length and a NUL: 4,096 of them fill 1 MiB to the
    /// byte, so the cut falls between two names.
    const EVEN: usize = 252;
    for length in [EVEN, EVEN - 1] {
        let fixture = fixture();
        fixture.ignoring("target/\n*.pyc\nzz-*\n");
        let path = fixture.worktree("app-wt", "feature/x");
        let scan = || scan_with(&fixture, rules(true), Some(30), OpenFileState::Idle, vec![]);
        let before = scan();
        assert!(only_item(&before).selected_by_default);

        for number in 0..4_200 {
            let name = format!("{number:0width$}.pyc", width = length - ".pyc".len());
            fs::write(path.join(name), "").unwrap();
        }
        fs::write(path.join("zz-notes.md"), "only here").unwrap();

        let item = scan();
        let item = only_item(&item);
        assert_eq!(item.state, WorktreeState::Refused, "{length}");
        assert!(!item.selected_by_default);
        assert!(item.reason.as_deref().unwrap().contains("more files"));
        let record = before.records.values().next().unwrap();
        let refused = kept(remove_with(&fixture, record, 30, OpenFileState::Idle));
        assert!(refused.contains("more files"), "{refused}");
        assert!(path.join("zz-notes.md").is_file());
    }
}
