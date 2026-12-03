//! The system's media controls on macOS (kompoz-media-control's backend; Nucleus's nucleus_media_control_macos.m):
//! Now Playing — what plays shown in Control Center's Now Playing, the menu bar's and the Touch Bar's —
//! through `MPNowPlayingInfoCenter`, and the media keys and those controls' commands through
//! `MPRemoteCommandCenter`; objc2's messages over the MediaPlayer framework (its classes reached by name, its
//! constants declared here). The app's identity is its bundle's: nothing to configure.
//!
//! Every change of the info center and the command center is made on the main queue, as Nucleus does (they are the
//! main thread's); what the calls are given is plain data sent there. A cover is loaded on a thread of its own and
//! merged into the info only if no newer metadata came meanwhile (a counter says), so a slow cover never shows
//! over the next track's.

#![allow(unsafe_code)]

use block2::RcBlock;
use dispatch2::DispatchQueue;
use kompoz_media_control::{EventSink, MediaControlBackend, MediaControlEvent, MediaMetadata, MediaPlaybackStatus};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSNumber, NSSize, NSString};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

#[link(name = "MediaPlayer", kind = "framework")]
unsafe extern "C" {
    static MPMediaItemPropertyTitle: &'static NSString;
    static MPMediaItemPropertyArtist: &'static NSString;
    static MPMediaItemPropertyAlbumTitle: &'static NSString;
    static MPMediaItemPropertyPlaybackDuration: &'static NSString;
    static MPMediaItemPropertyArtwork: &'static NSString;
    static MPNowPlayingInfoPropertyElapsedPlaybackTime: &'static NSString;
    static MPNowPlayingInfoPropertyPlaybackRate: &'static NSString;
}

// MPNowPlayingPlaybackState.
const STATE_PLAYING: usize = 1;
const STATE_PAUSED: usize = 2;
const STATE_STOPPED: usize = 3;
/// MPRemoteCommandHandlerStatusSuccess.
const HANDLED: isize = 0;

/// What the info center shows, as plain data (built into its dictionary on the main queue).
#[derive(Clone, Debug, Default, PartialEq)]
struct Info {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    duration_s: Option<f64>,
}

/// A retained Objective-C object carried to the main queue (an image, an artwork, a command's target).
struct Carried(NonNull<AnyObject>);

// SAFETY: the objects carried (NSImage, MPMediaItemArtwork, a remote command's target token) are reference counted
// atomically and only used on the main queue once there; the pointer owns one retain, released where it ends.
unsafe impl Send for Carried {}

impl Carried {
    fn new(object: Retained<AnyObject>) -> Carried {
        Carried(NonNull::new(Retained::into_raw(object)).expect("a retained object isn't null"))
    }

    fn into_retained(self) -> Retained<AnyObject> {
        // SAFETY: the retain taken by `new`, given back once.
        unsafe { Retained::from_raw(self.0.as_ptr()).expect("not null") }
    }
}

