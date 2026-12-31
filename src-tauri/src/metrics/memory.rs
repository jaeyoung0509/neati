use crate::collection::{Admission, Inflight, SingleFlight};
use crate::metrics::memory_termination::{
    CreateMemoryLeaseParams, MemoryLeaseMember, MemoryTerminationStore,
};
use crate::models::{
    AppProcessorUse, MemoryMetrics, MemoryPressure, ProcessMemory, ProcessOwnership,
};
use crate::process_owner::ProcessOwner;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{ProcessesToUpdate, System};

/// Internal snapshot of memory metrics and verified termination candidates.
/// Captured in a single OS observation pass and not exposed directly over IPC.
#[derive(Clone, Debug)]
pub struct MemoryObservation {
    pub metrics: MemoryMetrics,
    pub termination_candidates: HashMap<String, Vec<MemoryLeaseMember>>,
    pub captured_at: Instant,
}

impl MemoryObservation {
    /// Mints fresh, verified one-shot termination leases into the given store
    /// and returns an enriched copy of the metrics.
    pub fn mint_metrics_with_leases(&self, store: &Mutex<MemoryTerminationStore>) -> MemoryMetrics {
        let mut metrics = self.metrics.clone();
        MemoryInspector::attach_termination_leases(
            &mut metrics,
            store,
            &self.termination_candidates,
        );
        metrics
    }
}

pub struct MemorySampler {
    system: Mutex<Option<System>>,
    last_process_refresh: Mutex<Option<Instant>>,
    compressed_cache: Mutex<Option<(Instant, u64)>>,
    process_refresh_counter: AtomicU64,
    cached_observation: Mutex<Option<Arc<MemoryObservation>>>,
    singleflight: SingleFlight<Arc<MemoryObservation>, ()>,
}

/// Owns observation collection independently from the IPC request that admitted it.
/// A window closing or cancelling its request must not strand compatible waiters or
/// leave the single-flight entry occupied until its TTL expires.
fn supervise_memory_observation(
    sampler: Arc<MemorySampler>,
    entry: Arc<Inflight<Arc<MemoryObservation>, ()>>,
    collect: impl FnOnce() -> MemoryObservation + Send + 'static,
) {
    tauri::async_runtime::spawn(async move {
        let result = tauri::async_runtime::spawn_blocking(move || Arc::new(collect()))
            .await
            .map_err(|error| format!("Memory observation worker panicked: {error}"));

        if let Ok(observation) = &result {
            *sampler
                .cached_observation
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(observation.clone());
        }

        sampler.singleflight.complete(&entry, result).await;
    });
}

impl Default for MemorySampler {
    fn default() -> Self {
        Self::new()
    }
}

impl MemorySampler {
    pub fn new() -> Self {
        Self {
            system: Mutex::new(None),
            last_process_refresh: Mutex::new(None),
            compressed_cache: Mutex::new(None),
            process_refresh_counter: AtomicU64::new(0),
            cached_observation: Mutex::new(None),
            singleflight: SingleFlight::default(),
        }
    }

    /// Number of full OS process table refreshes performed by this sampler.
    pub fn process_refresh_count(&self) -> u64 {
        self.process_refresh_counter.load(Ordering::SeqCst)
    }

    /// Whether a pass at `now` ends a window worth reporting, and starts the
    /// next one. A share is the work since the pass before, so the first pass
    /// has none, and one after a long pause would name an app that is done.
    fn ends_processor_window(&self, now: Instant) -> bool {
        self.last_process_refresh
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .replace(now)
            .is_some_and(|before| PROCESSOR_WINDOW.contains(&now.saturating_duration_since(before)))
    }

    #[cfg(test)]
    pub(crate) fn is_initialized(&self) -> bool {
        self.system
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_some()
    }

    /// Captures current system memory metrics and top resource-consuming developer processes.
    pub fn sample(&self) -> MemoryMetrics {
        self.observe().metrics
    }

