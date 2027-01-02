//! What the app starts besides its windows: stored settings, the timers only
//! the app runs, and the listeners that live as long as it does.

use crate::commands::DesktopState;
use crate::composition::ApplicationPorts;
use crate::{
    agent_waits, automatic_clean, disk_alerts, disk_growth, events, settings_store, usage_alerts,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{App, Manager};

pub(crate) fn start(app: &App) {
    apply_stored_settings(app);
    start_automatic_clean(app);
    keep_records(app);
    start_usage_alerts(app);
    start_disk_alerts(app);
    crate::lid_work::spawn(app.state::<DesktopState>().lid_work.clone());
    start_keep_awake_rules(app);
    start_advisories(app);
}

fn config_file(app: &App, name: &str) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|directory| directory.join(name))
}

fn apply_stored_settings(app: &App) {
    let config_dir = match app.path().app_config_dir() {
        Ok(config_dir) => config_dir,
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
            return;
        }
    };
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

/// Automatic Clean (#507): a driving adapter over the same
/// one-button use case, checked on a timer only by the app.
fn start_automatic_clean(app: &App) {
    let ports = app.state::<ApplicationPorts>();
    let state = app.state::<DesktopState>();
    let automatic = Arc::new(automatic_clean::AutomaticClean::new(
        ports.clean.clone(),
        state.settings.clone(),
        Arc::new(automatic_clean::NativeConditions::new(Arc::new(
            crate::power::SystemBatteryProvider::new(),
        ))),
        Arc::new(events::notifications::TauriNotifier::new(
            app.handle().clone(),
            "automatic-clean",
        )),
        config_file(app, automatic_clean::STATE_FILE_NAME),
    ));
    app.manage(automatic.clone());
    automatic_clean::spawn(automatic);
}

fn keep_records(app: &App) {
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
}

/// Usage alerts (#536): read the usage neati already collected, on
/// a timer only the app runs. A check never collects usage itself.
fn start_usage_alerts(app: &App) {
    let state = app.state::<DesktopState>();
    let alerts = Arc::new(usage_alerts::UsageAlerts::new(
        state.ai.clone(),
        state.settings.clone(),
        Arc::new(events::notifications::TauriNotifier::new(
            app.handle().clone(),
            "usage-alerts",
        )),
        config_file(app, usage_alerts::STATE_FILE_NAME),
    ));
    usage_alerts::spawn(alerts);
}

/// Disk alerts (#632): read the free space on a timer only the app runs.
fn start_disk_alerts(app: &App) {
    let state = app.state::<DesktopState>();
    disk_alerts::spawn(Arc::new(disk_alerts::DiskAlerts::new(
        Arc::new(disk_alerts::NativeDiskReading::new(
            state.environment.clone(),
            state.cleanup.clone(),
        )),
        state.settings.clone(),
        Arc::new(events::notifications::TauriNotifier::new(
            app.handle().clone(),
            "disk-alerts",
        )),
        config_file(app, disk_alerts::STATE_FILE_NAME),
    )));
}

fn start_keep_awake_rules(app: &App) {
    let awake = app.state::<DesktopState>().system.awake_manager();
    std::thread::spawn(move || loop {
        awake.run_evaluation_cycle();
    });
}

/// The background tick delivers native advisories; the transport adapter is
/// built here so the runtime never names the plugin.
fn start_advisories(app: &App) {
    let runtime = app.state::<DesktopState>().ai.runtime();
    let notifications = events::notifications::TauriNotifications::new(app.handle().clone());
    std::thread::spawn(move || loop {
        if runtime.are_advisories_enabled() {
            runtime.run_background_tick(Some(&notifications));
            runtime.wait_next_tick(Duration::from_secs(5));
        } else {
            runtime.wait_next_tick(Duration::from_secs(60));
        }
    });
}
