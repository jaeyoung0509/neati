pub mod account_launch;
pub mod agent_leftovers;
pub mod agent_sessions;
pub mod agent_waits;
mod ai_service;
mod app_quit;
pub mod app_updates;
pub mod cancellation;
mod chosen_folders;
pub mod claude_versions;
mod cleanup_quit;
pub mod command_line;
pub mod desktop_notifications;
pub mod developer_tools;
pub mod disk_map;
mod empty_trash;
pub mod file_share;
mod held;
#[cfg(target_os = "macos")]
pub mod identical_files;
#[cfg(not(target_os = "macos"))]
#[path = "identical_files_unavailable.rs"]
pub mod identical_files;
pub mod insights;
mod login_item_service;
pub mod one_button_clean;
mod plan_store;
pub mod ports;
pub mod progress;
mod project_scans;
mod scan_service;
mod scan_store;
mod settings_service;
pub mod startup_items;
mod storage_service;
mod system_service;
pub mod task_finish;
mod temporary_storage;
mod update_service;
mod watch;
mod worktree_service;

pub use ai_service::AiService;
pub(crate) use ai_service::AiServiceDeps;
pub use cancellation::{CancellationRegistry, ScanCancellation};
pub(crate) use cleanup_service::CleanupServiceDeps;
pub use cleanup_service::{select_quick_clean_safe_candidates, CleanupService};
pub use login_item_service::LoginItemService;
pub use plan_store::{OneShotPlan, PlanLifecycle, PlanStore};
pub(crate) use scan_service::ScanService;
pub(crate) use scan_store::ScanStore;
pub use settings_service::{SettingsAuthority, SettingsChange, SettingsChangeReaction};
pub use storage_service::StorageService;
pub(crate) use system_service::SystemServiceDeps;
pub use system_service::{DockerStatusCache, SystemService};
pub use update_service::UpdateService;
pub use worktree_service::WorktreeService;

pub mod cleanup_service;