    /// Single-pass observation: performs exactly one full process table refresh to collect
    /// both aggregate memory groups and verified termination candidate identities.
    pub fn observe(&self) -> MemoryObservation {
        let (
            total_bytes,
            used_bytes,
            available_bytes,
            free_bytes,
            swap_total_bytes,
            swap_used_bytes,
            top_processes,
            busiest_apps,
            termination_candidates,
        ) = {
            let mut guard = self
                .system
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let sys = guard.get_or_insert_with(System::new_all);
            sys.refresh_memory();

            let total_bytes = sys.total_memory();
            let used_bytes = sys.used_memory();
            let free_bytes = sys.free_memory();
            let available_bytes = sys.available_memory();
            let swap_total_bytes = sys.total_swap();
            let swap_used_bytes = sys.used_swap();

            // Refresh processes exactly once for this observation pass
            sys.refresh_processes(ProcessesToUpdate::All, true);
            let measures_processor = self.ends_processor_window(Instant::now());
            self.process_refresh_counter.fetch_add(1, Ordering::SeqCst);

            let own_pid = std::process::id();
            let own_uid = sys
                .process(sysinfo::Pid::from_u32(own_pid))
                .and_then(|process| process.effective_user_id().or_else(|| process.user_id()));
            let current_owner = ProcessOwner::current();

            let mut process_groups: HashMap<String, (u64, usize, u32, Vec<u32>, bool)> =
                HashMap::new();
            let mut processor_groups: HashMap<String, (f32, usize)> = HashMap::new();
            let mut termination_candidates: HashMap<String, Vec<MemoryLeaseMember>> =
                HashMap::new();
            // Provenance for the displayed groups comes from this same snapshot:
            // one entry per observed pid with its normalized display name and its
            // direct parent, so no second lookup is needed to explain a group.
            let mut captured: HashMap<u32, CapturedProcess> =
                HashMap::with_capacity(sys.processes().len());

            for (pid, process) in sys.processes() {
                let pid_u32 = pid.as_u32();
                let raw_name = process.name().to_string_lossy();
                let norm_name = MemoryInspector::normalize_process_name(&raw_name, process.exe());
                let mem = process.memory();
                let used = processor_groups.entry(norm_name.clone()).or_default();
                used.0 += process.cpu_usage();
                used.1 += 1;
                captured.insert(
                    pid_u32,
                    (
                        norm_name.clone(),
                        process.parent().map(|parent| parent.as_u32()),
                    ),
                );
                // Collect candidate members in this same pass.
                let member = MemoryInspector::termination_member(
                    pid_u32,
                    own_pid,
                    &raw_name,
                    &norm_name,
                    process,
                    own_uid,
                    &current_owner,
                );

                let entry = process_groups
                    .entry(norm_name.clone())
                    .or_insert_with(|| (0, 0, pid_u32, Vec::new(), false));
                entry.0 += mem;
                entry.1 += 1;
                entry.3.push(pid_u32);
                // A group is terminable only when this pass collected a member
                // whose identity a lease can revalidate.
                if let Some(member) = member {
                    entry.4 = true;
                    termination_candidates
                        .entry(norm_name)
                        .or_default()
                        .push(member);
                }
            }

            for members in termination_candidates.values_mut() {
                members.sort_by_key(|member| member.pid);
            }

            // Parent edges derived from the captured table once, so each displayed
            // group's ancestry can be walked without re-reading the process table.
            let parent_links: HashMap<u32, u32> = captured
                .iter()
                .filter_map(|(pid, (_, parent))| parent.map(|parent| (*pid, parent)))
                .collect();

            let mut top_processes: Vec<ProcessMemory> = process_groups
                .into_iter()
                .map(
                    |(name, (memory_bytes, process_count, _first_pid, mut pids, can_terminate))| {
                        pids.sort_unstable();
                        let representative_pid = pids.first().copied().unwrap_or(0);
                        let (parent_process_names, ownership) =
                            group_provenance(&pids, &captured, &parent_links, own_pid);
                        ProcessMemory {
                            pid: representative_pid,
                            pids,
                            can_terminate,
                            name,
                            memory_bytes,
                            process_count,
                            termination_lease_id: None,
                            parent_process_names,
                            ownership,
                        }
                    },
                )
                .collect();

            top_processes.sort_by_key(|process| std::cmp::Reverse(process.memory_bytes));
            top_processes.truncate(15);
            let busiest_apps =
                measures_processor.then(|| busiest_apps(processor_groups, sys.cpus().len()));

            (
                total_bytes,
                used_bytes,
                available_bytes,
                free_bytes,
                swap_total_bytes,
                swap_used_bytes,
                top_processes,
                busiest_apps,
                termination_candidates,
            )
        };

        // System lock is released before calculating compressed memory
        let compressed_bytes = self.compressed_memory();

        // Calculate memory pressure
        let used_ratio = if total_bytes > 0 {
            used_bytes as f64 / total_bytes as f64
        } else {
            0.0
        };

        let pressure = if used_ratio > 0.88
            || (swap_total_bytes > 0 && (swap_used_bytes as f64 / swap_total_bytes as f64) > 0.6)
        {
            MemoryPressure::Critical
        } else if used_ratio > 0.75 || swap_used_bytes > 1024 * 1024 * 1024 {
            MemoryPressure::Warning
        } else {
            MemoryPressure::Normal
        };

        let timestamp = neati_platform::unix_timestamp();

        MemoryObservation {
            metrics: MemoryMetrics {
                total_bytes,
                used_bytes,
                available_bytes,
                free_bytes,
                compressed_bytes,
                swap_used_bytes,
                swap_total_bytes,
                pressure,
                top_processes,
                busiest_apps,
                timestamp,
            },
            termination_candidates,
            captured_at: Instant::now(),
        }
    }

