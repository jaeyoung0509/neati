//! Measuring candidate artifacts and turning measurements into records.

use super::*;

/// Which projects with framework output a program is using.
///
/// Read once for all of them, before anything is measured: neati's own reads
/// and Git children inside a project would otherwise answer as its use, which
/// used to force these candidates into single file (#540, #602). It decides
/// only what a scan offers; planning and removal ask again for the one project.
pub(super) struct ProjectUse {
    idle: HashSet<PathBuf>,
}

impl ProjectUse {
    pub(super) fn observe(
        environment: &PlatformEnvironment,
        candidates: &[Candidate],
        cancel: &AtomicBool,
    ) -> Self {
        let projects: Vec<PathBuf> = candidates
            .iter()
            .filter(|candidate| framework_generated_kind(candidate.kind).is_some())
            .map(|candidate| candidate.project_root.clone())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let uses = neati_platform::temporary_storage::observe_temporary_use_batch(
            environment,
            &projects,
            cancel,
        );
        Self {
            idle: projects
                .into_iter()
                .zip(uses)
                .filter(|(_, found)| {
                    found.state == neati_core::domain::storage::TemporaryUsageState::NoUseDetected
                })
                .map(|(project, _)| project)
                .collect(),
        }
    }

    /// Unknown use and a project that was not asked about are never idle.
    pub(super) fn is_idle(&self, project: &Path) -> bool {
        self.idle.contains(project)
    }
}

pub(super) fn measure_candidate(
    environment: &PlatformEnvironment,
    candidate: Candidate,
    project_use: &ProjectUse,
    tx: &mpsc::Sender<MeasurementMessage>,
    cancel: &AtomicBool,
) {
    let _ = tx.send(MeasurementMessage::Started {
        artifact_id: candidate.id.clone(),
        project_name: candidate.project_name.clone(),
        kind: candidate.kind,
    });
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let mut stats = measure_tree(
        &candidate.path,
        candidate.workspace.identity.device(),
        cancel,
    );
    let ownership = neati_platform::artifact_ownership::probe_artifact_ownership(
        environment,
        &candidate.project_root,
        &candidate.path,
        cancel,
    );
    let mut candidate = candidate;
    if let Some(format) = framework_generated_kind(candidate.kind) {
        if let Ok(metadata) =
            neati_platform::framework_metadata::observe(&candidate.project_root, format)
        {
            candidate.evidence.extend(metadata.evidence);
        }
        let contract = verify_framework_generated_contract(
            environment,
            &candidate.project_root,
            &candidate.path,
            candidate.kind,
            cancel,
        );
        if let Err(reason) = contract {
            if artifact_is_framework_parent(candidate.kind) {
                stats.framework_advisory = Some(reason.clone());
            } else {
                stats.safety_blocked = true;
            }
            candidate.evidence.push(reason);
        } else if !project_use.is_idle(&candidate.project_root) {
            stats.safety_blocked = true;
            candidate
                .evidence
                .push("A program is using this project, or neati could not tell.".into());
        } else {
            stats.framework_verified = true;
            candidate
                .evidence
                .push("No program is using this project.".into());
        }
    }
    let _ = tx.send(MeasurementMessage::Finished {
        candidate: Box::new(candidate),
        stats,
        ownership,
    });
}

/// How much one artifact's measurement may read before it reports a partial
/// size instead of holding a scan worker.
pub(super) struct MeasureBudget {
    pub(super) entries_left: u64,
    pub(super) deadline: std::time::Instant,
}

impl MeasureBudget {
    fn new() -> Self {
        Self {
            entries_left: MAX_DISCOVERY_ENTRIES,
            deadline: std::time::Instant::now() + MEASUREMENT_TIME,
        }
    }

    /// Accounts for one more entry; `false` once either limit is reached.
    fn take(&mut self) -> bool {
        self.entries_left = self.entries_left.saturating_sub(1);
        !self.exhausted()
    }

    fn exhausted(&self) -> bool {
        self.entries_left == 0 || std::time::Instant::now() >= self.deadline
    }
}

/// Measures the artifact at `path` without following a link or leaving
/// `root_device`.
pub(super) fn measure_tree(path: &Path, root_device: u64, cancel: &AtomicBool) -> TreeStats {
    measure_entry(path, root_device, cancel, 0, &mut MeasureBudget::new())
}

pub(super) fn measure_entry(
    path: &Path,
    root_device: u64,
    cancel: &AtomicBool,
    depth: usize,
    budget: &mut MeasureBudget,
) -> TreeStats {
    let mut stats = TreeStats::new();
    if cancel.load(Ordering::Relaxed) {
        stats.complete = false;
        stats.cancelled = true;
        return stats;
    }
    if !budget.take() || depth > MAX_MEASUREMENT_DEPTH {
        stats.complete = false;
        return stats;
    }
    let Ok(metadata) = fs::symlink_metadata(path) else {
        stats.complete = false;
        return stats;
    };
    if crosses_device(&metadata, root_device) {
        stats.complete = false;
        stats.safety_blocked = true;
        return stats;
    }
    // Classify the no-follow observation just read rather than reading the
    // entry a second time (#540); a classification error fails closed.
    match SymlinkGuard::is_symlink_from_metadata(path, &metadata) {
        // A nested link is an entry of its own: removal takes the link and
        // never what it points to, so its own size is all there is to measure
        // (#596). `node_modules/.bin` and Python environments always have some.
        Ok(true) if depth > 0 => {
            stats.count_entry(&metadata);
            return stats;
        }
        Ok(false) => {}
        // An artifact root that is a link, or an entry that cannot be
        // classified, is never cleaned.
        Ok(true) | Err(_) => {
            stats.count_entry(&metadata);
            stats.complete = false;
            stats.safety_blocked = depth == 0;
            return stats;
        }
    }
    if metadata.is_file() {
        stats.count_entry(&metadata);
        return stats;
    }
    merge_mtime(&mut stats.newest_mtime, metadata.modified().ok());
    if !metadata.is_dir() {
        return stats;
    }
    let Ok(entries) = fs::read_dir(path) else {
        stats.complete = false;
        return stats;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            stats.complete = false;
            continue;
        };
        stats.absorb(measure_entry(
            &entry.path(),
            root_device,
            cancel,
            depth + 1,
            budget,
        ));
        if stats.cancelled {
            break;
        }
        if budget.exhausted() {
            stats.complete = false;
            break;
        }
    }
    stats
}

