//! Reading the folders launchd reads.

use super::definition::{self, Definition};
use super::launchd::{Domain, Launchd};
use super::signer::ProgramSigner;
use crate::large_files::identity_from_path;
use neati_core::application::dto::startup::StartupItem;
use neati_core::domain::identity::ReviewedFileIdentity;
use neati_core::domain::startup::{
    control_of, is_apple_item, is_on_removable_place, is_usable_label, name_from_label,
    name_from_path, state_of, telling_path, StartupProgram, StartupScope, StartupTrigger,
};
use neati_platform::login_item::LOGIN_ITEM_LABEL;
use neati_platform::PlatformEnvironment;
use rayon::prelude::*;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// More files than any real folder holds.
const MAX_FILES: usize = 256;
const MAX_APPS: usize = 1_024;

/// The folders one inventory reads.
#[derive(Debug, Clone, Default)]
pub struct StartupPlaces {
    pub person: Option<PathBuf>,
    pub shared: Option<PathBuf>,
    pub computer: Option<PathBuf>,
    pub applications: Vec<PathBuf>,
}

impl StartupPlaces {
    pub fn native(environment: &PlatformEnvironment) -> Self {
        let home = environment.user_home();
        Self {
            person: home.as_ref().map(|home| home.join("Library/LaunchAgents")),
            shared: Some(PathBuf::from("/Library/LaunchAgents")),
            computer: Some(PathBuf::from("/Library/LaunchDaemons")),
            applications: environment
                .program_files()
                .into_iter()
                .chain(home.map(|home| home.join("Applications")))
                .collect(),
        }
    }
}

/// An item with what the backend needs to act on it.
#[derive(Debug, Clone)]
pub struct StartupRecord {
    pub item: StartupItem,
    /// The property list, or the helper app.
    pub path: PathBuf,
    /// `None` for a linked file, which is therefore never removed.
    pub identity: Option<ReviewedFileIdentity>,
}

struct InstalledApp {
    name: String,
    bundle_id: String,
    path: PathBuf,
}

pub struct Read {
    pub records: Vec<StartupRecord>,
    pub unread: u32,
}

pub fn read(places: &StartupPlaces, launchd: &Launchd, signer: &dyn ProgramSigner) -> Read {
    let mut unread = 0;
    let apps = installed_apps(&places.applications);
    let mut records = Vec::new();
    for (folder, scope) in [
        (&places.person, StartupScope::Person),
        (&places.shared, StartupScope::Shared),
        (&places.computer, StartupScope::Computer),
    ] {
        let Some(folder) = folder else { continue };
        let files = match entries(folder, "plist", MAX_FILES) {
            Ok(files) => files,
            Err(()) => {
                unread += 1;
                continue;
            }
        };
        for path in files {
            match definition::read(&path) {
                Some(definition) => {
                    records.extend(record(&path, definition, scope, launchd, &apps));
                }
                None => unread += 1,
            }
        }
    }
    records.extend(apps.iter().flat_map(|app| app_helpers(app, launchd, &apps)));
    // The signature is the slow part: one short process per program.
    records.par_iter_mut().for_each(|record| {
        if record.item.program == StartupProgram::Present {
            record.item.maker = record
                .item
                .program_path
                .as_deref()
                .and_then(|path| signer.maker(Path::new(path)));
        }
    });
    records.sort_by(|a, b| {
        (a.item.name.to_lowercase(), &a.item.label)
            .cmp(&(b.item.name.to_lowercase(), &b.item.label))
    });
    Read { records, unread }
}

/// Whether the program an item starts is there. Only a plain "not found" on
/// the startup disk counts as gone. `None` when the file names no program:
/// some apps leave such a placeholder to keep an old helper from coming back.
pub fn observe_program(command: &[String]) -> Option<StartupProgram> {
    let program = command.first().filter(|program| !program.is_empty())?;
    let path = Path::new(program);
    if !path.is_absolute() {
        return Some(StartupProgram::Unknown);
    }
    Some(match fs::metadata(path) {
        Ok(_) => StartupProgram::Present,
        Err(error) if error.kind() == ErrorKind::NotFound && is_certainly_gone(path) => {
            StartupProgram::Missing
        }
        Err(_) => StartupProgram::Unknown,
    })
}

/// `path` was not found. That is certain only when the nearest place on the
/// way to it that does exist is a real folder on the startup disk: a dangling
/// link, or a link to another disk, may only mean the disk is not connected.
fn is_certainly_gone(path: &Path) -> bool {
    if is_on_removable_place(path) {
        return false;
    }
    path.ancestors()
        .find(|place| fs::symlink_metadata(place).is_ok())
        .and_then(|place| fs::canonicalize(place).ok())
        .is_some_and(|place| !is_on_removable_place(&place))
}

fn domain_for(scope: StartupScope, launchd: &Launchd) -> Option<&Domain> {
    match scope {
        StartupScope::Computer => launchd.computer.as_ref(),
        _ => launchd.person.as_ref(),
    }
}

