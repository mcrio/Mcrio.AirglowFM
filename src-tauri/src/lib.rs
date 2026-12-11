//! Airglow FM backend: audio playback and the Radio Browser client.
//! Favorites, recents and settings are persisted by the UI through `tauri-plugin-store`.

mod audio;
mod commands;
mod error;
mod locale;
mod radio_browser;

use tauri::{Emitter, LogicalSize, Manager, WebviewWindow};

use audio::eq::EqSettings;
use audio::{EventSink, Player};
use radio_browser::RadioBrowser;

/// Event name for `audio::PlayerEvent`s.
pub const PLAYER_EVENT: &str = "player://event";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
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
            // The window is created hidden: it is shrunk to fit the screen before anyone sees it, and
            // on Linux GTK would otherwise map it with its client-side frame and keep the frame's
            // shadow margins as extra content size once decorations are off.
            if let Some(window) = app.get_webview_window("main") {
                if let Err(e) = fit_to_screen(&window) {
                    log::warn!("can't fit the window to the screen: {e}");
                }
                window.show()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::play_station,
            commands::stop,
            commands::set_volume,
            commands::set_muted,
            commands::set_equalizer,
            commands::is_buffering,
            commands::search_stations,
            commands::list_categories,
            commands::stations_by_uuid,
            commands::vote_station,
            commands::system_locales,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Airglow FM");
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
