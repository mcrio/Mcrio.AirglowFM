//! "Play when the computer starts": registers the app with the system's login startup, and tells
//! the UI when this launch came from there.
//!
//! The registered command carries [`STARTUP_ARG`], so only a launch at sign-in starts the radio;
//! opening the app by hand never does. Where the entry lives:
//! - Linux: `~/.config/autostart/airglow-fm.desktop`; inside Flatpak the Background portal writes it
//! - Windows: the `Run` key of the current user
//! - macOS: a launch agent in `~/Library/LaunchAgents`

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager, Runtime};

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod platform;
#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
mod platform {
    pub fn is_enabled() -> Result<Option<bool>, String> {
        Ok(None)
    }
    pub fn set_enabled(_on: bool, _reason: &str) -> Result<(), String> {
        Err("not supported on this system".into())
    }
}

/// Passed by the system's startup entry.
const STARTUP_ARG: &str = "--autostart";

/// Sent to the UI when a launch at sign-in found the app already running.
const STARTUP_EVENT: &str = "startup://play";

/// Managed state: a launch at sign-in that the UI hasn't acted on yet.
pub struct StartupState {
    pending: AtomicBool,
}

impl StartupState {
    pub fn new() -> Self {
        Self { pending: AtomicBool::new(is_startup_launch(std::env::args())) }
    }

    /// True once per launch at sign-in, so a reloaded UI doesn't start the radio again.
    pub fn take(&self) -> bool {
        self.pending.swap(false, Ordering::Relaxed)
    }
}

pub fn is_startup_launch<S: AsRef<str>>(args: impl IntoIterator<Item = S>) -> bool {
    args.into_iter().skip(1).any(|a| a.as_ref() == STARTUP_ARG)
}

/// A launch at sign-in while the app already runs (the desktop restored it with the session).
pub fn relaunched<R: Runtime>(app: &AppHandle<R>) {
    if let Some(state) = app.try_state::<StartupState>() {
        state.pending.store(true, Ordering::Relaxed);
    }
    if let Err(e) = app.emit(STARTUP_EVENT, ()) {
        log::warn!("can't tell the UI about the launch at sign-in: {e}");
    }
}

/// Whether the system starts the app at sign-in; None where it can't be asked (Flatpak).
pub fn is_enabled() -> Option<bool> {
    platform::is_enabled().unwrap_or_else(|e| {
        log::warn!("can't read the startup entry: {e}");
        None
    })
}

/// `reason` is shown by desktops that ask the user first (Flatpak).
pub fn set_enabled(on: bool, reason: &str) -> Result<(), String> {
    platform::set_enabled(on, reason)
}

/// Writes an existing entry again, so it follows an app that was moved or updated under another
/// file name (AppImage). An entry the user turned off in the system stays off.
#[cfg(not(debug_assertions))]
pub fn refresh() {
    if is_enabled() == Some(true)
        && let Err(e) = set_enabled(true, "")
    {
        log::warn!("can't refresh the startup entry: {e}");
    }
}

/// The running program, as the path the system should start.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn program() -> Result<String, String> {
    // An AppImage runs from a temporary mount; this is the file itself.
    #[cfg(target_os = "linux")]
    if let Some(path) = std::env::var("APPIMAGE").ok().filter(|p| !p.is_empty()) {
        return Ok(path);
    }
    let path = std::env::current_exe().map_err(|e| e.to_string())?;
    path.into_os_string().into_string().map_err(|_| "the app's path isn't valid Unicode".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_startup_argument_counts() {
        assert!(is_startup_launch(["airglow-fm", "--autostart"]));
        assert!(!is_startup_launch(["airglow-fm"]));
        assert!(!is_startup_launch(["--autostart"]));
    }
}
