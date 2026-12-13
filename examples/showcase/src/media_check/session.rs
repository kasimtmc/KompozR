//! The media session's check (stage 17 V6b), after the engine's or the picture's steps, on the same playback: a
//! playback bound to the platform's session (kompoz-media-session's MediaSessionBinding), what the system's controls
//! are shown read back from where the system keeps it, and their commands — sent the way the system sends them —
//! driving the playback; unbound, nothing shown or handled.
//!
//! - The web: the browser's `navigator.mediaSession`, its handlers called as the browser calls them.
//! - Android: Media3's session, through a framework controller of it (the system's media session service and back);
//!   then the app's media library as Android Auto browses and plays it ([`library`]).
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
        p.set_playlist(items(crate::clip_extension()), initializeplayer_state = InitialPlayerState::PAUSE)
    );
    until("the session's first item", 20, || p.has_media() && p.duration_ms() > 3_900).await?;
    let result = platform_steps(&p).await;
    #[cfg(target_os = "android")]
    let result = match result {
        Ok(()) => library::steps(&p).await,
        failed => failed,
    };
    binding.close();
    result?;
    unbound().await?;
    #[cfg(target_os = "android")]
    library::own_player().await?;
    Ok(())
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

/// The media library on Android (stage 17 V6c): a tree of the bundled media shown (kompoz-media-session's
/// MediaLibraryBinding), browsed and played through a browser bound to the app's playback service — the way Android
/// Auto does — by `:kompoz-media`'s check (KompozMediaLibraryCheck): every folder's children with their flags, titles,
/// artwork (read back through the artwork provider, an unknown key refused) and style hints; a Media3 browser's root
/// and a search; an item played by id, which the app is asked to play (its folder from it on) and plays. Then, the
/// app's library and session gone, the service's own player plays from the tree it kept on disk.
#[cfg(target_os = "android")]
mod library {
    use super::{say, until};
    use crate::Res;
    use kompoz::media_session::{LibraryContentStyle, LibraryItem, LibraryPlayRequest};
    use kompoz::platform::android::media_session::{library_check, library_check_result};
    use kompoz::prelude::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn tree() -> LibraryItem {
        let clip = |n: u8| Res::get_uri(format!("files/video/ornek-{n}.{}", crate::clip_extension()));
        let cover = Res::get_uri("drawable/landscape.png");
        LibraryItem {
            browsable_style: Some(LibraryContentStyle::GRID),
            ..LibraryItem::folder(
                "kompoz",
                "KompozR",
                vec![
                    LibraryItem {
                        playable_style: Some(LibraryContentStyle::LIST),
                        artwork_uri: Some(cover.clone()),
                        ..LibraryItem::folder(
                            "klipler",
                            "Klipler",
                            vec![
                                LibraryItem {
                                    artist: Some("KompozR".into()),
                                    artwork_uri: Some(cover),
                                    group_title: Some("Örnekler".into()),
                                    ..LibraryItem::playable("ornek-1", "Renk çubukları", clip(1))
                                },
                                LibraryItem::playable("ornek-2", "Top", clip(2)),
                            ],
                        )
                    },
                    LibraryItem {
                        artist: Some("KompozR".into()),
                        ..LibraryItem::playable(
                            "ezgi",
                            "Ezgi",
                            Res::get_uri(format!("files/audio/ezgi.{}", crate::audio_extension())),
                        )
                    },
                ],
            )
        }
    }

    /// The check's lines once it is done: it ends itself when a step stalls (30 s without one done), so it is
    /// waited for as long as it goes on — a busy emulator's player may take long to start —, five minutes at most.
    async fn checked(own: bool, play: &str, search: &str) -> Result<Vec<Vec<String>>, String> {
        if !library_check(own, play, search) {
            return Err("the library check couldn't start".into());
        }
        let mut lines = None;
        for _ in 0..300 * 20 {
            if let Some(l) = library_check_result() {
                lines = Some(l);
                break;
            }
            delay_ms(50).await;
        }
        let lines = lines.ok_or("the library check didn't end")?;
        for line in lines.lines() {
            say(&format!("library: {}", line.replace('\t', " | ")));
        }
        let lines: Vec<Vec<String>> = lines.lines().map(|l| l.split('\t').map(String::from).collect()).collect();
        if let Some(failed) = lines.iter().find(|l| l[0] == "failed") {
            return Err(format!("the library check failed: {failed:?}"));
        }
        Ok(lines)
    }

