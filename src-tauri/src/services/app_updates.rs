//! App updates in one place: one check, then one app at a time (#610).
//!
//! The window sends an id from the last check and the version it showed. It
//! never sends a path, an address or a cask name, and an update installs only
//! while the app is still the one that was checked.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use neati_core::domain::app_updates::{
    appcast, cask, decide, electron, status_of, CaskFacts, Decision, DeveloperAnswer, Offer,
};
use neati_platform::PlatformEnvironment;
use uuid::Uuid;

use crate::app_updates::bundle::{self, Bundle, Feed};
use crate::app_updates::homebrew::Homebrew;
use crate::app_updates::web::PublicWeb;
use crate::app_updates::{appcast_xml, catalogue};
use crate::models::{
    AppUpdate, AppUpdateReport, AppUpgrade, PlatformKind, UpdateSource, UpdateStatus, UpdateStep,
};

const NEATI_ID: &str = "com.neati.desktop";
const FEED_LIMIT: u64 = 8 * 1024 * 1024;
const FEED_TIMEOUT: Duration = Duration::from_secs(12);
const CATALOGUE_TIMEOUT: Duration = Duration::from_secs(60);
/// Feeds asked at once.
const WORKERS: usize = 8;
const OLD_LIST: &str = "This list is out of date. Check again.";

/// What this Mac says while updates are looked up.
pub trait AppHost: Send + Sync {
    /// Whether a program inside a bundle is running.
    fn is_running(&self, bundle: &Path) -> bool;
    /// "27.0", or nothing when it could not be read.
    fn macos_version(&self) -> Option<String>;
}

pub struct NativeAppHost;

impl AppHost for NativeAppHost {
    fn macos_version(&self) -> Option<String> {
        sysinfo::System::os_version().filter(|version| !version.is_empty())
    }

    fn is_running(&self, bundle: &Path) -> bool {
        crate::process_list::running_programs()
            .is_none_or(|programs| crate::process_list::runs_inside(&programs, bundle))
    }
}

#[derive(Clone)]
struct Checked {
    update: AppUpdate,
    bundle: Bundle,
    cask: Option<CaskFacts>,
    homepage: Option<String>,
}

pub struct AppUpdates {
    environment: Arc<PlatformEnvironment>,
    folders: Vec<PathBuf>,
    web: Arc<dyn PublicWeb>,
    homebrew: Arc<dyn Homebrew>,
    host: Arc<dyn AppHost>,
    checked: Mutex<Vec<Checked>>,
    /// Homebrew does one thing at a time.
    upgrading: Mutex<()>,
}

impl AppUpdates {
    pub fn new(
        environment: Arc<PlatformEnvironment>,
        web: Arc<dyn PublicWeb>,
        homebrew: Arc<dyn Homebrew>,
        host: Arc<dyn AppHost>,
    ) -> Self {
        let folders = environment
            .program_files()
            .into_iter()
            .chain(
                environment
                    .user_home()
                    .map(|home| home.join("Applications")),
            )
            .collect();
        Self {
            environment,
            folders,
            web,
            homebrew,
            host,
            checked: Mutex::new(Vec::new()),
            upgrading: Mutex::new(()),
        }
    }

    #[cfg(test)]
    fn with_folders(mut self, folders: Vec<PathBuf>) -> Self {
        self.folders = folders;
        self
    }

