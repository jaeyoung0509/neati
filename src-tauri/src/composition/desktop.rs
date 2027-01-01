//! Wiring the desktop object graph.

use std::sync::{Arc, Mutex};

use neati_platform::PlatformCapabilitiesProvider;

use crate::ai_control_center::state::AiControlCenterState;
use crate::ai_providers::CredentialStore;
use crate::commands::DesktopState;
use crate::docker::adapter::ContainerHost;
use crate::execution_budget::ExecutionBudgets;
use crate::models::NeatiSettings;
use crate::operation_gate::StorageOperationGate;
use crate::power::KeepAwakeManager;
use crate::services::{
    AiService, AiServiceDeps, CleanupService, CleanupServiceDeps, DockerStatusCache,
    LoginItemService, SettingsAuthority, StorageService, SystemService, SystemServiceDeps,
    UpdateService,
};
use crate::signatures::SignatureRegistry;

/// Builds the process-wide state from the two facts the shell observes: the
/// environment every component is described by and the container host.
///
/// Construction lives here rather than inline in `run()` so a test can build
/// the same state from a simulated environment and exercise the commands'
/// dependencies (the environment self-check, the metrics handles, the shared
/// caches) without a Tauri app handle.
pub fn desktop_state(
    environment: Arc<neati_platform::PlatformEnvironment>,
    container_host: ContainerHost,
) -> DesktopState {
    // The catalog is loaded against the same description every other component
    // receives, instead of building a second, unrelated native environment.
    let (registry, registry_load_error) =
        SignatureRegistry::load_or_default(&environment, SignatureRegistry::load_embedded_with);
    desktop_state_with_catalog(environment, container_host, registry, registry_load_error)
}

