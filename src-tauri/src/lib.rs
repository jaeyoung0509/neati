pub mod agent_activity;
pub mod agent_leftovers;
pub mod agent_sessions;
pub mod agent_waits;
pub mod ai_control_center;
pub mod ai_providers;
pub mod ai_snapshots;
pub mod ai_usage;
pub mod app_updates;
pub mod applications;
pub mod automatic_clean;
pub mod blocking;
pub mod cache_providers;
pub mod cleaner;
pub mod cli;
pub mod collection;
pub mod commands;
pub mod composition;
pub mod dev_ports;
pub mod developer_artifacts;
pub mod developer_tools;
pub mod diagnostics;
pub mod disk_growth;
pub mod disk_map;
pub mod docker;
pub mod events;
pub mod execution_budget;
pub mod file_share;
pub mod git;
pub mod hash;
#[cfg(target_os = "macos")]
pub mod identical_files;
// The wire rule for a `u64` that crosses IPC is a property of the contract,
// not of the desktop adapter, so it is defined in `neati_core` and re-exported
// here: `#[serde(with = "crate::ipc_numeric::u64")]` keeps working in both
// crates against the single definition.
pub use neati_core::ipc_numeric;
pub mod large_files;
pub mod metrics;
pub mod models;
pub mod models_inventory;
pub mod operation_gate;
pub mod orbstack;
pub mod power;
pub mod privacy;
pub mod process_owner;
pub mod process_protection;
pub mod removal_manager;
pub mod runtime_health;
pub mod runtime_metrics;
pub mod safety;
pub mod scanner;
pub mod services;
pub mod settings_store;
pub mod signatures;
pub mod startup_items;
pub mod storage_commands;
pub mod tooling;
pub mod usage_alerts;
#[cfg(target_os = "macos")]
mod window_material;
mod window_placement;
pub mod worktrees;

use commands::DesktopState;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;
pub use window_placement::{ensure_window, show_main_window, show_main_window_or_report};
use window_placement::{
    handle_tray_mouse_up, hide_quick_panel, toggle_quick_panel, QuickPanelVisibility,
};

