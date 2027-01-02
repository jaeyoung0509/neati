use super::*;

const NEATI: u32 = 9_000;
const ENDED: u32 = 700;

/// A process of this person, without a terminal and without marks.
fn process(pid: u32, parent: u32, name: &str) -> ObservedProcess {
    ObservedProcess {
        pid,
        parent: Some(parent),
        own_user: true,
        started_at: 1_000,
        name: name.to_string(),
        executable: Some(PathBuf::from(format!("/opt/tools/{name}"))),
        working_directory: Some(PathBuf::from("/Users/me/app")),
        has_terminal: Some(false),
        memory_bytes: 10,
        is_agent: false,
        is_claude: false,
        marks: SessionMarks::default(),
        runs: None,
    }
}

/// A command a session with process `session_pid` started.
fn command(pid: u32, parent: u32, name: &str, session_pid: u32) -> ObservedProcess {
    ObservedProcess {
        marks: SessionMarks {
            in_session: true,
            session_pid: Some(session_pid),
            child_session: true,
            project: None,
        },
        ..process(pid, parent, name)
    }
}

/// An MCP server a session in `project` started.
fn server(pid: u32, parent: u32, project: &str) -> ObservedProcess {
    ObservedProcess {
        marks: SessionMarks {
            in_session: true,
            session_pid: None,
            child_session: false,
            project: Some(PathBuf::from(project)),
        },
        ..process(pid, parent, "node")
    }
}

fn claude(pid: u32, parent: u32, started_at: u64, folder: &str) -> ObservedProcess {
    ObservedProcess {
        started_at,
        is_agent: true,
        is_claude: true,
        has_terminal: Some(true),
        working_directory: Some(PathBuf::from(folder)),
        ..process(pid, parent, "claude")
    }
}

/// The hold of the only unit in `processes`.
fn only_hold(processes: &[ObservedProcess]) -> Option<Hold> {
    let units = find(processes, NEATI);
    assert_eq!(units.len(), 1, "one unit in {units:?}");
    units[0].hold
}

fn pids(identities: &[ProcessIdentity]) -> Vec<u32> {
    identities.iter().map(|identity| identity.pid).collect()
}

#[test]
fn a_command_whose_session_ended_may_be_stopped_with_its_children() {
    let units = find(
        &[
            command(10, 1, "node", ENDED),
            process(11, 10, "esbuild"),
            process(20, 1, "node"),
        ],
        NEATI,
    );
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].hold, None);
    assert_eq!(units[0].started_as, StartedAs::Command);
    assert_eq!(pids(&units[0].members), [10, 11]);
    assert_eq!(units[0].memory_bytes, 20);
}

#[test]
fn being_adopted_by_launchd_is_not_evidence() {
    assert_eq!(find(&[process(10, 1, "node")], NEATI), []);
}

#[test]
fn a_background_command_of_an_open_session_is_not_a_leftover() {
    let session = claude(500, 400, 900, "/Users/me/app");
    assert_eq!(find(&[session, command(10, 1, "node", 500)], NEATI), []);
}

#[test]
fn a_reused_session_pid_does_not_keep_the_session_alive() {
    let mut newer = process(500, 1, "Mail");
    newer.started_at = 2_000;
    assert_eq!(only_hold(&[newer, command(10, 1, "node", 500)]), None);
}

#[test]
fn a_session_pid_from_the_same_second_counts_as_running() {
    let same = process(500, 1, "Mail");
    assert_eq!(find(&[same, command(10, 1, "node", 500)], NEATI), []);
}

#[test]
fn a_process_something_else_still_owns_is_not_a_leftover() {
    let launcher = process(300, 1, "supervisor");
    assert_eq!(
        find(&[launcher, command(10, 300, "node", ENDED)], NEATI),
        []
    );
    // A parent that is missing from the table is unknown, not launchd.
    assert_eq!(find(&[command(10, 301, "node", ENDED)], NEATI), []);
}

