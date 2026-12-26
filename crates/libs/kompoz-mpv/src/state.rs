//! The player's state ([`MpvPlayerState`]): an mpv instance, what it plays and how (states a composition reads:
//! position, duration, pause, end, volume, the video's size…, any property of mpv's observed by name), its controls,
//! mpv's own commands and properties, its events; made by [`remember_mpv_player_state`] (or
//! [`create_mpv_player_state`], disposed of by its owner).

use crate::client::{Mpv, MpvError, MpvEvent, MpvEventKind};
use crate::ffi::Api;
use crate::node::MpvNode;
use kompoz_coroutines::{CoroutineContext, CoroutineScope, Dispatcher, MutableSharedFlow, SharedFlow};
use kompoz_runtime::kt::KtMap;
use kompoz_runtime::{DisposableEffect, MutableState, kompozable, mutable_state_of, on_dispose, remember};
use parking_lot::Mutex;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::task::{Poll, Waker};

/// The properties the state follows itself (their observation ids); an app's own from [`FIRST_OWN`] on.
const TIME_POS: u64 = 1;
const DURATION: u64 = 2;
const PAUSE: u64 = 3;
const EOF_REACHED: u64 = 4;
const VOLUME: u64 = 5;
const MUTE: u64 = 6;
const IDLE: u64 = 7;
const DWIDTH: u64 = 8;
const DHEIGHT: u64 = 9;
const MEDIA_TITLE: u64 = 10;
const SPEED: u64 = 11;
const BUFFERING: u64 = 12;
const SEEKABLE: u64 = 13;
const PATH: u64 = 14;
const FIRST_OWN: u64 = 1000;

const FOLLOWED: &[(u64, &str)] = &[
    (TIME_POS, "time-pos"),
    (DURATION, "duration"),
    (PAUSE, "pause"),
    (EOF_REACHED, "eof-reached"),
    (VOLUME, "volume"),
    (MUTE, "mute"),
    (IDLE, "idle-active"),
    (DWIDTH, "dwidth"),
    (DHEIGHT, "dheight"),
    (MEDIA_TITLE, "media-title"),
    (SPEED, "speed"),
    (BUFFERING, "paused-for-cache"),
    (SEEKABLE, "seekable"),
    (PATH, "path"),
];