/// Builds the state around a catalog the caller already loaded.
///
/// [`desktop_state`] delegates here after loading the embedded catalog; the
/// seam exists so a test can assert that a catalog which failed to load
/// refuses a scan instead of reporting an empty, healthy-looking one.
pub fn desktop_state_with_catalog(
    environment: Arc<neati_platform::PlatformEnvironment>,
    container_host: ContainerHost,
    registry: SignatureRegistry,
    registry_load_error: Option<String>,
) -> DesktopState {
    let registry = Arc::new(registry);
    let settings = Arc::new(SettingsAuthority::new(NeatiSettings::default()));

    let awake_manager = Arc::new(KeepAwakeManager::new());
    awake_manager.set_session_validator({
        let environment = environment.clone();
        move || crate::agent_activity::has_active_verified_session(&environment)
    });

    let runtime_metrics = Arc::new(crate::runtime_metrics::RuntimeMetrics::new());
    let operation_gate = StorageOperationGate::default();
    let budgets = Arc::new(ExecutionBudgets::new());

    let memory_sampler = Arc::new(crate::metrics::MemorySampler::new());
    let memory_termination_store =
        Arc::new(Mutex::new(crate::metrics::MemoryTerminationStore::default()));
    // The CPU sampler owns its own counters. It is built here rather than
    // inside the service so the observation interval it keeps between two
    // reads survives across every command that asks for it.
    let cpu_sampler = Arc::new(crate::metrics::CpuSampler::new());
    let heat_sampler = Arc::new(crate::metrics::HeatSampler::new());
    let battery_provider: Arc<dyn crate::power::BatteryProvider> =
        Arc::new(crate::power::SystemBatteryProvider::new());
    let lid_work = Arc::new(crate::lid_work::LidWork::new(
        Box::new(crate::lid_work::native::NativeLidWorkSenses::new(
            environment.clone(),
            awake_manager.clone(),
            battery_provider.clone(),
            heat_sampler.clone(),
        )),
        Box::new(crate::lid_work::native::NativeLidSleep::new(
            std::env::current_exe().ok(),
        )),
        settings.clone(),
    ));
    let dev_port_store = Arc::new(Mutex::new(crate::dev_ports::DevelopmentPortStore::default()));
    let docker_status = Arc::new(DockerStatusCache::new());

    let platform_capabilities: Arc<dyn PlatformCapabilitiesProvider> =
        Arc::new(neati_platform::NativePlatformCapabilities::new(
            environment.clone(),
            // The container answer is asked exactly once, where the CLI
            // resolution lives, and the capability snapshot reports it.
            Arc::new(crate::docker::container_cli_detected),
        ));

    // The reviewed-storage workflows own their gate, budgets, inventories,
    // plan store, and the removal executor, so a handler never orchestrates
    // them. The executor is not kept separately: the raw port stays inside the
    // service.
    let removal_backend: Arc<dyn neati_platform::RemovalBackend> =
        Arc::new(neati_platform::NativeRemovalBackend);
    let removal_executor = Arc::new(crate::removal_manager::RemovalExecutor::new(
        removal_backend.clone(),
    ));
    let storage_service = Arc::new(
        StorageService::new(
            operation_gate.clone(),
            budgets.clone(),
            environment.clone(),
            removal_executor,
            Arc::new(neati_platform::NativeSystemActions::new()),
            platform_capabilities.clone(),
        )
        .with_temporary_review(removal_backend.clone())
        .with_settings(settings.clone())
        .with_quit_dependencies(memory_sampler.clone(), memory_termination_store.clone()),
    );

    // The reviewed lifecycle providers are built once here and shared by the
    // scan (which probes for candidates) and the executor (which performs the
    // reviewed action), so the two cannot disagree about which exist.
    let lifecycle_providers = Arc::new(crate::cleaner::LifecycleProviderRegistry::native());
    // The owner-scoped providers are built once, from the same description
    // every other component receives, and injected into the services that scan
    // and execute. Their ports are the components that already own those facts:
    // the process table and the allocated-size measurement.
    let owner_providers = Arc::new(crate::cleaner::OwnerProviderRegistry::native(
        Arc::new(crate::cleaner::SysinfoProcessProbe),
        Arc::new(crate::scanner::SizeCalculatorMeasurement),
    ));

    let scan_service = Arc::new(crate::services::ScanService::new(
        registry.clone(),
        lifecycle_providers.clone(),
        owner_providers.clone(),
        environment.clone(),
    ));
    let plan_store = Arc::new(crate::services::PlanStore::new(
        crate::services::PlanLifecycle::cleanup(),
    ));
    let scan_store = Arc::new(crate::services::ScanStore::new());
    let cleanup_service = Arc::new(
        CleanupService::new(CleanupServiceDeps {
            scan_service,
            plan_store,
            scan_store,
            operation_gate: operation_gate.clone(),
            budgets: budgets.clone(),
            environment: environment.clone(),
            registry: registry.clone(),
            docker_status_cache: docker_status.clone(),
            lifecycle_providers: lifecycle_providers.clone(),
            owner_providers: owner_providers.clone(),
            platform_capabilities: platform_capabilities.clone(),
        })
        .with_quit_dependencies(memory_sampler.clone(), memory_termination_store.clone()),
    );

    // The AI surfaces share one single-flight, cache, and generation set with
    // the background runtime, so a foreground refresh and a background tick
    // cannot publish differently configured results.
    let credentials: Arc<dyn CredentialStore> =
        Arc::new(crate::ai_providers::OsCredentialStore::default());
    let ai_collection_service = Arc::new(crate::ai_providers::ProviderCollectionService::new(
        environment.clone(),
    ));
    let usage = crate::ai_snapshots::UsageSnapshots::new(runtime_metrics.clone());
    let activity = crate::ai_snapshots::ActivitySnapshots::new(runtime_metrics.clone());
    let ai_control_state = Arc::new(Mutex::new(AiControlCenterState::default()));
    let ai_control_runtime = Arc::new(crate::ai_control_center::runtime::AiControlRuntime::new(
        memory_sampler.clone(),
        dev_port_store.clone(),
        environment.clone(),
        activity.clone(),
        ai_control_state.clone(),
        awake_manager.clone(),
        settings.clone(),
    ));

    let ai_service = Arc::new(AiService::new(AiServiceDeps {
        environment: environment.clone(),
        platform_capabilities: platform_capabilities.clone(),
        settings: settings.clone(),
        credentials,
        collection: ai_collection_service,
        usage,
        activity,
        control_state: ai_control_state,
        runtime: ai_control_runtime,
        runtime_metrics,
        budgets: budgets.clone(),
        memory_sampler: memory_sampler.clone(),
        dev_ports: dev_port_store.clone(),
        awake: awake_manager.clone(),
        storage: storage_service.clone(),
    }));

    // A settings save is one use case that spans domains: the AI caches are
    // keyed to preferences the system service persists, so the AI service is
    // the reaction the persistence path reports to.
    let system_service = Arc::new(
        SystemService::new(SystemServiceDeps {
            environment: environment.clone(),
            container_host,
            platform_capabilities: platform_capabilities.clone(),
            operation_gate: operation_gate.clone(),
            budgets: budgets.clone(),
            memory_sampler,
            memory_leases: memory_termination_store,
            cpu_sampler,
            heat_sampler,
            battery_provider,
            awake: awake_manager,
            docker_status,
            dev_ports: dev_port_store,
            settings: settings.clone(),
            settings_reaction: ai_service.clone(),
        })
        .with_signature_registry(registry.clone()),
    );

    // The running executable is a process fact observed here, once, like the
    // environment itself; the service never asks the OS where it lives.
    let login_item = Arc::new(LoginItemService::new(
        &environment,
        std::env::current_exe().ok(),
    ));

    let app_updates = Arc::new(crate::services::app_updates::AppUpdates::new(
        environment.clone(),
        Arc::new(crate::app_updates::web::NativePublicWeb::default()),
        Arc::new(crate::app_updates::homebrew::NativeHomebrew::new(
            environment.clone(),
        )),
        Arc::new(crate::services::app_updates::NativeAppHost),
    ));
    #[cfg(target_os = "macos")]
    let identical_files = Arc::new(crate::services::identical_files::IdenticalFiles::new(
        environment.clone(),
        settings.clone(),
        Arc::new(neati_platform::open_files::NativeOpenFileProbe),
        operation_gate.clone(),
        budgets.clone(),
    ));
    #[cfg(not(target_os = "macos"))]
    let identical_files = Arc::new(crate::services::identical_files::IdenticalFiles);
    let disk_map = Arc::new(crate::services::disk_map::DiskMapService::new(
        environment.clone(),
        Arc::new(neati_platform::NativeSystemActions::new()),
        operation_gate.clone(),
        budgets.clone(),
    ));
    let developer_tools = Arc::new(crate::services::developer_tools::DeveloperTools::new(
        environment.clone(),
        settings.clone(),
        Arc::new(crate::developer_tools::homebrew::NativeFormulae::new(
            environment.clone(),
        )),
        Arc::new(crate::developer_tools::rustup::NativeRustup::new(
            environment.clone(),
        )),
    ));
    let claude_versions = Arc::new(crate::services::claude_versions::ClaudeVersions::new(
        environment.clone(),
        Arc::new(neati_platform::open_files::NativeOpenFileProbe),
        removal_backend.clone(),
        operation_gate.clone(),
    ));
    let startup_items = Arc::new(crate::services::startup_items::StartupItems::new(
        environment.clone(),
        Arc::new(crate::startup_items::launchd::NativeLaunchControl::new(
            environment.current_user_id(),
        )),
        Arc::new(crate::startup_items::signer::NativeProgramSigner),
        removal_backend.clone(),
    ));

    let agent_waits = Arc::new(crate::services::agent_waits::AgentWaits::new(
        environment.clone(),
        platform_capabilities,
        settings.clone(),
        std::env::current_exe().ok(),
    ));

    let worktrees = Arc::new(crate::services::WorktreeService::new(
        environment.clone(),
        settings.clone(),
        operation_gate,
        budgets,
    ));

    DesktopState {
        environment,
        registry,
        registry_load_error,
        settings,
        cleanup: cleanup_service,
        storage: storage_service,
        worktrees,
        ai: ai_service,
        agent_waits,
        system: system_service,
        lid_work,
        updates: Arc::new(UpdateService::new()),
        app_updates,
        identical_files,
        disk_map,
        claude_versions,
        developer_tools,
        startup_items,
        login_item,
        pending_navigation: Mutex::new(None),
    }
}
