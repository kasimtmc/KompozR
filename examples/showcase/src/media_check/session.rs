//! The media session's check (stage 17 V6b), after the engine's or the picture's steps, on the same playback: a
//! playback bound to the platform's session (kompoz-media-session's MediaSessionBinding), what the system's controls
//! are shown read back from where the system keeps it, and their commands — sent the way the system sends them —
//! driving the playback; unbound, nothing shown or handled.
//!
//! - The web: the browser's `navigator.mediaSession`, its handlers called as the browser calls them.
//! - Android: the framework's MediaSession, through its controller (the system's media session service and back).
//! - Linux: the MPRIS player on the session bus, read and driven as a desktop's media applet does (KompozR's own
//!   D-Bus client): `cargo xtask`'s runs give it a bus of its own.
//! - Windows and macOS: the session is bound, but what SMTC and Now Playing show isn't read back here (their tests do:
//!   kompoz-platform's windows::media_control and tests/now_playing.rs).

use super::say;
use crate::Res;
use kompoz::prelude::*;

/// Waits (50 ms at a time, `seconds` at most) for `done`.
async fn until(what: &str, seconds: u64, done: impl Fn() -> bool) -> Result<(), String> {
    for _ in 0..seconds * 20 {
        if done() {
            return Ok(());
        }
        delay_ms(50).await;
    }
    Err(format!("timed out waiting for {what}"))
}

/// The two clips as a playlist the session shows: the first with an artist and an artwork.
fn items(extension: &str) -> Vec<MediaItem> {
    vec![
        MediaItem {
            title: Some("Renk çubukları".into()),
            artist: Some("KompozR".into()),
            artwork_uri: Some("https://example.org/kapak.png".into()),
            ..MediaItem::new(Res::get_uri(format!("files/video/ornek-1.{extension}")))
        },
        MediaItem {
            title: Some("Top".into()),
            ..MediaItem::new(Res::get_uri(format!("files/video/ornek-2.{extension}")))
        },
    ]
}

