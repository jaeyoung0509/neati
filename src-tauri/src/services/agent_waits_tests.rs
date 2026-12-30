use super::*;
use crate::models::{NeatiSettings, PlatformCapabilities, PlatformKind};
use neati_core::domain::agent_waits::Signal;

struct States(PlatformCapabilities);

impl PlatformCapabilitiesProvider for States {
    fn capabilities(&self) -> PlatformCapabilities {
        self.0.clone()
    }
}

#[derive(Default)]
struct Heard {
    changes: Mutex<u32>,
    notes: Mutex<Vec<(String, String)>>,
}

impl WaitAnnouncer for Heard {
    fn changed(&self) {
        *self.changes.lock().unwrap() += 1;
    }

    fn notify(&self, title: &str, body: &str) {
        self.notes
            .lock()
            .unwrap()
            .push((title.to_string(), body.to_string()));
    }
}

fn waits(home: &Path, capabilities: PlatformCapabilities, program: &str) -> AgentWaits {
    AgentWaits::new(
        Arc::new(
            PlatformEnvironment::simulated(neati_platform::path_algebra::PathFlavor::Posix)
                .with_home(home.to_str().unwrap()),
        ),
        Arc::new(States(capabilities)),
        Arc::new(SettingsAuthority::new(NeatiSettings::default())),
        Some(PathBuf::from(program)),
    )
}

fn message(cwd: &Path, signal: Signal) -> AgentMessage {
    AgentMessage {
        tool_id: "claude".into(),
        session_id: "s1".into(),
        signal,
        cwd: Some(cwd.display().to_string()),
        transcript: None,
        pid: Some(std::process::id()),
    }
}

#[test]
fn a_waiting_agent_is_listed_with_its_project_and_announced_only_when_wanted() {
    let home = tempfile::tempdir().unwrap();
    let project = home.path().join("shop");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    let waits = waits(home.path(), PlatformCapabilities::macos(), "/x");
    let heard = Arc::new(Heard::default());
    assert!(waits.announcer.set(heard.clone()).is_ok());

    waits.hear(message(&project, Signal::Approval), 100);

    let listed = waits.current_at(101);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].tool_name, "Claude Code");
    assert_eq!(listed[0].project, "shop");
    assert_eq!(listed[0].kind, WaitKind::Approval);
    assert_eq!(*heard.changes.lock().unwrap(), 1);
    assert!(heard.notes.lock().unwrap().is_empty(), "off by default");

    let mut settings = waits.settings.snapshot().unwrap();
    settings.agent_notifications.enabled = true;
    waits.settings.replace(settings.clone()).unwrap();
    waits.hear(message(&project, Signal::Input), 110);
    settings.agent_notifications.hide_project_basename = true;
    waits.settings.replace(settings.clone()).unwrap();
    waits.hear(message(&project, Signal::Approval), 120);
    settings.agent_notifications.notify_on_approval_or_input = false;
    waits.settings.replace(settings).unwrap();
    waits.hear(message(&project, Signal::Input), 130);

    let title = "Claude Code".to_string();
    assert_eq!(
        *heard.notes.lock().unwrap(),
        [
            (title.clone(), "Has a question in shop.".to_string()),
            (title, "Needs your permission in a project.".to_string()),
        ]
    );
}

#[test]
fn a_worktree_is_named_with_its_repository() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path().canonicalize().unwrap();
    let main = home.join("shop");
    let tree = home.join("login-fix");
    let record = main.join(".git/worktrees/login-fix");
    std::fs::create_dir_all(&record).unwrap();
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::write(main.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(record.join("HEAD"), "ref: refs/heads/fix\n").unwrap();
    std::fs::write(tree.join(".git"), format!("gitdir: {}\n", record.display())).unwrap();
    std::fs::write(
        record.join("gitdir"),
        format!("{}\n", tree.join(".git").display()),
    )
    .unwrap();
    let environment =
        PlatformEnvironment::simulated(neati_platform::path_algebra::PathFlavor::Posix)
            .with_home(home.to_str().unwrap());

    assert_eq!(
        project_name(&tree, &environment).as_deref(),
        Some("shop · login-fix")
    );
    assert_eq!(project_name(&main, &environment).as_deref(), Some("shop"));
}

#[test]
fn a_wait_ends_with_its_process_and_with_a_newer_transcript() {
    let home = tempfile::tempdir().unwrap();
    let transcript = home.path().join("s1.jsonl");
    let facts = |pid, transcript| Facts {
        project: "shop".into(),
        transcript,
        pid,
    };
    let mut ended = std::process::Command::new("true").spawn().unwrap();
    ended.wait().unwrap();
    assert!(look(&facts(Some(ended.id()), None)).gone);
    assert!(!look(&facts(Some(std::process::id()), None)).gone);
    assert!(!look(&facts(None, None)).gone, "unknown is not gone");

    assert_eq!(
        look(&facts(None, Some(transcript.clone()))).last_activity,
        None
    );
    std::fs::write(&transcript, "x").unwrap();
    assert!(look(&facts(None, Some(transcript))).last_activity.is_some());
}

#[test]
fn only_an_installed_neati_connects() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".claude")).unwrap();
    let built = waits(
        home.path(),
        PlatformCapabilities::macos(),
        "/src/target/debug/Neati",
    );
    assert!(built.connect("claude").is_err());
    assert!(!home.path().join(".claude/settings.json").exists());

    let installed = waits(
        home.path(),
        PlatformCapabilities::macos(),
        "/Applications/neati.app/Contents/MacOS/Neati",
    );
    installed.connect("claude").unwrap();
    let connected = |waits: &AgentWaits| {
        waits
            .integrations()
            .unwrap()
            .into_iter()
            .any(|tool| tool.tool_id == "claude" && tool.integration_active)
    };
    assert!(connected(&installed));
    installed.disconnect("claude").unwrap();
    assert!(!connected(&installed));
    assert!(installed.connect("cursor").is_err());
}

#[test]
fn an_unsupported_platform_changes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let waits = waits(
        home.path(),
        PlatformCapabilities::unsupported(PlatformKind::Linux),
        "/Applications/neati.app/Contents/MacOS/Neati",
    );
    for error in [
        waits.integrations().err(),
        waits.connect("codex").err(),
        waits.disconnect("codex").err(),
    ] {
        assert!(error.unwrap().contains("AiIntegrations"));
    }
}

#[test]
fn a_hook_reaches_the_list_through_the_socket() {
    let home = tempfile::tempdir().unwrap();
    let socket = home.path().join(crate::agent_waits::SOCKET_FILE_NAME);
    let waits = Arc::new(waits(home.path(), PlatformCapabilities::macos(), "/x"));
    waits.listen(&socket, Arc::new(Heard::default()));
    let sent = serde_json::to_vec(&message(home.path(), Signal::Approval)).unwrap();
    neati_platform::local_events::send(&socket, b"not a message").unwrap();
    neati_platform::local_events::send(&socket, &sent).unwrap();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while waits.current().is_empty() {
        assert!(
            std::time::Instant::now() < deadline,
            "the message never arrived"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}
