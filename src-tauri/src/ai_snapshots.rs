//! Backend-owned domain services for usage and activity snapshots.
//!
//! Commands and the background runtime consume these helpers rather than
//! invoking collectors independently. Each service owns its cache contract and
//! one in-flight collection per normalized request key via [`SingleFlight`].
//!
//! - Usage keys derive from the provider selection order, the extra accounts
//!   and a non-secret key-presence flag. Response ordering follows the requested provider order.
//! - Activity keys include the inactivity threshold so background and
//!   foreground paths cannot silently publish differently configured results.
//! - Force bypasses a completed cache but joins an already-running compatible
//!   refresh. Configuration changes bump the generation; an old completion
//!   never overwrites the newer cache.
//! - Caches hold *raw* registries/snapshots. Final project enrichment
//!   (dev ports, artifact sizes) is explicit per consumer so a raw refresh
//!   cannot replace an enriched snapshot required by the project view.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::agent_activity::AgentActivityRegistry;
use crate::ai_providers::UsageRequest;
use crate::collection::{
    activity_request_key, usage_request_key, Admission, Inflight, SingleFlight,
};
use crate::models::{AiProviderUsage, AiUsageSnapshot, ProviderId};
use crate::runtime_metrics::RuntimeMetrics;
use neati_platform::unix_timestamp;

const USAGE_CACHE_TTL_SECS: u64 = 60;

/// One observation several surfaces share: the last value, the collection in
/// flight, and the generation that decides whether a finished collection may
/// still be published.
///
/// The three belong together. A caller that held the cache without the
/// generation could clear it and have a collection that began earlier bring
/// the old value back.
pub struct SharedSnapshot<T, P> {
    cache: Arc<Mutex<Option<T>>>,
    flight: Arc<SingleFlight<T, P>>,
    generation: Arc<AtomicU64>,
    metrics: Arc<RuntimeMetrics>,
}

pub type UsageSnapshots = SharedSnapshot<AiUsageSnapshot, AiProviderUsage>;
pub type ActivitySnapshots = SharedSnapshot<AgentActivityRegistry, ()>;

impl<T, P> Clone for SharedSnapshot<T, P> {
    fn clone(&self) -> Self {
        Self {
            cache: self.cache.clone(),
            flight: self.flight.clone(),
            generation: self.generation.clone(),
            metrics: self.metrics.clone(),
        }
    }
}

impl<T, P> SharedSnapshot<T, P>
where
    T: Clone + Send + 'static,
    P: Clone + Send + 'static,
{
    pub fn new(metrics: Arc<RuntimeMetrics>) -> Self {
        Self {
            cache: Arc::new(Mutex::new(None)),
            flight: Arc::new(SingleFlight::with_metrics(metrics.clone())),
            generation: Arc::new(AtomicU64::new(1)),
            metrics,
        }
    }

    /// The value is disposable, so a poisoned lock is recovered.
    fn cached(&self) -> MutexGuard<'_, Option<T>> {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Reads the last value, however old, without collecting.
    pub fn latest<R>(&self, read: impl FnOnce(Option<&T>) -> R) -> R {
        read(self.cached().as_ref())
    }

    /// Drops the value, under the same lock a finished collection publishes
    /// under, so one that began earlier cannot bring it back.
    pub fn invalidate(&self) {
        let mut cached = self.cached();
        self.generation.fetch_add(1, Ordering::SeqCst);
        *cached = None;
    }

    /// The last value when `usable` accepts it, counted as a cache hit.
    fn hit(&self, usable: impl FnOnce(&T) -> bool) -> Option<T> {
        let value = self
            .cached()
            .as_ref()
            .filter(|value| usable(value))
            .cloned();
        if value.is_some() {
            self.metrics.record_cache_hit();
        }
        value
    }

    /// Runs `collect` on a detached supervisor that always publishes success
    /// or worker failure, even when the request that admitted this collection
    /// is dropped.
    fn supervise(
        &self,
        expected_generation: u64,
        entry: Arc<Inflight<T, P>>,
        collect: impl FnOnce() -> T + Send + 'static,
    ) {
        let shared = self.clone();
        tauri::async_runtime::spawn(async move {
            let result = tauri::async_runtime::spawn_blocking(collect)
                .await
                .map_err(|error| format!("Snapshot collection failed: {error}"));
            if let Ok(snapshot) = &result {
                let mut cached = shared.cached();
                if shared.generation.load(Ordering::SeqCst) == expected_generation {
                    *cached = Some(snapshot.clone());
                }
            }
            shared.flight.complete(&entry, result).await;
        });
    }

    #[cfg(test)]
    pub(crate) fn hold(&self, value: T) {
        *self.cached() = Some(value);
    }

    #[cfg(test)]
    pub(crate) fn current_generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
}

