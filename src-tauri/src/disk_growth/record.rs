//! The record's rules, free of files and clocks.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::models::{DiskGrowth, LocationGrowth, ObservationQuality, ScanItem};

const DAY: u64 = 86_400;
/// Days kept; the oldest go first.
const MAX_DAYS: usize = 60;
/// Locations kept per day. The catalog is far smaller than this.
const MAX_LOCATIONS: usize = 1_000;
/// The span a change is stated over, when that much is recorded.
const COMPARED_DAYS: u64 = 7;
/// Growth below this is everyday noise.
const NOTABLE_BYTES: u64 = 1024 * 1024 * 1024;
/// Locations named at once.
const MAX_NAMED: usize = 5;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrowthRecord {
    #[serde(default)]
    days: Vec<DayEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct DayEntry {
    /// Days since 1970, UTC.
    day: u64,
    at: u64,
    free_bytes: u64,
    /// Bytes by catalog id, only where every item was measured in full.
    sizes: BTreeMap<String, u64>,
}

/// The bytes of each catalog location this scan measured in full.
///
/// `known` keeps ids outside the catalog out of the file: an extra profile's
/// id is made from the person's own folder.
pub(super) fn measured_sizes<'a>(
    items: impl IntoIterator<Item = &'a ScanItem>,
    known: impl Fn(&str) -> bool,
) -> BTreeMap<String, u64> {
    let mut sizes = BTreeMap::<String, u64>::new();
    let mut unknown = BTreeSet::new();
    for item in items {
        if item.quality == ObservationQuality::Fresh {
            let size = sizes.entry(item.signature_id.clone()).or_default();
            *size = size.saturating_add(item.size.observed_bytes());
        } else {
            unknown.insert(item.signature_id.as_str());
        }
    }
    sizes.retain(|id, _| !unknown.contains(id.as_str()) && known(id));
    sizes
}

impl GrowthRecord {
    /// Orders and bounds whatever the file held.
    pub(super) fn sanitize(mut self) -> Self {
        self.days.sort_by_key(|entry| entry.day);
        self.days.dedup_by_key(|entry| entry.day);
        self.bound();
        self
    }

    /// Today's entry becomes this scan: one entry per day, the latest wins.
    pub(super) fn add(&mut self, now: u64, free_bytes: u64, sizes: BTreeMap<String, u64>) {
        let day = now / DAY;
        // A clock that went back must not leave entries in the future.
        self.days.retain(|entry| entry.day < day);
        self.days.push(DayEntry {
            day,
            at: now,
            free_bytes,
            sizes,
        });
        self.bound();
    }

    fn bound(&mut self) {
        let extra = self.days.len().saturating_sub(MAX_DAYS);
        self.days.drain(..extra);
        for entry in &mut self.days {
            while entry.sizes.len() > MAX_LOCATIONS {
                entry.sizes.pop_last();
            }
        }
    }

    /// The change between the latest entry and the one about a week before it.
    /// `describe` names a catalog id; an id the catalog dropped is left out.
    pub(super) fn growth(
        &self,
        describe: impl Fn(&str) -> Option<(String, String)>,
    ) -> Option<DiskGrowth> {
        let (latest, earlier) = self.days.split_last()?;
        let base = earlier
            .iter()
            .rev()
            .find(|entry| latest.day - entry.day >= COMPARED_DAYS)
            .or_else(|| earlier.first())?;
        // Both days must have measured a location in full to compare it.
        let mut grown: Vec<LocationGrowth> = latest
            .sizes
            .iter()
            .filter_map(|(id, bytes)| {
                let grown_by = bytes.checked_sub(*base.sizes.get(id)?)?;
                if grown_by < NOTABLE_BYTES {
                    return None;
                }
                let (name, description) = describe(id)?;
                Some(LocationGrowth {
                    signature_id: id.clone(),
                    name,
                    description,
                    bytes: *bytes,
                    grown_by,
                })
            })
            .collect();
        grown.sort_by(|left, right| {
            right
                .grown_by
                .cmp(&left.grown_by)
                .then_with(|| left.signature_id.cmp(&right.signature_id))
        });
        grown.truncate(MAX_NAMED);
        Some(DiskGrowth {
            since: base.at,
            until: latest.at,
            days: (latest.day - base.day) as u32,
            free_before: base.free_bytes,
            free_after: latest.free_bytes,
            grown,
        })
    }
}
