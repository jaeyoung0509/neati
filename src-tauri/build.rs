fn main() {
    assert_release_custom_protocol();

    const COMMANDS: &[&str] = &[
        "get_ai_usage",
        "get_ai_provider_descriptors",
        "delete_ai_provider_credential",
        "get_project_context",
        "request_stop_agent_session",
        "get_agent_integrations",
        "setup_agent_integration",
        "remove_agent_integration",
        "get_agent_quick_summary",
        "get_agent_waits",
        "show_agent_wait",
        "open_project_in_terminal",
        "get_ai_control_center",
        "get_ai_runtime_health",
        "save_ai_control_preferences",
        "run_ai_safety_scan",
        "dismiss_ai_safety_finding",
        "preview_ai_recommendation",
        "consume_ai_recommendation_preview",
        "get_ai_control_git_diff",
        "connect_openrouter_oauth",
        "start_scan",
        "resume_scan",
        "cancel_scan",
        "get_last_scan",
        "get_disk_growth",
        "create_delete_plan",
        "preview_cleanup_quit",
        "preview_empty_trash",
        "execute_empty_trash",
        "cancel_empty_trash",
        "execute_clean",
        "preview_one_button_clean",
        "execute_one_button_clean",
        "get_command_line_status",
        "install_agent_skill",
        "get_agent_sessions",
        "keep_agent_sessions",
        "open_kept_session",
        "prepare_agent_session_delete",
        "delete_agent_session",
        "list_agent_leftovers",
        "stop_agent_leftovers",
        "review_task_finish",
        "finish_task",
        "open_ai_account",
        "ai_account_command",
        "prepare_session_export",
        "export_session_bundle",
        "open_session_bundle",
        "pick_session_project_folder",
        "import_session_bundle",
        "cancel_session_operation",
        "get_file_share_status",
        "choose_share_files",
        "prepare_file_share",
        "start_file_share",
        "stop_file_share",
        "get_file_inbox_status",
        "choose_inbox_folder",
        "start_file_inbox",
        "stop_file_inbox",
        "show_received_files",
        "get_memory_metrics",
        "get_cpu_metrics",
        "get_battery_metrics",
        "get_lid_work",
        "terminate_memory_group",
        "pick_keep_awake_application",
        "list_open_applications",
        "get_disk_volumes",
        "open_storage_settings",
        "open_full_disk_access_settings",
        "get_docker_status",
        "prune_docker_target",
        "get_local_models",
        "delete_local_model",
        "get_awake_state",
        "set_manual_awake",
        "disable_manual_awake",
        "get_settings",
        "save_settings",
        "show_in_file_manager",
        "open_dashboard_window",
        "take_pending_navigation",
        "set_main_window_working",
        "check_for_update",
        "get_launch_at_login",
        "suggest_ai_tool_profiles",
        "pick_ai_tool_profile",
        "get_cleanup_history",
        "set_launch_at_login",
        "install_update",
        "get_platform_capabilities",
        "get_platform_context",
        "run_environment_self_check",
        "get_diagnostics",
        "open_logs_folder",
        "list_development_listeners",
        "release_development_listener",
        "find_identical_files",
        "cancel_identical_files",
        "share_identical_files",
        "start_disk_map",
        "cancel_disk_map",
        "get_disk_map",
        "open_disk_map_folder",
        "reveal_disk_map_item",
        "start_large_file_scan",
        "cancel_large_file_scan",
        "prepare_large_file_removal",
        "reveal_large_file",
        "pick_developer_workspace",
        "register_developer_home_workspace",
        "restore_developer_workspaces",
        "suggest_developer_workspaces",
        "add_suggested_developer_workspace",
        "start_developer_artifact_scan",
        "cancel_developer_artifact_scan",
        "prepare_developer_artifact_cleanup",
        "scan_worktrees",
        "get_automatic_clean_status",
        "prepare_worktree_removal",
        "execute_worktree_removal",
        "forget_missing_worktrees",
        "get_installed_apps",
        "check_app_updates",
        "check_developer_tools",
        "upgrade_developer_tool",
        "remove_unneeded_tools",
        "get_rust_toolchains",
        "remove_rust_toolchain",
        "get_claude_versions",
        "remove_claude_version",
        "upgrade_app",
        "open_app_update",
        "get_app_update_icon",
        "get_startup_items",
        "set_startup_item_enabled",
        "remove_startup_leftover",
        "reveal_startup_item",
        "open_login_items_settings",
        "get_app_leftovers",
        "get_app_icon",
        "preview_app_quit",
        "inspect_app_uninstall",
        "prepare_app_uninstall",
        "execute_removal_plan",
        "start_temporary_storage_scan",
        "cancel_temporary_storage_scan",
        "prepare_temporary_storage_review",
        "execute_temporary_storage_review",
        "cancel_temporary_storage_review",
    ];

    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));

    #[cfg(windows)]
    let attributes = {
        // tauri-build normally embeds the application manifest in binaries
        // only. Rust test harnesses need the same Common Controls v6 manifest
        // or Windows aborts them with STATUS_ENTRYPOINT_NOT_FOUND (0xc0000139).
        embed_windows_manifest_for_all_targets();
        attributes.windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest())
    };

    tauri_build::try_build(attributes).expect("failed to build neati's Tauri manifest");
}

#[cfg(windows)]
fn embed_windows_manifest_for_all_targets() {
    let manifest = std::env::current_dir()
        .expect("resolve src-tauri directory")
        .join("windows-app-manifest.xml");

    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!(
        "cargo:rustc-link-arg=/MANIFESTINPUT:{}",
        manifest
            .to_str()
            .expect("Windows manifest path must be valid Unicode")
    );
    println!("cargo:rustc-link-arg=/WX");
}

fn assert_release_custom_protocol() {
    println!("cargo:rerun-if-env-changed=PROFILE");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_CUSTOM_PROTOCOL");

    let profile = std::env::var("PROFILE").unwrap_or_default();
    if profile == "release" && std::env::var("CARGO_FEATURE_CUSTOM_PROTOCOL").is_err() {
        panic!(
            "Release builds must enable the `custom-protocol` feature to embed frontend assets. \
            Building release without `custom-protocol` produces a blank webview."
        );
    }
}
