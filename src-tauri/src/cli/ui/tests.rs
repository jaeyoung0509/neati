//! The terminal interface against fake ports and an in-memory screen.
//!
//! `drive` tests run the real loop: keys go in on the channel, the fake use
//! case records what reaches it. State tests pin one rule each. No test opens
//! a terminal or reads the machine.

use std::path::Path;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;
use ratatui::Terminal;

use crate::cli::ai::fixtures::late_default_account;
use crate::models::{
    AiUsageSnapshot, Category, CleanupHistoryEntry, DeveloperArtifactKind, DevelopmentListener,
    DiskMetrics, DockerStatus, InstalledAppInventory, LargeFileScanRequest, LargeFileScanResult,
    MemoryMetrics, MemoryPressure,
};
use crate::services::insights::{InsightQueries, MachineStatus};
use crate::services::one_button_clean::fixtures;
use crate::services::one_button_clean::ports::{
    CleanOutcome, CleanPreview, CleanRequest, CleanUseCase, OneButtonError, ProjectInventory,
    ReviewSummary,
};
use crate::services::one_button_clean::selection::{Candidate, Covered, Source, UnitKind};
use crate::services::ports::{Activity, ActivityPort, PortFuture};

use super::crew;
use super::state::{App, Effect, Message, Now, Pane, Reading, Stage, READING_TIME};
use super::text::width;
use super::view::{draw, Look};
use super::{drive, farewell, Jobs};

// --- Fixtures ----------------------------------------------------------------

fn unit(reference: &str, source: Source, name: &str, bytes: u64) -> Candidate {
    Candidate {
        reference: reference.to_string(),
        source,
        name: name.to_string(),
        kind: match source {
            Source::Cache => UnitKind::Cache(Category::Developer),
            Source::Project => UnitKind::Build(DeveloperArtifactKind::CargoTarget),
            Source::Worktree => UnitKind::Worktree,
        },
        path: format!("/Users/me/{}/{name}", reference.replace(':', "/")),
        bytes,
        backend_id: format!("backend-{reference}"),
    }
}

fn preview_of(chosen: Vec<Candidate>) -> CleanPreview {
    CleanPreview {
        total_bytes: chosen.iter().map(|unit| unit.bytes).sum(),
        chosen,
        covered: Vec::new(),
        review: ReviewSummary {
            items: 12,
            bytes: 30 << 30,
        },
        caches: None,
        projects: Some(ProjectInventory {
            folders: vec!["/Users/me/code".to_string()],
            ..ProjectInventory::default()
        }),
        worktrees: None,
    }
}

fn preview() -> CleanPreview {
    preview_of(vec![
        unit("npm", Source::Cache, "npm cache", 512 << 20),
        unit("brew", Source::Cache, "Homebrew downloads", 2 << 30),
        unit("project:aa", Source::Project, "한글-프로젝트", 3 << 30),
    ])
}

fn key(code: KeyCode) -> Message {
    Message::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn letter(character: char) -> Message {
    key(KeyCode::Char(character))
}

fn interrupt() -> Message {
    Message::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL))
}

/// An app showing `preview`, and the moment it arrived.
fn listing(preview: CleanPreview) -> (App, Now) {
    let now = Now::read();
    let mut app = App::new((80, 24), now);
    app.start();
    app.update(Message::Previewed(Ok(Box::new(preview))), now);
    (app, now)
}

fn later(now: Now, by: Duration) -> Now {
    Now {
        instant: now.instant + by,
        unix: now.unix + by.as_secs(),
    }
}

const LOOK: Look = Look {
    home: None,
    color: true,
};

/// The screen as text, one line per row.
fn screen(app: &mut App, columns: u16, rows: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(columns, rows)).expect("test terminal");
    let look = Look {
        home: Some(Path::new("/Users/me")),
        color: true,
    };
    terminal
        .draw(|frame| draw(frame, app, &look))
        .expect("drawn");
    terminal.backend().to_string()
}

