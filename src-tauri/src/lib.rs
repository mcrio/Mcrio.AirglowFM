//! Airglow FM backend: audio playback and the Radio Browser client.
//! Favorites, recents and settings are persisted by the UI through `tauri-plugin-store`.

mod audio;
mod commands;
mod error;
mod favorites;
mod locale;
mod media_controls;
mod radio_browser;
mod schedule_clock;
mod startup;
mod tray;

use tauri::{Emitter, LogicalSize, Manager, WebviewWindow, WindowEvent};

use audio::eq::EqSettings;
use audio::{EventSink, Player};
use radio_browser::RadioBrowser;

/// Event name for `audio::PlayerEvent`s.
pub const PLAYER_EVENT: &str = "player://event";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Registered first: a second launch only brings the running window back. That matters most where
    // the tray icon can be hidden (GNOME without an extension) and the window was closed to the tray.
    // A launch at sign-in, when the desktop has already restored the app, starts the radio instead.
    let single_instance = tauri_plugin_single_instance::Builder::new().callback(|app, args, _cwd| {
        if startup::is_startup_launch(&args) {
            startup::relaunched(app);
        } else {
            tray::show_window(app);
        }
    });
    // Inside Flatpak the sandbox may only own D-Bus names under the app id.
    #[cfg(target_os = "linux")]
    let single_instance = match std::env::var("FLATPAK_ID") {
        Ok(id) if !id.is_empty() => single_instance.dbus_id(id),
        _ => single_instance,
    };
    let app = tauri::Builder::default()
        .plugin(single_instance.build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let events = EventSink::new(move |event| {
                if let Err(e) = handle.emit(PLAYER_EVENT, &event) {
                    log::warn!("can't emit player event: {e}");
                }
            });
            // The UI sends the saved volume and EQ on startup; these are just safe defaults.
            app.manage(Player::new(events, 0.6, EqSettings::default()));
            app.manage(RadioBrowser::new()?);
            app.manage(tray::TrayState::new());
            app.manage(schedule_clock::ScheduleClock::default());
            app.manage(startup::StartupState::new());
            #[cfg(not(debug_assertions))]
            std::thread::spawn(startup::refresh);
            // Without a tray (GNOME without an extension, or no StatusNotifier host) the app still
            // works; "close to tray" then just hides the window, and a second launch shows it.
            if let Err(e) = tray::create(app.handle()) {
                log::warn!("can't create the tray icon: {e}");
            }
            // The window is created hidden: it is shrunk to fit the screen before anyone sees it, and
            // on Linux GTK would otherwise map it with its client-side frame and keep the frame's
            // shadow margins as extra content size once decorations are off.
            if let Some(window) = app.get_webview_window("main") {
                if let Err(e) = fit_to_screen(&window) {
                    log::warn!("can't fit the window to the screen: {e}");
                }
                window.show()?;
            }
            // After the window: Windows ties its media controls to it.
            media_controls::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                if window.state::<tray::TrayState>().close_to_tray() {
                    api.prevent_close();
                    tray::hide_window(window.app_handle());
                }
            }
            // Keeps "Hide window" in the tray menu right after minimizing or restoring, and tells the
            // tray's left-click whether the window is in front.
            WindowEvent::Focused(focused) if window.label() == "main" => {
                tray::focus_changed(window.app_handle(), *focused)
            }
            WindowEvent::Focused(_) | WindowEvent::Resized(_) => tray::sync_visibility(window.app_handle()),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::play_station,
            commands::check_stream,
            commands::stop,
            commands::set_sleep_timer,
            commands::set_volume,
            commands::set_muted,
            commands::set_normalize_volume,
            commands::set_equalizer,
            commands::is_buffering,
            commands::search_stations,
            commands::list_categories,
            commands::stations_by_uuid,
            commands::vote_station,
            commands::system_locales,
            commands::set_tray_info,
            commands::set_media_info,
            commands::close_to_tray,
            commands::set_close_to_tray,
            commands::set_schedule_clock,
            commands::startup_enabled,
            commands::set_startup_enabled,
            commands::take_startup_launch,
            commands::export_favorites,
            commands::import_favorites,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Airglow FM");
    app.run(|_app, _event| {
        // macOS: clicking the Dock icon brings back a window that was closed to the tray.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { has_visible_windows: false, .. } = _event {
            tray::show_window(_app);
        }
    });
}

/// Room left for panels and docks when the platform can't report the work area (Wayland reports the
/// whole monitor).
const UNKNOWN_PANEL_HEIGHT: f64 = 48.0;

/// Shrinks the window's height (never below its configured minimum) so the whole window fits the
/// monitor's work area, then centers it again. The width stays as configured.
fn fit_to_screen(window: &WebviewWindow) -> tauri::Result<()> {
    // Before the window is mapped, Wayland knows neither its monitor nor a primary one.
    let monitor = match window.current_monitor()?.or(window.primary_monitor()?) {
        Some(monitor) => Some(monitor),
        None => window.available_monitors()?.into_iter().next(),
    };
    let Some(monitor) = monitor else {
        return Ok(());
    };
    let scale = monitor.scale_factor();
    let mut available = monitor.work_area().size.to_logical::<f64>(scale).height;
    if monitor.work_area().size == *monitor.size() {
        available -= UNKNOWN_PANEL_HEIGHT;
    }
    let inner = window.inner_size()?.to_logical::<f64>(scale);
    let outer = window.outer_size()?.to_logical::<f64>(scale);
    let frame = (outer.height - inner.height).max(0.0);
    let fitted = (available - frame).floor();
    if inner.height > fitted {
        window.set_size(LogicalSize::new(inner.width, fitted))?;
        window.center()?;
    }
    Ok(())
}
