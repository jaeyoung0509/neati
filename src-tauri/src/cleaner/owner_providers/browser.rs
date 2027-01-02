//! Owner-scoped cleanup for Chromium-managed download and offline caches.
//!
//! Component downloads are one metadata-coupled store. Offline CacheStorage
//! uses depth-two cache directories, matching Mole's deletion granularity.
//! Origin indexes and Service Worker registrations remain outside those units.
//! Every unit is re-enumerated before Trash. On macOS, disposable offline
//! units use exact open-file checks; coupled component stores require owner exit.

mod layouts;
mod store;

use layouts::{BrowserLayout, MAC_LAYOUTS, WINDOWS_LAYOUTS};
pub(super) use store::inspect_store;
use store::{offline_entries, unit_fingerprint};

use super::prepare::{authorize_selections, require_ready, PrepareWording};
use super::{OwnerScanContext, OwnerScopedProvider, ProcessView};
use crate::models::{
    OwnerProviderRefusal, OwnerProviderSelection, OwnerProviderUnit, OwnerStoreObservation,
    OwnerUnitObservation, OwnerUnitOutcome, OwnerUnitState, PlatformKind, ProviderStatus,
};
use crate::safety::{Blacklist, SymlinkGuard, ToctouGuard};
use neati_core::domain::cleanup::{
    OwnerProviderAuthorization, OwnerProviderExecution, OwnerUnitMeasurer, RunningProcessPolicy,
    RunningProcessProbe,
};
use neati_platform::{PlatformEnvironment, RemovalBackend};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAX_STORE_ENTRIES: usize = 200_000;
const MAX_STORE_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserCacheKind {
    ComponentDownloads,
    OfflineCacheStorage,
    RendererCaches,
}

impl BrowserCacheKind {
    fn provider_id(self) -> &'static str {
        match self {
            Self::ComponentDownloads => "chromium.component_downloads",
            Self::OfflineCacheStorage => "chromium.offline_cache_storage",
            Self::RendererCaches => "chromium.additional_renderer_caches",
        }
    }

    fn consequence(self) -> &'static str {
        match self {
            Self::ComponentDownloads => {
                "Downloaded component update archives are permanently removed; the browser may download them again when an update needs them."
            }
            Self::RendererCaches => "Named HTTP, code and GPU caches are permanently removed and are downloaded or rebuilt again. Profile state, offline websites, extensions, credentials, settings and models remain intact.",
            Self::OfflineCacheStorage => {
                "Offline website assets are permanently removed. Sites and installed web apps may need a network connection to download them again; cookies, passwords, history, local storage, IndexedDB, sessions, and Service Worker registrations stay intact."
            }
        }
    }

    fn needs_confirmation(self) -> bool {
        matches!(self, Self::OfflineCacheStorage)
    }
}

/// Narrows the catalog's multi-browser guard to the browser owning this unit.
pub(crate) fn cache_owner_guard(
    path: &Path,
    environment: &PlatformEnvironment,
) -> Option<RunningProcessPolicy> {
    let base = ChromiumCacheProvider::base(environment)?;
    ChromiumCacheProvider::layouts(environment)
        .iter()
        // Variant channels can share helper names with stable builds. Until
        // shutdown maps their bundle identity, leave those apps for manual exit.
        .find(|layout| !layout.key.contains('-') && path.starts_with(base.join(layout.relative)))
        .map(browser_guard)
}

pub struct ChromiumCacheProvider {
    kind: BrowserCacheKind,
    process: Arc<dyn RunningProcessProbe>,
    measuring: Arc<dyn OwnerUnitMeasurer>,
    removal: Arc<dyn RemovalBackend>,
}

impl ChromiumCacheProvider {
    pub fn new(
        kind: BrowserCacheKind,
        process: Arc<dyn RunningProcessProbe>,
        measuring: Arc<dyn OwnerUnitMeasurer>,
        removal: Arc<dyn RemovalBackend>,
    ) -> Self {
        Self {
            kind,
            process,
            measuring,
            removal,
        }
    }

