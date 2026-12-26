//! Lightweight, sanitized runtime-efficiency instrumentation.
//!
//! Counts collection admissions, cache hits, joins and outcomes (#136), which
//! the single-flight tests read. No argv, credentials, prompts, full paths, or
//! raw provider output are stored.

use std::sync::atomic::{AtomicU64, Ordering};

/// Sanitized counters for collection admission.
///
/// All fields are process-wide atomics so background and foreground paths can
/// record without holding a shared-state lock.
#[derive(Debug, Default)]
pub struct RuntimeMetrics {
    collection_admissions: AtomicU64,
    cache_hits: AtomicU64,
    coalesced_joins: AtomicU64,
    collections_started: AtomicU64,
    collections_completed: AtomicU64,
    collections_failed: AtomicU64,
}

impl RuntimeMetrics {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_admission(&self) {
        self.collection_admissions.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_cache_hit(&self) {
        self.cache_hits.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_coalesced_join(&self) {
        self.coalesced_joins.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_collection_started(&self) {
        self.collections_started.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_collection_completed(&self) {
        self.collections_completed.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_collection_failed(&self) {
        self.collections_failed.fetch_add(1, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> RuntimeMetricsSnapshot {
        RuntimeMetricsSnapshot {
            collection_admissions: self.collection_admissions.load(Ordering::Relaxed),
            cache_hits: self.cache_hits.load(Ordering::Relaxed),
            coalesced_joins: self.coalesced_joins.load(Ordering::Relaxed),
            collections_started: self.collections_started.load(Ordering::Relaxed),
            collections_completed: self.collections_completed.load(Ordering::Relaxed),
            collections_failed: self.collections_failed.load(Ordering::Relaxed),
        }
    }
}

/// Plain snapshot for tests and local baseline scripts. Integer fields stay far
/// below JavaScript `Number.MAX_SAFE_INTEGER`; if these counters are ever
/// exposed over IPC they must use the shared `ipc_numeric` serde adapter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuntimeMetricsSnapshot {
    pub collection_admissions: u64,
    pub cache_hits: u64,
    pub coalesced_joins: u64,
    pub collections_started: u64,
    pub collections_completed: u64,
    pub collections_failed: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_accumulate_without_recording_secrets() {
        let metrics = RuntimeMetrics::new();
        metrics.record_admission();
        metrics.record_cache_hit();
        metrics.record_coalesced_join();
        metrics.record_collection_started();
        metrics.record_collection_completed();

        let snapshot = metrics.snapshot();
        assert_eq!(snapshot.collection_admissions, 1);
        assert_eq!(snapshot.cache_hits, 1);
        assert_eq!(snapshot.coalesced_joins, 1);
        assert_eq!(snapshot.collections_started, 1);
        assert_eq!(snapshot.collections_completed, 1);
    }

    #[test]
    fn concurrent_increments_do_not_lose_updates() {
        use std::sync::Arc;

        let metrics = Arc::new(RuntimeMetrics::new());
        let mut handles = Vec::new();
        for _ in 0..8 {
            let metrics = metrics.clone();
            handles.push(std::thread::spawn(move || {
                for _ in 0..100 {
                    metrics.record_admission();
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(metrics.snapshot().collection_admissions, 800);
    }
}