/// The options every instance starts with, before the app's (which may change any): no video output until an
/// [`MpvPlayer`](crate::MpvPlayer) shows it (`vo=null`: it plays on, its frames dropped; the player sets mpv's
/// output as it comes — the render API's `libmpv`, or X11's `gpu` in its window — and `null` again as it goes),
/// the picture filling what it is drawn into (`keepaspect=no`: the player's box is the picture's shape), mpv kept on
/// with nothing to play (`idle`) and at a file's end, paused on its last frame (`keep-open`), hardware decoding where
/// it is safe (`hwdec=auto-safe`; with the app's `hwdec=no`, also `gpu-hwdec-interop=no`: no hardware decoders'
/// interops loaded as the render API's context is made — the app's own `gpu-hwdec-interop` wins), no waiting in the
/// render API's calls (`video-timing-offset=0`), no keyboard or mouse of its own. (Before these, every instance is
/// given the app's name for the sound system's mixers: `audio-client-name`, [`Mpv::new`](crate::Mpv::new).)
pub const DEFAULT_OPTIONS: &[(&str, &str)] = &[
    ("vo", "null"),
    ("keepaspect", "no"),
    ("idle", "yes"),
    ("keep-open", "yes"),
    ("hwdec", "auto-safe"),
    ("video-timing-offset", "0"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("input-cursor", "no"),
    ("osc", "no"),
    ("terminal", "no"),
];

/// What mpv's wakeup callback and the pump share: a count of wakeups and the pump's waker.
#[derive(Default)]
struct Wake {
    state: Mutex<(u64, Option<Waker>)>,
}

impl Wake {
    fn wake(&self) {
        let waker = {
            let mut s = self.state.lock();
            s.0 = s.0.wrapping_add(1);
            s.1.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    fn poll(&self, seen: u64, waker: &Waker) -> Poll<u64> {
        let mut s = self.state.lock();
        if s.0 != seen {
            Poll::Ready(s.0)
        } else {
            s.1 = Some(waker.clone());
            Poll::Pending
        }
    }
}

/// A command's reply on its way (an async command's).
#[derive(Default)]
struct Reply {
    result: RefCell<Option<Result<MpvNode, MpvError>>>,
    waker: RefCell<Option<Waker>>,
}

pub(crate) struct Inner {
    pub(crate) mpv: Option<Mpv>,
    unavailable: Option<MpvError>,
    scope: Option<CoroutineScope>,
    pub(crate) error: MutableState<Option<MpvError>>,
    time_pos: MutableState<f64>,
    duration: MutableState<f64>,
    paused: MutableState<bool>,
    eof: MutableState<bool>,
    volume: MutableState<f64>,
    muted: MutableState<bool>,
    idle: MutableState<bool>,
    video_size: MutableState<(i32, i32)>,
    media_title: MutableState<String>,
    speed: MutableState<f64>,
    buffering: MutableState<bool>,
    seekable: MutableState<bool>,
    path: MutableState<String>,
    pub(crate) video_output: MutableState<String>,
    properties: RefCell<HashMap<String, (u64, MutableState<MpvNode>)>>,
    by_id: RefCell<HashMap<u64, MutableState<MpvNode>>>,
    next_id: Cell<u64>,
    replies: RefCell<HashMap<u64, Rc<Reply>>>,
    events: MutableSharedFlow<MpvEvent>,
    disposed: Cell<bool>,
    /// Whether an `MpvPlayer` shows it now (one at a time: a render context per instance).
    pub(crate) shown: Cell<bool>,
}

/// An mpv player's state (an mpv instance and what it plays): its controls, mpv's commands and properties, and
/// states a composition reads — told when they change, so what shows them composes again. Cheap to clone (the
/// same player); the UI thread's. [`MpvPlayer`](crate::MpvPlayer) shows its video.
///
/// Where libmpv can't be used (not installed, a platform without it) the state is still made: it says why
/// ([`error`](Self::error), [`is_available`](Self::is_available)) and its controls do nothing.
///
/// Kotlin: `MpvPlayerState`
#[derive(Clone)]
pub struct MpvPlayerState {
    pub(crate) inner: Rc<Inner>,
}

impl PartialEq for MpvPlayerState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl std::fmt::Debug for MpvPlayerState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "MpvPlayerState({:?})", self.inner.mpv)
    }
}

/// Makes an mpv player's state (libmpv loaded the first time), `options` set as it starts over
/// [`DEFAULT_OPTIONS`] (mpv's options: `"hwdec" to "no"`, `"ytdl" to "no"`, `"config" to "yes"` for the user's
/// mpv.conf). Dispose of it yourself ([`MpvPlayerState::dispose`]); in a composition, [`remember_mpv_player_state`]
/// does.
///
/// Kotlin: `createMpvPlayerState(options: Map<String, String> = emptyMap()): MpvPlayerState`
#[kompoz_runtime::named]
pub fn create_mpv_player_state(#[default(KtMap::new())] options: KtMap<String, String>) -> MpvPlayerState {
    let options: BTreeMap<String, String> = options.into_iter().collect();
    let made = crate::ffi::load().map_err(|message| MpvError::Unavailable { message });
    let dispatcher = Dispatcher::try_main();
    match made {
        Ok(api) => MpvPlayerState::with_api(api, &options, dispatcher.as_ref()),
        Err(e) => MpvPlayerState::unavailable(e),
    }
}

/// Makes and remembers an mpv player's state, disposed of as the composition goes (as `rememberVideoPlayerState`):
/// made again when `options` change.
///
/// Kotlin: `rememberMpvPlayerState(options: Map<String, String> = emptyMap()): MpvPlayerState`
#[kompozable]
pub fn remember_mpv_player_state(#[default(KtMap::new())] options: KtMap<String, String>) -> MpvPlayerState {
    let made: Rc<RefCell<Option<(KtMap<String, String>, MpvPlayerState)>>> = remember(|| Rc::new(RefCell::new(None)));
    let state = {
        let mut slot = made.borrow_mut();
        match slot.as_ref() {
            Some((o, state)) if *o == options => state.clone(),
            _ => {
                if let Some((_, old)) = slot.take() {
                    old.dispose();
                }
                let state = kompoz_runtime::named_args!(create_mpv_player_state(options = options.clone()));
                *slot = Some((options, state.clone()));
                state
            }
        }
    };
    DisposableEffect(Rc::as_ptr(&made) as usize, move || {
        let made = made.clone();
        on_dispose(move || {
            if let Some((_, state)) = made.borrow_mut().take() {
                state.dispose();
            }
        })
    });
    state
}