#[test]
fn a_wrapper_shell_joins_the_unit_but_is_never_signalled() {
    let units = find(&[process(9, 1, "sh"), command(10, 9, "node", ENDED)], NEATI);
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].top.pid, 9);
    assert_eq!(units[0].name, "node");
    assert_eq!(pids(&units[0].members), [9, 10]);
    assert_eq!(pids(&units[0].signalled), [10]);
}

#[test]
fn another_job_of_the_same_shell_is_not_part_of_the_leftover() {
    let mut shell = process(9, 1, "zsh");
    shell.started_at = 500;
    let units = find(
        &[
            shell,
            command(10, 9, "node", ENDED),
            process(11, 9, "python3"),
            process(12, 10, "esbuild"),
            process(13, 11, "worker"),
        ],
        NEATI,
    );
    assert_eq!(units.len(), 1);
    // The shell goes on for the other job, so it is not waited for either.
    assert_eq!(pids(&units[0].members), [10, 12]);
    assert_eq!(pids(&units[0].signalled), [10, 12]);
    assert_eq!((units[0].memory_bytes, units[0].started_at), (20, 1_000));
    assert_eq!((units[0].top.pid, units[0].pid()), (9, 10));
    assert_eq!(units[0].hold, None);
}

#[test]
fn what_another_program_in_the_shell_started_is_not_reached_through_it() {
    // `make` may be the session's or the person's: its environment is hidden.
    let units = find(
        &[
            process(9, 1, "sh"),
            process(10, 9, "make"),
            command(11, 10, "node", ENDED),
            process(12, 9, "sh"),
            process(13, 12, "bash"),
            command(14, 13, "vite", ENDED),
        ],
        NEATI,
    );
    assert_eq!(units.len(), 1);
    assert_eq!(pids(&units[0].members), [14]);
    assert_eq!(units[0].name, "vite");

    // A shell with nothing of the session in it is another job too.
    let units = find(
        &[
            process(9, 1, "sh"),
            process(10, 9, "bash"),
            command(11, 9, "node", ENDED),
        ],
        NEATI,
    );
    assert_eq!(pids(&units[0].members), [11]);
}

#[test]
fn several_shells_around_one_command_are_part_of_it() {
    let units = find(
        &[
            process(9, 1, "sh"),
            process(10, 9, "zsh"),
            command(11, 10, "node", ENDED),
            command(12, 9, "vite", ENDED),
        ],
        NEATI,
    );
    assert_eq!(units.len(), 1);
    assert_eq!(pids(&units[0].members), [9, 10, 12, 11]);
    assert_eq!(pids(&units[0].signalled), [12, 11]);
}

#[test]
fn another_job_of_the_same_shell_still_holds_the_leftover() {
    let shell = || vec![process(9, 1, "zsh"), command(10, 9, "node", ENDED)];
    let mut with_terminal = process(11, 9, "vim");
    with_terminal.has_terminal = Some(true);
    for (neighbour, hold) in [
        (with_terminal, Hold::Terminal),
        (claude(11, 9, 1_100, "/Users/me/app"), Hold::AgentSession),
        (process(NEATI, 9, "tool"), Hold::Protected),
    ] {
        let mut processes = shell();
        processes.push(neighbour);
        assert_eq!(only_hold(&processes), Some(hold));
    }
    // So does the shell itself, although it is not part of the leftover.
    let mut processes = shell();
    processes[0].has_terminal = Some(true);
    processes.push(process(11, 9, "python3"));
    assert_eq!(only_hold(&processes), Some(Hold::Terminal));
}