impl UsageSnapshots {
    /// Fetch a usage snapshot through the shared single-flight.
    ///
    /// `on_provider` receives incremental provider observations for the caller's
    /// own progress channel. Late joiners replay buffered observations through
    /// their own callback without starting another collector.
    pub async fn fetch(
        &self,
        collection_service: Arc<crate::ai_providers::ProviderCollectionService>,
        credentials: Arc<dyn crate::ai_providers::CredentialStore>,
        request: UsageRequest,
        force: bool,
        on_provider: impl Fn(AiProviderUsage) + Send + Sync + Clone + 'static,
    ) -> Result<AiUsageSnapshot, String> {
        let gen = self.generation.load(Ordering::SeqCst);
        let has_openrouter_key = credentials
            .get(ProviderId::OpenRouter)
            .ok()
            .flatten()
            .is_some();
        let key =
            usage_request_key(&request.providers, has_openrouter_key) + &request.accounts_key();
        let now = unix_timestamp();
        let usable = |snapshot: &AiUsageSnapshot| {
            snapshot.is_fresh_at(now, USAGE_CACHE_TTL_SECS) && request.is_answered_by(snapshot)
        };

        if !force {
            if let Some(snapshot) = self.hit(usable) {
                for provider in &snapshot.providers {
                    on_provider(provider.clone());
                }
                return Ok(snapshot);
            }
        }

        match self.flight.admit(key.clone(), gen).await {
            Admission::Wait(inflight) => {
                let snapshot = self
                    .flight
                    .wait_with_progress(&inflight, |batch| {
                        for provider in batch {
                            on_provider(provider);
                        }
                    })
                    .await?;
                Ok(snapshot)
            }
            Admission::Own(inflight) => {
                if !force {
                    if let Some(snapshot) = self.hit(usable) {
                        for provider in &snapshot.providers {
                            self.flight.push_progress(&inflight, provider.clone());
                            on_provider(provider.clone());
                        }
                        self.flight.complete(&inflight, Ok(snapshot.clone())).await;
                        return Ok(snapshot);
                    }
                }
                let progress_sf = self.flight.clone();
                let progress_entry = inflight.clone();
                let creds = credentials.clone();
                // Read when this collection starts: a settings change clears the
                // cache, so a removed account is never carried forward.
                let previous = self.latest(|snapshot| snapshot.cloned());
                let service = collection_service.clone();
                self.supervise(gen, inflight.clone(), move || {
                    service.collect_request(creds, &request, previous.as_ref(), move |provider| {
                        progress_sf.push_progress(&progress_entry, provider)
                    })
                });
                self.flight
                    .wait_with_progress(&inflight, |batch| {
                        for provider in batch {
                            on_provider(provider);
                        }
                    })
                    .await
            }
        }
    }
}

impl ActivitySnapshots {
    /// Fetch a raw activity registry through the shared single-flight. The cached
    /// value is always raw; callers apply explicit enrichment for their view.
    pub async fn fetch(
        &self,
        environment: &Arc<neati_platform::PlatformEnvironment>,
        inactivity_threshold_secs: u64,
        force: bool,
    ) -> Result<AgentActivityRegistry, String> {
        let gen = self.generation.load(Ordering::SeqCst);
        let environment = environment.clone();
        let key = activity_request_key(inactivity_threshold_secs);
        let now = unix_timestamp();
        let fresh = |registry: &AgentActivityRegistry| {
            now.saturating_sub(registry.snapshot.observed_at)
                < crate::agent_activity::SNAPSHOT_TTL_SECONDS
        };

        if !force {
            if let Some(registry) = self.hit(fresh) {
                return Ok(registry);
            }
        }

        match self.flight.admit(key.clone(), gen).await {
            Admission::Wait(inflight) => self.flight.wait(&inflight).await,
            Admission::Own(inflight) => {
                if !force {
                    if let Some(registry) = self.hit(fresh) {
                        self.flight.complete(&inflight, Ok(registry.clone())).await;
                        return Ok(registry);
                    }
                }
                self.supervise(gen, inflight.clone(), move || {
                    crate::agent_activity::collect_registry_with_inactivity_threshold(
                        inactivity_threshold_secs,
                        &environment,
                    )
                });
                self.flight.wait(&inflight).await
            }
        }
    }
}

