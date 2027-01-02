use super::*;
use crate::power::MockPowerSource;
use std::sync::atomic::AtomicBool;

struct TestAssertionProvider {
    should_fail: AtomicBool,
}

impl TestAssertionProvider {
    fn new(should_fail: bool) -> Self {
        Self {
            should_fail: AtomicBool::new(should_fail),
        }
    }

    fn set_should_fail(&self, fail: bool) {
        self.should_fail.store(fail, Ordering::SeqCst);
    }
}

impl PowerAssertionProvider for TestAssertionProvider {
    fn acquire(&self, behavior: AwakeBehavior, reason: &str) -> Result<PowerAssertion, NeatiError> {
        if self.should_fail.load(Ordering::SeqCst) {
            Err(NeatiError::Io("Mock assertion acquisition failed".into()))
        } else {
            let _ = reason;
            Ok(PowerAssertion::mock(behavior))
        }
    }
}

#[test]
fn power_condition_eligibility_and_rule_status() {
    let power_mock = Arc::new(MockPowerSource::new(PowerSourceType::Battery));
    let assertion_mock = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(power_mock.clone(), assertion_mock);

    let rule_ac_only = AwakeRule {
        id: "rule.test_ac".to_string(),
        app_name: "NonExistentApp123".to_string(),
        executable_pattern: "non_existent_process_xyz".to_string(),
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::AcPowerOnly,
        enabled: true,
    };
    manager
        .set_rules(vec![rule_ac_only])
        .expect("rules within limit");
    let state = manager.get_state();

    assert!(!state.is_active);
    assert_eq!(state.rule_evaluations.len(), 1);
    assert_eq!(
        state.rule_evaluations[0].status,
        AwakeRuleStatus::WaitingProcess
    );
    assert!(!state.rule_evaluations[0].is_power_eligible);
}

#[test]
fn native_failure_sets_last_error_and_subsequent_success_clears_it() {
    let power_mock = Arc::new(MockPowerSource::new(PowerSourceType::Ac));
    let assertion_mock = Arc::new(TestAssertionProvider::new(true)); // Initially fails
    let manager = KeepAwakeManager::with_providers(power_mock, assertion_mock.clone());

    // Attempt manual keep awake with failing assertion provider
    let res = manager.set_manual(Some(1800), AwakeBehavior::PreventSystemSleep);
    assert!(res.is_err());

    let state = manager.get_state();
    assert!(!state.is_active);
    assert_eq!(state.manual_expires_at, None);
    assert_eq!(state.trigger, None);
    assert!(state.last_error.is_some());
    assert!(state
        .last_error
        .as_ref()
        .unwrap()
        .contains("Mock assertion acquisition failed"));

    // Now fix provider and retry
    assertion_mock.set_should_fail(false);
    let res2 = manager.set_manual(Some(1800), AwakeBehavior::PreventSystemSleep);
    assert!(res2.is_ok());

    let state2 = manager.get_state();
    assert!(state2.is_active);
    assert!(state2.last_error.is_none());
}

#[test]
fn manual_override_and_expiration_lifecycle() {
    let power_mock = Arc::new(MockPowerSource::new(PowerSourceType::Ac));
    let assertion_mock = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(power_mock, assertion_mock);

    // Manual indefinite
    manager
        .set_manual(None, AwakeBehavior::KeepDisplayAwake)
        .unwrap();
    let state = manager.get_state();
    assert!(state.is_active);
    assert_eq!(state.behavior, Some(AwakeBehavior::KeepDisplayAwake));
    assert_eq!(state.trigger, Some(AwakeTrigger::Manual));

    // Disable manual
    manager.disable_manual();
    let state2 = manager.get_state();
    assert!(!state2.is_active);
    assert!(state2.behavior.is_none());
}

#[test]
fn multi_rule_evaluation_and_priority() {
    let power_mock = Arc::new(MockPowerSource::new(PowerSourceType::Ac));
    let assertion_mock = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(power_mock, assertion_mock);

    let rule1 = AwakeRule {
        id: "rule.1".to_string(),
        app_name: "App 1".to_string(),
        executable_pattern: "non_existent_111".to_string(),
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::AcPowerOnly,
        enabled: true,
    };

    let rule2 = AwakeRule {
        id: "rule.2".to_string(),
        app_name: "App 2".to_string(),
        executable_pattern: "non_existent_222".to_string(),
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::KeepDisplayAwake,
        power_condition: PowerCondition::Always,
        enabled: false,
    };

    manager
        .set_rules(vec![rule1, rule2])
        .expect("rules within limit");
    let state = manager.get_state();

    assert_eq!(state.rule_evaluations.len(), 2);
    assert_eq!(
        state.rule_evaluations[0].status,
        AwakeRuleStatus::WaitingProcess
    );
    assert_eq!(state.rule_evaluations[1].status, AwakeRuleStatus::Disabled);
    assert_eq!(state.active_rules_count, 1);
    assert_eq!(state.active_rule_id, None);
}

