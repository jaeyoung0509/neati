use super::*;
use crate::models::{Category, NeverCancelled, PlatformKind};
use crate::safety::SafetyPlanner;
use neati_platform::paths::SimulatedPaths;
use neati_platform::PathFlavor;
use std::collections::BTreeMap;
use std::fs;
use std::sync::Mutex;
use tempfile::TempDir;

const CACHES: &str = "system.intensive.user_app_caches";

/// A home with the folders of a made-up app that is installed, of one neati
/// knows and that is gone, and of things that are not apps.
fn home() -> (TempDir, Arc<PlatformEnvironment>) {
    let home = TempDir::new().unwrap();
    let library = home.path().join("Library");
    for folder in [
        "Caches/com.example.paperboat",
        "Caches/com.example.paperboat.ShipIt",
        "Caches/com.stablyai.orca",
        "Caches/com.apple.dt.Xcode",
        "Caches/paperboat-cli",
        "Caches/GeoServices",
        "Logs/com.example.paperboat",
        "Application Support/Kite/Code Cache",
        "Application Support/Code/logs/20261220T101530",
        "Application Support/MobileSync/Backup/1",
        "Containers/com.example.paperboat/Data/Library/Caches/WebKit",
    ] {
        fs::create_dir_all(library.join(folder)).unwrap();
        fs::write(library.join(folder).join("payload"), vec![b'x'; 8192]).unwrap();
    }
    let app = home.path().join("Programs/Paper Boat.app/Contents");
    fs::create_dir_all(&app).unwrap();
    fs::write(
        app.join("Info.plist"),
        r#"<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>com.example.paperboat</string></dict></plist>"#,
    )
    .unwrap();
    let environment = PlatformEnvironment::simulated(PathFlavor::Posix)
        .with_platform(PlatformKind::Macos)
        .with_roots(Arc::new(
            SimulatedPaths::new()
                .with_home(home.path())
                .with_program_files(home.path().join("Programs")),
        ));
    (home, Arc::new(environment))
}

/// The catalog's own entries for these folders and nothing that looks outside.
fn service(environment: &Arc<PlatformEnvironment>) -> ScanService {
    let catalog = SignatureRegistry::load_embedded_catalog().unwrap();
    let mut registry = SignatureRegistry::new();
    for id in [
        CACHES,
        "system.intensive.application_logs",
        "system.app_support_cache_segments",
        "system.intensive.containers_caches",
        "system.advisory.device_backups",
        "system.vscode.session_logs",
    ] {
        registry.register(catalog.get(id).unwrap().clone());
    }
    ScanService::new(
        Arc::new(registry),
        Arc::new(LifecycleProviderRegistry::new(Vec::new())),
        Arc::new(OwnerProviderRegistry::new(Vec::new())),
        environment.clone(),
    )
}

fn request() -> ScanRequest {
    ScanRequest {
        categories: Some(vec![Category::System]),
        excluded_signatures: Vec::new(),
        intensive_cleanup: true,
    }
}

fn rows(result: &ScanResult) -> BTreeMap<String, ScanItem> {
    let rows = result.categories.iter().flat_map(|found| &found.items);
    rows.map(|item| (item.id.clone(), item.clone())).collect()
}

/// What the scan finds when nobody gives its rows other names.
fn unnamed(service: &ScanService) -> BTreeMap<String, ScanItem> {
    rows(&ScanEngine::scan_with_cache_providers(
        &ScanSources {
            registry: &service.registry,
            lifecycle_providers: &service.lifecycle_providers,
            owner_providers: &service.owner_providers,
            environment: &service.environment,
        },
        service.cache_providers.as_ref(),
        &request(),
        &NeverCancelled,
        &crate::applications::RunningApplications::probe,
        |_| {},
    ))
}

