//! Builds the inventory a person reviews. It observes and never removes.
use super::*;
use neati_platform::temporary_storage::{TemporaryCandidate, TemporaryCandidateKind};
use rayon::prelude::*;
use std::path::Path;

/// Below this a unit is counted, not listed. A development Mac had 3,173
/// temporary entries, of which 14 were larger (#599).
const LISTED_BYTES: u64 = 1_000_000;

/// A session that wrote anything within this time may still be open, even when
/// no program holds its scratch files at the moment.
const SESSION_IDLE_SECONDS: u64 = 24 * 60 * 60;

struct Measured {
    candidate: TemporaryCandidate,
    snapshot: TemporaryUnitSnapshot,
}

pub(super) fn scan_inventory(
    environment: &PlatformEnvironment,
    scan_id: &str,
    cancel: &AtomicBool,
    use_port: &dyn TemporaryUsePort,
    sink: &dyn TemporaryStorageSink,
) -> (TemporaryStorageInventory, Inventory) {
    let now = unix_timestamp();
    let started = Instant::now();
    let available = environment.platform() == PlatformKind::Macos;
    let mut result = empty_inventory(environment, scan_id, now, available);
    let mut units = HashMap::new();
    if available {
        let candidates = native::enumerate_temporary_units(environment);
        result.notes.extend(candidates.notes);
        result.partial |= candidates.partial;
        result.small_items = candidates.without_bytes;
        let measured = measure(environment, candidates.units, started, cancel);
        let listed = keep_listed(measured, &mut result);
        let paths: Vec<PathBuf> = listed
            .iter()
            .map(|unit| unit.candidate.path.clone())
            .collect();
        let usages = use_port.observe_many(environment, &paths, cancel);
        for (unit, usage) in listed.into_iter().zip(usages) {
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            let whole = whole_folder(&unit, usage.clone(), now);
            let mut options = vec![whole.option.clone()];
            // Exact project-backed subtrees only. The parent unit is still the
            // sole contribution to observed totals, regardless of option count.
            if unit.snapshot.blocked_reason.is_none()
                && unit.candidate.kind == TemporaryCandidateKind::Direct
            {
                for generated in generated_subtrees(environment, &unit, &usage, started, cancel) {
                    options.push(generated.option.clone());
                    units.insert(generated.option.id.clone(), generated);
                }
            }
            units.insert(whole.option.id.clone(), whole);
            let item = describe(environment, unit, usage, options);
            result.physical_overlap |= item.physical_overlap;
            result.observed_allocated_bytes = result
                .observed_allocated_bytes
                .saturating_add(item.allocated_bytes.unwrap_or(0));
            result.unknown_estimates += usize::from(item.allocated_bytes.is_none() || item.partial);
            result.partial |= item.partial;
            sink.emit(TemporaryStorageEvent::ItemFound { item: item.clone() });
            result.items.push(item);
        }
        if cancel.load(Ordering::SeqCst) {
            result.cancelled = true;
            result.partial = true;
        }
    }
    if result.physical_overlap {
        result.notes.push("Some files share their storage with files elsewhere, so deleting them may free less than the size shown.".into());
    }
    let inventory = Inventory {
        scan_id: scan_id.into(),
        created_at: now,
        inserted_at: Instant::now(),
        cancelled: result.cancelled,
        units,
    };
    (result, inventory)
}

fn empty_inventory(
    environment: &PlatformEnvironment,
    scan_id: &str,
    now: u64,
    available: bool,
) -> TemporaryStorageInventory {
    TemporaryStorageInventory {
        scan_id: scan_id.into(),
        roots: environment
            .temporary_roots()
            .iter()
            .map(|path| path.to_string_lossy().into())
            .collect(),
        items: vec![],
        observed_at: now,
        expires_at: now.saturating_add(INVENTORY_TTL),
        observed_allocated_bytes: 0,
        unknown_estimates: 0,
        small_items: 0,
        small_bytes: 0,
        partial: false,
        physical_overlap: false,
        cancelled: false,
        available,
        unavailable_reason: (!available)
            .then(|| "Temporary folders can be reviewed on macOS only.".into()),
        notes: vec![],
    }
}

