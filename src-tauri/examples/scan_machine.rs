//! Explicit, read-only real-machine scan evidence. No cleanup plan or executor.
use neati_lib::cleaner::{LifecycleProviderRegistry, OwnerProviderRegistry, SysinfoProcessProbe};
use neati_lib::docker::{ContainerHost, DockerAdapter};
use neati_lib::models::{CancellationProbe, Category, CleanStrategy, ScanEvent};
use neati_lib::orbstack::OrbStackAdapter;
use neati_lib::scanner::engine::scan_gap_kind;
use neati_lib::scanner::{ScanEngine, ScanSources, SizeCalculatorMeasurement};
use neati_lib::signatures::SignatureRegistry;
use neati_platform::PlatformEnvironment;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

const SCAN_DEADLINE: Duration = Duration::from_secs(180);

struct Deadline(Instant);
impl CancellationProbe for Deadline {
    fn is_cancelled(&self) -> bool {
        self.0.elapsed() >= SCAN_DEADLINE
    }
}

struct ProviderDeadline {
    started: Instant,
    cancel: Arc<AtomicBool>,
}

impl CancellationProbe for ProviderDeadline {
    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || self.started.elapsed() >= Duration::from_secs(60)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: BTreeSet<_> = std::env::args().skip(1).collect();
    let allowed = [
        "--live-read-only",
        "--full-catalog-read-only",
        "--private-ledger",
        "--providers-read-only",
        "--providers-cancel-after-first-root",
        "--containers-read-only",
    ];
    if !args.contains("--live-read-only")
        || (args.contains("--private-ledger") && !args.contains("--full-catalog-read-only"))
        || (args.contains("--providers-cancel-after-first-root")
            && !args.contains("--providers-read-only"))
        || args
            .iter()
            .any(|argument| !allowed.contains(&argument.as_str()))
    {
        return Err(
            "usage: cargo run -p neati-desktop --example scan_machine -- --live-read-only [--full-catalog-read-only [--private-ledger]] [--providers-read-only [--providers-cancel-after-first-root]] [--containers-read-only]".into(),
        );
    }
    // This executable is its own composition root. All platform facts are
    // constructed once and passed through the ordinary catalog/scan pipeline.
    let environment = PlatformEnvironment::native();
    let embedded = SignatureRegistry::load_embedded_with(&environment)?;
    let full_catalog = args.contains("--full-catalog-read-only");
    let mut registry = if full_catalog {
        embedded.clone()
    } else {
        SignatureRegistry::new()
    };
    // Fixed filesystem-only catalog coverage: no Docker/API/provider commands.
    // Missing platform-specific signatures remain explicit in the report.
    let requested = [
        "system.developer_temp",
        "system.intensive.user_app_caches",
        "system.brave.code_cache",
        "system.brave.http_cache",
        "system.cloudkit.cache",
        "system.intensive.containers_caches",
        "system.intensive.group_containers_caches",
        "system.app_support_cache_segments",
        "system.windows.temp_known",
        "system.windows.temp_other",
        "system.windows.roaming_cache_segments",
        "system.intensive.windows_user_caches",
        "system.intensive.windows_browser_caches",
        "system.intensive.windows_packages",
        "ai.cursor.renderer_cache",
    ];
    let mut included = Vec::new();
    let mut unavailable = Vec::new();
    if full_catalog {
        included.extend(registry.all().into_iter().filter_map(|signature| {
            (signature.platforms.is_empty()
                || signature.platforms.contains(&environment.platform()))
            .then_some(signature.id.as_str())
        }));
    } else {
        for id in requested {
            if let Some(signature) = embedded.get(id).filter(|signature| {
                signature.platforms.is_empty()
                    || signature.platforms.contains(&environment.platform())
            }) {
                if !matches!(
                    signature.strategy,
                    CleanStrategy::DeleteContents
                        | CleanStrategy::DeleteDirectory
                        | CleanStrategy::DeleteStaleContents
                        | CleanStrategy::Manual
                ) {
                    return Err(format!("{id} is no longer a filesystem-only signature").into());
                }
                registry.register(signature.clone());
                included.push(id);
            } else {
                unavailable.push(id);
            }
        }
    }
    let lifecycle_providers = if full_catalog {
        LifecycleProviderRegistry::native()
    } else {
        LifecycleProviderRegistry::new(Vec::new())
    };
    let owner_providers = if full_catalog {
        OwnerProviderRegistry::native(
            Arc::new(SysinfoProcessProbe),
            Arc::new(SizeCalculatorMeasurement),
        )
    } else {
        OwnerProviderRegistry::new(Vec::new())
    };
    let scan_started = Instant::now();
    let mut event_counts = BTreeMap::<&str, usize>::new();
    let mut first_root_us = None;
    let mut first_item_us = None;
    let mut serialized_event_bytes = 0usize;
    let mut event_serialization_us = 0u128;
    let result = ScanEngine::scan(
        &ScanSources {
            registry: &registry,
            lifecycle_providers: &lifecycle_providers,
            owner_providers: &owner_providers,
            environment: &environment,
        },
        &neati_lib::models::ScanRequest {
            categories: (!full_catalog)
                .then(|| vec![Category::Ai, Category::Developer, Category::System]),
            excluded_signatures: Vec::new(),
            intensive_cleanup: true,
        },
        &Deadline(Instant::now()),
        |event| {
            let kind = match &event {
                ScanEvent::Started { .. } => "started",
                ScanEvent::CategoryStarted { .. } => "category_started",
                ScanEvent::RootStarted { .. } => {
                    first_root_us.get_or_insert_with(|| scan_started.elapsed().as_micros());
                    "root_started"
                }
                ScanEvent::ItemFound { .. } => {
                    first_item_us.get_or_insert_with(|| scan_started.elapsed().as_micros());
                    "item_found"
                }
                ScanEvent::CategoryFinished { .. } => "category_finished",
                ScanEvent::Finished { .. } => "finished",
            };
            *event_counts.entry(kind).or_default() += 1;
            // Measure the actual serialized event shapes without retaining
            // their paths or payloads. This is encoding cost, not IPC latency.
            let encoding_started = Instant::now();
            let encoded = serde_json::to_vec(&event).expect("scan events serialize");
            serialized_event_bytes += encoded.len();
            event_serialization_us += encoding_started.elapsed().as_micros();
        },
    );
    // Only aggregate counts and catalog IDs are serialized. Paths, names,
    // free-form errors, tokens, and provider output never enter this report.
    let categories: Vec<_> = result
        .categories
        .iter()
        .map(|category| {
            serde_json::json!({
                "category": category.category,
                "items": category.items.len(),
                "observed_bytes": category.total_bytes,
                "cleanable_bytes": category.cleanable_bytes,
                "skipped_entries": category.skipped_entry_count,
            })
        })
        .collect();
    let signature_results: Vec<_> = included
        .iter()
        .map(|id| {
            let items: Vec<_> = result
                .categories
                .iter()
                .flat_map(|category| &category.items)
                .filter(|item| item.signature_id == *id)
                .collect();
            serde_json::json!({
                "signature_id": id,
                "items": items.len(),
                "observed_bytes": items.iter().map(|item| item.size.observed_bytes()).sum::<u64>(),
                "cleanable_bytes": items.iter().map(|item| item.cleanable_bytes()).sum::<u64>(),
                "selected_bytes": items.iter().filter(|item| item.is_selected).map(|item| item.cleanable_bytes()).sum::<u64>(),
                "incomplete_items": items.iter().filter(|item| item.quality != neati_lib::models::ObservationQuality::Fresh).count(),
                "skipped_entries": items.iter().map(|item| item.skipped_entry_count).sum::<u64>(),
            })
        })
        .collect();
    let mut coverage_groups = BTreeMap::<(String, String, String, String), u64>::new();
    for item in result
        .categories
        .iter()
        .flat_map(|category| &category.items)
    {
        if let Some(kind) = scan_gap_kind(item) {
            let source_id = item.signature_id.clone();
            let owner = registry
                .get(&source_id)
                .map(|signature| signature.owner.trim())
                .filter(|owner| !owner.is_empty())
                .unwrap_or("unattributed")
                .to_string();
            let root = root_class(&item.path).to_string();
            let reason = serde_json::to_value(kind)?
                .as_str()
                .unwrap_or("io_error")
                .to_string();
            *coverage_groups
                .entry((owner, source_id, root, reason))
                .or_default() += 1;
        }
    }
    let coverage_groups: Vec<_> = coverage_groups.into_iter().map(|((owner, source_id, root, reason), count)| {
        serde_json::json!({ "owner": owner, "source_id": source_id, "root": root, "reason": reason, "count": count })
    }).collect();
    let provider_scan = args
        .contains("--providers-read-only")
        .then(|| {
            scan_providers(
                &embedded,
                &environment,
                args.contains("--providers-cancel-after-first-root"),
            )
        })
        .transpose()?;
    let container_scan = args
        .contains("--containers-read-only")
        .then(|| scan_containers(&environment));
    let report = serde_json::json!({
        "schema": 3,
        "version": env!("CARGO_PKG_VERSION"),
        "progress_observation": {
            "first_root_us": first_root_us,
            "first_item_us": first_item_us,
            "event_counts": event_counts,
            "serialized_event_bytes": serialized_event_bytes,
            "event_serialization_us": event_serialization_us,
        },
        "platform": environment.platform(),
        "started_at": result.started_at,
        "scope": if full_catalog { "full embedded catalog and native providers; intensive cleanup enabled; no cleanup" } else { "selected filesystem signatures; intensive observation enabled; no cleanup" },
        "included_signatures": included,
        "unavailable_signatures": unavailable,
        "metrics": result.metrics,
        "categories": categories,
        "signature_results": signature_results,
        "observed_bytes": result.total_bytes,
        "observed_lower_bound_bytes": result.total_bytes.saturating_sub(result.ambiguous_overlap_bytes),
        "overlap_uncertain_bytes": result.ambiguous_overlap_bytes,
        "retained_bytes_upper_bound": result.total_bytes.saturating_sub(result.cleanable_bytes),
        "cleanable_bytes": result.cleanable_bytes,
        "selected_bytes": result.categories.iter().flat_map(|category| &category.items).filter(|item| item.is_selected).map(|item| item.cleanable_bytes()).sum::<u64>(),
        "quality": result.quality,
        "cancelled": result.cancelled,
        "skipped_entries": result.skipped_entry_count,
        "incomplete_items": result.incomplete_item_count,
        "gaps": result.gaps,
        "coverage_groups": coverage_groups,
        "spans": result.spans,
        "private_ledger": args.contains("--private-ledger").then(|| {
            result.categories.iter().flat_map(|category| &category.items).map(|item| serde_json::json!({
                "path": item.path,
                "signature_id": item.signature_id,
                "category": item.category,
                "observed_bytes": item.size.observed_bytes(),
                "cleanable_bytes": item.cleanable_bytes(),
                "selected_bytes": if item.is_selected { item.cleanable_bytes() } else { 0 },
                "eligibility": item.disposition.eligibility,
                "eligibility_reason": item.disposition.reason,
                "quality": item.quality,
                "incomplete_reason": item.incomplete_reason,
                "skipped_entries": item.skipped_entry_count,
            })).collect::<Vec<_>>()
        }),
        "provider_scan": provider_scan,
        "container_scan": container_scan,
    });
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn root_class(path: &str) -> &'static str {
    let path = path.replace('\\', "/");
    if path.contains("/Library/Group Containers/") {
        "group_container"
    } else if path.contains("/Library/Containers/") {
        "container"
    } else if path.contains("/Library/Caches/") {
        "user_cache"
    } else if path.contains("/Library/Application Support/") {
        "application_support"
    } else {
        "other"
    }
}

