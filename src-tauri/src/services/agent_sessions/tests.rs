//! The session use case through its port, in a fixture home (#508, #509).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use neati_platform::path_algebra::PathFlavor;
use neati_platform::PlatformEnvironment;

use super::desk::SessionDesk;
use super::ports::{ExportConsent, SessionLibrary, SessionSelection};
use super::{resolve, AgentSessionLibrary};
use crate::agent_sessions::inventory::{
    DiscoveredSession, Discovery, InventoryLimits, SessionFile,
};
use crate::agent_sessions::picker::BundlePicker;
use crate::agent_sessions::SessionCancel;
use crate::models::{AgentSessionTool, PlatformKind, SessionRemap};

const ID: &str = "0b5c7e2a-1111-4c3e-9a1b-2c3d4e5f6a7b";

fn environment(home: &Path) -> Arc<PlatformEnvironment> {
    Arc::new(
        PlatformEnvironment::simulated(PathFlavor::Posix)
            .with_platform(PlatformKind::Macos)
            .with_home(home),
    )
}

fn home_with_session(secret: bool) -> tempfile::TempDir {
    // macOS states its temporary folder through a link, which removal refuses.
    let home = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let folder = home.path().join(".claude/projects/-work-app");
    std::fs::create_dir_all(&folder).unwrap();
    let extra = if secret {
        format!(
            " token {}",
            crate::agent_sessions::secrets::fake_token("ghp_", 36)
        )
    } else {
        String::new()
    };
    std::fs::write(
        folder.join(format!("{ID}.jsonl")),
        format!(
            "{{\"type\":\"user\",\"cwd\":\"/work/app\",\"sessionId\":\"{ID}\",\"timestamp\":\"2026-11-20T09:00:00Z\",\"message\":{{\"role\":\"user\",\"content\":\"hello{extra}\"}}}}\n"
        ),
    )
    .unwrap();
    home
}

struct FakePicker {
    destination: Mutex<Option<PathBuf>>,
    bundle: Mutex<Option<PathBuf>>,
}

impl BundlePicker for FakePicker {
    fn export_destination(&self) -> Result<Option<PathBuf>, String> {
        Ok(self.destination.lock().unwrap().clone())
    }
    fn bundle_to_import(&self) -> Result<Option<PathBuf>, String> {
        Ok(self.bundle.lock().unwrap().clone())
    }
    fn project_folder(&self) -> Result<Option<PathBuf>, String> {
        Ok(Some(PathBuf::from("/work/new")))
    }
}

fn desk(home: &Path) -> (SessionDesk, Arc<FakePicker>) {
    let picker = Arc::new(FakePicker {
        destination: Mutex::new(None),
        bundle: Mutex::new(None),
    });
    let library: Arc<dyn SessionLibrary> = Arc::new(AgentSessionLibrary::new(environment(home)));
    let care = Arc::new(care(home, Vec::new()));
    (
        SessionDesk::new(library, care.clone(), care, picker.clone()),
        picker,
    )
}

fn session(key: &str, id: &str) -> DiscoveredSession {
    DiscoveredSession {
        tool: AgentSessionTool::Codex,
        key: key.to_string(),
        session_id: id.to_string(),
        files: vec![SessionFile {
            path: PathBuf::from("/x"),
            relative: "sessions/x.jsonl".into(),
            size: 1,
        }],
        whole: true,
        cwd: None,
        title: None,
        started_at: None,
        last_activity_at: None,
        dates_from_records: false,
        modified: None,
        archived: false,
        issue: None,
        claude_folder: None,
    }
}

#[test]
fn references_resolve_by_key_or_unique_id_and_refuse_otherwise() {
    let mut discovery = Discovery {
        sessions: vec![session("k1", "a"), session("k2", "b"), session("k3", "b")],
        ..Discovery::default()
    };
    let only = |discovery: &Discovery, references: &[&str]| {
        let references: Vec<String> = references.iter().map(|one| one.to_string()).collect();
        resolve(discovery, &references)
            .map(|chosen| chosen.into_iter().map(|one| one.key).collect::<Vec<_>>())
    };
    assert_eq!(only(&discovery, &["k1", "k3"]).unwrap(), ["k1", "k3"]);
    assert_eq!(only(&discovery, &["a"]).unwrap(), ["k1"]);
    assert!(only(&discovery, &["b"])
        .unwrap_err()
        .contains("more than one"));
    assert!(only(&discovery, &[]).is_err());
    assert_eq!(
        only(&discovery, &["k1", "nope"]).unwrap_err(),
        "nope is not a session neati can find. Nothing was changed."
    );
    discovery.missing = vec!["Codex: 1 file or folder could not be read.".into()];
    assert_eq!(
        only(&discovery, &["nope"]).unwrap_err(),
        "nope is not a session neati can find. Codex: 1 file or folder could not be read. \
         Nothing was changed."
    );
}

