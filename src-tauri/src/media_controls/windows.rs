//! Windows: System Media Transport Controls (the media flyout next to the volume, the lock screen
//! and the media keys), tied to the main window. Everything runs on the main thread; the button
//! handler is called on a background thread and only passes the command on.

use std::cell::RefCell;

use tauri::{AppHandle, Manager, Runtime};
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton,
    SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, Ref, Result, factory};

use super::{Action, Command, Handler, MediaInfo, Playback};

thread_local! {
    static CONTROLS: RefCell<Option<SystemMediaTransportControls>> = const { RefCell::new(None) };
}

pub fn start<R: Runtime>(app: &AppHandle<R>, handler: Handler) {
    let Some(window) = app.get_webview_window("main") else { return };
    let created =
        window.hwnd().map_err(|e| e.to_string()).and_then(|hwnd| create(hwnd, handler).map_err(|e| e.to_string()));
    match created {
        Ok(controls) => CONTROLS.with(|c| *c.borrow_mut() = Some(controls)),
        Err(e) => log::warn!("media controls (SMTC) unavailable: {e}"),
    }
}

pub fn update<R: Runtime>(app: &AppHandle<R>, info: MediaInfo) {
    let applied = app.run_on_main_thread(move || {
        CONTROLS.with(|c| {
            if let Some(Err(e)) = c.borrow().as_ref().map(|controls| apply(controls, &info)) {
                log::warn!("can't update the media controls: {e}");
            }
        })
    });
    if let Err(e) = applied {
        log::warn!("can't update the media controls: {e}");
    }
}

fn create(hwnd: windows::Win32::Foundation::HWND, handler: Handler) -> Result<SystemMediaTransportControls> {
    let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd) }?;
    // A live stream: no next, previous, seeking or rewinding.
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsStopEnabled(true)?;
    controls.SetIsNextEnabled(false)?;
    controls.SetIsPreviousEnabled(false)?;
    controls.SetIsFastForwardEnabled(false)?;
    controls.SetIsRewindEnabled(false)?;
    // Hidden until a station is picked.
    controls.SetIsEnabled(false)?;
    controls.ButtonPressed(&TypedEventHandler::new(
        move |_: Ref<'_, SystemMediaTransportControls>,
              args: Ref<'_, SystemMediaTransportControlsButtonPressedEventArgs>| {
            let command = match args.ok()?.Button()? {
                SystemMediaTransportControlsButton::Play => Command::Play,
                SystemMediaTransportControlsButton::Pause => Command::Pause,
                SystemMediaTransportControlsButton::Stop => Command::Stop,
                _ => return Ok(()),
            };
            handler(Action::Playback(command));
            Ok(())
        },
    ))?;
    Ok(controls)
}

fn apply(controls: &SystemMediaTransportControls, info: &MediaInfo) -> Result<()> {
    let (title, subtitle) = info.lines();
    if title.is_none() {
        return controls.SetIsEnabled(false);
    }
    controls.SetIsEnabled(true)?;
    controls.SetPlaybackStatus(match info.playback {
        Playback::Playing => MediaPlaybackStatus::Playing,
        Playback::Paused => MediaPlaybackStatus::Paused,
        Playback::Stopped => MediaPlaybackStatus::Stopped,
    })?;
    let display = controls.DisplayUpdater()?;
    display.ClearAll()?;
    display.SetType(MediaPlaybackType::Music)?;
    let music = display.MusicProperties()?;
    music.SetTitle(&HSTRING::from(title.unwrap_or_default()))?;
    music.SetArtist(&HSTRING::from(subtitle.unwrap_or_default()))?;
    if let Some(url) = info.art_url() {
        // Loaded by Windows itself; a logo it can't read just leaves the default artwork.
        if let Ok(thumbnail) =
            Uri::CreateUri(&HSTRING::from(url)).and_then(|uri| RandomAccessStreamReference::CreateFromUri(&uri))
        {
            display.SetThumbnail(&thumbnail)?;
        }
    }
    display.Update()
}