fn scan_providers(
    embedded: &SignatureRegistry,
    environment: &PlatformEnvironment,
    cancel_after_first_root: bool,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    const PROVIDERS: [(&str, &str); 4] = [
        ("dev.uv.cache", "uv"),
        ("dev.pnpm.store", "pnpm"),
        ("dev.npm.cache", "npm"),
        ("dev.pip.cache", "pip3"),
    ];

    let mut registry = SignatureRegistry::new();
    for (signature_id, _) in PROVIDERS {
        let signature = embedded
            .get(signature_id)
            .ok_or_else(|| format!("missing provider signature {signature_id}"))?;
        if signature.strategy != CleanStrategy::ExternalCommand {
            return Err(format!("{signature_id} is no longer a provider signature").into());
        }
        registry.register(signature.clone());
    }

    let mut root_events = BTreeMap::<String, u64>::new();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancellation = ProviderDeadline {
        started: Instant::now(),
        cancel: Arc::clone(&cancel),
    };
    let result = ScanEngine::scan(
        &ScanSources {
            registry: &registry,
            lifecycle_providers: &LifecycleProviderRegistry::new(Vec::new()),
            owner_providers: &OwnerProviderRegistry::new(Vec::new()),
            environment,
        },
        &neati_lib::models::ScanRequest {
            categories: Some(vec![Category::Developer]),
            excluded_signatures: Vec::new(),
            intensive_cleanup: false,
        },
        &cancellation,
        |event| {
            if let ScanEvent::RootStarted { signature_id, .. } = event {
                *root_events.entry(signature_id).or_default() += 1;
                if cancel_after_first_root {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
        },
    );

    let providers: Vec<_> = PROVIDERS
        .iter()
        .map(|(signature_id, executable)| {
            let items: Vec<_> = result
                .categories
                .iter()
                .flat_map(|category| &category.items)
                .filter(|item| item.signature_id == *signature_id)
                .collect();
            serde_json::json!({
                "signature_id": signature_id,
                "tool_detected": neati_lib::tooling::resolve_with(executable, environment).is_some(),
                "root_events": root_events.get(*signature_id).copied().unwrap_or_default(),
                "items": items.len(),
                "observed_bytes": items.iter().map(|item| item.size.observed_bytes()).sum::<u64>(),
                "cleanable_bytes": items.iter().map(|item| item.cleanable_bytes()).sum::<u64>(),
                "quality": items.first().map(|item| item.quality),
            })
        })
        .collect();

    Ok(serde_json::json!({
        "scope": "fixed-argument cache-directory discovery and measurement; no prune command",
        "cancellation_trigger": cancel_after_first_root.then_some("after_first_root_started"),
        "providers": providers,
        "metrics": result.metrics,
        "quality": result.quality,
        "gaps": result.gaps,
        "cancelled": result.cancelled,
        "skipped_entries": result.skipped_entry_count,
        "incomplete_items": result.incomplete_item_count,
    }))
}

fn scan_containers(environment: &PlatformEnvironment) -> serde_json::Value {
    let docker_host = std::env::var("DOCKER_HOST").ok();
    let host_was_stated = docker_host
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty());
    let status = DockerAdapter::get_status(environment, &ContainerHost::from_value(docker_host));
    let overview = status.overview.as_ref().map(|overview| {
        serde_json::json!({
            "images": overview.images,
            "containers": overview.containers,
            "volumes": overview.volumes,
            "build_cache": overview.build_cache,
            "total_bytes": overview.total_bytes,
            "total_reclaimable_bytes": overview.total_reclaimable_bytes,
            "safe_cleanable_bytes": overview.safe_cleanable_bytes,
        })
    });
    let orbstack_items = OrbStackAdapter::scan_items(environment);

    serde_json::json!({
        "scope": "fixed-argument runtime inspection and local metadata; no prune or delete command",
        "docker": {
            "host_was_stated": host_was_stated,
            "cli_available": status.is_available,
            "daemon_running": status.is_running,
            "overview": overview,
            "image_count": status.images.len(),
            "container_count": status.containers.len(),
            "volume_count": status.volumes.len(),
        },
        "orbstack": {
            "items": orbstack_items.len(),
            "observed_bytes": orbstack_items.iter().map(|item| item.size.observed_bytes()).sum::<u64>(),
            "cleanable_bytes": orbstack_items.iter().map(|item| item.cleanable_bytes()).sum::<u64>(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::root_class;

    #[test]
    fn coverage_root_classes_never_echo_private_path_components() {
        assert_eq!(
            root_class("/Users/secret/Library/Group Containers/group.secret/Library/Caches"),
            "group_container"
        );
        assert_eq!(
            root_class("/Users/secret/Library/Containers/com.secret/Data/Library/Caches"),
            "container"
        );
        assert_eq!(
            root_class("/Users/secret/Library/Caches/secret"),
            "user_cache"
        );
        assert_eq!(root_class("C:\\Users\\secret\\AppData\\Local"), "other");
    }
}