/// Whether libmpv can be used here (loaded now if it wasn't): installed, new enough, on a platform with it.
///
/// Kotlin: `isMpvAvailable(): Boolean`
pub fn is_mpv_available() -> bool {
    crate::ffi::load().is_ok()
}

/// Why libmpv can't be used here (none: it can).
///
/// Kotlin: `mpvUnavailableReason(): String?`
pub fn mpv_unavailable_reason() -> Option<String> {
    crate::ffi::load().err()
}

impl MpvPlayerState {
    fn base(mpv: Option<Mpv>, unavailable: Option<MpvError>, scope: Option<CoroutineScope>) -> MpvPlayerState {
        MpvPlayerState {
            inner: Rc::new(Inner {
                mpv,
                error: mutable_state_of(unavailable.clone()),
                unavailable,
                scope,
                time_pos: mutable_state_of(0.0),
                duration: mutable_state_of(0.0),
                paused: mutable_state_of(false),
                eof: mutable_state_of(false),
                volume: mutable_state_of(100.0),
                muted: mutable_state_of(false),
                idle: mutable_state_of(true),
                video_size: mutable_state_of((0, 0)),
                media_title: mutable_state_of(String::new()),
                speed: mutable_state_of(1.0),
                buffering: mutable_state_of(false),
                seekable: mutable_state_of(false),
                path: mutable_state_of(String::new()),
                video_output: mutable_state_of(String::new()),
                properties: RefCell::new(HashMap::new()),
                by_id: RefCell::new(HashMap::new()),
                next_id: Cell::new(FIRST_OWN),
                replies: RefCell::new(HashMap::new()),
                events: MutableSharedFlow::new(0),
                disposed: Cell::new(false),
                shown: Cell::new(false),
            }),
        }
    }

    /// A state that only says why mpv can't play here.
    pub(crate) fn unavailable(error: MpvError) -> MpvPlayerState {
        MpvPlayerState::base(None, Some(error), None)
    }