#[test]
fn an_mcp_server_is_a_leftover_only_without_a_session_that_could_own_it() {
    let app = "/Users/me/app";
    assert_eq!(only_hold(&[server(10, 1, app)]), None);

    // Same project, started earlier: it could be the owner.
    let owner = claude(500, 400, 900, "/Users/me/app/web");
    assert_eq!(
        only_hold(&[owner, server(10, 1, app)]),
        Some(Hold::SessionMayBeRunning)
    );

    // A session in another project, or one started later, cannot be.
    let elsewhere = claude(500, 400, 900, "/Users/me/other");
    let later = claude(501, 400, 1_001, app);
    assert_eq!(only_hold(&[elsewhere, later, server(10, 1, app)]), None);

    // A session whose folder is unreadable could be.
    let mut unreadable = claude(500, 400, 900, app);
    unreadable.working_directory = None;
    assert_eq!(
        only_hold(&[unreadable, server(10, 1, app)]),
        Some(Hold::SessionMayBeRunning)
    );
}

#[test]
fn an_agent_inside_the_unit_holds_it() {
    let inner = claude(11, 10, 1_100, "/Users/me/app");
    // What the inner session started belongs to it.
    let mut child = command(12, 11, "node", 11);
    child.started_at = 1_200;
    assert_eq!(
        only_hold(&[command(10, 1, "node", ENDED), inner, child]),
        Some(Hold::AgentSession)
    );
}

#[test]
fn a_terminal_or_an_unknown_one_holds_the_unit() {
    for terminal in [Some(true), None] {
        let mut child = process(11, 10, "vim");
        child.has_terminal = terminal;
        assert_eq!(
            only_hold(&[command(10, 1, "node", ENDED), child]),
            Some(Hold::Terminal)
        );
    }
}

#[test]
fn an_application_is_held_but_a_framework_python_is_not() {
    let mut app = command(10, 1, "Preview", ENDED);
    app.executable = Some("/Users/me/app/build/Preview.app/Contents/MacOS/Preview".into());
    assert_eq!(only_hold(&[app]), Some(Hold::Application));

    let mut python = command(10, 1, "Python", ENDED);
    python.executable = Some(
        "/opt/homebrew/Frameworks/Python.framework/Versions/3.13/Resources/Python.app/Contents/MacOS/Python"
            .into(),
    );
    assert_eq!(only_hold(&[python]), None);
}

#[test]
fn neati_other_people_and_protected_programs_are_held() {
    assert_eq!(
        only_hold(&[command(NEATI, 1, "tool", ENDED)]),
        Some(Hold::Protected)
    );
    assert_eq!(
        only_hold(&[command(10, 1, "tmux", ENDED)]),
        Some(Hold::Protected)
    );
    let mut foreign = process(11, 10, "helper");
    foreign.own_user = false;
    assert_eq!(
        only_hold(&[command(10, 1, "node", ENDED), foreign]),
        Some(Hold::Protected)
    );
    let mut unidentified = command(10, 1, "node", ENDED);
    unidentified.executable = None;
    assert_eq!(only_hold(&[unidentified]), Some(Hold::Protected));
}

#[test]
fn marks_need_both_variables_and_keep_nothing_else() {
    let marks = SessionMarks::from_environment([
        "CLAUDECODE=1",
        "CLAUDE_CODE_SESSION_ID=abc",
        "CLAUDE_PID=42",
        "CLAUDE_CODE_CHILD_SESSION=1",
        "EDITOR=vim",
    ]);
    assert_eq!(
        marks,
        SessionMarks {
            in_session: true,
            session_pid: Some(42),
            child_session: true,
            project: None,
        }
    );
    // An IDE's integrated terminal carries only the first mark.
    assert_eq!(
        SessionMarks::from_environment(["CLAUDECODE=1", "CLAUDE_PID=42"]),
        SessionMarks::default()
    );
    // A PID that names no session process is no PID.
    let odd = SessionMarks::from_environment([
        "CLAUDECODE=1",
        "CLAUDE_CODE_SESSION_ID=abc",
        "CLAUDE_PID=1",
    ]);
    assert_eq!(odd.session_pid, None);
}