    /// Retrieves an observation, reusing a cached observation if within `max_age`
    /// or coalescing concurrent requests across windows with SingleFlight.
    pub async fn get_observation(
        self: &Arc<Self>,
        max_age: Duration,
    ) -> Result<Arc<MemoryObservation>, String> {
        if let Some(observation) = self.cached_observation(max_age) {
            return Ok(observation);
        }

        match self
            .singleflight
            .admit("memory_observation".to_string(), 0)
            .await
        {
            Admission::Own(entry) => {
                // Another collection may have populated the cache after this
                // request checked it but before it acquired admission.
                if let Some(observation) = self.cached_observation(max_age) {
                    self.singleflight
                        .complete(&entry, Ok(observation.clone()))
                        .await;
                    return Ok(observation);
                }
                let worker_sampler = self.clone();
                supervise_memory_observation(self.clone(), entry.clone(), move || {
                    worker_sampler.observe()
                });
                self.singleflight.wait(&entry).await
            }
            Admission::Wait(entry) => self.singleflight.wait(&entry).await,
        }
    }

    fn cached_observation(&self, max_age: Duration) -> Option<Arc<MemoryObservation>> {
        self.cached_observation
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .filter(|observation| observation.captured_at.elapsed() < max_age)
            .cloned()
    }

    fn compressed_memory(&self) -> u64 {
        const CACHE_TTL: Duration = Duration::from_secs(8);
        let now = Instant::now();

        {
            let cache = self
                .compressed_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some((cached_at, value)) = *cache {
                if now.duration_since(cached_at) < CACHE_TTL {
                    return value;
                }
            }
        }

        // Run subprocess outside the mutex
        let value = MemoryInspector::get_compressed_memory_macos().unwrap_or(0);
        *self
            .compressed_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((now, value));
        value
    }
}

pub struct MemoryInspector;

impl MemoryInspector {
    /// Captures current system memory metrics and top resource-consuming developer processes.
    pub fn get_metrics() -> MemoryMetrics {
        MemorySampler::new().sample()
    }

