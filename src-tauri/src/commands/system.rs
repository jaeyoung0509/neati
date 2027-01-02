//! System metrics, preferences, Keep Awake, diagnostics, and development commands.
//!
//! Thin Tauri IPC adapters. The capability gates, execution budgets, storage
//! operation gate, Docker status observation, memory leases, development-port
//! store, and settings persistence belong to
//! [`crate::services::SystemService`], so no handler decides when a mutation
//! may start or writes shared state itself. Window, tray, and version commands
//! stay here: they are the desktop shell's own surface, not application use
//! cases.

use tauri::{AppHandle, Manager, State};

use super::state::DesktopState;
use crate::blocking::run_blocking;
use crate::events::notifications::TauriNotifications;
use crate::models::{
    AiToolProfileSuggestion, AwakeBehavior, AwakeState, BatteryMetrics, CpuMetrics, DashboardRoute,
    DevelopmentListener, DiagnosticsSnapshot, DiskVolume, DockerStatus, LaunchAtLogin,
    LidWorkState, LocalModelInventory, MemoryMetrics, MemoryTerminationMode,
    MemoryTerminationResult, NeatiSettings, PlatformCapabilities, PlatformContext,
    ReleaseDevelopmentListenerResult, ReleaseMode, SelectedApplication, UpdateCheck,
};

#[tauri::command]
#[specta::specta]
pub async fn get_memory_metrics(state: State<'_, DesktopState>) -> Result<MemoryMetrics, String> {
    state.system.memory_metrics().await
}

/// The system-wide CPU share, with the state that says how current it is.
#[tauri::command]
#[specta::specta]
pub async fn get_cpu_metrics(state: State<'_, DesktopState>) -> Result<CpuMetrics, String> {
    state.system.cpu_metrics().await
}

/// The machine's battery, including the machines that have none.
#[tauri::command]
#[specta::specta]
pub async fn get_battery_metrics(state: State<'_, DesktopState>) -> Result<BatteryMetrics, String> {
    state.system.battery_metrics().await
}

/// Whether this Mac would work on with its lid closed, and why not (#640).
#[tauri::command]
#[specta::specta]
pub async fn get_lid_work(state: State<'_, DesktopState>) -> Result<LidWorkState, String> {
    let lid_work = state.lid_work.clone();
    run_blocking(move || Ok(lid_work.look()), "Lid work").await
}

#[tauri::command]
#[specta::specta]
pub async fn terminate_memory_group(
    lease_id: String,
    mode: MemoryTerminationMode,
    state: State<'_, DesktopState>,
) -> Result<MemoryTerminationResult, String> {
    state.system.terminate_memory_group(&lease_id, mode).await
}

#[tauri::command]
#[specta::specta]
pub async fn pick_keep_awake_application() -> Result<Option<SelectedApplication>, String> {
    run_blocking(
        crate::power::ApplicationPicker::pick,
        "Keep Awake application picker worker panicked",
    )
    .await
}

/// The apps that are open right now, as choices for Keep awake (#640).
#[tauri::command]
#[specta::specta]
pub async fn list_open_applications(
    state: State<'_, DesktopState>,
) -> Result<Vec<SelectedApplication>, String> {
    state.system.open_applications().await
}

#[tauri::command]
#[specta::specta]
pub async fn get_disk_volumes(state: State<'_, DesktopState>) -> Result<Vec<DiskVolume>, String> {
    state.system.disk_volumes().await
}

#[tauri::command]
#[specta::specta]
pub async fn open_storage_settings() -> Result<(), String> {
    run_blocking(
        || {
            use neati_platform::SystemActionProvider;
            neati_platform::NativeSystemActions::new().open_storage_settings()
        },
        "Storage settings worker panicked",
    )
    .await
}

