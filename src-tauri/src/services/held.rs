//! Previews that wait for one answer.
//!
//! A window shows what an action would do, asks, and then names only the
//! preview's opaque id. The preview stays here, expires, and is capped.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use uuid::Uuid;

/// How long a shown preview may be acted on.
pub const HELD_TTL: Duration = Duration::from_secs(15 * 60);
/// Previews of each kind held at once.
pub const HELD_CAP: usize = 4;

pub struct Held<T> {
    entries: Mutex<HashMap<Uuid, (Instant, T)>>,
    ttl: Duration,
}

impl<T: Clone> Held<T> {
    pub fn new(ttl: Duration) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            ttl,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, (Instant, T)>> {
        // The entries are disposable previews; a poisoned lock is recovered.
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn insert(&self, value: T) -> Uuid {
        let mut entries = self.lock();
        let now = Instant::now();
        entries.retain(|_, (created, _)| now.duration_since(*created) < self.ttl);
        while entries.len() >= HELD_CAP {
            let Some(oldest) = entries
                .iter()
                .min_by_key(|(_, (created, _))| *created)
                .map(|(id, _)| *id)
            else {
                break;
            };
            entries.remove(&oldest);
        }
        let id = Uuid::new_v4();
        entries.insert(id, (now, value));
        id
    }

    pub fn peek(&self, id: &Uuid) -> Option<T> {
        let entries = self.lock();
        entries
            .get(id)
            .filter(|(created, _)| created.elapsed() < self.ttl)
            .map(|(_, value)| value.clone())
    }

    pub fn take(&self, id: &Uuid) -> Option<T> {
        let mut entries = self.lock();
        entries
            .remove(id)
            .filter(|(created, _)| created.elapsed() < self.ttl)
            .map(|(_, value)| value)
    }
}

/// The answer to an id that is unknown, used or too old.
pub fn expired() -> String {
    "This review expired or was already used. Prepare it again.".to_string()
}