    /// Attaches short-lived backend-owned termination leases to terminable groups
    /// from pre-collected candidate identities (single-pass observation).
    pub fn attach_termination_leases(
        metrics: &mut MemoryMetrics,
        store: &Mutex<MemoryTerminationStore>,
        candidates: &HashMap<String, Vec<MemoryLeaseMember>>,
    ) {
        let now = Instant::now();
        let mut guard = store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for process in &mut metrics.top_processes {
            if !process.can_terminate {
                process.termination_lease_id = None;
                continue;
            }
            let Some(members) = candidates.get(&process.name) else {
                process.termination_lease_id = None;
                continue;
            };
            if members.is_empty() {
                process.termination_lease_id = None;
                continue;
            }
            let lease_id = guard.create_lease(CreateMemoryLeaseParams {
                group: process.name.clone(),
                members: members.clone(),
                can_terminate: true,
                // Windows has no safe generic graceful adapter. Its UI presents
                // the only supported action explicitly as Force Quit, while the
                // backend still requires this short-lived verified lease.
                force_authorized: cfg!(target_os = "windows"),
                now,
            });
            process.termination_lease_id = Some(lease_id);
        }
    }

    #[cfg(target_os = "macos")]
    fn get_compressed_memory_macos() -> Option<u64> {
        use std::process::Command;
        let out = neati_platform::subprocess::run_with_timeout(
            Command::new("vm_stat"),
            std::time::Duration::from_secs(3),
        )
        .ok()?;
        if !out.status.success() {
            return None;
        }

        let text = String::from_utf8_lossy(&out.stdout);
        // Look for "Pages occupied by compressor: 123456."
        for line in text.lines() {
            if line.contains("Pages occupied by compressor:") {
                let parts: Vec<&str> = line.split(':').collect();
                if parts.len() == 2 {
                    let num_str = parts[1].trim().trim_end_matches('.');
                    if let Ok(pages) = num_str.parse::<u64>() {
                        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
                        if page_size > 0 {
                            return Some(pages.saturating_mul(page_size as u64));
                        }
                    }
                }
            }
        }
        None
    }

    #[cfg(not(target_os = "macos"))]
    fn get_compressed_memory_macos() -> Option<u64> {
        None
    }
}

/// Maximum number of parent edges walked when tracing a displayed group member
/// back to this neati process. The bound keeps a cyclic or otherwise hostile
/// process table from turning provenance into an unbounded walk.
const MAX_ANCESTRY_HOPS: usize = 8;

/// How far apart two passes may be for the work between them to describe now.
const PROCESSOR_WINDOW: std::ops::RangeInclusive<Duration> =
    sysinfo::MINIMUM_CPU_UPDATE_INTERVAL..=Duration::from_secs(15);

/// How many apps are worth naming, and the share below which one is idle.
const BUSIEST_APPS: usize = 5;
const IDLE_BELOW_PERCENT: f32 = 0.5;

/// The apps that did the most work, busiest first.
///
/// The platform counts one full core as 100, so a sum is divided by the cores:
/// an app then reads on the same scale as the whole processor.
fn busiest_apps(groups: HashMap<String, (f32, usize)>, cores: usize) -> Vec<AppProcessorUse> {
    if cores == 0 {
        return Vec::new();
    }
    let mut apps: Vec<AppProcessorUse> = groups
        .into_iter()
        .map(|(name, (core_percent, process_count))| AppProcessorUse {
            name,
            percent: (core_percent / cores as f32).clamp(0.0, 100.0),
            process_count,
        })
        .filter(|app| app.percent >= IDLE_BELOW_PERCENT)
        .collect();
    apps.sort_by(|a, b| {
        b.percent
            .total_cmp(&a.percent)
            .then_with(|| a.name.cmp(&b.name))
    });
    apps.truncate(BUSIEST_APPS);
    apps
}

/// One process as captured by a single `refresh_processes` pass: its normalized
/// display name and its direct parent pid, both straight from the OS snapshot.
type CapturedProcess = (String, Option<u32>);

/// True when `target` is a strict ancestor of `start` in the captured parent
/// links, walking at most `max_hops` parent edges.
///
/// Semantics pinned by the tests:
/// - a pid is not its own ancestor, so `start == target` is false;
/// - a chain exactly `max_hops` edges long reaches `target`, a longer one does not;
/// - a pid absent from `parents` ends the chain (`false`), and the hop bound
///   makes a parent cycle terminate rather than loop.
fn ancestry_reaches(start: u32, target: u32, parents: &HashMap<u32, u32>, max_hops: usize) -> bool {
    if start == target {
        return false;
    }
    let mut current = start;
    for _ in 0..max_hops {
        let Some(&parent) = parents.get(&current) else {
            return false;
        };
        if parent == target {
            return true;
        }
        current = parent;
    }
    false
}