#[test]
fn the_library_reads_the_stated_home_only() {
    let home = home_with_session(false);
    let library = AgentSessionLibrary::new(environment(home.path()));
    let inventory =
        tauri::async_runtime::block_on(library.inventory(SessionCancel::new())).unwrap();
    assert_eq!(inventory.projects.len(), 1);
    assert_eq!(inventory.projects[0].cwd.as_deref(), Some("/work/app"));
    assert_eq!(
        inventory.projects[0].sessions[0].title.as_deref(),
        Some("hello")
    );

    let homeless =
        AgentSessionLibrary::new(Arc::new(PlatformEnvironment::simulated(PathFlavor::Posix)));
    assert!(tauri::async_runtime::block_on(homeless.inventory(SessionCancel::new())).is_err());
}

#[test]
fn the_window_desk_reads_through_the_port_and_a_stop_without_a_read_is_harmless() {
    let home = home_with_session(false);
    let (desk, _) = desk(home.path());
    desk.cancel();
    let inventory = tauri::async_runtime::block_on(desk.inventory()).unwrap();
    assert_eq!(
        inventory.tools.iter().filter(|tool| tool.present).count(),
        1
    );
    assert!(!inventory.cancelled);
    assert!(
        desk.is_idle(),
        "a finished read leaves no stop signal behind"
    );
}

#[test]
fn the_window_export_needs_confirmation_for_findings_and_survives_a_closed_dialog() {
    let home = home_with_session(true);
    let (desk, picker) = desk(home.path());
    let key = tauri::async_runtime::block_on(desk.inventory())
        .unwrap()
        .projects[0]
        .sessions[0]
        .key
        .clone();
    let preview = tauri::async_runtime::block_on(desk.prepare_export(vec![key])).unwrap();
    assert_eq!(preview.sessions, 1);
    assert_eq!(preview.findings.len(), 1);

    // Findings without confirmation are refused before any dialog opens.
    assert!(tauri::async_runtime::block_on(desk.export(preview.id, false)).is_err());
    // A closed dialog writes nothing and keeps the preview.
    assert_eq!(
        tauri::async_runtime::block_on(desk.export(preview.id, true)).unwrap(),
        None
    );
    let out = tempfile::tempdir().unwrap();
    let destination = out.path().join("s.neati-sessions");
    *picker.destination.lock().unwrap() = Some(destination.clone());
    let outcome = tauri::async_runtime::block_on(desk.export(preview.id, true))
        .unwrap()
        .expect("written");
    assert_eq!(outcome.sessions, 1);
    assert!(destination.is_file());
    // The preview is consumed.
    assert!(tauri::async_runtime::block_on(desk.export(preview.id, true)).is_err());

    // The bundle opens and imports into another home, once.
    let other = tempfile::tempdir().unwrap();
    let (importer, picker) = self::desk(other.path());
    assert_eq!(
        tauri::async_runtime::block_on(importer.open_bundle()).unwrap(),
        None
    );
    *picker.bundle.lock().unwrap() = Some(destination);
    let review = tauri::async_runtime::block_on(importer.open_bundle())
        .unwrap()
        .expect("opened");
    assert_eq!(review.sessions.len(), 1);
    assert_eq!(review.sessions[0].existing_files, 0);
    // A folder that no dialog returned is refused, and the bundle stays held.
    let made_up = SessionRemap {
        from: "/work/old".to_string(),
        to: "/work/elsewhere".to_string(),
    };
    assert!(tauri::async_runtime::block_on(importer.import(review.id, vec![made_up])).is_err());
    let imported = tauri::async_runtime::block_on(importer.import(review.id, vec![])).unwrap();
    assert_eq!(imported.written_files, 1);
    assert!(tauri::async_runtime::block_on(importer.import(review.id, vec![])).is_err());
    assert!(
        desk.is_idle() && importer.is_idle(),
        "finished operations leave no stop signal"
    );
    assert_eq!(
        tauri::async_runtime::block_on(importer.pick_project_folder()).unwrap(),
        Some("/work/new".to_string())
    );
    assert!(tauri::async_runtime::block_on(importer.prepare_export(vec![])).is_err());
}

// ---------------------------------------------------------------------------
// Keeping and deleting a conversation (#588).

use super::care::{RemovalAdapters, SessionCareService};
use super::ports::{DeleteSession, KeepSessions};
use crate::agent_leftovers::rule::SessionMarks;
use crate::agent_leftovers::{ObservedProcess, ProcessTable};
use crate::agent_sessions::retention::{retention, RetentionSources};
use crate::models::{KeptCopyState, SessionRetentionSource};
use neati_platform::open_files::OpenFileState;

struct StatedProcesses(Vec<ObservedProcess>);

impl ProcessTable for StatedProcesses {
    fn observe(&self) -> Result<Vec<ObservedProcess>, String> {
        Ok(self.0.clone())
    }
    fn request_stop(&self, _: u32) -> Result<(), String> {
        panic!("deleting a conversation never stops a process")
    }
    fn pause(&self, _: std::time::Duration) {}
    fn own_pid(&self) -> u32 {
        1
    }
}

fn an_hour_later() -> u64 {
    neati_platform::unix_timestamp() + 3_600
}

