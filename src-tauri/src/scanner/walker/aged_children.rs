//! The children of an aged root, each reported as its own unit.
//!
//! A child is inventoried whatever its age: the age policy decides
//! eligibility, not visibility. That is the difference between "this cache is
//! 4 GB and it is being written right now" and a namespace that silently
//! vanishes from the totals.

use super::root_scan::RootScan;
use super::*;
use crate::safety::StaleEntryPolicy;
use crate::scanner::SCAN_INCOMPLETE;
use crate::signatures::exclusions::{is_excluded, is_excluded_namespace, is_included_namespace};

/// How many namespaces outside a signature's scope one root may observe.
const COVERAGE_LIMIT: usize = 64;

/// One enumerated child, in enumeration order: either already decided while
/// classifying (a coverage observation, a link, an unreadable entry) or waiting
/// for its tree measurement.
enum AgedSlot {
    Ready(Box<ScanItem>),
    Measure(AgedChild),
}

/// Children of one root that become rows. Every account can write to the shared
/// temporary folder, so its size is not ours to trust.
const CHILD_LIMIT: usize = 16_384;

/// A classified child whose tree is measured before its item is built.
struct AgedChild {
    path: std::path::PathBuf,
    name: String,
    facts: CandidateFacts,
}

/// How the signature ages what it finds, and the moment it is judged at.
struct AgeRule {
    min_age_days: u32,
    /// A signature that removes stale entries ages each entry of a namespace;
    /// every other aged signature removes a child whole and ages that child's
    /// whole tree. The strategy is the difference, and it decides which verdict
    /// the scan reports.
    stale_policy: Option<StaleEntryPolicy>,
    now: u64,
}

/// What listing a root produced. Classification is sequential and keeps
/// enumeration order; the children it admits are measured afterwards, side by
/// side.
#[derive(Default)]
struct Enumeration {
    slots: Vec<AgedSlot>,
    observed_outside: usize,
    /// Why the listing itself is incomplete.
    failure: Option<String>,
    issue: Option<ScanGapKind>,
}

impl Enumeration {
    fn ready(&mut self, item: ScanItem) {
        self.slots.push(AgedSlot::Ready(Box::new(item)));
    }
}