#[cfg(unix)]
fn crosses_device(metadata: &fs::Metadata, root_device: u64) -> bool {
    metadata.dev() != root_device
}

#[cfg(not(unix))]
fn crosses_device(_metadata: &fs::Metadata, _root_device: u64) -> bool {
    false
}

pub(super) fn record_from_measurement(
    candidate: Candidate,
    stats: TreeStats,
    ownership: ArtifactOwnershipEvidence,
) -> Option<DeveloperArtifactRecord> {
    if stats.complete
        && !stats.safety_blocked
        && !stats.cancelled
        && ownership.allows_cleanup()
        && stats.logical_bytes == 0
        && stats.allocated_bytes == 0
    {
        return None;
    }
    let identity = identity_from_path(&candidate.path)?;
    let project_identity = identity_from_path(&candidate.project_root)?;
    let marker_identities = candidate
        .marker_paths
        .iter()
        .filter_map(|path| identity_from_path(path).map(|identity| (path.clone(), identity)))
        .collect::<Vec<_>>();
    let status = if stats.cancelled {
        DeveloperArtifactStatus::ScanCancelled
    } else if stats.safety_blocked
        || marker_identities.len() != candidate.marker_paths.len()
        || !ownership.allows_cleanup()
    {
        DeveloperArtifactStatus::SafetyBlocked
    } else if artifact_is_framework_parent(candidate.kind) && !stats.framework_verified {
        DeveloperArtifactStatus::ObservationOnly
    } else if stats.complete {
        DeveloperArtifactStatus::Complete
    } else {
        DeveloperArtifactStatus::MeasurementIncomplete
    };
    let incomplete_reason = match status {
        DeveloperArtifactStatus::Complete => None,
        DeveloperArtifactStatus::MeasurementIncomplete => Some(
            "Some entries could not be measured; displayed size and file counts may be partial."
                .to_string(),
        ),
        DeveloperArtifactStatus::SafetyBlocked => Some(if let Some(reason) = ownership.refusal_message() {
            reason.to_string()
        } else if stats.safety_blocked && framework_generated_kind(candidate.kind).is_some() {
            candidate.evidence.last().cloned().unwrap_or_else(|| "Generated framework evidence could not be verified.".into())
        } else if stats.safety_blocked {
            "A symbolic link or filesystem boundary could not be verified; cleanup is blocked."
                .to_string()
        } else {
            "Project markers could not be verified; cleanup is blocked.".to_string()
        }),
        DeveloperArtifactStatus::ScanCancelled => Some(
            "The scan was cancelled before this artifact could be fully verified. Scan again before cleanup."
                .to_string(),
        ),
        DeveloperArtifactStatus::ObservationOnly => Some(stats.framework_advisory.unwrap_or_else(|| "Framework output is observed only; its complete generated-only ownership could not be verified.".into())),
    };
    let artifact = DeveloperArtifact {
        id: candidate.id,
        workspace_id: candidate.workspace.workspace.id.clone(),
        project_name: candidate.project_name,
        ecosystem: candidate.ecosystem,
        kind: candidate.kind,
        path: candidate.path.to_string_lossy().into_owned(),
        logical_bytes: stats.logical_bytes,
        allocated_bytes: stats.allocated_bytes,
        file_count: stats.file_count,
        newest_mtime: stats
            .newest_mtime
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs()),
        rebuild_hint: candidate.rebuild_hint,
        evidence: candidate.evidence,
        ownership,
        status,
        incomplete_reason,
        selected_by_default: false,
        reviewable: false,
        project_last_activity: None,
        clean_inclusion: crate::models::CleanInclusion::NotOffered,
    };
    Some(DeveloperArtifactRecord {
        artifact,
        path: candidate.path,
        identity,
        workspace_path: candidate.workspace.path,
        workspace_identity: candidate.workspace.identity,
        project_root: candidate.project_root,
        project_identity,
        artifact_relative: candidate.artifact_relative,
        marker_identities,
        stale_units: Vec::new(),
    })
}

pub(super) fn merge_mtime(current: &mut Option<SystemTime>, candidate: Option<SystemTime>) {
    if let Some(candidate) = candidate {
        *current = Some(match *current {
            Some(existing) => existing.max(candidate),
            None => candidate,
        });
    }
}

pub(super) fn allocated_bytes(metadata: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        metadata.blocks().saturating_mul(512)
    }
    #[cfg(not(unix))]
    {
        metadata.len()
    }
}