#[derive(Default)]
struct FakeClean {
    executed: Mutex<Vec<Vec<String>>>,
    previews: Mutex<u32>,
    panics: bool,
}

impl CleanUseCase for FakeClean {
    fn preview(
        &self,
        request: CleanRequest,
        _: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<CleanPreview, OneButtonError>> {
        assert_eq!(request, CleanRequest::default(), "the one-button set as is");
        *self.previews.lock().unwrap() += 1;
        assert!(!self.panics, "a scan that panics");
        Box::pin(async { Ok(preview()) })
    }

    fn execute<'a>(
        &'a self,
        preview: &'a CleanPreview,
        activity: Arc<dyn ActivityPort>,
    ) -> PortFuture<'a, Result<CleanOutcome, OneButtonError>> {
        let units: Vec<String> = preview
            .chosen
            .iter()
            .map(|unit| unit.reference.clone())
            .collect();
        activity.report(Activity::Removing {
            name: preview.chosen[0].name.clone(),
            index: 0,
            total: units.len(),
        });
        let outcome = fixtures::all_gone(preview);
        self.executed.lock().unwrap().push(units);
        Box::pin(async move { Ok(outcome) })
    }
}

struct FakeInsights;

fn unused<T>() -> PortFuture<'static, Result<T, String>> {
    Box::pin(async { Err("not part of this test".to_string()) })
}

impl InsightQueries for FakeInsights {
    fn status(&self) -> PortFuture<'_, Result<MachineStatus, String>> {
        Box::pin(async { Ok(status()) })
    }
    fn listeners(&self) -> PortFuture<'_, Result<Vec<DevelopmentListener>, String>> {
        unused()
    }
    fn history(&self) -> PortFuture<'_, Result<Vec<CleanupHistoryEntry>, String>> {
        unused()
    }
    fn ai_usage(
        &self,
        _: bool,
        _: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<AiUsageSnapshot, String>> {
        unused()
    }
    fn large_files(
        &self,
        _: LargeFileScanRequest,
        _: Arc<dyn ActivityPort>,
    ) -> PortFuture<'_, Result<LargeFileScanResult, String>> {
        unused()
    }
    fn installed_apps(&self) -> PortFuture<'_, Result<InstalledAppInventory, String>> {
        unused()
    }
    fn docker(&self) -> PortFuture<'_, Result<DockerStatus, String>> {
        unused()
    }
}

fn status() -> MachineStatus {
    MachineStatus {
        disk: DiskMetrics {
            mount_point: "/".to_string(),
            total_bytes: 228 << 30,
            used_bytes: 160 << 30,
            free_bytes: 68 << 30,
            available_bytes: 68 << 30,
            percent_used: 70.0,
        },
        memory: MemoryMetrics {
            total_bytes: 16 << 30,
            used_bytes: 9 << 30,
            available_bytes: 7 << 30,
            free_bytes: 1 << 30,
            compressed_bytes: 0,
            swap_used_bytes: 0,
            swap_total_bytes: 0,
            pressure: MemoryPressure::Normal,
            top_processes: Vec::new(),
            busiest_apps: None,
            timestamp: 0,
        },
        last_cleanup: None,
    }
}

/// Runs the real loop and hands `person` the keyboard once the list is up.
fn session(
    clean: Arc<FakeClean>,
    person: impl FnOnce(&dyn Fn(Message)) + Send + 'static,
) -> (i32, super::Totals) {
    let (sender, receiver) = channel();
    let jobs = Jobs {
        clean: clean.clone(),
        insights: Arc::new(FakeInsights),
        sender: sender.clone(),
    };
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("test terminal");
    let hands = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        person(&press(sender));
    });
    let result = drive(&mut terminal, &LOOK, &jobs, &receiver).expect("the loop ends cleanly");
    hands.join().expect("the person finished");
    result
}

/// Sends a key and leaves the loop time to act on it, as a person does.
fn press(sender: Sender<Message>) -> impl Fn(Message) {
    move |message| {
        std::thread::sleep(Duration::from_millis(60));
        let _ = sender.send(message);
    }
}