/// Explicit project-view enrichment applied to a raw registry clone. The shared
/// cache keeps the raw value; only the response carries ports/artifact sizes.
pub fn enrich_activity_for_project_view(
    mut registry: AgentActivityRegistry,
    dev_store: &Arc<Mutex<crate::dev_ports::DevelopmentPortStore>>,
    storage_service: &Arc<crate::services::StorageService>,
    environment: &neati_platform::PlatformEnvironment,
) -> AgentActivityRegistry {
    let listeners = crate::dev_ports::list_listeners_with_context(
        dev_store,
        &crate::dev_ports::RealDevPortSystem::new(environment.flavor()),
        environment.user_home().as_deref(),
    )
    .unwrap_or_default();
    let artifact_sizes = storage_service.cached_developer_artifact_sizes();
    for project in &mut registry.snapshot.projects {
        if let Some(root) = registry.project_roots.get(&project.identity.id) {
            project.artifact_size_bytes = artifact_sizes.get(root).copied();
            for listener in &listeners {
                let Some(path) = listener.working_directory.as_deref() else {
                    continue;
                };
                if let Ok(canon) = path.canonicalize() {
                    if canon.starts_with(root)
                        && !project.dev_ports.contains(&listener.listener.port)
                    {
                        project.dev_ports.push(listener.listener.port);
                    }
                }
            }
            project.dev_ports.sort_unstable();
        }
    }
    registry
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared_text() -> SharedSnapshot<String, ()> {
        SharedSnapshot::new(Arc::new(RuntimeMetrics::new()))
    }

    #[tokio::test]
    async fn invalidated_collection_cannot_repopulate_cache() {
        let shared = shared_text();
        let entry = match shared.flight.admit("test".into(), 1).await {
            Admission::Own(entry) => entry,
            Admission::Wait(_) => unreachable!(),
        };
        let (release, released) = std::sync::mpsc::channel();
        shared.supervise(1, entry.clone(), move || {
            released.recv().unwrap();
            "stale".to_string()
        });
        shared.invalidate();
        release.send(()).unwrap();
        assert_eq!(
            tokio::time::timeout(
                std::time::Duration::from_secs(5),
                shared.flight.wait(&entry)
            )
            .await
            .unwrap()
            .unwrap(),
            "stale"
        );
        assert!(shared.latest(|value| value.is_none()));
    }

    #[tokio::test]
    async fn cancelled_admitting_request_does_not_abandon_collection() {
        let shared = shared_text();
        let entry = match shared.flight.admit("test".into(), 1).await {
            Admission::Own(entry) => entry,
            Admission::Wait(_) => unreachable!(),
        };
        let (release, released) = std::sync::mpsc::channel();
        shared.supervise(1, entry.clone(), move || {
            released.recv().unwrap();
            "finished".to_string()
        });
        let first = {
            let shared = shared.clone();
            let entry = entry.clone();
            tokio::spawn(async move { shared.flight.wait(&entry).await })
        };
        first.abort();
        let _ = first.await;
        release.send(()).unwrap();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            shared.flight.wait(&entry),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(result, "finished");
        assert_eq!(
            shared.latest(|value| value.cloned()).as_deref(),
            Some("finished")
        );
    }

    #[tokio::test]
    async fn panicking_collector_completes_waiters_and_allows_retry() {
        let shared = shared_text();
        let entry = match shared.flight.admit("test".into(), 1).await {
            Admission::Own(entry) => entry,
            Admission::Wait(_) => unreachable!(),
        };
        shared.supervise(1, entry.clone(), || panic!("fixture failure"));
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            shared.flight.wait(&entry),
        )
        .await
        .unwrap();
        assert!(result.is_err());
        assert!(matches!(
            shared.flight.admit("test".into(), 1).await,
            Admission::Own(_)
        ));
    }

    #[tokio::test]
    async fn concurrent_usage_requests_share_one_collection() {
        let metrics = Arc::new(RuntimeMetrics::new());
        let shared = UsageSnapshots::new(metrics.clone());
        let service = Arc::new(crate::ai_providers::ProviderCollectionService::new(
            Arc::new(neati_platform::PlatformEnvironment::simulated(
                neati_platform::PathFlavor::Posix,
            )),
        ));
        let providers = vec![ProviderId::Cursor, ProviderId::GrokBuild];
        let barrier = Arc::new(tokio::sync::Barrier::new(6));
        let mut handles = Vec::new();
        for _ in 0..6 {
            let shared = shared.clone();
            let service = service.clone();
            let providers = providers.clone();
            let barrier = barrier.clone();
            handles.push(tokio::spawn(async move {
                barrier.wait().await;
                shared
                    .fetch(
                        service,
                        Arc::new(crate::ai_providers::InMemoryCredentialStore::new()),
                        UsageRequest::default_accounts(providers),
                        false,
                        |_| {},
                    )
                    .await
                    .unwrap()
            }));
        }
        let mut snapshots = Vec::new();
        for handle in handles {
            snapshots.push(handle.await.unwrap());
        }
        // All callers observe the same ordered providers from one collection.
        for snapshot in &snapshots {
            assert_eq!(
                snapshot.providers.iter().map(|p| p.id).collect::<Vec<_>>(),
                vec![ProviderId::Cursor, ProviderId::GrokBuild]
            );
        }
        let counts = metrics.snapshot();
        assert_eq!(counts.collections_started, 1);
        assert!(counts.coalesced_joins >= 1);
    }

    #[tokio::test]
    async fn forced_usage_joins_running_collection() {
        let metrics = Arc::new(RuntimeMetrics::new());
        let shared = UsageSnapshots::new(metrics.clone());
        let service = Arc::new(crate::ai_providers::ProviderCollectionService::new(
            Arc::new(neati_platform::PlatformEnvironment::simulated(
                neati_platform::PathFlavor::Posix,
            )),
        ));
        let providers = vec![ProviderId::Cursor, ProviderId::GrokBuild];
        // Barrier-driven: forced and normal refreshes admitted together must
        // join one compatible running collection instead of duplicating it.
        let barrier = Arc::new(tokio::sync::Barrier::new(4));
        let mut handles = Vec::new();
        for force in [false, true, false, true] {
            let shared = shared.clone();
            let service = service.clone();
            let providers = providers.clone();
            let barrier = barrier.clone();
            handles.push(tokio::spawn(async move {
                barrier.wait().await;
                shared
                    .fetch(
                        service,
                        Arc::new(crate::ai_providers::InMemoryCredentialStore::new()),
                        UsageRequest::default_accounts(providers),
                        force,
                        |_| {},
                    )
                    .await
                    .unwrap()
            }));
        }
        let mut snapshots = Vec::new();
        for handle in handles {
            snapshots.push(handle.await.unwrap());
        }
        for snapshot in &snapshots {
            assert_eq!(snapshot.providers.len(), snapshots[0].providers.len());
        }
        assert_eq!(metrics.snapshot().collections_started, 1);
    }

    #[tokio::test]
    async fn concurrent_activity_requests_share_one_collection() {
        let metrics = Arc::new(RuntimeMetrics::new());
        let shared = ActivitySnapshots::new(metrics.clone());
        let barrier = Arc::new(tokio::sync::Barrier::new(4));
        let mut handles = Vec::new();
        for _ in 0..4 {
            let environment = Arc::new(neati_platform::PlatformEnvironment::native());
            let shared = shared.clone();
            let barrier = barrier.clone();
            handles.push(tokio::spawn(async move {
                barrier.wait().await;
                shared.fetch(&environment, 900, false).await.unwrap()
            }));
        }
        for handle in handles {
            handle.await.unwrap();
        }
        let counts = metrics.snapshot();
        assert_eq!(counts.collections_started, 1);
    }
}
