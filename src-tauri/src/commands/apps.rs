//! Other apps on this Mac: their updates (#610), what opens at login (#611) and
//! developer tools (#614).

use tauri::State;

use super::state::DesktopState;
use crate::blocking::run_blocking;
use crate::models::{
    AppUpdateReport, AppUpgrade, ClaudeVersion, RustToolchain, StartupInventory, StartupItem,
    ToolReport, UnneededTools,
};
use crate::services::{app_updates, startup_items};

/// Looks for newer versions once. Only a button press asks for this.
#[tauri::command]
#[specta::specta]
pub async fn check_app_updates(state: State<'_, DesktopState>) -> Result<AppUpdateReport, String> {
    let updates = state.app_updates.clone();
    run_blocking(move || updates.check(), "App update worker panicked").await
}

/// Lets Homebrew replace one app with the version the window showed.
#[tauri::command]
#[specta::specta]
pub async fn upgrade_app(
    update_id: String,
    version: String,
    state: State<'_, DesktopState>,
) -> Result<AppUpgrade, String> {
    let updates = state.app_updates.clone();
    run_blocking(
        move || updates.upgrade(&update_id, &version),
        "App upgrade worker panicked",
    )
    .await
}

/// Opens the app, its website or the App Store, whichever has the update.
#[tauri::command]
#[specta::specta]
pub async fn open_app_update(
    update_id: String,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    let destination = state.app_updates.destination(&update_id)?;
    run_blocking(
        move || app_updates::open(&destination),
        "App opening worker panicked",
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn get_app_update_icon(
    update_id: String,
    state: State<'_, DesktopState>,
) -> Result<Option<String>, String> {
    let updates = state.app_updates.clone();
    run_blocking(
        move || updates.icon(&update_id),
        "Application icon worker panicked",
    )
    .await
}

/// The icons of the apps a list shows, asked for by the names in its rows.
#[tauri::command]
#[specta::specta]
pub async fn find_app_icons(
    apps: Vec<Vec<String>>,
    state: State<'_, DesktopState>,
) -> Result<Vec<Option<String>>, String> {
    let identities = state.app_identities.clone();
    run_blocking(
        move || identities.icons(&apps),
        "Application icon worker panicked",
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn get_startup_items(state: State<'_, DesktopState>) -> Result<StartupInventory, String> {
    let items = state.startup_items.clone();
    run_blocking(move || items.list(), "Startup items worker panicked").await
}

#[tauri::command]
#[specta::specta]
pub async fn set_startup_item_enabled(
    item_id: String,
    enabled: bool,
    state: State<'_, DesktopState>,
) -> Result<StartupItem, String> {
    let items = state.startup_items.clone();
    run_blocking(
        move || items.set_enabled(&item_id, enabled),
        "Startup item worker panicked",
    )
    .await
}

/// Permanently removes one leftover whose program is gone.
#[tauri::command]
#[specta::specta]
pub async fn remove_startup_leftover(
    item_id: String,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    let items = state.startup_items.clone();
    run_blocking(
        move || items.remove_leftover(&item_id),
        "Startup item worker panicked",
    )
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn reveal_startup_item(
    item_id: String,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    let path = state.startup_items.location(&item_id)?;
    run_blocking(
        move || startup_items::reveal(&path),
        "Finder worker panicked",
    )
    .await
}

/// Opens System Settings where macOS keeps its own list.
#[tauri::command]
#[specta::specta]
pub async fn open_login_items_settings() -> Result<(), String> {
    run_blocking(
        neati_platform::system_actions::open_login_items_settings,
        "System Settings worker panicked",
    )
    .await
}

/// Asks Homebrew for newer versions once. Only a button press asks for this.
#[tauri::command]
#[specta::specta]
pub async fn check_developer_tools(state: State<'_, DesktopState>) -> Result<ToolReport, String> {
    let tools = state.developer_tools.clone();
    run_blocking(move || tools.check(), "Developer tools worker panicked").await
}

/// Updates one command-line tool and answers with its version then.
#[tauri::command]
#[specta::specta]
pub async fn upgrade_developer_tool(
    tool_id: String,
    state: State<'_, DesktopState>,
) -> Result<String, String> {
    let tools = state.developer_tools.clone();
    run_blocking(
        move || tools.upgrade(&tool_id),
        "Developer tools worker panicked",
    )
    .await
}

/// Removes exactly the unneeded tools the window showed, and answers with what
/// is unneeded then.
#[tauri::command]
#[specta::specta]
pub async fn remove_unneeded_tools(
    list_id: String,
    state: State<'_, DesktopState>,
) -> Result<Option<UnneededTools>, String> {
    let tools = state.developer_tools.clone();
    run_blocking(
        move || tools.remove_unneeded(&list_id),
        "Developer tools worker panicked",
    )
    .await
}

/// The Rust toolchains on this Mac. Nothing leaves it.
#[tauri::command]
#[specta::specta]
pub async fn get_rust_toolchains(
    state: State<'_, DesktopState>,
) -> Result<Vec<RustToolchain>, String> {
    let tools = state.developer_tools.clone();
    run_blocking(
        move || tools.toolchains(),
        "Developer tools worker panicked",
    )
    .await
}

/// Lets rustup remove one toolchain nothing asks for.
#[tauri::command]
#[specta::specta]
pub async fn remove_rust_toolchain(
    toolchain_id: String,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    let tools = state.developer_tools.clone();
    run_blocking(
        move || tools.remove_toolchain(&toolchain_id),
        "Developer tools worker panicked",
    )
    .await
}

/// The Claude Code versions its installer kept on this Mac (#635).
#[tauri::command]
#[specta::specta]
pub async fn get_claude_versions(
    state: State<'_, DesktopState>,
) -> Result<Vec<ClaudeVersion>, String> {
    let versions = state.claude_versions.clone();
    run_blocking(
        move || Ok(versions.list()),
        "Claude Code versions worker panicked",
    )
    .await
}

/// Permanently removes one older version nothing uses.
#[tauri::command]
#[specta::specta]
pub async fn remove_claude_version(
    version_id: String,
    state: State<'_, DesktopState>,
) -> Result<(), String> {
    let versions = state.claude_versions.clone();
    run_blocking(
        move || versions.remove(&version_id),
        "Claude Code versions worker panicked",
    )
    .await
}