// --- Removal, through the real loop --------------------------------------------

#[test]
fn a_cancelled_confirmation_removes_nothing() {
    for cancel in [KeyCode::Esc, KeyCode::Char('n'), KeyCode::Char('q')] {
        let clean = Arc::new(FakeClean::default());
        let (code, totals) = session(clean.clone(), move |press| {
            press(letter('c'));
            // Enter is not an answer, and neither is y once it is closed.
            press(key(KeyCode::Enter));
            std::thread::sleep(READING_TIME * 2);
            press(key(cancel));
            press(letter('y'));
            press(letter('q'));
        });
        assert_eq!(code, 0);
        assert_eq!(totals, super::Totals::default());
        assert!(clean.executed.lock().unwrap().is_empty());
    }
}

#[test]
fn a_confirmed_run_executes_once_with_exactly_the_named_units() {
    let clean = Arc::new(FakeClean::default());
    let (code, totals) = session(clean.clone(), |press| {
        // Group, then the largest cache: leave that one out.
        press(key(KeyCode::Down));
        press(letter(' '));
        press(letter('c'));
        std::thread::sleep(READING_TIME * 2);
        press(letter('y'));
        // A second y has nothing to answer.
        press(letter('y'));
        std::thread::sleep(Duration::from_millis(500));
        press(letter('q'));
    });
    assert_eq!(code, 0);
    assert_eq!(
        *clean.executed.lock().unwrap(),
        [["npm".to_string(), "project:aa".to_string()]]
    );
    assert_eq!(totals.removed, 2);
    assert_eq!(*clean.previews.lock().unwrap(), 1, "no second scan");
}

#[test]
fn a_scan_that_panics_is_reported_instead_of_waiting_forever() {
    let clean = Arc::new(FakeClean {
        panics: true,
        ..FakeClean::default()
    });
    let (code, _) = session(clean, |press| {
        std::thread::sleep(Duration::from_millis(500));
        press(letter('q'));
    });
    assert_eq!(code, 0);
}

// --- Rules ----------------------------------------------------------------------

#[test]
fn y_does_nothing_unless_a_confirmation_has_been_readable() {
    let (mut app, now) = listing(preview());
    assert!(app.update(letter('y'), now).is_empty());
    app.update(letter('c'), now);
    // Typed ahead: the question has only just appeared.
    assert!(app.update(letter('y'), now).is_empty());
    assert!(matches!(app.stage, Stage::Confirming { .. }));
    // The window became too small to show it.
    let read = later(now, READING_TIME);
    app.update(Message::Resized(30, 8), read);
    assert!(app.update(letter('y'), read).is_empty());
    app.update(Message::Resized(80, 24), read);
    // Ctrl-Y is another key.
    let chord = Message::Key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::CONTROL));
    assert!(app.update(chord, read).is_empty());

    let effects = app.update(letter('y'), read);
    let [Effect::Remove(frozen)] = effects.as_slice() else {
        panic!("one removal starts: {effects:?}");
    };
    assert_eq!(frozen.chosen.len(), 3);
}

#[test]
fn an_empty_selection_is_never_the_whole_set() {
    let none = preview().narrowed_to(&[]).expect("an empty narrowing");
    assert!(none.chosen.is_empty());
    assert_eq!(none.total_bytes, 0);
    assert!(preview().narrowed_to(&["/etc".to_string()]).is_err());

    let (mut app, now) = listing(preview());
    app.update(letter('a'), now);
    assert_eq!(app.selected(), (0, 0));
    app.update(letter('c'), now);
    assert!(matches!(app.stage, Stage::Listing));
    assert_eq!(app.notice, Some("Nothing is selected."));
}