pub fn run() {
    neati_platform::subprocess::set_error_sink(|message| {
        crate::diagnostics::log_error("subprocess", message)
    });
    neati_platform::environment::set_webview_version(tauri::webview_version().ok());
    let environment = Arc::new(neati_platform::PlatformEnvironment::native());
    // The container host is observed once, at the composition root. The
    // adapter never reads the process environment itself.
    let container_host =
        crate::docker::adapter::ContainerHost::from_value(std::env::var("DOCKER_HOST").ok());
    let app_state = composition::desktop_state(environment, container_host);
    // The interface-agnostic use cases, bound once to the same services.
    let application_ports = composition::application_ports(&app_state);
    let awake_manager = app_state.system.awake_manager();
    let ai_control_runtime = app_state.ai.runtime();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second launch focuses the existing instance instead of
            // starting a competing process that could corrupt settings.
            show_main_window_or_report(app);
        }))
        .plugin(tauri_plugin_notification::init());
    // Self-update is built and exercised on macOS only (see UpdateService).
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    let builder = builder
        .manage(app_state)
        .manage(application_ports)
        .manage(QuickPanelVisibility::default())
        .on_window_event(|window, event| {
            if window.label() != "quick" {
                return;
            }
            match event {
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    hide_quick_panel(window.app_handle());
                }
                // The panel dismisses itself when it loses focus (e.g. clicking
                // outside onto the desktop or another window). Trailing release
                // suppression is managed exclusively by tray mouse down/up events,
                // so outside dismissal leaves subsequent tray clicks unsuppressed.
                tauri::WindowEvent::Focused(false) => {
                    hide_quick_panel(window.app_handle());
                }
                _ => {}
            }
        })
        .setup(move |app| {
            let config_dir = match app.path().app_config_dir() {
                Ok(config_dir) => Some(config_dir),
                Err(error) => {
                    // Without the config directory every stored setting falls
                    // back to its default, so the reason is the only record
                    // that the user's own preferences were not applied.
                    crate::diagnostics::log_error(
                        "startup",
                        &format!(
                            "Settings directory is unavailable; stored settings were not loaded: {error}"
                        ),
                    );
                    None
                }
            };
            if let Some(config_dir) = config_dir {
                let loaded = settings_store::load(&config_dir);
                let state = app.state::<DesktopState>();
                if let Err(error) = state.system.apply_startup_policy(&loaded) {
                    crate::diagnostics::log_error(
                        "startup",
                        &format!("Stored Keep Awake rules were not applied: {error}"),
                    );
                }
                // The settings file is authoritative at startup; a snapshot
                // that cannot be published says so instead of quietly leaving
                // the user's preferences unapplied.
                if let Err(error) = state.settings.replace(loaded) {
                    crate::diagnostics::log_error(
                        "startup",
                        &format!("Stored settings were not applied: {error}"),
                    );
                }
                state.ai.restore_audit(&config_dir);
            }
            // Automatic Clean (#507): a driving adapter over the same
            // one-button use case, checked on a timer only by the app.
            {
                let ports = app.state::<composition::ApplicationPorts>();
                let state = app.state::<DesktopState>();
                let automatic = Arc::new(automatic_clean::AutomaticClean::new(
                    ports.clean.clone(),
                    state.settings.clone(),
                    Arc::new(automatic_clean::NativeConditions::new(Arc::new(
                        crate::power::SystemBatteryProvider::new(),
                    ))),
                    Arc::new(events::notifications::TauriAutomaticCleanNotifier::new(
                        app.handle().clone(),
                    )),
                    app.path()
                        .app_config_dir()
                        .ok()
                        .map(|directory| directory.join(automatic_clean::STATE_FILE_NAME)),
                ));
                app.manage(automatic.clone());
                automatic_clean::spawn(automatic);
            }
            // Complete scans leave one line a day about what fills the disk (#589).
            if let Ok(directory) = app.path().app_config_dir() {
                app.state::<DesktopState>()
                    .cleanup
                    .keep_growth_in(directory.join(disk_growth::RECORD_FILE_NAME));
            }
            // Agents that wait (#613): their hooks write to a private socket
            // that only the app listens to.
            if let Ok(directory) = app.path().app_config_dir() {
                app.state::<DesktopState>().agent_waits.listen(
                    &directory.join(agent_waits::SOCKET_FILE_NAME),
                    Arc::new(events::agent_waits::TauriWaitAnnouncer::new(
                        app.handle().clone(),
                    )),
                );
            }
            // Usage alerts (#536): read the usage neati already collected, on
            // a timer only the app runs. A check never collects usage itself.
            {
                let state = app.state::<DesktopState>();
                let alerts = Arc::new(usage_alerts::UsageAlerts::new(
                    state.ai.clone(),
                    state.settings.clone(),
                    Arc::new(events::notifications::TauriUsageAlertNotifier::new(
                        app.handle().clone(),
                    )),
                    app.path()
                        .app_config_dir()
                        .ok()
                        .map(|directory| directory.join(usage_alerts::STATE_FILE_NAME)),
                ));
                usage_alerts::spawn(alerts);
            }
            let open_dashboard =
                MenuItem::with_id(app, "open_dashboard", "Open neati", true, None::<&str>)?;
            let toggle_quick = MenuItem::with_id(
                app,
                "toggle_quick",
                "Toggle Quick Panel",
                true,
                None::<&str>,
            )?;
            // Asking from the menu is a person's own check (#598); the page it
            // opens starts it and offers the install.
            #[cfg(target_os = "macos")]
            let check_updates = MenuItem::with_id(
                app,
                "check_updates",
                "Check for Updates…",
                true,
                None::<&str>,
            )?;
            let separator = PredefinedMenuItem::separator(app)?;
            let quit = MenuItem::with_id(app, "quit", "Quit neati", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &open_dashboard,
                    &toggle_quick,
                    #[cfg(target_os = "macos")]
                    &check_updates,
                    &separator,
                    &quit,
                ],
            )?;
            // macOS templates use alpha for system appearance; other platforms
            // need the full-color tile to stay legible on light and dark trays.
            #[cfg(target_os = "macos")]
            let tray_icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))?;
            #[cfg(not(target_os = "macos"))]
            let tray_icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

            TrayIconBuilder::with_id("main-tray")
                .icon(tray_icon)
                .icon_as_template(cfg!(target_os = "macos"))
                .tooltip("neati - AI & Developer System Manager")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open_dashboard" => {
                        show_main_window_or_report(app);
                    }
                    "toggle_quick" => {
                        let tray_rect = app
                            .tray_by_id("main-tray")
                            .and_then(|tray| tray.rect().ok().flatten());
                        toggle_quick_panel(app, tray_rect);
                    }
                    "check_updates" => {
                        app.state::<DesktopState>()
                            .set_pending_navigation(models::DashboardRoute::Updates);
                        show_main_window_or_report(app);
                        events::navigation::notify(app);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        rect,
                        button: MouseButton::Left,
                        button_state,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        match button_state {
                            MouseButtonState::Down => {
                                let is_visible = app
                                    .get_webview_window("quick")
                                    .and_then(|w| w.is_visible().ok())
                                    .unwrap_or(false);
                                let visibility = app.state::<QuickPanelVisibility>();
                                visibility.on_tray_mouse_down(is_visible);
                                if is_visible {
                                    hide_quick_panel(app);
                                }
                            }
                            MouseButtonState::Up => {
                                handle_tray_mouse_up(app, Some(rect));
                            }
                        }
                    }
                })
                .build(app)?;

            let watcher_ref = awake_manager.clone();
            std::thread::spawn(move || loop {
                watcher_ref.run_evaluation_cycle();
            });

            // The background tick delivers native advisories; the transport
            // adapter is built here so the runtime never names the plugin.
            let bg_notifications = crate::events::notifications::TauriNotifications::new(
                app.handle().clone(),
            );
            let bg_runtime = ai_control_runtime.clone();
            std::thread::spawn(move || loop {
                if bg_runtime.are_advisories_enabled() {
                    bg_runtime.run_background_tick(Some(&bg_notifications));
                    bg_runtime.wait_next_tick(std::time::Duration::from_secs(5));
                } else {
                    bg_runtime.wait_next_tick(std::time::Duration::from_secs(60));
                }
            });

            Ok(())
        })
        .invoke_handler(specta_builder().invoke_handler());

    let app = match builder.build(tauri::generate_context!()) {
        Ok(app) => app,
        Err(error) => {
            // A build failure happens before any window exists and release
            // builds have no console, so the report is written and raised here
            // instead of panicking where nobody can read it.
            crate::diagnostics::report_fatal_startup_failure(
                "neati could not start",
                &error.to_string(),
            );
            std::process::exit(1);
        }
    };

    // A start from the login item stays in the menu bar: the tray is the way
    // in, and opening a window at every login would be an interruption. The
    // argument is the fixed one neati's own LaunchAgent passes.
    let started_at_login = std::env::args()
        .skip(1)
        .any(|argument| argument == neati_platform::login_item::BACKGROUND_LAUNCH_ARGUMENT);

    app.run(move |app, event| match event {
        tauri::RunEvent::Ready => {
            if !started_at_login {
                show_main_window_or_report(app);
            }
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => {
            show_main_window_or_report(app);
        }
        // A running share ends with neati, before the process does (#580).
        tauri::RunEvent::Exit => {
            app.state::<composition::ApplicationPorts>()
                .share_desk
                .shut_down();
        }
        _ => {}
    });
}

