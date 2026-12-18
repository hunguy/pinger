mod audio;
mod scheduler;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{
    image::Image,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    window::{Effect, EffectState, EffectsBuilder},
    AppHandle, Emitter, LogicalPosition, Manager, PhysicalPosition, PhysicalSize, Position, Rect,
    Size, State, WebviewWindow, WindowEvent,
};

use scheduler::{PingerConfig, SchedulerHandle, StateSnapshot, STATE_EVENT};

#[tauri::command]
fn get_state(scheduler: State<'_, SchedulerHandle>) -> StateSnapshot {
    scheduler.snapshot()
}

#[tauri::command]
fn start_session(
    app: AppHandle,
    scheduler: State<'_, SchedulerHandle>,
    config: PingerConfig,
) -> StateSnapshot {
    scheduler.start_session(&app, config)
}

#[tauri::command]
fn toggle_pause(app: AppHandle, scheduler: State<'_, SchedulerHandle>) -> StateSnapshot {
    scheduler.toggle_pause(&app)
}

#[tauri::command]
fn update_config(
    app: AppHandle,
    scheduler: State<'_, SchedulerHandle>,
    source: Option<String>,
    config: PingerConfig,
) -> StateSnapshot {
    scheduler.update_config(&app, source, config)
}

fn rect_to_logical(rect: Rect, scale: f64) -> (f64, f64, f64, f64) {
    let (x, y) = match rect.position {
        Position::Physical(PhysicalPosition { x, y }) => (x as f64 / scale, y as f64 / scale),
        Position::Logical(LogicalPosition { x, y }) => (x, y),
    };
    let (w, h) = match rect.size {
        Size::Physical(PhysicalSize { width, height }) => {
            (width as f64 / scale, height as f64 / scale)
        }
        Size::Logical(s) => (s.width, s.height),
    };
    (x, y, w, h)
}

fn position_popover_near_tray(window: &WebviewWindow, rect: Option<Rect>) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let win_size = window
        .outer_size()
        .map(|s| (s.width as f64 / scale, s.height as f64 / scale))
        .unwrap_or((420.0, 500.0));

    if let Some(r) = rect {
        let (rx, ry, rw, rh) = rect_to_logical(r, scale);
        let mut target_x = rx + (rw - win_size.0) / 2.0;
        let mut target_y = ry + rh + 6.0;

        if let Ok(Some(monitor)) = window.current_monitor() {
            let mon_pos = monitor.position();
            let mon_size = monitor.size();
            let mx = mon_pos.x as f64 / scale;
            let my = mon_pos.y as f64 / scale;
            let mw = mon_size.width as f64 / scale;
            let mh = mon_size.height as f64 / scale;

            target_x = target_x.clamp(mx + 8.0, (mx + mw - win_size.0 - 8.0).max(mx + 8.0));
            target_y = target_y.clamp(my + 24.0, (my + mh - win_size.1 - 8.0).max(my + 24.0));
        }

        let _ = window.set_position(Position::Logical(LogicalPosition::new(target_x, target_y)));
    }
}

fn show_popover(app: &AppHandle, rect: Option<Rect>) {
    if let Some(window) = app.get_webview_window("main") {
        position_popover_near_tray(&window, rect);
        let snap = app.state::<SchedulerHandle>().snapshot();
        let _ = app.emit(STATE_EVENT, snap);
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn toggle_popover(
    app: &AppHandle,
    rect: Option<Rect>,
    last_blur_hide: &Arc<Mutex<Option<Instant>>>,
) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        if visible {
            let _ = window.hide();
            return;
        }
        // If blur hid the popover right as the user clicked the tray icon, treat as close rather than reopen.
        if let Ok(guard) = last_blur_hide.lock() {
            if let Some(t) = *guard {
                if t.elapsed() < Duration::from_millis(250) {
                    return;
                }
            }
        }
        show_popover(app, rect);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let last_blur_hide: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));

    tauri::Builder::default()
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let scheduler = SchedulerHandle::spawn(app.handle().clone());
            app.manage(scheduler);

            let toggle_item = MenuItem::with_id(app, "toggle", "Show / Hide", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Pinger", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&toggle_item, &quit_item])?;

            // Template icon: black silhouette + alpha; macOS recolors it white/black
            // to match other menu-bar icons in light and dark appearance.
            let tray_icon = Image::from_bytes(include_bytes!("../icons/trayTemplate.png"))?;
            let blur_for_tray = Arc::clone(&last_blur_hide);
            let blur_for_window = Arc::clone(&last_blur_hide);

            let _tray = TrayIconBuilder::with_id("main-tray")
                .icon_templated(tray_icon)
                .tooltip("Pinger")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "toggle" => {
                        if let Some(window) = app.get_webview_window("main") {
                            if window.is_visible().unwrap_or(false) {
                                let _ = window.hide();
                            } else {
                                let rect = app
                                    .tray_by_id("main-tray")
                                    .and_then(|t| t.rect().ok().flatten());
                                show_popover(app, rect);
                            }
                        }
                    }
                    "quit" => {
                        app.state::<SchedulerHandle>().shutdown();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(move |tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        toggle_popover(tray.app_handle(), Some(rect), &blur_for_tray);
                    }
                })
                .build(app)?;

            if let Some(window) = app.get_webview_window("main") {
                // Dark frosted glass with rounded corners (reinforces tauri.conf windowEffects).
                let _ = window.set_effects(
                    EffectsBuilder::new()
                        .effect(Effect::HudWindow)
                        .state(EffectState::Active)
                        .radius(28.)
                        .build(),
                );

                let win_clone = window.clone();
                window.on_window_event(move |event| match event {
                    WindowEvent::Focused(false) => {
                        if let Ok(mut guard) = blur_for_window.lock() {
                            *guard = Some(Instant::now());
                        }
                        let _ = win_clone.hide();
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = win_clone.hide();
                    }
                    _ => {}
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            start_session,
            toggle_pause,
            update_config
        ])
        .run(tauri::generate_context!())
        .expect("error while running Pinger Tauri application");
}