#[test]
fn an_old_list_must_be_checked_again() {
    let (mut app, now) = listing(preview());
    let old = later(now, Duration::from_secs(300));
    app.update(letter('c'), old);
    assert!(matches!(app.stage, Stage::Listing));

    // It can also grow old while the question is open.
    let almost = later(now, Duration::from_secs(299));
    app.update(letter('c'), almost);
    assert!(matches!(app.stage, Stage::Confirming { .. }));
    assert!(app.update(letter('y'), old).is_empty());
    assert!(matches!(app.stage, Stage::Listing));
}

#[test]
fn what_was_left_out_stays_out_after_checking_again() {
    let (mut app, now) = listing(preview());
    app.update(key(KeyCode::Down), now);
    app.update(letter(' '), now);
    assert_eq!(app.selected().0, 2);
    assert_eq!(app.update(letter('r'), now), [Effect::Preview]);
    app.update(Message::Previewed(Ok(Box::new(preview()))), now);
    assert_eq!(app.selected().0, 2);
    assert!(app.left_out.contains("brew"));
}

#[test]
fn what_was_left_out_also_holds_back_a_bigger_unit_around_it() {
    let (mut app, now) = listing(preview());
    app.left_out.insert("project:aa".to_string());
    // By the next check its project is a finished worktree.
    let mut again = preview_of(vec![
        unit("npm", Source::Cache, "npm cache", 512 << 20),
        unit("worktree:bb", Source::Worktree, "app", 4 << 30),
    ]);
    again.covered = vec![Covered {
        reference: "project:aa".to_string(),
        within: "worktree:bb".to_string(),
    }];
    app.update(Message::Previewed(Ok(Box::new(again))), now);
    assert_eq!(app.selected(), (1, 512 << 20));
    app.update(letter('c'), now);
    let Stage::Confirming { frozen, .. } = &app.stage else {
        panic!("the cache is still selected");
    };
    assert_eq!(frozen.chosen.len(), 1);
    assert_eq!(frozen.chosen[0].reference, "npm");
}

#[test]
fn space_on_a_group_leaves_all_of_it_out() {
    let (mut app, now) = listing(preview());
    app.update(letter(' '), now);
    assert_eq!(app.selected(), (1, 3 << 30));
    let drawn = screen(&mut app, 80, 24);
    assert!(drawn.contains("[ ] Dusty · caches"), "{drawn}");
    app.update(letter(' '), now);
    assert_eq!(app.selected().0, 3);
}

#[test]
fn progress_counts_across_the_parts_of_a_run() {
    let (mut app, now) = listing(preview());
    app.update(letter('c'), now);
    app.update(letter('y'), later(now, READING_TIME));
    let removing = |name: &str, index, total| {
        Message::Activity(Activity::Removing {
            name: name.to_string(),
            index,
            total,
        })
    };
    for (message, expected) in [
        (removing("npm cache", 0, 2), 0),
        (removing("Homebrew downloads", 1, 2), 1),
        // The project part counts from zero again.
        (removing("project build output", 0, 1), 2),
    ] {
        app.update(message, now);
        let Stage::Removing { progress, .. } = &app.stage else {
            panic!("still removing");
        };
        assert_eq!(progress.passed, expected);
    }
    let drawn = screen(&mut app, 80, 24);
    assert!(drawn.contains("3 of 3"), "{drawn}");
}

#[test]
fn leaving_waits_for_a_removal_unless_asked_twice() {
    let start = || {
        let (mut app, now) = listing(preview());
        app.update(letter('c'), now);
        app.update(letter('y'), later(now, READING_TIME));
        app.update(interrupt(), now);
        assert_eq!(app.exit, None, "the removal is still running");
        (app, now)
    };
    let (mut patient, now) = start();
    let drawn = screen(&mut patient, 80, 24);
    assert!(drawn.contains("Leaving when this finishes"), "{drawn}");
    patient.update(Message::Removed(Ok(CleanOutcome::default())), now);
    assert_eq!(patient.exit, Some(0));
    assert!(!patient.totals.abandoned);

    let (mut hurried, now) = start();
    hurried.update(interrupt(), now);
    assert_eq!(hurried.exit, Some(130));
    assert!(farewell(&hurried.totals)
        .iter()
        .any(|line| line.contains("partly removed")));
}

