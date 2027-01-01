//! Everything the UI can call. Keep these thin: logic lives in `audio` and `radio_browser`.

use std::time::Duration;

use tauri::State;

use crate::audio::Player;
use crate::audio::check::{self, StreamCheck};
use crate::audio::eq::EqSettings;
use crate::error::{AppError, AppResult};
use crate::favorites::{self, FileDialogText};
use crate::media_controls::{self, MediaInfo};
use crate::radio_browser::models::{Category, SearchQuery, Station, VoteResult};
use crate::radio_browser::{CategoryKind, RadioBrowser};
use crate::startup::{self, StartupState};
use crate::tray::{self, TrayInfo, TrayState};

/// Ids of stations the user added by URL start with this (made in `src/lib/customStation.ts`).
const CUSTOM_ID_PREFIX: &str = "custom-";

/// Starts a station: reports the click to Radio Browser (required by its usage rules), then
/// plays the resolved stream URL. A failed click never blocks playback. Stations the user added by
/// URL aren't in the directory, so they play right away.
#[tauri::command]
pub async fn play_station(
    player: State<'_, Player>,
    rb: State<'_, RadioBrowser>,
    stationuuid: String,
    url: String,
) -> AppResult<()> {
    let resolved = if stationuuid.starts_with(CUSTOM_ID_PREFIX) {
        None
    } else {
        rb.click(&stationuuid).await.unwrap_or_else(|e| {
            log::warn!("click report failed for {stationuuid}: {e}");
            None
        })
    };
    let url = resolved.unwrap_or(url);
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(AppError::Audio("This station has no playable stream address".into()));
    }
    player.play(stationuuid, url);
    Ok(())
}

/// Connects to a stream or playlist link and decodes its first sound, without playing it. Returns
/// the station's name and format.
#[tauri::command]
pub async fn check_stream(url: String) -> AppResult<StreamCheck> {
    tauri::async_runtime::spawn_blocking(move || check::check(&url))
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(AppError::Audio)
}

#[tauri::command]
pub fn stop(player: State<'_, Player>) {
    player.stop();
}

/// Stops the radio after this many minutes, fading it out; `None` turns the sleep timer off.
#[tauri::command]
pub fn set_sleep_timer(player: State<'_, Player>, minutes: Option<u32>) {
    player.set_sleep_timer(minutes.map(|m| Duration::from_secs(u64::from(m) * 60)));
}

/// `volume` is the slider position, 0.0..=1.0.
#[tauri::command]
pub fn set_volume(player: State<'_, Player>, volume: f32) {
    player.set_volume(volume);
}

#[tauri::command]
pub fn set_muted(player: State<'_, Player>, muted: bool) {
    player.set_muted(muted);
}

/// Volume normalization between stations, on or off.
#[tauri::command]
pub fn set_normalize_volume(player: State<'_, Player>, on: bool) {
    player.set_normalize(on);
}

#[tauri::command]
pub fn set_equalizer(player: State<'_, Player>, settings: EqSettings) {
    player.set_eq(settings);
}

#[tauri::command]
pub fn is_buffering(player: State<'_, Player>) -> bool {
    player.is_buffering()
}

#[tauri::command]
pub async fn search_stations(rb: State<'_, RadioBrowser>, query: SearchQuery) -> AppResult<Vec<Station>> {
    rb.search(&query).await.map_err(AppError::RadioBrowser)
}

#[tauri::command]
pub async fn list_categories(
    rb: State<'_, RadioBrowser>,
    kind: String,
    limit: Option<u32>,
) -> AppResult<Vec<Category>> {
    let kind = match kind.as_str() {
        "tags" => CategoryKind::Tags,
        "countries" => CategoryKind::Countries,
        "languages" => CategoryKind::Languages,
        other => return Err(AppError::RadioBrowser(format!("unknown category kind: {other}"))),
    };
    rb.categories(kind, limit.unwrap_or(100)).await.map_err(AppError::RadioBrowser)
}

#[tauri::command]
pub async fn stations_by_uuid(rb: State<'_, RadioBrowser>, uuids: Vec<String>) -> AppResult<Vec<Station>> {
    rb.stations_by_uuid(&uuids).await.map_err(AppError::RadioBrowser)
}

#[tauri::command]
pub async fn vote_station(rb: State<'_, RadioBrowser>, stationuuid: String) -> AppResult<VoteResult> {
    rb.vote(&stationuuid).await.map_err(AppError::RadioBrowser)
}

/// The user's preferred UI languages as BCP 47 tags, most preferred first. Read from the OS rather
/// than the webview, which reports English on macOS for apps without bundle localizations.
#[tauri::command]
pub fn system_locales() -> Vec<String> {
    crate::locale::system_locales()
}

/// Updates the tray menu: station, song or state, and the labels in the UI language.
#[tauri::command]
pub fn set_tray_info(app: tauri::AppHandle, info: TrayInfo) {
    if let Err(e) = tray::set_info(&app, info) {
        log::warn!("can't update the tray menu: {e}");
    }
}

/// Updates the system media controls (MPRIS, Windows media flyout, macOS Now Playing).
#[tauri::command]
pub fn set_media_info(app: tauri::AppHandle, info: MediaInfo) {
    media_controls::set_info(&app, info);
}

/// The current "close to tray" setting (the platform default until the UI sends the saved one).
#[tauri::command]
pub fn close_to_tray(state: State<'_, TrayState>) -> bool {
    state.close_to_tray()
}

#[tauri::command]
pub fn set_close_to_tray(state: State<'_, TrayState>, on: bool) {
    state.set_close_to_tray(on);
}

/// Turns the weekly schedule's once-a-minute tick on or off.
#[tauri::command]
pub fn set_schedule_clock(app: tauri::AppHandle, on: bool) {
    crate::schedule_clock::set_enabled(&app, on);
}

/// Whether the system starts the app at sign-in; None where it can't be asked (Flatpak).
#[tauri::command]
pub async fn startup_enabled() -> Option<bool> {
    startup::is_enabled()
}

/// Registers the app to start (and play) at sign-in, or removes it. `reason` is for desktops that
/// ask the user first; the answer may take a while, so this waits on its own thread.
#[tauri::command]
pub async fn set_startup_enabled(on: bool, reason: String) -> AppResult<()> {
    tauri::async_runtime::spawn_blocking(move || startup::set_enabled(on, &reason))
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
        .map_err(AppError::Startup)
}

/// True once if this launch came from the system's startup.
#[tauri::command]
pub fn take_startup_launch(state: State<'_, StartupState>) -> bool {
    state.take()
}

/// Asks where to save the favorites file and writes it. `false` means the user cancelled.
#[tauri::command]
pub async fn export_favorites(
    window: tauri::WebviewWindow,
    stations: Vec<Station>,
    file_name: String,
    text: FileDialogText,
) -> AppResult<bool> {
    favorites::export(window, stations, file_name, text).await
}

/// Asks for a favorites file and returns its stations; `None` means the user cancelled. The UI adds
/// them to the favorites.
#[tauri::command]
pub async fn import_favorites(window: tauri::WebviewWindow, text: FileDialogText) -> AppResult<Option<Vec<Station>>> {
    favorites::import(window, text).await
}
