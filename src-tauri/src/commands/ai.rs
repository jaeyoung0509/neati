//! AI usage, agent activity, and AI Control Center command handlers.
//!
//! Thin Tauri IPC adapters: decode the request, hand the desktop adapters to
//! one application use case, and map the typed result. The caches,
//! single-flight collections, Control Center state, audit store, and provider
//! credential flows belong to [`crate::services::AiService`], so no handler
//! locks a cache or invalidates a snapshot for itself.

use std::path::PathBuf;
use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use super::state::DesktopState;
use crate::blocking::run_blocking;
use crate::events::ai::TauriProviderUsageProgress;
use crate::events::notifications::TauriNotifications;
use crate::models::{
    AgentActivitySnapshot, AgentIntegrationInfo, AgentIntegrationResult, AgentQuickSummary,
    AgentWait, AiControlCenterSnapshot, AiControlPreferences, AiProviderUsage, AiUsageSnapshot,
    RecommendationPreview,
};
use crate::services::progress::ProviderUsageSink;

/// The directory the desktop shell persists settings and audit entries in.
///
/// Resolving it here keeps the application services free of the Tauri path
/// API, which is what lets them be exercised without a runtime.
fn app_config_dir(app_handle: &AppHandle) -> Result<PathBuf, String> {
    app_handle
        .path()
        .app_config_dir()
        .map_err(|error| error.to_string())
}

