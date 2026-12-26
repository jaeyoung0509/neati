//! A bounded store of short-lived, one-shot leases.
//!
//! A lease is the backend's private record of something the interface was
//! shown and may ask to act on once. The interface holds only the key. This
//! module owns the lifetime rules every such registry needs: a TTL, a hard
//! cap, oldest-first eviction and one-shot consumption. What a lease must
//! still match before anything is done with it belongs to its owner.

use std::collections::VecDeque;
use std::ops::Add;

/// Leases of type `L`, timed by `T` with a time to live of type `D`.
///
/// Entries are kept in one queue, least recently inserted first, so there is
/// no separate eviction order that could disagree with the leases held.
#[derive(Debug)]
pub struct LeaseStore<L, T, D> {
    capacity: usize,
    ttl: D,
    entries: VecDeque<Entry<L, T>>,
}

#[derive(Debug)]
struct Entry<L, T> {
    key: String,
    lease: L,
    expires_at: T,
}

impl<L, T, D> LeaseStore<L, T, D>
where
    T: Copy + Ord + Add<D, Output = T>,
    D: Copy,
{
    /// A capacity of zero is raised to one, so an inserted lease is usable.
    pub fn new(capacity: usize, ttl: D) -> Self {
        Self {
            capacity: capacity.max(1),
            ttl,
            entries: VecDeque::new(),
        }
    }

    /// Stores `lease` under `key`, replacing the lease that key had. At the
    /// cap the least recently inserted key makes room.
    pub fn insert(&mut self, key: String, lease: L, now: T) {
        self.entries
            .retain(|entry| entry.expires_at > now && entry.key != key);
        while self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry {
            key,
            lease,
            expires_at: now + self.ttl,
        });
    }

    /// Reads a live lease without consuming it. A lease is expired from the
    /// moment its TTL has passed.
    pub fn peek(&self, key: &str, now: T) -> Option<&L> {
        self.entries
            .iter()
            .find(|entry| entry.key == key && entry.expires_at > now)
            .map(|entry| &entry.lease)
    }

    /// Removes and returns a live lease, so a key authorizes at most once.
    pub fn take(&mut self, key: &str, now: T) -> Option<L> {
        self.prune(now);
        let index = self.entries.iter().position(|entry| entry.key == key)?;
        self.entries.remove(index).map(|entry| entry.lease)
    }

    pub fn prune(&mut self, now: T) {
        self.entries.retain(|entry| entry.expires_at > now);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::LeaseStore;
    use std::time::{Duration, Instant};

    fn store(capacity: usize) -> LeaseStore<u32, u64, u64> {
        LeaseStore::new(capacity, 30)
    }

    #[test]
    fn a_lease_expires_exactly_at_its_ttl() {
        let mut store = store(4);
        store.insert("a".into(), 1, 10);

        assert_eq!(store.peek("a", 39), Some(&1));
        assert_eq!(store.peek("a", 40), None);
        assert_eq!(store.take("a", 40), None);
        assert!(store.is_empty(), "an expired lease is not kept");
    }

    #[test]
    fn a_monotonic_clock_follows_the_same_rule() {
        let mut store = LeaseStore::new(4, Duration::from_secs(30));
        let start = Instant::now();
        store.insert("a".into(), 1, start);

        assert!(store
            .peek("a", start + Duration::from_millis(29_999))
            .is_some());
        assert!(store.peek("a", start + Duration::from_secs(30)).is_none());
    }

    #[test]
    fn a_lease_is_taken_once_and_reading_does_not_consume_it() {
        let mut store = store(4);
        store.insert("a".into(), 1, 10);

        assert_eq!(store.peek("a", 11), Some(&1));
        assert_eq!(store.take("a", 11), Some(1));
        assert_eq!(store.take("a", 11), None);
        assert_eq!(store.peek("a", 11), None);
    }

    #[test]
    fn a_thousand_refreshes_of_one_key_keep_one_entry() {
        let mut store = store(4);
        for value in 0..1_000 {
            store.insert("a".into(), value, 10);
        }

        assert_eq!(store.len(), 1);
        assert_eq!(store.take("a", 11), Some(999));
    }

    #[test]
    fn the_cap_evicts_the_least_recently_refreshed_key() {
        let mut store = store(3);
        store.insert("a".into(), 1, 10);
        store.insert("b".into(), 2, 10);
        store.insert("a".into(), 3, 11);
        store.insert("c".into(), 4, 11);
        // Refreshing at the cap replaces in place of evicting.
        store.insert("c".into(), 5, 11);
        assert_eq!(store.len(), 3);

        store.insert("d".into(), 6, 11);

        assert_eq!(store.len(), 3);
        assert_eq!(store.peek("b", 12), None);
        assert_eq!(store.peek("a", 12), Some(&3));
        assert_eq!(store.peek("c", 12), Some(&5));
        assert_eq!(store.peek("d", 12), Some(&6));
    }

    #[test]
    fn expired_leases_leave_before_a_live_one_is_evicted() {
        let mut store = store(2);
        store.insert("live".into(), 1, 10);
        store.insert("expired".into(), 2, 0);

        store.insert("new".into(), 3, 30);

        assert_eq!(store.peek("live", 30), Some(&1));
        assert_eq!(store.peek("new", 30), Some(&3));
    }
}