/// Opens macOS's Privacy & Security > Full Disk Access pane. This is kept
/// separate from storage settings because the latter cannot grant the
/// permission needed to inspect protected containers.
#[tauri::command]
#[specta::specta]
pub async fn open_full_disk_access_settings() -> Result<(), String> {
    run_blocking(
        || {
            use neati_platform::SystemActionProvider;
            neati_platform::NativeSystemActions::new().open_full_disk_access_settings()
        },
        "Full Disk Access settings worker panicked",
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn get_docker_status(state: State<'_, DesktopState>) -> Result<DockerStatus, String> {
    state.system.docker_status().await
}

#[tauri::command]
#[specta::specta]
pub async fn prune_docker_target(
    signature_id: String,
    state: State<'_, DesktopState>,
) -> Result<u64, String> {
    state.system.prune_docker_target(&signature_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn get_local_models(
    state: State<'_, DesktopState>,
) -> Result<LocalModelInventory, String> {
    state.system.local_models().await
}

#[tauri::command]
#[specta::specta]
/// Deletes one local model and reports the bytes it reclaimed.
/// `None` means the model was deleted but the reclaimed amount could not be
/// measured completely; the interface must not present that as a number.
pub async fn delete_local_model(
    model_id: String,
    state: State<'_, DesktopState>,
) -> Result<crate::ipc_numeric::IpcOptionalU64, String> {
    state.system.delete_local_model(&model_id).await
}

#[tauri::command]
#[specta::specta]
pub fn get_awake_state(state: State<'_, DesktopState>) -> Result<AwakeState, String> {
    Ok(AwakeState {
        lid_ready: state.lid_work.is_ready(),
        ..state.system.awake_state()
    })
}

#[tauri::command]
#[specta::specta]
pub async fn set_manual_awake(
    duration_secs: Option<u64>,
    behavior: AwakeBehavior,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    state.system.set_manual_awake(duration_secs, behavior).await
}

#[tauri::command]
#[specta::specta]
pub async fn disable_manual_awake(state: State<'_, DesktopState>) -> Result<(), String> {
    state.system.disable_manual_awake().await
}

#[tauri::command]
#[specta::specta]
pub fn get_settings(state: State<'_, DesktopState>) -> Result<NeatiSettings, String> {
    state.system.settings()
}

#[tauri::command]
#[specta::specta]
pub async fn save_settings(
    settings: NeatiSettings,
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    let config_dir = app_handle
        .path()
        .app_config_dir()
        .map_err(|error| error.to_string())?;
    let notifications = TauriNotifications::new(app_handle);
    state
        .system
        .save_settings(&config_dir, settings, &notifications)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn show_in_file_manager(
    path: String,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    state.system.reveal_path(&path).await
}

/// Opens the dashboard, optionally on a named destination.
///
/// The destination is stored before the window is asked for and pulled by the
/// window when it mounts, so a request can never race the webview load. A
/// `None` route leaves whatever destination is already pending untouched: the
/// caller that names none is asking only for the window.
#[tauri::command]
#[specta::specta]
pub fn open_dashboard_window(
    app_handle: AppHandle,
    route: Option<DashboardRoute>,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    open_dashboard_window_for_runtime(app_handle, route, state)
}

fn open_dashboard_window_for_runtime<R: tauri::Runtime>(
    app_handle: AppHandle<R>,
    route: Option<DashboardRoute>,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    if let Some(route) = route {
        state.set_pending_navigation(route);
    }
    crate::show_main_window(&app_handle).map_err(|error| error.to_string())?;
    crate::events::navigation::notify(&app_handle);
    Ok(())
}

/// The destination the dashboard must open on, consumed exactly once.
///
/// Only the main window is granted this: the quick panel asks the dashboard to
/// open and must never consume a destination the shell meant for it.
#[tauri::command]
#[specta::specta]
pub fn take_pending_navigation(state: State<'_, DesktopState>) -> Option<DashboardRoute> {
    state.take_pending_navigation()
}

/// The main window says when its Clean starts and ends, so closing the window
/// in between hides it instead of ending the run (#633).
#[tauri::command]
#[specta::specta]
pub fn set_main_window_working(working: bool, work: State<'_, crate::MainWindowWork>) {
    work.set(working);
}

/// Home folders that look like another AI tool profile. Suggestions only.
#[tauri::command]
#[specta::specta]
pub async fn suggest_ai_tool_profiles(
    state: State<'_, DesktopState>,
) -> Result<Vec<AiToolProfileSuggestion>, String> {
    state.system.suggest_ai_tool_profiles().await
}

/// The configuration folder of another account, chosen in the system dialog.
#[tauri::command]
#[specta::specta]
pub async fn pick_ai_tool_profile(
    state: State<'_, DesktopState>,
) -> Result<Option<String>, String> {
    state.system.pick_ai_tool_profile().await
}

/// Where `neati` resolves and which agents have the skill installed (#500).
#[tauri::command]
#[specta::specta]
pub async fn get_command_line_status(
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::CommandLineStatus, String> {
    let command_line = ports.command_line.clone();
    run_blocking(move || Ok(command_line.status()), "command-line status").await
}

/// Installs the bundled agent skill for one agent; never replaces a file
/// neati did not write (#500).
#[tauri::command]
#[specta::specta]
pub async fn install_agent_skill(
    target: crate::models::AgentSkillTarget,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::AgentSkillInstall, String> {
    let command_line = ports.command_line.clone();
    run_blocking(
        move || command_line.install_skill(target),
        "agent skill install",
    )
    .await
}

/// Whether this installed copy starts at login, read from the system.
#[tauri::command]
#[specta::specta]
pub async fn get_launch_at_login(state: State<'_, DesktopState>) -> Result<LaunchAtLogin, String> {
    let login_item = state.login_item.clone();
    run_blocking(move || Ok(login_item.status()), "launch-at-login status").await
}

/// Registers or removes the login item and returns what the system now holds.
#[tauri::command]
#[specta::specta]
pub async fn set_launch_at_login(
    state: State<'_, DesktopState>,
    enabled: bool,
) -> Result<LaunchAtLogin, String> {
    let login_item = state.login_item.clone();
    run_blocking(move || login_item.set(enabled), "launch-at-login change").await
}

/// Reads the signed release manifest. Started by the person, or once at launch
/// when they opted in; never on a timer.
#[tauri::command]
#[specta::specta]
pub async fn check_for_update(
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<UpdateCheck, String> {
    Ok(state.updates.check(&app_handle).await)
}

/// Installs the update the last check found and restarts neati. The webview
/// names only the version it showed; the URL and signature never leave Rust.
#[tauri::command]
#[specta::specta]
pub async fn install_update(
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
    version: String,
) -> Result<(), String> {
    state.updates.install(&app_handle, &version).await
}

#[tauri::command]
#[specta::specta]
pub fn get_platform_capabilities(state: State<'_, DesktopState>) -> PlatformCapabilities {
    state.system.capabilities()
}

/// Platform vocabulary and locations the interface renders.
///
/// Copy such as "Move to Trash", "menu bar", or a log directory literal is only
/// true on one platform; the frontend asks for it instead of hardcoding it.
/// Runs the `--doctor` self-check against the running environment.
///
/// The command line and the interface execute the same assertions: a user who
/// cannot open a terminal can still see which invariant failed.
#[tauri::command]
#[specta::specta]
pub async fn run_environment_self_check(
    state: State<'_, DesktopState>,
) -> Result<crate::diagnostics::doctor::EnvironmentReport, String> {
    state.system.environment_self_check().await
}

#[tauri::command]
#[specta::specta]
pub fn get_platform_context() -> PlatformContext {
    PlatformContext::current(crate::diagnostics::log_directory_display())
}

#[tauri::command]
#[specta::specta]
pub async fn get_diagnostics(
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<DiagnosticsSnapshot, String> {
    let config_dir = app_handle
        .path()
        .app_config_dir()
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    state.system.diagnostics(&config_dir).await
}

#[tauri::command]
#[specta::specta]
pub async fn open_logs_folder() -> Result<(), String> {
    run_blocking(
        crate::diagnostics::open_logs_folder,
        "Logs folder worker panicked",
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn list_development_listeners(
    state: State<'_, DesktopState>,
) -> Result<Vec<DevelopmentListener>, String> {
    state.system.development_listeners().await
}

#[tauri::command]
#[specta::specta]
pub async fn release_development_listener(
    id: String,
    mode: ReleaseMode,
    state: State<'_, DesktopState>,
) -> Result<ReleaseDevelopmentListenerResult, String> {
    state.system.release_development_listener(&id, mode).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The destination is stored before the window is asked for, so the page
    /// that mounts later can pull it. A mock application cannot create the
    /// window, which is exactly the ordering this asserts: the store happened
    /// even though the window step failed.
    #[test]
    fn opening_the_dashboard_stores_the_destination_the_window_pulls() {
        let app = tauri::test::mock_builder()
            .manage(crate::composition::desktop_state(
                std::sync::Arc::new(neati_platform::PlatformEnvironment::native()),
                crate::docker::adapter::ContainerHost::unstated(),
            ))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("the mock application builds");

        let opened = open_dashboard_window_for_runtime(
            app.handle().clone(),
            Some(DashboardRoute::Settings),
            app.state::<DesktopState>(),
        );

        assert_eq!(
            app.state::<DesktopState>().take_pending_navigation(),
            Some(DashboardRoute::Settings),
            "the destination must be stored before the window is asked for ({opened:?})"
        );
        assert_eq!(
            take_pending_navigation(app.state::<DesktopState>()),
            None,
            "the destination is one-shot, so the page cannot be sent to it twice"
        );
    }

    /// A caller that names no destination asks only for the window.
    #[test]
    fn opening_the_dashboard_without_a_route_keeps_the_pending_destination() {
        let app = tauri::test::mock_builder()
            .manage(crate::composition::desktop_state(
                std::sync::Arc::new(neati_platform::PlatformEnvironment::native()),
                crate::docker::adapter::ContainerHost::unstated(),
            ))
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .expect("the mock application builds");

        let named = open_dashboard_window_for_runtime(
            app.handle().clone(),
            Some(DashboardRoute::Memory),
            app.state::<DesktopState>(),
        );

        // A caller that names no destination asks only for the window. A mock
        // application cannot create one, which is why the results are not the
        // subject here: the stored destination is.
        let unnamed = open_dashboard_window_for_runtime(
            app.handle().clone(),
            None,
            app.state::<DesktopState>(),
        );

        assert_eq!(
            take_pending_navigation(app.state::<DesktopState>()),
            Some(DashboardRoute::Memory),
            "an unnamed route must not discard the destination the shell stored \
             ({named:?} / {unnamed:?})"
        );
    }
}