fn care_with(
    home: &Path,
    processes: Vec<ObservedProcess>,
    use_state: OpenFileState,
) -> SessionCareService {
    SessionCareService::new(
        environment(home),
        RemovalAdapters {
            processes: Arc::new(StatedProcesses(processes)),
            use_probe: Arc::new(move |paths| vec![use_state; paths.len()]),
            backend: Arc::new(neati_platform::NativeRemovalBackend),
        },
    )
    .with_clock(an_hour_later)
}

fn care(home: &Path, processes: Vec<ObservedProcess>) -> SessionCareService {
    care_with(home, processes, OpenFileState::Idle)
}

fn agent(working_directory: Option<&str>) -> ObservedProcess {
    ObservedProcess {
        pid: 40,
        parent: Some(1),
        own_user: true,
        started_at: 1,
        name: "claude".into(),
        executable: Some("/opt/claude".into()),
        working_directory: working_directory.map(PathBuf::from),
        has_terminal: Some(true),
        memory_bytes: 1,
        is_agent: true,
        is_claude: true,
        marks: SessionMarks::default(),
        runs: None,
    }
}

fn project_folder(home: &Path) -> PathBuf {
    home.join(".claude/projects/-work-app")
}

fn main_file(home: &Path) -> PathBuf {
    project_folder(home).join(format!("{ID}.jsonl"))
}

fn only_key(desk: &SessionDesk) -> String {
    tauri::async_runtime::block_on(desk.inventory())
        .unwrap()
        .projects[0]
        .sessions[0]
        .key
        .clone()
}

#[test]
fn a_kept_copy_outlives_the_session_and_brings_it_back() {
    let home = home_with_session(true);
    let (desk, _) = desk(home.path());
    let key = only_key(&desk);
    let original = std::fs::read(main_file(home.path())).unwrap();

    let first = tauri::async_runtime::block_on(desk.keep(vec![key.clone()])).unwrap();
    assert_eq!((first.kept, first.already_kept), (1, 0));
    assert!(first.failed.is_empty());
    let again = tauri::async_runtime::block_on(desk.keep(vec![key])).unwrap();
    assert_eq!((again.kept, again.already_kept), (0, 1));
    assert_eq!(std::fs::read(main_file(home.path())).unwrap(), original);

    let inventory = tauri::async_runtime::block_on(desk.inventory()).unwrap();
    assert_eq!(
        inventory.projects[0].sessions[0].kept,
        Some(KeptCopyState::Current)
    );
    assert_eq!(inventory.kept_copies.len(), 1);
    assert!(inventory.kept_copies[0].original_present);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let copy = care(home.path(), vec![])
            .copy_path(&inventory.kept_copies[0].id)
            .unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&copy), 0o600);
        assert_eq!(mode(copy.parent().unwrap()), 0o700);
    }

    // The tool deletes its own file; the copy still lists and restores it.
    std::fs::remove_file(main_file(home.path())).unwrap();
    let gone = tauri::async_runtime::block_on(desk.inventory()).unwrap();
    assert!(gone.projects.is_empty());
    let copy = &gone.kept_copies[0];
    assert!(!copy.original_present);
    let review = tauri::async_runtime::block_on(desk.open_kept(&copy.id)).unwrap();
    tauri::async_runtime::block_on(desk.import(review.id, vec![])).unwrap();
    assert_eq!(std::fs::read(main_file(home.path())).unwrap(), original);
}

#[test]
fn a_copy_that_was_never_read_back_is_written_again() {
    let home = home_with_session(true);
    let (desk, _) = desk(home.path());
    let key = only_key(&desk);
    tauri::async_runtime::block_on(desk.keep(vec![key.clone()])).unwrap();
    let id = tauri::async_runtime::block_on(desk.inventory())
        .unwrap()
        .kept_copies[0]
        .id
        .clone();
    let copy = care(home.path(), vec![]).copy_path(&id).unwrap();
    let whole = std::fs::read(&copy).unwrap();
    let index = copy.with_file_name("index.json");

    // Cut off before it was listed: the broken file must not pass as a copy.
    std::fs::write(&copy, &whole[..whole.len() / 2]).unwrap();
    std::fs::remove_file(&index).unwrap();
    let again = tauri::async_runtime::block_on(desk.keep(vec![key.clone()])).unwrap();
    assert_eq!((again.kept, again.already_kept), (1, 0));
    tauri::async_runtime::block_on(desk.open_kept(&id)).unwrap();
    let mut left: Vec<_> = std::fs::read_dir(copy.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, [id.clone(), "index.json".to_string()]);

    // Whole but unlisted: it is listed, not written twice.
    std::fs::remove_file(&index).unwrap();
    let listed = tauri::async_runtime::block_on(desk.keep(vec![key])).unwrap();
    assert_eq!((listed.kept, listed.already_kept), (0, 1));
}

