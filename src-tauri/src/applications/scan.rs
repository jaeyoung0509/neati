//! The installed applications, and the data each one leaves behind.

use super::*;

pub struct ApplicationScanner;

impl ApplicationScanner {
    pub fn scan(environment: &PlatformEnvironment) -> AppInventory {
        let mut inventory = Self::scan_with(environment, &NativeAppFsProbe);
        let (ids, paths): (Vec<_>, Vec<_>) = inventory
            .records
            .iter()
            .map(|(id, record)| (id.clone(), record.path.clone()))
            .unzip();
        for (id, opened) in ids
            .iter()
            .zip(neati_platform::app_facts::last_opened(&paths))
        {
            if let Some(record) = inventory.records.get_mut(id) {
                record.app.last_opened_at = opened;
            }
        }
        inventory
    }

    pub fn scan_with<P: AppFsProbe>(environment: &PlatformEnvironment, probe: &P) -> AppInventory {
        // Windows has no reviewed application-bundle inventory: bundles,
        // their related data, and the uninstall review that consumes them are
        // macOS concepts. The refusal is stated by the environment's flavor so
        // it is provable on any runner, and a native Windows process states
        // Windows.
        if environment.flavor().is_windows() {
            let _ = probe;
            return empty_inventory();
        }

        #[cfg(target_os = "windows")]
        {
            empty_inventory()
        }

        #[cfg(not(target_os = "windows"))]
        {
            let mut records = HashMap::new();
            let mut skipped_entry_count = 0u64;
            let mut incomplete_reasons = Vec::new();
            let mut observed_roots = 0u64;

            // The reviewed system root and the stated profile's own folder are
            // the only places an application bundle is inventoried from.
            let mut roots = Vec::new();
            if let Some(system_root) = environment.program_files() {
                roots.push(system_root);
            }
            if let Some(home) = environment.user_home() {
                roots.push(home.join("Applications"));
            }
            if roots.is_empty() {
                return AppInventory {
                    inventory_id: Uuid::new_v4().to_string(),
                    records,
                    created_at: unix_timestamp(),
                    quality: ObservationQuality::Unavailable,
                    skipped_entry_count: 1,
                    incomplete_reasons: vec![
                        "Could not resolve any application discovery roots".to_string()
                    ],
                };
            }

            let running_paths = crate::process_list::running_programs().unwrap_or_default();

            for root in roots {
                let meta = match probe.symlink_metadata(&root) {
                    Ok(m) => m,
                    Err(e) => {
                        if e.kind() != std::io::ErrorKind::NotFound {
                            skipped_entry_count = skipped_entry_count.saturating_add(1);
                            if incomplete_reasons.len() < MAX_INCOMPLETE_REASONS {
                                incomplete_reasons.push(format!(
                                    "Could not read root metadata {}: {e}",
                                    root.display()
                                ));
                            }
                        } else {
                            observed_roots = observed_roots.saturating_add(1);
                        }
                        continue;
                    }
                };
                if meta.file_type().is_symlink() {
                    // Symlink exclusion is an intentional scope boundary, not
                    // a failed observation.
                    observed_roots = observed_roots.saturating_add(1);
                    continue;
                }
                if !meta.is_dir() {
                    skipped_entry_count = skipped_entry_count.saturating_add(1);
                    if incomplete_reasons.len() < MAX_INCOMPLETE_REASONS {
                        incomplete_reasons.push(format!(
                            "Application root is not a directory: {}",
                            root.display()
                        ));
                    }
                    continue;
                }
                let entries = match probe.read_dir(&root) {
                    Ok(e) => e,
                    Err(e) => {
                        skipped_entry_count = skipped_entry_count.saturating_add(1);
                        if incomplete_reasons.len() < MAX_INCOMPLETE_REASONS {
                            incomplete_reasons.push(format!(
                                "Could not read application root directory {}: {e}",
                                root.display()
                            ));
                        }
                        continue;
                    }
                };
                observed_roots = observed_roots.saturating_add(1);
                for entry in entries {
                    let entry = match entry {
                        Ok(e) => e,
                        Err(e) => {
                            skipped_entry_count = skipped_entry_count.saturating_add(1);
                            if incomplete_reasons.len() < MAX_INCOMPLETE_REASONS {
                                incomplete_reasons
                                    .push(format!("Could not read application entry: {e}"));
                            }
                            continue;
                        }
                    };
                    let path = entry.path();
                    if path.extension().and_then(|value| value.to_str()) != Some("app") {
                        continue;
                    }

                    let Some(identity) = identity_from_path(&path) else {
                        skipped_entry_count = skipped_entry_count.saturating_add(1);
                        if incomplete_reasons.len() < MAX_INCOMPLETE_REASONS {
                            incomplete_reasons.push(format!(
                                "Could not determine file identity for {}",
                                path.display()
                            ));
                        }
                        continue;
                    };

                    let bundle_obs = read_bundle_metadata(&path);
                    let metadata = bundle_obs.metadata;
                    let name = metadata
                        .display_name
                        .clone()
                        .or_else(|| {
                            path.file_stem()
                                .and_then(|value| value.to_str())
                                .map(str::to_string)
                        })
                        .unwrap_or_else(|| "Unknown App".to_string());

                    let measurement = measure_path_without_symlinks_with(&path, probe);
                    let size_quality = measurement.quality();
                    let mut app_incomplete_reason = measurement.incomplete_reason.clone();
                    let mut app_skipped_entries = measurement.skipped_entries;

                    let has_bundle_incomplete = bundle_obs.incomplete_reason.is_some();
                    if let Some(reason) = bundle_obs.incomplete_reason {
                        app_skipped_entries = app_skipped_entries.saturating_add(1);
                        if app_incomplete_reason.is_none() {
                            app_incomplete_reason = Some(reason.clone());
                        }
                        if incomplete_reasons.len() < MAX_INCOMPLETE_REASONS {
                            incomplete_reasons.push(reason);
                        }
                    }

                    let quality =
                        if has_bundle_incomplete || size_quality != ObservationQuality::Fresh {
                            ObservationQuality::Partial
                        } else {
                            ObservationQuality::Fresh
                        };

                    if quality != ObservationQuality::Fresh {
                        skipped_entry_count =
                            skipped_entry_count.saturating_add(app_skipped_entries.max(1));
                        if let Some(reason) = &measurement.incomplete_reason {
                            if incomplete_reasons.len() < MAX_INCOMPLETE_REASONS {
                                incomplete_reasons.push(reason.clone());
                            }
                        }
                    }

                    let is_system_protected =
                        is_neati_identity(&name, metadata.bundle_id.as_deref());
                    let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
                    #[cfg(target_os = "windows")]
                    let norm_canonical =
                        neati_platform::NativePlatformPaths::normalize_verbatim_path(&canonical);
                    let is_running = running_paths.iter().any(|exe| {
                        #[cfg(target_os = "windows")]
                        {
                            neati_platform::NativePlatformPaths::windows_path_starts_with(
                                exe,
                                &norm_canonical,
                            )
                        }
                        #[cfg(not(target_os = "windows"))]
                        {
                            exe.starts_with(&canonical)
                        }
                    });
                    let id = Uuid::new_v4().to_string();
                    let app = InstalledApp {
                        id: id.clone(),
                        name,
                        bundle_id: metadata.bundle_id,
                        version: metadata.version,
                        display_path: path.to_string_lossy().to_string(),
                        executable_name: metadata.executable,
                        logical_size: measurement.logical_size,
                        allocated_size: measurement.allocated_size,
                        modified_at: probe
                            .symlink_metadata(&path)
                            .ok()
                            .and_then(|value| neati_platform::modified_seconds(&value)),
                        last_opened_at: None,
                        install_source: detect_install_source(&path),
                        is_running,
                        is_system_protected,
                        quality,
                        size_quality,
                        incomplete_reason: app_incomplete_reason,
                        skipped_entries: app_skipped_entries,
                    };
                    records.insert(
                        id,
                        AppRecord {
                            app,
                            path,
                            identity,
                        },
                    );
                }
            }

            let inventory_quality = if skipped_entry_count == 0 {
                ObservationQuality::Fresh
            } else if observed_roots > 0 {
                ObservationQuality::Partial
            } else {
                ObservationQuality::Unavailable
            };

            AppInventory {
                inventory_id: Uuid::new_v4().to_string(),
                records,
                created_at: unix_timestamp(),
                quality: inventory_quality,
                skipped_entry_count,
                incomplete_reasons,
            }
        }
    }