    /// Asks every source once. Blocks for the network.
    pub fn check(&self) -> Result<AppUpdateReport, String> {
        if self.environment.platform() != PlatformKind::Macos {
            return Err("Updates of other apps can be checked only on macOS.".to_string());
        }
        let bundles = bundle::installed(&self.folders);
        let names: HashSet<String> = bundles.iter().map(file_name).collect();
        let macos = self.host.macos_version();
        let installed_casks = self.homebrew.installed_casks();
        let (casks, answers) = std::thread::scope(|scope| {
            let casks = scope.spawn(|| {
                let json =
                    self.web
                        .fetch(catalogue::URL, catalogue::MAX_BYTES, CATALOGUE_TIMEOUT)?;
                catalogue::parse(&json, &names)
            });
            let answers = self.ask_developers(&bundles, macos.as_deref());
            (casks.join().unwrap_or_default(), answers)
        });
        let catalogue_read = casks.is_some();
        let casks = casks.unwrap_or_default();
        let checked: Vec<Checked> = bundles
            .into_iter()
            .zip(answers)
            .map(|(bundle, answer)| {
                let found = cask::find(
                    &casks,
                    &file_name(&bundle),
                    bundle.bundle_id.as_deref(),
                    &|token| installed_casks.contains(token),
                );
                let homepage = found
                    .and_then(|cask| cask.homepage.clone())
                    .filter(|url| url.starts_with("https://"));
                let facts = found.map(|cask| CaskFacts {
                    token: cask.token.clone(),
                    offer: cask.offer(),
                    managed: installed_casks.contains(&cask.token),
                    plain: cask.is_plain_app(),
                    self_updating: cask.auto_updates == Some(true),
                    has_homepage: homepage.is_some(),
                });
                let decision = looked_after(&bundle).unwrap_or_else(|| {
                    decide(
                        &bundle.version,
                        &answer,
                        facts.as_ref(),
                        catalogue_read,
                        macos.as_deref(),
                    )
                });
                Checked {
                    update: AppUpdate {
                        id: Uuid::new_v4().to_string(),
                        name: bundle.name.clone(),
                        installed_version: shown_version(&bundle),
                        source: decision.source,
                        status: decision.status,
                        step: decision.step,
                    },
                    bundle,
                    cask: facts,
                    homepage,
                }
            })
            .collect();
        let apps = checked.iter().map(|app| app.update.clone()).collect();
        *lock(&self.checked) = checked;
        Ok(AppUpdateReport {
            apps,
            catalogue_read,
        })
    }

    /// One answer per bundle, in order.
    fn ask_developers(&self, bundles: &[Bundle], macos: Option<&str>) -> Vec<DeveloperAnswer> {
        let next = AtomicUsize::new(0);
        let answers = Mutex::new(vec![DeveloperAnswer::NoFeed; bundles.len()]);
        std::thread::scope(|scope| {
            for _ in 0..WORKERS.min(bundles.len()) {
                scope.spawn(|| {
                    while let Some((at, bundle)) = {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        bundles.get(at).map(|bundle| (at, bundle))
                    } {
                        if looked_after(bundle).is_some() {
                            continue;
                        }
                        let Some(feed) = &bundle.feed else { continue };
                        let answer = self
                            .ask(feed, macos)
                            .map_or(DeveloperAnswer::Unreachable, DeveloperAnswer::Offer);
                        lock(&answers)[at] = answer;
                    }
                });
            }
        });
        answers
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn ask(&self, feed: &Feed, macos: Option<&str>) -> Option<Offer> {
        match feed {
            Feed::Sparkle(url) => {
                let xml = self.web.fetch(url, FEED_LIMIT, FEED_TIMEOUT)?;
                appcast::newest(appcast_xml::parse(&xml)?, macos)
            }
            Feed::Electron(url) => {
                let yaml = self.web.fetch(url, FEED_LIMIT, FEED_TIMEOUT)?;
                let yaml = String::from_utf8(yaml).ok()?;
                Some(Offer {
                    version: electron::newest_version(&yaml)?.to_string(),
                    build: None,
                    minimum_macos: None,
                })
            }
        }
    }

    /// Lets Homebrew replace one app, and answers with what is there then. Only
    /// the same app at the offered version, or past it, is up to date.
    pub fn upgrade(&self, id: &str, version: &str) -> Result<AppUpgrade, String> {
        let _one = self
            .upgrading
            .try_lock()
            .map_err(|_| "Another app is being updated. Try again when it is done.".to_string())?;
        let mut app = self.app(id)?;
        let offered = match &app.update.status {
            UpdateStatus::Available { version } => version.as_str(),
            _ => return Err(OLD_LIST.to_string()),
        };
        let (
            Some(CaskFacts {
                token,
                offer: Some(offer),
                ..
            }),
            UpdateStep::Homebrew,
        ) = (&app.cask, &app.update.step)
        else {
            return Err("Homebrew does not look after this app.".to_string());
        };
        if offered != version || bundle::read(&app.bundle.path).as_ref() != Some(&app.bundle) {
            return Err(OLD_LIST.to_string());
        }
        if self.host.is_running(&app.bundle.path) {
            return Err(format!("Quit {} first, then update it.", app.update.name));
        }
        let stopped = self.homebrew.upgrade(token).err();
        let name = &app.update.name;
        let Some(now) = bundle::read(&app.bundle.path) else {
            return Err(format!(
                "{name} is not in its folder any more. {} In Terminal, run: brew reinstall --cask {token}",
                stopped.unwrap_or_default()
            ));
        };
        if now.bundle_id != app.bundle.bundle_id {
            return Err(format!("Another app is where {name} was. Check again."));
        }
        // Already offered, so this Mac's macOS can run it.
        let status = status_of(&now.version, offer, None);
        let installed = shown_version(&now);
        let problem = if status == UpdateStatus::Current {
            None
        } else if now.version == app.bundle.version {
            Some(stopped.unwrap_or_else(|| {
                "Homebrew finished, but the app is still the same version.".to_string()
            }))
        } else {
            let real = installed.as_deref().unwrap_or("unknown");
            let moved = format!("{name} is version {real} now, not {version}.");
            Some(stopped.map_or(moved.clone(), |reason| format!("{moved} {reason}")))
        };
        if !matches!(status, UpdateStatus::Available { .. }) {
            app.update.step = UpdateStep::None;
        }
        app.update.status = status;
        app.update.installed_version = installed;
        app.bundle = now;
        let answer = AppUpgrade {
            app: app.update.clone(),
            problem,
        };
        if let Some(shown) = lock(&self.checked)
            .iter_mut()
            .find(|shown| shown.update.id == id)
        {
            *shown = app;
        }
        Ok(answer)
    }

    /// Takes the person to where the update is: the app, its website or the
    /// App Store.
    pub fn destination(&self, id: &str) -> Result<UpdateDestination, String> {
        let app = self.app(id)?;
        match app.update.step {
            UpdateStep::OpenApp => Ok(UpdateDestination::App(app.bundle.path)),
            UpdateStep::AppStore => Ok(UpdateDestination::AppStore),
            UpdateStep::Website => app
                .homepage
                .map(UpdateDestination::Website)
                .ok_or_else(|| OLD_LIST.to_string()),
            _ => Err("There is nothing to open for this app.".to_string()),
        }
    }

    pub fn icon(&self, id: &str) -> Result<Option<String>, String> {
        use base64::Engine as _;
        let app = self.app(id)?;
        Ok(bundle::icon(&app.bundle.path).map(|png| {
            format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(png)
            )
        }))
    }