/// The remote commands and the targets added to them (main queue only).
struct Targets(Vec<(&'static str, Carried)>);

/// The app's Now Playing (kompoz-media-control's backend on macOS).
pub struct NowPlaying {
    sink: Arc<Mutex<Option<EventSink>>>,
    /// Bumped by each metadata: a cover loaded for an older one is dropped.
    metadata_counter: Arc<AtomicU64>,
    targets: Arc<Mutex<Option<Targets>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn info_center() -> Retained<AnyObject> {
    // SAFETY: the MediaPlayer framework's shared center (linked above).
    unsafe { msg_send![class!(MPNowPlayingInfoCenter), defaultCenter] }
}

fn command_center() -> Retained<AnyObject> {
    // SAFETY: as above.
    unsafe { msg_send![class!(MPRemoteCommandCenter), sharedCommandCenter] }
}

/// The info center's dictionary now, mutable (empty if it has none).
fn current_info(center: &AnyObject) -> Retained<AnyObject> {
    // SAFETY: NSDictionary's and NSMutableDictionary's own messages.
    unsafe {
        let now: Option<Retained<AnyObject>> = msg_send![center, nowPlayingInfo];
        match now {
            Some(d) => msg_send![&*d, mutableCopy],
            None => msg_send![class!(NSMutableDictionary), dictionary],
        }
    }
}

fn set(dictionary: &AnyObject, key: &NSString, value: &AnyObject) {
    // SAFETY: a mutable dictionary given an object for a string key (copied).
    unsafe {
        let _: () = msg_send![dictionary, setObject: value, forKey: key];
    }
}

fn number(value: f64) -> Retained<NSNumber> {
    NSNumber::new_f64(value)
}

impl NowPlaying {
    pub fn new() -> NowPlaying {
        NowPlaying {
            sink: Arc::new(Mutex::new(None)),
            metadata_counter: Arc::new(AtomicU64::new(0)),
            targets: Arc::new(Mutex::new(None)),
        }
    }
}

impl Default for NowPlaying {
    fn default() -> Self {
        NowPlaying::new()
    }
}

/// A cover at `url` (a URL, or a path) loaded, its artwork merged into the info on the main queue unless metadata
/// newer than `counter` came meanwhile.
fn load_artwork(url: String, counter: u64, latest: Arc<AtomicU64>) {
    let _ = std::thread::Builder::new().name("kompoz-now-playing-art".into()).spawn(move || {
        autoreleasepool(|_| {
            // SAFETY: NSURL, NSImage and MPMediaItemArtwork made and asked on this thread (thread-safe classes); the
            // block keeps its image retained for as long as the artwork asks for it.
            let artwork = unsafe {
                let s = NSString::from_str(&url);
                let nsurl: Option<Retained<AnyObject>> = if url.contains("://") {
                    msg_send![class!(NSURL), URLWithString: &*s]
                } else {
                    msg_send![class!(NSURL), fileURLWithPath: &*s]
                };
                let Some(nsurl) = nsurl else { return };
                let image: Option<Retained<AnyObject>> =
                    msg_send![msg_send![class!(NSImage), alloc], initWithContentsOfURL: &*nsurl];
                let Some(image) = image else { return };
                let size: NSSize = msg_send![&*image, size];
                if size.width <= 0.0 || size.height <= 0.0 {
                    return;
                }
                let held = image.clone();
                let handler = RcBlock::new(move |_: NSSize| -> *mut AnyObject { Retained::as_ptr(&held) as *mut _ });
                let artwork: Option<Retained<AnyObject>> = msg_send![
                    msg_send![class!(MPMediaItemArtwork), alloc],
                    initWithBoundsSize: size,
                    requestHandler: &*handler
                ];
                let Some(artwork) = artwork else { return };
                Carried::new(artwork)
            };
            if latest.load(Ordering::SeqCst) != counter {
                drop(artwork.into_retained());
                return;
            }
            DispatchQueue::main().exec_async(move || {
                let artwork = artwork.into_retained();
                if latest.load(Ordering::SeqCst) != counter {
                    return;
                }
                let center = info_center();
                let info = current_info(&center);
                // SAFETY: the framework's constant key; the info center's own setter.
                unsafe {
                    set(&info, MPMediaItemPropertyArtwork, &artwork);
                    let _: () = msg_send![&*center, setNowPlayingInfo: &*info];
                }
            });
        });
    });
}

impl MediaControlBackend for NowPlaying {
    fn configure(&self, _bus_name: &str, _display_name: &str) {
        // (the app's identity is its bundle's)
    }

    fn set_metadata(&self, metadata: &MediaMetadata) {
        let info = Info {
            title: metadata.title.clone(),
            artist: metadata.artist.clone(),
            album: metadata.album.clone(),
            duration_s: metadata.duration.filter(|&d| d > 0).map(|d| d as f64 / 1000.0),
        };
        let counter = self.metadata_counter.fetch_add(1, Ordering::SeqCst) + 1;
        // (the whole info replaced: the previous track's cover goes; the position and rate are told after)
        DispatchQueue::main().exec_async(move || {
            autoreleasepool(|_| {
                let center = info_center();
                // SAFETY: a new mutable dictionary filled with the framework's constant keys, given to the center.
                unsafe {
                    let d: Retained<AnyObject> = msg_send![class!(NSMutableDictionary), dictionary];
                    let text = |key: &NSString, value: &Option<String>| {
                        if let Some(v) = value {
                            set(&d, key, &NSString::from_str(v));
                        }
                    };
                    text(MPMediaItemPropertyTitle, &info.title);
                    text(MPMediaItemPropertyArtist, &info.artist);
                    text(MPMediaItemPropertyAlbumTitle, &info.album);
                    if let Some(duration) = info.duration_s {
                        set(&d, MPMediaItemPropertyPlaybackDuration, &number(duration));
                    }
                    let _: () = msg_send![&*center, setNowPlayingInfo: &*d];
                }
            });
        });
        if let Some(cover) = metadata.cover_url.clone().filter(|c| !c.is_empty()) {
            load_artwork(cover, counter, self.metadata_counter.clone());
        }
    }

    fn set_playback_state(&self, status: MediaPlaybackStatus, position_ms: Option<i64>) {
        let state = match status {
            MediaPlaybackStatus::PLAYING => STATE_PLAYING,
            MediaPlaybackStatus::PAUSED => STATE_PAUSED,
            MediaPlaybackStatus::STOPPED => STATE_STOPPED,
        };
        let playing = status == MediaPlaybackStatus::PLAYING;
        DispatchQueue::main().exec_async(move || {
            autoreleasepool(|_| {
                let center = info_center();
                // SAFETY: the center's own setters; its dictionary copied, changed and given back.
                unsafe {
                    let _: () = msg_send![&*center, setPlaybackState: state];
                    let info = current_info(&center);
                    if let Some(ms) = position_ms {
                        set(&info, MPNowPlayingInfoPropertyElapsedPlaybackTime, &number(ms as f64 / 1000.0));
                    }
                    // (the rate: Control Center moves the elapsed time on by it between updates)
                    set(&info, MPNowPlayingInfoPropertyPlaybackRate, &number(if playing { 1.0 } else { 0.0 }));
                    let _: () = msg_send![&*center, setNowPlayingInfo: &*info];
                }
            });
        });
    }

    fn set_volume(&self, _volume: f64) {
        // (Now Playing has no app's volume: the system's is separate)
    }

    fn start(&self, events: EventSink) -> bool {
        *lock(&self.sink) = Some(events);
        let (sink, targets) = (self.sink.clone(), self.targets.clone());
        DispatchQueue::main().exec_async(move || {
            let mut held = lock(&targets);
            if held.is_some() {
                return;
            }
            let center = command_center();
            let mut added = Vec::new();
            let simple: [(&'static str, MediaControlEvent); 6] = [
                ("playCommand", MediaControlEvent::Play),
                ("pauseCommand", MediaControlEvent::Pause),
                ("togglePlayPauseCommand", MediaControlEvent::Toggle),
                ("stopCommand", MediaControlEvent::Stop),
                ("nextTrackCommand", MediaControlEvent::Next),
                ("previousTrackCommand", MediaControlEvent::Previous),
            ];
            let tell = move |event: MediaControlEvent| {
                if let Some(sink) = lock(&sink).clone() {
                    sink(event);
                }
            };
            autoreleasepool(|_| {
                for (name, event) in simple {
                    let tell = tell.clone();
                    let handler = RcBlock::new(move |_: NonNull<AnyObject>| -> isize {
                        tell(event.clone());
                        HANDLED
                    });
                    if let Some(target) = add_target(&center, name, &handler) {
                        added.push((name, target));
                    }
                }
                let tell = tell.clone();
                let handler = RcBlock::new(move |event: NonNull<AnyObject>| -> isize {
                    // SAFETY: the position command's events are MPChangePlaybackPositionCommandEvents.
                    let seconds: f64 = unsafe { msg_send![event.as_ref(), positionTime] };
                    tell(MediaControlEvent::SetPosition { position_ms: (seconds * 1000.0) as i64 });
                    HANDLED
                });
                if let Some(target) = add_target(&center, "changePlaybackPositionCommand", &handler) {
                    added.push(("changePlaybackPositionCommand", target));
                }
            });
            *held = Some(Targets(added));
        });
        true
    }

    fn stop(&self) {
        *lock(&self.sink) = None;
        let targets = self.targets.clone();
        DispatchQueue::main().exec_async(move || {
            autoreleasepool(|_| {
                let center = command_center();
                if let Some(Targets(added)) = lock(&targets).take() {
                    for (name, target) in added {
                        let target = target.into_retained();
                        let command = command(&center, name);
                        // SAFETY: the target this command was given, taken back; the command turned off.
                        unsafe {
                            let _: () = msg_send![&*command, removeTarget: &*target];
                        }
                    }
                }
                for name in COMMANDS {
                    let command = command(&center, name);
                    // SAFETY: a remote command's own setter.
                    unsafe {
                        let _: () = msg_send![&*command, setEnabled: false];
                    }
                }
                let info = info_center();
                // SAFETY: the center's own setters (nil: nothing shown).
                unsafe {
                    let none: Option<&AnyObject> = None;
                    let _: () = msg_send![&*info, setNowPlayingInfo: none];
                    let _: () = msg_send![&*info, setPlaybackState: STATE_STOPPED];
                }
            });
        });
    }
}

/// The remote commands the player takes.
const COMMANDS: [&str; 7] = [
    "playCommand",
    "pauseCommand",
    "togglePlayPauseCommand",
    "stopCommand",
    "nextTrackCommand",
    "previousTrackCommand",
    "changePlaybackPositionCommand",
];

/// The command center's command of that property name.
fn command(center: &AnyObject, name: &str) -> Retained<AnyObject> {
    // SAFETY: each is a property of MPRemoteCommandCenter giving its command (never nil).
    unsafe {
        match name {
            "playCommand" => msg_send![center, playCommand],
            "pauseCommand" => msg_send![center, pauseCommand],
            "togglePlayPauseCommand" => msg_send![center, togglePlayPauseCommand],
            "stopCommand" => msg_send![center, stopCommand],
            "nextTrackCommand" => msg_send![center, nextTrackCommand],
            "previousTrackCommand" => msg_send![center, previousTrackCommand],
            _ => msg_send![center, changePlaybackPositionCommand],
        }
    }
}

/// `handler` added to the command `name`, the command enabled; its target (what removes it).
fn add_target(
    center: &AnyObject,
    name: &'static str,
    handler: &RcBlock<dyn Fn(NonNull<AnyObject>) -> isize>,
) -> Option<Carried> {
    let command = command(center, name);
    // SAFETY: MPRemoteCommand's own messages; the block is copied by the command.
    unsafe {
        let _: () = msg_send![&*command, setEnabled: true];
        let target: Option<Retained<AnyObject>> = msg_send![&*command, addTargetWithHandler: &**handler];
        target.map(Carried::new)
    }
}

/// The app's Now Playing as its media controls (the platform as it starts).
pub fn install_media_control() {
    static NOW_PLAYING: OnceLock<Arc<NowPlaying>> = OnceLock::new();
    let now_playing = NOW_PLAYING.get_or_init(|| Arc::new(NowPlaying::new())).clone();
    kompoz_media_control::set_media_control_backend(Some(now_playing));
}