#[test]
fn get_state_is_pure_in_memory_read_without_provider_calls() {
    let power_mock = Arc::new(MockPowerSource::new(PowerSourceType::Ac));
    let assertion_mock = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(power_mock.clone(), assertion_mock);

    // evaluate once
    manager.evaluate();
    let calls_after_eval = power_mock.query_count();
    assert!(calls_after_eval >= 1);

    // multiple get_state calls must NOT invoke the power source provider or re-scan processes
    for _ in 0..10 {
        let _ = manager.get_state();
    }

    assert_eq!(
        power_mock.query_count(),
        calls_after_eval,
        "get_state must be a pure in-memory read without invoking power source query or process enumeration"
    );
}

#[test]
fn control_center_assertion_honors_power_and_releases_on_session_exit() {
    use std::sync::atomic::AtomicBool;
    let power = Arc::new(MockPowerSource::new(PowerSourceType::Battery));
    let assertion = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(power.clone(), assertion);
    manager.set_session_validator(|| true);
    manager.set_control_center_session_awake(true, true);
    assert!(
        !manager.get_state().is_active,
        "AC-only must fail closed on battery"
    );
    let plugged_in = Arc::new(MockPowerSource::new(PowerSourceType::Ac));
    let assertion = Arc::new(TestAssertionProvider::new(false));
    let plugged_in_manager = KeepAwakeManager::with_providers(plugged_in, assertion);
    let session_alive = Arc::new(AtomicBool::new(true));
    let session_alive_clone = session_alive.clone();
    plugged_in_manager.set_session_validator(move || session_alive_clone.load(Ordering::SeqCst));
    plugged_in_manager.set_control_center_session_awake(true, true);
    assert!(plugged_in_manager.get_state().is_active);
    assert_eq!(
        plugged_in_manager.get_state().active_rule_id.as_deref(),
        Some("ai-control.verified-session")
    );
    plugged_in_manager.set_control_center_session_awake(false, true);
    assert!(
        !plugged_in_manager.get_state().is_active,
        "assertion must release when policy is disabled"
    );
}

#[test]
fn control_center_policy_lifecycle_persists_across_session_starts_and_stops() {
    use std::sync::atomic::AtomicBool;
    let plugged_in = Arc::new(MockPowerSource::new(PowerSourceType::Ac));
    let assertion = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(plugged_in, assertion);

    let session_alive = Arc::new(AtomicBool::new(false));
    let session_alive_clone = session_alive.clone();
    manager.set_session_validator(move || session_alive_clone.load(Ordering::SeqCst));

    // 1. Enable policy before any session exists:
    manager.set_control_center_awake_policy(true, true);
    assert!(
        !manager.get_state().is_active,
        "no assertion while session is false"
    );

    // 2. Session starts:
    session_alive.store(true, Ordering::SeqCst);
    manager.evaluate();
    assert!(
        manager.get_state().is_active,
        "assertion acquires when session starts"
    );
    assert_eq!(
        manager.get_state().active_rule_id.as_deref(),
        Some("ai-control.verified-session")
    );

    // 3. Session terminates:
    session_alive.store(false, Ordering::SeqCst);
    manager.evaluate();
    assert!(
        !manager.get_state().is_active,
        "assertion releases when session stops"
    );

    // 4. New session starts later WITHOUT touching the policy:
    session_alive.store(true, Ordering::SeqCst);
    manager.evaluate();
    assert!(
        manager.get_state().is_active,
        "assertion automatically re-acquires on subsequent session without user intervention"
    );

    // 5. User explicitly disables policy:
    manager.set_control_center_awake_policy(false, true);
    assert!(
        !manager.get_state().is_active,
        "assertion releases when policy is disabled"
    );
}

#[test]
fn control_center_ac_only_rejects_unknown_power() {
    let power = Arc::new(MockPowerSource::new(PowerSourceType::Unknown));
    let assertion = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(power, assertion);
    manager.set_session_validator(|| true);
    manager.set_control_center_session_awake(true, true);
    assert!(!manager.get_state().is_active);
}

#[test]
fn string_matcher_covers_name_exe_and_cmd_with_case_insensitivity() {
    // name matches
    assert!(KeepAwakeManager::matches_strings(
        "codex",
        None,
        "",
        &["codex".to_string()]
    ));
    assert!(KeepAwakeManager::matches_strings(
        "CoDeX Helper".to_lowercase().as_str(),
        None,
        "",
        &["codex".to_string()]
    ));
    // exe matches — warp stable case via exe path
    assert!(KeepAwakeManager::matches_strings(
        "stable",
        Some("/applications/warp.app/contents/macos/stable"),
        "",
        &["warp".to_string()]
    ));
    // cmd matches — bun/node launching opencode/omp
    assert!(KeepAwakeManager::matches_strings(
        "bun",
        Some("/opt/homebrew/bin/bun"),
        "bun run opencode serve --port 3000",
        &["opencode".to_string()]
    ));
    assert!(KeepAwakeManager::matches_strings(
        "node",
        Some("/usr/local/bin/node"),
        "node /Users/test/.opencode/bin/omp start",
        &["omp".to_string()]
    ));
    // negative
    assert!(!KeepAwakeManager::matches_strings(
        "finder",
        Some("/system/library/coreservices/finder.app/contents/macos/finder"),
        "finder",
        &["warp".to_string()]
    ));
    // empty patterns never match
    assert!(!KeepAwakeManager::matches_strings("codex", None, "", &[]));
}