pub fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .dangerously_cast_bigints_to_number()
        .commands(tauri_specta::collect_commands![
            commands::get_ai_usage,
            commands::get_ai_provider_descriptors,
            commands::delete_ai_provider_credential,
            commands::get_project_context,
            commands::request_stop_agent_session,
            commands::get_agent_integrations,
            commands::setup_agent_integration,
            commands::remove_agent_integration,
            commands::get_agent_quick_summary,
            commands::get_agent_waits,
            commands::show_agent_wait,
            commands::open_project_in_terminal,
            commands::get_ai_control_center,
            commands::get_ai_runtime_health,
            commands::save_ai_control_preferences,
            commands::run_ai_safety_scan,
            commands::dismiss_ai_safety_finding,
            commands::preview_ai_recommendation,
            commands::consume_ai_recommendation_preview,
            commands::get_ai_control_git_diff,
            commands::connect_openrouter_oauth,
            commands::start_scan,
            commands::resume_scan,
            commands::cancel_scan,
            commands::get_last_scan,
            commands::get_disk_growth,
            commands::create_delete_plan,
            commands::preview_cleanup_quit,
            commands::preview_empty_trash,
            commands::execute_empty_trash,
            commands::cancel_empty_trash,
            commands::execute_clean,
            commands::preview_one_button_clean,
            commands::get_automatic_clean_status,
            commands::execute_one_button_clean,
            commands::get_command_line_status,
            commands::install_agent_skill,
            commands::get_agent_sessions,
            commands::keep_agent_sessions,
            commands::open_kept_session,
            commands::prepare_agent_session_delete,
            commands::delete_agent_session,
            commands::list_agent_leftovers,
            commands::stop_agent_leftovers,
            commands::review_task_finish,
            commands::finish_task,
            commands::open_ai_account,
            commands::ai_account_command,
            commands::prepare_session_export,
            commands::export_session_bundle,
            commands::open_session_bundle,
            commands::pick_session_project_folder,
            commands::import_session_bundle,
            commands::cancel_session_operation,
            commands::get_file_share_status,
            commands::choose_share_files,
            commands::prepare_file_share,
            commands::start_file_share,
            commands::stop_file_share,
            commands::get_memory_metrics,
            commands::get_cpu_metrics,
            commands::get_battery_metrics,
            commands::terminate_memory_group,
            commands::pick_keep_awake_application,
            commands::get_disk_volumes,
            commands::open_storage_settings,
            commands::open_full_disk_access_settings,
            commands::get_docker_status,
            commands::prune_docker_target,
            commands::get_local_models,
            commands::delete_local_model,
            commands::get_awake_state,
            commands::set_manual_awake,
            commands::disable_manual_awake,
            commands::get_settings,
            commands::save_settings,
            commands::show_in_file_manager,
            commands::open_dashboard_window,
            commands::take_pending_navigation,
            commands::check_for_update,
            commands::get_launch_at_login,
            commands::suggest_ai_tool_profiles,
            commands::get_cleanup_history,
            commands::set_launch_at_login,
            commands::install_update,
            commands::get_platform_capabilities,
            commands::get_platform_context,
            commands::run_environment_self_check,
            commands::get_diagnostics,
            commands::open_logs_folder,
            commands::list_development_listeners,
            commands::release_development_listener,
            storage_commands::find_identical_files,
            storage_commands::cancel_identical_files,
            storage_commands::share_identical_files,
            storage_commands::start_disk_map,
            storage_commands::cancel_disk_map,
            storage_commands::get_disk_map,
            storage_commands::open_disk_map_folder,
            storage_commands::reveal_disk_map_item,
            storage_commands::start_large_file_scan,
            storage_commands::cancel_large_file_scan,
            storage_commands::prepare_large_file_removal,
            storage_commands::reveal_large_file,
            storage_commands::pick_developer_workspace,
            storage_commands::register_developer_home_workspace,
            storage_commands::restore_developer_workspaces,
            storage_commands::suggest_developer_workspaces,
            storage_commands::add_suggested_developer_workspace,
            storage_commands::start_developer_artifact_scan,
            storage_commands::cancel_developer_artifact_scan,
            storage_commands::prepare_developer_artifact_cleanup,
            storage_commands::scan_worktrees,
            storage_commands::prepare_worktree_removal,
            storage_commands::execute_worktree_removal,
            storage_commands::forget_missing_worktrees,
            storage_commands::get_installed_apps,
            commands::check_app_updates,
            commands::check_developer_tools,
            commands::upgrade_developer_tool,
            commands::remove_unneeded_tools,
            commands::get_rust_toolchains,
            commands::remove_rust_toolchain,
            commands::upgrade_app,
            commands::open_app_update,
            commands::get_app_update_icon,
            commands::get_startup_items,
            commands::set_startup_item_enabled,
            commands::remove_startup_leftover,
            commands::reveal_startup_item,
            commands::open_login_items_settings,
            storage_commands::get_app_leftovers,
            storage_commands::get_app_icon,
            storage_commands::preview_app_quit,
            storage_commands::inspect_app_uninstall,
            storage_commands::prepare_app_uninstall,
            storage_commands::execute_removal_plan,
            storage_commands::start_temporary_storage_scan,
            storage_commands::cancel_temporary_storage_scan,
            storage_commands::prepare_temporary_storage_review,
            storage_commands::execute_temporary_storage_review,
            storage_commands::cancel_temporary_storage_review,
        ])
}