#[test]
fn a_run_that_kept_or_stopped_says_so_and_exits_one() {
    let run = |result| {
        let (mut app, now) = listing(preview());
        app.update(letter('c'), now);
        app.update(letter('y'), later(now, READING_TIME));
        app.update(Message::Removed(result), now);
        let drawn = screen(&mut app, 80, 24);
        app.update(letter('q'), now);
        (drawn, app.exit)
    };
    let (kept, code) = run(Ok(fixtures::one_of_each()));
    for said in [
        "Removed 1 item and part of 1 more · 1 GB",
        "Partly removed: 1",
        "Stopped midway.",
        "Left alone: 1",
        "A build is using it.",
        "Not removed: 1",
        "Permission denied.",
    ] {
        assert!(kept.contains(said), "{said}: {kept}");
    }
    assert_eq!(code, Some(1));

    let (stopped, code) = run(Err("Scan expired.".to_string().into()));
    assert!(
        stopped.contains("Some items may already be gone"),
        "{stopped}"
    );
    assert_eq!(code, Some(1));
}

#[test]
fn the_line_left_in_the_terminal_counts_a_run_like_the_screen_did() {
    let (mut app, now) = listing(preview());
    app.update(letter('c'), now);
    app.update(letter('y'), later(now, READING_TIME));
    app.update(Message::Removed(Ok(fixtures::one_of_each())), now);
    assert_eq!(
        farewell(&app.totals),
        [
            "neati removed 1 item and part of 1 more (1 GB).",
            "3 stayed, whole or in part. Run `neati clean` to see what is left.",
        ]
    );
}

#[test]
fn the_read_only_panes_are_read_when_opened_and_never_by_a_clock() {
    let (mut app, now) = listing(preview());
    assert_eq!(app.clock(), None, "a list on screen runs no timer");
    assert!(app.update(Message::Tick, now).is_empty());
    assert_eq!(
        app.update(letter('2'), now),
        [Effect::ReadUsage { refresh: false }]
    );
    assert_eq!(app.clock(), None);
    app.update(Message::Usage(Err("no".to_string())), now);
    app.update(letter('1'), now);
    assert!(app.update(letter('2'), now).is_empty(), "already read");
    assert_eq!(
        app.update(letter('r'), now),
        [Effect::ReadUsage { refresh: true }]
    );
    app.update(Message::Status(Ok(status())), now);
    assert_eq!(
        app.update(letter('3'), now),
        [Effect::ReadListeners, Effect::ReadHistory]
    );
    assert!(matches!(app.listeners, Reading::Loading));
    assert_eq!(app.pane, Pane::System);
}

#[test]
fn usage_shows_every_account_even_when_the_default_one_answered_too_late() {
    let (mut app, now) = listing(preview());
    app.update(letter('2'), now);
    app.update(Message::Usage(Ok(late_default_account())), now);
    let text = screen(&mut app, 80, 30);
    for shown in [
        "Collection timed out.",
        "Claude Code · Work",
        "81% used",
        "Claude Code · Client",
        "Signed out.",
    ] {
        assert!(text.contains(shown), "{shown} is missing in\n{text}");
    }
}

#[test]
fn usage_says_spent_only_while_it_is() {
    let (mut app, now) = listing(preview());
    app.update(letter('2'), now);
    let reading = |used_percent: f64, resets_at: Option<u64>| {
        let mut snapshot = late_default_account();
        let window = &mut snapshot.providers[0].accounts[0].windows[0];
        window.used_percent = used_percent;
        window.resets_at = resets_at;
        Message::Usage(Ok(snapshot))
    };
    let later = neati_platform::unix_timestamp() + 7_200;
    for (used, resets_at, shown) in [
        (99.6, None, "99% used"),
        (100.0, Some(later), "100% used"),
        (100.0, Some(1), "has reset"),
    ] {
        app.update(reading(used, resets_at), now);
        let text = screen(&mut app, 80, 30);
        assert!(text.contains(shown), "{shown} is missing in\n{text}");
        assert_eq!(text.contains("100% used"), shown == "100% used", "{text}");
    }
}