/// Derives a displayed group's origin from the same captured snapshot as its
/// memory figures: the distinct, sorted names of direct parents outside the
/// group, and whether every member traces back to this neati process.
///
/// Parents that are themselves members are implementation detail (for example,
/// `rust-analyzer-proc-macro-srv` is normalized into the `rust-analyzer` group)
/// and are omitted so the UI reports the group's external source. `ownership`
/// is `NeatiChild` only when every member has neati as a strict ancestor, so
/// one untraceable member leaves the group `Observed`.
fn group_provenance(
    members: &[u32],
    captured: &HashMap<u32, CapturedProcess>,
    parent_links: &HashMap<u32, u32>,
    neati_pid: u32,
) -> (Vec<String>, ProcessOwnership) {
    let mut parent_process_names: Vec<String> = Vec::new();
    let member_set: HashSet<u32> = members.iter().copied().collect();
    for member in members {
        let Some((_, Some(parent))) = captured.get(member) else {
            continue;
        };
        if member_set.contains(parent) {
            continue;
        }
        if let Some((name, _)) = captured.get(parent) {
            parent_process_names.push(name.clone());
        }
    }
    parent_process_names.sort();
    parent_process_names.dedup();

    let owned = !members.is_empty()
        && members
            .iter()
            .all(|member| ancestry_reaches(*member, neati_pid, parent_links, MAX_ANCESTRY_HOPS));

    let ownership = if owned {
        ProcessOwnership::NeatiChild
    } else {
        ProcessOwnership::Observed
    };
    (parent_process_names, ownership)
}

#[cfg(test)]
mod tests {
    use super::{
        ancestry_reaches, busiest_apps, group_provenance, supervise_memory_observation,
        MemoryObservation, MemorySampler, MAX_ANCESTRY_HOPS,
    };
    use crate::collection::Admission;
    use crate::metrics::memory_termination::MemoryTerminationStore;
    use crate::models::{MemoryMetrics, MemoryPressure, ProcessOwnership};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    fn observation_fixture() -> MemoryObservation {
        MemoryObservation {
            metrics: MemoryMetrics {
                total_bytes: 1,
                used_bytes: 0,
                available_bytes: 1,
                free_bytes: 1,
                compressed_bytes: 0,
                swap_used_bytes: 0,
                swap_total_bytes: 0,
                pressure: MemoryPressure::Normal,
                top_processes: Vec::new(),
                busiest_apps: None,
                timestamp: 1,
            },
            termination_candidates: HashMap::new(),
            captured_at: Instant::now(),
        }
    }

    #[test]
    fn an_app_reads_on_the_scale_of_the_whole_processor() {
        let groups = HashMap::from([
            // Three helpers that fill two and a half of eight cores.
            ("Xcode".to_string(), (250.0, 3)),
            ("Mail".to_string(), (40.0, 1)),
            // The same share as Mail, so the name decides and the list is still.
            ("Arc".to_string(), (40.0, 2)),
            ("Notes".to_string(), (0.8, 1)),
        ]);
        let apps = busiest_apps(groups, 8);
        let read: Vec<(&str, f32)> = apps
            .iter()
            .map(|app| (app.name.as_str(), app.percent))
            .collect();
        assert_eq!(read, [("Xcode", 31.25), ("Arc", 5.0), ("Mail", 5.0)]);
        assert_eq!(apps[0].process_count, 3);
    }

    #[test]
    fn only_the_busiest_five_are_named_and_no_core_names_none() {
        let groups: HashMap<String, (f32, usize)> = (1..=9)
            .map(|n| (format!("app{n}"), (n as f32 * 10.0, 1)))
            .collect();
        let apps = busiest_apps(groups.clone(), 1);
        assert_eq!(apps.len(), 5);
        assert_eq!(apps[0].name, "app9");
        assert!(busiest_apps(groups, 0).is_empty());
    }