#[cfg(test)]
mod tests {
    use super::specta_builder;

    #[test]
    #[ignore = "code generation"]
    fn export_typescript_bindings() {
        let builder = specta_builder();
        let path = "../src/lib/bindings/tauri.ts";
        builder
            .export(specta_typescript::Typescript::default(), path)
            .expect("Failed to export TypeScript bindings");
        // Specta leaves spaces at wrapped union boundaries. Keep the generated
        // file deterministic and clean for patch review on every export.
        let source = std::fs::read_to_string(path).expect("read generated TypeScript bindings");
        let clean = source
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        std::fs::write(path, clean).expect("write generated TypeScript bindings");
    }

    /// Exports the capability snapshots the frontend renders.
    ///
    /// The frontend consumes this file instead of a hand-written literal, so
    /// its idea of what Windows can do cannot drift from the backend's. The
    /// frontend CI job runs this test and fails on a diff of the exported file,
    /// next to the TypeScript binding export.
    #[test]
    #[ignore = "code generation"]
    fn export_platform_capability_golden() {
        use crate::models::{PlatformCapabilities, PlatformKind};
        let mut golden = serde_json::json!({
            "macos": PlatformCapabilities::macos(),
            "windows": PlatformCapabilities::windows(),
            "linux": PlatformCapabilities::unsupported(PlatformKind::Linux),
            "other": PlatformCapabilities::unsupported(PlatformKind::Other),
        });
        golden.sort_all_objects();
        let rendered =
            serde_json::to_string_pretty(&golden).expect("serialize capability golden data") + "\n";
        std::fs::write(
            "../src/lib/bindings/platform-capabilities.golden.json",
            rendered,
        )
        .expect("write capability golden data");
    }

    /// Exports the platform vocabulary the browser preview renders.
    ///
    /// The preview can be pointed at Windows, Linux, or macOS, and each
    /// selection has to show that platform's own nouns. The values come from
    /// the same `PlatformContext::for_platform` the command serves, so the
    /// preview cannot drift from the backend's copy. Each platform is described
    /// by a stated environment, which is the only way to render all three from
    /// one runner.
    #[test]
    #[ignore = "code generation"]
    fn export_platform_context_golden() {
        use crate::models::{PlatformContext, PlatformKind};

        let mut golden = serde_json::json!({
            "macos": PlatformContext::for_preview(PlatformKind::Macos),
            "windows": PlatformContext::for_preview(PlatformKind::Windows),
            "linux": PlatformContext::for_preview(PlatformKind::Linux),
        });
        golden.sort_all_objects();
        let rendered = serde_json::to_string_pretty(&golden)
            .expect("serialize platform context golden")
            + "\n";
        std::fs::write("../src/lib/bindings/platform-context.golden.json", rendered)
            .expect("write platform context golden");
    }
}
