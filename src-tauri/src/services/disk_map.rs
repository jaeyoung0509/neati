//! What fills the disk, folder by folder (#615).
//!
//! One map is measured when the person asks and is kept until the next one.
//! The window names folders by ids of that map; a path is never sent to it or
//! accepted from it. Nothing here can change or delete anything.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use neati_core::domain::disk_map::{DiskMap, KnownPlace, Place};
use neati_platform::{PlatformEnvironment, SystemActionProvider};
use uuid::Uuid;

use super::progress::DiskMapSink;
use crate::disk_map::Walk;
use crate::execution_budget::{install_shared, ExecutionBudgets};
use crate::models::{DiskMapFolder, DiskMapItem, DiskMapProgress, DiskMapStep};
use crate::operation_gate::StorageOperationGate;

const OLD_MAP: &str = "This map is out of date. Measure again.";
const RUNNING: &str = "The disk is already being measured.";
pub const STOPPED: &str = "Stopped. Nothing was changed.";
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

struct Held {
    id: Uuid,
    map: DiskMap,
    /// Where each place of the map is, in the map's order.
    places: Vec<PathBuf>,
    elsewhere_bytes: u64,
    measured_at: u64,
}

pub struct DiskMapService {
    environment: Arc<PlatformEnvironment>,
    actions: Arc<dyn SystemActionProvider>,
    operation_gate: StorageOperationGate,
    budgets: Arc<ExecutionBudgets>,
    held: Mutex<Option<Arc<Held>>>,
    running: Mutex<Option<Arc<Walk>>>,
}

/// One place a map starts from.
struct Start {
    path: PathBuf,
    name: String,
    known: Option<KnownPlace>,
    is_home: bool,
}

impl DiskMapService {
    pub fn new(
        environment: Arc<PlatformEnvironment>,
        actions: Arc<dyn SystemActionProvider>,
        operation_gate: StorageOperationGate,
        budgets: Arc<ExecutionBudgets>,
    ) -> Self {
        Self {
            environment,
            actions,
            operation_gate,
            budgets,
            held: Mutex::default(),
            running: Mutex::default(),
        }
    }

    /// Measures the Mac and answers with its first level.
    pub async fn measure(
        self: &Arc<Self>,
        progress: Arc<dyn DiskMapSink>,
    ) -> Result<DiskMapFolder, String> {
        let walk = Arc::new(Walk::default());
        {
            let mut running = lock(&self.running);
            if running.is_some() {
                return Err(RUNNING.to_string());
            }
            *running = Some(walk.clone());
        }
        // Gives the place back however this ends, also when it is dropped.
        let _running = Running(self.clone());
        let permit = self.budgets.acquire_storage_read().await?;
        let service = self.clone();
        crate::blocking::run_blocking(
            move || {
                let _permit = permit;
                let used = used_bytes(&service.environment);
                let starts = starts(&service.environment);
                let held = service
                    .operation_gate
                    .run_read(|| watched(&walk, &*progress, || build(&walk, starts, used)))?;
                let held = Arc::new(held);
                *lock(&service.held) = Some(held.clone());
                view(&held, 0).ok_or_else(|| OLD_MAP.to_string())
            },
            "Disk map worker panicked",
        )
        .await
    }

    pub fn cancel(&self) {
        if let Some(walk) = lock(&self.running).as_ref() {
            walk.cancelled.store(true, Ordering::Relaxed);
        }
    }

    /// The last map's first level, if one was measured since neati opened.
    pub fn current(&self) -> Option<DiskMapFolder> {
        let held = lock(&self.held).clone()?;
        view(&held, 0)
    }

    pub fn open(&self, id: &str) -> Result<DiskMapFolder, String> {
        let (held, index) = self.resolve(id)?;
        view(&held, index).ok_or_else(|| OLD_MAP.to_string())
    }

    pub fn reveal(&self, id: &str) -> Result<(), String> {
        let (held, index) = self.resolve(id)?;
        let (place, names) = held.map.locate(index).ok_or(OLD_MAP)?;
        let mut path = held.places.get(place).ok_or(OLD_MAP)?.clone();
        path.extend(names);
        if std::fs::symlink_metadata(&path).is_err() {
            return Err("It is not there any more. Measure again.".to_string());
        }
        self.actions.reveal_path(&path)
    }