    fn layouts(environment: &PlatformEnvironment) -> &'static [BrowserLayout] {
        match environment.platform() {
            PlatformKind::Windows => WINDOWS_LAYOUTS,
            PlatformKind::Macos => MAC_LAYOUTS,
            _ => &[],
        }
    }

    fn base(environment: &PlatformEnvironment) -> Option<PathBuf> {
        match environment.platform() {
            PlatformKind::Macos => environment
                .user_home()
                .map(|home| home.join("Library/Application Support")),
            PlatformKind::Windows => environment.local_app_data(),
            _ => None,
        }
    }

    fn root(environment: &PlatformEnvironment, layout: &BrowserLayout) -> Option<PathBuf> {
        if layout.key.starts_with("mcp-") {
            environment
                .user_home()
                .map(|home| home.join(".cache").join(layout.relative))
        } else {
            Self::base(environment).map(|base| base.join(layout.relative))
        }
    }

    fn read_store(
        &self,
        environment: &PlatformEnvironment,
        _guard: &RunningProcessPolicy,
    ) -> OwnerStoreObservation {
        self.read_store_with_cancellation(
            environment,
            &crate::models::NeverCancelled,
            ProcessView::Live(self.process.as_ref()),
        )
    }

    /// Reads every supported profile's units. `processes` answers the owner
    /// and open-file questions: live for preparation and execution, the
    /// scan's snapshot and batched verdicts for an inventory the scan runs.
    fn read_store_with_cancellation(
        &self,
        environment: &PlatformEnvironment,
        cancellation: &dyn crate::models::CancellationProbe,
        processes: ProcessView<'_>,
    ) -> OwnerStoreObservation {
        let Some(base) = Self::base(environment) else {
            return OwnerStoreObservation::refused(
                ProviderStatus::Unsupported,
                None,
                "This environment has no supported browser profile root",
            );
        };
        let mut units = Vec::new();
        for layout in Self::layouts(environment) {
            if cancellation.is_cancelled() {
                break;
            }
            if layout.key.starts_with("mcp-") && self.kind != BrowserCacheKind::RendererCaches {
                continue;
            }
            let browser_root = Self::root(environment, layout).expect("resolved browser base");
            match self.kind {
                BrowserCacheKind::RendererCaches => {
                    // Stable Chrome/Brave leaves retain their existing registered pipeline.
                    if environment.platform() != PlatformKind::Macos
                        || !(layout.key == "arc"
                            || layout.key.starts_with("mcp-")
                            || matches!(layout.key, "chrome-beta" | "chrome-dev" | "chrome-canary"))
                    {
                        continue;
                    }
                    let profiles = match direct_profiles(&browser_root) {
                        Ok(profiles) => profiles,
                        Err(ProfileRead::Missing) => continue,
                        Err(ProfileRead::Unsafe(detail)) => {
                            units.push(OwnerUnitObservation::blocked(
                                unit_key(layout.key, None),
                                browser_root,
                                0,
                                0,
                                0,
                                detail,
                            ));
                            continue;
                        }
                    };
                    let profile_units: Vec<(String, &str, PathBuf)> = profiles
                        .iter()
                        .flat_map(|profile| {
                            let cache_profile = if layout.key.starts_with("mcp-") {
                                browser_root.join(profile)
                            } else {
                                environment
                                    .user_home()
                                    .expect("resolved home")
                                    .join("Library/Caches")
                                    .join(layout.relative)
                                    .join(profile)
                            };
                            [
                                (profile.clone(), "Cache", cache_profile.join("Cache")),
                                (
                                    profile.clone(),
                                    "Code Cache",
                                    cache_profile.join("Code Cache"),
                                ),
                                (
                                    profile.clone(),
                                    "GPUCache",
                                    browser_root.join(profile).join("GPUCache"),
                                ),
                            ]
                        })
                        .collect();
                    // One batched open-file observation for this browser's
                    // units; each unit still reads its own verdict (#493).
                    processes.prefetch_open_files(
                        &profile_units
                            .iter()
                            .map(|(_, _, path)| path)
                            .filter(|path| {
                                fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
                            })
                            .cloned()
                            .collect::<Vec<_>>(),
                    );
                    for (profile, leaf, path) in profile_units {
                        if cancellation.is_cancelled() {
                            break;
                        }
                        if let Some(unit) = self.observe_unit(
                            environment,
                            layout,
                            Some(&format!("{profile}/{leaf}")),
                            &browser_root,
                            path,
                            &BrowserOwnerState::Idle,
                            &processes,
                        ) {
                            units.push(unit);
                        }
                    }
                }
                BrowserCacheKind::ComponentDownloads => {
                    let path = browser_root.join("component_crx_cache");
                    if fs::symlink_metadata(&path)
                        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
                    {
                        continue;
                    }
                    let owner = self.owner_state(layout, &processes);
                    if let Some(unit) = self.observe_unit(
                        environment,
                        layout,
                        None,
                        &browser_root,
                        path,
                        &owner,
                        &processes,
                    ) {
                        units.push(unit);
                    }
                }
                BrowserCacheKind::OfflineCacheStorage => {
                    let profiles = match direct_profiles(&browser_root) {
                        Ok(profiles) => profiles,
                        Err(ProfileRead::Missing) => continue,
                        Err(ProfileRead::Unsafe(detail)) => {
                            return OwnerStoreObservation::refused(
                                ProviderStatus::Blocked,
                                Some(browser_root),
                                detail,
                            )
                        }
                    };
                    let paths: Vec<(String, PathBuf)> = profiles
                        .into_iter()
                        .map(|profile| {
                            let path = browser_root
                                .join(&profile)
                                .join("Service Worker")
                                .join("CacheStorage");
                            (profile, path)
                        })
                        .filter(|(_, path)| {
                            !fs::symlink_metadata(path)
                                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
                        })
                        .collect();
                    if paths.is_empty() {
                        continue;
                    }
                    let owner = if environment.platform() == PlatformKind::Macos {
                        // Offline payload units do not share the component store's
                        // browser-wide lock. Check each unit's handles below.
                        BrowserOwnerState::Idle
                    } else {
                        self.owner_state(layout, &processes)
                    };
                    for (profile, path) in paths {
                        if cancellation.is_cancelled() {
                            break;
                        }
                        let entries = SymlinkGuard::validate_anchored_path(&path, environment)
                            .map_err(|error| error.to_string())
                            .and_then(|()| offline_entries(&path));
                        match entries {
                            Ok(entries) => {
                                let observe = |(entry, payload): &(PathBuf, bool)| {
                                    if cancellation.is_cancelled() {
                                        return None;
                                    }
                                    let relative =
                                        entry.strip_prefix(&path).expect("enumerated child");
                                    let key = format!(
                                        "{profile}/{}",
                                        relative.to_string_lossy().replace('\\', "/")
                                    );
                                    if *payload {
                                        self.observe_unit(
                                            environment,
                                            layout,
                                            Some(&key),
                                            &browser_root,
                                            entry.clone(),
                                            &owner,
                                            &processes,
                                        )
                                    } else {
                                        let measured = self.measuring.measure(entry);
                                        if measured.allocated_bytes == 0 && measured.complete {
                                            return None;
                                        }
                                        let mut unit = OwnerUnitObservation::advisory(
                                            unit_key(layout.key, Some(&key)),
                                            entry.clone(),
                                            measured.logical_bytes,
                                            measured.allocated_bytes,
                                            measured.entry_count,
                                            "CacheStorage origin metadata stays with the browser",
                                        );
                                        if !measured.complete {
                                            unit.state = OwnerUnitState::Blocked;
                                            unit.detail = measured.detail;
                                        }
                                        Some(unit)
                                    }
                                };
                                // Exact unit probes are independent. A scan observes the
                                // payload units' open files in one batch first; each unit
                                // still reads its own verdict (#493).
                                if environment.platform() == PlatformKind::Macos {
                                    processes.prefetch_open_files(
                                        &entries
                                            .iter()
                                            .filter(|(_, payload)| *payload)
                                            .map(|(entry, _)| entry.clone())
                                            .collect::<Vec<_>>(),
                                    );
                                }
                                // Reuse the application-owned four-worker budget; no
                                // process observation survives this read.
                                let observed: Vec<_> = crate::execution_budget::install_shared(
                                    || {
                                        use rayon::prelude::*;
                                        entries.par_iter().map(observe).collect()
                                    },
                                    || entries.iter().map(observe).collect(),
                                );
                                units.extend(observed.into_iter().flatten());
                            }
                            Err(detail) => units.push(OwnerUnitObservation::blocked(
                                unit_key(layout.key, Some(&profile)),
                                path,
                                0,
                                0,
                                0,
                                detail,
                            )),
                        }
                    }
                }
            }
        }
        let mut observation = OwnerStoreObservation::ready(Some(base), units);
        if cancellation.is_cancelled() {
            observation.detail =
                Some("Browser inventory was cancelled; unvisited scopes remain unknown".into());
            observation.inspection_issue = Some(crate::models::ScanGapKind::Cancelled);
        }
        observation
    }

    fn owner_state(
        &self,
        layout: &BrowserLayout,
        processes: &dyn RunningProcessProbe,
    ) -> BrowserOwnerState {
        match processes.running(&browser_guard(layout)) {
            Some(running) if running.is_empty() => BrowserOwnerState::Idle,
            Some(running) => BrowserOwnerState::Running(running),
            None => BrowserOwnerState::Unknown,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn observe_unit(
        &self,
        environment: &PlatformEnvironment,
        layout: &BrowserLayout,
        profile: Option<&str>,
        browser_root: &Path,
        path: PathBuf,
        owner: &BrowserOwnerState,
        processes: &ProcessView<'_>,
    ) -> Option<OwnerUnitObservation> {
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
            Err(error) => {
                return Some(OwnerUnitObservation::blocked(
                    unit_key(layout.key, profile),
                    path,
                    0,
                    0,
                    0,
                    format!("The browser cache could not be inspected: {error}"),
                ))
            }
            Ok(metadata) if !metadata.is_dir() || metadata.file_type().is_symlink() => {
                return Some(OwnerUnitObservation::blocked(
                    unit_key(layout.key, profile),
                    path,
                    0,
                    0,
                    0,
                    "The browser cache is not an ordinary directory",
                ))
            }
            Ok(_) => {}
        }
        if SymlinkGuard::validate_anchored_path(browser_root, environment).is_err()
            || SymlinkGuard::validate_anchored_path(&path, environment).is_err()
        {
            return Some(OwnerUnitObservation::blocked(
                unit_key(layout.key, profile),
                path,
                0,
                0,
                0,
                "The browser profile root cannot be safely resolved",
            ));
        }
        let measurement = self.measuring.measure(&path);
        if !measurement.complete {
            return Some(OwnerUnitObservation::blocked(
                unit_key(layout.key, profile),
                path,
                measurement.logical_bytes,
                measurement.allocated_bytes,
                measurement.entry_count,
                measurement
                    .detail
                    .unwrap_or_else(|| "The browser cache could not be measured completely".into()),
            ));
        }
        if let Err(detail) = inspect_store(&path) {
            return Some(OwnerUnitObservation::blocked(
                unit_key(layout.key, profile),
                path,
                measurement.logical_bytes,
                measurement.allocated_bytes,
                measurement.entry_count,
                detail,
            ));
        }
        if measurement.allocated_bytes == 0 {
            return None;
        }
        let fingerprint =
            match unit_fingerprint(&path, browser_root, layout.key, environment, self.kind) {
                Ok(fingerprint) => fingerprint,
                Err(detail) => {
                    return Some(OwnerUnitObservation::blocked(
                        unit_key(layout.key, profile),
                        path,
                        measurement.logical_bytes,
                        measurement.allocated_bytes,
                        measurement.entry_count,
                        detail,
                    ))
                }
            };
        let key = format!("{}@{fingerprint}", unit_key(layout.key, profile));
        let file_state;
        let owner = if matches!(owner, BrowserOwnerState::Idle)
            && environment.platform() == PlatformKind::Macos
        {
            file_state = match processes
                .running(&RunningProcessPolicy::none().with_open_files(path.clone()))
            {
                Some(names) if names.is_empty() => BrowserOwnerState::Idle,
                Some(names) => BrowserOwnerState::Running(names),
                None => BrowserOwnerState::Unknown,
            };
            &file_state
        } else {
            owner
        };
        Some(match owner {
            BrowserOwnerState::Idle => OwnerUnitObservation::ready(
                key,
                path,
                measurement.logical_bytes,
                measurement.allocated_bytes,
                measurement.entry_count,
            ),
            BrowserOwnerState::Running(running) => OwnerUnitObservation::in_use(
                key,
                path,
                measurement.logical_bytes,
                measurement.allocated_bytes,
                measurement.entry_count,
                format!(
                    "Close {} before cleaning this browser-owned cache",
                    running.join(", ")
                ),
            ),
            BrowserOwnerState::Unknown => OwnerUnitObservation::blocked(
                key,
                path,
                measurement.logical_bytes,
                measurement.allocated_bytes,
                measurement.entry_count,
                "Cache use could not be verified; scan again",
            ),
        })
    }

    fn prepare_units(
        &self,
        environment: &PlatformEnvironment,
        guard: &RunningProcessPolicy,
        selections: &[OwnerProviderSelection],
    ) -> Result<OwnerProviderAuthorization, OwnerProviderRefusal> {
        let observation = require_ready(
            self.read_store(environment, guard),
            "Browser cache is unavailable",
        )?;
        authorize_selections(
            self,
            guard,
            &observation.units,
            selections,
            |unit, selection| {
                unit.path == selection.path
                    && unit.state == OwnerUnitState::Ready
                    && unit.allocated_bytes == selection.expected_bytes
            },
            |unit| {
                self.browser_root_for(environment, unit)
                    .ok_or("The browser cache no longer matches a supported profile layout")
            },
            PrepareWording {
                changed: "The selected browser cache changed or is no longer eligible; scan again",
                identity: "The browser cache identity could not be captured",
                none_left: "No selected browser cache is still eligible",
            },
        )
    }

    fn browser_root_for(
        &self,
        environment: &PlatformEnvironment,
        unit: &OwnerUnitObservation,
    ) -> Option<PathBuf> {
        let key = unit.unit_key.split('@').next()?;
        let browser_key = key.split('/').next()?;
        let layout = Self::layouts(environment)
            .iter()
            .find(|layout| layout.key == browser_key)?;
        let root = Self::root(environment, layout)?;
        let expected = match self.kind {
            BrowserCacheKind::RendererCaches => {
                let mut parts = key.split('/').skip(1);
                let profile = parts.next()?;
                let leaf = parts.next()?;
                if !profile_name(profile)
                    || parts.next().is_some()
                    || !matches!(leaf, "Cache" | "Code Cache" | "GPUCache")
                {
                    return None;
                }
                if leaf == "GPUCache" || layout.key.starts_with("mcp-") {
                    root.join(profile).join(leaf)
                } else {
                    environment
                        .user_home()?
                        .join("Library/Caches")
                        .join(layout.relative)
                        .join(profile)
                        .join(leaf)
                }
            }
            BrowserCacheKind::ComponentDownloads => root.join("component_crx_cache"),
            BrowserCacheKind::OfflineCacheStorage => {
                let mut parts = key.split('/').skip(1);
                let profile = parts.next()?;
                let origin = parts.next()?;
                let cache = parts.next()?;
                if !profile_name(profile)
                    || parts.next().is_some()
                    || !ordinary_component(origin)
                    || !ordinary_component(cache)
                {
                    return None;
                }
                root.join(profile)
                    .join("Service Worker")
                    .join("CacheStorage")
                    .join(origin)
                    .join(cache)
            }
        };
        (unit.path == expected).then_some(root)
    }

    fn move_unit(
        &self,
        environment: &PlatformEnvironment,
        observation: &OwnerStoreObservation,
        unit: &OwnerProviderUnit,
    ) -> OwnerUnitOutcome {
        let refuse = |detail: String| {
            OwnerUnitOutcome::refused(
                unit.item_id.clone(),
                unit.unit_key.clone(),
                ProviderStatus::Blocked,
                detail,
            )
        };
        if !observation.status.is_ready() {
            return refuse(
                observation
                    .detail
                    .clone()
                    .unwrap_or_else(|| "The browser cache is unavailable".into()),
            );
        }
        let current = observation.units.iter().find(|candidate| {
            candidate.unit_key == unit.unit_key
                && candidate.path == unit.path
                && candidate.state == OwnerUnitState::Ready
                && candidate.allocated_bytes == unit.expected_bytes
        });
        if current.is_none() {
            return refuse("The browser cache changed since review; scan again".into());
        }
        if let Err(error) = Blacklist::validate_with(&unit.path, environment) {
            return refuse(format!("The browser cache path is protected: {error}"));
        }
        if let Err(error) = SymlinkGuard::validate_anchored_path(&unit.path, environment) {
            return refuse(format!("The browser cache path is unsafe: {error}"));
        }
        if let Err(error) =
            SymlinkGuard::validate_canonical_blacklist_strict(&unit.path, environment)
        {
            return refuse(format!(
                "The resolved browser cache path is protected: {error}"
            ));
        }
        if let Err(error) = ToctouGuard::verify(&unit.path, &unit.identity) {
            return refuse(format!("The browser cache changed since review: {error}"));
        }
        if let Err(detail) = inspect_store(&unit.path) {
            return refuse(detail);
        }
        // Recheck after enumeration and identity validation, immediately before
        // the mutation. A handle opened since the preview revokes permission.
        if environment.platform() == PlatformKind::Macos
            && !matches!(self.process.running(
                &RunningProcessPolicy::none().with_open_files(unit.path.clone())
            ), Some(names) if names.is_empty())
        {
            return refuse(
                "This cache is in use or its use could not be verified; scan again".into(),
            );
        }
        let browser_key = unit
            .unit_key
            .split('/')
            .next()
            .unwrap_or("")
            .split('@')
            .next()
            .unwrap_or("");
        let Some(layout) = Self::layouts(environment)
            .iter()
            .find(|layout| layout.key == browser_key)
        else {
            return refuse("Browser owner contract disappeared".into());
        };
        if self.kind == BrowserCacheKind::ComponentDownloads
            && !matches!(
                self.owner_state(layout, self.process.as_ref()),
                BrowserOwnerState::Idle
            )
        {
            return refuse("The browser restarted or its state is unknown; scan again".into());
        }
        if SymlinkGuard::validate_anchored_path(&unit.root, environment).is_err()
            || SymlinkGuard::validate_anchored_path(&unit.path, environment).is_err()
            || ToctouGuard::verify(&unit.path, &unit.identity).is_err()
        {
            return refuse("Browser root or unit changed after the final use check".into());
        }
        match unit_fingerprint(&unit.path, &unit.root, layout.key, environment, self.kind) {
            Ok(fingerprint)
                if unit
                    .unit_key
                    .rsplit_once('@')
                    .is_some_and(|(_, reviewed)| reviewed == fingerprint) => {}
            _ => {
                return refuse(
                    "Browser entry layout or runtime changed after the final use check".into(),
                )
            }
        }
        if let Err(error) = self.removal.remove_checked(&unit.path, unit.identity.entity(), &|_| {
            SymlinkGuard::validate_anchored_path(&unit.root, environment).map_err(|e| e.to_string())?;
            ToctouGuard::verify(&unit.path, &unit.identity).map_err(|e| e.to_string())?;
            let fingerprint = unit_fingerprint(&unit.path, &unit.root, layout.key, environment, self.kind)?;
            if unit.unit_key.rsplit_once('@').is_none_or(|(_, expected)| expected != fingerprint) {
                return Err("Browser store changed during removal inspection".into());
            }
            if (self.kind == BrowserCacheKind::ComponentDownloads || environment.platform() == PlatformKind::Windows)
                && !matches!(self.owner_state(layout, self.process.as_ref()), BrowserOwnerState::Idle) {
                return Err("Browser restarted during removal inspection".into());
            }
            if environment.platform() == PlatformKind::Macos
                && !matches!(self.process.running(&RunningProcessPolicy::none().with_open_files(unit.path.clone())), Some(names) if names.is_empty()) {
                return Err("Browser cache use became active or unknown".into());
            }
            Ok(())
        }) {
            return OwnerUnitOutcome::not_removed(
                unit.item_id.clone(),
                unit.unit_key.clone(),
                error.reworded(|error| {
                    format!("The browser cache could not be permanently removed: {error}")
                }),
            );
        }
        match fs::symlink_metadata(&unit.path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => OwnerUnitOutcome::cleaned(
                unit.item_id.clone(),
                unit.unit_key.clone(),
                unit.expected_bytes,
            ),
            _ => OwnerUnitOutcome::partially_cleaned(
                unit.item_id.clone(),
                unit.unit_key.clone(),
                0,
                None,
                "The browser cache still exists after the permanent removal; a replacement was left in place",
            ),
        }
    }
}

