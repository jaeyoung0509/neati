//! Read-only check of the cleanup catalog against the applications on this Mac.
//!
//! Applications move their caches and rename their helper processes between
//! versions, and nothing in the catalog notices. This lists three signs of it:
//!
//! 1. cache-named folders in the home folder that no scan item covers;
//! 2. catalog entries that match nothing although their application's folder
//!    is there;
//! 3. helper processes of a guarded application that its guard does not name.
//!
//! It runs an ordinary scan and reads metadata. It has no plan and no executor,
//! and a line in this report is a question for a person, never permission to
//! remove anything. The report names folders of the person's own machine, so
//! review it before sharing it.
use neati_lib::cleaner::{LifecycleProviderRegistry, OwnerProviderRegistry, SysinfoProcessProbe};
use neati_lib::models::{CancellationProbe, PlatformKind, Signature};
use neati_lib::scanner::size::SizeCalculator;
use neati_lib::scanner::{ScanEngine, ScanSources, SizeCalculatorMeasurement};
use neati_lib::signatures::{SignatureLoader, SignatureRegistry};
use neati_platform::selector::PathSelector;
use neati_platform::PlatformEnvironment;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SCAN_DEADLINE: Duration = Duration::from_secs(180);
/// Folder levels searched below an application's own folder.
const SEARCH_DEPTH: usize = 5;
/// Smallest folder worth a person's attention.
const REPORT_BYTES: u64 = 1024 * 1024;

/// Folder names applications give to data they can make again. A name is only a
/// reason to look; it says nothing about whether the content may go.
const CACHE_NAMES: &[&str] = &[
    "cache",
    "caches",
    ".cache",
    "_cacache",
    "code cache",
    "cacheddata",
    "cachedextensionvsixs",
    "cachestorage",
    "gpucache",
    "shadercache",
    "grshadercache",
    "dawncache",
    "dawngraphitecache",
    "dawnwebgpucache",
    "graphitedawncache",
    "component_crx_cache",
    "extensions_crx_cache",
    "media cache",
    "shipit",
    "pending",
    "logs",
    "log",
    "crashpad",
    "tmp",
    "temp",
    "versions",
];

/// Folders this report never opens or names.
const PRIVATE_NAMES: &[&str] = &[".ssh", ".gnupg", ".aws", ".kube", ".trash", "keychains"];