/// The session's steps on this platform.
pub async fn steps(p: MediaPlaybackState) -> Result<(), String> {
    let binding = MediaSessionBinding::new(p.clone(), platform_media_session());
    kompoz::named_args!(
        p.set_playlist(items(crate::clip_extension), initializeplayer_state = InitialPlayerState::PAUSE)
    );
    until("the session's first item", 20, || p.has_media() && p.duration_ms() > 3_900).await?;
    let result = platform_steps(&p).await;
    binding.close();
    result?;
    unbound().await
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
async fn platform_steps(p: &MediaPlaybackState) -> Result<(), String> {
    use kompoz::platform::web::media_session::{act, shown};
    until("the session's first item shown", 20, || {
        shown().is_some_and(|s| s.title == "Renk çubukları" && s.duration.is_some_and(|d| (3.9..4.2).contains(&d)))
    })
    .await?;
    let s = shown().ok_or("no navigator.mediaSession")?;
    if s.artist != "KompozR" || s.artwork != "https://example.org/kapak.png" || s.playback_state != "paused" {
        return Err(format!("the session shows {s:?}"));
    }
    say("the browser's media session shows the item, its artist and artwork, paused, its duration");
    let acted = |action: &str, value: f64| {
        if act(action, value) { Ok(()) } else { Err(format!("no handler of {action}")) }
    };
    acted("play", 0.0)?;
    until("play from the session", 10, || p.is_playing()).await?;
    until("shown playing", 10, || shown().is_some_and(|s| s.playback_state == "playing")).await?;
    acted("pause", 0.0)?;
    until("pause from the session", 10, || !p.is_playing()).await?;
    acted("seekto", 2.0)?;
    until("seekto from the session", 10, || (p.position_ms() - 2_000).abs() < 50).await?;
    until("the position shown", 10, || shown().and_then(|s| s.position).is_some_and(|x| (x - 2.0).abs() < 0.01))
        .await?;
    acted("seekbackward", 1.0)?;
    until("seekbackward from the session", 10, || (p.position_ms() - 1_000).abs() < 50).await?;
    acted("seekforward", 0.5)?;
    until("seekforward from the session", 10, || (p.position_ms() - 1_500).abs() < 50).await?;
    say("the session's play, pause, seekto, seekbackward and seekforward drive the playback");
    acted("nexttrack", 0.0)?;
    until("nexttrack from the session", 20, || p.current_index() == 1 && p.has_media()).await?;
    until("the next item shown", 10, || shown().is_some_and(|s| s.title == "Top" && s.artwork.is_empty())).await?;
    acted("previoustrack", 0.0)?;
    until("previoustrack from the session", 20, || p.current_index() == 0 && p.has_media()).await?;
    acted("play", 0.0)?;
    until("playing again", 10, || p.is_playing()).await?;
    acted("stop", 0.0)?;
    until("stop from the session", 10, || !p.is_playing() && p.position_ms() == 0).await?;
    say("the session's nexttrack, previoustrack and stop drive the playlist");
    Ok(())
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
async fn unbound() -> Result<(), String> {
    use kompoz::platform::web::media_session::{act, shown};
    let s = shown().ok_or("no navigator.mediaSession")?;
    if s.playback_state != "none" || !s.title.is_empty() || act("play", 0.0) {
        return Err(format!("unbound, the session still shows {s:?} or handles play"));
    }
    say("unbound: the session shows nothing and handles nothing");
    Ok(())
}

#[cfg(target_os = "android")]
async fn platform_steps(p: &MediaPlaybackState) -> Result<(), String> {
    use kompoz::platform::android::media_session::control;
    // (what the system's side sees: title, artist, PlaybackState's state — 2 paused, 3 playing —, position,
    // duration, actions)
    let seen =
        || -> Vec<String> { control(None).map(|s| s.split('\t').map(String::from).collect()).unwrap_or_default() };
    until("the session's item seen by the system", 20, || {
        let s = seen();
        s.len() == 6 && s[0] == "Renk çubukları" && s[4].parse::<i64>().is_ok_and(|d| (3_900..4_200).contains(&d))
    })
    .await?;
    let s = seen();
    // (SKIP_TO_NEXT 32 there: a next item; SEEK_TO 256: a duration)
    let actions: i64 = s[5].parse().unwrap_or(0);
    if s[1] != "KompozR" || s[2] != "2" || actions & 32 == 0 || actions & 256 == 0 {
        return Err(format!("the system sees {s:?}"));
    }
    say("the media session: the system sees the item, its artist, paused, its duration and actions");
    control(Some(SessionCommand::Play)).ok_or("no session")?;
    until("play from the system's controls", 10, || p.is_playing()).await?;
    until("seen playing", 10, || seen().get(2).is_some_and(|s| s == "3")).await?;
    control(Some(SessionCommand::Pause));
    until("pause from the system's controls", 10, || !p.is_playing()).await?;
    control(Some(SessionCommand::SeekTo { position_ms: 2_000 }));
    until("a seek from the system's controls", 10, || (p.position_ms() - 2_000).abs() < 50).await?;
    control(Some(SessionCommand::SeekBy { offset_ms: -10_000 }));
    until("rewind from the system's controls", 10, || p.position_ms() < 50).await?;
    say("the system's play, pause, seek and rewind drive the playback");
    control(Some(SessionCommand::Next));
    until("next from the system's controls", 20, || p.current_index() == 1 && p.has_media()).await?;
    until("the next item seen", 10, || seen().first().is_some_and(|t| t == "Top")).await?;
    control(Some(SessionCommand::Previous));
    until("previous from the system's controls", 20, || p.current_index() == 0 && p.has_media()).await?;
    control(Some(SessionCommand::Play));
    until("playing again", 10, || p.is_playing()).await?;
    control(Some(SessionCommand::Stop));
    until("stop from the system's controls", 10, || !p.is_playing() && p.position_ms() == 0).await?;
    say("the system's next, previous and stop drive the playlist");
    Ok(())
}

#[cfg(target_os = "android")]
async fn unbound() -> Result<(), String> {
    if kompoz::platform::android::media_session::control(None).is_some() {
        return Err("unbound, a session is still there".into());
    }
    say("unbound: the media session released");
    Ok(())
}

#[cfg(target_os = "linux")]
mod mpris {
    use kompoz::media_control::MediaControlService;
    use kompoz::platform::linux::dbus::{Connection, Value};
    use std::time::Duration;

    pub const PATH: &str = "/org/mpris/MediaPlayer2";
    pub const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
    const TIMEOUT: Duration = Duration::from_secs(3);

    /// The desktop's side: a connection of its own to the session bus.
    pub struct Applet {
        bus: std::cell::RefCell<Connection>,
        pub name: String,
    }

    impl Applet {
        pub fn new() -> Result<Applet, String> {
            let bus = Connection::session().map_err(|e| format!("no session bus: {e}"))?;
            Ok(Applet { bus: std::cell::RefCell::new(bus), name: MediaControlService::default_bus_name() })
        }

        pub fn owned(&self) -> bool {
            let reply = self.bus.borrow_mut().call_method(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                vec![Value::str(self.name.clone())],
                TIMEOUT,
            );
            reply.ok().and_then(|r| r.first().and_then(Value::as_bool)).unwrap_or(false)
        }

        pub fn get(&self, name: &str) -> Option<Value> {
            self.bus.borrow_mut().get_property(&self.name, PATH, PLAYER, name, TIMEOUT).ok()
        }

        pub fn metadata(&self, key: &str) -> Option<Value> {
            self.get("Metadata")?.get(key).map(|v| v.unwrap_variants().clone())
        }

        pub fn call(&self, member: &str, args: Vec<Value>) -> Result<(), String> {
            let name = self.name.clone();
            self.bus
                .borrow_mut()
                .call_method(&name, PATH, PLAYER, member, args, TIMEOUT)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
    }
}

#[cfg(target_os = "linux")]
async fn platform_steps(p: &MediaPlaybackState) -> Result<(), String> {
    use kompoz::platform::linux::dbus::Value;
    if !kompoz::media_control::MediaControlService::is_available() {
        say("no media controls here (no MPRIS backend): the session not checked");
        return Ok(());
    }
    let applet = mpris::Applet::new()?;
    until("the MPRIS name", 10, || applet.owned()).await?;
    let title = || applet.metadata("xesam:title").and_then(|v| v.as_str().map(String::from));
    until("the item on MPRIS", 10, || title().as_deref() == Some("Renk çubukları")).await?;
    let artist = applet.metadata("xesam:artist");
    let length = applet.metadata("mpris:length").and_then(|v| v.as_i64()).unwrap_or(0);
    if artist != Some(Value::array(kompoz::platform::linux::dbus::Type::String, vec![Value::str("KompozR")]))
        || !(3_900_000..4_200_000).contains(&length)
        || applet.get("PlaybackStatus").and_then(|v| v.as_str().map(String::from)).as_deref() != Some("Paused")
    {
        return Err(format!("MPRIS shows {:?}", applet.get("Metadata")));
    }
    say(&format!("MPRIS ({}) shows the item, its artist and length, paused", applet.name));
    applet.call("PlayPause", vec![])?;
    until("PlayPause from MPRIS", 10, || p.is_playing()).await?;
    let status = || applet.get("PlaybackStatus").and_then(|v| v.as_str().map(String::from));
    until("Playing on MPRIS", 10, || status().as_deref() == Some("Playing")).await?;
    applet.call("Pause", vec![])?;
    until("Pause from MPRIS", 10, || !p.is_playing()).await?;
    let track = applet.metadata("mpris:trackid").and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    applet.call("SetPosition", vec![Value::path(track), Value::Int64(2_000_000)])?;
    until("SetPosition from MPRIS", 10, || (p.position_ms() - 2_000).abs() < 50).await?;
    applet.call("Seek", vec![Value::Int64(-1_000_000)])?;
    until("Seek from MPRIS", 10, || (p.position_ms() - 1_000).abs() < 50).await?;
    say("MPRIS's PlayPause, Pause, SetPosition and Seek drive the playback");
    applet.call("Next", vec![])?;
    until("Next from MPRIS", 20, || p.current_index() == 1 && p.has_media()).await?;
    let title = || applet.metadata("xesam:title").and_then(|v| v.as_str().map(String::from));
    until("the next item on MPRIS", 10, || title().as_deref() == Some("Top")).await?;
    applet.call("Previous", vec![])?;
    until("Previous from MPRIS", 20, || p.current_index() == 0 && p.has_media()).await?;
    applet.call("Play", vec![])?;
    until("Play from MPRIS", 10, || p.is_playing()).await?;
    applet.call("Stop", vec![])?;
    until("Stop from MPRIS", 10, || !p.is_playing() && p.position_ms() == 0).await?;
    say("MPRIS's Next, Previous, Play and Stop drive the playlist");
    Ok(())
}

#[cfg(target_os = "linux")]
async fn unbound() -> Result<(), String> {
    if !kompoz::media_control::MediaControlService::is_available() {
        return Ok(());
    }
    let applet = mpris::Applet::new()?;
    until("the MPRIS name gone", 10, || !applet.owned()).await?;
    say("unbound: the MPRIS player gone from the bus");
    Ok(())
}

#[cfg(any(windows, target_os = "macos"))]
async fn platform_steps(_: &MediaPlaybackState) -> Result<(), String> {
    say("the media session bound (what SMTC or Now Playing shows is their own tests')");
    Ok(())
}

#[cfg(any(windows, target_os = "macos"))]
async fn unbound() -> Result<(), String> {
    Ok(())
}