impl OwnerScopedProvider for ChromiumCacheProvider {
    fn id(&self) -> &'static str {
        self.kind.provider_id()
    }

    fn platforms(&self) -> &'static [PlatformKind] {
        if self.kind == BrowserCacheKind::RendererCaches {
            &[PlatformKind::Macos]
        } else {
            &[PlatformKind::Macos, PlatformKind::Windows]
        }
    }

    fn consequence(&self) -> &'static str {
        self.kind.consequence()
    }

    fn requires_confirmation(&self) -> bool {
        self.kind.needs_confirmation()
    }

    fn unit_label(&self, unit: &OwnerUnitObservation) -> String {
        let key = unit.unit_key.split('@').next().unwrap_or(&unit.unit_key);
        let (browser_key, profile) = key
            .split_once('/')
            .map_or((key, None), |(browser, profile)| (browser, Some(profile)));
        let browser = MAC_LAYOUTS
            .iter()
            .chain(WINDOWS_LAYOUTS.iter())
            .find(|layout| layout.key == browser_key)
            .map_or(browser_key, |layout| layout.label);
        match (self.kind, profile) {
            (BrowserCacheKind::RendererCaches, _) => format!(
                "{browser} {}",
                unit.path.file_name().unwrap_or_default().to_string_lossy()
            ),
            (BrowserCacheKind::ComponentDownloads, _) => format!("{browser} component downloads"),
            (BrowserCacheKind::OfflineCacheStorage, Some(profile)) => {
                format!(
                    "{browser} {} offline cache · {}",
                    profile.split('/').next().unwrap_or(profile),
                    unit.path.file_name().unwrap_or_default().to_string_lossy()
                )
            }
            (BrowserCacheKind::OfflineCacheStorage, None) => format!("{browser} offline cache"),
        }
    }

    fn scan(
        &self,
        environment: &PlatformEnvironment,
        guard: &RunningProcessPolicy,
    ) -> OwnerStoreObservation {
        self.read_store(environment, guard)
    }

    fn scan_in(
        &self,
        environment: &PlatformEnvironment,
        _guard: &RunningProcessPolicy,
        context: &OwnerScanContext<'_>,
        _spans: &mut Vec<neati_core::domain::scan::ScanSpan>,
    ) -> OwnerStoreObservation {
        self.read_store_with_cancellation(
            environment,
            context.cancellation,
            context.processes(self.process.as_ref()),
        )
    }

    fn prepare(
        &self,
        environment: &PlatformEnvironment,
        guard: &RunningProcessPolicy,
        selections: &[OwnerProviderSelection],
    ) -> Result<OwnerProviderAuthorization, OwnerProviderRefusal> {
        self.prepare_units(environment, guard, selections)
    }

    fn execute(
        &self,
        environment: &PlatformEnvironment,
        authorization: &OwnerProviderAuthorization,
    ) -> OwnerProviderExecution {
        // One fresh reading serves every unit: a site that keeps thousands of
        // caches would otherwise be read once for each. `move_unit` still
        // checks identity, content and use of its own unit right before it
        // is removed.
        let observation = self.read_store(environment, &authorization.process_guard);
        OwnerProviderExecution {
            units: authorization
                .units
                .iter()
                .map(|unit| self.move_unit(environment, &observation, unit))
                .collect(),
        }
    }
}