    /// A state over an instance made through `api` (libmpv's, a test's fake), its events pumped by `dispatcher`'s
    /// coroutines (none: by no one — a state made off the UI thread's host, read by [`pump`](Self::pump)).
    pub(crate) fn with_api(
        api: &'static Api,
        options: &BTreeMap<String, String>,
        dispatcher: Option<&Dispatcher>,
    ) -> MpvPlayerState {
        let mut all: Vec<(&str, &str)> = DEFAULT_OPTIONS.to_vec();
        all.extend(options.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        // With no hardware decoding asked for, no hardware decoders' interops in the render API either: mpv's render
        // context loads them all as it is made (CUDA's wakes a sleeping GPU: seconds before the first picture).
        // `hwdec` set at run time later decodes into memory then (`*-copy`); the app's `gpu-hwdec-interop` wins.
        let hwdec_off = all.iter().rev().find(|(k, _)| *k == "hwdec").is_some_and(|(_, v)| *v == "no");
        if hwdec_off && !options.contains_key("gpu-hwdec-interop") {
            all.push(("gpu-hwdec-interop", "no"));
        }
        let mpv = match Mpv::with_api(api, &all) {
            Ok(mpv) => mpv,
            Err(e) => return MpvPlayerState::unavailable(e),
        };
        let scope = dispatcher.map(|d| CoroutineScope::new_supervisor(d, CoroutineContext::new()));
        let state = MpvPlayerState::base(Some(mpv.clone()), None, scope);
        for (id, name) in FOLLOWED {
            let _ = mpv.observe_property(*id, name);
        }
        let wake = Arc::new(Wake::default());
        let w = wake.clone();
        mpv.set_wakeup(Some(Arc::new(move || w.wake())));
        if let Some(scope) = &state.inner.scope {
            let weak = Rc::downgrade(&state.inner);
            scope.launch(async move {
                let mut seen = u64::MAX;
                loop {
                    seen = std::future::poll_fn(|cx| wake.poll(seen, cx.waker())).await;
                    let Some(inner) = weak.upgrade() else { return };
                    if !pump_inner(&inner) {
                        return;
                    }
                }
            });
        }
        state
    }

    /// Reads mpv's events waiting now into the states (what the state's coroutine does as mpv wakes it); false once
    /// mpv shut down or the state was disposed of.
    pub fn pump(&self) -> bool {
        pump_inner(&self.inner)
    }

    /// The instance (none where mpv isn't available): any option, property or command of mpv's.
    pub fn mpv(&self) -> Option<Mpv> {
        self.inner.mpv.clone()
    }

    /// Whether mpv can play here (libmpv loaded, the instance made).
    pub fn is_available(&self) -> bool {
        self.inner.mpv.is_some()
    }

    /// What went wrong last: why mpv isn't available, a file that failed, a control that did (none: nothing).
    pub fn error(&self) -> Option<MpvError> {
        self.inner.error.get()
    }

    /// Forgets the last error (not mpv's unavailability).
    pub fn clear_error(&self) {
        self.inner.error.set(self.inner.unavailable.clone());
    }

    /// What its video is drawn with while a [`MpvPlayer`](crate::MpvPlayer) shows it (`OpenGL into dmabufs`,
    /// `mpv's software renderer`, `mpv's own window (X11)`, `a Wayland subsurface (OpenGL)`); empty otherwise.
    pub fn video_output(&self) -> String {
        self.inner.video_output.get()
    }

    /// mpv's events as they come (every one, those the state reads too), for the UI thread's coroutines to collect.
    pub fn events(&self) -> SharedFlow<MpvEvent> {
        self.inner.events.as_shared_flow()
    }

    fn report<T>(&self, result: Result<T, MpvError>) -> Option<T> {
        match result {
            Ok(v) => Some(v),
            Err(e) => {
                self.inner.error.set(Some(e));
                None
            }
        }
    }

    // ---- Controls ---------------------------------------------------------------------------------------------------

    /// Plays `uri` (a file's path, a URL, anything mpv opens: `https://…`, `dvd://`, `av://lavfi:testsrc`), in place
    /// of what plays; playback starts unless the state is paused.
    pub fn load(&self, uri: impl Into<String>) {
        let uri = uri.into();
        self.run(&["loadfile", &uri, "replace"]);
    }

    /// Adds `uri` to the playlist's end, playing it if nothing plays.
    pub fn append(&self, uri: impl Into<String>) {
        let uri = uri.into();
        self.run(&["loadfile", &uri, "append-play"]);
    }

    /// Plays (unpauses).
    pub fn play(&self) {
        self.set_is_paused(false);
    }

    /// Pauses.
    pub fn pause(&self) {
        self.set_is_paused(true);
    }

    /// Pauses if it plays, plays if paused.
    pub fn toggle_pause(&self) {
        self.run(&["cycle", "pause"]);
    }

    /// Stops: the playlist cleared, nothing plays.
    pub fn stop(&self) {
        self.run(&["stop"]);
    }

    /// Seeks to `seconds` from the start (exactly: the frame there).
    pub fn seek_to(&self, seconds: f64) {
        self.run(&["seek", &seconds.to_string(), "absolute+exact"]);
    }

    /// Seeks `seconds` forward (back, negative) from where it is (to a key frame: fast).
    pub fn seek_by(&self, seconds: f64) {
        self.run(&["seek", &seconds.to_string(), "relative"]);
    }

    /// Seeks to `percent` (0 to 100) of the duration.
    pub fn seek_to_percent(&self, percent: f64) {
        self.run(&["seek", &percent.to_string(), "absolute-percent+exact"]);
    }

    /// Plays the playlist's next entry.
    pub fn next(&self) {
        self.run(&["playlist-next"]);
    }

    /// Plays the playlist's previous entry.
    pub fn previous(&self) {
        self.run(&["playlist-prev"]);
    }

    fn run(&self, args: &[&str]) {
        if let Some(mpv) = &self.inner.mpv {
            self.report(mpv.command(args));
        }
    }

    fn set(&self, name: &str, value: MpvNode) {
        if let Some(mpv) = &self.inner.mpv {
            self.report(mpv.set_property(name, value));
        }
    }

    // ---- What it plays (states) -------------------------------------------------------------------------------------

    /// Where it is, seconds (0 with nothing playing).
    pub fn time_pos(&self) -> f64 {
        self.inner.time_pos.get()
    }

    /// The file's duration, seconds (0: not known, or nothing playing).
    pub fn duration(&self) -> f64 {
        self.inner.duration.get()
    }

    /// Where it is as a part of the duration, 0 to 1 (0 while it isn't known).
    pub fn progress(&self) -> f32 {
        let d = self.duration();
        if d > 0.0 { (self.time_pos() / d).clamp(0.0, 1.0) as f32 } else { 0.0 }
    }

    /// Whether it is paused (mpv's `pause`).
    pub fn is_paused(&self) -> bool {
        self.inner.paused.get()
    }

    /// Pauses (true) or plays.
    pub fn set_is_paused(&self, value: bool) {
        self.set("pause", value.into());
    }

    /// Whether it plays: a file open, not paused, not waiting for data.
    pub fn is_playing(&self) -> bool {
        !self.is_idle() && !self.is_paused() && !self.inner.buffering.get() && !self.eof_reached()
    }

    /// Whether it stopped at the file's end (on its last frame: mpv's `keep-open`).
    pub fn eof_reached(&self) -> bool {
        self.inner.eof.get()
    }

    /// Whether nothing plays (no file open).
    pub fn is_idle(&self) -> bool {
        self.inner.idle.get()
    }

    /// Whether it waits for data (a network stream's cache).
    pub fn is_buffering(&self) -> bool {
        self.inner.buffering.get()
    }

    /// Whether the file can be seeked in.
    pub fn is_seekable(&self) -> bool {
        self.inner.seekable.get()
    }

    /// The volume, 0 to 100 (mpv's; up to its `volume-max`, 130 by default, amplified).
    pub fn volume(&self) -> f64 {
        self.inner.volume.get()
    }

    pub fn set_volume(&self, value: f64) {
        self.set("volume", value.max(0.0).into());
    }

    /// Whether the sound is muted.
    pub fn is_muted(&self) -> bool {
        self.inner.muted.get()
    }

    pub fn set_is_muted(&self, value: bool) {
        self.set("mute", value.into());
    }

    /// The playback speed (1: as recorded).
    pub fn speed(&self) -> f64 {
        self.inner.speed.get()
    }

    pub fn set_speed(&self, value: f64) {
        self.set("speed", value.into());
    }

    /// The video's width as shown, px (its pixels' aspect ratio and rotation applied; 0: no video).
    pub fn video_width(&self) -> i32 {
        self.inner.video_size.get().0
    }

    /// The video's height as shown, px (0: no video).
    pub fn video_height(&self) -> i32 {
        self.inner.video_size.get().1
    }

    /// The video's width over its height (16:9 until it is known).
    pub fn aspect_ratio(&self) -> f32 {
        let (w, h) = self.inner.video_size.get();
        if w > 0 && h > 0 { w as f32 / h as f32 } else { 16.0 / 9.0 }
    }

    /// The file's title (its metadata's, else its name).
    pub fn media_title(&self) -> String {
        self.inner.media_title.get()
    }

    /// The path or URL of the file playing (empty: none).
    pub fn path(&self) -> String {
        self.inner.path.get()
    }

    // ---- mpv's own ---------------------------------------------------------------------------------------------

    /// The value of mpv's property `name` (any: `chapter`, `track-list`, `estimated-vf-fps`, `demuxer-cache-state`),
    /// observed from the first read on: a composition reading it is told as it changes ([`MpvNode::None`] while
    /// mpv has none, or without mpv).
    pub fn property(&self, name: &str) -> MpvNode {
        if let Some((_, state)) = self.inner.properties.borrow().get(name) {
            return state.get();
        }
        let Some(mpv) = &self.inner.mpv else { return MpvNode::None };
        let id = self.inner.next_id.get();
        self.inner.next_id.set(id + 1);
        let state = mutable_state_of(mpv.get_property(name).unwrap_or_default());
        if mpv.observe_property(id, name).is_ok() {
            self.inner.by_id.borrow_mut().insert(id, state.clone());
        }
        self.inner.properties.borrow_mut().insert(name.to_string(), (id, state.clone()));
        state.get()
    }

    /// Sets mpv's property (or option) `name` to `value` (`set_property("sub-scale", 1.5)`,
    /// `set_property("vid", "no")`): whether mpv took it (where it didn't, the state's [`error`](Self::error) says
    /// why; [`Mpv::set_property`]'s `Result` for Rust's `?`).
    ///
    /// Kotlin: `setProperty(name: String, value: MpvNode): Boolean`
    pub fn set_property(&self, name: &str, value: impl Into<MpvNode>) -> bool {
        self.told(self.mpv_or_unavailable().and_then(|mpv| mpv.set_property(name, value)))
    }

    /// Sets mpv's property `name` from its text, as mpv's command line writes it (`"sub-delay"`, `"0.5"`): whether
    /// mpv took it (as [`set_property`](Self::set_property)).
    pub fn set_property_string(&self, name: &str, value: &str) -> bool {
        self.told(self.mpv_or_unavailable().and_then(|mpv| mpv.set_property_string(name, value)))
    }

    /// mpv's property `name` now, read once ([`property`](Self::property) follows it): [`MpvNode::None`] where mpv
    /// has none (or without mpv; [`Mpv::get_property`] says why).
    pub fn get_property(&self, name: &str) -> MpvNode {
        self.inner.mpv.as_ref().and_then(|mpv| mpv.get_property(name).ok()).unwrap_or_default()
    }

    /// Runs one of mpv's input commands, its name and arguments as strings (`listOf("screenshot-to-file",
    /// "shot.png")`, `vec!["add", "sub-delay", "0.1"]`), waiting for it: whether mpv ran it (where it didn't, the
    /// state's [`error`](Self::error) says why; [`Mpv::command`]'s `Result` for Rust's `?`).
    ///
    /// Kotlin: `command(args: List<String>): Boolean`
    pub fn command<S: AsRef<str>>(&self, args: Vec<S>) -> bool {
        let args: Vec<&str> = args.iter().map(AsRef::as_ref).collect();
        self.told(self.mpv_or_unavailable().and_then(|mpv| mpv.command(&args)))
    }

    /// Whether `result` is a success; a failure the state's error.
    fn told(&self, result: Result<(), MpvError>) -> bool {
        match result {
            Ok(()) => true,
            Err(e) => {
                self.inner.error.set(Some(e));
                false
            }
        }
    }

    /// Runs one of mpv's commands without blocking the UI thread (mpv's asynchronous commands: `loadfile` of a slow
    /// URL, `screenshot-to-file`, `subprocess`), suspending until it is done: its result (`subprocess`'s output,
    /// `expand-path`'s path…), [`MpvNode::None`] where it failed (the state's [`error`](Self::error) saying why;
    /// [`try_command_async`](Self::try_command_async) gives the failure itself). Cancelled, the command goes on (its
    /// reply is dropped).
    ///
    /// Kotlin: `commandAsync(args: List<String>): MpvNode`
    pub async fn command_async<S: AsRef<str>>(&self, args: Vec<S>) -> MpvNode {
        let result = self.try_command_async(args).await;
        match result {
            Ok(node) => node,
            Err(e) => {
                self.inner.error.set(Some(e));
                MpvNode::None
            }
        }
    }

    /// [`command_async`](Self::command_async)'s result, or why it failed.
    pub async fn try_command_async<S: AsRef<str>>(&self, args: Vec<S>) -> Result<MpvNode, MpvError> {
        let node = MpvNode::Array(args.iter().map(|a| MpvNode::String(a.as_ref().to_string())).collect());
        self.command_node_async(node).await
    }

    /// [`try_command_async`](Self::try_command_async) of a command given as a node: an array (its name, its
    /// arguments of any type) or a map of named arguments (`{"name": "loadfile", "url": …, "options": …}`).
    pub async fn command_node_async(&self, args: MpvNode) -> Result<MpvNode, MpvError> {
        let mpv = self.mpv_or_unavailable()?;
        let id = self.inner.next_id.get();
        self.inner.next_id.set(id + 1);
        let reply = Rc::new(Reply::default());
        self.inner.replies.borrow_mut().insert(id, reply.clone());
        if let Err(e) = mpv.command_node_async(id, &args) {
            self.inner.replies.borrow_mut().remove(&id);
            return Err(e);
        }
        // (dropped before its reply: the reply forgotten as it comes)
        struct Forget(Weak<Inner>, u64);
        impl Drop for Forget {
            fn drop(&mut self) {
                if let Some(inner) = self.0.upgrade() {
                    inner.replies.borrow_mut().remove(&self.1);
                }
            }
        }
        let _forget = Forget(Rc::downgrade(&self.inner), id);
        std::future::poll_fn(|cx| match reply.result.borrow_mut().take() {
            Some(result) => Poll::Ready(result),
            None => {
                *reply.waker.borrow_mut() = Some(cx.waker().clone());
                Poll::Pending
            }
        })
        .await
    }

    fn mpv_or_unavailable(&self) -> Result<&Mpv, MpvError> {
        self.inner.mpv.as_ref().ok_or_else(|| {
            self.inner.unavailable.clone().unwrap_or(MpvError::Unavailable { message: "mpv isn't available".into() })
        })
    }

    /// Stops and lets go of the instance (and its coroutines): nothing plays, its controls do nothing more.
    pub fn dispose(&self) {
        if self.inner.disposed.replace(true) {
            return;
        }
        if let Some(scope) = &self.inner.scope {
            scope.cancel();
        }
        if let Some(mpv) = &self.inner.mpv {
            mpv.set_wakeup(None);
            let _ = mpv.command(&["stop"]);
        }
        for (_, reply) in self.inner.replies.borrow_mut().drain() {
            if let Some(w) = reply.waker.borrow_mut().take() {
                w.wake();
            }
        }
    }

    /// Whether it was disposed of.
    pub fn is_disposed(&self) -> bool {
        self.inner.disposed.get()
    }
}

/// Reads the events waiting into the states; false once mpv shut down or the state was disposed of.
fn pump_inner(inner: &Rc<Inner>) -> bool {
    if inner.disposed.get() {
        return false;
    }
    let Some(mpv) = inner.mpv.clone() else { return false };
    while let Some(event) = mpv.wait_event(0.0) {
        let shutdown = event.kind == MpvEventKind::Shutdown;
        handle(inner, &event);
        inner.events.try_emit(event);
        if shutdown {
            return false;
        }
    }
    true
}

fn handle(inner: &Inner, event: &MpvEvent) {
    match event.kind {
        MpvEventKind::PropertyChange => {
            let v = &event.value;
            let id = event.id as u64;
            match id {
                TIME_POS => inner.time_pos.set(v.as_double().unwrap_or(0.0)),
                DURATION => inner.duration.set(v.as_double().unwrap_or(0.0)),
                PAUSE => inner.paused.set(v.as_flag().unwrap_or(false)),
                EOF_REACHED => inner.eof.set(v.as_flag().unwrap_or(false)),
                VOLUME => inner.volume.set(v.as_double().unwrap_or(100.0)),
                MUTE => inner.muted.set(v.as_flag().unwrap_or(false)),
                IDLE => inner.idle.set(v.as_flag().unwrap_or(true)),
                DWIDTH => {
                    let (_, h) = inner.video_size.peek();
                    inner.video_size.set((v.as_int64().unwrap_or(0) as i32, h));
                }
                DHEIGHT => {
                    let (w, _) = inner.video_size.peek();
                    inner.video_size.set((w, v.as_int64().unwrap_or(0) as i32));
                }
                MEDIA_TITLE => inner.media_title.set(v.as_str().unwrap_or_default().to_string()),
                SPEED => inner.speed.set(v.as_double().unwrap_or(1.0)),
                BUFFERING => inner.buffering.set(v.as_flag().unwrap_or(false)),
                SEEKABLE => inner.seekable.set(v.as_flag().unwrap_or(false)),
                PATH => inner.path.set(v.as_str().unwrap_or_default().to_string()),
                _ => {
                    let state = inner.by_id.borrow().get(&id).cloned();
                    if let Some(state) = state {
                        state.set(v.clone());
                    }
                }
            }
        }
        MpvEventKind::EndFile => {
            if let Some(e) = &event.error {
                inner.error.set(Some(e.clone()));
            }
        }
        MpvEventKind::StartFile => {
            // (a new file: the last one's failure forgotten)
            if inner.error.peek().is_some() && inner.unavailable.is_none() {
                inner.error.set(None);
            }
        }
        MpvEventKind::CommandReply => {
            let reply = inner.replies.borrow_mut().remove(&(event.id as u64));
            if let Some(reply) = reply {
                let result = match &event.error {
                    Some(e) => Err(e.clone()),
                    None => Ok(event.value.clone()),
                };
                *reply.result.borrow_mut() = Some(result);
                if let Some(w) = reply.waker.borrow_mut().take() {
                    w.wake();
                }
            }
        }
        _ => {}
    }
}