fn measure(
    environment: &PlatformEnvironment,
    candidates: Vec<TemporaryCandidate>,
    started: Instant,
    cancel: &AtomicBool,
) -> Vec<Measured> {
    let snapshot = |candidate: TemporaryCandidate| {
        let out_of_time = AtomicBool::new(started.elapsed() >= SCAN_BUDGET);
        let stop = if out_of_time.load(Ordering::SeqCst) {
            &out_of_time
        } else {
            cancel
        };
        Measured {
            snapshot: native::snapshot_temporary_unit(
                environment,
                &candidate.root,
                &candidate.path,
                stop,
            ),
            candidate,
        }
    };
    match crate::execution_budget::shared_scan_pool() {
        Some(pool) => pool.install(|| candidates.into_par_iter().map(snapshot).collect()),
        None => candidates.into_iter().map(snapshot).collect(),
    }
}

/// Counts what is too small to list and keeps the rest, largest first.
fn keep_listed(measured: Vec<Measured>, result: &mut TemporaryStorageInventory) -> Vec<Measured> {
    let mut listed = Vec::new();
    for unit in measured {
        match unit.snapshot.allocated_bytes {
            Some(bytes) if bytes < LISTED_BYTES && !unit.snapshot.partial => {
                result.small_items += 1;
                result.small_bytes = result.small_bytes.saturating_add(bytes);
            }
            _ => listed.push(unit),
        }
    }
    result.observed_allocated_bytes = result.small_bytes;
    listed.sort_by_key(|unit| std::cmp::Reverse(unit.snapshot.allocated_bytes.unwrap_or(0)));
    if listed.len() > native::MAX_TEMPORARY_UNITS {
        listed.truncate(native::MAX_TEMPORARY_UNITS);
        result.partial = true;
        result
            .notes
            .push("There are more folders than one review lists. These are the largest.".into());
    }
    listed
}

fn whole_folder(unit: &Measured, usage: TemporaryUsageObservation, now: u64) -> ReviewedUnit {
    let snapshot = &unit.snapshot;
    let blocked_reason = match unit.candidate.kind {
        TemporaryCandidateKind::AgentShared => {
            Some("Claude Code shares this between sessions, so neati leaves it.".into())
        }
        _ => snapshot.blocked_reason.clone(),
    }
    .or_else(|| {
        (usage.state == TemporaryUsageState::InUse)
            .then(|| "A program is using this. Close it, then scan again.".into())
    })
    .or_else(|| {
        (unit.candidate.kind == TemporaryCandidateKind::AgentSession
            && !session_is_idle(snapshot.newest_activity, now))
        .then(|| "This session was active in the last day.".into())
    });
    ReviewedUnit {
        snapshot: snapshot.clone(),
        option: TemporaryRemovalOption {
            id: uuid::Uuid::new_v4().to_string(),
            mode: TemporaryRemovalMode::WholeFolder,
            path: unit.candidate.path.to_string_lossy().into(),
            allocated_bytes: snapshot.allocated_bytes,
            partial: snapshot.partial,
            blocked_reason,
        },
        usage,
        generated: None,
    }
}

/// An unknown time is never idle. The plan binds the exact contents, so a
/// session that writes again after the scan revokes it.
fn session_is_idle(newest_activity: Option<u64>, now: u64) -> bool {
    newest_activity.is_some_and(|newest| now.saturating_sub(newest) >= SESSION_IDLE_SECONDS)
}

fn generated_subtrees(
    environment: &PlatformEnvironment,
    unit: &Measured,
    usage: &TemporaryUsageObservation,
    started: Instant,
    cancel: &AtomicBool,
) -> Vec<ReviewedUnit> {
    ["target", "node_modules", ".venv", "build"]
        .iter()
        .take_while(|_| !cancel.load(Ordering::SeqCst) && started.elapsed() < SCAN_BUDGET)
        .filter_map(|name| {
            generated_subtree(environment, &unit.candidate, name, usage.clone(), cancel)
        })
        .collect()
}