    /// The first line of `kind` (whose third field is `key`, when given).
    fn line<'a>(lines: &'a [Vec<String>], kind: &str, key: Option<&str>) -> Result<&'a [String], String> {
        lines
            .iter()
            .find(|l| l[0] == kind && key.is_none_or(|k| l.get(2).is_some_and(|x| x == k)))
            .map(Vec::as_slice)
            .ok_or_else(|| format!("no {kind} {key:?} line in {lines:?}"))
    }

    pub async fn steps(p: &MediaPlaybackState) -> Result<(), String> {
        let requests: Rc<RefCell<Vec<LibraryPlayRequest>>> = Rc::default();
        let (asked, playback) = (requests.clone(), p.clone());
        let binding = MediaLibraryBinding::new(
            tree(),
            Rc::new(move |request: LibraryPlayRequest| {
                asked.borrow_mut().push(request.clone());
                kompoz::named_args!(playback.set_playlist(request.media_items(), start_index = request.start_index));
            }),
            platform_media_library(),
        );
        let result = browse(p, &requests).await;
        binding.close();
        result
    }

    async fn browse(p: &MediaPlaybackState, requests: &RefCell<Vec<LibraryPlayRequest>>) -> Result<(), String> {
        let lines = checked(false, "ornek-2", "top").await?;
        // (the root: its browsable children shown as a grid (2), search supported)
        let root = &lines[0];
        if root[..] != ["root", "kompoz", "2", "0", "true"] {
            return Err(format!("the browser's root: {root:?}"));
        }
        // (flags: 1 browsable, 2 playable; the artwork as a content: URI; the folder's playable children as a list
        // (1); the group title)
        let folder = line(&lines, "item", Some("klipler"))?;
        let first = line(&lines, "item", Some("ornek-1"))?;
        if folder[1..] != ["kompoz", "klipler", "1", "Klipler", "", "content", "1", ""]
            || first[1..] != ["klipler", "ornek-1", "2", "Renk çubukları", "KompozR", "content", "0", "Örnekler"]
            || line(&lines, "item", Some("ezgi"))?[3] != "2"
            || line(&lines, "item", Some("ornek-2"))?[3] != "2"
        {
            return Err(format!("the browser's tree: {lines:?}"));
        }
        let art = line(&lines, "art", None)?;
        if art[1].parse::<i64>().unwrap_or(0) <= 0 || art[2] != "true" {
            return Err(format!("the artwork read back: {art:?}"));
        }
        say("the library browsed as Android Auto does: its folders, items, flags, artwork and style hints");
        if line(&lines, "media3", None)?[1..] != ["kompoz", "klipler,ezgi"]
            || line(&lines, "search", None)?[1] != "ornek-2"
        {
            return Err(format!("Media3's browser: {lines:?}"));
        }
        say("Media3's browser: the root's children and a search");
        let playing = line(&lines, "playing", None)?;
        let asked = requests.borrow().clone();
        let ids = |r: &LibraryPlayRequest| r.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        if playing[1] != "Top"
            || asked.len() != 1
            || ids(&asked[0]) != ["ornek-1", "ornek-2"]
            || asked[0].start_index != 1
        {
            return Err(format!("played from the browser: {playing:?}, the app was asked {asked:?}"));
        }
        until("the browser's item playing", 10, || p.is_playing() && p.current_index() == 1).await?;
        p.pause();
        say("an item played from the browser: the app asked for its folder from it on, and plays it");
        Ok(())
    }

    /// The service's own player: the app's library and session gone, the tree on disk played.
    pub async fn own_player() -> Result<(), String> {
        let lines = checked(true, "ezgi", "ezgi").await?;
        let playing = line(&lines, "playing", None)?;
        if playing[1] != "Ezgi" || line(&lines, "paused", None).is_err() || line(&lines, "stopped", None).is_err() {
            return Err(format!("the service's own player: {lines:?}"));
        }
        say("without the app's library, the service's own player plays the tree kept on disk");
        Ok(())
    }
}