    #[test]
    fn work_is_attributed_only_between_two_passes_close_together() {
        let sampler = MemorySampler::new();
        let start = Instant::now();
        assert!(!sampler.ends_processor_window(start));
        // Too close: the platform keeps its earlier counters.
        assert!(!sampler.ends_processor_window(start + Duration::from_millis(20)));
        let next = start + Duration::from_secs(3);
        assert!(sampler.ends_processor_window(next));
        // The window was hidden for ten minutes.
        assert!(!sampler.ends_processor_window(next + Duration::from_secs(600)));
        assert!(sampler.ends_processor_window(next + Duration::from_secs(603)));
    }

    #[test]
    fn memory_sampler_initializes_system_lazily() {
        let sampler = MemorySampler::new();
        // Before sampling, the inner System must be None
        assert!(sampler.system.lock().expect("mutex poisoned").is_none());

        // After sampling, the inner System is populated
        let metrics = sampler.sample();
        assert!(sampler.system.lock().expect("mutex poisoned").is_some());
        assert!(metrics.total_bytes > 0);
    }

    #[tokio::test]
    async fn single_observation_pass_refreshes_processes_once() {
        let sampler = MemorySampler::new();
        assert_eq!(sampler.process_refresh_count(), 0);

        let observation = sampler.observe();
        assert_eq!(sampler.process_refresh_count(), 1);
        assert!(observation.metrics.total_bytes > 0);

        for process in &observation.metrics.top_processes {
            if process.can_terminate {
                let candidates = observation.termination_candidates.get(&process.name);
                assert!(
                    candidates.is_some(),
                    "Terminable process {} must have pre-collected candidates",
                    process.name
                );
            }
        }
    }

    #[tokio::test]
    async fn concurrent_requests_share_observation_and_mint_separate_leases() {
        let sampler = Arc::new(MemorySampler::new());
        let store = Mutex::new(MemoryTerminationStore::new(64));

        let sampler1 = sampler.clone();
        let sampler2 = sampler.clone();

        let (obs1, obs2) = tokio::join!(
            sampler1.get_observation(Duration::from_millis(800)),
            sampler2.get_observation(Duration::from_millis(800)),
        );

        let obs1 = obs1.expect("obs1 failed");
        let obs2 = obs2.expect("obs2 failed");

        assert_eq!(sampler.process_refresh_count(), 1);

        let metrics1 = obs1.mint_metrics_with_leases(&store);
        let metrics2 = obs2.mint_metrics_with_leases(&store);

        for (p1, p2) in metrics1
            .top_processes
            .iter()
            .zip(metrics2.top_processes.iter())
        {
            if let (true, Some(id1), Some(id2)) = (
                p1.can_terminate,
                &p1.termination_lease_id,
                &p2.termination_lease_id,
            ) {
                assert_ne!(
                    id1, id2,
                    "Each response must receive a distinct one-shot lease ID"
                );

                let now = Instant::now();
                let lease1 = store.lock().unwrap().take_lease(id1, now);
                assert!(lease1.is_some(), "Lease 1 must be consumable");

                let guard = store.lock().unwrap();
                let lease2_peek = guard.peek_lease(id2, now);
                assert!(
                    lease2_peek.is_some(),
                    "Lease 2 must remain valid after consuming lease 1"
                );
            }
        }
    }

    #[tokio::test]
    async fn cancelled_observation_request_does_not_abandon_shared_collection() {
        let sampler = Arc::new(MemorySampler::new());
        let entry = match sampler
            .singleflight
            .admit("memory_observation".to_string(), 0)
            .await
        {
            Admission::Own(entry) => entry,
            Admission::Wait(_) => unreachable!(),
        };
        let (release, released) = std::sync::mpsc::channel();
        supervise_memory_observation(sampler.clone(), entry.clone(), move || {
            released.recv().unwrap();
            observation_fixture()
        });

        let admitting_request = {
            let sampler = sampler.clone();
            let entry = entry.clone();
            tokio::spawn(async move { sampler.singleflight.wait(&entry).await })
        };
        admitting_request.abort();
        let _ = admitting_request.await;

        release.send(()).unwrap();
        let observation =
            tokio::time::timeout(Duration::from_secs(1), sampler.singleflight.wait(&entry))
                .await
                .expect("detached observation supervisor did not complete")
                .expect("observation collection failed");
        assert_eq!(observation.metrics.total_bytes, 1);

        let retry = sampler
            .singleflight
            .admit("memory_observation".to_string(), 0)
            .await;
        let retry_entry = match retry {
            Admission::Own(entry) => entry,
            Admission::Wait(_) => panic!("completed observation remained in flight"),
        };
        sampler
            .singleflight
            .complete(&retry_entry, Ok(Arc::new(observation_fixture())))
            .await;
    }

