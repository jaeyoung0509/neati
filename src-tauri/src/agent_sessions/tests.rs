//! Fixture homes for the session inventory and bundles (#508, #509).
//!
//! Every file here is synthetic and shaped like the real formats (key names
//! and value types checked on a real machine). Nothing reads or writes the
//! real home folder.

use std::io::Write;
use std::path::{Path, PathBuf};

use super::bundle::{
    import_bundle, read_bundle, scan_for_export, write_bundle, ExportSession, Manifest,
    ManifestFile, ManifestSession, SCHEMA,
};
use super::inventory::{
    discover, discover_named, project_inventory, DiscoveredSession, Discovery, InventoryLimits,
};
use super::{SessionCancel, SessionRoots};
use crate::models::{
    AgentSessionIssue, AgentSessionTool, ProjectFolderState, SecretKind, SessionRemap,
};

fn no_care() -> super::inventory::SessionCare<'static> {
    super::inventory::SessionCare {
        retention: &|_| crate::models::SessionRetention {
            days: None,
            source: crate::models::SessionRetentionSource::NotDocumented,
        },
        kept: &|_| None,
        copies: Vec::new(),
    }
}

const BODY: &str = "TRANSCRIPT_BODY_MARKER";
const QUEUED: &str = "QUEUED_PROMPT_MARKER";
const CLAUDE_ID: &str = "0b5c7e2a-1111-4c3e-9a1b-2c3d4e5f6a7b";
const CODEX_ID: &str = "019a0000-2222-7abc-8def-0123456789ab";

fn write(path: &Path, contents: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("parent folders");
    std::fs::write(path, contents).expect("fixture file");
}