#[test]
fn a_session_that_went_on_has_an_older_copy_and_keeps_both() {
    let home = home_with_session(false);
    let (desk, _) = desk(home.path());
    let key = only_key(&desk);
    tauri::async_runtime::block_on(desk.keep(vec![key.clone()])).unwrap();
    let file = std::fs::File::options()
        .append(true)
        .open(main_file(home.path()))
        .unwrap();
    file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(120))
        .unwrap();
    let state = || {
        tauri::async_runtime::block_on(desk.inventory())
            .unwrap()
            .projects[0]
            .sessions[0]
            .kept
    };
    assert_eq!(state(), Some(KeptCopyState::Older));
    tauri::async_runtime::block_on(desk.keep(vec![key])).unwrap();
    assert_eq!(state(), Some(KeptCopyState::Current));
    let copies = tauri::async_runtime::block_on(desk.inventory())
        .unwrap()
        .kept_copies;
    assert_eq!(copies.len(), 2);
}

fn side_file(home: &Path, name: &str) -> PathBuf {
    let path = project_folder(home).join(ID).join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    path
}

/// Writes a side file as if the session had gone on after `care`'s clock.
fn write_later(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    let later = std::time::UNIX_EPOCH + std::time::Duration::from_secs(an_hour_later() + 60);
    std::fs::File::options()
        .append(true)
        .open(path)
        .unwrap()
        .set_modified(later)
        .unwrap();
}

/// What the list says about the copy, and what the delete question says.
fn copy_states(home: &Path) -> (Option<KeptCopyState>, Option<KeptCopyState>) {
    let (desk, _) = desk(home);
    let listed = tauri::async_runtime::block_on(desk.inventory())
        .unwrap()
        .projects[0]
        .sessions[0]
        .kept;
    let much_later = || an_hour_later() + 7_200;
    let asked = care(home, vec![]).with_clock(much_later);
    let (_, preview) = tauri::async_runtime::block_on(asked.approve(ID.to_string())).unwrap();
    (listed, preview.kept)
}

fn keep_all(home: &Path) -> (u32, u32) {
    let outcome = tauri::async_runtime::block_on(
        care(home, vec![]).keep(vec![ID.to_string()], SessionCancel::new()),
    )
    .unwrap();
    assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
    (outcome.kept, outcome.already_kept)
}

/// The session's own file says nothing about the files beside it.
#[cfg(unix)]
#[test]
fn a_side_file_that_changed_after_keeping_makes_the_copy_an_older_one() {
    let current = Some(KeptCopyState::Current);
    let older = Some(KeptCopyState::Older);
    let add = |home: &Path| write_later(&side_file(home, "subagents/new.jsonl"), "{}\n");
    let edit = |home: &Path| write_later(&side_file(home, "tool-results/r1.txt"), "AFTER!");
    let remove = |home: &Path| {
        std::fs::remove_file(side_file(home, "tool-results/r1.txt")).unwrap();
    };
    let changes: [&dyn Fn(&Path); 3] = [&add, &edit, &remove];
    for change in changes {
        let home = home_with_session(false);
        std::fs::write(side_file(home.path(), "tool-results/r1.txt"), "before").unwrap();
        assert_eq!(keep_all(home.path()), (1, 0));
        assert_eq!(copy_states(home.path()), (current, current));
        change(home.path());
        assert_eq!(copy_states(home.path()), (older, older));
    }
}

/// A list goes by dates, which a program can set. The question does not.
#[cfg(unix)]
#[test]
fn the_delete_question_compares_content_and_not_dates() {
    for main in [true, false] {
        let home = home_with_session(false);
        std::fs::write(side_file(home.path(), "tool-results/r1.txt"), "before").unwrap();
        keep_all(home.path());
        let path = match main {
            true => main_file(home.path()),
            false => side_file(home.path(), "tool-results/r1.txt"),
        };
        let date = std::fs::metadata(&path).unwrap().modified().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.to_uppercase()).unwrap();
        let file = std::fs::File::options().append(true).open(&path).unwrap();
        file.set_modified(date).unwrap();
        assert_eq!(copy_states(home.path()).1, Some(KeptCopyState::Older));
    }
}

#[cfg(unix)]
#[test]
fn a_damaged_copy_is_never_offered_as_a_way_back() {
    let home = home_with_session(false);
    keep_all(home.path());
    let (desk, _) = desk(home.path());
    let id = tauri::async_runtime::block_on(desk.inventory())
        .unwrap()
        .kept_copies[0]
        .id
        .clone();
    let copy = care(home.path(), vec![]).copy_path(&id).unwrap();
    let whole = std::fs::read(&copy).unwrap();

    // Still listed in the index, and its table of contents is intact.
    let mut damaged = whole.clone();
    for byte in &mut damaged[60..90] {
        *byte ^= 0xff;
    }
    for bytes in [&damaged[..], &whole[..whole.len() / 2], b""] {
        std::fs::write(&copy, bytes).unwrap();
        assert_eq!(copy_states(home.path()).1, None, "{} bytes", bytes.len());
        // Keeping it again makes it whole in the same place.
        assert_eq!(keep_all(home.path()), (1, 0));
        assert_eq!(copy_states(home.path()).1, Some(KeptCopyState::Current));
    }
    std::fs::write(&copy, b"cut").unwrap();
    assert_eq!(copy_states(home.path()).0, None);
}