#[tauri::command]
#[specta::specta]
pub async fn get_ai_usage(
    on_event: Channel<AiProviderUsage>,
    force: Option<bool>,
    state: State<'_, DesktopState>,
) -> Result<AiUsageSnapshot, String> {
    let progress: Arc<dyn ProviderUsageSink> = Arc::new(TauriProviderUsageProgress::new(on_event));
    state
        .ai
        .usage_snapshot(force.unwrap_or(false), progress)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn get_project_context(
    force: Option<bool>,
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<AgentActivitySnapshot, String> {
    let notifications = Arc::new(TauriNotifications::new(app_handle));
    state
        .ai
        .project_context(force.unwrap_or(false), notifications)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn open_project_in_terminal(
    project_id: String,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    state.ai.open_project_in_terminal(&project_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn request_stop_agent_session(
    session_id: String,
    lease_id: String,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    state.ai.stop_agent_session(&session_id, &lease_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn get_agent_integrations(
    state: State<'_, DesktopState>,
) -> Result<Vec<AgentIntegrationInfo>, String> {
    let waits = state.agent_waits.clone();
    run_blocking(
        move || waits.integrations(),
        "Agent integration worker panicked",
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn setup_agent_integration(
    tool_id: String,
    state: State<'_, DesktopState>,
) -> Result<AgentIntegrationResult, String> {
    let waits = state.agent_waits.clone();
    run_blocking(
        move || waits.connect(&tool_id),
        "Agent integration worker panicked",
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn remove_agent_integration(
    tool_id: String,
    state: State<'_, DesktopState>,
) -> Result<AgentIntegrationResult, String> {
    let waits = state.agent_waits.clone();
    run_blocking(
        move || waits.disconnect(&tool_id),
        "Agent integration worker panicked",
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn get_agent_quick_summary(
    state: State<'_, DesktopState>,
) -> Result<Option<AgentQuickSummary>, String> {
    state.ai.agent_quick_summary().await
}

#[tauri::command]
#[specta::specta]
pub async fn get_agent_waits(state: State<'_, DesktopState>) -> Result<Vec<AgentWait>, String> {
    let waits = state.agent_waits.clone();
    run_blocking(move || Ok(waits.current()), "Agent wait worker panicked").await
}

#[tauri::command]
#[specta::specta]
pub async fn show_agent_wait(
    wait_id: String,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    let waits = state.agent_waits.clone();
    run_blocking(move || waits.show(&wait_id), "Agent wait worker panicked").await
}

#[tauri::command]
#[specta::specta]
pub async fn get_ai_control_center(
    force: Option<bool>,
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<AiControlCenterSnapshot, String> {
    let config_dir = app_config_dir(&app_handle)?;
    state
        .ai
        .control_center(force.unwrap_or(false), &config_dir)
        .await
}

#[tauri::command]
#[specta::specta]
pub fn get_ai_runtime_health(
    state: State<'_, DesktopState>,
) -> crate::runtime_health::BackgroundLoopHealth {
    state.ai.control_runtime_health()
}

#[tauri::command]
#[specta::specta]
pub async fn save_ai_control_preferences(
    preferences: AiControlPreferences,
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    let config_dir = app_config_dir(&app_handle)?;
    let notifications = Arc::new(TauriNotifications::new(app_handle));
    state
        .ai
        .save_control_preferences(preferences, &config_dir, notifications)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn run_ai_safety_scan(
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<crate::models::SafetySnapshot, String> {
    let config_dir = app_config_dir(&app_handle)?;
    state.ai.run_safety_scan(&config_dir).await
}

#[tauri::command]
#[specta::specta]
pub async fn dismiss_ai_safety_finding(
    finding_id: String,
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    let config_dir = app_config_dir(&app_handle)?;
    state
        .ai
        .dismiss_safety_finding(&finding_id, &config_dir)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn preview_ai_recommendation(
    recommendation_id: String,
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<RecommendationPreview, String> {
    let config_dir = app_config_dir(&app_handle)?;
    state
        .ai
        .preview_recommendation(&recommendation_id, &config_dir)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn consume_ai_recommendation_preview(
    preview_id: String,
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<RecommendationPreview, String> {
    let config_dir = app_config_dir(&app_handle)?;
    state
        .ai
        .consume_recommendation_preview(&preview_id, &config_dir)
        .await
}

#[tauri::command]
#[specta::specta]
pub async fn get_ai_control_git_diff(
    project_id: String,
    app_handle: AppHandle,
    state: State<'_, DesktopState>,
) -> Result<String, String> {
    let config_dir = app_config_dir(&app_handle)?;
    state.ai.control_git_diff(&project_id, &config_dir).await
}

#[tauri::command]
#[specta::specta]
pub async fn connect_openrouter_oauth(state: State<'_, DesktopState>) -> Result<(), String> {
    state.ai.connect_openrouter().await
}

#[tauri::command]
#[specta::specta]
pub async fn delete_ai_provider_credential(
    provider: crate::models::ProviderId,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    state.ai.delete_provider_credential(provider).await
}

#[tauri::command]
#[specta::specta]
pub fn get_ai_provider_descriptors() -> Vec<crate::ai_providers::ProviderDescriptor> {
    crate::ai_providers::ProviderRegistry::all()
}

// ---------------------------------------------------------------------------
// Agent sessions (#508, #509). Each handler forwards to the window's session
// desk; paths come from system dialogs the desk opens, never from the window.

/// The read-only session inventory, grouped by project.
#[tauri::command]
#[specta::specta]
pub async fn get_agent_sessions(
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::AgentSessionInventory, String> {
    ports.session_desk.inventory().await
}

/// Resolves the chosen sessions and counts likely secrets. Writes nothing.
#[tauri::command]
#[specta::specta]
pub async fn prepare_session_export(
    keys: Vec<String>,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::SessionExportPreview, String> {
    ports.session_desk.prepare_export(keys).await
}

/// Asks where to save and writes the held export. `null` when the dialog was
/// closed.
#[tauri::command]
#[specta::specta]
pub async fn export_session_bundle(
    preview_id: uuid::Uuid,
    allow_secrets: bool,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<Option<crate::models::SessionExportOutcome>, String> {
    ports.session_desk.export(preview_id, allow_secrets).await
}

/// Asks for a bundle and verifies it. `null` when the dialog was closed.
#[tauri::command]
#[specta::specta]
pub async fn open_session_bundle(
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<Option<crate::models::SessionBundlePreview>, String> {
    ports.session_desk.open_bundle().await
}

/// A project folder on this Mac, chosen in the system dialog, for a remap.
#[tauri::command]
#[specta::specta]
pub async fn pick_session_project_folder(
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<Option<String>, String> {
    ports.session_desk.pick_project_folder().await
}

/// Imports the held bundle; existing files are kept, never replaced.
#[tauri::command]
#[specta::specta]
pub async fn import_session_bundle(
    preview_id: uuid::Uuid,
    remaps: Vec<crate::models::SessionRemap>,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::SessionImportOutcome, String> {
    ports.session_desk.import(preview_id, remaps).await
}

/// Copies the chosen sessions into neati's own folder. The tools' files stay
/// as they are (#588).
#[tauri::command]
#[specta::specta]
pub async fn keep_agent_sessions(
    keys: Vec<String>,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::SessionKeepOutcome, String> {
    ports.session_desk.keep(keys).await
}

/// Verifies a kept copy and holds it for the ordinary import.
#[tauri::command]
#[specta::specta]
pub async fn open_kept_session(
    id: String,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::SessionBundlePreview, String> {
    ports.session_desk.open_kept(&id).await
}

/// Checks one named conversation and holds it for one confirmed deletion.
#[tauri::command]
#[specta::specta]
pub async fn prepare_agent_session_delete(
    key: String,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::SessionDeletePreview, String> {
    ports.session_desk.prepare_delete(key).await
}

/// Permanently deletes exactly the held conversation, once.
#[tauri::command]
#[specta::specta]
pub async fn delete_agent_session(
    preview_id: uuid::Uuid,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::SessionDeleteOutcome, String> {
    ports.session_desk.delete(preview_id).await
}

/// Processes that ended agent sessions left running (#593).
#[tauri::command]
#[specta::specta]
pub async fn list_agent_leftovers(
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<Vec<crate::models::AgentLeftover>, String> {
    Ok(ports
        .leftovers
        .list()
        .await?
        .into_iter()
        .map(Into::into)
        .collect())
}

/// Asks exactly the confirmed leftovers to exit. Takes ids, never a PID.
#[tauri::command]
#[specta::specta]
pub async fn stop_agent_leftovers(
    ids: Vec<String>,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<Vec<crate::models::AgentLeftoverStop>, String> {
    Ok(ports
        .leftovers
        .stop(ids)
        .await?
        .into_iter()
        .map(Into::into)
        .collect())
}

/// Everything around one worktree, held for one confirmed finish (#591).
#[tauri::command]
#[specta::specta]
pub async fn review_task_finish(
    scan_id: String,
    worktree_id: String,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::TaskFinishPreview, String> {
    ports.finish.review(&scan_id, &worktree_id).await
}

/// Does what the person left checked, for exactly the reviewed units, once.
#[tauri::command]
#[specta::specta]
pub async fn finish_task(
    preview_id: uuid::Uuid,
    choice: crate::models::TaskFinishChoice,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<crate::models::TaskFinishOutcome, String> {
    ports.finish.finish(preview_id, choice).await
}

/// Opens Claude Code or Codex in Terminal as one of the person's accounts
/// (#590). The window names an account by its id, never by a path.
#[tauri::command]
#[specta::specta]
pub async fn open_ai_account(
    provider: crate::models::ProviderId,
    account_id: Option<String>,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<(), String> {
    let accounts = ports.accounts.clone();
    crate::blocking::run_blocking(
        move || accounts.open(provider, account_id.as_deref()),
        "Account launch worker panicked",
    )
    .await
}

/// The command that starts the same account in a shell the person has open.
#[tauri::command]
#[specta::specta]
pub async fn ai_account_command(
    provider: crate::models::ProviderId,
    account_id: Option<String>,
    ports: State<'_, crate::composition::ApplicationPorts>,
) -> Result<String, String> {
    Ok(ports
        .accounts
        .command(provider, account_id.as_deref())?
        .shell_text())
}

/// Stops the running session inventory, export or import.
#[tauri::command]
#[specta::specta]
pub fn cancel_session_operation(ports: State<'_, crate::composition::ApplicationPorts>) {
    ports.session_desk.cancel();
}
