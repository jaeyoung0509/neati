//! Creating, placing and showing the main window and the Quick Panel.

#[cfg(target_os = "macos")]
use crate::window_material;
use neati_platform::path_algebra::PathFlavor;
use std::sync::Mutex;
use tauri::utils::config::{Color, WindowConfig};
use tauri::utils::TitleBarStyle;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Rect, Runtime, WebviewWindow,
    WebviewWindowBuilder,
};

/// Adapts a window's declarative configuration to the platform that draws it.
///
/// The overlay title bar and the transparent undecorated quick window are
/// WebKit behaviors. WebView2 draws a native caption bar and does not composite
/// a transparent undecorated window the same way, so the same configuration
/// would reserve dead space and show alpha artifacts on Windows.
pub(crate) fn platform_window_config(mut config: WindowConfig, flavor: PathFlavor) -> WindowConfig {
    #[cfg(target_os = "macos")]
    if config.label == "main" && !flavor.is_windows() {
        config.transparent = true;
        config.background_color = Some(Color(0, 0, 0, 0));
        config.window_effects = Some(tauri::utils::config::WindowEffectsConfig {
            effects: vec![tauri::utils::WindowEffect::Sidebar],
            state: Some(tauri::utils::WindowEffectState::Active),
            radius: None,
            color: None,
            interactive: false,
        });
    }
    if config.label == "quick" {
        // The transparent window alone does not guarantee that WebKit clears
        // its own backing surface. A white WebView rectangle would show through
        // the CSS-rounded corners even though the native window is transparent.
        config.background_color = Some(Color(0, 0, 0, 0));
        #[cfg(target_os = "macos")]
        if !flavor.is_windows() {
            // Let AppKit blur the desktop behind the panel. CSS backdrop-filter
            // can only sample content inside the WebView, not other windows.
            config.window_effects = Some(tauri::utils::config::WindowEffectsConfig {
                effects: vec![tauri::utils::WindowEffect::Popover],
                state: Some(tauri::utils::WindowEffectState::Active),
                radius: Some(20.0),
                color: None,
                interactive: false,
            });
        }
    }
    if flavor.is_windows() {
        config.title_bar_style = TitleBarStyle::Visible;
        if config.label == "quick" {
            config.transparent = false;
            config.background_color = None;
            config.window_effects = None;
        }
    }
    config
}

pub fn ensure_window<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
) -> tauri::Result<WebviewWindow<R>> {
    if let Some(window) = app.get_webview_window(label) {
        return Ok(window);
    }

    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == label)
        .cloned()
        .ok_or_else(|| {
            tauri::Error::AssetNotFound(format!("Window config for {label} not found"))
        })?;
    let config = platform_window_config(config, PathFlavor::current());
    #[cfg(target_os = "macos")]
    let (config, material) = {
        let mut config = config;
        let material = window_material::configure(&mut config, window_material::glass_available());
        (config, material)
    };
    let builder = WebviewWindowBuilder::from_config(app, &config)?;
    #[cfg(target_os = "macos")]
    let builder = if material == window_material::WindowMaterial::LiquidGlass {
        builder.initialization_script("document.addEventListener('DOMContentLoaded', () => document.documentElement.classList.add('native-liquid-glass'), { once: true });")
    } else {
        builder
    };
    let window = builder.build()?;
    #[cfg(target_os = "macos")]
    if material == window_material::WindowMaterial::LiquidGlass {
        window_material::install_glass(&window)?;
    }
    Ok(window)
}

/// Whether an exit request is only the last window closing (#630).
///
/// Windows are created on first use, so the main window is often the only one,
/// and Tauri ends the app with its last window. neati lives in the menu bar
/// instead. Quitting and the restart after an update carry a code.
pub(crate) fn is_last_window_closing(exit_code: Option<i32>) -> bool {
    exit_code.is_none()
}

/// Tracks a pending trailing tray release so a tray click that dismisses the
/// quick panel does not immediately reopen it on mouse-up.
#[derive(Default)]
pub(crate) struct QuickPanelVisibility {
    pending_tray_mouse_up: Mutex<bool>,
}

impl QuickPanelVisibility {
    fn arm_pending_tray_mouse_up(&self) {
        let mut pending = self
            .pending_tray_mouse_up
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        *pending = true;
    }

    fn clear_pending_tray_mouse_up(&self) {
        let mut pending = self
            .pending_tray_mouse_up
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        *pending = false;
    }