#[test]
fn a_korean_keyboard_gets_a_hint_instead_of_silence() {
    let (mut app, now) = listing(preview());
    app.update(letter('ㅂ'), now);
    assert_eq!(app.exit, None);
    assert!(app.notice.expect("a hint").contains("English keyboard"));
}

#[test]
fn a_folded_group_is_one_line_and_still_in_the_run() {
    let (mut app, now) = listing(preview());
    // From a unit inside it: the group's own line becomes the current row.
    app.update(key(KeyCode::Down), now);
    assert!(app.update(key(KeyCode::Enter), now).is_empty());
    assert_eq!(app.selected(), (3, (512 << 20) + (5 << 30)));
    let drawn = screen(&mut app, 80, 24);
    assert!(
        drawn.contains("> [x] Dusty · caches  2 of 2 · 2.5 GB · folded, Enter opens"),
        "{drawn}"
    );
    assert!(!drawn.contains("npm cache"), "{drawn}");

    // Checking again keeps it folded, and the confirmation still names all.
    app.update(letter('r'), now);
    app.update(Message::Previewed(Ok(Box::new(preview()))), now);
    assert!(!screen(&mut app, 80, 24).contains("npm cache"));
    app.update(letter('c'), now);
    assert!(screen(&mut app, 80, 24).contains("npm cache"));
    app.update(key(KeyCode::Esc), now);

    app.update(key(KeyCode::Enter), now);
    assert!(screen(&mut app, 80, 24).contains("npm cache"));
}

#[test]
fn the_crew_only_move_while_something_runs_and_can_be_seen() {
    let now = Now::read();
    let step = later(now, crew::STEP);
    let mut app = App::new((80, 24), now);
    app.start();
    assert_eq!(app.clock(), Some(crew::STEP));
    let still = screen(&mut app, 80, 24);
    app.update(Message::Tick, step);
    assert_ne!(screen(&mut app, 80, 24), still);

    // Out of sight, only the seconds count.
    app.update(letter('3'), now);
    assert_eq!(app.clock(), Some(Duration::from_secs(1)));
    app.update(letter('1'), now);
    app.update(Message::Resized(50, 16), now);
    assert_eq!(app.clock(), Some(Duration::from_secs(1)));
    app.update(Message::Resized(80, 24), now);

    app.update(Message::Previewed(Ok(Box::new(preview()))), now);
    assert_eq!(app.clock(), None);
    let still = screen(&mut app, 80, 24);
    app.update(Message::Tick, step);
    assert_eq!(screen(&mut app, 80, 24), still);
}

#[test]
fn the_screen_says_whose_part_is_running() {
    let now = Now::read();
    let mut app = App::new((80, 24), now);
    app.start();
    app.update(Message::Entered(Source::Project), now);
    let drawn = screen(&mut app, 80, 24);
    let states = drawn
        .lines()
        .find(|line| line.contains("checking…"))
        .expect("the states");
    let at = |what| states.find(what).expect(what);
    assert!(at("checked") < at("checking…") && at("checking…") < at("worktrees"));
}

// --- Screens ----------------------------------------------------------------------

#[test]
fn the_list_shows_groups_sizes_and_the_current_path() {
    let (mut app, now) = listing(preview());
    app.update(Message::Status(Ok(status())), now);
    app.update(key(KeyCode::Down), now);
    let drawn = screen(&mut app, 80, 24);
    for expected in [
        "68 GB free of 228 GB",
        "[1 Clean]",
        "3 of 3 selected · 5.5 GB",
        "12 more (30 GB) to review in the app",
        "Tools fill them again when they need them.",
        "[x] Dusty · caches  2 of 2 · 2.5 GB",
        ">   [x]      2 GB  Homebrew downloads",
        "[x] Bricks · projects  1 of 1 · 3 GB",
        "3 GB  한글-프로젝트",
        "Twig · worktrees",
        "the worktree rule is off",
        "~/brew/Homebrew downloads",
        "c clean 5.5 GB…",
    ] {
        assert!(drawn.contains(expected), "missing {expected:?} in\n{drawn}");
    }
    // Largest first inside a group.
    assert!(drawn.find("Homebrew downloads") < drawn.find("npm cache"));
}