struct Deadline(Instant);
impl CancellationProbe for Deadline {
    fn is_cancelled(&self) -> bool {
        self.0.elapsed() >= SCAN_DEADLINE
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let environment = PlatformEnvironment::native();
    if environment.platform() != PlatformKind::Macos {
        return Err("This check reads macOS application folders only".into());
    }
    let home = environment.user_home().ok_or("No home folder")?;
    let registry = SignatureRegistry::load_embedded_with(&environment)?;
    let signatures: Vec<&Signature> = registry
        .all()
        .into_iter()
        .filter(|signature| {
            signature.platforms.is_empty() || signature.platforms.contains(&PlatformKind::Macos)
        })
        .collect();

    let result = ScanEngine::scan(
        &ScanSources {
            registry: &registry,
            lifecycle_providers: &LifecycleProviderRegistry::new(Vec::new()),
            owner_providers: &OwnerProviderRegistry::native(
                Arc::new(SysinfoProcessProbe),
                Arc::new(SizeCalculatorMeasurement),
            ),
            environment: &environment,
        },
        &neati_lib::models::ScanRequest {
            categories: None,
            excluded_signatures: Vec::new(),
            intensive_cleanup: true,
        },
        &Deadline(Instant::now()),
        |_| {},
    );
    if result.cancelled {
        return Err("The scan did not finish, so coverage is unknown".into());
    }
    let items = result
        .categories
        .iter()
        .flat_map(|category| &category.items);
    let covered: HashSet<PathBuf> = items
        .clone()
        .map(|item| PathBuf::from(&item.path))
        .collect();
    let matched: BTreeSet<&str> = items.map(|item| item.signature_id.as_str()).collect();

    let show = |path: &Path| match path.strip_prefix(&home) {
        Ok(relative) => format!("~/{}", relative.display()),
        Err(_) => path.display().to_string(),
    };

    let mut uncovered: Vec<(u64, PathBuf)> =
        uncovered_folders(&application_folders(&home), &covered)
            .into_iter()
            .map(|path| {
                let size = SizeCalculator::measure_path_full(&path, &[], &environment).size;
                (size.allocated.unwrap_or(size.logical), path)
            })
            .filter(|(bytes, _)| *bytes >= REPORT_BYTES)
            .collect();
    uncovered.sort_by(|left, right| right.cmp(left));
    println!("Cache-named folders no entry covers (1 MiB and larger)");
    for (bytes, path) in &uncovered {
        println!("  {:>9.1} MiB  {}", *bytes as f64 / 1_048_576.0, show(path));
    }

    println!("\nEntries that match nothing although their application's folder is there");
    for signature in &signatures {
        if matched.contains(signature.id.as_str()) || signature.paths.is_empty() {
            continue;
        }
        let folders: BTreeSet<PathBuf> = signature
            .paths
            .iter()
            .filter_map(|pattern| SignatureLoader::expand_path(pattern, &environment))
            .filter_map(|expanded| application_folder(&home, &expanded, &environment))
            .filter(|folder| folder.is_dir())
            .collect();
        for folder in folders {
            println!("  {:<44} {}", signature.id, show(&folder));
        }
    }

    println!("\nHelper processes a guard does not name");
    let mut missing = BTreeMap::<Vec<String>, Vec<&str>>::new();
    let bundles = installed_bundles(&home);
    for signature in &signatures {
        let names = unguarded_helpers(&signature.fail_if_running, &bundles);
        if !names.is_empty() {
            missing.entry(names).or_default().push(&signature.id);
        }
    }
    for (names, ids) in missing {
        println!("  {}", ids.join(", "));
        for name in names {
            println!("      {name}");
        }
    }
    Ok(())
}

fn child_folders(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        // `file_type` does not follow links, so a link is never a folder here.
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

fn lower_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Where applications and command-line tools keep their own files.
fn application_folders(home: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = child_folders(home)
        .into_iter()
        .filter(|path| lower_name(path).starts_with('.'))
        .collect();
    folders.push(home.join("Library/Application Support"));
    folders.push(home.join("Library/Caches"));
    folders
}

/// Cache-named folders that are neither a scan item, inside one, nor around one.
fn uncovered_folders(roots: &[PathBuf], covered: &HashSet<PathBuf>) -> Vec<PathBuf> {
    let holds_item: HashSet<&Path> = covered
        .iter()
        .flat_map(|item| item.ancestors().skip(1))
        .collect();
    let mut found = Vec::new();
    let mut level: Vec<(PathBuf, usize)> = roots.iter().cloned().map(|root| (root, 0)).collect();
    while let Some((folder, depth)) = level.pop() {
        let name = lower_name(&folder);
        if PRIVATE_NAMES.contains(&name.as_str())
            || name == "node_modules"
            || covered.contains(&folder)
        {
            continue;
        }
        if CACHE_NAMES.contains(&name.as_str()) && !holds_item.contains(folder.as_path()) {
            found.push(folder);
            continue;
        }
        if depth < SEARCH_DEPTH {
            level.extend(
                child_folders(&folder)
                    .into_iter()
                    .map(|child| (child, depth + 1)),
            );
        }
    }
    found.sort();
    found
}

/// The folder that shows an entry's application is present: the first component
/// the entry names below a shared parent such as `Application Support`.
fn application_folder(
    home: &Path,
    expanded: &Path,
    environment: &PlatformEnvironment,
) -> Option<PathBuf> {
    let text = expanded.to_string_lossy();
    let literal = if PathSelector::is_pattern(&text) {
        PathBuf::from(
            PathSelector::parse(&text, environment.flavor())
                .ok()?
                .static_root()?,
        )
    } else {
        expanded.to_path_buf()
    };
    let relative = literal.strip_prefix(home).ok()?;
    let shared = [
        "Library/Application Support",
        "Library/Caches",
        ".config",
        ".local/share",
        ".cache",
    ]
    .into_iter()
    .find(|shared| relative.starts_with(shared));
    let depth = match shared {
        Some(shared) => Path::new(shared).components().count() + 1,
        None if relative.starts_with("Library") => return None,
        None => 1,
    };
    let folder: PathBuf = relative.components().take(depth).collect();
    // An entry that is the application folder itself says nothing by being
    // absent, and one that stops at the shared parent names no application.
    (folder.components().count() == depth && home.join(&folder) != expanded)
        .then(|| home.join(folder))
}

/// Main executable names of the installed applications, each with the names of
/// the helper applications inside its bundle.
fn installed_bundles(home: &Path) -> Vec<(String, BTreeSet<String>)> {
    [PathBuf::from("/Applications"), home.join("Applications")]
        .iter()
        .flat_map(|folder| child_folders(folder))
        .filter(|path| is_bundle(path))
        .map(|bundle| {
            let mut helpers = BTreeSet::new();
            let mut level = vec![(bundle.join("Contents/Frameworks"), 0)];
            while let Some((folder, depth)) = level.pop() {
                for child in child_folders(&folder) {
                    if is_bundle(&child) {
                        helpers.insert(bundle_name(&child));
                    } else if depth < SEARCH_DEPTH {
                        level.push((child, depth + 1));
                    }
                }
            }
            (bundle_name(&bundle), helpers)
        })
        .collect()
}

fn is_bundle(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "app")
}

fn bundle_name(path: &Path) -> String {
    path.file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Helpers of a guarded application whose names the guard leaves out.
///
/// Only a guard that already names some helper is held to this: a guard that
/// lists the main process alone made a different, deliberate choice.
fn unguarded_helpers(guard: &[String], bundles: &[(String, BTreeSet<String>)]) -> Vec<String> {
    let named = |name: &str| guard.iter().any(|entry| entry.eq_ignore_ascii_case(name));
    let mut missing: Vec<String> = bundles
        .iter()
        .filter(|(main, helpers)| named(main) && helpers.iter().any(|helper| named(helper)))
        .flat_map(|(_, helpers)| helpers.iter().filter(|helper| !named(helper)).cloned())
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

#[cfg(test)]
mod tests {
    use super::*;
    use neati_platform::path_algebra::PathFlavor;

    #[test]
    fn a_folder_is_uncovered_only_when_no_item_is_it_around_it_or_inside_it() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        for folder in [
            "Known/Cache/deep/Cache",
            "Moved/Default/GPUCache",
            "Split/Cache/part",
            "Plain/Documents",
            ".ssh/cache",
        ] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("Moved"), root.join("Linked")).unwrap();
        let covered = HashSet::from([root.join("Known/Cache"), root.join("Split/Cache/part")]);
        assert_eq!(
            uncovered_folders(std::slice::from_ref(&root), &covered),
            [root.join("Moved/Default/GPUCache")]
        );
    }

    #[test]
    fn an_entry_points_at_its_application_and_never_at_a_shared_parent() {
        let environment = PlatformEnvironment::simulated(PathFlavor::Posix);
        let home = Path::new("/fixture");
        let folder = |path: &str| application_folder(home, Path::new(path), &environment);
        assert_eq!(
            folder("/fixture/Library/Application Support/App/{Cache,GPUCache}"),
            Some(home.join("Library/Application Support/App"))
        );
        assert_eq!(
            folder("/fixture/Library/Application Support/App/Default/{Cache,GPUCache}"),
            Some(home.join("Library/Application Support/App"))
        );
        assert_eq!(folder("/fixture/.tool/cache"), Some(home.join(".tool")));
        assert_eq!(folder("/fixture/Library/Application Support/*/Cache"), None);
        assert_eq!(folder("/fixture/Library/Application Support/App"), None);
        assert_eq!(folder("/fixture/Library/Logs/App"), None);
        assert_eq!(folder("/elsewhere/App/Cache"), None);
    }

    #[test]
    fn a_guard_is_compared_only_with_the_applications_it_guards() {
        let set = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        let bundles = vec![
            (
                "Codex".to_string(),
                set(&["Codex (Renderer)", "Codex (Aperitif)"]),
            ),
            ("Other".to_string(), set(&["Other Helper"])),
        ];
        let guard = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            unguarded_helpers(&guard(&["Codex", "Codex (Renderer)"]), &bundles),
            ["Codex (Aperitif)"]
        );
        // The main process alone is a deliberate guard.
        assert!(unguarded_helpers(&guard(&["Other"]), &bundles).is_empty());
        assert!(unguarded_helpers(&guard(&["Absent"]), &bundles).is_empty());
    }
}
