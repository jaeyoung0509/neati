//! The menu bar icon: its menu, and what a click on either does.

use crate::commands::DesktopState;
use crate::window_placement::{
    handle_tray_mouse_up, hide_quick_panel, show_main_window_or_report, toggle_quick_panel,
    QuickPanelVisibility,
};
use crate::{events, models};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager};

const TRAY_ID: &str = "main-tray";

pub(crate) fn build(app: &App) -> tauri::Result<()> {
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

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(tray_icon)
        .icon_as_template(cfg!(target_os = "macos"))
        .tooltip("neati - AI & Developer System Manager")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id.as_ref()))
        .on_tray_icon_event(on_click)
        .build(app)?;
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "open_dashboard" => {
            show_main_window_or_report(app);
        }
        "toggle_quick" => {
            let tray_rect = app
                .tray_by_id(TRAY_ID)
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
    }
}

fn on_click(tray: &TrayIcon, event: TrayIconEvent) {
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
}