#[cfg(unix)]
#[test]
fn keeping_again_holds_every_file_and_leaves_the_earlier_copy() {
    let home = home_with_session(false);
    std::fs::write(side_file(home.path(), "tool-results/r1.txt"), "before").unwrap();
    keep_all(home.path());
    write_later(&side_file(home.path(), "tool-results/r1.txt"), "AFTER!");
    write_later(&side_file(home.path(), "subagents/new.jsonl"), "{}\n");
    assert_eq!(keep_all(home.path()), (1, 0));
    assert_eq!(keep_all(home.path()), (0, 1), "the same files once more");

    let files = |folder: &Path| -> Vec<(PathBuf, Vec<u8>)> {
        let mut files: Vec<_> = walkdir::WalkDir::new(folder)
            .into_iter()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_type().is_file())
            .map(|entry| {
                let path = entry.path().strip_prefix(folder).unwrap().to_path_buf();
                (path, std::fs::read(entry.path()).unwrap())
            })
            .collect();
        files.sort();
        files
    };
    let (desk, _) = desk(home.path());
    let original = files(&project_folder(home.path()));
    let copies = tauri::async_runtime::block_on(desk.inventory())
        .unwrap()
        .kept_copies;
    assert_eq!(copies.len(), 2);

    // Delete it the way the window does, and bring it back.
    let asked = care(home.path(), vec![]).with_clock(|| an_hour_later() + 7_200);
    let (approved, preview) =
        tauri::async_runtime::block_on(asked.approve(ID.to_string())).unwrap();
    assert_eq!(preview.kept, Some(KeptCopyState::Current));
    tauri::async_runtime::block_on(asked.delete(approved)).unwrap();
    assert!(files(&project_folder(home.path())).is_empty());
    let newest = copies.iter().find(|copy| copy.id.contains("-2.")).unwrap();
    let review = tauri::async_runtime::block_on(desk.open_kept(&newest.id)).unwrap();
    tauri::async_runtime::block_on(desk.import(review.id, vec![])).unwrap();
    assert_eq!(files(&project_folder(home.path())), original);
}

#[cfg(unix)]
#[test]
fn a_session_neati_cannot_list_whole_gets_no_copy() {
    let home = home_with_session(false);
    let side = side_file(home.path(), "link.txt");
    std::os::unix::fs::symlink(main_file(home.path()), &side).unwrap();
    let keep = || {
        tauri::async_runtime::block_on(
            care(home.path(), vec![]).keep(vec![ID.to_string()], SessionCancel::new()),
        )
        .unwrap()
    };
    let outcome = keep();
    assert_eq!((outcome.kept, outcome.failed.len()), (0, 1));
    assert!(outcome.failed[0].message.contains("would not be whole"));
    std::fs::remove_file(&side).unwrap();
    assert_eq!(keep().kept, 1);
}

/// The answer to the question was given because a copy was there.
#[cfg(unix)]
#[test]
fn a_copy_that_changed_after_the_question_stops_the_deletion() {
    let changes: [&dyn Fn(&Path); 2] = [&|copy| std::fs::remove_file(copy).unwrap(), &|copy| {
        std::fs::write(copy, b"cut").unwrap()
    }];
    for change in changes {
        let home = home_with_session(false);
        keep_all(home.path());
        let service = care(home.path(), vec![]);
        let (approved, preview) =
            tauri::async_runtime::block_on(service.approve(ID.to_string())).unwrap();
        assert_eq!(preview.kept, Some(KeptCopyState::Current));
        let (desk, _) = desk(home.path());
        let id = tauri::async_runtime::block_on(desk.inventory())
            .unwrap()
            .kept_copies[0]
            .id
            .clone();
        change(&service.copy_path(&id).unwrap());
        let message = tauri::async_runtime::block_on(service.delete(approved)).unwrap_err();
        assert!(message.contains("neati's copy"), "{message}");
        assert!(main_file(home.path()).exists());
    }
}

// ---------------------------------------------------------------------------
// "Every session" means every one.

