use super::*;
use std::path::Path;

const MIB: usize = 1024 * 1024;

#[derive(Default)]
struct Shown(Mutex<Vec<PathBuf>>);

impl SystemActionProvider for Shown {
    fn reveal_path(&self, path: &Path) -> Result<(), String> {
        lock(&self.0).push(path.to_path_buf());
        Ok(())
    }
    fn open_folder(&self, _path: &Path) -> Result<(), String> {
        unreachable!("the map only shows")
    }
    fn open_terminal(&self, _path: &Path) -> Result<(), String> {
        unreachable!("the map only shows")
    }
    fn open_storage_settings(&self) -> Result<(), String> {
        unreachable!("the map only shows")
    }
    fn open_full_disk_access_settings(&self) -> Result<(), String> {
        unreachable!("the map only shows")
    }
}

fn write(path: &Path, bytes: usize) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, vec![7u8; bytes]).unwrap();
}

fn service(actions: Arc<Shown>) -> DiskMapService {
    DiskMapService::new(
        Arc::new(PlatformEnvironment::simulated(
            neati_platform::path_algebra::PathFlavor::Posix,
        )),
        actions,
        StorageOperationGate::default(),
        Arc::new(ExecutionBudgets::new()),
    )
}

fn places(root: &Path) -> Vec<Start> {
    [("apps", false), ("me", true), ("gone", false)]
        .into_iter()
        .map(|(name, is_home)| Start {
            path: root.join(name),
            name: name.to_string(),
            known: None,
            is_home,
        })
        .collect()
}

#[test]
fn ids_open_and_show_what_was_measured_and_nothing_else() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("me/Library/Caches/tool/blob"), 14 * MIB);
    write(&root.path().join("apps/Small.app/bin"), 2 * MIB);
    let used = 100 * MIB as u64;
    let held = build(&Walk::default(), places(root.path()), Some(used)).unwrap();

    let shown = Arc::new(Shown::default());
    let service = service(shown.clone());
    assert!(service.current().is_none());
    *lock(&service.held) = Some(Arc::new(held));

    let mac = service.current().unwrap();
    let names: Vec<_> = mac.items.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(
        names,
        ["Library", "apps"],
        "largest first, and no place that is gone"
    );
    assert_eq!(mac.elsewhere_bytes, Some(used - mac.bytes));

    let mut folder = mac.clone();
    for name in ["Library", "Caches", "tool"] {
        let item = folder.items.iter().find(|item| item.name == name).unwrap();
        folder = service.open(&item.id).unwrap();
    }
    assert_eq!(folder.elsewhere_bytes, None);
    assert_eq!(folder.trail.len(), 4);
    assert_eq!(folder.items[0].name, "blob");
    service.reveal(&folder.items[0].id).unwrap();
    service.reveal(&folder.trail[1].id).unwrap();
    assert_eq!(
        *lock(&shown.0),
        [
            root.path().join("me/Library/Caches/tool/blob"),
            root.path().join("me/Library")
        ]
    );

    std::fs::remove_file(root.path().join("me/Library/Caches/tool/blob")).unwrap();
    assert!(service.reveal(&folder.items[0].id).is_err());
    let other = format!("{}:1", Uuid::new_v4());
    for id in [
        "/etc/passwd",
        "1",
        other.as_str(),
        &format!("{}9999", mac.trail[0].id),
    ] {
        assert_eq!(service.open(id).unwrap_err(), OLD_MAP, "{id}");
        assert!(service.reveal(id).is_err(), "{id}");
    }
    assert!(
        service.reveal(&mac.trail[0].id).is_err(),
        "the Mac is not a folder"
    );
}

#[test]
fn a_stopped_map_replaces_nothing_and_progress_is_reported_meanwhile() {
    let root = tempfile::tempdir().unwrap();
    write(&root.path().join("me/x"), MIB);
    let walk = Walk::default();
    walk.cancelled.store(true, Ordering::Relaxed);
    let stopped = build(&walk, places(root.path()), None).err();
    assert_eq!(stopped.as_deref(), Some(STOPPED));

    let (heard, hears) = std::sync::mpsc::channel();
    let heard = Mutex::new(heard);
    let progress = move |progress: DiskMapProgress| {
        let _ = lock(&heard).send(progress);
    };
    walk.files.store(3, Ordering::Relaxed);
    let first = watched(&walk, &progress, || {
        hears.recv_timeout(Duration::from_secs(5))
    });
    assert_eq!(first.unwrap().files, 3);
}

#[tokio::test]
async fn one_map_at_a_time_and_the_place_is_given_back() {
    let service = Arc::new(service(Arc::default()));
    *lock(&service.running) = Some(Arc::default());
    let refused = service.measure(Arc::new(|_: DiskMapProgress| {})).await;
    assert_eq!(refused.unwrap_err(), RUNNING);

    let walk = lock(&service.running).clone().unwrap();
    service.cancel();
    assert!(walk.cancelled.load(Ordering::Relaxed));
    drop(Running(service.clone()));
    assert!(lock(&service.running).is_none());
}