impl RootScan<'_> {
    pub(super) fn aged_children(
        &self,
        min_age_days: u32,
        timings: &mut SignatureTimings,
    ) -> Vec<ScanItem> {
        let context = self.context;
        if context.cancellation.is_cancelled() {
            return Vec::new();
        }
        // This function reads the namespace root directly. Count that root here
        // instead of in the generic signature loop so every filesystem entry is
        // represented exactly once in traversal metrics.
        context.counters.visit_entry();
        let entries = match self.open_aged_root() {
            Ok(entries) => entries,
            Err(item) => return item.map(|item| *item).into_iter().collect(),
        };
        let rule = AgeRule {
            min_age_days,
            stale_policy: (self.signature.strategy == CleanStrategy::DeleteStaleContents)
                .then(|| StaleEntryPolicy::from_days(min_age_days)),
            now: neati_platform::unix_timestamp(),
        };
        let preparation_started = Instant::now();
        let policy = TreeObservationPolicy::new(&self.signature.exclusions, context.environment);
        timings.policy_preparation += preparation_started.elapsed();

        let mut listed = self.classify_children(entries, timings);
        let failure = listed.failure.take();
        let issue = listed.issue;
        let mut items = self.measure_children(listed.slots, &policy, &rule, timings);
        if let Some(reason) = failure {
            items.push(self.unavailable_aged(
                format!("{}.unavailable", self.item_id(None)),
                self.display_name() + SCAN_INCOMPLETE,
                self.root,
                reason,
                issue,
            ));
        }
        items
    }

    /// The root's entries; or, when it cannot be listed, the row that says why
    /// (none for a root that does not exist).
    fn open_aged_root(&self) -> Result<fs::ReadDir, Option<Box<ScanItem>>> {
        let unavailable = |reason: String, issue: Option<ScanGapKind>| {
            Some(Box::new(self.unavailable_aged(
                format!("{}.unavailable", self.item_id(None)),
                self.display_name(),
                self.root,
                reason,
                issue,
            )))
        };
        let root_is_link = SymlinkGuard::is_symlink(self.root);
        let opened = match fs::symlink_metadata(self.root) {
            Ok(_) if root_is_link => {
                return Err(unavailable(
                    self.link_reason(),
                    Some(ScanGapKind::SafetyProtected),
                ));
            }
            Ok(_) => fs::read_dir(self.root),
            Err(error) => Err(error),
        };
        match opened {
            Ok(entries) => {
                self.context.counters.directory_read();
                Ok(entries)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(None),
            Err(error) => Err(unavailable(
                self.could_not_inspect(self.root, &error),
                self.io_issue(self.root, &error),
            )),
        }
    }

    fn classify_children(
        &self,
        entries: fs::ReadDir,
        timings: &mut SignatureTimings,
    ) -> Enumeration {
        let environment = self.context.environment;
        // Temp roots are deliberately a prefix-only catalog, even for read-only
        // accounting. Unrelated user/session files are outside this inventory.
        let is_temp_root = [
            "${TEMP}",
            "$TMPDIR",
            "${SHARED_TEMP}",
            "/tmp",
            "/private/tmp",
        ]
        .iter()
        .filter_map(|pattern| SignatureLoader::expand_path(pattern, environment))
        .any(|temp| temp == self.root);

        let mut listed = Enumeration::default();
        for entry in entries {
            if self.context.cancellation.is_cancelled() {
                break;
            }
            if listed.slots.len() >= CHILD_LIMIT {
                listed.failure = Some(format!(
                    "{} holds more than {CHILD_LIMIT} matching items; the rest were not read",
                    self.root.display()
                ));
                break;
            }
            let started = Instant::now();
            match entry {
                Ok(entry) => self.classify_child(&entry, !is_temp_root, &mut listed),
                Err(error) if listed.failure.is_none() => {
                    listed.issue = self.io_issue(self.root, &error);
                    listed.failure = Some(format!(
                        "Could not read an entry in {}: {}",
                        self.root.display(),
                        error
                    ));
                }
                Err(_) => {}
            }
            timings.child_classification += started.elapsed();
        }
        listed
    }

    fn classify_child(
        &self,
        entry: &fs::DirEntry,
        observe_outside: bool,
        listed: &mut Enumeration,
    ) {
        let signature = self.signature;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_included_namespace(&name, &signature.include_prefixes) {
            if observe_outside {
                self.observe_outside(
                    listed,
                    &path,
                    "Outside this signature's included namespaces; no cleanup operation is authorized",
                );
            }
            return;
        }

        // Use one no-follow metadata observation for classification. The
        // Windows reparse-tag query remains fresh and fail-closed.
        let refused = |name: String, reason: String, issue: Option<ScanGapKind>| {
            self.unavailable_aged(self.item_id(Some(&name)), name, &path, reason, issue)
        };
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) => {
                listed.ready(refused(
                    name,
                    self.could_not_inspect(&path, &error),
                    self.io_issue(&path, &error),
                ));
                return;
            }
        };
        if SymlinkGuard::is_symlink_from_metadata(&path, &metadata).unwrap_or(true) {
            let reason = format!(
                "Candidate {} is a link, junction, or mount point; cleanup is blocked",
                path.display()
            );
            listed.ready(refused(name, reason, Some(ScanGapKind::SafetyProtected)));
            return;
        }

        if is_excluded_namespace(&name, &signature.exclude_prefixes)
            || is_excluded(&path, &signature.exclusions, self.context.environment)
        {
            self.observe_outside(
                listed,
                &path,
                "Excluded from generic cleanup; use its dedicated owner when available",
            );
            return;
        }

        let facts = CandidateFacts::read(&path, &metadata);
        listed
            .slots
            .push(AgedSlot::Measure(AgedChild { path, name, facts }));
    }

    /// Reports a namespace this signature may not clean, up to the limit.
    fn observe_outside(&self, listed: &mut Enumeration, path: &Path, reason: &str) {
        listed.observed_outside += 1;
        if listed.observed_outside > COVERAGE_LIMIT {
            listed.failure = Some(format!(
                "Excluded namespace observation reached its {COVERAGE_LIMIT}-root limit"
            ));
            return;
        }
        listed.ready(crate::scanner::coverage::observe(
            self.signature,
            path,
            reason,
            self.context,
        ));
    }

    /// Measures every classified child in one fail-closed pass each, side by
    /// side on the shared pool (#493). Results keep enumeration order, so the
    /// items are the ones a serial walk builds.
    fn measure_children(
        &self,
        slots: Vec<AgedSlot>,
        policy: &TreeObservationPolicy,
        rule: &AgeRule,
        timings: &mut SignatureTimings,
    ) -> Vec<ScanItem> {
        let children: Vec<&Path> = slots
            .iter()
            .filter_map(|slot| match slot {
                AgedSlot::Measure(child) => Some(child.path.as_path()),
                AgedSlot::Ready(_) => None,
            })
            .collect();
        let (measured, cost) = aged_measurement::measure_children(
            self.context,
            self.pool,
            policy,
            rule.stale_policy,
            &children,
        );
        timings.tree_measurement += cost.tree_measurement;
        timings.metadata_and_links += cost.metadata_and_links;
        timings.age_evaluation += cost.age_evaluation;
        timings.size_accounting += cost.size_accounting;
        timings.traversal += cost.traversal;

        let mut items = Vec::new();
        let mut measured = measured.into_iter();
        for slot in slots {
            let child = match slot {
                AgedSlot::Ready(item) => {
                    items.push(*item);
                    continue;
                }
                AgedSlot::Measure(child) => child,
            };
            // A child the cancelled scan never reached ends the walk here, as
            // the serial walk stopped before it; a child measured while the
            // scan was stopped is the last one it reports.
            let Some(aged_measurement::MeasuredChild { stats, stopped }) =
                measured.next().flatten()
            else {
                break;
            };
            items.extend(self.aged_child(child, stats, rule));
            if stopped {
                break;
            }
        }
        items
    }

    /// The item one measured child is reported as, or nothing for a complete
    /// observation of an empty, satisfied child.
    fn aged_child(&self, child: AgedChild, stats: TreeStats, rule: &AgeRule) -> Option<ScanItem> {
        let AgedChild { path, name, facts } = child;
        let id = self.item_id(Some(&name));
        if !stats.complete {
            return Some(self.incomplete_aged(id, name, &path, stats));
        }

        let size = stats.size();
        let last_modified = stats.newest_modified_seconds();
        let age = AgeObservation::evaluate(rule.min_age_days, last_modified, rule.now);
        // An empty fresh observation carries nothing a user could act on.
        if size.observed_bytes() == 0 && age.satisfied {
            return None;
        }
        let stale = rule.stale_policy.map(|_| {
            StaleEntryObservation::new(rule.min_age_days, stats.stale_bytes, stats.stale_file_count)
        });
        let description = match &stale {
            Some(stale) => self.stale_description(stale, rule.min_age_days),
            None => self.aged_description(&age),
        };
        let ownership = if self.signature.ownership().is_known() {
            self.signature.ownership()
        } else {
            // A namespace enumerated under a broad root has no catalog owner:
            // its own name is the only statement about who it belongs to, and
            // it is reported as an inference.
            CleanupOwnership::inferred(name.clone())
        };
        let display_name = match self.key {
            Some(key) => format!("{name} ({key})"),
            None => name,
        };
        let row = self.row(id, display_name, &path);
        let unit = CleanupUnit::new(
            self.signature.unit_kind(),
            self.root.to_string_lossy().to_string(),
            row.path.clone(),
        );
        Some(ScanItem {
            size,
            file_count: stats.file_count,
            description,
            unit,
            ownership,
            age: stale.is_none().then_some(age),
            stale,
            structured_state: facts.structured_state,
            entry_kind: facts.entry_kind,
            last_modified,
            skipped_entry_count: stats.skipped_entries,
            ..row
        })
    }

    fn stale_description(&self, stale: &StaleEntryObservation, days: u32) -> String {
        let description = &self.signature.description;
        if stale.nothing_is_stale() {
            return format!("{description} (nothing inside has been inactive for {days} days)");
        }
        format!(
            "{description} ({} of it has been inactive for at least {days} days)",
            neati_core::byte_format::format_bytes(stale.stale_bytes)
        )
    }
}