#[test]
fn a_rule_that_came_with_neati_matches_whole_names() {
    let is = |process: &str, executable: &str, name: &str| {
        KeepAwakeManager::program_is_named(process, None, Some(Path::new(executable)), name)
    };
    for (process, executable, name) in [
        (
            "Claude",
            "/Applications/Claude.app/Contents/MacOS/Claude",
            "claude",
        ),
        ("claude", "/opt/homebrew/bin/claude", "claude"),
        (
            "1.2.3",
            "/Users/someone/.local/share/claude/versions/1.2.3",
            "claude",
        ),
        // Warp's own program has another name.
        (
            "stable",
            "/Applications/Warp.app/Contents/MacOS/stable",
            "warp",
        ),
        (
            "com.docker.backend",
            "/Applications/Docker.app/Contents/MacOS/com.docker.backend",
            "com.docker.backend",
        ),
        (
            "iTerm2",
            "/Applications/iTerm.app/Contents/MacOS/iTerm2",
            "iterm2",
        ),
        (
            "WindowsTerminal.exe",
            r"C:\Program Files\WindowsApps\Terminal\WindowsTerminal.exe",
            "terminal",
        ),
    ] {
        assert!(is(process, executable, name), "{executable} is {name}");
    }
    for (process, executable, name) in [
        // `omp` is in the middle of an Apple service that always runs.
        (
            "privatecloudcomputed",
            "/usr/libexec/privatecloudcomputed",
            "omp",
        ),
        // A worktree that Claude Code made holds a whole project.
        (
            "esbuild",
            "/Users/someone/site/.claude/worktrees/fix/node_modules/esbuild/bin/esbuild",
            "claude",
        ),
        (
            "Cloudflare WARP",
            "/Applications/Cloudflare WARP.app/Contents/MacOS/Cloudflare WARP",
            "warp",
        ),
        // What an app leaves running is not the app.
        (
            "Claude Helper",
            "/Applications/Claude.app/Contents/Frameworks/Claude Helper.app/Contents/MacOS/Claude Helper",
            "claude",
        ),
        (
            "terminal-host",
            "/Applications/Editor.app/Contents/MacOS/terminal-host",
            "terminal",
        ),
    ] {
        assert!(!is(process, executable, name), "{executable} is not {name}");
    }
    // A link can have another name than the file behind it.
    let file = "/opt/homebrew/Caskroom/codex/1.2.3/codex-aarch64-apple-darwin";
    let started_as = |link: Option<&str>| {
        KeepAwakeManager::program_is_named(
            "codex-aarch64-apple-darwin",
            link,
            Some(Path::new(file)),
            "codex",
        )
    };
    assert!(started_as(Some("codex")));
    assert!(!started_as(Some(file)));
}

#[test]
fn a_script_is_named_by_what_node_or_bun_runs() {
    let is = |command: &[&str], name: &str| {
        let command: Vec<String> = command.iter().map(|word| word.to_string()).collect();
        KeepAwakeManager::script_is_named(&command, name)
    };
    assert!(is(&["node", "/opt/homebrew/bin/codex"], "codex"));
    assert!(is(
        &["node", "--no-warnings", "/x/bin/codex.js", "exec"],
        "codex"
    ));
    assert!(is(&["bun", "run", "opencode", "serve"], "opencode"));
    assert!(is(
        &["node", "/x/node_modules/@anthropic-ai/claude-code/cli.js"],
        "claude"
    ));
    // Only a folder or an input of that name.
    assert!(!is(&["node", "/Users/someone/claude/server.js"], "claude"));
    assert!(!is(
        &["node", "build.js", "/Users/someone/claude"],
        "claude"
    ));
    assert!(!is(&["node"], "claude"));
}

/// A shell that waits until the pipe it comes with is closed.
#[cfg(unix)]
fn waiting_shell(words: &[&str]) -> std::process::Child {
    std::process::Command::new("/bin/sh")
        .args(["-c", "read line"])
        .args(words)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap()
}

/// The same, but started by a shell that has ended: like a program that a
/// terminal started, it is not one of neati's own.
#[cfg(unix)]
fn waiting_shell_of_somebody_else(words: &[&str]) -> std::process::ChildStdin {
    let start = "exec 3<&0; /bin/sh -c 'read line' \"$@\" <&3 >/dev/null 2>&1 &";
    let mut starter = std::process::Command::new("/bin/sh")
        .args(["-c", start, "starter"])
        .args(words)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let pipe = starter.stdin.take().unwrap();
    assert!(starter.wait().unwrap().success());
    pipe
}