    /// The icon an inventoried application ships, as PNG bytes.
    #[cfg(not(target_os = "windows"))]
    pub fn icon(record: &AppRecord) -> Option<Vec<u8>> {
        let value = crate::property_list::bundle_info(&record.path).ok()?;
        let name = value
            .as_dictionary()?
            .get("CFBundleIconFile")?
            .as_string()?;
        neati_platform::app_facts::icon_png(&record.path, name)
    }

    #[cfg(target_os = "windows")]
    pub fn icon(_record: &AppRecord) -> Option<Vec<u8>> {
        None
    }

    pub fn inspect(
        environment: &PlatformEnvironment,
        inventory: &AppInventory,
        app_id: &str,
    ) -> Result<AppInspectionRecord, String> {
        Self::inspect_with(environment, inventory, app_id, &NativeAppFsProbe)
    }

    pub fn inspect_with<P: AppFsProbe>(
        environment: &PlatformEnvironment,
        inventory: &AppInventory,
        app_id: &str,
        probe: &P,
    ) -> Result<AppInspectionRecord, String> {
        let record = inventory
            .records
            .get(app_id)
            .ok_or_else(|| "Application inventory is stale. Refresh applications.".to_string())?;
        if is_neati_app(&record.app) {
            return Err("neati cannot uninstall itself.".to_string());
        }
        if record.app.is_running {
            return Err(format!(
                "Quit {} before reviewing uninstall data.",
                record.app.name
            ));
        }
        if identity_from_path(&record.path).as_ref() != Some(&record.identity) {
            return Err(
                "The application changed after inventory. Refresh applications.".to_string(),
            );
        }

        let home = environment
            .user_home()
            .ok_or_else(|| "Could not resolve the user home directory".to_string())?;
        let bundle_id = record.app.bundle_id.clone();
        // An app states its own id. When two state the same one, the data
        // belongs to one of them, and a person has to say which.
        let shared_id = bundle_id.as_deref().is_some_and(|id| {
            inventory.records.iter().any(|(other, record)| {
                other != app_id
                    && record
                        .app
                        .bundle_id
                        .as_deref()
                        .is_some_and(|theirs| theirs.eq_ignore_ascii_case(id))
            })
        });
        let normalized_name = record.app.name.trim().to_string();
        let mut related = HashMap::new();
        let mut incomplete = false;
        let mut warnings = Vec::new();

        // Profile-relative data roots. The profile comes from the environment,
        // and Windows uses the stated AppData folders when the platform
        // resolves them instead of guessing them from the profile spelling.
        #[cfg(not(target_os = "windows"))]
        let roots: Vec<(PathBuf, AppRelatedKind)> = [
            (
                "Library/Application Support",
                AppRelatedKind::ApplicationSupport,
            ),
            ("Library/Caches", AppRelatedKind::Cache),
            ("Library/Logs", AppRelatedKind::Log),
            ("Library/Preferences", AppRelatedKind::Preference),
            (
                "Library/Saved Application State",
                AppRelatedKind::SavedState,
            ),
            ("Library/Containers", AppRelatedKind::Container),
            ("Library/Group Containers", AppRelatedKind::GroupContainer),
            (
                "Library/Application Scripts",
                AppRelatedKind::ApplicationScripts,
            ),
            ("Library/HTTPStorages", AppRelatedKind::HttpStorage),
            ("Library/WebKit", AppRelatedKind::WebKit),
        ]
        .into_iter()
        .map(|(relative, kind)| (home.join(relative), kind))
        .collect();

        #[cfg(target_os = "windows")]
        let roots: Vec<(PathBuf, AppRelatedKind)> = vec![
            (
                environment
                    .local_app_data()
                    .unwrap_or_else(|| home.join("AppData/Local")),
                AppRelatedKind::Cache,
            ),
            (
                environment
                    .roaming_app_data()
                    .unwrap_or_else(|| home.join("AppData/Roaming")),
                AppRelatedKind::ApplicationSupport,
            ),
        ];

        for (root, kind) in roots {
            match probe.symlink_metadata(&root) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() || !meta.is_dir() {
                        continue;
                    }
                }
                Err(err) => {
                    if err.kind() != std::io::ErrorKind::NotFound {
                        incomplete = true;
                        if warnings.len() < MAX_INCOMPLETE_REASONS {
                            warnings.push(format!(
                                "Could not access related data directory {}: {err}",
                                root.display()
                            ));
                        }
                    }
                    continue;
                }
            }
            let entries = match probe.read_dir(&root) {
                Ok(entries) => entries,
                Err(err) => {
                    if err.kind() != std::io::ErrorKind::NotFound {
                        incomplete = true;
                        if warnings.len() < MAX_INCOMPLETE_REASONS {
                            warnings.push(format!(
                                "Could not read related data directory {}: {err}",
                                root.display()
                            ));
                        }
                    }
                    continue;
                }
            };
            for entry in entries {
                let Ok(entry) = entry else {
                    incomplete = true;
                    continue;
                };
                let path = entry.path();
                if Blacklist::is_blacklisted_with(&path, environment) {
                    continue;
                }
                match probe.symlink_metadata(&path) {
                    Ok(m) => {
                        if m.file_type().is_symlink() {
                            continue;
                        }
                    }
                    Err(err) => {
                        if err.kind() != std::io::ErrorKind::NotFound {
                            incomplete = true;
                            if warnings.len() < MAX_INCOMPLETE_REASONS {
                                warnings.push(format!(
                                    "Could not read metadata for {}: {err}",
                                    path.display()
                                ));
                            }
                        }
                        continue;
                    }
                }
                let filename = entry.file_name().to_string_lossy().to_string();
                let Some((confidence, evidence)) =
                    match_candidate(kind, &filename, bundle_id.as_deref(), &normalized_name)
                else {
                    continue;
                };
                let Some(identity) = identity_from_path(&path) else {
                    incomplete = true;
                    continue;
                };
                let measurement = measure_path_without_symlinks_with(&path, probe);
                let quality = measurement.quality();
                if quality != ObservationQuality::Fresh {
                    incomplete = true;
                }
                let id = Uuid::new_v4().to_string();
                let selected_by_default = confidence == AppRelatedConfidence::High && !shared_id;
                let item = AppRelatedItem {
                    id: id.clone(),
                    name: filename,
                    display_path: path.to_string_lossy().to_string(),
                    kind,
                    confidence,
                    evidence,
                    logical_size: measurement.logical_size,
                    allocated_size: measurement.allocated_size,
                    selected_by_default,
                    quality,
                    incomplete_reason: measurement.incomplete_reason,
                    skipped_entries: measurement.skipped_entries,
                };
                related.insert(
                    id,
                    RelatedRecord {
                        item,
                        path,
                        identity,
                    },
                );
            }
        }

        if let Some(reason) = &record.app.incomplete_reason {
            incomplete = true;
            if warnings.len() < MAX_INCOMPLETE_REASONS {
                warnings.push(format!(
                    "Application bundle observation was partial: {reason}"
                ));
            }
        }
        if shared_id {
            warnings.push("Another installed app has the same bundle id, so nothing is selected automatically. This data may belong to that app.".to_string());
        }
        if bundle_id.is_none() {
            warnings.push("This app has no readable CFBundleIdentifier. Only exact app-name matches are shown and none are selected automatically.".to_string());
        }
        if incomplete {
            warnings.push(
                "Some protected or unreadable Library locations could not be inspected."
                    .to_string(),
            );
        }

        let inspection_id = Uuid::new_v4().to_string();
        let mut related_items = related
            .values()
            .map(|record| record.item.clone())
            .collect::<Vec<_>>();
        related_items.sort_by_key(|left| std::cmp::Reverse(left.allocated_size));
        let inspection = AppUninstallInspection {
            inspection_id,
            app: record.app.clone(),
            related_items,
            incomplete,
            warnings,
        };
        Ok(AppInspectionRecord {
            inspection,
            app_path: record.path.clone(),
            app_identity: record.identity.clone(),
            related,
            created_at: unix_timestamp(),
        })
    }
}

