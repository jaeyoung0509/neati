//! Superseded Cargo build units inside a kept `target` (#537).
//!
//! Current Cargo keeps every compilation unit in its own folder,
//! `target/<profile>/build/<package>/<16-hex>/`, and never removes a unit a
//! later build stopped using. A workspace member whose version changes leaves
//! a new unit beside the old one on every bump, and rustc's incremental folders
//! `target/<profile>/incremental/<crate>-<hash>/` pile up the same way.
//!
//! Each build reads the fingerprint files of every unit it uses, which
//! advances their access time. A unit whose last use trails the newest use in
//! its profile by more than the rule's period is superseded: no build has
//! needed it since. A unit whose last use cannot be read is kept, and a later
//! use of a unit moves it back out of the stale set, so the evidence errs on
//! the side of keeping. Only the layout described here is recognized; any
//! other `target` offers nothing.

use super::measurement::measure_tree;
use crate::large_files::identity_from_path;
use crate::models::ReviewedFileIdentity;
use crate::safety::SymlinkGuard;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

const DAY_SECONDS: u64 = 24 * 60 * 60;
/// Units examined per `target`; a larger tree reports what it saw as partial.
const MAX_UNITS: usize = 50_000;
/// Directory names one profile level down that are never a profile.
const NOT_A_PROFILE: &[&str] = &["doc", "package", "tmp", "bundle", "flycheck0"];

/// One superseded unit, frozen for a one-shot plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleUnit {
    /// Path below the `target` folder, e.g. `debug/build/serde/0123456789abcdef`.
    pub relative: PathBuf,
    pub identity: ReviewedFileIdentity,
    pub logical_bytes: u64,
    pub allocated_bytes: u64,
    pub file_count: u64,
    /// Last use observed at the scan, in epoch seconds.
    pub last_used: u64,
    /// Removal requires the unit's last use to still be before this moment.
    pub used_before: u64,
}

/// The superseded units of one `target`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StaleUnits {
    pub units: Vec<StaleUnit>,
    /// Every unit was examined and every stale unit fully measured.
    pub complete: bool,
}

impl StaleUnits {
    pub fn logical_bytes(&self) -> u64 {
        self.units
            .iter()
            .fold(0u64, |sum, unit| sum.saturating_add(unit.logical_bytes))
    }

    pub fn allocated_bytes(&self) -> u64 {
        self.units
            .iter()
            .fold(0u64, |sum, unit| sum.saturating_add(unit.allocated_bytes))
    }

    pub fn file_count(&self) -> u64 {
        self.units
            .iter()
            .fold(0u64, |sum, unit| sum.saturating_add(unit.file_count))
    }
}

/// What a unit folder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitKind {
    /// `build/<package>/<16-hex>`.
    Build,
    /// `incremental/<crate>-<hash>`.
    Incremental,
}

/// The kind of unit a path below `target` names, from its shape alone:
/// `<profile>[/<profile>]/build/<package>/<16-hex>` or
/// `<profile>[/<profile>]/incremental/<crate>-<hash>`. Anything else, any
/// `..`, and any absolute path are not units.
pub fn unit_kind(relative: &Path) -> Option<UnitKind> {
    let parts: Vec<&str> = relative
        .components()
        .map(|component| match component {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let count = parts.len();
    let (profile_depth, kind) = if count >= 4 && parts[count - 3] == "build" {
        (count - 3, UnitKind::Build)
    } else if count >= 3 && parts[count - 2] == "incremental" {
        (count - 2, UnitKind::Incremental)
    } else {
        return None;
    };
    if !(1..=2).contains(&profile_depth)
        || parts[..profile_depth].iter().any(|part| {
            part.is_empty() || part.starts_with('.') || *part == "build" || *part == "incremental"
        })
    {
        return None;
    }
    let name = parts[count - 1];
    let valid = match kind {
        UnitKind::Build => {
            let package = parts[count - 2];
            !package.is_empty() && !package.starts_with('.') && is_unit_hash(name)
        }
        UnitKind::Incremental => {
            name.contains('-') && !name.starts_with('.') && !name.starts_with('-')
        }
    };
    valid.then_some(kind)
}

fn is_unit_hash(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn epoch(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_secs())
}

/// The newest access or modification time of the regular entries directly in
/// `folder`, never following a link.
fn newest_entry_time(folder: &Path) -> Option<u64> {
    let mut newest: Option<u64> = None;
    for entry in fs::read_dir(folder).ok()?.flatten() {
        let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        for time in [metadata.accessed().ok(), metadata.modified().ok()]
            .into_iter()
            .flatten()
            .filter_map(epoch)
        {
            newest = Some(newest.map_or(time, |current| current.max(time)));
        }
    }
    newest
}

/// When a build last used `unit`. A build unit is read through its
/// `fingerprint` folder; an incremental folder is rewritten when rustc uses it.
/// `None` when nothing could be read, which keeps the unit.
pub fn last_used(unit: &Path, kind: UnitKind) -> Option<u64> {
    if SymlinkGuard::is_symlink(unit) {
        return None;
    }
    let own = fs::symlink_metadata(unit)
        .ok()
        .filter(|metadata| metadata.is_dir())?
        .modified()
        .ok()
        .and_then(epoch);
    let inner = match kind {
        UnitKind::Build => {
            let fingerprint = unit.join("fingerprint");
            if fs::symlink_metadata(&fingerprint).is_ok_and(|metadata| metadata.is_dir()) {
                newest_entry_time(&fingerprint)
            } else {
                newest_entry_time(unit)
            }
        }
        UnitKind::Incremental => newest_entry_time(unit),
    };
    match (own, inner) {
        (Some(own), Some(inner)) => Some(own.max(inner)),
        (own, inner) => own.or(inner),
    }
}

/// Real, unlinked directories directly in `folder`.
fn child_dirs(folder: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut dirs: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).ok()?;
            (metadata.is_dir() && !metadata.file_type().is_symlink())
                .then(|| Some((entry.file_name().to_str()?.to_string(), path)))
                .flatten()
        })
        .collect();
    dirs.sort();
    dirs
}

