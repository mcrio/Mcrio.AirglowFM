//! The tray (notification area / menu bar) icon and the "close to tray" behaviour.
//!
//! The menu shows the station and song, Play/Stop, Show window, Hide window and Quit. "Show window"
//! is always there, because a window that is open but buried behind other windows needs bringing
//! to the front too (and the tray can't tell reliably whether it is: clicking the taskbar takes
//! focus away from it); "Hide window" is added while the window is open. The UI owns the player
//! state and the translations, so it sends both through `set_tray_info`; Play/Stop is sent back to
//! the UI as the `tray://toggle-play` event. Left-click toggles the window where the platform
//! reports clicks (Windows, macOS): it hides a window that was in front, and brings any other one
//! to the front. Linux trays (StatusNotifierItem) open the menu instead.
//! GNOME shows no tray without an extension, so nothing here may be the only way back to the window:
//! a second launch shows the running window (single-instance plugin, see `lib.rs`).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

/// Sent to the UI when Play/Stop is picked in the tray menu.
pub const TOGGLE_PLAY_EVENT: &str = "tray://toggle-play";

const TRAY_ID: &str = "main";
const ID_TOGGLE: &str = "toggle-play";
const ID_SHOW: &str = "show-window";
const ID_HIDE: &str = "hide-window";
const ID_QUIT: &str = "quit";

/// What the menu shows, in the UI language.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayInfo {
    /// Station name, or None before anything was picked.
    pub station: Option<String>,
    /// Song title or a state such as "Reconnecting…".
    pub status: Option<String>,
    /// True while playing or connecting: the toggle reads Stop.
    pub playing: bool,
    pub labels: TrayLabels,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayLabels {
    pub play: String,
    pub stop: String,
    pub show: String,
    pub hide: String,
    pub quit: String,
}

impl Default for TrayInfo {
    /// English until the UI has loaded and sent its own.
    fn default() -> Self {
        Self {
            station: None,
            status: None,
            playing: false,
            labels: TrayLabels {
                play: "Play".into(),
                stop: "Stop".into(),
                show: "Show window".into(),
                hide: "Hide window".into(),
                quit: "Quit".into(),
            },
        }
    }
}

/// Managed state: the latest menu contents and the "close to tray" setting.
pub struct TrayState {
    info: Mutex<TrayInfo>,
    close_to_tray: AtomicBool,
    /// Whether the menu currently offers "Hide window".
    menu_says_shown: AtomicBool,
    /// Whether the main window has keyboard focus, and when it last lost it.
    focus: Mutex<Focus>,
}

#[derive(Clone, Copy, Default)]
struct Focus {
    focused: bool,
    lost_at: Option<Instant>,
}

/// A tray click on Windows takes focus from the window (the taskbar becomes active on mouse down)
/// before the click arrives; a window that lost focus this recently counts as in front.
const CLICK_FOCUS_GRACE: Duration = Duration::from_millis(700);

impl Focus {
    fn in_front(self, now: Instant) -> bool {
        self.focused || self.lost_at.is_some_and(|t| now.saturating_duration_since(t) < CLICK_FOCUS_GRACE)
    }
}

impl TrayState {
    pub fn new() -> Self {
        Self {
            info: Mutex::new(TrayInfo::default()),
            // Off by default on every platform: closing the window quits. Users can turn it on in
            // Settings; the UI sends their saved choice at startup.
            close_to_tray: AtomicBool::new(false),
            menu_says_shown: AtomicBool::new(true),
            focus: Mutex::new(Focus::default()),
        }
    }
    pub fn close_to_tray(&self) -> bool {
        self.close_to_tray.load(Ordering::Relaxed)
    }
    pub fn set_close_to_tray(&self, on: bool) {
        self.close_to_tray.store(on, Ordering::Relaxed);
    }
}

pub fn create<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Airglow FM")
        .menu(&build_menu(app, &TrayInfo::default())?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            ID_TOGGLE => {
                if let Err(e) = app.emit(TOGGLE_PLAY_EVENT, ()) {
                    log::warn!("can't send the tray's play/stop: {e}");
                }
            }
            ID_SHOW => show_window(app),
            ID_HIDE => hide_window(app),
            ID_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                toggle_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    // Linux trays read the icon from a file. The default (/run/user) isn't shared with the host
    // under Flatpak; the app's cache folder is.
    #[cfg(target_os = "linux")]
    if let Ok(dir) = app.path().app_cache_dir() {
        builder = builder.temp_dir_path(dir);
    }
    builder.build(app)?;
    Ok(())
}

/// Called by the UI whenever the station, song, state or language changes.
pub fn set_info<R: Runtime>(app: &AppHandle<R>, info: TrayInfo) -> tauri::Result<()> {
    if let Ok(mut current) = app.state::<TrayState>().info.lock() {
        *current = info;
    }
    refresh(app)
}