    fn app(&self, id: &str) -> Result<Checked, String> {
        lock(&self.checked)
            .iter()
            .find(|app| app.update.id == id)
            .cloned()
            .ok_or_else(|| OLD_LIST.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateDestination {
    App(PathBuf),
    Website(String),
    AppStore,
}

pub fn open(destination: &UpdateDestination) -> Result<(), String> {
    use neati_platform::system_actions;
    match destination {
        UpdateDestination::App(path) => system_actions::open_app(path),
        UpdateDestination::Website(url) => system_actions::open_website(url),
        UpdateDestination::AppStore => system_actions::open_app_store_updates(),
    }
}

/// Apps another updater looks after, which are not looked up at all.
fn looked_after(bundle: &Bundle) -> Option<Decision> {
    let id = bundle.bundle_id.as_deref().unwrap_or_default();
    let (source, step) = if id == NEATI_ID {
        (UpdateSource::Neati, UpdateStep::None)
    } else if bundle.from_app_store {
        (UpdateSource::AppStore, UpdateStep::AppStore)
    } else if id.starts_with("com.apple.") {
        (UpdateSource::Macos, UpdateStep::None)
    } else {
        return None;
    };
    Some(Decision {
        source,
        status: UpdateStatus::Elsewhere,
        step,
    })
}

fn shown_version(bundle: &Bundle) -> Option<String> {
    let version = &bundle.version;
    version.short.clone().or_else(|| version.build.clone())
}

fn file_name(bundle: &Bundle) -> String {
    let name = bundle.path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // The list is replaced whole, so a poisoned lock holds a usable one.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(all(test, unix))]
#[path = "app_updates_tests.rs"]
mod tests;