/// A `build` folder in the per-unit layout: at least one package folder that
/// holds a 16-hex unit folder.
fn is_unit_layout(build: &Path) -> bool {
    child_dirs(build).iter().any(|(_, package)| {
        child_dirs(package)
            .iter()
            .any(|(name, _)| is_unit_hash(name))
    })
}

/// Profile folders below `target` (`debug`, `release`, `<triple>/debug`) whose
/// `build` folder uses the per-unit layout.
fn profiles(target: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for (name, first) in child_dirs(target) {
        if name.starts_with('.') || NOT_A_PROFILE.contains(&name.as_str()) {
            continue;
        }
        if is_unit_layout(&first.join("build")) {
            found.push(first.clone());
            continue;
        }
        for (inner, second) in child_dirs(&first) {
            if !inner.starts_with('.') && is_unit_layout(&second.join("build")) {
                found.push(second);
            }
        }
    }
    found
}

/// Every unit folder in one profile.
fn profile_units(profile: &Path) -> Vec<(PathBuf, UnitKind)> {
    let mut units = Vec::new();
    for (_, package) in child_dirs(&profile.join("build")) {
        for (name, unit) in child_dirs(&package) {
            if is_unit_hash(&name) {
                units.push((unit, UnitKind::Build));
            }
        }
    }
    for (name, unit) in child_dirs(&profile.join("incremental")) {
        if name.contains('-') && !name.starts_with('.') {
            units.push((unit, UnitKind::Incremental));
        }
    }
    units
}

/// Finds the units of `target` that no build has used for `keep_days` days
/// before the newest use in the same profile, and measures each.
pub fn find(target: &Path, keep_days: u16, cancel: &AtomicBool) -> StaleUnits {
    let mut result = StaleUnits {
        units: Vec::new(),
        complete: true,
    };
    let Some(device) = device_of(target) else {
        result.complete = false;
        return result;
    };
    let trail = u64::from(keep_days.max(1)) * DAY_SECONDS;
    let mut examined = 0usize;
    for profile in profiles(target) {
        let mut observed: Vec<(PathBuf, Option<u64>)> = Vec::new();
        for (unit, kind) in profile_units(&profile) {
            examined += 1;
            if examined > MAX_UNITS || cancel.load(std::sync::atomic::Ordering::Relaxed) {
                result.complete = false;
                return result;
            }
            observed.push((unit.clone(), last_used(&unit, kind)));
        }
        let Some(newest) = observed.iter().filter_map(|(_, used)| *used).max() else {
            continue;
        };
        let used_before = newest.saturating_sub(trail);
        for (unit, used) in observed {
            let Some(used) = used.filter(|used| *used < used_before) else {
                continue;
            };
            let Ok(relative) = unit.strip_prefix(target).map(Path::to_path_buf) else {
                continue;
            };
            let Some(identity) = identity_from_path(&unit) else {
                result.complete = false;
                continue;
            };
            let stats = measure_tree(&unit, device, cancel, 0);
            if !stats.complete || stats.safety_blocked {
                result.complete = false;
            }
            if stats.safety_blocked {
                continue;
            }
            result.units.push(StaleUnit {
                relative,
                identity,
                logical_bytes: stats.logical_bytes,
                allocated_bytes: stats.allocated_bytes,
                file_count: stats.file_count,
                last_used: used,
                used_before,
            });
        }
    }
    result
}

