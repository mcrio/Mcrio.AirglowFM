//! macOS: Now Playing (Control Center, the menu bar's Now Playing item, the media keys and AirPods).
//! Everything runs on the main thread, as MediaPlayer expects.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSMutableDictionary, NSNumber, NSString};
use objc2_media_player::{
    MPMediaItemPropertyArtist, MPMediaItemPropertyTitle, MPNowPlayingInfoCenter, MPNowPlayingInfoPropertyIsLiveStream,
    MPNowPlayingPlaybackState, MPRemoteCommand, MPRemoteCommandCenter, MPRemoteCommandEvent,
    MPRemoteCommandHandlerStatus,
};
use tauri::{AppHandle, Runtime};

use super::{Action, Command, Handler, MediaInfo, Playback};

/// Called from `setup`, on the main thread.
pub fn start<R: Runtime>(_app: &AppHandle<R>, handler: Handler) {
    // SAFETY: main thread; the commands live as long as the app.
    unsafe {
        let center = MPRemoteCommandCenter::sharedCommandCenter();
        add_target(&center.playCommand(), &handler, Command::Play);
        add_target(&center.pauseCommand(), &handler, Command::Pause);
        add_target(&center.togglePlayPauseCommand(), &handler, Command::Toggle);
        add_target(&center.stopCommand(), &handler, Command::Stop);
        // A live stream: next, previous and seeking stay disabled (they have no targets).
    }
}

unsafe fn add_target(command: &MPRemoteCommand, handler: &Handler, which: Command) {
    let handler = handler.clone();
    let block = RcBlock::new(move |_event: NonNull<MPRemoteCommandEvent>| {
        handler(Action::Playback(which));
        MPRemoteCommandHandlerStatus::Success
    });
    // SAFETY: called on the main thread; the block is copied by MediaPlayer.
    unsafe {
        command.setEnabled(true);
        let _target = command.addTargetWithHandler(&block);
    }
}

pub fn update<R: Runtime>(app: &AppHandle<R>, info: MediaInfo) {
    if let Err(e) = app.run_on_main_thread(move || apply(&info)) {
        log::warn!("can't update the media controls: {e}");
    }
}

fn apply(info: &MediaInfo) {
    // SAFETY: main thread; the keys are MediaPlayer's own constants and the values match their types.
    unsafe {
        let center = MPNowPlayingInfoCenter::defaultCenter();
        let (title, subtitle) = info.lines();
        let Some(title) = title else {
            center.setNowPlayingInfo(None);
            center.setPlaybackState(MPNowPlayingPlaybackState::Stopped);
            return;
        };
        let now_playing = NSMutableDictionary::<NSString, AnyObject>::new();
        let title = NSString::from_str(title);
        now_playing.insert(MPMediaItemPropertyTitle, AsRef::<AnyObject>::as_ref(&*title));
        if let Some(subtitle) = subtitle {
            let subtitle = NSString::from_str(subtitle);
            now_playing.insert(MPMediaItemPropertyArtist, AsRef::<AnyObject>::as_ref(&*subtitle));
        }
        let live = NSNumber::new_bool(true);
        now_playing.insert(MPNowPlayingInfoPropertyIsLiveStream, AsRef::<AnyObject>::as_ref(&*live));
        center.setNowPlayingInfo(Some(&now_playing));
        center.setPlaybackState(match info.playback {
            Playback::Playing => MPNowPlayingPlaybackState::Playing,
            Playback::Paused => MPNowPlayingPlaybackState::Paused,
            Playback::Stopped => MPNowPlayingPlaybackState::Stopped,
        });
    }
}