    #[tokio::test]
    async fn panicking_observation_completes_waiters_and_allows_retry() {
        let sampler = Arc::new(MemorySampler::new());
        let entry = match sampler
            .singleflight
            .admit("memory_observation".to_string(), 0)
            .await
        {
            Admission::Own(entry) => entry,
            Admission::Wait(_) => unreachable!(),
        };
        supervise_memory_observation(sampler.clone(), entry.clone(), || panic!("fixture failure"));

        let result =
            tokio::time::timeout(Duration::from_secs(1), sampler.singleflight.wait(&entry))
                .await
                .expect("panicking observation stranded its waiters");
        assert!(result.is_err());

        let retry = sampler
            .singleflight
            .admit("memory_observation".to_string(), 0)
            .await;
        let retry_entry = match retry {
            Admission::Own(entry) => entry,
            Admission::Wait(_) => panic!("failed observation remained in flight"),
        };
        sampler
            .singleflight
            .complete(&retry_entry, Ok(Arc::new(observation_fixture())))
            .await;
    }

    /// Builds a captured-table fixture so provenance can be tested without a
    /// live process table.
    fn captured_table(entries: &[(u32, &str, Option<u32>)]) -> HashMap<u32, (String, Option<u32>)> {
        entries
            .iter()
            .map(|(pid, name, parent)| (*pid, ((*name).to_string(), *parent)))
            .collect()
    }

    fn link_table(captured: &HashMap<u32, (String, Option<u32>)>) -> HashMap<u32, u32> {
        captured
            .iter()
            .filter_map(|(pid, (_, parent))| parent.map(|parent| (*pid, parent)))
            .collect()
    }

    #[test]
    fn ancestry_reaches_treats_the_direct_parent_edge_as_one_hop() {
        let parents = HashMap::from([(5_u32, 1_u32)]);
        assert!(ancestry_reaches(5, 1, &parents, MAX_ANCESTRY_HOPS));
        assert!(ancestry_reaches(5, 1, &parents, 1));
    }

    #[test]
    fn ancestry_reaches_walks_multiple_generations() {
        let parents = HashMap::from([(5_u32, 4_u32), (4, 3), (3, 1)]);
        assert!(ancestry_reaches(5, 1, &parents, MAX_ANCESTRY_HOPS));
        // Every intermediate pid except the start can itself be a target.
        assert!(ancestry_reaches(5, 4, &parents, MAX_ANCESTRY_HOPS));
        assert!(ancestry_reaches(4, 1, &parents, MAX_ANCESTRY_HOPS));
    }

    #[test]
    fn ancestry_reaches_is_false_for_self_because_a_pid_is_not_its_own_ancestor() {
        let parents = HashMap::from([(5_u32, 5_u32)]);
        assert!(!ancestry_reaches(7, 7, &parents, MAX_ANCESTRY_HOPS));
        assert!(!ancestry_reaches(5, 5, &parents, MAX_ANCESTRY_HOPS));
    }

    #[test]
    fn ancestry_reaches_terminates_false_on_a_parent_cycle() {
        let parents = HashMap::from([(10_u32, 11_u32), (11, 10)]);
        assert!(!ancestry_reaches(10, 99, &parents, MAX_ANCESTRY_HOPS));
        // A cycle whose target really is an ancestor still resolves.
        assert!(ancestry_reaches(10, 11, &parents, MAX_ANCESTRY_HOPS));
    }