/// Called on the main window's focus changes; remembers them for the tray icon's left-click.
pub fn focus_changed<R: Runtime>(app: &AppHandle<R>, focused: bool) {
    if let Ok(mut focus) = app.state::<TrayState>().focus.lock() {
        focus.focused = focused;
        if !focused {
            focus.lost_at = Some(Instant::now());
        }
    }
    sync_visibility(app);
}

/// Rebuilds the menu only if the window was shown or hidden since (minimized, restored). Cheap
/// enough to call on every window event.
pub fn sync_visibility<R: Runtime>(app: &AppHandle<R>) {
    let shown = main_window(app).is_some_and(|w| is_shown(&w));
    if app.state::<TrayState>().menu_says_shown.load(Ordering::Relaxed) != shown {
        let _ = refresh(app);
    }
}

/// Rebuilds the menu from the latest info and the window's visibility.
pub fn refresh<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return Ok(()) };
    let info = app.state::<TrayState>().info.lock().map(|i| i.clone()).unwrap_or_default();
    tray.set_menu(Some(build_menu(app, &info)?))?;
    set_tooltip(&tray, &info)
}

fn set_tooltip<R: Runtime>(tray: &TrayIcon<R>, info: &TrayInfo) -> tauri::Result<()> {
    let tooltip = match (&info.station, &info.status) {
        (Some(station), Some(status)) => format!("{station}\n{status}"),
        (Some(station), None) => station.clone(),
        _ => "Airglow FM".into(),
    };
    tray.set_tooltip(Some(tooltip))
}

fn build_menu<R: Runtime>(app: &AppHandle<R>, info: &TrayInfo) -> tauri::Result<Menu<R>> {
    let menu = Menu::new(app)?;
    if let Some(station) = &info.station {
        menu.append(&MenuItem::new(app, menu_text(station), false, None::<&str>)?)?;
        if let Some(status) = info.status.as_deref().filter(|s| !s.is_empty()) {
            menu.append(&MenuItem::new(app, menu_text(status), false, None::<&str>)?)?;
        }
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    let toggle = if info.playing { &info.labels.stop } else { &info.labels.play };
    menu.append(&MenuItem::with_id(app, ID_TOGGLE, toggle, info.station.is_some(), None::<&str>)?)?;
    let shown = main_window(app).is_some_and(|w| is_shown(&w));
    app.state::<TrayState>().menu_says_shown.store(shown, Ordering::Relaxed);
    menu.append(&MenuItem::with_id(app, ID_SHOW, &info.labels.show, true, None::<&str>)?)?;
    if shown {
        menu.append(&MenuItem::with_id(app, ID_HIDE, &info.labels.hide, true, None::<&str>)?)?;
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, ID_QUIT, &info.labels.quit, true, None::<&str>)?)?;
    Ok(menu)
}

/// Menu labels: long song titles cut to a readable width, and `&` kept literal (GTK and Windows
/// read it as a mnemonic marker).
fn menu_text(s: &str) -> String {
    const MAX_CHARS: usize = 60;
    let mut text: String = s.chars().take(MAX_CHARS).collect();
    if s.chars().count() > MAX_CHARS {
        text.push('…');
    }
    text.replace('&', "&&")
}

fn main_window<R: Runtime>(app: &AppHandle<R>) -> Option<WebviewWindow<R>> {
    app.get_webview_window("main")
}

fn is_shown<R: Runtime>(window: &WebviewWindow<R>) -> bool {
    window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
}

/// Brings the window back (restored and focused).
pub fn show_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = main_window(app) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    let _ = refresh(app);
}

/// Hides the window; the radio keeps playing.
pub fn hide_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = main_window(app) {
        let _ = window.hide();
    }
    let _ = refresh(app);
}

/// Left-click on the tray icon: hides the window if it was in front, otherwise brings it there
/// (also when it is open but behind other windows).
fn toggle_window<R: Runtime>(app: &AppHandle<R>) {
    let focus = app.state::<TrayState>().focus.lock().map(|f| *f).unwrap_or_default();
    match main_window(app) {
        Some(window) if is_shown(&window) && focus.in_front(Instant::now()) => hide_window(app),
        _ => show_window(app),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_just_lost_focus_counts_as_in_front() {
        let now = Instant::now();
        assert!(Focus { focused: true, lost_at: None }.in_front(now));
        assert!(!Focus { focused: false, lost_at: None }.in_front(now));
        let just_now = Focus { focused: false, lost_at: Some(now) };
        assert!(just_now.in_front(now + Duration::from_millis(200)));
        assert!(!just_now.in_front(now + Duration::from_secs(2)));
    }

    #[test]
    fn menu_text_escapes_ampersands_and_shortens() {
        assert_eq!(menu_text("Rock & Roll"), "Rock && Roll");
        let long = "x".repeat(80);
        assert_eq!(menu_text(&long).chars().count(), 61);
    }
}