fn unit_key(browser: &str, profile: Option<&str>) -> String {
    profile.map_or_else(
        || browser.to_string(),
        |profile| format!("{browser}/{profile}"),
    )
}

enum ProfileRead {
    Missing,
    Unsafe(String),
}

enum BrowserOwnerState {
    Idle,
    Running(Vec<String>),
    Unknown,
}

fn browser_guard(layout: &BrowserLayout) -> RunningProcessPolicy {
    let names: &[&str] = match layout.key {
        "chrome" | "chrome-canary" | "chrome-beta" | "chrome-dev" => &[
            "Google Chrome",
            "Google Chrome Helper",
            "Google Chrome Helper (Renderer)",
            "Google Chrome Helper (GPU)",
            "chrome",
            "chrome.exe",
        ],
        "brave" => &[
            "Brave Browser",
            "Brave Browser Helper",
            "Brave Browser Helper (Renderer)",
            "Brave Browser Helper (GPU)",
            "brave",
            "brave.exe",
        ],
        "edge" | "edge-beta" | "edge-dev" | "edge-canary" => &[
            "Microsoft Edge",
            "Microsoft Edge Helper",
            "msedge",
            "msedge.exe",
        ],
        "chromium" => &["Chromium", "Chromium Helper", "chromium", "chromium.exe"],
        "vivaldi" => &["Vivaldi", "Vivaldi Helper", "vivaldi", "vivaldi.exe"],
        "arc" => &["Arc", "Arc Helper", "arc", "arc.exe"],
        key if key.starts_with("mcp-") => &[
            "Google Chrome",
            "Google Chrome for Testing",
            "Google Chrome Helper",
            "chrome",
            "node",
            "chrome-devtools-mcp",
        ],
        _ => &[],
    };
    RunningProcessPolicy::guarding(names.iter().map(|name| (*name).to_string()).collect())
}