fn record(
    path: &Path,
    definition: Definition,
    scope: StartupScope,
    launchd: &Launchd,
    apps: &[InstalledApp],
) -> Option<StartupRecord> {
    if is_apple_item(
        &definition.label,
        definition.command.first().map(String::as_str),
    ) {
        return None;
    }
    let program = observe_program(&definition.command)?;
    let file_name = path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let label = if definition.label.is_empty() {
        file_name
    } else {
        definition.label.clone()
    };
    let is_neati = label == LOGIN_ITEM_LABEL;
    let telling = telling_path(definition.command.iter().map(String::as_str));
    let app = owning_app(apps, telling, &definition.app_ids, &label);
    let name = app
        .map(|app| app.name.clone())
        .or_else(|| telling.and_then(name_from_path))
        // A bare helper is often named by its label.
        .filter(|name| *name != label)
        .unwrap_or_else(|| name_from_label(&label));
    let facts = domain_for(scope, launchd).map(|domain| domain.facts(&label));
    Some(StartupRecord {
        item: StartupItem {
            id: Uuid::new_v4().to_string(),
            name,
            maker: None,
            app_name: app.map(|app| app.name.clone()),
            program_path: telling.map(|path| path.to_string_lossy().into_owned()),
            scope,
            state: state_of(facts),
            trigger: definition.trigger,
            program,
            control: control_of(scope, program, is_usable_label(&definition.label), is_neati),
            label,
        },
        path: path.to_path_buf(),
        identity: identity_from_path(path),
    })
}

/// The app an item belongs to: the bundle its program lives in, the app the
/// file names, or the app whose id the label extends
/// (`com.apphousekitchen.aldente-pro.helper`).
fn owning_app<'a>(
    apps: &'a [InstalledApp],
    program: Option<&Path>,
    app_ids: &[String],
    label: &str,
) -> Option<&'a InstalledApp> {
    program
        .and_then(|program| apps.iter().find(|app| program.starts_with(&app.path)))
        .or_else(|| apps.iter().find(|app| app_ids.contains(&app.bundle_id)))
        .or_else(|| {
            apps.iter().find(|app| {
                label
                    .strip_prefix(app.bundle_id.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })
        })
}

/// Helpers an app registered itself. Many apps ship one that was never turned
/// on, so only those launchd holds are listed.
fn app_helpers(app: &InstalledApp, launchd: &Launchd, apps: &[InstalledApp]) -> Vec<StartupRecord> {
    let library = app.path.join("Contents/Library");
    let mut found = Vec::new();
    for (folder, scope) in [
        ("LaunchAgents", StartupScope::Person),
        ("LaunchDaemons", StartupScope::Computer),
    ] {
        for path in entries(&library.join(folder), "plist", MAX_FILES).unwrap_or_default() {
            let Some(mut definition) = definition::read(&path) else {
                continue;
            };
            let loaded = domain_for(scope, launchd)
                .is_some_and(|domain| domain.facts(&definition.label).loaded);
            if !loaded {
                continue;
            }
            // These name their program relative to the app.
            if let Some(program) = definition.command.first_mut() {
                if !Path::new(program).is_absolute() {
                    *program = app.path.to_string_lossy().into_owned();
                }
            } else {
                definition
                    .command
                    .push(app.path.to_string_lossy().into_owned());
            }
            if let Some(mut record) = record(&path, definition, scope, launchd, apps) {
                record.item.scope = StartupScope::App;
                record.item.control =
                    control_of(StartupScope::App, record.item.program, false, false);
                found.push(record);
            }
        }
    }
    for path in entries(&library.join("LoginItems"), "app", MAX_FILES).unwrap_or_default() {
        let Some((_, label)) = bundle_identity(&path) else {
            continue;
        };
        let facts = launchd.person.as_ref().map(|domain| domain.facts(&label));
        if !facts.is_some_and(|facts| facts.loaded) {
            continue;
        }
        found.push(StartupRecord {
            item: StartupItem {
                id: Uuid::new_v4().to_string(),
                name: app.name.clone(),
                maker: None,
                app_name: Some(app.name.clone()),
                label,
                program_path: Some(path.to_string_lossy().into_owned()),
                scope: StartupScope::App,
                state: state_of(facts),
                trigger: StartupTrigger::Login,
                program: StartupProgram::Present,
                control: control_of(StartupScope::App, StartupProgram::Present, true, false),
            },
            identity: identity_from_path(&path),
            path,
        });
    }
    found
}

fn installed_apps(folders: &[PathBuf]) -> Vec<InstalledApp> {
    folders
        .iter()
        .flat_map(|folder| entries(folder, "app", MAX_APPS).unwrap_or_default())
        .filter_map(|path| {
            let (name, bundle_id) = bundle_identity(&path)?;
            Some(InstalledApp {
                name,
                bundle_id,
                path,
            })
        })
        .collect()
}

/// The name in the Finder and the bundle id.
fn bundle_identity(bundle: &Path) -> Option<(String, String)> {
    let value = crate::property_list::bundle_info(bundle).ok()?;
    let id = value
        .as_dictionary()?
        .get("CFBundleIdentifier")?
        .as_string()?
        .to_string();
    let name = bundle.file_stem()?.to_string_lossy().into_owned();
    (!id.is_empty()).then_some((name, id))
}

/// Direct children with `extension`, sorted. A missing folder has none.
fn entries(folder: &Path, extension: &str, limit: usize) -> Result<Vec<PathBuf>, ()> {
    let read = match fs::read_dir(folder) {
        Ok(read) => read,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(()),
    };
    let mut paths: Vec<PathBuf> = read
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|found| found == extension))
        .take(limit)
        .collect();
    paths.sort();
    Ok(paths)
}

#[cfg(all(test, unix))]
#[path = "inventory_tests.rs"]
mod tests;