/// The letters of a name are in many commands. What a person typed is meant to
/// find such a command, what neati came with is not.
#[cfg(unix)]
#[test]
fn a_built_in_rule_waits_for_its_program_and_not_for_its_letters() {
    let mut shell = waiting_shell(&["a component"]);
    let system = crate::process_list::read(crate::process_list::Detail::CommandLine);
    let process = system.process(sysinfo::Pid::from_u32(shell.id()));
    let means = |rule: &AwakeRule| {
        KeepAwakeManager::process_is_meant(
            process.unwrap(),
            &KeepAwakeManager::names_in(&rule.executable_pattern),
            rule.names_programs(),
        )
    };
    let built_in = AwakeRule::built_in()
        .into_iter()
        .find(|rule| rule.executable_pattern == "omp")
        .unwrap();
    let typed = AwakeRule {
        id: "rule.1".into(),
        ..built_in.clone()
    };
    let answers = (means(&typed), means(&built_in));
    drop(shell.stdin.take());
    shell.wait().unwrap();
    assert_eq!(answers, (true, false));
}

/// neati asks Codex for its limits with Codex's own program, and Chrome keeps
/// one of Claude Code running. Neither is somebody at work.
#[cfg(unix)]
#[test]
fn a_rule_overlooks_what_neati_started_and_what_only_waits() {
    let word = |end: &str| format!("neati-test-{}-{end}", std::process::id());
    let (own, other, chrome) = (word("own"), word("other"), word("chrome"));
    let mut shell = waiting_shell(&[&own]);
    let pipes = [
        waiting_shell_of_somebody_else(&[&other]),
        waiting_shell_of_somebody_else(&[&chrome, "--chrome-native-host"]),
    ];
    let manager = KeepAwakeManager::with_providers(
        Arc::new(MockPowerSource::new(PowerSourceType::Ac)),
        Arc::new(TestAssertionProvider::new(false)),
    );
    let looks_for = |name: &String| AwakeRule {
        executable_pattern: name.clone(),
        application: None,
        enabled: true,
        ..bound_test_rule(&format!("rule.{name}"))
    };
    manager
        .set_rules([&own, &other, &chrome].map(looks_for).to_vec())
        .expect("rules within limit");
    let found = manager
        .get_state()
        .rule_evaluations
        .iter()
        .map(|evaluation| evaluation.status)
        .collect::<Vec<_>>();
    drop((pipes, shell.stdin.take()));
    shell.wait().unwrap();
    assert_eq!(
        found,
        [
            AwakeRuleStatus::WaitingProcess,
            AwakeRuleStatus::Active,
            AwakeRuleStatus::WaitingProcess
        ]
    );
}

#[test]
fn an_open_window_of_claude_is_not_claude_code() {
    let runs = |process: &str, executable: &str| {
        KeepAwakeManager::process_identity_matches_agent(
            process,
            Some(Path::new(executable)),
            &[],
            AwakeAgentId::Claude,
        )
    };
    assert!(!runs(
        "Claude",
        "/Applications/Claude.app/Contents/MacOS/Claude"
    ));
    assert!(runs(
        "claude",
        "/Users/someone/Library/Application Support/Claude/claude-code/1.2.3/claude.app/Contents/MacOS/claude"
    ));
    assert!(runs(
        "1.2.3",
        "/Users/someone/.local/share/claude/versions/1.2.3"
    ));
    // Windows does not tell the two apart.
    assert!(runs("Claude.exe", r"C:\Tools\Claude.exe"));
}

#[test]
fn typed_agent_aliases_are_exact_and_include_omp() {
    let aliases = crate::agent_activity::adapters::executable_aliases("opencode");
    assert_eq!(aliases, &["opencode", "omp", ".opencode"]);
    assert!(KeepAwakeManager::matches_executable_alias("omp", "omp"));
    // One running app with a name like this stopped every evaluation.
    assert!(!KeepAwakeManager::matches_executable_alias(
        "카카오톡",
        "omp"
    ));
    assert!(KeepAwakeManager::matches_executable_alias(
        r"C:\Users\me\bin\ANTIGRAVITY.EXE",
        "antigravity"
    ));
    assert!(!KeepAwakeManager::matches_executable_alias(
        "my-opencode-wrapper",
        "opencode"
    ));
    assert!(!KeepAwakeManager::matches_executable_alias(
        "/Users/me/.opencode/bin/runner",
        "opencode"
    ));
}

#[test]
fn keep_awake_node_markers_do_not_match_plain_project_folders() {
    let node = Path::new(r"C:\Program Files\nodejs\node.exe");
    let project_claude = vec!["node".to_string(), r"C:\dev\claude\server.js".to_string()];
    assert!(!KeepAwakeManager::process_identity_matches_agent(
        "node",
        Some(node),
        &project_claude,
        AwakeAgentId::Claude,
    ));

    let hosted_claude = vec![
        "node".to_string(),
        r"C:\Users\me\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js"
            .to_string(),
    ];
    assert!(KeepAwakeManager::process_identity_matches_agent(
        "node",
        Some(node),
        &hosted_claude,
        AwakeAgentId::Claude,
    ));

    // A shell starts the link, and then the script has the name of the agent.
    for (script, agent, runs) in [
        ("/opt/homebrew/bin/codex", AwakeAgentId::Codex, true),
        ("/Users/someone/.bun/bin/omp", AwakeAgentId::OpenCode, true),
        ("/Users/someone/codex/build.js", AwakeAgentId::Codex, false),
    ] {
        assert_eq!(
            KeepAwakeManager::process_identity_matches_agent(
                "node",
                Some(Path::new("/opt/homebrew/bin/node")),
                &["node".to_string(), script.to_string()],
                agent,
            ),
            runs,
            "{script}"
        );
    }

    // A direct executable still matches through the executable namespace.
    assert!(KeepAwakeManager::process_identity_matches_agent(
        "claude.exe",
        Some(Path::new(r"C:\tools\claude.exe")),
        &["claude.exe".to_string()],
        AwakeAgentId::Claude,
    ));

    // Markers only apply to node/bun hosts.
    assert!(!KeepAwakeManager::process_identity_matches_agent(
        "python",
        Some(Path::new(r"C:\tools\python.exe")),
        &hosted_claude,
        AwakeAgentId::Claude,
    ));
}