#[test]
fn an_export_of_every_session_names_what_it_leaves_behind() {
    let home = home_with_session(false);
    let legacy = project_folder(home.path()).join("legacy-1.jsonl");
    std::fs::copy(main_file(home.path()), &legacy).unwrap();
    let library = AgentSessionLibrary::new(environment(home.path()));
    let prepare = |selection| {
        tauri::async_runtime::block_on(library.prepare_export(selection, SessionCancel::new()))
    };
    let prepared = prepare(SessionSelection::All).unwrap();
    assert_eq!(prepared.sessions.len(), 1);
    assert_eq!(prepared.left_out.len(), 1);
    assert!(prepared.left_out[0].starts_with("legacy-1 is not named"));

    let out = tempfile::tempdir().unwrap();
    let path = out.path().join("all.neati-sessions");
    let export = |consent| {
        tauri::async_runtime::block_on(library.export(
            prepared.clone(),
            path.clone(),
            consent,
            SessionCancel::new(),
        ))
    };
    assert!(export(ExportConsent::default()).is_err());
    assert!(!path.exists());
    let partial = ExportConsent {
        partial: true,
        ..ExportConsent::default()
    };
    assert_eq!(export(partial).unwrap().sessions, 1);

    // One that was asked for by name is never left out quietly.
    let error = prepare(SessionSelection::Only(vec![ID.into(), "legacy-1".into()])).unwrap_err();
    assert!(error.contains("legacy-1") && error.contains("Nothing was written"));

    std::fs::remove_file(main_file(home.path())).unwrap();
    let error = prepare(SessionSelection::All).unwrap_err();
    assert!(error.starts_with("No session can be exported."), "{error}");
}

/// One of these in the history must cost that one only, and say which it is.
#[cfg(unix)]
#[test]
fn a_session_a_bundle_cannot_hold_is_named() {
    use std::os::unix::fs::PermissionsExt;
    type Spoil<'a> = &'a dyn Fn(&Path);
    const ODD: &str = "0b5c7e2a-2222-4c3e-9a1b-2c3d4e5f6a7b";
    let close = |path: &Path| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    };
    let side = |folder: &Path, name: &str| {
        std::fs::create_dir_all(folder.join(ODD)).unwrap();
        std::fs::write(folder.join(ODD).join(name), "x").unwrap();
        folder.join(ODD).join(name)
    };
    let odd_name = |folder: &Path| drop(side(folder, "a:b.txt"));
    let closed_side = |folder: &Path| close(&side(folder, "r1.txt"));
    let closed_main = |folder: &Path| close(&folder.join(format!("{ODD}.jsonl")));
    let odd_folder = |folder: &Path| {
        let path = folder.join(format!("{ODD}.jsonl"));
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, text.replace("/work/app", "/work/\\u0007app")).unwrap();
    };
    let cases: [(Spoil<'_>, &str); 4] = [
        (&odd_name, "has a file whose name a bundle cannot hold"),
        (&closed_side, "could not be read"),
        (&closed_main, "could not be read"),
        (&odd_folder, "a folder whose name a bundle cannot hold"),
    ];
    for (spoil, why) in cases {
        let home = home_with_session(false);
        let folder = project_folder(home.path());
        std::fs::copy(main_file(home.path()), folder.join(format!("{ODD}.jsonl"))).unwrap();
        spoil(&folder);
        let library = AgentSessionLibrary::new(environment(home.path()));
        let prepare = |selection| {
            tauri::async_runtime::block_on(library.prepare_export(selection, SessionCancel::new()))
        };
        let all = prepare(SessionSelection::All).unwrap();
        assert_eq!(all.sessions.len(), 1, "{why}");
        assert_eq!(all.sessions[0].session_id, ID);
        assert_eq!(all.left_out.len(), 1, "{:?}", all.left_out);
        assert!(all.left_out[0].contains(why), "{:?}", all.left_out);
        let error = prepare(SessionSelection::Only(vec![ID.into(), ODD.into()])).unwrap_err();
        assert!(error.contains(why) && error.contains("Nothing was written"));
    }
}

/// A bundle without the project folder could not be moved to another Mac's.
#[test]
fn a_session_that_was_not_read_is_not_exported_without_its_folder() {
    let home = home_with_session(false);
    let library = AgentSessionLibrary::new(environment(home.path())).with_limits(InventoryLimits {
        read_budget: 0,
        ..InventoryLimits::default()
    });
    let all = library.prepare_export(SessionSelection::All, SessionCancel::new());
    let error = tauri::async_runtime::block_on(all).unwrap_err();
    assert!(error.starts_with("No session can be exported."), "{error}");
    assert!(error.ends_with("could not be read."), "{error}");
}

#[cfg(unix)]
#[test]
fn a_folder_that_could_not_be_read_is_not_an_empty_history() {
    use std::os::unix::fs::PermissionsExt;
    let home = home_with_session(false);
    let export = || {
        let library = AgentSessionLibrary::new(environment(home.path()));
        let all = library.prepare_export(SessionSelection::All, SessionCancel::new());
        tauri::async_runtime::block_on(all).unwrap_err()
    };
    let folder = project_folder(home.path());
    let set = |mode| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    set(0o000);
    let error = export();
    set(0o755);
    assert_eq!(
        error,
        "No session can be exported. Claude Code: 1 file or folder could not be read."
    );
    std::fs::remove_file(main_file(home.path())).unwrap();
    assert_eq!(export(), "There are no agent sessions to export.");
}

