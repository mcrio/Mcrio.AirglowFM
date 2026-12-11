//! Airglow FM backend: audio playback and the Radio Browser client.
//! Favorites, recents and settings are persisted by the UI through `tauri-plugin-store`.

mod audio;
mod commands;
mod error;
mod radio_browser;

use tauri::{Emitter, Manager};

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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Airglow FM");
}