    /// Consumes and clears the pending trailing release flag, returning true if one was armed.
    fn take_pending_tray_mouse_up(&self) -> bool {
        let mut pending = self
            .pending_tray_mouse_up
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let was_pending = *pending;
        *pending = false;
        was_pending
    }

    pub(crate) fn on_tray_mouse_down(&self, visible: bool) {
        if visible {
            self.arm_pending_tray_mouse_up();
        } else {
            self.clear_pending_tray_mouse_up();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayToggle {
    Show,
    Hide,
}

fn tray_toggle_action(visible: bool) -> TrayToggle {
    if visible {
        TrayToggle::Hide
    } else {
        TrayToggle::Show
    }
}

pub(crate) fn hide_quick_panel<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("quick") {
        let _ = window.hide();
    }
}

/// Toggles the quick panel between shown and hidden.
pub(crate) fn toggle_quick_panel(app: &AppHandle, tray_rect: Option<Rect>) {
    let window = match ensure_window(app, "quick") {
        Ok(window) => window,
        Err(error) => {
            crate::diagnostics::report_startup_failure(
                "The quick panel could not be created",
                &error.to_string(),
            );
            return;
        }
    };
    let visible = window.is_visible().unwrap_or(false);

    match tray_toggle_action(visible) {
        TrayToggle::Hide => {
            let _ = window.hide();
        }
        TrayToggle::Show => {
            if let Err(error) = show_quick_panel_tracked(app, &window, tray_rect) {
                crate::diagnostics::report_startup_failure(
                    "The quick panel could not be shown",
                    &error.to_string(),
                );
            }
        }
    }
}

/// Handles tray mouse-up events. If this mouse-up is the tail of a tray press
/// that already dismissed the panel on mouse-down, it is suppressed.
pub(crate) fn handle_tray_mouse_up(app: &AppHandle, tray_rect: Option<Rect>) {
    let visibility = app.state::<QuickPanelVisibility>();
    if visibility.take_pending_tray_mouse_up() {
        return;
    }
    toggle_quick_panel(app, tray_rect);
}

/// Shows the main window, reporting a failure where the user can see it.
///
/// Every user-initiated path goes through this: dropping the error would leave
/// a machine whose webview runtime is missing, too old, or policy-blocked with
/// a tray icon and no explanation.
pub fn show_main_window_or_report(app: &AppHandle) {
    if let Err(error) = show_main_window(app) {
        crate::diagnostics::report_startup_failure(
            "The main window could not be created",
            &error.to_string(),
        );
    }
}

pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let window = ensure_window(app, "main")?;
    let _ = window.unminimize();
    window.show()?;
    let _ = window.set_focus();
    if app.get_webview_window("quick").is_some() {
        hide_quick_panel(app);
    }
    Ok(())
}

fn tray_anchor(rect: &Rect, scale_factor: f64) -> PhysicalPosition<f64> {
    let position: PhysicalPosition<f64> = rect.position.to_physical(scale_factor);
    let size: tauri::PhysicalSize<f64> = rect.size.to_physical(scale_factor);
    PhysicalPosition::new(position.x + size.width, position.y + size.height)
}

fn monitor_containing_point(
    monitors: &[tauri::Monitor],
    point: PhysicalPosition<f64>,
) -> Option<&tauri::Monitor> {
    monitors.iter().find(|monitor| {
        let origin = monitor.position();
        let bounds = monitor.size();
        point.x >= f64::from(origin.x)
            && point.x < f64::from(origin.x + bounds.width as i32)
            && point.y >= f64::from(origin.y)
            && point.y < f64::from(origin.y + bounds.height as i32)
    })
}

fn quick_panel_position(
    anchor: PhysicalPosition<f64>,
    panel_size: PhysicalSize<u32>,
    work_area_origin: PhysicalPosition<i32>,
    work_area_size: PhysicalSize<u32>,
) -> PhysicalPosition<i32> {
    let max_x = work_area_origin.x + work_area_size.width as i32 - panel_size.width as i32;
    let max_y = work_area_origin.y + work_area_size.height as i32 - panel_size.height as i32;
    let work_area_bottom = work_area_origin.y + work_area_size.height as i32;
    let below = anchor.y.round() as i32 + 6;
    // Open away from the taskbar edge: below the anchor only when the panel
    // fits inside the work area, otherwise above it.
    let y = if below + panel_size.height as i32 <= work_area_bottom {
        below
    } else {
        anchor.y.round() as i32 - panel_size.height as i32 - 6
    };
    PhysicalPosition::new(
        (anchor.x.round() as i32 - panel_size.width as i32)
            .clamp(work_area_origin.x, max_x.max(work_area_origin.x)),
        y.clamp(work_area_origin.y, max_y.max(work_area_origin.y)),
    )
}

fn quick_panel_size(desired: PhysicalSize<u32>, work_area: PhysicalSize<u32>) -> PhysicalSize<u32> {
    const EDGE_INSET: u32 = 16;
    PhysicalSize::new(
        desired
            .width
            .min(work_area.width.saturating_sub(EDGE_INSET)),
        desired
            .height
            .min(work_area.height.saturating_sub(EDGE_INSET)),
    )
}

fn quick_panel_display_size(
    current_size: PhysicalSize<u32>,
    current_scale: f64,
    configured_size: LogicalSize<f64>,
    target_scale: f64,
    work_area: PhysicalSize<u32>,
) -> PhysicalSize<u32> {
    let logical_height = f64::from(current_size.height) / current_scale;
    let desired = LogicalSize::new(
        configured_size.width,
        logical_height.min(configured_size.height),
    )
    .to_physical(target_scale);
    quick_panel_size(desired, work_area)
}

fn show_quick_panel(window: &WebviewWindow, tray_rect: Option<Rect>) -> tauri::Result<()> {
    if let Some(rect) = tray_rect {
        if let Ok(current_size) = window.outer_size() {
            // Logical tray rectangles need a scale factor before the monitor
            // can be selected. Use the window's factor provisionally, then
            // recompute with the tray monitor's own factor, which differs in
            // mixed-DPI setups.
            let provisional_scale = window.scale_factor().unwrap_or(1.0);
            let provisional_anchor = tray_anchor(&rect, provisional_scale);
            let monitors = window.available_monitors().unwrap_or_default();
            let target =
                if let Some(monitor) = monitor_containing_point(&monitors, provisional_anchor) {
                    let anchor = tray_anchor(&rect, monitor.scale_factor());
                    let work_area = monitor.work_area();
                    let configured_size = window
                        .app_handle()
                        .config()
                        .app
                        .windows
                        .iter()
                        .find(|config| config.label == "quick")
                        .map(|config| LogicalSize::new(config.width, config.height))
                        .unwrap_or_else(|| {
                            LogicalSize::new(
                                f64::from(current_size.width) / provisional_scale,
                                f64::from(current_size.height) / provisional_scale,
                            )
                        });
                    // Keep the content-fitted height across hides. The frontend
                    // recomputes it when visible content changes; native show
                    // converts it for this monitor and clamps to its work area.
                    let size = quick_panel_display_size(
                        current_size,
                        provisional_scale,
                        configured_size,
                        monitor.scale_factor(),
                        work_area.size,
                    );
                    window.set_size(size)?;
                    quick_panel_position(anchor, size, work_area.position, work_area.size)
                } else {
                    PhysicalPosition::new(
                        provisional_anchor.x.round() as i32 - current_size.width as i32,
                        provisional_anchor.y.round() as i32 + 6,
                    )
                };
            let _ = window.set_position(target);
        }
    }
    window.show()?;
    let _ = window.set_focus();
    Ok(())
}

/// Shows the quick panel and clears any pending trailing release.
fn show_quick_panel_tracked(
    app: &AppHandle,
    window: &WebviewWindow,
    tray_rect: Option<Rect>,
) -> tauri::Result<()> {
    show_quick_panel(window, tray_rect)?;
    app.state::<QuickPanelVisibility>()
        .clear_pending_tray_mouse_up();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_last_window_closing;
    use super::platform_window_config;
    use super::quick_panel_display_size;
    use super::quick_panel_position;
    use super::quick_panel_size;
    use super::tray_toggle_action;
    use super::QuickPanelVisibility;
    use super::TrayToggle;
    use neati_platform::path_algebra::PathFlavor;
    use tauri::utils::config::Color;
    use tauri::utils::config::WindowConfig;
    use tauri::utils::TitleBarStyle;
    use tauri::{LogicalSize, PhysicalPosition, PhysicalSize};

    #[test]
    fn only_the_last_window_closing_leaves_the_app_running() {
        assert!(is_last_window_closing(None));
        assert!(!is_last_window_closing(Some(0)), "Quit neati");
        assert!(
            !is_last_window_closing(Some(tauri::RESTART_EXIT_CODE)),
            "the restart after an update"
        );
    }

    #[test]
    fn quick_panel_is_right_aligned_below_tray_icon() {
        let position = quick_panel_position(
            PhysicalPosition::new(1_500.0, 48.0),
            PhysicalSize::new(720, 1_040),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(3_456, 2_234),
        );
        assert_eq!(position, PhysicalPosition::new(780, 54));
    }

    #[test]
    fn quick_panel_opens_above_the_anchor_when_the_work_area_ends() {
        // The work area excludes a bottom taskbar, so an anchor near the
        // taskbar must place the panel above it instead of under the cursor.
        let position = quick_panel_position(
            PhysicalPosition::new(100.0, 1_900.0),
            PhysicalSize::new(720, 1_040),
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(3_456, 2_234),
        );
        assert_eq!(position, PhysicalPosition::new(0, 854));
    }

    #[test]
    fn quick_panel_respects_a_work_area_origin_on_a_secondary_display() {
        let position = quick_panel_position(
            PhysicalPosition::new(-100.0, 60.0),
            PhysicalSize::new(720, 600),
            PhysicalPosition::new(-1_920, 25),
            PhysicalSize::new(1_920, 1_015),
        );
        assert_eq!(position, PhysicalPosition::new(-820, 66));
    }

    #[test]
    fn quick_panel_grows_to_its_configured_size_and_fits_smaller_displays() {
        let configured = PhysicalSize::new(800, 1_480);
        assert_eq!(
            quick_panel_size(configured, PhysicalSize::new(2_000, 1_800)),
            configured
        );
        assert_eq!(
            quick_panel_size(configured, PhysicalSize::new(700, 1_100)),
            PhysicalSize::new(684, 1_084)
        );
    }

    #[test]
    fn quick_panel_keeps_its_fitted_height_when_reopened_or_moved() {
        let configured = LogicalSize::new(400.0, 740.0);

        assert_eq!(
            quick_panel_display_size(
                PhysicalSize::new(800, 1_040),
                2.0,
                configured,
                2.0,
                PhysicalSize::new(2_000, 1_800),
            ),
            PhysicalSize::new(800, 1_040),
        );
        assert_eq!(
            quick_panel_display_size(
                PhysicalSize::new(800, 1_040),
                2.0,
                configured,
                1.0,
                PhysicalSize::new(2_000, 1_800),
            ),
            PhysicalSize::new(400, 520),
        );
        assert_eq!(
            quick_panel_display_size(
                PhysicalSize::new(800, 1_040),
                2.0,
                configured,
                1.0,
                PhysicalSize::new(400, 480),
            ),
            PhysicalSize::new(384, 464),
        );
    }

    #[test]
    fn windows_window_config_uses_the_native_caption_bar() {
        let config: WindowConfig = serde_json::from_str(
            r#"{
                "label": "main",
                "title": "neati",
                "decorations": true,
                "transparent": false,
                "titleBarStyle": "Overlay"
            }"#,
        )
        .expect("parse window config");
        let adapted = platform_window_config(config, PathFlavor::Windows);

        assert_eq!(adapted.title_bar_style, TitleBarStyle::Visible);
        assert!(adapted.decorations);
    }