#[cfg(unix)]
fn device_of(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    fs::symlink_metadata(path)
        .ok()
        .filter(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink())
        .map(|metadata| metadata.dev())
}

#[cfg(not(unix))]
fn device_of(path: &Path) -> Option<u64> {
    fs::symlink_metadata(path)
        .ok()
        .filter(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink())
        .map(|_| 0)
}

/// Why a frozen unit may not be removed now, re-derived immediately before
/// its removal: its shape, every component below `target` unlinked, the same
/// folder as reviewed, and no build use since the frozen cutoff.
pub fn refusal_now(target: &Path, unit: &StaleUnit) -> Option<&'static str> {
    let Some(kind) = unit_kind(&unit.relative) else {
        return Some("Not a Cargo build unit.");
    };
    let mut current = target.to_path_buf();
    for component in unit.relative.components() {
        current.push(component);
        if SymlinkGuard::is_symlink(&current) {
            return Some("A link was found inside the build folder.");
        }
    }
    let Some(identity) = identity_from_path(&current) else {
        return Some("The unit disappeared after review.");
    };
    if identity.entity() != unit.identity.entity() {
        return Some("The unit was replaced after review.");
    }
    match last_used(&current, kind) {
        Some(used) if used < unit.used_before => None,
        Some(_) => Some("A build used this unit after review."),
        None => Some("When a build last used this unit could not be read."),
    }
}

/// Adds one reviewable `CargoStaleUnits` record beside each Cargo `target`
/// whose ownership was verified and that holds superseded units, and returns
/// the added artifacts. The whole `target` record is unchanged.
pub(super) fn add_records(
    records: &mut std::collections::HashMap<String, super::DeveloperArtifactRecord>,
    keep_days: u16,
    cancel: &AtomicBool,
) -> Vec<crate::models::DeveloperArtifact> {
    use crate::models::{DeveloperArtifactKind as Kind, DeveloperArtifactStatus as Status};
    let mut targets: Vec<&super::DeveloperArtifactRecord> = records
        .values()
        .filter(|record| {
            record.artifact.kind == Kind::CargoTarget
                && matches!(
                    record.artifact.status,
                    Status::Complete | Status::MeasurementIncomplete
                )
                && record.artifact.ownership.allows_cleanup()
        })
        .collect();
    targets.sort_by(|left, right| left.path.cmp(&right.path));
    let mut added = Vec::new();
    for target in targets {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let stale = find(&target.path, keep_days, cancel);
        if stale.units.is_empty() {
            continue;
        }
        let mut record = target.clone();
        let artifact = &mut record.artifact;
        artifact.id = uuid::Uuid::new_v4().to_string();
        artifact.kind = Kind::CargoStaleUnits;
        artifact.logical_bytes = stale.logical_bytes();
        artifact.allocated_bytes = stale.allocated_bytes();
        artifact.file_count = stale.file_count();
        artifact.newest_mtime = stale.units.iter().map(|unit| unit.last_used).max();
        artifact.rebuild_hint =
            Some("Cargo recreates a removed unit only if a later build needs it again.".into());
        artifact.evidence = vec![format!(
            "{} build units no build used in the {} days before the newest build",
            stale.units.len(),
            keep_days.max(1)
        )];
        artifact.status = if stale.complete {
            Status::Complete
        } else {
            Status::MeasurementIncomplete
        };
        artifact.incomplete_reason = (!stale.complete).then(|| {
            "Some build units could not be examined or measured; the size may be partial."
                .to_string()
        });
        artifact.selected_by_default = false;
        artifact.clean_inclusion = crate::models::CleanInclusion::NotOffered;
        record.stale_units = stale.units;
        added.push(record);
    }
    let artifacts = added
        .iter()
        .map(|record| record.artifact.clone().with_review_state())
        .collect();
    for record in added {
        records.insert(record.artifact.id.clone(), record);
    }
    artifacts
}

#[cfg(test)]
#[path = "cargo_units_tests.rs"]
mod tests;
