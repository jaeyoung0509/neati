//! One root of a signature, read as the unit it is or the units it holds.
//!
//! Every row starts from [`RootScan::row`]: nothing measured, blocked, not
//! selected. The scan derives each row's disposition and selection once, after
//! the last fact about it is known, so nothing here decides either.

use super::*;
use crate::models::CleanupDisposition;

/// The root being read and everything its rows are read with.
pub(super) struct RootScan<'a> {
    pub(super) context: &'a WalkContext<'a>,
    pub(super) pool: Option<&'a ThreadPool>,
    pub(super) signature: &'a Signature,
    pub(super) gate: EligibilityGate,
    pub(super) root: &'a Path,
    /// Which of the signature's patterns names this root.
    pub(super) index: usize,
    /// What a selector pattern matched here; `None` for a literal root.
    pub(super) key: Option<&'a str>,
}

/// What reading a fixed root established.
struct FixedRoot {
    exists: bool,
    measurement: PathMeasurement,
    facts: Option<CandidateFacts>,
}

impl RootScan<'_> {
    /// The item identity of this root, or of one enumerated child of it.
    ///
    /// The pattern index is what tells two roots of one signature apart, and
    /// the key is what tells two matches of one pattern apart.
    pub(super) fn item_id(&self, child: Option<&str>) -> String {
        let mut id = self.signature.id.clone();
        if self.signature.paths.len() > 1 || self.key.is_some() {
            id.push_str(&format!(".{}", self.index));
        }
        if let Some(key) = self.key {
            id.push('.');
            id.push_str(key);
        }
        if let Some(child) = child {
            // Names hold dots, never a slash: `a` with `b.c` and `a.b` with
            // `c` must not become one item.
            id.push(if self.key.is_some() { '/' } else { '.' });
            id.push_str(child);
        }
        id
    }

    /// The identity of a root that is itself the unit. It carries the pattern
    /// index only when the signature has several patterns; saved selections
    /// and history refer to it in this form.
    fn fixed_unit_id(&self) -> String {
        match self.key {
            Some(key) if self.signature.paths.len() == 1 => format!("{}.{key}", self.signature.id),
            _ => self.item_id(None),
        }
    }

    /// The display name for this root. A selected root is one of several: the
    /// row names which one, so two matches of the same pattern never look like
    /// one another.
    pub(super) fn display_name(&self) -> String {
        let name = &self.signature.name;
        match self.key {
            Some(key) => format!("{name} ({key})"),
            None if self.signature.paths.len() > 1 => format!(
                "{name} ({})",
                self.root
                    .file_name()
                    .and_then(|leaf| leaf.to_str())
                    .unwrap_or_default()
            ),
            None => name.clone(),
        }
    }

    /// The row a unit at `path` starts from, before anything was measured.
    pub(super) fn row(&self, id: String, name: String, path: &Path) -> ScanItem {
        let signature = self.signature;
        let path = path.to_string_lossy().to_string();
        ScanItem {
            id,
            signature_id: signature.id.clone(),
            name,
            category: signature.category,
            risk: signature.risk,
            path: path.clone(),
            size: FileSize::default(),
            file_count: 0,
            description: signature.description.clone(),
            cache_metadata: signature.cache_metadata(),
            disposition: CleanupDisposition::default(),
            unit: CleanupUnit::new(signature.unit_kind(), path.clone(), path),
            ownership: signature.ownership(),
            app: None,
            age: None,
            stale: None,
            structured_state: None,
            provider_restriction: None,
            retained: None,
            entry_kind: EntryKind::Directory,
            gate: self.gate,
            owner_running: false,
            lifecycle_provider_action: false,
            requires_confirmation: false,
            overlaps: Vec::new(),
            is_selected: false,
            last_modified: None,
            exists: true,
            quality: ObservationQuality::Fresh,
            inspection_issue: None,
            incomplete_reason: None,
            skipped_entry_count: 0,
        }
    }

    /// A row for a location whose contents could not be established.
    pub(super) fn unavailable(
        &self,
        id: String,
        name: String,
        path: &Path,
        reason: String,
        issue: Option<ScanGapKind>,
    ) -> ScanItem {
        let mut row = self.row(id, name, path);
        // An uninspectable candidate's size is informational: it can never be
        // cleaned, so it must not render as a reclaimable lower bound.
        row.cache_metadata.size_semantics = CacheSizeSemantics::Informational;
        row.quality = ObservationQuality::Unavailable;
        row.incomplete_reason = Some(reason);
        row.inspection_issue = issue;
        row.skipped_entry_count = 1;
        row
    }

    /// [`Self::unavailable`] for a unit an age policy decides.
    pub(super) fn unavailable_aged(
        &self,
        id: String,
        name: String,
        path: &Path,
        reason: String,
        issue: Option<ScanGapKind>,
    ) -> ScanItem {
        ScanItem {
            description: format!(
                "{} Age eligibility could not be verified, so cleanup is blocked.",
                self.signature.description
            ),
            ..self.unavailable(id, name, path, reason, issue)
        }
    }

    /// The row of a unit whose tree was read only in part. An incomplete tree
    /// cannot prove its newest timestamp, so what was measured stays visible
    /// and cleanup stays blocked.
    pub(super) fn incomplete_aged(
        &self,
        id: String,
        name: String,
        path: &Path,
        stats: TreeStats,
    ) -> ScanItem {
        let size = stats.size();
        let last_modified = stats.newest_modified_seconds();
        let reason = stats
            .incomplete_reason
            .unwrap_or_else(|| format!("Could not completely inspect {}", path.display()));
        ScanItem {
            size,
            file_count: stats.file_count,
            last_modified,
            skipped_entry_count: stats.skipped_entries,
            ..self.unavailable_aged(id, name, path, reason, stats.inspection_issue)
        }
    }

    /// The row for a branch a selector pattern could not list. `position`
    /// tells several failures of one pattern apart.
    pub(super) fn unreadable_branch(
        &self,
        failure: &neati_platform::selector::SelectionFailure,
        position: Option<usize>,
    ) -> ScanItem {
        let signature = self.signature;
        let id = match position {
            Some(position) => format!("{}.{}.unavailable.{position}", signature.id, self.index),
            None => format!("{}.unavailable", self.item_id(None)),
        };
        let leaf = self.root.file_name().and_then(|leaf| leaf.to_str());
        let name = match leaf {
            Some(leaf) if !leaf.is_empty() && leaf != signature.name => {
                format!("{} ({leaf})", signature.name)
            }
            _ => signature.name.clone(),
        };
        let reason = format!(
            "Could not inspect {}: {}",
            self.root.display(),
            failure.error
        );
        let issue = failure
            .error_kind
            .and_then(|kind| self.io_issue(self.root, &std::io::Error::from(kind)));
        if signature.min_age_days.is_some() {
            self.unavailable_aged(id, name, self.root, reason, issue)
        } else {
            self.unavailable(id, name, self.root, reason, issue)
        }
    }

    pub(super) fn io_issue(&self, path: &Path, error: &std::io::Error) -> Option<ScanGapKind> {
        Some(inspection_issue_for_io(
            self.context.environment,
            path,
            error,
        ))
    }

    pub(super) fn could_not_inspect(&self, path: &Path, error: &std::io::Error) -> String {
        format!(
            "Could not inspect {}: {}",
            path.display(),
            describe_inspection_error(self.context.environment, path, error)
        )
    }

    pub(super) fn link_reason(&self) -> String {
        format!(
            "Configured path {} is a link, junction, or mount point; cleanup is blocked",
            self.root.display()
        )
    }

    /// The signature's description with what the unit's age means for it.
    pub(super) fn aged_description(&self, age: &AgeObservation) -> String {
        let description = &self.signature.description;
        let days = age.min_age_days;
        if age.satisfied {
            format!("{description} (unchanged for at least {days} days)")
        } else {
            format!("{description} (used within the last {days} days; kept until it is stale)")
        }
    }

    /// Scans the root when the root itself is the cleanup unit.
    ///
    /// The root's whole tree is the unit, so its identity, its entry kind, and
    /// its structured-state classification describe exactly what a plan would
    /// delete.
    pub(super) fn fixed_unit(&self) -> ScanItem {
        let FixedRoot {
            exists,
            measurement,
            facts,
        } = self.read_fixed_root();
        let mut row = ScanItem {
            size: measurement.size,
            file_count: measurement.file_count,
            exists,
            inspection_issue: measurement.inspection_issue,
            skipped_entry_count: measurement.skipped_entries,
            ..self.row(self.fixed_unit_id(), self.display_name(), self.root)
        };
        if let Some(facts) = facts {
            row.entry_kind = facts.entry_kind;
            row.structured_state = facts.structured_state;
            row.last_modified = fs::metadata(self.root)
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(neati_platform::unix_seconds);
        }
        if exists && !measurement.complete {
            let (quality, semantics, reason) = if row.size.observed_bytes() == 0 {
                (
                    ObservationQuality::Unavailable,
                    CacheSizeSemantics::Informational,
                    "Inaccessible path; read failed",
                )
            } else {
                (
                    ObservationQuality::Partial,
                    CacheSizeSemantics::ConservativeLowerBound,
                    "Incomplete scan; some entries could not be read",
                )
            };
            row.quality = quality;
            row.cache_metadata.size_semantics = semantics;
            row.incomplete_reason = measurement
                .incomplete_reason
                .or_else(|| Some(reason.into()));
        }
        row
    }

    /// A symlink, junction, or mount point is a boundary, not a target: the
    /// guard classifies the reparse tag, so a cloud placeholder stays an
    /// ordinary entry while an indirection is refused. `Path::exists()`
    /// collapses every metadata error into `false`, so permission and I/O
    /// failures stay observable instead of reading as an absent path.
    fn read_fixed_root(&self) -> FixedRoot {
        let environment = self.context.environment;
        let unreadable = |reason: String, issue: ScanGapKind| FixedRoot {
            exists: true,
            measurement: PathMeasurement::unavailable(reason).with_inspection_issue(issue),
            facts: None,
        };
        // Fixed advisory roots can be outside a standard cache directory (for
        // example an injected XDG root). Refuse indirection in their ancestors
        // before measuring anything there. A missing namespace is still
        // absent, while access and inspection failures remain explicit gaps.
        let ancestor_error = (self.signature.strategy == CleanStrategy::Manual)
            .then(|| SymlinkGuard::validate_anchored_path(self.root, environment).err())
            .flatten()
            .and_then(qualify_manual_ancestor_error);
        if let Some(error) = ancestor_error {
            let issue = match &error {
                NeatiError::SymlinkEscape(_) => ScanGapKind::SafetyProtected,
                NeatiError::PermissionDenied(_) => inspection_issue_for_io(
                    environment,
                    self.root,
                    &std::io::Error::from(std::io::ErrorKind::PermissionDenied),
                ),
                _ => ScanGapKind::Unknown,
            };
            return unreadable(
                format!(
                    "Could not inspect configured path {}: {}",
                    self.root.display(),
                    error
                ),
                issue,
            );
        }

        let is_link = SymlinkGuard::is_symlink(self.root);
        match fs::symlink_metadata(self.root) {
            Ok(_) if is_link => unreadable(self.link_reason(), ScanGapKind::SafetyProtected),
            Ok(metadata) => FixedRoot {
                exists: true,
                facts: Some(CandidateFacts::read(self.root, &metadata)),
                measurement: self.measure_fixed_root(),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => FixedRoot {
                exists: false,
                measurement: PathMeasurement::complete(FileSize::default(), 0),
                facts: None,
            },
            Err(error) => unreadable(
                format!(
                    "Could not inspect configured path {}: {}",
                    self.root.display(),
                    describe_inspection_error(environment, self.root, &error)
                ),
                inspection_issue_for_io(environment, self.root, &error),
            ),
        }
    }

    fn measure_fixed_root(&self) -> PathMeasurement {
        let context = self.context;
        let exclusions = &self.signature.exclusions;
        let measure = || SizeCalculator::measure_path_in(self.root, exclusions, self.pool, context);
        // Another rule may have named this root with the same measurement
        // parameters already in this scan (#493).
        match context.measurements {
            Some(memo) => memo.measure_path(
                self.root,
                exclusions,
                context.permit_application_bundles,
                context.limits,
                context.cancellation,
                measure,
            ),
            None => measure(),
        }
    }

    /// Scans the root as a unit whose whole tree carries the age policy.
    ///
    /// A named cache subtree is deleted whole or not at all, so its freshness
    /// is the freshness of everything inside it. This is the shape the generic
    /// aged-child rule cannot cover: the root is the unit, not its children.
    pub(super) fn aged_unit(&self, min_age_days: u32) -> ScanItem {
        let (id, name) = (self.item_id(None), self.display_name());
        let is_link = SymlinkGuard::is_symlink(self.root);
        let stats = match fs::symlink_metadata(self.root) {
            Ok(_) if is_link => {
                return self.unavailable_aged(
                    id,
                    name,
                    self.root,
                    self.link_reason(),
                    Some(ScanGapKind::SafetyProtected),
                );
            }
            Ok(_) => DirectoryScanner::measure_tree_stats(
                self.context,
                self.root,
                &self.signature.exclusions,
                None,
            ),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let reason = format!("Configured path {} does not exist", self.root.display());
                return ScanItem {
                    skipped_entry_count: 0,
                    ..self.unavailable_aged(id, name, self.root, reason, None)
                };
            }
            Err(error) => {
                return self.unavailable_aged(
                    id,
                    name,
                    self.root,
                    self.could_not_inspect(self.root, &error),
                    self.io_issue(self.root, &error),
                );
            }
        };
        if !stats.complete {
            return self.incomplete_aged(id, name, self.root, stats);
        }

        let last_modified = stats.newest_modified_seconds();
        let now = neati_platform::unix_timestamp();
        let age = AgeObservation::evaluate(min_age_days, last_modified, now);
        let facts = fs::symlink_metadata(self.root)
            .ok()
            .map(|metadata| CandidateFacts::read(self.root, &metadata));
        let row = self.row(id, name, self.root);
        ScanItem {
            size: stats.size(),
            file_count: stats.file_count,
            description: self.aged_description(&age),
            age: Some(age),
            entry_kind: facts
                .as_ref()
                .map_or(row.entry_kind, |facts| facts.entry_kind),
            structured_state: facts.and_then(|facts| facts.structured_state),
            last_modified,
            skipped_entry_count: stats.skipped_entries,
            ..row
        }
    }
}