    #[test]
    fn ancestry_reaches_is_false_for_a_pid_absent_from_the_table() {
        let parents = HashMap::from([(5_u32, 1_u32)]);
        assert!(!ancestry_reaches(42, 1, &parents, MAX_ANCESTRY_HOPS));
        // A member whose parent is missing ends the chain rather than guessing.
        let dangling = HashMap::from([(5_u32, 42_u32)]);
        assert!(!ancestry_reaches(5, 1, &dangling, MAX_ANCESTRY_HOPS));
    }

    #[test]
    fn ancestry_reaches_accepts_a_chain_exactly_at_the_hop_bound_and_rejects_one_past_it() {
        // 5 -> 4 -> 3 -> 2 -> 1, so the target is exactly 4 parent edges away.
        let parents = HashMap::from([(5_u32, 4_u32), (4, 3), (3, 2), (2, 1)]);
        assert!(ancestry_reaches(5, 1, &parents, 4));
        assert!(!ancestry_reaches(5, 1, &parents, 3));
        // Zero hops examines no parent edge at all.
        assert!(!ancestry_reaches(5, 1, &parents, 0));
    }

    #[test]
    fn group_with_every_member_traced_to_neati_is_neati_child() {
        let captured = captured_table(&[
            (100, "neati", None),
            (101, "Node.js", Some(100)),
            (102, "Node.js", Some(100)),
        ]);
        let links = link_table(&captured);
        assert_eq!(
            group_provenance(&[101, 102], &captured, &links, 100),
            (vec!["neati".to_string()], ProcessOwnership::NeatiChild)
        );
    }

    #[test]
    fn mixed_group_is_observed_because_a_partial_match_never_claims_ownership() {
        let captured = captured_table(&[
            (100, "neati", None),
            (101, "Node.js", Some(100)),
            (200, "rust-analyzer", Some(300)),
        ]);
        let links = link_table(&captured);
        let (names, ownership) = group_provenance(&[101, 200], &captured, &links, 100);
        assert_eq!(ownership, ProcessOwnership::Observed);
        // Only the resolvable parent is reported; the unknown pid adds nothing.
        assert_eq!(names, vec!["neati".to_string()]);
    }

    #[test]
    fn group_reports_every_distinct_parent_name_sorted() {
        let captured = captured_table(&[
            (100, "neati", None),
            (105, "Warp", None),
            (101, "rust-analyzer", Some(105)),
            (102, "rust-analyzer", Some(100)),
            (103, "rust-analyzer", Some(105)),
        ]);
        let links = link_table(&captured);
        let (names, ownership) = group_provenance(&[101, 102, 103], &captured, &links, 100);
        assert_eq!(
            names,
            vec!["Warp".to_string(), "neati".to_string()],
            "parents are de-duplicated and sorted"
        );
        assert_eq!(ownership, ProcessOwnership::Observed);
    }

    #[test]
    fn group_omits_internal_parent_and_reports_external_source() {
        let captured = captured_table(&[
            (105, "Warp", None),
            (101, "rust-analyzer", Some(105)),
            (102, "rust-analyzer", Some(101)),
            (103, "rust-analyzer", Some(101)),
        ]);
        let links = link_table(&captured);

        assert_eq!(
            group_provenance(&[101, 102, 103], &captured, &links, 999),
            (vec!["Warp".to_string()], ProcessOwnership::Observed),
            "proc-macro children should not make rust-analyzer look like its own source"
        );
    }

    #[test]
    fn member_with_unresolved_parent_contributes_no_name_and_does_not_own_the_group() {
        let captured = captured_table(&[(200, "rust-analyzer", Some(555))]);
        let links = link_table(&captured);
        assert_eq!(
            group_provenance(&[200], &captured, &links, 100),
            (Vec::new(), ProcessOwnership::Observed)
        );
    }

    #[test]
    fn group_containing_the_neati_process_itself_is_not_owned() {
        let captured = captured_table(&[(100, "neati", None), (101, "Node.js", Some(100))]);
        let links = link_table(&captured);
        assert_eq!(
            group_provenance(&[100], &captured, &links, 100),
            (Vec::new(), ProcessOwnership::Observed),
            "a process is not its own child, even though it is the neati pid"
        );
    }
}