#[test]
fn agent_alias_matching_understands_node_script_suffixes() {
    assert!(KeepAwakeManager::matches_executable_alias(
        "opencode.js",
        "opencode"
    ));
    assert!(KeepAwakeManager::matches_executable_alias(
        "C:\\tools\\opencode.mjs",
        "opencode"
    ));
    assert!(KeepAwakeManager::matches_executable_alias(
        "claude-code",
        "claude-code"
    ));
    assert!(!KeepAwakeManager::matches_executable_alias(
        "server.js",
        "opencode"
    ));
    assert!(!KeepAwakeManager::matches_executable_alias(
        "claude-code-helper",
        "claude-code"
    ));
}

#[test]
fn typed_application_matching_requires_the_selected_executable_boundary() {
    let directory = tempfile::tempdir().unwrap();
    let bundle = directory.path().join("Warp.app");
    let macos = bundle.join("Contents/MacOS");
    std::fs::create_dir_all(&macos).unwrap();
    let executable = macos.join("stable");
    std::fs::write(&executable, b"test").unwrap();
    let helper = macos.join("helper");
    std::fs::write(&helper, b"test").unwrap();
    let nested_executable = macos.join("nested/stable");
    std::fs::create_dir_all(nested_executable.parent().unwrap()).unwrap();
    std::fs::write(&nested_executable, b"test").unwrap();
    let identity = ApplicationIdentity {
        display_name: "Warp".into(),
        executable_name: "stable".into(),
        path: bundle.to_string_lossy().into_owned(),
    };

    assert!(KeepAwakeManager::application_executable_path_matches(
        &identity,
        &executable
    ));
    assert!(!KeepAwakeManager::application_executable_path_matches(
        &identity, &helper
    ));
    assert!(!KeepAwakeManager::application_executable_path_matches(
        &identity,
        &nested_executable
    ));
    assert!(!KeepAwakeManager::application_executable_path_matches(
        &identity,
        &directory.path().join("Other.app/Contents/MacOS/stable")
    ));
}

#[test]
fn typed_rules_distinguish_app_agent_and_power_waiting_states() {
    let executable = std::env::current_exe().unwrap();
    let executable_name = executable
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let application = ApplicationIdentity {
        display_name: "Test application".into(),
        executable_name,
        path: executable.to_string_lossy().into_owned(),
    };
    let typed_rule = AwakeRule {
        id: "rule.typed".into(),
        app_name: "Test application".into(),
        executable_pattern: "legacy-value-must-not-match".into(),
        requires_process_pattern: Some("legacy-agent-value-must-not-match".into()),
        application: Some(application.clone()),
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::AcPowerOnly,
        enabled: true,
    };

    let assertion = Arc::new(TestAssertionProvider::new(false));
    let ac_manager = KeepAwakeManager::with_providers(
        Arc::new(MockPowerSource::new(PowerSourceType::Ac)),
        assertion.clone(),
    );
    ac_manager
        .set_rules(vec![typed_rule.clone()])
        .expect("rules within limit");
    assert_eq!(
        ac_manager.get_state().rule_evaluations[0].status,
        AwakeRuleStatus::Active
    );
    assert!(ac_manager.get_state().is_active);

    assert_eq!(
        KeepAwakeManager::typed_rule_status(true, true, true, false, true).1,
        AwakeRuleStatus::WaitingAgent
    );
    assert_eq!(
        KeepAwakeManager::typed_rule_status(true, true, true, true, true),
        (true, AwakeRuleStatus::Active)
    );
    assert!(KeepAwakeManager::typed_rule_status(true, true, false, false, true).0);

    let mut stale = typed_rule.clone();
    stale.application.as_mut().unwrap().path = "/moved/Warp.app".into();
    ac_manager
        .set_rules(vec![stale])
        .expect("rules within limit");
    assert_eq!(
        ac_manager.get_state().rule_evaluations[0].status,
        AwakeRuleStatus::InvalidApplication
    );

    let battery_manager = KeepAwakeManager::with_providers(
        Arc::new(MockPowerSource::new(PowerSourceType::Battery)),
        assertion.clone(),
    );
    battery_manager
        .set_rules(vec![typed_rule.clone()])
        .expect("rules within limit");
    assert_eq!(
        battery_manager.get_state().rule_evaluations[0].status,
        AwakeRuleStatus::WaitingPower
    );

    let unknown_manager = KeepAwakeManager::with_providers(
        Arc::new(MockPowerSource::new(PowerSourceType::Unknown)),
        assertion,
    );
    unknown_manager
        .set_rules(vec![typed_rule])
        .expect("rules within limit");
    assert_eq!(
        unknown_manager.get_state().rule_evaluations[0].status,
        AwakeRuleStatus::WaitingPower
    );
}