fn generated_subtree(
    environment: &PlatformEnvironment,
    parent: &TemporaryCandidate,
    name: &str,
    usage: TemporaryUsageObservation,
    cancel: &AtomicBool,
) -> Option<ReviewedUnit> {
    let project = parent.path.clone();
    let path = project.join(name);
    if !std::fs::symlink_metadata(&path).ok()?.is_dir() {
        return None;
    }
    let (kind, markers) =
        crate::developer_artifacts::temporary_generated_evidence(&project, &path)?;
    let project_identity = crate::large_files::identity_from_path(&project)?;
    let markers = markers
        .into_iter()
        .map(|marker| {
            crate::large_files::identity_from_path(&marker).map(|identity| (marker, identity))
        })
        .collect::<Option<Vec<_>>>()?;
    let snapshot = native::snapshot_temporary_unit(environment, &parent.root, &path, cancel);
    let mut unit = ReviewedUnit {
        option: TemporaryRemovalOption {
            id: uuid::Uuid::new_v4().to_string(),
            mode: TemporaryRemovalMode::GeneratedSubtree,
            path: path.to_string_lossy().into(),
            allocated_bytes: snapshot.allocated_bytes,
            partial: snapshot.partial,
            blocked_reason: None,
        },
        snapshot,
        usage,
        generated: Some(GeneratedContext {
            project,
            project_identity,
            kind,
            markers,
        }),
    };
    unit.option.blocked_reason = validate_unit(environment, &unit, cancel)
        .err()
        .or_else(|| require_usage(&unit, false).err());
    Some(unit)
}

fn describe(
    environment: &PlatformEnvironment,
    unit: Measured,
    usage: TemporaryUsageObservation,
    options: Vec<TemporaryRemovalOption>,
) -> TemporaryStorageItem {
    let Measured {
        candidate,
        snapshot,
    } = unit;
    let from_session = candidate.kind == TemporaryCandidateKind::AgentSession;
    TemporaryStorageItem {
        id: uuid::Uuid::new_v4().to_string(),
        name: if from_session {
            session_name(
                &candidate.path,
                &environment.user_home().unwrap_or_default(),
            )
        } else {
            candidate
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into()
        },
        agent: from_session.then(|| "Claude Code".into()),
        path: candidate.path.to_string_lossy().into(),
        // A sparse file can claim more than a number in the interface can hold.
        logical_bytes: snapshot
            .logical_bytes
            .map(|bytes| bytes.min(crate::ipc_numeric::MAX_SAFE_INTEGER)),
        allocated_bytes: snapshot.allocated_bytes,
        newest_activity: snapshot.newest_activity,
        partial: snapshot.partial,
        physical_overlap: snapshot.physical_overlap,
        contents: snapshot.contents,
        usage,
        options,
        selected_by_default: false,
    }
}

/// The folder a session worked in, read from Claude Code's own folder name.
/// `/` and `.` are both written as `-`, so it is shown as written, only without
/// the home folder in front.
fn session_name(path: &Path, home: &Path) -> String {
    let group = path
        .parent()
        .and_then(Path::file_name)
        .unwrap_or_default()
        .to_string_lossy();
    if group == "s" {
        return "Session scratch files".into();
    }
    let home: String = home
        .to_string_lossy()
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() {
                letter
            } else {
                '-'
            }
        })
        .collect();
    match group.strip_prefix(home.as_str()) {
        Some("") => "Home folder".into(),
        Some(project) => project.trim_start_matches('-').into(),
        None => group.trim_start_matches('-').into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_is_named_after_the_folder_it_worked_in() {
        let home = Path::new("/Users/me.dev");
        let name = |group: &str| {
            session_name(
                &Path::new("/private/tmp/claude-501").join(group).join("id"),
                home,
            )
        };
        assert_eq!(name("-Users-me-dev-code-app"), "code-app");
        assert_eq!(name("-Users-me-dev"), "Home folder");
        assert_eq!(name("-opt-work"), "opt-work");
        assert_eq!(name("s"), "Session scratch files");
    }

    #[test]
    fn a_session_is_idle_only_after_a_day_it_can_prove() {
        assert!(!session_is_idle(None, 10 * SESSION_IDLE_SECONDS));
        assert!(!session_is_idle(Some(100), 100 + SESSION_IDLE_SECONDS - 1));
        assert!(session_is_idle(Some(100), 100 + SESSION_IDLE_SECONDS));
        assert!(!session_is_idle(Some(500), 100));
    }
}
