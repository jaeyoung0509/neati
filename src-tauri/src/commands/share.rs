//! Sending files from this Mac (#580) and receiving them (#636): thin adapters
//! over `ShareDesk` and `InboxDesk`.
//!
//! The window submits ids and answers. Files and folders come from the system
//! dialogs the backend opens, and no command here accepts a path.

use tauri::State;
use uuid::Uuid;

use crate::composition::ApplicationPorts;
use crate::models::{
    ActiveInbox, ActiveShare, FileInboxStatus, FileShareStatus, InboxSelection, ShareConfirmation,
    ShareSelection, ShareTerms,
};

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

/// Whether files are being received, and what arrived.
#[tauri::command]
#[specta::specta]
pub async fn get_file_inbox_status(
    ports: State<'_, ApplicationPorts>,
) -> Result<FileInboxStatus, String> {
    let desk = ports.inbox_desk.clone();
    crate::blocking::run_blocking(move || Ok(desk.status()), "file inbox status").await
}

/// Asks for the folder received files go to. `null` when the dialog was closed.
#[tauri::command]
#[specta::specta]
pub async fn choose_inbox_folder(
    ports: State<'_, ApplicationPorts>,
) -> Result<Option<InboxSelection>, String> {
    ports.inbox_desk.choose_folder().await
}

/// Starts taking files from this network into the chosen folder.
#[tauri::command]
#[specta::specta]
pub async fn start_file_inbox(
    selection_id: Uuid,
    lifetime_minutes: u32,
    ports: State<'_, ApplicationPorts>,
) -> Result<ActiveInbox, String> {
    ports.inbox_desk.start(selection_id, lifetime_minutes).await
}

/// Stops receiving and cuts off what is still on its way.
#[tauri::command]
#[specta::specta]
pub async fn stop_file_inbox(ports: State<'_, ApplicationPorts>) -> Result<(), String> {
    ports.inbox_desk.stop().await;
    Ok(())
}

/// Shows what arrived in Finder.
#[tauri::command]
#[specta::specta]
pub async fn show_received_files(ports: State<'_, ApplicationPorts>) -> Result<(), String> {
    let desk = ports.inbox_desk.clone();
    crate::blocking::run_blocking(move || desk.reveal(), "show received files").await
}