    fn resolve(&self, id: &str) -> Result<(Arc<Held>, usize), String> {
        let (map, index) = id.split_once(':').ok_or(OLD_MAP)?;
        let index = index.parse().map_err(|_| OLD_MAP)?;
        lock(&self.held)
            .clone()
            .filter(|held| held.id.to_string() == map)
            .map(|held| (held, index))
            .ok_or_else(|| OLD_MAP.to_string())
    }
}

struct Running(Arc<DiskMapService>);

impl Drop for Running {
    fn drop(&mut self) {
        // A dropped request also stops its walk.
        if let Some(walk) = lock(&self.0.running).take() {
            walk.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

/// Reports how far the walk is while `work` runs.
fn watched<T>(walk: &Walk, progress: &dyn DiskMapSink, work: impl FnOnce() -> T) -> T {
    let (done, finished) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            while finished.recv_timeout(PROGRESS_EVERY)
                == Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            {
                progress.emit(DiskMapProgress {
                    files: walk.files.load(Ordering::Relaxed),
                    bytes: walk.bytes.load(Ordering::Relaxed),
                });
            }
        });
        // Dropped also when `work` panics, which ends the thread above.
        let _done = done;
        work()
    })
}

fn build(walk: &Walk, starts: Vec<Start>, used: Option<u64>) -> Result<Held, String> {
    let apart: Vec<PathBuf> = starts.iter().map(|start| start.path.clone()).collect();
    let mut found: Vec<(PathBuf, Place)> = Vec::new();
    for start in starts {
        let measure = || walk.measure(&start.path, &start.name, &apart);
        let Some(measured) = install_shared(measure, measure) else {
            continue;
        };
        found.push((
            start.path,
            Place {
                is_home: start.is_home,
                known: start.known,
                measured,
            },
        ));
    }
    if walk.cancelled.load(Ordering::Relaxed) {
        return Err(STOPPED.to_string());
    }
    let (places, measured): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    let map = DiskMap::new("This Mac".to_string(), measured);
    let bytes = map.view(0).map_or(0, |view| view.bytes);
    Ok(Held {
        id: Uuid::new_v4(),
        map,
        places,
        elsewhere_bytes: used.unwrap_or(0).saturating_sub(bytes),
        measured_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    })
}

fn view(held: &Held, index: usize) -> Option<DiskMapFolder> {
    let view = held.map.view(index)?;
    let id = |index: usize| format!("{}:{index}", held.id);
    Some(DiskMapFolder {
        trail: view
            .trail
            .iter()
            .map(|(index, name)| DiskMapStep {
                id: id(*index),
                name: name.to_string(),
            })
            .collect(),
        bytes: view.bytes,
        known: view.known,
        items: view
            .items
            .iter()
            .map(|item| DiskMapItem {
                id: id(item.index),
                name: item.name.to_string(),
                kind: item.kind,
                bytes: item.bytes,
                known: item.known,
                opens: item.opens,
            })
            .collect(),
        rest_bytes: view.rest_bytes,
        unread: view.unread,
        elsewhere_bytes: (index == 0).then_some(held.elsewhere_bytes),
        measured_at: held.measured_at,
    })
}

/// The home folder, and what programs keep outside it.
fn starts(environment: &PlatformEnvironment) -> Vec<Start> {
    let start = |path: &str, name: &str, known| Start {
        path: PathBuf::from(path),
        name: name.to_string(),
        known,
        is_home: false,
    };
    let mut starts = vec![
        start("/Applications", "Applications", Some(KnownPlace::Apps)),
        start("/opt/homebrew", "Homebrew", Some(KnownPlace::Homebrew)),
        start("/Library", "Library for all users", None),
        start("/usr/local", "/usr/local", None),
        start("/private/var/vm", "Swap", Some(KnownPlace::SwapFiles)),
        start("/private/var", "System data", None),
        start("/Users/Shared", "Shared", None),
    ];
    if let Some(home) = environment.user_home() {
        starts.push(Start {
            name: "Home".to_string(),
            path: home,
            known: None,
            is_home: true,
        });
    }
    starts
}

fn used_bytes(environment: &PlatformEnvironment) -> Option<u64> {
    crate::metrics::DiskMetricsCollector::get_volumes(environment)
        .into_iter()
        .find(|volume| volume.is_primary)
        .map(|volume| volume.used_bytes)
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    // Every value here is a disposable reading.
    value
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
#[path = "disk_map_tests.rs"]
mod tests;