    #[test]
    fn windows_quick_window_is_not_transparent() {
        let config: WindowConfig = serde_json::from_str(
            r#"{
                "label": "quick",
                "title": "neati Quick",
                "decorations": false,
                "transparent": true,
                "alwaysOnTop": true
            }"#,
        )
        .expect("parse window config");
        let adapted = platform_window_config(config, PathFlavor::Windows);

        assert!(
            !adapted.transparent,
            "WebView2 does not composite a transparent undecorated window"
        );
        assert!(!adapted.decorations);
        assert!(adapted.always_on_top);
        assert_eq!(adapted.background_color, None);
        assert_eq!(adapted.window_effects, None);
    }

    #[test]
    fn macos_window_config_is_left_alone() {
        let config: WindowConfig = serde_json::from_str(
            r#"{
                "label": "main",
                "title": "neati",
                "decorations": true,
                "transparent": false,
                "titleBarStyle": "Overlay"
            }"#,
        )
        .expect("parse window config");
        let adapted = platform_window_config(config, PathFlavor::Posix);
        assert_eq!(adapted.title_bar_style, TitleBarStyle::Overlay);

        let quick: WindowConfig = serde_json::from_str(
            r#"{"label": "quick", "title": "neati Quick", "transparent": true}"#,
        )
        .expect("parse window config");
        let adapted_quick = platform_window_config(quick, PathFlavor::Posix);
        assert!(adapted_quick.transparent);
        assert_eq!(adapted_quick.background_color, Some(Color(0, 0, 0, 0)));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_vibrancy_fallback_preserves_each_windows_material_and_corners() {
        let quick: WindowConfig = serde_json::from_str(r#"{"label":"quick","transparent":true}"#)
            .expect("parse quick window config");
        let adapted = platform_window_config(quick, PathFlavor::Posix);
        let effects = adapted.window_effects.expect("native popover material");
        assert_eq!(effects.effects, vec![tauri::utils::WindowEffect::Popover]);
        assert_eq!(effects.radius, Some(20.0));
        assert_eq!(effects.state, Some(tauri::utils::WindowEffectState::Active));

        let main: WindowConfig =
            serde_json::from_str(r#"{"label":"main"}"#).expect("parse main window config");
        let main = platform_window_config(main, PathFlavor::Posix);
        assert!(main.transparent);
        assert_eq!(main.title_bar_style, TitleBarStyle::Visible);
        let main_effects = main.window_effects.expect("native sidebar material");
        assert_eq!(
            main_effects.effects,
            vec![tauri::utils::WindowEffect::Sidebar]
        );
        assert_eq!(main_effects.radius, None, "macOS owns main window corners");
    }

    #[test]
    fn tray_toggle_action_distinguishes_open_and_close() {
        assert_eq!(tray_toggle_action(false), TrayToggle::Show);
        assert_eq!(tray_toggle_action(true), TrayToggle::Hide);
    }

    #[test]
    fn a_consumed_click_clears_the_dismissal_marker() {
        let visibility = QuickPanelVisibility::default();
        assert!(!visibility.take_pending_tray_mouse_up());

        // Arm on mouse-down while visible.
        visibility.on_tray_mouse_down(true);
        assert!(visibility.take_pending_tray_mouse_up());

        // Consuming it once clears it, so the next query returns false.
        assert!(!visibility.take_pending_tray_mouse_up());
    }

    #[test]
    fn quick_panel_visibility_state_machine_handles_dismissal_and_reopen() {
        let visibility = QuickPanelVisibility::default();
        let mut visible = false;

        // 1. hidden -> tray click (down + up) -> shown
        assert!(!visible);
        visibility.on_tray_mouse_down(visible);
        assert!(!visibility.take_pending_tray_mouse_up());
        visible = true;

        // 2. shown -> user clicks tray icon: mouse-down dismisses and arms suppression
        assert!(visible);
        visibility.on_tray_mouse_down(visible);
        visible = false; // mouse-down hid the panel

        // 3. trailing mouse-up from the same tray click arrives -> suppressed
        assert!(visibility.take_pending_tray_mouse_up());
        assert!(!visible);

        // 4. next genuine tray click (down + up) -> shown immediately
        visibility.on_tray_mouse_down(visible);
        assert!(!visibility.take_pending_tray_mouse_up());
        visible = true;
        assert!(visible);
    }

    #[test]
    fn quick_panel_dismissal_outside_tray_reopens_immediately_on_subsequent_click() {
        let visibility = QuickPanelVisibility::default();

        // Panel was open, then an outside click caused focus loss and dismissed
        // the panel directly without any tray mouse-down event.
        let visible = false;
        // Notice: on_tray_mouse_down is NOT called.

        // Immediate subsequent tray click (even 0ms later) must open the panel without suppression:
        visibility.on_tray_mouse_down(visible);
        assert!(!visibility.take_pending_tray_mouse_up());
        let action = tray_toggle_action(visible);
        assert_eq!(action, TrayToggle::Show);
    }

    #[test]
    fn long_press_on_tray_icon_still_suppresses_trailing_mouse_up() {
        let visibility = QuickPanelVisibility::default();

        // Panel visible -> user presses down and holds long (no TTL expiration)
        visibility.on_tray_mouse_down(true);

        // Trailing release is still recognized as the tail of dismissal and suppressed:
        assert!(visibility.take_pending_tray_mouse_up());

        // And a subsequent click when hidden opens normally:
        visibility.on_tray_mouse_down(false);
        assert!(!visibility.take_pending_tray_mouse_up());
        assert_eq!(tray_toggle_action(false), TrayToggle::Show);
    }

    #[test]
    fn abandoned_tray_press_cleared_by_next_press_when_hidden() {
        let visibility = QuickPanelVisibility::default();

        // User pressed down on tray while visible, then dragged cursor away (mouse-up never delivered to tray).
        visibility.on_tray_mouse_down(true);

        // Next interaction: user clicks tray while panel is hidden.
        // Mouse-down while hidden immediately clears any stale pending state.
        visibility.on_tray_mouse_down(false);
        assert!(!visibility.take_pending_tray_mouse_up());
        assert_eq!(tray_toggle_action(false), TrayToggle::Show);
    }
}
