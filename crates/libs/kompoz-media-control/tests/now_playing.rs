//! (stage 17 V6b) The system's media controls on macOS for real (CI's macos runner): the app's Now Playing told a
//! track and its state, read back from MPNowPlayingInfoCenter (title, artist, album, duration, elapsed time, rate,
//! playback state), the remote commands enabled while listening and off after stop, the info cleared. On the main
//! thread, its run loop run (the info and command centers are changed on the main queue). macOS only.

#[cfg(target_os = "macos")]
mod macos {
    use kompoz_media_control::now_playing::NowPlaying;
    use kompoz_media_control::{MediaControlBackend, MediaMetadata, MediaPlaybackStatus};
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::NSString;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn run_until(done: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            kompoz_platform_sys::macos::sys::run_main_loop(Duration::from_millis(10));
            if done() {
                return true;
            }
        }
        false
    }

    fn info_value(key: &str) -> Option<Retained<AnyObject>> {
        // SAFETY: the info center's dictionary read on the main thread.
        unsafe {
            let center: Retained<AnyObject> = msg_send![class!(MPNowPlayingInfoCenter), defaultCenter];
            let info: Option<Retained<AnyObject>> = msg_send![&*center, nowPlayingInfo];
            let info = info?;
            msg_send![&*info, objectForKey: &*NSString::from_str(key)]
        }
    }

    fn text(key: &str) -> Option<String> {
        // SAFETY: an NSString's own description.
        info_value(key).map(|v| unsafe {
            let s: Retained<NSString> = msg_send![&*v, description];
            s.to_string()
        })
    }

    fn double(key: &str) -> Option<f64> {
        // SAFETY: an NSNumber's value.
        info_value(key).map(|v| unsafe { msg_send![&*v, doubleValue] })
    }

    fn playback_state() -> usize {
        // SAFETY: the center's getter.
        unsafe {
            let center: Retained<AnyObject> = msg_send![class!(MPNowPlayingInfoCenter), defaultCenter];
            msg_send![&*center, playbackState]
        }
    }

    fn play_enabled() -> bool {
        // SAFETY: the command center's play command's getter.
        unsafe {
            let center: Retained<AnyObject> = msg_send![class!(MPRemoteCommandCenter), sharedCommandCenter];
            let command: Retained<AnyObject> = msg_send![&*center, playCommand];
            msg_send![&*command, isEnabled]
        }
    }

    pub fn now_playing_shows_the_track_and_listens() {
        let now = NowPlaying::new();
        now.configure("", "KompozR Now Playing test");
        assert!(now.start(Arc::new(|_| {})));
        now.set_metadata(&MediaMetadata {
            title: Some("Şarkı".into()),
            artist: Some("Sanatçı".into()),
            album: Some("Albüm".into()),
            duration: Some(180_000),
            ..Default::default()
        });
        now.set_playback_state(MediaPlaybackStatus::PLAYING, Some(12_000));
        assert!(run_until(|| double("MPNowPlayingInfoPropertyElapsedPlaybackTime") == Some(12.0)), "the info shown");
        assert_eq!(text("title").as_deref(), Some("Şarkı"));
        assert_eq!(text("artist").as_deref(), Some("Sanatçı"));
        assert_eq!(text("albumTitle").as_deref(), Some("Albüm"));
        assert_eq!(double("playbackDuration"), Some(180.0));
        assert_eq!(double("MPNowPlayingInfoPropertyPlaybackRate"), Some(1.0));
        assert_eq!(playback_state(), 1, "playing");
        assert!(play_enabled(), "the remote commands enabled while listening");

        now.set_playback_state(MediaPlaybackStatus::PAUSED, None);
        assert!(run_until(|| playback_state() == 2), "paused");
        assert_eq!(double("MPNowPlayingInfoPropertyPlaybackRate"), Some(0.0));
        assert_eq!(double("MPNowPlayingInfoPropertyElapsedPlaybackTime"), Some(12.0), "kept");

        now.stop();
        assert!(run_until(|| !play_enabled()), "the commands off after stop");
        assert!(info_value("title").is_none(), "nothing shown");
        assert_eq!(playback_state(), 3, "stopped");
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    {
        kompoz_test_runner::run(&[(
            "now_playing_shows_the_track_and_listens",
            macos::now_playing_shows_the_track_and_listens,
        )]);
    }
}