/// `/Applications/Safari.app` is such a link, and a process names its real file.
#[cfg(unix)]
#[test]
fn an_app_behind_a_link_counts_as_the_app_it_points_to() {
    let directory = tempfile::tempdir().unwrap();
    let link = directory.path().join("Linked");
    std::os::unix::fs::symlink(std::env::current_exe().unwrap(), &link).unwrap();
    let manager = KeepAwakeManager::with_providers(
        Arc::new(MockPowerSource::new(PowerSourceType::Ac)),
        Arc::new(TestAssertionProvider::new(false)),
    );
    let rule = AwakeRule {
        application: Some(ApplicationIdentity {
            display_name: "Linked".into(),
            executable_name: "Linked".into(),
            path: link.to_string_lossy().into_owned(),
        }),
        enabled: true,
        ..bound_test_rule("rule.linked")
    };
    manager.set_rules(vec![rule]).expect("rules within limit");
    assert_eq!(
        manager.get_state().rule_evaluations[0].status,
        AwakeRuleStatus::Active
    );
}

#[test]
fn typed_assertion_releases_when_the_rule_is_removed() {
    let executable = std::env::current_exe().unwrap();
    let application = ApplicationIdentity {
        display_name: "Test application".into(),
        executable_name: executable
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        path: executable.to_string_lossy().into_owned(),
    };
    let rule = AwakeRule {
        id: "rule.release".into(),
        app_name: "Test application".into(),
        executable_pattern: "unused".into(),
        requires_process_pattern: None,
        application: Some(application),
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::Always,
        enabled: true,
    };
    let manager = KeepAwakeManager::with_providers(
        Arc::new(MockPowerSource::new(PowerSourceType::Ac)),
        Arc::new(TestAssertionProvider::new(false)),
    );
    manager.set_rules(vec![rule]).expect("rules within limit");
    assert!(manager.get_state().is_active);
    manager.set_rules(Vec::new()).expect("rules within limit");
    assert!(!manager.get_state().is_active);
}

#[test]
fn manual_override_takes_precedence_over_process_rules() {
    let power_mock = Arc::new(MockPowerSource::new(PowerSourceType::Ac));
    let assertion_mock = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(power_mock, assertion_mock);

    // First create an active rule that matches the current test binary
    let current_exe = std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase().to_string())
        })
        .unwrap_or_else(|| "test".to_string());
    let active_rule = AwakeRule {
        id: "rule.active".to_string(),
        app_name: "ActiveApp".to_string(),
        executable_pattern: current_exe,
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::Always,
        enabled: true,
    };
    manager
        .set_rules(vec![active_rule])
        .expect("rules within limit");
    manager.evaluate();
    assert!(
        manager.get_state().is_active,
        "precondition: active rule should be Active before manual"
    );

    // Even with an active process rule, manual should take precedence
    manager
        .set_manual(Some(3600), AwakeBehavior::KeepDisplayAwake)
        .unwrap();
    let state = manager.get_state();
    assert!(state.is_active);
    assert_eq!(state.trigger, Some(AwakeTrigger::Manual));

    // evaluate should keep manual active and not downgrade to process rule
    manager.evaluate();
    let state2 = manager.get_state();
    assert!(state2.is_active);
    assert_eq!(state2.trigger, Some(AwakeTrigger::Manual));
    assert_eq!(state2.behavior, Some(AwakeBehavior::KeepDisplayAwake));
}

#[test]
fn power_condition_matrix_ac_vs_battery() {
    let current_exe = std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase().to_string())
        })
        .unwrap_or_else(|| "test".to_string());
    let assertion_mock = Arc::new(TestAssertionProvider::new(false));

    // AC + AcPowerOnly + matching process => Active
    let power_ac = Arc::new(MockPowerSource::new(PowerSourceType::Ac));
    let manager_ac = KeepAwakeManager::with_providers(power_ac, assertion_mock.clone());
    let rule_ac_only = AwakeRule {
        id: "rule.ac".to_string(),
        app_name: "Test".to_string(),
        executable_pattern: current_exe.clone(),
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::AcPowerOnly,
        enabled: true,
    };
    manager_ac
        .set_rules(vec![rule_ac_only.clone()])
        .expect("rules within limit");
    manager_ac.evaluate();
    let eval_ac = manager_ac.get_state().rule_evaluations[0].clone();
    assert!(eval_ac.is_process_running);
    assert!(eval_ac.is_power_eligible);
    assert_eq!(eval_ac.status, AwakeRuleStatus::Active);

    // Battery + AcPowerOnly + matching process => WaitingPower
    let power_battery = Arc::new(MockPowerSource::new(PowerSourceType::Battery));
    let manager_bat =
        KeepAwakeManager::with_providers(power_battery.clone(), assertion_mock.clone());
    manager_bat
        .set_rules(vec![rule_ac_only])
        .expect("rules within limit");
    manager_bat.evaluate();
    let eval_bat = manager_bat.get_state().rule_evaluations[0].clone();
    assert!(eval_bat.is_process_running);
    assert!(!eval_bat.is_power_eligible);
    assert_eq!(eval_bat.status, AwakeRuleStatus::WaitingPower);

    // Battery + Always + matching process => Active (power condition ignored)
    let rule_always = AwakeRule {
        id: "rule.always".to_string(),
        app_name: "TestAlways".to_string(),
        executable_pattern: current_exe,
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::Always,
        enabled: true,
    };
    let manager_bat_always = KeepAwakeManager::with_providers(power_battery, assertion_mock);
    manager_bat_always
        .set_rules(vec![rule_always])
        .expect("rules within limit");
    manager_bat_always.evaluate();
    let eval_bat_always = manager_bat_always.get_state().rule_evaluations[0].clone();
    assert!(eval_bat_always.is_process_running);
    assert!(eval_bat_always.is_power_eligible);
    assert_eq!(eval_bat_always.status, AwakeRuleStatus::Active);
}

