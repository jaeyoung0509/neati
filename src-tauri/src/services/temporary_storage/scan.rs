//! Builds the inventory a person reviews. It observes and never removes.
use super::*;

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
    let mut result = TemporaryStorageInventory { scan_id: scan_id.into(), roots: environment.temporary_roots().iter().map(|path| path.to_string_lossy().into()).collect(),
        items: vec![], observed_at: now, expires_at: now.saturating_add(INVENTORY_TTL), observed_allocated_bytes: 0, unknown_estimates: 0,
        partial: false, physical_overlap: false, cancelled: false, available, unavailable_reason: (!available).then(|| "Temporary review has a tested macOS adapter only; this platform is unavailable.".into()),
        notes: vec!["Direct temporary units are reviewed separately from Quick Clean. No prefix proves generated content or abandoned work.".into()] };
    let mut units = HashMap::new();
    if available {
        let (candidates, notes, partial) = native::enumerate_temporary_units(environment);
        result.notes.extend(notes);
        result.partial |= partial;
        for (root, path) in candidates {
            if cancel.load(Ordering::SeqCst) {
                result.cancelled = true;
                result.partial = true;
                break;
            }
            let budget_exhausted = started.elapsed() >= SCAN_BUDGET;
            let budget_cancel = AtomicBool::new(budget_exhausted);
            let snapshot = native::snapshot_temporary_unit(
                environment,
                &root,
                &path,
                if budget_exhausted {
                    &budget_cancel
                } else {
                    cancel
                },
            );
            // Root aliases are deduplicated by the platform observer. Separate
            // hard-link entries remain distinct reviewed path operations.
            let usage = if budget_exhausted {
                native::unknown_usage("The whole-inventory time budget was reached.")
            } else {
                use_port.observe(environment, &path)
            };
            let id = uuid::Uuid::new_v4().to_string();
            let option_id = uuid::Uuid::new_v4().to_string();
            let blocked = snapshot.blocked_reason.clone().or_else(|| {
                (usage.state == TemporaryUsageState::InUse)
                    .then(|| "Active use detected. Stop the owner and scan again.".into())
            });
            let option = TemporaryRemovalOption {
                id: option_id.clone(),
                mode: TemporaryRemovalMode::WholeFolder,
                path: path.to_string_lossy().into(),
                allocated_bytes: snapshot.allocated_bytes,
                partial: snapshot.partial,
                blocked_reason: blocked,
            };
            let mut options = vec![option.clone()];
            units.insert(
                option_id,
                ReviewedUnit {
                    snapshot: snapshot.clone(),
                    option,
                    usage: usage.clone(),
                    generated: None,
                },
            );
            // Exact project-backed subtrees only. The parent unit is still the
            // sole contribution to observed totals, regardless of option count.
            if !budget_exhausted && snapshot.blocked_reason.is_none() {
                for name in ["target", "node_modules", ".venv", "build"] {
                    let candidate = path.join(name);
                    if cancel.load(Ordering::SeqCst) || started.elapsed() >= SCAN_BUDGET {
                        break;
                    }
                    if !std::fs::symlink_metadata(&candidate)
                        .ok()
                        .is_some_and(|metadata| metadata.is_dir())
                    {
                        continue;
                    }
                    let Some((kind, markers)) =
                        crate::developer_artifacts::temporary_generated_evidence(&path, &candidate)
                    else {
                        continue;
                    };
                    let Some(project_identity) = crate::large_files::identity_from_path(&path)
                    else {
                        continue;
                    };
                    let marker_identities = markers
                        .iter()
                        .filter_map(|marker| {
                            crate::large_files::identity_from_path(marker)
                                .map(|identity| (marker.clone(), identity))
                        })
                        .collect::<Vec<_>>();
                    if marker_identities.len() != markers.len() {
                        continue;
                    }
                    let generated_snapshot =
                        native::snapshot_temporary_unit(environment, &root, &candidate, cancel);
                    let context = GeneratedContext {
                        project: path.clone(),
                        project_identity,
                        kind,
                        markers: marker_identities,
                    };
                    let generated_id = uuid::Uuid::new_v4().to_string();
                    let mut generated_unit = ReviewedUnit {
                        snapshot: generated_snapshot.clone(),
                        option: TemporaryRemovalOption {
                            id: generated_id.clone(),
                            mode: TemporaryRemovalMode::GeneratedSubtree,
                            path: candidate.to_string_lossy().into(),
                            allocated_bytes: generated_snapshot.allocated_bytes,
                            partial: generated_snapshot.partial,
                            blocked_reason: None,
                        },
                        usage: usage.clone(),
                        generated: Some(context),
                    };
                    generated_unit.option.blocked_reason =
                        validate_unit(environment, &generated_unit, cancel)
                            .err()
                            .or_else(|| require_usage(&generated_unit, false).err());
                    options.push(generated_unit.option.clone());
                    units.insert(generated_id, generated_unit);
                }
            }
            let item = TemporaryStorageItem {
                id,
                name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
                path: path.to_string_lossy().into(),
                logical_bytes: snapshot.logical_bytes,
                allocated_bytes: snapshot.allocated_bytes,
                newest_activity: snapshot.newest_activity,
                partial: snapshot.partial,
                physical_overlap: snapshot.physical_overlap,
                contents: snapshot.contents.clone(),
                usage,
                options,
                selected_by_default: false,
            };
            result.physical_overlap |= item.physical_overlap;
            result.observed_allocated_bytes = result
                .observed_allocated_bytes
                .saturating_add(item.allocated_bytes.unwrap_or(0));
            result.unknown_estimates += usize::from(item.allocated_bytes.is_none() || item.partial);
            result.partial |= item.partial;
            sink.emit(TemporaryStorageEvent::ItemFound { item: item.clone() });
            result.items.push(item);
        }
    }
    result
        .items
        .sort_by_key(|item| std::cmp::Reverse(item.allocated_bytes.unwrap_or(0)));
    if result.partial {
        result.notes.push("Partial or unknown sizes are qualified; they are not zero or guaranteed reclaimable bytes.".into());
    }
    if result.physical_overlap {
        result.notes.push("Hard-linked storage may overlap across temporary units. Measured allocation entries do not establish distinct storage; each selected path keeps its own operation.".into());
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