#[test]
fn the_confirmation_names_every_unit_even_when_it_must_scroll() {
    let many: Vec<Candidate> = (0..30)
        .map(|index| {
            unit(
                &format!("cache-{index:02}"),
                Source::Cache,
                &format!("Cache number {index:02}"),
                (100 - index) << 20,
            )
        })
        .collect();
    let (mut app, now) = listing(preview_of(many));
    app.update(letter('c'), now);
    let mut seen = String::new();
    for _ in 0..30 {
        let drawn = screen(&mut app, 80, 24);
        assert!(drawn.contains("Remove 30 items"));
        assert!(drawn.contains("This cannot be undone."));
        seen.push_str(&drawn);
        app.update(key(KeyCode::PageDown), now);
    }
    for index in 0..30 {
        assert!(seen.contains(&format!("Cache number {index:02}")));
        assert!(seen.contains(&format!("~/cache-{index:02}/")));
    }
    assert!(seen.contains("more below"));
}

#[test]
fn a_change_behind_an_open_question_does_not_change_the_question() {
    let (mut app, now) = listing(preview());
    app.update(letter('c'), now);
    // Space and a belong to the list, which the question covers.
    app.update(letter(' '), now);
    app.update(letter('a'), now);
    let drawn = screen(&mut app, 80, 24);
    assert!(
        drawn.contains("Remove 3 items (5.5 GB) permanently?"),
        "{drawn}"
    );
    for name in ["npm cache", "Homebrew downloads", "한글-프로젝트"] {
        assert!(drawn.contains(name), "{drawn}");
    }
}

#[test]
fn every_screen_holds_at_every_size() {
    let long = "아주-긴-프로젝트-이름".repeat(8);
    for (columns, rows) in [(1, 1), (39, 20), (40, 14), (57, 16), (80, 24), (200, 60)] {
        let (mut app, now) = listing(preview_of(vec![
            unit("a", Source::Project, &long, 3 << 30),
            unit("b", Source::Cache, "cache\u{1b}[31m", 1),
        ]));
        app.update(Message::Resized(columns, rows), now);
        for code in ['?', '?', '2', '3', '1', 'c', 'y'] {
            let drawn = screen(&mut app, columns, rows);
            assert!(!drawn.contains('\u{1b}'));
            app.update(letter(code), later(now, READING_TIME));
        }
        let small = screen(&mut app, columns, rows);
        assert_eq!(small.contains("too small"), columns == 39, "{small}");
    }
}

#[test]
fn a_wide_name_keeps_the_next_column_in_place() {
    let (mut app, _) = listing(preview());
    let drawn = screen(&mut app, 80, 24);
    let column_of = |name: &str, kind: &str| {
        let line = drawn
            .lines()
            .find(|line| line.contains(name))
            .expect("the unit's row");
        width(&line[..line.find(kind).expect("its kind")])
    };
    assert_eq!(
        column_of("한글-프로젝트", "Rust build output"),
        column_of("npm cache", "Developer tools")
    );
}

#[test]
fn no_color_leaves_every_cell_in_the_terminals_own_colours() {
    let (mut app, now) = listing(preview());
    let colours = |color: bool, app: &mut App| {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("test terminal");
        let look = Look { home: None, color };
        terminal
            .draw(|frame| draw(frame, app, &look))
            .expect("drawn");
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .filter(|cell| cell.fg != Color::Reset || cell.bg != Color::Reset)
            .count()
    };
    assert_eq!(colours(false, &mut app), 0);
    assert!(colours(true, &mut app) > 0);
    app.update(letter('c'), now);
    assert_eq!(colours(false, &mut app), 0);
}