fn direct_profiles(root: &Path) -> Result<Vec<String>, ProfileRead> {
    let metadata = fs::symlink_metadata(root).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            ProfileRead::Missing
        } else {
            ProfileRead::Unsafe(format!(
                "A browser profile root could not be inspected: {error}"
            ))
        }
    })?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(ProfileRead::Unsafe(
            "A browser profile root is not an ordinary directory".into(),
        ));
    }
    let entries = fs::read_dir(root).map_err(|error| {
        ProfileRead::Unsafe(format!(
            "A browser profile root could not be listed: {error}"
        ))
    })?;
    let mut profiles = Vec::new();
    for (index, entry) in entries.enumerate() {
        if index >= MAX_STORE_ENTRIES {
            return Err(ProfileRead::Unsafe(
                "Browser profile listing exceeds its entry limit".into(),
            ));
        }
        let entry = entry.map_err(|error| {
            ProfileRead::Unsafe(format!("A browser profile listing was incomplete: {error}"))
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if profile_name(&name) {
            profiles.push(name);
        }
    }
    profiles.sort();
    Ok(profiles)
}

fn profile_name(name: &str) -> bool {
    matches!(name, "Default" | "Guest Profile" | "System Profile")
        || name.strip_prefix("Profile ").is_some_and(|suffix| {
            !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
        })
}

fn ordinary_component(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\'])
}

#[cfg(test)]
mod tests;