#[test]
fn compound_requires_pattern_and_behavior() {
    // Use pure matcher to avoid depending on live processes for determinism
    let primary = vec!["warp".to_string()];
    let requires = vec!["codex".to_string()];
    // Only primary present — compound should be false
    let has_primary = KeepAwakeManager::matches_strings(
        "warp",
        Some("/Applications/Warp.app/Contents/MacOS/stable"),
        "warp",
        &primary,
    );
    let has_requires = KeepAwakeManager::matches_strings(
        "warp",
        Some("/Applications/Warp.app/Contents/MacOS/stable"),
        "warp",
        &requires,
    );
    assert!(has_primary);
    assert!(!has_requires);
    assert!(!(has_primary && has_requires));
    // Both present — different processes, simulated via two separate matches
    let has_primary = KeepAwakeManager::matches_strings(
        "warp",
        Some("/Applications/Warp.app/Contents/MacOS/stable"),
        "warp",
        &primary,
    );
    let has_requires = KeepAwakeManager::matches_strings(
        "codex",
        Some("/usr/local/bin/codex"),
        "codex --help",
        &requires,
    );
    assert!(has_primary && has_requires);

    // Exercise the actual evaluate path with a real matching process for compound:
    // Create a manager with a compound rule that requires "warp" AND "codex".
    // Since the test host has many processes, we use a pattern that matches the test binary itself
    // for both halves to guarantee Active without needing to know exact process names.
    let current_exe = std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase().to_string())
        })
        .unwrap_or_else(|| "test".to_string());
    let power_mock = Arc::new(MockPowerSource::new(PowerSourceType::Ac));
    let assertion_mock = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(power_mock, assertion_mock);
    let compound_rule = AwakeRule {
        id: "rule.compound".to_string(),
        app_name: "Warp+Codex".to_string(),
        executable_pattern: current_exe.clone(),
        requires_process_pattern: Some(current_exe),
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::Always,
        enabled: true,
    };
    manager
        .set_rules(vec![compound_rule])
        .expect("rules within limit");
    manager.evaluate();
    let eval = manager.get_state().rule_evaluations[0].clone();
    // Should be Active because both patterns match the same running test process
    assert_eq!(eval.status, AwakeRuleStatus::Active);
    assert!(eval.is_process_running);
}

#[test]
fn first_active_rule_has_priority() {
    let current_exe = std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase().to_string())
        })
        .unwrap_or_else(|| "test".to_string());
    let power_mock = Arc::new(MockPowerSource::new(PowerSourceType::Ac));
    let assertion_mock = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(power_mock, assertion_mock);
    let rule1 = AwakeRule {
        id: "rule.first".to_string(),
        app_name: "First".to_string(),
        executable_pattern: current_exe.clone(),
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::Always,
        enabled: true,
    };
    let rule2 = AwakeRule {
        id: "rule.second".to_string(),
        app_name: "Second".to_string(),
        executable_pattern: current_exe,
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::KeepDisplayAwake,
        power_condition: PowerCondition::Always,
        enabled: true,
    };
    manager
        .set_rules(vec![rule1.clone(), rule2])
        .expect("rules within limit");
    manager.evaluate();
    let state = manager.get_state();
    assert_eq!(state.active_rule_id, Some("rule.first".to_string()));
    assert_eq!(state.rule_evaluations[0].status, AwakeRuleStatus::Active);
    assert_eq!(state.rule_evaluations[1].status, AwakeRuleStatus::Active);
}

fn bound_test_rule(id: &str) -> AwakeRule {
    AwakeRule {
        id: id.to_string(),
        app_name: "Bound test".to_string(),
        executable_pattern: "non_existent_process_bound_test".to_string(),
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::Always,
        enabled: true,
    }
}

/// A power source whose probe panics, to inject a deterministic worker
/// failure into one evaluation iteration.
struct TogglePowerSource(AtomicBool);

impl TogglePowerSource {
    fn set_should_panic(&self, panic: bool) {
        self.0.store(panic, Ordering::SeqCst);
    }
}