fn claude_session(id: &str, cwd: &str, prompt: &str, extra: &str) -> String {
    [
        format!(r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"2026-11-20T09:00:00.000Z","sessionId":"{id}","content":"{QUEUED}"}}"#),
        format!(r#"{{"parentUuid":null,"isSidechain":false,"userType":"external","cwd":"{cwd}","sessionId":"{id}","version":"2.1.0","gitBranch":"main","type":"user","isMeta":true,"message":{{"role":"user","content":"<local-command-caveat>{BODY}</local-command-caveat>"}},"uuid":"u0","timestamp":"2026-11-20T09:00:00.500Z"}}"#),
        format!(r#"{{"parentUuid":null,"isSidechain":false,"userType":"external","cwd":"{cwd}","sessionId":"{id}","version":"2.1.0","gitBranch":"main","type":"user","message":{{"role":"user","content":"{prompt}"}},"uuid":"u1","timestamp":"2026-11-20T09:00:01.000Z"}}"#),
        format!(r#"{{"parentUuid":"u1","isSidechain":false,"cwd":"{cwd}","sessionId":"{id}","type":"assistant","message":{{"role":"assistant","content":[{{"type":"text","text":"{BODY} {extra}"}}]}},"uuid":"a1","timestamp":"2026-11-20T09:05:00.000Z"}}"#),
        format!(r#"{{"type":"last-prompt","lastPrompt":"{BODY}","sessionId":"{id}"}}"#),
    ]
    .join("\n")
        + "\n"
}

fn codex_session(id: &str, cwd: &str, prompt: &str) -> String {
    [
        format!(r#"{{"timestamp":"2026-11-21T10:00:00.000Z","type":"session_meta","payload":{{"id":"{id}","session_id":"{id}","timestamp":"2026-11-21T10:00:00.000Z","cwd":"{cwd}","originator":"codex_cli_rs","cli_version":"0.99.0","source":"cli","base_instructions":{{"text":"{BODY}"}}}}}}"#),
        format!(r#"{{"timestamp":"2026-11-21T10:00:01.000Z","type":"response_item","payload":{{"type":"message","role":"developer","content":[{{"type":"input_text","text":"<permissions instructions>{BODY}"}}]}}}}"#),
        format!(r##"{{"timestamp":"2026-11-21T10:00:01.000Z","type":"response_item","payload":{{"type":"message","role":"user","content":[{{"type":"input_text","text":"# AGENTS.md instructions for {cwd}"}},{{"type":"input_text","text":"<environment_context>{BODY}</environment_context>"}}]}}}}"##),
        format!(r#"{{"timestamp":"2026-11-21T10:00:02.000Z","type":"turn_context","payload":{{"cwd":"{cwd}","model":"m"}}}}"#),
        format!(r#"{{"timestamp":"2026-11-21T10:00:03.000Z","type":"response_item","payload":{{"type":"message","role":"user","content":[{{"type":"input_text","text":"{prompt}"}}]}}}}"#),
        r#"{"timestamp":"2026-11-21T11:30:00.000Z","type":"event_msg","payload":{"type":"token_count","info":null}}"#.to_string(),
    ]
    .join("\n")
        + "\n"
}

struct Home {
    _dir: tempfile::TempDir,
    root: PathBuf,
    roots: SessionRoots,
    /// A project folder that exists.
    present: PathBuf,
    /// A project folder that does not.
    missing: PathBuf,
}

impl Home {
    fn empty() -> Self {
        let dir = tempfile::tempdir().expect("temporary home");
        let root = dir.path().canonicalize().expect("canonical home");
        let present = root.join("code").join("app");
        std::fs::create_dir_all(&present).expect("project folder");
        let missing = root.join("code").join("gone_project.v1");
        Self {
            roots: SessionRoots::from_home(&root),
            _dir: dir,
            root,
            present,
            missing,
        }
    }

    fn claude_folder(cwd: &Path) -> String {
        super::remap::claude_project_folder(cwd.to_str().unwrap()).unwrap()
    }

    /// One Claude session in the present project (with side files), one
    /// Codex session in the missing project, and malformed, partial and linked
    /// files that must not break the inventory.
    fn populated() -> Self {
        let home = Self::empty();
        let present = home.present.to_str().unwrap().to_string();
        let missing = home.missing.to_str().unwrap().to_string();
        let claude = home
            .roots
            .claude_projects
            .join(Self::claude_folder(&home.present));
        write(
            &claude.join(format!("{CLAUDE_ID}.jsonl")),
            claude_session(CLAUDE_ID, &present, "Fix the flaky parser test", "").as_bytes(),
        );
        write(
            &claude
                .join(CLAUDE_ID)
                .join("subagents")
                .join("agent-a1.jsonl"),
            claude_session("agent-a1", &format!("{present}/sub"), "sub task", "").as_bytes(),
        );
        write(
            &claude.join(CLAUDE_ID).join("tool-results").join("r1.txt"),
            b"tool output\n",
        );
        write(
            &claude.join("memory").join("note.md"),
            b"project memory, not a session\n",
        );
        // Garbage, and a file cut in the middle of its last record.
        write(
            &claude.join("deadbeef-0000-4000-8000-000000000001.jsonl"),
            b"\x00\x01 not json at all\n",
        );
        let partial = claude_session(
            "deadbeef-0000-4000-8000-000000000002",
            &present,
            "Partial prompt",
            "",
        );
        write(
            &claude.join("deadbeef-0000-4000-8000-000000000002.jsonl"),
            &partial.as_bytes()[..partial.len() - 30],
        );
        let codex = home.roots.codex_home.join("sessions/2026/11/21");
        write(
            &codex.join(format!("rollout-2026-11-21T10-00-00-{CODEX_ID}.jsonl")),
            codex_session(CODEX_ID, &missing, "Add the sessions tab").as_bytes(),
        );
        #[cfg(unix)]
        {
            let outside = home.root.join("outside.jsonl");
            write(
                &outside,
                claude_session("linked", &present, "linked", "").as_bytes(),
            );
            std::os::unix::fs::symlink(&outside, claude.join("linked.jsonl")).unwrap();
            let elsewhere = home.root.join("elsewhere");
            std::fs::create_dir_all(&elsewhere).unwrap();
            write(&elsewhere.join("x.jsonl"), b"{}\n");
            std::os::unix::fs::symlink(
                &elsewhere,
                home.roots.claude_projects.join("-linked-project"),
            )
            .unwrap();
        }
        home
    }

    fn discover(&self) -> Discovery {
        discover(
            &self.roots,
            &InventoryLimits::default(),
            &SessionCancel::new(),
        )
    }

    fn session(&self, tool: AgentSessionTool, id: &str) -> DiscoveredSession {
        self.discover()
            .sessions
            .into_iter()
            .find(|session| session.tool == tool && session.session_id == id)
            .expect("the fixture session")
    }
}

fn folder_state(cwd: &str) -> ProjectFolderState {
    if Path::new(cwd).is_dir() {
        ProjectFolderState::Present
    } else {
        ProjectFolderState::Missing
    }
}

fn export_of(sessions: &[DiscoveredSession]) -> Vec<ExportSession> {
    sessions
        .iter()
        .map(|session| ExportSession {
            tool: session.tool,
            session_id: session.session_id.clone(),
            original_cwd: session.cwd.clone(),
            files: session.files.clone(),
        })
        .collect()
}

#[test]
fn the_inventory_groups_by_project_and_flags_orphans() {
    let home = Home::populated();
    let discovery = home.discover();
    let inventory = project_inventory(&discovery, 1, &folder_state, &no_care());

    let claude = home.session(AgentSessionTool::Claude, CLAUDE_ID);
    assert_eq!(claude.title.as_deref(), Some("Fix the flaky parser test"));
    assert_eq!(claude.cwd.as_deref(), home.present.to_str());
    assert_eq!(
        claude.files.len(),
        3,
        "the session file and its two side files"
    );
    assert!(claude.dates_from_records);
    assert_eq!(
        claude.last_activity_at,
        super::records::parse_timestamp("2026-11-20T09:05:00Z")
    );

    let codex = home.session(AgentSessionTool::Codex, CODEX_ID);
    assert_eq!(codex.title.as_deref(), Some("Add the sessions tab"));
    assert_eq!(
        codex.last_activity_at,
        super::records::parse_timestamp("2026-11-21T11:30:00Z")
    );

    let orphan = inventory
        .projects
        .iter()
        .find(|project| project.cwd.as_deref() == home.missing.to_str())
        .expect("the missing project is listed");
    assert_eq!(orphan.folder, ProjectFolderState::Missing);
    assert_eq!(orphan.display_name, "gone_project.v1");
    let present = inventory
        .projects
        .iter()
        .find(|project| project.cwd.as_deref() == home.present.to_str())
        .expect("the present project is listed");
    assert_eq!(present.folder, ProjectFolderState::Present);
    assert_eq!(
        present.sessions.len(),
        2,
        "the parser session and the partial one"
    );
    let position = |cwd: &Path| {
        inventory
            .projects
            .iter()
            .position(|project| project.cwd.as_deref() == cwd.to_str())
            .unwrap()
    };
    assert!(
        position(&home.missing) < position(&home.present),
        "the more recent project comes first"
    );

    let unreadable = discovery
        .sessions
        .iter()
        .find(|session| session.session_id == "deadbeef-0000-4000-8000-000000000001")
        .expect("the malformed file is still listed");
    assert_eq!(unreadable.issue, Some(AgentSessionIssue::NoRecords));
    let partial = discovery
        .sessions
        .iter()
        .find(|session| session.session_id == "deadbeef-0000-4000-8000-000000000002")
        .expect("the partial file is listed");
    assert_eq!(partial.title.as_deref(), Some("Partial prompt"));
    assert_eq!(partial.issue, None);

    assert!(
        discovery
            .sessions
            .iter()
            .all(|session| session.session_id != "linked"
                && !session
                    .files
                    .iter()
                    .any(|file| file.relative.starts_with("-linked-project"))),
        "links are never followed"
    );
    let claude_total = inventory
        .tools
        .iter()
        .find(|tool| tool.tool == AgentSessionTool::Claude)
        .unwrap();
    assert!(claude_total.present);
    assert_eq!(claude_total.sessions, 3);
    assert_eq!(claude_total.files, 5);
    let codex_total = inventory
        .tools
        .iter()
        .find(|tool| tool.tool == AgentSessionTool::Codex)
        .unwrap();
    assert_eq!((codex_total.sessions, codex_total.files), (1, 1));
    assert!(inventory
        .incomplete_reasons
        .iter()
        .any(|reason| reason.starts_with("Claude Code: 1 session could not be read")));
}

#[test]
fn no_transcript_text_but_the_capped_title_crosses_ipc() {
    let home = Home::populated();
    let inventory = project_inventory(&home.discover(), 1, &folder_state, &no_care());
    let json = serde_json::to_string(&inventory).expect("the inventory serializes");
    assert!(json.contains("Fix the flaky parser test"));
    for marker in [BODY, QUEUED, "tool output", "project memory", "sub task"] {
        assert!(!json.contains(marker), "{marker} crossed IPC");
    }
    assert!(
        !json.contains(".jsonl"),
        "session file paths stay in the backend"
    );
}

#[test]
fn caps_and_the_read_budget_bound_the_inventory() {
    let home = Home::populated();
    let limits = InventoryLimits {
        max_sessions_per_tool: 1,
        ..InventoryLimits::default()
    };
    let discovery = discover(&home.roots, &limits, &SessionCancel::new());
    assert!(discovery.truncated);
    assert_eq!(
        discovery
            .sessions
            .iter()
            .filter(|session| session.tool == AgentSessionTool::Claude)
            .count(),
        1
    );
    assert!(discovery
        .reasons
        .iter()
        .any(|reason| reason.contains("limit 1")));

    let starved = InventoryLimits {
        read_budget: 0,
        ..InventoryLimits::default()
    };
    let discovery = discover(&home.roots, &starved, &SessionCancel::new());
    assert!(discovery.truncated);
    assert!(discovery.sessions.iter().all(|session| session.issue
        == Some(AgentSessionIssue::NotRead)
        && session.title.is_none()));
}

/// Names of what a listing leaves out, in the words a person reads.
fn missing(home: &Home) -> Vec<String> {
    home.discover().missing
}

#[test]
fn sessions_that_are_not_listed_are_named() {
    let home = Home::populated();
    // The fixture's two links lead out of the tool's folder.
    #[cfg(unix)]
    assert_eq!(
        missing(&home),
        ["Claude Code: 2 links to files elsewhere not followed."]
    );
    let limits = InventoryLimits {
        max_sessions_per_tool: 1,
        ..InventoryLimits::default()
    };
    let capped = discover(&home.roots, &limits, &SessionCancel::new());
    assert!(capped
        .missing
        .iter()
        .any(|reason| reason == "Claude Code: 2 older sessions were not read (limit 1)."));

    // A list whose titles were not read still names every session. A copy
    // needs more than a name: `a_session_a_bundle_cannot_hold_is_named`.
    let starved = InventoryLimits {
        read_budget: 0,
        ..InventoryLimits::default()
    };
    let starved = discover(&home.roots, &starved, &SessionCancel::new());
    assert_eq!(starved.missing, missing(&home));
}

/// What the sessions before it hold never decides what a copy knows.
#[test]
fn a_named_session_is_read_however_many_others_there_are() {
    let home = Home::populated();
    let cancel = SessionCancel::new();
    let codex = |discovery: Discovery| {
        let mut sessions = discovery.sessions.into_iter();
        let codex = sessions.find(|session| session.session_id == CODEX_ID);
        codex.expect("the Codex session")
    };
    // Claude's sessions are read first and use all of it up.
    let limits = InventoryLimits {
        read_budget: 2_000,
        ..InventoryLimits::default()
    };
    let starved = codex(discover(&home.roots, &limits, &cancel));
    assert_eq!(starved.issue, Some(AgentSessionIssue::NotRead));

    for reference in [CODEX_ID.to_string(), starved.key] {
        let named = discover_named(&home.roots, &[reference], &limits, &cancel);
        assert_eq!(named.sessions.len(), 1);
        let codex = codex(named);
        assert_eq!(codex.cwd.as_deref(), home.missing.to_str());
        assert_eq!(codex.title.as_deref(), Some("Add the sessions tab"));
    }
    let unknown = discover_named(&home.roots, &["nope".to_string()], &limits, &cancel);
    assert!(unknown.sessions.is_empty());
}

#[test]
fn a_first_prompt_with_a_picture_still_tells_a_copy_the_folder() {
    let home = Home::empty();
    let picture = "A".repeat(3 * 1024 * 1024 / 2);
    let prompt = format!(
        r#"{{"type":"user","cwd":"/work/app","sessionId":"{CLAUDE_ID}","timestamp":"2026-11-20T09:00:01.000Z","message":{{"role":"user","content":[{{"type":"image","source":{{"data":"{picture}"}}}},{{"type":"text","text":"what is this"}}]}}}}"#
    );
    let path = home.roots.claude_projects.join("-work-app");
    write(
        &path.join(format!("{CLAUDE_ID}.jsonl")),
        format!("{{\"type\":\"queue-operation\"}}\n{prompt}\n").as_bytes(),
    );
    let read = |limits| {
        let discovery = discover(&home.roots, &limits, &SessionCancel::new());
        let session = discovery.sessions.into_iter().next().expect("a session");
        (session.cwd, session.title)
    };
    assert_eq!(read(InventoryLimits::default()), (None, None));
    let known = (Some("/work/app".into()), Some("what is this".into()));
    assert_eq!(read(InventoryLimits::for_copies()), known);
}

/// Worktrees of one project are often given one session folder this way.
#[cfg(unix)]
#[test]
fn a_link_to_a_listed_neighbour_leaves_nothing_out() {
    use std::os::unix::fs::symlink;
    let home = Home::empty();
    let projects = &home.roots.claude_projects;
    let own = projects.join("-work-app");
    write(
        &own.join(format!("{CLAUDE_ID}.jsonl")),
        claude_session(CLAUDE_ID, "/work/app", "hello", "").as_bytes(),
    );
    symlink("-work-app", projects.join("-work-app-tree")).unwrap();
    symlink(&own, projects.join("-work-app-other")).unwrap();
    symlink(
        format!("../-work-app/{CLAUDE_ID}.jsonl"),
        own.join("same.jsonl"),
    )
    .unwrap();
    assert_eq!(missing(&home), Vec::<String>::new());
    assert_eq!(home.discover().sessions.len(), 1);

    // Deeper than a listing goes, so nothing else would show it.
    std::fs::create_dir_all(own.join("nested")).unwrap();
    symlink("-work-app/nested", projects.join("-work-nested")).unwrap();
    assert_eq!(
        missing(&home),
        ["Claude Code: 1 link to files elsewhere not followed."]
    );
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_read_is_named_and_not_an_empty_one() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::populated();
    let set = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let closed = home.roots.claude_projects.join("-closed");
    std::fs::create_dir_all(&closed).unwrap();
    let day = home.roots.codex_home.join("sessions/2026/11/21");
    for path in [&closed, &day] {
        set(path, 0o000);
    }
    let discovery = home.discover();
    for path in [&closed, &day] {
        set(path, 0o755);
    }
    for tool in ["Claude Code", "Codex"] {
        let reason = format!("{tool}: 1 file or folder could not be read.");
        assert!(discovery.missing.contains(&reason), "{reason}");
    }
    assert!(discovery.truncated);
}

fn whole(home: &Home, limits: InventoryLimits) -> bool {
    discover(&home.roots, &limits, &SessionCancel::new())
        .sessions
        .into_iter()
        .find(|session| session.session_id == CLAUDE_ID)
        .expect("the fixture session")
        .whole
}

#[test]
fn a_session_is_whole_only_when_every_side_file_is_listed() {
    let home = Home::populated();
    assert!(whole(&home, InventoryLimits::default()));
    let limits = InventoryLimits {
        max_companion_files: 1,
        ..InventoryLimits::default()
    };
    assert!(!whole(&home, limits));
    let discovery = discover(&home.roots, &limits, &SessionCancel::new());
    assert!(discovery
        .reasons
        .iter()
        .any(|reason| reason.contains("no copy of it would be whole")));
    assert!(discovery.truncated);

    // Deeper than a bundle goes.
    let side = home
        .roots
        .claude_projects
        .join(Home::claude_folder(&home.present))
        .join(CLAUDE_ID);
    write(&side.join("a/b/c/last.txt"), b"fits");
    assert!(whole(&home, InventoryLimits::default()));
    std::fs::create_dir_all(side.join("a/b/c/d")).unwrap();
    assert!(whole(&home, InventoryLimits::default()));
    write(&side.join("a/b/c/d/deep.txt"), b"does not");
    assert!(!whole(&home, InventoryLimits::default()));
}

#[cfg(unix)]
#[test]
fn a_link_among_the_side_files_leaves_a_session_partial() {
    let home = Home::populated();
    let folder = home
        .roots
        .claude_projects
        .join(Home::claude_folder(&home.present));
    let link = folder.join(CLAUDE_ID).join("link.txt");
    std::os::unix::fs::symlink(home.root.join("outside.jsonl"), &link).unwrap();
    assert!(!whole(&home, InventoryLimits::default()));
    std::fs::remove_file(&link).unwrap();
    assert!(whole(&home, InventoryLimits::default()));

    // The side folder itself can be a link.
    let side = folder.join(CLAUDE_ID);
    let moved = home.root.join("moved");
    std::fs::rename(&side, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &side).unwrap();
    assert!(!whole(&home, InventoryLimits::default()));
}

#[test]
fn a_stopped_inventory_reads_nothing_more() {
    let home = Home::populated();
    let cancel = SessionCancel::new();
    cancel.cancel();
    let discovery = discover(&home.roots, &InventoryLimits::default(), &cancel);
    assert!(discovery.cancelled);
    assert!(discovery.sessions.is_empty());
}

#[test]
fn a_home_without_session_folders_is_empty_not_an_error() {
    let home = Home::empty();
    let inventory = project_inventory(&home.discover(), 1, &folder_state, &no_care());
    assert!(inventory.projects.is_empty());
    assert!(inventory
        .tools
        .iter()
        .all(|tool| !tool.present && tool.sessions == 0));
}

fn bytes_under(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = walkdir::WalkDir::new(root)
        .into_iter()
        .flatten()
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| {
            (
                super::relative_slash_path(root, entry.path()).unwrap(),
                std::fs::read(entry.path()).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

fn export_both(home: &Home, destination: &Path) -> Vec<ExportSession> {
    let sessions = export_of(&[
        home.session(AgentSessionTool::Claude, CLAUDE_ID),
        home.session(AgentSessionTool::Codex, CODEX_ID),
    ]);
    write_bundle(
        &sessions,
        destination,
        false,
        "9.9.9",
        &SessionCancel::new(),
    )
    .expect("the bundle is written");
    sessions
}

#[test]
fn export_then_import_round_trips_byte_for_byte() {
    let source = Home::populated();
    let out = tempfile::tempdir().unwrap();
    let bundle_path = out.path().join("s.neati-sessions");
    let sessions = export_both(&source, &bundle_path);

    let bundle = read_bundle(&bundle_path, &SessionCancel::new()).expect("the bundle verifies");
    assert_eq!(bundle.manifest.schema, SCHEMA);
    assert_eq!(bundle.manifest.neati_version, "9.9.9");
    let manifest_json = serde_json::to_value(&bundle.manifest).unwrap();
    let keys = |value: &serde_json::Value| {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(
        keys(&manifest_json),
        ["neati_version", "schema", "sessions"],
        "no machine or account field"
    );
    assert_eq!(
        keys(&manifest_json["sessions"][0]),
        ["files", "original_cwd", "session_id", "tool"]
    );

    let target = Home::empty();
    let report = import_bundle(
        &bundle,
        &target.roots,
        &[],
        &folder_state,
        &SessionCancel::new(),
    )
    .expect("the import succeeds");
    assert_eq!(report.written, 4);
    assert_eq!(report.sessions, 2);
    assert!(report.kept_existing.is_empty());
    assert_eq!(report.rewritten, 0);

    for session in &sessions {
        for file in &session.files {
            let imported = target.roots.tool_root(session.tool).join(&file.relative);
            assert_eq!(
                std::fs::read(&imported).expect("imported file"),
                std::fs::read(&file.path).expect("source file"),
                "{} is byte for byte",
                file.relative
            );
        }
    }
    // The imported sessions appear in the target's own inventory.
    let imported = target.discover();
    assert_eq!(imported.sessions.len(), 2);
}

#[test]
fn import_keeps_an_existing_file() {
    let source = Home::populated();
    let out = tempfile::tempdir().unwrap();
    let bundle_path = out.path().join("s.neati-sessions");
    export_both(&source, &bundle_path);
    let bundle = read_bundle(&bundle_path, &SessionCancel::new()).unwrap();

    let target = Home::empty();
    let existing = target.roots.codex_home.join(format!(
        "sessions/2026/11/21/rollout-2026-11-21T10-00-00-{CODEX_ID}.jsonl"
    ));
    write(&existing, b"the person's own copy\n");
    let report = import_bundle(
        &bundle,
        &target.roots,
        &[],
        &folder_state,
        &SessionCancel::new(),
    )
    .expect("the import succeeds");
    assert_eq!(
        std::fs::read(&existing).unwrap(),
        b"the person's own copy\n"
    );
    assert_eq!(report.kept_existing.len(), 1);
    assert!(report.kept_existing[0].starts_with("codex/sessions/"));
    assert_eq!(report.written, 3);

    // A second import writes nothing new and replaces nothing.
    let before = bytes_under(&target.root);
    let again = import_bundle(
        &bundle,
        &target.roots,
        &[],
        &folder_state,
        &SessionCancel::new(),
    )
    .expect("the second import succeeds");
    assert_eq!(again.written, 0);
    assert_eq!(again.kept_existing.len(), 4);
    assert_eq!(bytes_under(&target.root), before);
}

#[test]
fn export_never_replaces_a_file() {
    let source = Home::populated();
    let out = tempfile::tempdir().unwrap();
    let bundle_path = out.path().join("s.neati-sessions");
    write(&bundle_path, b"something else");
    let sessions = export_of(&[source.session(AgentSessionTool::Codex, CODEX_ID)]);
    let error = write_bundle(&sessions, &bundle_path, false, "1", &SessionCancel::new())
        .expect_err("an existing destination is refused");
    assert!(error.contains("never replaces"));
    assert_eq!(std::fs::read(&bundle_path).unwrap(), b"something else");
    assert_eq!(
        std::fs::read_dir(out.path()).unwrap().count(),
        1,
        "no partial file is left"
    );
}

#[test]
fn secret_findings_are_counts_and_refuse_without_permission() {
    let home = Home::empty();
    let present = home.present.to_str().unwrap().to_string();
    let claude = home
        .roots
        .claude_projects
        .join(Home::claude_folder(&home.present));
    let key = super::secrets::fake_token("sk-ant-", 32);
    write(
        &claude.join(format!("{CLAUDE_ID}.jsonl")),
        claude_session(
            CLAUDE_ID,
            &present,
            "deploy it",
            &format!(
                "export ANTHROPIC_API_KEY={key} {}",
                super::secrets::fake_token("ghp_", 36)
            ),
        )
        .as_bytes(),
    );
    let sessions = export_of(&[home.session(AgentSessionTool::Claude, CLAUDE_ID)]);
    let scan = scan_for_export(&sessions, &SessionCancel::new()).unwrap();
    assert_eq!(scan.secrets.count(SecretKind::AnthropicKey), 1);
    assert_eq!(scan.secrets.count(SecretKind::GithubToken), 1);
    let findings = serde_json::to_string(&scan.secrets.findings()).unwrap();
    assert!(!findings.contains(&key));

    let out = tempfile::tempdir().unwrap();
    let refused = out.path().join("refused.neati-sessions");
    let error = write_bundle(&sessions, &refused, false, "1", &SessionCancel::new())
        .expect_err("findings refuse the bundle");
    assert!(!error.contains(&key));
    assert!(!refused.exists());
    assert_eq!(
        std::fs::read_dir(out.path()).unwrap().count(),
        0,
        "no partial file is left"
    );

    let allowed = out.path().join("allowed.neati-sessions");
    let report = write_bundle(&sessions, &allowed, true, "1", &SessionCancel::new())
        .expect("allowed findings write the bundle");
    assert_eq!(report.secrets.count(SecretKind::AnthropicKey), 1);
    assert!(allowed.is_file());
}

/// Export and import go by one rule, so a bundle that was written opens.
#[test]
fn an_export_refuses_what_an_import_would_refuse() {
    let home = Home::empty();
    let folder = home.roots.claude_projects.join("-work-app");
    for id in ["legacy-1", "memory", "agent-a1b2"] {
        write(
            &folder.join(format!("{id}.jsonl")),
            claude_session(id, "/work/app", "hello", "").as_bytes(),
        );
    }
    let out = tempfile::tempdir().unwrap();
    for id in ["legacy-1", "memory"] {
        let sessions = export_of(&[home.session(AgentSessionTool::Claude, id)]);
        let path = out.path().join(format!("{id}.neati-sessions"));
        let error = write_bundle(&sessions, &path, false, "1", &SessionCancel::new())
            .expect_err("a name an import refuses");
        assert!(error.contains(id) && error.contains("could not be imported again"));
        assert!(scan_for_export(&sessions, &SessionCancel::new()).is_err());
    }
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);

    // Older versions wrote a subagent's transcript beside the sessions.
    let sessions = export_of(&[home.session(AgentSessionTool::Claude, "agent-a1b2")]);
    let path = out.path().join("agent.neati-sessions");
    write_bundle(&sessions, &path, false, "1", &SessionCancel::new()).unwrap();
    let bundle = read_bundle(&path, &SessionCancel::new()).unwrap();
    let target = Home::empty();
    let cancel = SessionCancel::new();
    let report = import_bundle(&bundle, &target.roots, &[], &folder_state, &cancel).unwrap();
    assert_eq!(report.written, 1);
}

#[test]
fn a_bundle_that_lists_more_than_an_import_reads_is_not_saved() {
    let home = Home::empty();
    let folder = home.roots.claude_projects.join("-work-app");
    write(
        &folder.join(format!("{CLAUDE_ID}.jsonl")),
        claude_session(CLAUDE_ID, "/work/app", "hello", "").as_bytes(),
    );
    let mut sessions = export_of(&[home.session(AgentSessionTool::Claude, CLAUDE_ID)]);
    // The recorded folder is the one field without a length of its own.
    sessions[0].original_cwd = Some(format!("/{}", "a".repeat(33 * 1024 * 1024)));
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("s.neati-sessions");
    let error = write_bundle(&sessions, &path, false, "1", &SessionCancel::new())
        .expect_err("a manifest an import would not read");
    assert!(error.contains("Export fewer"), "{error}");
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
}

/// Writes a zip with the given entries, for hostile bundles.
fn raw_bundle(path: &Path, manifest: &Manifest, entries: &[(&str, &[u8])]) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    for (name, bytes) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.start_file("manifest.json", options).unwrap();
    zip.write_all(&serde_json::to_vec(manifest).unwrap())
        .unwrap();
    zip.finish().unwrap();
}

fn one_file_manifest(tool: AgentSessionTool, id: &str, path: &str, bytes: &[u8]) -> Manifest {
    Manifest {
        schema: SCHEMA.to_string(),
        neati_version: "1".to_string(),
        sessions: vec![ManifestSession {
            tool,
            session_id: id.to_string(),
            original_cwd: Some("/somewhere".to_string()),
            files: vec![ManifestFile {
                path: path.to_string(),
                size: bytes.len() as u64,
                sha256: crate::hash::sha256_hex(bytes),
            }],
        }],
    }
}

#[test]
fn a_tampered_checksum_is_refused_before_anything_is_written() {
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("t.neati-sessions");
    let original = b"{\"type\":\"user\"}\n";
    let manifest = one_file_manifest(
        AgentSessionTool::Claude,
        CLAUDE_ID,
        &format!("-p/{CLAUDE_ID}.jsonl"),
        original,
    );
    let tampered = b"{\"type\":\"evil\"}\n";
    raw_bundle(
        &path,
        &manifest,
        &[(&format!("claude/-p/{CLAUDE_ID}.jsonl"), tampered)],
    );
    let error = read_bundle(&path, &SessionCancel::new()).expect_err("a changed file is refused");
    assert!(error.contains("checksum"), "{error}");

    // A size that disagrees with the manifest is refused the same way.
    let longer = b"{\"type\":\"user\"}\n\n";
    raw_bundle(
        &path,
        &manifest,
        &[(&format!("claude/-p/{CLAUDE_ID}.jsonl"), longer)],
    );
    assert!(read_bundle(&path, &SessionCancel::new()).is_err());
}

#[test]
fn traversal_absolute_paths_and_unlisted_entries_are_refused() {
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("t.neati-sessions");
    let bytes = b"{}\n";
    for hostile in [
        format!("../{CLAUDE_ID}.jsonl"),
        format!("-p/../../{CLAUDE_ID}.jsonl"),
        format!("/etc/{CLAUDE_ID}.jsonl"),
        format!("-p\\..\\{CLAUDE_ID}.jsonl"),
        format!("./-p/{CLAUDE_ID}.jsonl"),
        format!("C:/-p/{CLAUDE_ID}.jsonl"),
        "-p/other-session.jsonl".to_string(),
    ] {
        let manifest = one_file_manifest(AgentSessionTool::Claude, CLAUDE_ID, &hostile, bytes);
        raw_bundle(&path, &manifest, &[(&format!("claude/{hostile}"), bytes)]);
        let error =
            read_bundle(&path, &SessionCancel::new()).expect_err("a hostile path is refused");
        assert!(error.contains("unsafe path"), "{hostile}: {error}");
    }
    let codex = one_file_manifest(AgentSessionTool::Codex, CODEX_ID, "config.toml", bytes);
    raw_bundle(&path, &codex, &[("codex/config.toml", bytes)]);
    assert!(
        read_bundle(&path, &SessionCancel::new()).is_err(),
        "only session folders are written"
    );

    let good_path = format!("-p/{CLAUDE_ID}.jsonl");
    let manifest = one_file_manifest(AgentSessionTool::Claude, CLAUDE_ID, &good_path, bytes);
    raw_bundle(
        &path,
        &manifest,
        &[
            (&format!("claude/{good_path}"), bytes),
            ("claude/-p/extra.jsonl", bytes),
        ],
    );
    let error =
        read_bundle(&path, &SessionCancel::new()).expect_err("an unlisted entry is refused");
    assert!(error.contains("does not list"), "{error}");

    let mut other_schema = manifest.clone();
    other_schema.schema = "neati.sessions/2".to_string();
    raw_bundle(
        &path,
        &other_schema,
        &[(&format!("claude/{good_path}"), bytes)],
    );
    assert!(read_bundle(&path, &SessionCancel::new()).is_err());

    write(&path, b"not a zip");
    assert!(read_bundle(&path, &SessionCancel::new()).is_err());
}

#[test]
fn a_link_entry_is_refused() {
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("t.neati-sessions");
    let good_path = format!("-p/{CLAUDE_ID}.jsonl");
    let manifest = one_file_manifest(
        AgentSessionTool::Claude,
        CLAUDE_ID,
        &good_path,
        b"/etc/passwd",
    );
    let file = std::fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    zip.add_symlink(
        format!("claude/{good_path}"),
        "/etc/passwd",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(&serde_json::to_vec(&manifest).unwrap())
        .unwrap();
    zip.finish().unwrap();
    let error = read_bundle(&path, &SessionCancel::new()).expect_err("a link entry is refused");
    assert!(error.contains("link"), "{error}");
}

#[cfg(unix)]
#[test]
fn import_never_writes_through_a_linked_session_folder() {
    let source = Home::populated();
    let out = tempfile::tempdir().unwrap();
    let bundle_path = out.path().join("s.neati-sessions");
    export_both(&source, &bundle_path);
    let bundle = read_bundle(&bundle_path, &SessionCancel::new()).unwrap();

    let target = Home::empty();
    let elsewhere = target.root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::create_dir_all(target.roots.claude_projects.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &target.roots.claude_projects).unwrap();
    let error = import_bundle(
        &bundle,
        &target.roots,
        &[],
        &folder_state,
        &SessionCancel::new(),
    )
    .expect_err("a linked session folder is refused");
    assert!(error.contains("link"), "{error}");
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}

#[test]
fn a_remap_moves_claude_sessions_and_rewrites_only_cwd_fields() {
    let source = Home::empty();
    let old = source.missing.to_str().unwrap().to_string();
    let claude = source
        .roots
        .claude_projects
        .join(Home::claude_folder(&source.missing));
    let main = claude_session(CLAUDE_ID, &old, &format!("Look at {old}/README"), "");
    write(&claude.join(format!("{CLAUDE_ID}.jsonl")), main.as_bytes());
    write(
        &claude
            .join(CLAUDE_ID)
            .join("subagents")
            .join("agent-a1.jsonl"),
        claude_session("agent-a1", &format!("{old}/sub"), "sub task", "").as_bytes(),
    );
    write(
        &claude.join(CLAUDE_ID).join("tool-results").join("r1.txt"),
        old.as_bytes(),
    );
    let out = tempfile::tempdir().unwrap();
    let bundle_path = out.path().join("s.neati-sessions");
    let sessions = export_of(&[source.session(AgentSessionTool::Claude, CLAUDE_ID)]);
    write_bundle(&sessions, &bundle_path, false, "1", &SessionCancel::new()).unwrap();
    let bundle = read_bundle(&bundle_path, &SessionCancel::new()).unwrap();

    let target = Home::empty();
    let new = target.present.to_str().unwrap().to_string();
    // The old folder must be missing here and the new one present.
    let refused = import_bundle(
        &bundle,
        &target.roots,
        &[SessionRemap {
            from: old.clone(),
            to: target.root.join("nope").to_string_lossy().into_owned(),
        }],
        &folder_state,
        &SessionCancel::new(),
    );
    assert!(refused.is_err());
    assert!(import_bundle(
        &bundle,
        &target.roots,
        &[SessionRemap {
            from: "/never/recorded".into(),
            to: new.clone()
        }],
        &folder_state,
        &SessionCancel::new(),
    )
    .is_err());
    assert!(
        !target.roots.claude_projects.exists(),
        "a refused remap writes nothing"
    );

    let report = import_bundle(
        &bundle,
        &target.roots,
        &[SessionRemap {
            from: format!("{old}/"),
            to: new.clone(),
        }],
        &folder_state,
        &SessionCancel::new(),
    )
    .expect("the remapped import succeeds");
    assert_eq!(report.written, 3);
    assert_eq!(report.rewritten, 2, "both JSONL files had cwd fields");

    let folder = target
        .roots
        .claude_projects
        .join(Home::claude_folder(&target.present));
    let imported = std::fs::read_to_string(folder.join(format!("{CLAUDE_ID}.jsonl"))).unwrap();
    assert_eq!(
        imported,
        main.replace(&format!("\"cwd\":\"{old}\""), &format!("\"cwd\":\"{new}\"")),
        "only cwd fields change; the prompt that names the old folder stays"
    );
    assert!(imported.contains(&format!("Look at {old}/README")));
    let sub =
        std::fs::read_to_string(folder.join(CLAUDE_ID).join("subagents/agent-a1.jsonl")).unwrap();
    assert!(sub.contains(&format!("\"cwd\":\"{new}/sub\"")));
    assert_eq!(
        std::fs::read_to_string(folder.join(CLAUDE_ID).join("tool-results/r1.txt")).unwrap(),
        old,
        "non-JSONL files are copied as they were"
    );
    // The moved session is listed under its new project.
    let inventory = project_inventory(&target.discover(), 1, &folder_state, &no_care());
    assert_eq!(inventory.projects.len(), 1);
    assert_eq!(inventory.projects[0].cwd.as_deref(), Some(new.as_str()));
    assert_eq!(inventory.projects[0].folder, ProjectFolderState::Present);
}

/// Two projects, one inside the other, each with a new folder of its own.
#[test]
fn moved_folders_mean_the_same_in_any_order() {
    const OTHER_ID: &str = "0b5c7e2a-3333-4c3e-9a1b-2c3d4e5f6a7b";
    let source = Home::empty();
    for (id, cwd) in [(CLAUDE_ID, "/old"), (OTHER_ID, "/old/app")] {
        let folder = super::remap::claude_project_folder(cwd).unwrap();
        let path = source.roots.claude_projects.join(folder);
        write(
            &path.join(format!("{id}.jsonl")),
            claude_session(id, cwd, "hello", "").as_bytes(),
        );
    }
    let out = tempfile::tempdir().unwrap();
    let bundle_path = out.path().join("s.neati-sessions");
    let cancel = SessionCancel::new();
    let sessions = export_of(&source.discover().sessions);
    write_bundle(&sessions, &bundle_path, false, "1", &cancel).unwrap();
    let bundle = read_bundle(&bundle_path, &cancel).unwrap();

    for inner_first in [false, true] {
        let target = Home::empty();
        let [new, other] = ["new", "other"].map(|name| {
            let folder = target.root.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            folder.to_str().unwrap().to_string()
        });
        let mut remaps = vec![
            SessionRemap {
                from: "/old".into(),
                to: new.clone(),
            },
            SessionRemap {
                from: "/old/app".into(),
                to: other.clone(),
            },
        ];
        if inner_first {
            remaps.reverse();
        }
        import_bundle(&bundle, &target.roots, &remaps, &folder_state, &cancel).unwrap();
        let moved = target.session(AgentSessionTool::Claude, OTHER_ID);
        assert_eq!(moved.cwd.as_deref(), Some(other.as_str()));
        assert_eq!(
            moved.claude_folder,
            super::remap::claude_project_folder(&other)
        );
        let outer = target.session(AgentSessionTool::Claude, CLAUDE_ID);
        assert_eq!(outer.cwd.as_deref(), Some(new.as_str()));
    }
}

/// Bundles that neati 0.3.175 made of a large history can lack the folder of
/// a session. Its own records still name it.
#[test]
fn a_bundle_without_a_project_folder_takes_it_from_the_session() {
    const OTHER_ID: &str = "0b5c7e2a-3333-4c3e-9a1b-2c3d4e5f6a7b";
    let source = Home::empty();
    let old = source.missing.to_str().unwrap().to_string();
    let claude = source
        .roots
        .claude_projects
        .join(Home::claude_folder(&source.missing));
    // A long first record names no folder yet.
    let long = format!(
        "{{\"type\":\"mode\",\"note\":\"{}\"}}\n",
        "x".repeat(300_000)
    );
    write(
        &claude.join(format!("{CLAUDE_ID}.jsonl")),
        (long + &claude_session(CLAUDE_ID, &old, "hello", "")).as_bytes(),
    );
    // This one never says where it was, but something beside it does.
    write(
        &claude.join(format!("{OTHER_ID}.jsonl")),
        b"{\"type\":\"mode\"}\n",
    );
    write(
        &claude.join(OTHER_ID).join("subagents/agent-a1.jsonl"),
        claude_session("agent-a1", &old, "sub task", "").as_bytes(),
    );
    write(
        &source
            .roots
            .codex_home
            .join(format!("sessions/2026/11/21/rollout-{CODEX_ID}.jsonl")),
        codex_session(CODEX_ID, &old, "hello").as_bytes(),
    );
    let mut sessions = export_of(&source.discover().sessions);
    for session in &mut sessions {
        session.original_cwd = None;
    }
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("s.neati-sessions");
    let cancel = SessionCancel::new();
    write_bundle(&sessions, &path, false, "0.3.175", &cancel).unwrap();
    let mut bundle = read_bundle(&path, &cancel).unwrap();
    let stopped = SessionCancel::new();
    stopped.cancel();
    assert!(bundle.fill_folders(&stopped).is_err());
    bundle.fill_folders(&cancel).unwrap();
    let folder_of = |id: &str| {
        let mut sessions = bundle.manifest.sessions.iter();
        let session = sessions.find(|session| session.session_id == id);
        session.expect("a session").original_cwd.clone()
    };
    assert_eq!(folder_of(CLAUDE_ID), Some(old.clone()));
    assert_eq!(folder_of(CODEX_ID), Some(old.clone()));
    assert_eq!(folder_of(OTHER_ID), None);

    let target = Home::empty();
    let new = target.present.to_str().unwrap().to_string();
    let remaps = [SessionRemap {
        from: old,
        to: new.clone(),
    }];
    import_bundle(&bundle, &target.roots, &remaps, &folder_state, &cancel).unwrap();
    let moved = target.session(AgentSessionTool::Claude, CLAUDE_ID);
    assert_eq!(moved.cwd.as_deref(), Some(new.as_str()));
    assert_eq!(
        moved.claude_folder,
        Some(Home::claude_folder(&target.present))
    );
    let codex = target.session(AgentSessionTool::Codex, CODEX_ID);
    assert_eq!(codex.cwd.as_deref(), Some(new.as_str()));
    // It stays in the folder it was in, so nothing in it may say otherwise.
    let unknown = source.session(AgentSessionTool::Claude, OTHER_ID);
    for file in &unknown.files {
        assert_eq!(
            std::fs::read(target.roots.claude_projects.join(&file.relative)).unwrap(),
            std::fs::read(&file.path).unwrap()
        );
    }
}

#[test]
fn a_copy_keeps_the_name_it_was_listed_with() {
    use super::kept::{Kept, KeptCopies};
    let home = Home::populated();
    let copies = KeptCopies::new(home.root.join("neati").join("kept"));
    let cancel = SessionCancel::new();
    let mut session = home.session(AgentSessionTool::Claude, CLAUDE_ID);
    let keep = |session: &DiscoveredSession| copies.keep(session, 1, "1", &cancel).unwrap();
    assert!(matches!(keep(&session), Kept::Written { .. }));
    // The same files, found by a look that did not learn their title.
    session.title = None;
    session.cwd = None;
    assert_eq!(keep(&session), Kept::AlreadyCurrent);
    let listed = copies.list(&[], &home.roots);
    assert_eq!(listed.len(), 1);
    assert_eq!(
        listed[0].title.as_deref(),
        Some("Fix the flaky parser test")
    );
    assert_eq!(listed[0].cwd.as_deref(), home.present.to_str());
}

/// Codex moves a session that is archived, and back. Its name stays.
#[test]
fn a_session_that_codex_moved_still_has_its_copy_and_is_not_gone() {
    use super::kept::{Kept, KeptCopies};
    use crate::models::KeptCopyState::Current;
    let name = format!("rollout-2026-11-21T10-00-00-{CODEX_ID}.jsonl");
    let day = format!("sessions/2026/11/21/{name}");
    let archive = format!("archived_sessions/{name}");
    for (kept_at, moved_to) in [(&day, &archive), (&archive, &day)] {
        let home = Home::populated();
        let file = |relative: &str| home.roots.codex_home.join(relative);
        let find = || home.session(AgentSessionTool::Codex, CODEX_ID);
        std::fs::create_dir_all(file("archived_sessions")).unwrap();
        std::fs::rename(file(&day), file(kept_at)).unwrap();
        let copies = KeptCopies::new(home.root.join("neati").join("kept"));
        let cancel = SessionCancel::new();
        copies.keep(&find(), 1, "1", &cancel).unwrap();
        let present =
            |sessions: &[DiscoveredSession]| copies.list(sessions, &home.roots)[0].original_present;

        std::fs::rename(file(kept_at), file(moved_to)).unwrap();
        assert!(present(&home.discover().sessions), "{moved_to}");
        assert!(present(&[]), "a list can leave it out: {moved_to}");
        assert_eq!(copies.states()(&find()), Some(Current), "{moved_to}");
        let proven = copies.proven(&find(), &cancel).unwrap();
        assert_eq!(proven.map(|(state, _)| state), Some(Current), "{moved_to}");
        let again = copies.keep(&find(), 2, "1", &cancel).unwrap();
        assert_eq!(again, Kept::AlreadyCurrent, "{moved_to}");
        assert_eq!(copies.list(&[], &home.roots).len(), 1, "{moved_to}");

        std::fs::remove_file(file(moved_to)).unwrap();
        assert!(!present(&home.discover().sessions), "{moved_to}");
    }
}

/// A project that moved took its sessions along.
#[test]
fn a_session_in_another_projects_folder_still_has_its_copy_and_is_not_gone() {
    use super::kept::{Kept, KeptCopies};
    use crate::models::KeptCopyState::{Current, Older};
    let home = Home::populated();
    let copies = KeptCopies::new(home.root.join("neati").join("kept"));
    let cancel = SessionCancel::new();
    let find = || home.session(AgentSessionTool::Claude, CLAUDE_ID);
    let proven = || {
        copies
            .proven(&find(), &cancel)
            .unwrap()
            .map(|(state, _)| state)
    };
    assert!(find().files.len() > 1, "its side files move along");
    copies.keep(&find(), 1, "1", &cancel).unwrap();
    let old = home
        .roots
        .claude_projects
        .join(Home::claude_folder(&home.present));
    let new = home.roots.claude_projects.join("-somewhere-else");
    std::fs::rename(&old, &new).unwrap();
    let original_present =
        || copies.list(&home.discover().sessions, &home.roots)[0].original_present;
    assert!(original_present());
    assert_eq!(proven(), Some(Current));
    let again = copies.keep(&find(), 2, "1", &cancel).unwrap();
    assert_eq!(again, Kept::AlreadyCurrent);
    assert_eq!(copies.list(&[], &home.roots).len(), 1);

    let file = new.join(format!("{CLAUDE_ID}.jsonl"));
    let more = [std::fs::read(&file).unwrap(), b"{}\n".to_vec()].concat();
    std::fs::write(&file, more).unwrap();
    assert_eq!(copies.states()(&find()), Some(Older));
    assert_eq!(proven(), Some(Older));
    std::fs::remove_file(&file).unwrap();
    assert!(!original_present());
}

#[test]
fn a_stopped_export_leaves_no_file() {
    let home = Home::populated();
    let sessions = export_of(&[home.session(AgentSessionTool::Codex, CODEX_ID)]);
    let out = tempfile::tempdir().unwrap();
    let cancel = SessionCancel::new();
    cancel.cancel();
    assert!(write_bundle(
        &sessions,
        &out.path().join("x.neati-sessions"),
        false,
        "1",
        &cancel
    )
    .is_err());
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
}

#[test]
fn recent_working_directories_count_sessions_per_folder() {
    let home = Home::populated();
    let environment =
        neati_platform::PlatformEnvironment::simulated(neati_platform::PathFlavor::current())
            .with_home(&home.root);
    let folders = super::recent_working_directories(&environment);
    // Both the present and the missing project are named; existence is the
    // suggestion's concern, not this reader's.
    assert!(folders
        .iter()
        .any(|(path, count)| path == &home.present && *count >= 1));
    assert!(folders.iter().any(|(path, _)| path == &home.missing));
    assert!(folders.iter().all(|(path, _)| path.is_absolute()));

    let empty = Home::empty();
    let environment =
        neati_platform::PlatformEnvironment::simulated(neati_platform::PathFlavor::current())
            .with_home(&empty.root);
    assert!(super::recent_working_directories(&environment).is_empty());
}

/// A project's `memory` folder sits beside its sessions, and later sessions
/// read it as the person's own notes.
#[test]
fn a_bundle_brings_only_sessions_named_as_claude_names_them() {
    let validate = |id: &str| {
        let path = format!("-Users-me-app/{id}.jsonl");
        let mut manifest = one_file_manifest(AgentSessionTool::Claude, id, &path, b"{}");
        let side = ManifestFile {
            path: format!("-Users-me-app/{id}/MEMORY.md"),
            ..manifest.sessions[0].files[0].clone()
        };
        manifest.sessions[0].files.push(side);
        super::bundle::validate_manifest(&manifest)
    };
    assert_eq!(validate(CLAUDE_ID), Ok(()));
    // A subagent's old transcript is one file and brings no folder.
    for id in [
        "memory",
        "",
        "deadbeef-0000-4000-8000",
        "../memory",
        "agent-a1b2",
        "agent-",
        "agent-../memory",
    ] {
        assert!(validate(id).is_err(), "{id} was accepted");
    }
}

/// Reading a bundle must not contact a machine that the bundle names.
#[test]
fn a_recorded_network_folder_is_never_checked() {
    assert!(super::folder_may_be_checked("/Users/me/network"));
    for path in [
        "/net/host/x",
        "/NET/host/x",
        "/network/Servers/x",
        "/usr/../net/host",
        "relative",
        #[cfg(windows)]
        r"\\host\share",
    ] {
        assert!(
            !super::folder_may_be_checked(path),
            "{path} would be checked"
        );
    }
}

#[test]
fn a_bundle_states_a_plain_version_and_a_size_that_fits() {
    let path = format!("-Users-me-app/{CLAUDE_ID}.jsonl");
    let good = one_file_manifest(AgentSessionTool::Claude, CLAUDE_ID, &path, b"{}");
    assert_eq!(super::bundle::validate_manifest(&good), Ok(()));

    for version in ["", "1.0\u{1b}[2J", "1.0\nVerified"] {
        let mut manifest = good.clone();
        manifest.neati_version = version.into();
        assert!(super::bundle::validate_manifest(&manifest).is_err());
    }
    let mut manifest = good.clone();
    manifest.sessions[0].files[0].size = u64::MAX;
    assert!(super::bundle::validate_manifest(&manifest).is_err());
    let mut manifest = good;
    manifest.schema = "other\u{1b}[2J".into();
    let error = super::bundle::validate_manifest(&manifest).unwrap_err();
    assert!(!error.contains('\u{1b}'));
}

/// The folder decides which project's history the files join.
#[test]
fn a_session_going_into_another_projects_folder_is_named() {
    let named = |folder: &str, cwd: Option<&str>| {
        let path = format!("{folder}/{CLAUDE_ID}.jsonl");
        let mut manifest = one_file_manifest(AgentSessionTool::Claude, CLAUDE_ID, &path, b"{}");
        manifest.sessions[0].original_cwd = cwd.map(str::to_string);
        super::bundle::other_folder(&manifest.sessions[0])
    };
    assert_eq!(named("-Users-me-app", Some("/Users/me/app")), None);
    assert_eq!(named("-Users-me-app", Some("/Users/me/app/web")), None);
    let bank = Some("-Users-me-bank".to_string());
    assert_eq!(named("-Users-me-bank", Some("/Users/me/app")), bank);
    assert_eq!(named("-Users-me-bank", None), bank);
}