pub(super) fn is_neati_app(app: &InstalledApp) -> bool {
    app.is_system_protected || is_neati_identity(&app.name, app.bundle_id.as_deref())
}

/// The inventory a platform without bundle support reports: empty, with a
/// fresh id so callers cannot mistake it for a populated one.
pub(super) fn empty_inventory() -> AppInventory {
    AppInventory {
        inventory_id: Uuid::new_v4().to_string(),
        records: HashMap::new(),
        created_at: unix_timestamp(),
        quality: ObservationQuality::Fresh,
        skipped_entry_count: 0,
        incomplete_reasons: Vec::new(),
    }
}

pub(super) fn is_neati_identity(name: &str, bundle_id: Option<&str>) -> bool {
    name == "neati" || bundle_id == Some("com.neati.desktop")
}

pub(super) fn match_candidate(
    kind: AppRelatedKind,
    filename: &str,
    bundle_id: Option<&str>,
    app_name: &str,
) -> Option<(AppRelatedConfidence, String)> {
    if let Some(bundle_id) = bundle_id {
        let exact_bundle_match = filename == bundle_id
            || filename == format!("{bundle_id}.plist")
            || filename == format!("{bundle_id}.savedState");
        if exact_bundle_match {
            let shared = kind == AppRelatedKind::GroupContainer;
            return Some((
                if shared {
                    AppRelatedConfidence::Shared
                } else {
                    AppRelatedConfidence::High
                },
                if shared {
                    "Exact group/container identifier; treated as shared until exclusive ownership is proven"
                } else {
                    "Exact CFBundleIdentifier match"
                }
                .to_string(),
            ));
        }
    }
    if !app_name.is_empty() && filename.eq_ignore_ascii_case(app_name) {
        return Some((
            AppRelatedConfidence::Medium,
            "Exact application display-name match".to_string(),
        ));
    }
    None
}