impl PowerSourceProvider for TogglePowerSource {
    fn current_power_source(&self) -> PowerSourceType {
        if self.0.load(Ordering::SeqCst) {
            panic!("power probe exploded");
        }
        PowerSourceType::Ac
    }
}

fn health_rule(id: &str) -> AwakeRule {
    AwakeRule {
        id: id.to_string(),
        app_name: "Health test".to_string(),
        executable_pattern: "non_existent_health_test_process".to_string(),
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::Always,
        enabled: true,
    }
}

#[test]
fn set_rules_refuses_a_list_beyond_the_maximum_and_keeps_the_current_rules() {
    let manager = KeepAwakeManager::new();
    let first = bound_test_rule("rule.first");
    manager
        .set_rules(vec![first.clone()])
        .expect("rules within limit");

    let too_many = vec![bound_test_rule("rule.overflow"); MAX_AWAKE_RULES + 1];
    let error = manager
        .set_rules(too_many)
        .expect_err("a list beyond the maximum must be refused");
    assert!(
        error.contains(&MAX_AWAKE_RULES.to_string()),
        "the refusal states the maximum: {error}"
    );

    // The refusal is atomic: the previously accepted rules still stand.
    let state = manager.get_state();
    assert_eq!(state.rule_evaluations.len(), 1);
    assert_eq!(state.rule_evaluations[0].rule_id, first.id);
}

#[test]
fn set_rules_accepts_a_list_at_the_maximum() {
    let manager = KeepAwakeManager::new();
    let rules = (0..MAX_AWAKE_RULES)
        .map(|index| bound_test_rule(&format!("rule.bound_{index}")))
        .collect::<Vec<_>>();
    manager.set_rules(rules).expect("rules within limit");
    assert_eq!(manager.get_state().rule_evaluations.len(), MAX_AWAKE_RULES);
}

#[test]
fn a_panicking_evaluation_iteration_is_recorded_and_the_next_interval_recovers() {
    let power = Arc::new(TogglePowerSource(AtomicBool::new(false)));
    let assertion_mock = Arc::new(TestAssertionProvider::new(false));
    let manager = KeepAwakeManager::with_providers(power.clone(), assertion_mock);
    manager
        .set_rules(vec![health_rule("rule.health")])
        .expect("rules within limit");

    // One successful iteration first, so the record holds a completion.
    manager.evaluate_guarded();
    assert_eq!(
        manager.get_state().evaluation_health.status,
        crate::runtime_health::BackgroundLoopStatus::Healthy
    );

    // The iteration panics; the failure becomes observable instead of
    // silently ending the worker.
    power.set_should_panic(true);
    manager.evaluate_guarded();
    let degraded = manager.get_state().evaluation_health;
    assert_eq!(
        degraded.status,
        crate::runtime_health::BackgroundLoopStatus::Degraded
    );
    let reason = degraded
        .last_failure_reason
        .expect("the failure is surfaced with a reason");
    assert!(
        reason.contains("power probe exploded"),
        "the failure reason carries the panic payload: {reason}"
    );
    assert!(
        degraded.last_completed_at.is_some(),
        "the last successful evaluation stays visible"
    );

    // The next interval retries and the record is current again; the
    // stored evaluation is real work, not a stale leftover.
    power.set_should_panic(false);
    manager.evaluate_guarded();
    let recovered = manager.get_state().evaluation_health;
    assert_eq!(
        recovered.status,
        crate::runtime_health::BackgroundLoopStatus::Healthy
    );
    assert!(
        recovered.last_failure_reason.is_some(),
        "the recovered record still carries the last failure for the interface"
    );
    assert_eq!(manager.get_state().rule_evaluations.len(), 1);
}

#[test]
fn a_poisoned_rule_lock_does_not_fail_subsequent_commands() {
    let manager = KeepAwakeManager::new();
    // Poison the rules lock the way a panicked holder would.
    std::thread::scope(|scope| {
        let rules = manager.rules.clone();
        scope
            .spawn(move || {
                let _guard = rules.lock().unwrap();
                panic!("the holder dies with the lock");
            })
            .join()
            .unwrap_err();
    });

    // Every later command keeps working instead of failing for the
    // remaining life of the process.
    manager
        .set_rules(vec![health_rule("rule.after_poison")])
        .expect("rules within limit");
    let state = manager.get_state();
    assert_eq!(state.rule_evaluations.len(), 1);
}

#[test]
fn a_rule_with_a_giant_pattern_is_refused() {
    let rule = |executable_pattern: String| AwakeRule {
        id: "rule.size".to_string(),
        app_name: "App".to_string(),
        executable_pattern,
        requires_process_pattern: None,
        application: None,
        agent_ids: Vec::new(),
        behavior: AwakeBehavior::PreventSystemSleep,
        power_condition: PowerCondition::AcPowerOnly,
        enabled: true,
    };
    let accepted = |pattern: String| KeepAwakeManager::validate_rules(&[rule(pattern)]).is_ok();
    assert!(accepted("node|bun|deno".to_string()));
    assert!(!accepted("a|".repeat(100)));
    assert!(!accepted("a".repeat(5000)));
}