/// A list leaves out sessions that are there.
#[cfg(unix)]
#[test]
fn only_a_missing_file_says_that_the_original_is_gone() {
    use std::os::unix::fs::PermissionsExt;
    let home = home_with_session(false);
    keep_all(home.path());
    let folder = project_folder(home.path());
    let set = |mode| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let present = |limits: InventoryLimits| {
        let library = AgentSessionLibrary::new(environment(home.path())).with_limits(limits);
        let inventory = library.inventory(SessionCancel::new());
        let inventory = tauri::async_runtime::block_on(inventory).unwrap();
        assert!(inventory.projects.is_empty());
        inventory.kept_copies[0].original_present
    };
    let none = InventoryLimits {
        max_sessions_per_tool: 0,
        ..InventoryLimits::default()
    };
    assert!(present(none), "over the cap of a list");
    set(0o000);
    assert!(present(InventoryLimits::default()), "in a closed folder");
    set(0o755);
    std::fs::remove_file(main_file(home.path())).unwrap();
    assert!(!present(InventoryLimits::default()));
}

/// The list and the copy go by one limit, so a full copy is called one.
#[cfg(unix)]
#[test]
fn a_session_with_thousands_of_side_files_has_a_current_copy() {
    let home = home_with_session(false);
    for number in 0..2_001 {
        std::fs::write(
            side_file(home.path(), &format!("tool-results/{number}")),
            "",
        )
        .unwrap();
    }
    assert_eq!(keep_all(home.path()), (1, 0));
    let current = Some(KeptCopyState::Current);
    assert_eq!(copy_states(home.path()), (current, current));
}

#[test]
fn sessions_over_a_cap_are_left_out_by_name_and_not_in_silence() {
    let home = home_with_session(false);
    let second = "0b5c7e2a-2222-4c3e-9a1b-2c3d4e5f6a7b";
    let other = project_folder(home.path()).join(format!("{second}.jsonl"));
    std::fs::copy(main_file(home.path()), other).unwrap();
    let limits = InventoryLimits {
        max_sessions_per_tool: 1,
        ..InventoryLimits::default()
    };
    let every = |library: AgentSessionLibrary| {
        let all = library.prepare_export(SessionSelection::All, SessionCancel::new());
        let prepared = tauri::async_runtime::block_on(all).unwrap();
        (prepared.sessions.len(), prepared.left_out)
    };
    let library = || AgentSessionLibrary::new(environment(home.path()));
    let (sessions, left_out) = every(library().with_limits(limits));
    assert_eq!((sessions, left_out.len()), (1, 1));
    assert!(left_out[0].contains("1 older session"), "{left_out:?}");
    assert_eq!(every(library()), (2, Vec::new()));
}

#[test]
fn a_copy_is_reached_by_its_name_in_neatis_folder_only() {
    let home = home_with_session(false);
    let service = care(home.path(), vec![]);
    for id in [
        "",
        "../settings.json",
        "/etc/passwd.neati-sessions",
        ".hidden.neati-sessions",
        "claude-0-0.neati-sessions",
    ] {
        assert!(service.copy_path(id).is_err(), "{id}");
    }
}