#[test]
fn a_row_is_called_by_its_app_and_nothing_else_about_it_changes() {
    let (home, environment) = home();
    let apps = Arc::new(AppIdentities::new(&environment));
    let service = service(&environment).with_app_names(apps);
    let (shown, finished) = (Mutex::new(BTreeMap::new()), Mutex::new(None));
    let result = service.scan(
        &request(),
        &|event| match event {
            ScanEvent::ItemFound { item } => {
                shown.lock().unwrap().insert(item.id.clone(), item);
            }
            ScanEvent::Finished { result } => *finished.lock().unwrap() = Some(result),
            _ => {}
        },
        &NeverCancelled,
    );
    let named = rows(&result);

    let library = home.path().join("Library");
    let names: BTreeMap<&str, &str> = named
        .values()
        .map(|item| {
            let place = item.path.strip_prefix(library.to_str().unwrap()).unwrap();
            (place, item.name.as_str())
        })
        .collect();
    assert_eq!(
        names,
        BTreeMap::from([
            ("/Caches/com.example.paperboat", "Paper Boat"),
            ("/Caches/com.example.paperboat.ShipIt", "Paper Boat updater"),
            ("/Caches/com.stablyai.orca", "Orca"),
            // Only measured here; its own cleaner removes it.
            ("/Caches/com.apple.dt.Xcode", "Xcode"),
            ("/Caches/paperboat-cli", "paperboat-cli"),
            ("/Caches/GeoServices", "GeoServices"),
            (
                "/Application Support/Code/logs/20261220T101530",
                "20261220T101530"
            ),
            ("/Logs/com.example.paperboat", "Paper Boat"),
            ("/Application Support/Kite/Code Cache", "Kite (Code Cache)"),
            (
                "/Containers/com.example.paperboat/Data/Library/Caches/WebKit",
                "Paper Boat (WebKit)"
            ),
            ("/Application Support/MobileSync/Backup", "Device Backups"),
        ])
    );

    // Whose the files are is said only where a folder is named after an app.
    let owners: BTreeMap<&str, Option<&str>> = named
        .values()
        .map(|item| (item.name.as_str(), item.app.as_deref()))
        .collect();
    assert_eq!(
        owners,
        BTreeMap::from([
            ("Paper Boat", Some("Paper Boat")),
            ("Paper Boat updater", Some("Paper Boat")),
            ("Paper Boat (WebKit)", Some("Paper Boat")),
            ("Orca", Some("Orca")),
            ("Xcode", Some("Xcode")),
            ("Kite (Code Cache)", Some("Kite")),
            ("paperboat-cli", None),
            ("GeoServices", None),
            ("20261220T101530", None),
            ("Device Backups", None),
        ])
    );

    // The same rows but for that, so saved choices, `--only` and the planner
    // find what they always found.
    let mut expected = unnamed(&service);
    for (id, item) in &mut expected {
        item.name.clone_from(&named[id].name);
        item.app.clone_from(&named[id].app);
    }
    assert_eq!(named, expected);
    assert_eq!(named, *shown.lock().unwrap());
    assert_eq!(Some(result), *finished.lock().unwrap());

    let orca = &named[&format!("{CACHES}.com.stablyai.orca")];
    assert_eq!(orca.ownership.owner, "com.stablyai.orca");
    let boat = named[&format!("{CACHES}.com.example.paperboat")].clone();
    let plan = SafetyPlanner::create_plan(
        std::slice::from_ref(&boat),
        &service.registry,
        &environment,
        &service.owner_providers,
    )
    .unwrap();
    assert_eq!(plan.targets.len(), 1);
    assert_eq!(plan.targets[0].item_id, boat.id);
}

#[test]
fn without_the_apps_of_this_mac_a_row_still_has_the_name_neati_can_work_out() {
    let (_home, environment) = home();
    let result = service(&environment).scan(&request(), &|_| {}, &NeverCancelled);
    let rows = rows(&result);
    let name = |folder: &str| rows[&format!("{CACHES}.{folder}")].name.as_str();
    assert_eq!(name("com.stablyai.orca"), "Orca");
    assert_eq!(name("com.example.paperboat"), "Paperboat");
}
