//! Sending files from this Mac (#580): thin adapters over `ShareDesk`.
//!
//! The window submits ids and answers. Files come from the system dialog the
//! backend opens, and no command here accepts a path.

use tauri::State;
use uuid::Uuid;

use crate::composition::ApplicationPorts;
use crate::models::{ActiveShare, FileShareStatus, ShareConfirmation, ShareSelection, ShareTerms};

/// What can be shared from here, and what is shared now.
#[tauri::command]
#[specta::specta]
pub async fn get_file_share_status(
    ports: State<'_, ApplicationPorts>,
) -> Result<FileShareStatus, String> {
    let desk = ports.share_desk.clone();
    crate::blocking::run_blocking(move || Ok(desk.status()), "file share status").await
}

/// Asks for files and looks at them. `null` when the dialog was closed.
#[tauri::command]
#[specta::specta]
pub async fn choose_share_files(
    ports: State<'_, ApplicationPorts>,
) -> Result<Option<ShareSelection>, String> {
    ports.share_desk.choose_files().await
}

/// Freezes the chosen files and terms for one confirmation. Starts nothing.
#[tauri::command]
#[specta::specta]
pub async fn prepare_file_share(
    selection_id: Uuid,
    terms: ShareTerms,
    ports: State<'_, ApplicationPorts>,
) -> Result<ShareConfirmation, String> {
    ports.share_desk.confirm(selection_id, terms)
}

/// Starts exactly the confirmed share.
#[tauri::command]
#[specta::specta]
pub async fn start_file_share(
    confirmation_id: Uuid,
    include_likely_secrets: bool,
    ports: State<'_, ApplicationPorts>,
) -> Result<ActiveShare, String> {
    ports
        .share_desk
        .start(confirmation_id, include_likely_secrets)
        .await
}

/// Ends the running share, or the start of one.
#[tauri::command]
#[specta::specta]
pub async fn stop_file_share(ports: State<'_, ApplicationPorts>) -> Result<(), String> {
    ports.share_desk.stop().await;
    Ok(())
}