#[cfg(unix)]
#[test]
fn a_linked_folder_receives_no_copy() {
    let home = home_with_session(false);
    let elsewhere = tempfile::tempdir().unwrap();
    let own = crate::settings_store::config_dir(&environment(home.path())).unwrap();
    std::fs::create_dir_all(&own).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), own.join("kept-sessions")).unwrap();
    let (desk, _) = desk(home.path());
    let key = only_key(&desk);
    let outcome = tauri::async_runtime::block_on(desk.keep(vec![key])).unwrap();
    assert_eq!((outcome.kept, outcome.failed.len()), (0, 1));
    assert_eq!(std::fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn deleting_removes_exactly_the_named_conversation_once() {
    let home = home_with_session(false);
    let side = project_folder(home.path()).join(ID).join("subagents");
    std::fs::create_dir_all(&side).unwrap();
    std::fs::write(side.join("agent-1.jsonl"), "{}\n").unwrap();
    let neighbour = project_folder(home.path()).join("neighbour.jsonl");
    std::fs::write(&neighbour, "{}\n").unwrap();
    // An agent in another project does not hold this conversation.
    let service = Arc::new(care(home.path(), vec![agent(Some("/work/other"))]));
    let picker = Arc::new(FakePicker {
        destination: Mutex::new(None),
        bundle: Mutex::new(None),
    });
    let desk = SessionDesk::new(
        Arc::new(AgentSessionLibrary::new(environment(home.path()))),
        service.clone(),
        service,
        picker,
    );
    let preview = tauri::async_runtime::block_on(desk.prepare_delete(ID.to_string())).unwrap();
    assert_eq!(preview.files, 2);
    assert_eq!(preview.title.as_deref(), Some("hello"));
    assert_eq!(preview.kept, None);
    let outcome = tauri::async_runtime::block_on(desk.delete(preview.id)).unwrap();
    assert_eq!(outcome.files, 2);
    assert!(!main_file(home.path()).exists());
    assert!(!project_folder(home.path()).join(ID).exists());
    assert!(neighbour.exists());
    assert!(tauri::async_runtime::block_on(desk.delete(preview.id)).is_err());
}

#[cfg(unix)]
#[test]
fn a_conversation_that_may_be_in_use_is_not_deleted() {
    let home = home_with_session(false);
    let refused = |service: SessionCareService| {
        let message = tauri::async_runtime::block_on(service.approve(ID.to_string())).unwrap_err();
        assert!(main_file(home.path()).exists());
        message
    };
    for folder in [
        Some("/work/app"),
        Some("/work/app/src"),
        Some("/work"),
        None,
    ] {
        assert!(refused(care(home.path(), vec![agent(folder)])).contains("may be working"));
    }
    for state in [OpenFileState::InUse, OpenFileState::Unknown] {
        assert!(refused(care_with(home.path(), vec![], state)).contains("open"));
    }
    let just_written = care(home.path(), vec![]).with_clock(neati_platform::unix_timestamp);
    assert!(refused(just_written).contains("last few minutes"));
}

#[cfg(unix)]
#[test]
fn a_conversation_that_changed_after_the_question_is_not_deleted() {
    let change_main = |home: &Path| {
        let text = std::fs::read_to_string(main_file(home)).unwrap();
        std::fs::write(main_file(home), format!("{text}{{}}\n")).unwrap();
    };
    let replace_main = |home: &Path| {
        let text = std::fs::read(main_file(home)).unwrap();
        std::fs::remove_file(main_file(home)).unwrap();
        std::fs::write(home.join("other"), &text).unwrap();
        std::os::unix::fs::symlink(home.join("other"), main_file(home)).unwrap();
    };
    let add_side_file = |home: &Path| {
        let side = project_folder(home).join(ID);
        std::fs::create_dir_all(&side).unwrap();
        std::fs::write(side.join("new.txt"), "x").unwrap();
    };
    let changes: [&dyn Fn(&Path); 3] = [&change_main, &replace_main, &add_side_file];
    for change in changes {
        let home = home_with_session(false);
        let service = care(home.path(), vec![]);
        let (approved, _) =
            tauri::async_runtime::block_on(service.approve(ID.to_string())).unwrap();
        change(home.path());
        assert!(tauri::async_runtime::block_on(service.delete(approved)).is_err());
        assert!(std::fs::symlink_metadata(main_file(home.path())).is_ok());
    }
}

#[cfg(unix)]
#[test]
fn a_link_in_the_side_folder_refuses_the_deletion() {
    let home = home_with_session(false);
    let side = project_folder(home.path()).join(ID);
    std::fs::create_dir_all(&side).unwrap();
    let outside = home.path().join("outside.txt");
    std::fs::write(&outside, "keep").unwrap();
    std::os::unix::fs::symlink(&outside, side.join("link.txt")).unwrap();
    let service = care(home.path(), vec![]);
    let message = tauri::async_runtime::block_on(service.approve(ID.to_string())).unwrap_err();
    assert!(message.contains("left alone"));
    assert_eq!(std::fs::read(&outside).unwrap(), b"keep");
}

#[test]
fn retention_comes_from_the_setting_that_decides_and_never_from_a_guess() {
    let folder = tempfile::tempdir().unwrap();
    let settings = folder.path().join("settings.json");
    let managed = folder.path().join("managed");
    std::fs::create_dir_all(managed.join("managed-settings.d")).unwrap();
    let sources = RetentionSources {
        claude_settings: Some(settings.clone()),
        managed_folder: Some(managed.clone()),
    };
    let claude = || {
        let policy = retention(AgentSessionTool::Claude, &sources);
        (policy.days, policy.source)
    };
    assert_eq!(claude(), (Some(30), SessionRetentionSource::Default));
    std::fs::write(&settings, r#"{"env":{"A":"b"},"cleanupPeriodDays":90}"#).unwrap();
    assert_eq!(claude(), (Some(90), SessionRetentionSource::Settings));
    for unreadable in [
        r#"{"cleanupPeriodDays":0}"#,
        r#"{"cleanupPeriodDays":"7"}"#,
        "{",
    ] {
        std::fs::write(&settings, unreadable).unwrap();
        assert_eq!(claude(), (None, SessionRetentionSource::Unreadable));
    }
    std::fs::write(
        managed.join("managed-settings.json"),
        r#"{"cleanupPeriodDays":14}"#,
    )
    .unwrap();
    assert_eq!(claude(), (Some(14), SessionRetentionSource::Managed));
    std::fs::write(
        managed.join("managed-settings.d/10.json"),
        r#"{"cleanupPeriodDays":5}"#,
    )
    .unwrap();
    assert_eq!(claude(), (Some(5), SessionRetentionSource::Managed));
    assert_eq!(
        retention(AgentSessionTool::Codex, &sources).source,
        SessionRetentionSource::NotDocumented
    );

    let home = home_with_session(false);
    let library =
        AgentSessionLibrary::new(environment(home.path())).with_retention_sources(sources);
    let inventory =
        tauri::async_runtime::block_on(library.inventory(SessionCancel::new())).unwrap();
    let session = &inventory.projects[0].sessions[0];
    let written = std::fs::metadata(main_file(home.path()))
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert_eq!(session.deleted_after, Some(written + 5 * 86_400));
}
