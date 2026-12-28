//! The video player's state (Nucleus's `VideoPlayerState`): an interface — the platforms' player
//! ([`DefaultVideoPlayerState`]: the media engine's playback plus what only a video player has, the aspect ratio,
//! fullscreen and external subtitles) and the previews' ([`PreviewableVideoPlayerState`]) —, and the functions that
//! make and remember the platform's.

#![allow(non_snake_case)]

use crate::subtitle::SubtitleTrack;
#[cfg(feature = "filekit")]
use kompoz_filekit::PlatformFile;
use kompoz_graphics::Color;
use kompoz_graphics::UnitExt;
use kompoz_media_engine::{
    AudioMode, CacheConfig, InitialPlayerState, MediaItem, MediaPlaybackState, MediaTrack, PlaybackStats, RepeatMode,
    SeekMode, TrackType, VideoMetadata, VideoPlayerError, create_media_playback_state,
};
use kompoz_runtime::{
    DisposableEffect, MutableState, SnapshotStateList, kompozable, mutable_confined_state_of, mutable_state_of,
    on_dispose, remember,
};
use kompoz_text::{FontWeight, TextStyle};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

/// The aspect ratio a player says before it knows its video's.
pub(crate) const DEFAULT_ASPECT_RATIO: f32 = 16.0 / 9.0;

/// What [`VideoPlayerState::enter_pip`] came to (Nucleus's sealed `PipResult`).
///
/// Kotlin: `PipResult`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PipResult {
    /// The player went picture-in-picture.
    ///
    /// Kotlin: `PipResult.Success`
    Success,
    /// The platform has no picture-in-picture.
    ///
    /// Kotlin: `PipResult.NotSupported`
    NotSupported,
    /// Picture-in-picture is supported but not enabled on this player.
    ///
    /// Kotlin: `PipResult.NotEnabled`
    NotEnabled,
    /// Supported and enabled, but not possible now.
    ///
    /// Kotlin: `PipResult.NotPossible`
    NotPossible,
}

/// A video player's state and controls (Nucleus's interface `VideoPlayerState`): whether a media is open, plays or
/// loads, its position (a slider's 0..1000 and seconds), volume, speed, loop, the playlist, the tracks, external
/// subtitles and how they look, fullscreen, errors and metadata. What reads one from a composition is told when it
/// changes (states). [`remember_video_player_state`] makes the platform's, disposed of with its composition.
///
/// Kotlin: `VideoPlayerState`
pub trait VideoPlayerState: kompoz_runtime::kt::KtClassOf {
    /// The playback this player shows: every behaviour of the player, and the settings its own API doesn't mirror
    /// (loudness, equalizer, pitch, silences, timed metadata).
    fn playback(&self) -> MediaPlaybackState;

    /// Whether a media is open.
    fn has_media(&self) -> bool;
    /// Whether it plays.
    fn is_playing(&self) -> bool;
    /// Whether it opens a media or waits for data.
    fn is_loading(&self) -> bool;
    /// The volume, 0 (muted) to 1.
    fn volume(&self) -> f32;
    fn set_volume(&self, value: f32);
    /// The position as a slider's value, 0 to 1000.
    fn slider_pos(&self) -> f32;
    fn set_slider_pos(&self, value: f32);
    /// Whether the user moves the position by hand (a slider's drag).
    fn user_dragging(&self) -> bool;
    fn set_user_dragging(&self, value: bool);
    /// Whether the video starts over at its end.
    ///
    /// Kotlin: `loop`
    fn r#loop(&self) -> bool;
    /// Kotlin: `loop = value`
    fn set_loop(&self, value: bool);
    fn playback_speed(&self) -> f32;
    fn set_playback_speed(&self, value: f32);
    /// Frames shown and dropped, and media buffered ahead, since the media opened (a snapshot: poll it).
    fn stats(&self) -> PlaybackStats {
        PlaybackStats::default()
    }
    /// How seeks land: [`SeekMode::EXACT`] (the default) or [`SeekMode::CLOSEST_SYNC`] (a key frame, faster: for
    /// scrubbing). One without seek modes seeks exactly.
    fn seek_mode(&self) -> SeekMode {
        SeekMode::EXACT
    }
    fn set_seek_mode(&self, value: SeekMode) {
        let _ = value;
    }
    /// Called when playback reaches the end of the media (not while it loops).
    fn on_playback_ended(&self) -> Option<Rc<dyn Fn()>>;
    fn set_on_playback_ended(&self, callback: Option<Rc<dyn Fn()>>);
    /// Called when a loop starts the media over.
    fn on_restart(&self) -> Option<Rc<dyn Fn()>>;
    fn set_on_restart(&self, callback: Option<Rc<dyn Fn()>>);
    /// The position as a player writes it (`MM:SS`, `HH:MM:SS`).
    fn position_text(&self) -> String;
    /// The duration as a player writes it.
    fn duration_text(&self) -> String;
    /// The position in seconds.
    fn current_time(&self) -> f64;
    /// The duration in seconds.
    fn duration(&self) -> f64;
    /// Whether it plays fullscreen.
    fn is_fullscreen(&self) -> bool;
    fn set_is_fullscreen(&self, value: bool);
    /// The video's width over its height (16:9 until it is known).
    fn aspect_ratio(&self) -> f32;
    /// (stage 18) Draws the video through `video_effects` while it plays (ExoPlayer's `setVideoEffects`, the media
    /// transformer's effects: geometry, colours — a `.cube` look on HDR video kept HDR —, timed overlays), on the
    /// GPU as the export draws them; an empty list: the video as it is. This media and the next ones. Shown where
    /// the frames are drawn as content (not in `VideoSurfaceType::NativeLayer`'s surface of the system's own).
    ///
    /// Kotlin: `setVideoEffects(videoEffects: List<Effect>)`
    fn set_video_effects(&self, video_effects: Vec<kompoz_media_effect::Effect>) {
        let effects = kompoz_media_effect::VideoEffects::new(video_effects);
        let look = effects.look(kompoz_video::LookHdr::KeepHdr);
        let kept = (!effects.is_empty()).then(|| Rc::new(effects) as Rc<dyn std::any::Any>);
        self.playback().set_video_effects(look, kept);
    }
    /// The video effects it draws the video through (empty: none).
    fn video_effects(&self) -> kompoz_media_effect::VideoEffects {
        self.playback()
            .video_effects()
            .and_then(|e| e.downcast_ref::<kompoz_media_effect::VideoEffects>().cloned())
            .unwrap_or_default()
    }
    /// Whether the platform has picture-in-picture.
    fn is_pip_supported(&self) -> bool {
        false
    }
    fn is_pip_active(&self) -> bool {
        false
    }
    fn set_is_pip_active(&self, value: bool) {
        let _ = value;
    }
    fn is_pip_enabled(&self) -> bool {
        false
    }
    fn set_is_pip_enabled(&self, value: bool) {
        let _ = value;
    }
    /// Goes picture-in-picture, where the platform can.
    fn enter_pip(&self) -> Pin<Box<dyn Future<Output = PipResult> + '_>> {
        Box::pin(async { PipResult::NotSupported })
    }
    /// (stage 19) The activity the player is shown in, as its surface (and [`remember_video_player_state`]) tells
    /// it from `LocalActivity`: its picture-in-picture is the player's where the video has none of its own — a
    /// player made outside a composition (a ViewModel's `createVideoPlayerState()`) gets it as a surface shows it.
    /// A player of the app's own keeps none.
    fn set_activity(&self, activity: Option<Rc<dyn kompoz_lifecycle::ComponentActivity>>) {
        let _ = activity;
    }

    /// Starts or resumes playback.
    fn play(&self);
    /// Pauses playback.
    fn pause(&self);
    /// Stops: pauses and goes back to the start. (stage 20) A media that can't be sought in (`is_seekable` false: a
    /// live stream served as one progressive file) or one still opening is released instead — its connection closed
    /// at once, as Media3's `ExoPlayer.stop()` —, the item kept, and [`play`](Self::play) opens it anew from its start
    /// (a live stream's live edge).
    fn stop(&self);
    /// Seeks to `value`, a slider's position between 0 and 1000.
    fn seek_to(&self, value: f32);
    /// Starts a user's seek (a slider's drag): moves the slider only, until [`seek_finished`](Self::seek_finished).
    fn seek_start(&self, value: f32) {
        self.set_user_dragging(true);
        self.set_slider_pos(value);
    }
    /// Seeks where a drag left the slider.
    fn seek_finished(&self) {
        self.seek_to(self.slider_pos());
        self.set_user_dragging(false);
    }
    /// Plays from the start, from any state (the end included).
    fn restart(&self) {
        self.seek_to(0.0);
        self.play();
    }
    /// Goes fullscreen, or back.
    fn toggle_fullscreen(&self);

    // ---- Playlist ----

    /// The items [`set_playlist`](Self::set_playlist) gave; one item after [`open_uri`](Self::open_uri).
    fn playlist(&self) -> Vec<MediaItem> {
        Vec::new()
    }
    /// Index in the playlist of the item playing, or -1.
    fn current_index(&self) -> i32 {
        -1
    }
    /// What happens at the end of an item; [`RepeatMode::ONE`] is [`loop`](Self::r#loop).
    fn repeat_mode(&self) -> RepeatMode {
        if self.r#loop() { RepeatMode::ONE } else { RepeatMode::OFF }
    }
    fn set_repeat_mode(&self, value: RepeatMode) {
        self.set_loop(value == RepeatMode::ONE);
    }
    /// Whether the playlist plays in a random order, each item once per pass.
    fn shuffle(&self) -> bool {
        false
    }
    fn set_shuffle(&self, value: bool) {
        let _ = value;
    }
    /// Called with [`current_index`](Self::current_index) when another item of the playlist starts.
    fn on_item_changed(&self) -> Option<Rc<dyn Fn(i32)>> {
        None
    }
    fn set_on_item_changed(&self, callback: Option<Rc<dyn Fn(i32)>>) {
        let _ = callback;
    }
    /// Replaces the playlist with `items` and opens the one at `start_index`; each item then follows the previous
    /// one at its end, prepared ahead for a near-gapless switch.
    ///
    /// Every argument given: Rust's calls with Kotlin's defaults are [`VideoPlayerStateCalls::set_playlist`]'s.
    ///
    /// Kotlin: `setPlaylist(items: List<MediaItem>, startIndex: Int = 0, initializeplayerState: InitialPlayerState = InitialPlayerState.PLAY)`
    fn set_playlist_full(&self, items: Vec<MediaItem>, start_index: i32, initializeplayer_state: InitialPlayerState) {
        if let Some(item) = items.get(start_index.max(0) as usize) {
            self.open_uri_full(item.uri.clone(), initializeplayer_state);
        }
    }
    /// Goes to the next item ([`shuffle`](Self::shuffle) and [`repeat_mode`](Self::repeat_mode) apply).
    fn next(&self) {}
    /// Goes back to the previous item in its first seconds, to the start of the current one after.
    fn previous(&self) {}
    /// Opens the item at `index` of the playlist.
    fn skip_to(&self, index: i32) {
        let _ = index;
    }

    // ---- Live ----

    /// Whether the media is a live stream (no end; duration 0).
    fn is_live(&self) -> bool {
        false
    }
    /// Start of a live stream's seekable window (DVR), in ms; [`seek_to`](Self::seek_to) spans the window.
    fn seekable_start_ms(&self) -> i64 {
        0
    }
    /// End of a live stream's seekable window (the live edge), in ms.
    fn seekable_end_ms(&self) -> i64 {
        0
    }

    // ---- Tracks ----

    /// The media's tracks: audio languages, video variants, subtitles carried by the media.
    fn tracks(&self) -> Vec<MediaTrack> {
        Vec::new()
    }
    /// The text of the selected subtitle track showing now, drawn by [`VideoPlayerSurface`](crate::VideoPlayerSurface).
    fn cues(&self) -> Vec<String> {
        Vec::new()
    }
    /// Plays `track`: that audio language, that video variant, those subtitles.
    fn select_track(&self, track: &MediaTrack) {
        let _ = track;
    }
    /// Back to the engine's choice for `type`: adaptive video, the default audio, no subtitles.
    fn clear_track_selection(&self, r#type: TrackType) {
        let _ = r#type;
    }

    // ---- Sources ----

    /// Opens a video file or URL, playing at once or paused at its start.
    ///
    /// Every argument given: Rust's calls with Kotlin's defaults are [`VideoPlayerStateCalls::open_uri`]'s.
    ///
    /// Kotlin: `openUri(uri: String, initializeplayerState: InitialPlayerState = InitialPlayerState.PLAY)`
    fn open_uri_full(&self, uri: String, initializeplayer_state: InitialPlayerState);
    /// Opens `uri`, sending `headers` with every HTTP request for it (playlists and segments included):
    /// `Authorization`, `Cookie`, `User-Agent`, …
    ///
    /// Every argument given: Rust's calls with Kotlin's defaults are [`VideoPlayerStateCalls::open_uri_with_headers`]'s.
    ///
    /// Kotlin: `openUri(uri: String, headers: Map<String, String>, initializeplayerState: InitialPlayerState = InitialPlayerState.PLAY)`
    fn open_uri_with_headers_full(
        &self,
        uri: String,
        headers: BTreeMap<String, String>,
        initializeplayer_state: InitialPlayerState,
    ) {
        let item = MediaItem { headers, ..MediaItem::new(uri) };
        self.set_playlist_full(vec![item], 0, initializeplayer_state);
    }
    /// Opens a local file picked with FileKit: its URI opened (`open_uri`). (stage 20) Where the app has FileKit (the
    /// crate's `filekit` feature, the umbrella's `filekit` library beside `media`).
    ///
    /// Every argument given: Rust's calls with Kotlin's defaults are [`VideoPlayerStateCalls::open_file`]'s.
    ///
    /// Kotlin: `openFile(file: PlatformFile, initializeplayerState: InitialPlayerState = InitialPlayerState.PLAY)`
    // (a body of its own: a state implemented without FileKit still is one where another crate turns FileKit on)
    #[cfg(feature = "filekit")]
    fn open_file_full(&self, file: &PlatformFile, initializeplayer_state: InitialPlayerState) {
        self.open_uri_full(file.path(), initializeplayer_state);
    }
    /// Opens a media file bundled with the application (Android's `assets/`, the iOS app bundle).
    ///
    /// # Panics
    /// Where the platform has no bundled assets (Nucleus throws `UnsupportedOperationException`).
    ///
    /// Every argument given: Rust's calls with Kotlin's defaults are [`VideoPlayerStateCalls::open_asset`]'s.
    ///
    /// Kotlin: `openAsset(fileName: String, initializeplayerState: InitialPlayerState = InitialPlayerState.PLAY)`
    fn open_asset_full(&self, file_name: String, initializeplayer_state: InitialPlayerState) {
        let _ = (file_name, initializeplayer_state);
        panic!("openAsset is not supported on this platform");
    }

    // ---- Errors and metadata ----

    /// What went wrong last.
    fn error(&self) -> Option<VideoPlayerError>;
    /// Clears [`error`](Self::error).
    fn clear_error(&self);
    /// What is known of the media.
    fn metadata(&self) -> VideoMetadata;

    // ---- External subtitles (SRT, WebVTT) ----

    /// Whether the current subtitle track shows.
    fn subtitles_enabled(&self) -> bool;
    fn set_subtitles_enabled(&self, value: bool);
    /// The subtitle track shown when they are enabled.
    fn current_subtitle_track(&self) -> Option<SubtitleTrack>;
    fn set_current_subtitle_track(&self, value: Option<SubtitleTrack>);
    /// The subtitle tracks the app offers (added to by the app: `available_subtitle_tracks().add(track)`).
    fn available_subtitle_tracks(&self) -> SnapshotStateList<SubtitleTrack>;
    /// How subtitles are written (the media's own cues too).
    fn subtitle_text_style(&self) -> TextStyle;
    fn set_subtitle_text_style(&self, value: TextStyle);
    /// What subtitles are drawn on.
    fn subtitle_background_color(&self) -> Color;
    fn set_subtitle_background_color(&self, value: Color);
    /// Shows `track`, or hides the subtitles when none.
    fn select_subtitle_track(&self, track: Option<SubtitleTrack>);
    /// Hides the subtitles.
    fn disable_subtitles(&self);

    /// Empties the shared video cache, where there is one (Android, iOS).
    fn clear_cache(&self) {}

    /// Releases every resource of the player (the engine, its coroutines). [`remember_video_player_state`] does it
    /// as its composition goes; call it yourself only for a state made by [`create_video_player_state`]. The state
    /// mustn't be used afterwards.
    fn dispose(&self);
}

/// The calls of a state with Kotlin's default arguments (`player.open_uri("a.mp4")`, `open_uri(uri,
/// initializeplayer_state = InitialPlayerState::PAUSE)`), on the `Rc` a state is held in: each the state's own method
/// with the defaults filled in.
#[kompoz_runtime::named(trait VideoPlayerStateCalls)]
impl Rc<dyn VideoPlayerState> {
    /// [`VideoPlayerState::open_uri`], playing at once unless told otherwise.
    fn open_uri(
        &self,
        uri: impl Into<String>,
        #[default(InitialPlayerState::PLAY)] initializeplayer_state: InitialPlayerState,
    ) {
        VideoPlayerState::open_uri_full(&**self, uri.into(), initializeplayer_state);
    }

    /// [`VideoPlayerState::open_uri_with_headers`], playing at once unless told otherwise.
    fn open_uri_with_headers(
        &self,
        uri: impl Into<String>,
        headers: impl IntoIterator<Item = (String, String)>,
        #[default(InitialPlayerState::PLAY)] initializeplayer_state: InitialPlayerState,
    ) {
        let headers = headers.into_iter().collect();
        VideoPlayerState::open_uri_with_headers_full(&**self, uri.into(), headers, initializeplayer_state);
    }

    /// [`VideoPlayerState::set_playlist`], from the first item, playing at once unless told otherwise.
    fn set_playlist(
        &self,
        items: Vec<MediaItem>,
        #[default(0)] start_index: i32,
        #[default(InitialPlayerState::PLAY)] initializeplayer_state: InitialPlayerState,
    ) {
        VideoPlayerState::set_playlist_full(&**self, items, start_index, initializeplayer_state);
    }

    /// [`VideoPlayerState::open_file`], playing at once unless told otherwise.
    #[cfg(feature = "filekit")]
    fn open_file(
        &self,
        file: &PlatformFile,
        #[default(InitialPlayerState::PLAY)] initializeplayer_state: InitialPlayerState,
    ) {
        VideoPlayerState::open_file_full(&**self, file, initializeplayer_state);
    }

    /// [`VideoPlayerState::open_asset`], playing at once unless told otherwise.
    fn open_asset(
        &self,
        file_name: impl Into<String>,
        #[default(InitialPlayerState::PLAY)] initializeplayer_state: InitialPlayerState,
    ) {
        VideoPlayerState::open_asset_full(&**self, file_name.into(), initializeplayer_state);
    }
}

impl PartialEq for dyn VideoPlayerState {
    /// The same state (Kotlin's `==` of a class without `equals`: its identity).
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self, other)
    }
}

/// How the subtitles are written by default: white, 18 sp, normal weight.
pub(crate) fn default_subtitle_style() -> TextStyle {
    TextStyle { color: Color::White, font_size: 18.sp(), font_weight: Some(FontWeight::Normal), ..TextStyle::Default }
}

/// What the subtitles are drawn on by default: black at half opacity.
pub(crate) fn default_subtitle_background() -> Color {
    kompoz_runtime::named_args!(Color::Black.copy(alpha = 0.5))
}

/// The [`VideoPlayerState`] of every platform (Nucleus's `DefaultVideoPlayerState`): the media engine's
/// [`MediaPlaybackState`] (every playback behaviour, the same on each platform) plus what only a video player has:
/// the aspect ratio, fullscreen and external subtitles. A class: clones are the same state.
///
/// Kotlin: `DefaultVideoPlayerState`
#[derive(Clone)]
pub struct DefaultVideoPlayerState(Rc<DefaultData>);

struct DefaultData {
    playback: MediaPlaybackState,
    /// (stage 19) Picture-in-picture allowed on this player (Nucleus's `isPipEnabled`); the activity the player is
    /// composed in (its picture-in-picture where the video has none of its own: Android's, a desktop's).
    pip_enabled: MutableState<bool>,
    activity: RefCell<Option<Rc<dyn kompoz_lifecycle::ComponentActivity>>>,
    is_fullscreen: MutableState<bool>,
    subtitles_enabled: MutableState<bool>,
    current_subtitle_track: MutableState<Option<SubtitleTrack>>,
    available_subtitle_tracks: SnapshotStateList<SubtitleTrack>,
    subtitle_text_style: MutableState<TextStyle>,
    subtitle_background_color: MutableState<Color>,
}

impl DefaultVideoPlayerState {
    /// A video player of `playback` (the platform's: [`create_video_player_state`]; another engine's for a test).
    pub fn new(playback: MediaPlaybackState) -> DefaultVideoPlayerState {
        DefaultVideoPlayerState(Rc::new(DefaultData {
            playback,
            pip_enabled: mutable_state_of(false),
            activity: RefCell::new(None),
            is_fullscreen: mutable_state_of(false),
            subtitles_enabled: mutable_state_of(false),
            current_subtitle_track: mutable_state_of(None),
            available_subtitle_tracks: SnapshotStateList::new(Vec::new()),
            subtitle_text_style: mutable_confined_state_of(default_subtitle_style()),
            subtitle_background_color: mutable_state_of(default_subtitle_background()),
        }))
    }

    /// (stage 19) The activity the player is shown in ([`remember_video_player_state`] sets it from
    /// `LocalActivity`): its picture-in-picture is the player's where the video has none of its own.
    pub fn set_activity(&self, activity: Option<Rc<dyn kompoz_lifecycle::ComponentActivity>>) {
        *self.0.activity.borrow_mut() = activity;
    }

    /// The activity, where it has picture-in-picture (on a platform that has none, it shows no action).
    fn pip_activity(&self) -> Option<Rc<dyn kompoz_lifecycle::ComponentActivity>> {
        self.0.activity.borrow().clone().filter(|a| a.max_num_picture_in_picture_actions() > 0)
    }

    /// The activity's picture-in-picture parameters for the video: its aspect ratio (none outside Android's bounds,
    /// 1 : 2.39 to 2.39 : 1).
    fn pip_params(&self) -> kompoz_lifecycle::PictureInPictureParams {
        let (w, h) = (self.0.playback.video_width(), self.0.playback.video_height());
        let ratio = (w > 0 && h > 0).then(|| kompoz_lifecycle::Rational(w, h));
        let ratio = ratio.filter(|r| (1.0 / 2.39..=2.39).contains(&r.float_value()));
        kompoz_lifecycle::PictureInPictureParamsBuilder().set_aspect_ratio(ratio).build()
    }

    /// Into picture-in-picture: the video's own (the system's window showing it alone: macOS's AVKit, a browser's),
    /// else the activity's (the app's window, its UI showing the video alone there: `remember_is_in_pip_mode`).
    fn start_pip(&self) -> PipResult {
        if !self.is_pip_supported() {
            return PipResult::NotSupported;
        }
        if !self.0.pip_enabled.get() {
            return PipResult::NotEnabled;
        }
        if self.0.playback.set_picture_in_picture(true) {
            return PipResult::Success;
        }
        match self.pip_activity() {
            Some(a) if a.enter_picture_in_picture_mode(&self.pip_params()) => PipResult::Success,
            _ => PipResult::NotPossible,
        }
    }
}

impl VideoPlayerState for DefaultVideoPlayerState {
    fn playback(&self) -> MediaPlaybackState {
        self.0.playback.clone()
    }
    fn set_activity(&self, activity: Option<Rc<dyn kompoz_lifecycle::ComponentActivity>>) {
        DefaultVideoPlayerState::set_activity(self, activity);
    }
    fn has_media(&self) -> bool {
        self.0.playback.has_media()
    }
    fn is_playing(&self) -> bool {
        self.0.playback.is_playing()
    }
    fn is_loading(&self) -> bool {
        self.0.playback.is_loading()
    }
    fn volume(&self) -> f32 {
        self.0.playback.volume()
    }
    fn set_volume(&self, value: f32) {
        self.0.playback.set_volume(value);
    }
    fn slider_pos(&self) -> f32 {
        self.0.playback.slider_pos()
    }
    fn set_slider_pos(&self, value: f32) {
        self.0.playback.set_slider_pos(value);
    }
    fn user_dragging(&self) -> bool {
        self.0.playback.user_dragging()
    }
    fn set_user_dragging(&self, value: bool) {
        self.0.playback.set_user_dragging(value);
    }
    fn r#loop(&self) -> bool {
        self.0.playback.r#loop()
    }
    fn set_loop(&self, value: bool) {
        self.0.playback.set_loop(value);
    }
    fn playback_speed(&self) -> f32 {
        self.0.playback.playback_speed()
    }
    fn set_playback_speed(&self, value: f32) {
        self.0.playback.set_playback_speed(value);
    }
    fn stats(&self) -> PlaybackStats {
        self.0.playback.stats()
    }
    fn seek_mode(&self) -> SeekMode {
        self.0.playback.seek_mode()
    }
    fn set_seek_mode(&self, value: SeekMode) {
        self.0.playback.set_seek_mode(value);
    }
    fn on_playback_ended(&self) -> Option<Rc<dyn Fn()>> {
        self.0.playback.on_playback_ended()
    }
    fn set_on_playback_ended(&self, callback: Option<Rc<dyn Fn()>>) {
        self.0.playback.set_on_playback_ended(callback);
    }
    fn on_restart(&self) -> Option<Rc<dyn Fn()>> {
        self.0.playback.on_restart()
    }
    fn set_on_restart(&self, callback: Option<Rc<dyn Fn()>>) {
        self.0.playback.set_on_restart(callback);
    }
    fn position_text(&self) -> String {
        self.0.playback.position_text()
    }
    fn duration_text(&self) -> String {
        self.0.playback.duration_text()
    }
    fn current_time(&self) -> f64 {
        self.0.playback.current_time()
    }
    fn duration(&self) -> f64 {
        self.0.playback.duration()
    }
    fn is_fullscreen(&self) -> bool {
        self.0.is_fullscreen.get()
    }
    fn set_is_fullscreen(&self, value: bool) {
        self.0.is_fullscreen.set(value);
    }
    fn aspect_ratio(&self) -> f32 {
        let (w, h) = (self.0.playback.video_width(), self.0.playback.video_height());
        if w > 0 && h > 0 { w as f32 / h as f32 } else { DEFAULT_ASPECT_RATIO }
    }
    /// (stage 19) The video's own picture-in-picture (macOS's AVKit, a browser's), or the activity's.
    fn is_pip_supported(&self) -> bool {
        self.0.playback.picture_in_picture_supported() || self.pip_activity().is_some()
    }
    fn is_pip_active(&self) -> bool {
        self.0.playback.is_in_picture_in_picture()
            || self.0.activity.borrow().as_ref().is_some_and(|a| a.is_in_picture_in_picture_mode())
    }
    /// True: into picture-in-picture (as [`enter_pip`](VideoPlayerState::enter_pip)); false: the video's own closed
    /// (the activity's is left by the user, as Android's).
    fn set_is_pip_active(&self, value: bool) {
        if value {
            self.start_pip();
        } else if self.0.playback.is_in_picture_in_picture() {
            self.0.playback.set_picture_in_picture(false);
        }
    }
    fn is_pip_enabled(&self) -> bool {
        self.0.pip_enabled.get()
    }
    fn set_is_pip_enabled(&self, value: bool) {
        self.0.pip_enabled.set(value);
    }
    fn enter_pip(&self) -> Pin<Box<dyn Future<Output = PipResult> + '_>> {
        let result = self.start_pip();
        Box::pin(async move { result })
    }
    fn play(&self) {
        self.0.playback.play();
    }
    fn pause(&self) {
        self.0.playback.pause();
    }
    fn stop(&self) {
        self.0.playback.stop();
    }
    fn seek_to(&self, value: f32) {
        self.0.playback.seek_to(value);
    }
    fn toggle_fullscreen(&self) {
        self.0.is_fullscreen.set(!self.0.is_fullscreen.peek());
    }
    fn playlist(&self) -> Vec<MediaItem> {
        self.0.playback.playlist()
    }
    fn current_index(&self) -> i32 {
        self.0.playback.current_index()
    }
    fn repeat_mode(&self) -> RepeatMode {
        self.0.playback.repeat_mode()
    }
    fn set_repeat_mode(&self, value: RepeatMode) {
        self.0.playback.set_repeat_mode(value);
    }
    fn shuffle(&self) -> bool {
        self.0.playback.shuffle()
    }
    fn set_shuffle(&self, value: bool) {
        self.0.playback.set_shuffle(value);
    }
    fn on_item_changed(&self) -> Option<Rc<dyn Fn(i32)>> {
        self.0.playback.on_item_changed()
    }
    fn set_on_item_changed(&self, callback: Option<Rc<dyn Fn(i32)>>) {
        self.0.playback.set_on_item_changed(callback);
    }
    fn set_playlist_full(&self, items: Vec<MediaItem>, start_index: i32, initializeplayer_state: InitialPlayerState) {
        let p = &self.0.playback;
        kompoz_runtime::named_args!(p.set_playlist(
            items,
            start_index = start_index,
            initializeplayer_state = initializeplayer_state
        ));
    }
    fn next(&self) {
        self.0.playback.next();
    }
    fn previous(&self) {
        self.0.playback.previous();
    }
    fn skip_to(&self, index: i32) {
        self.0.playback.skip_to(index);
    }
    fn is_live(&self) -> bool {
        self.0.playback.is_live()
    }
    fn seekable_start_ms(&self) -> i64 {
        self.0.playback.seekable_start_ms()
    }
    fn seekable_end_ms(&self) -> i64 {
        self.0.playback.seekable_end_ms()
    }
    fn tracks(&self) -> Vec<MediaTrack> {
        self.0.playback.tracks()
    }
    fn cues(&self) -> Vec<String> {
        self.0.playback.cues()
    }
    fn select_track(&self, track: &MediaTrack) {
        self.0.playback.select_track(track);
    }
    fn clear_track_selection(&self, r#type: TrackType) {
        self.0.playback.clear_track_selection(r#type);
    }
    fn open_uri_full(&self, uri: String, initializeplayer_state: InitialPlayerState) {
        let p = &self.0.playback;
        kompoz_runtime::named_args!(p.open_uri(uri, initializeplayer_state = initializeplayer_state));
    }
    fn open_asset_full(&self, file_name: String, initializeplayer_state: InitialPlayerState) {
        let p = &self.0.playback;
        kompoz_runtime::named_args!(p.open_asset(&file_name, initializeplayer_state = initializeplayer_state));
    }
    fn error(&self) -> Option<VideoPlayerError> {
        self.0.playback.error()
    }
    fn clear_error(&self) {
        self.0.playback.clear_error();
    }
    fn metadata(&self) -> VideoMetadata {
        self.0.playback.metadata()
    }
    fn subtitles_enabled(&self) -> bool {
        self.0.subtitles_enabled.get()
    }
    fn set_subtitles_enabled(&self, value: bool) {
        self.0.subtitles_enabled.set(value);
    }
    fn current_subtitle_track(&self) -> Option<SubtitleTrack> {
        self.0.current_subtitle_track.get()
    }
    fn set_current_subtitle_track(&self, value: Option<SubtitleTrack>) {
        self.0.current_subtitle_track.set(value);
    }
    fn available_subtitle_tracks(&self) -> SnapshotStateList<SubtitleTrack> {
        self.0.available_subtitle_tracks.clone()
    }
    fn subtitle_text_style(&self) -> TextStyle {
        self.0.subtitle_text_style.get()
    }
    fn set_subtitle_text_style(&self, value: TextStyle) {
        self.0.subtitle_text_style.set(value);
    }
    fn subtitle_background_color(&self) -> Color {
        self.0.subtitle_background_color.get()
    }
    fn set_subtitle_background_color(&self, value: Color) {
        self.0.subtitle_background_color.set(value);
    }
    fn select_subtitle_track(&self, track: Option<SubtitleTrack>) {
        let enabled = track.is_some();
        self.0.current_subtitle_track.set(track);
        self.0.subtitles_enabled.set(enabled);
    }
    fn disable_subtitles(&self) {
        self.0.subtitles_enabled.set(false);
        self.0.current_subtitle_track.set(None);
    }
    fn clear_cache(&self) {
        self.0.playback.clear_cache();
    }
    fn dispose(&self) {
        self.0.playback.dispose();
    }
}

/// Makes the platform's video player state (Nucleus's `createVideoPlayerState`): GStreamer on Linux (the other
/// platforms' engines are coming; until then opening a media there fails, saying so). `cache_config` caches media
/// fetched by [`open_uri`](VideoPlayerState::open_uri) on the disk (Android and iOS). Dispose of it yourself
/// ([`VideoPlayerState::dispose`]); in a composition, [`remember_video_player_state`] does.
///
/// Kotlin: `createVideoPlayerState(audioMode: AudioMode = AudioMode(), cacheConfig: CacheConfig = CacheConfig()): VideoPlayerState`
#[kompoz_runtime::named]
pub fn create_video_player_state(
    #[default(AudioMode::default())] audio_mode: AudioMode,
    #[default(CacheConfig::default())] cache_config: CacheConfig,
) -> Rc<dyn VideoPlayerState> {
    let playback =
        kompoz_runtime::named_args!(create_media_playback_state(audio_mode = audio_mode, cache_config = cache_config));
    Rc::new(DefaultVideoPlayerState::new(playback))
}

/// Makes and remembers the platform's [`VideoPlayerState`], disposed of as the composition goes (Nucleus's
/// `rememberVideoPlayerState`): the way to get one in a composable. Made again when `audio_mode` or `cache_config`
/// change.
///
/// Kotlin: `rememberVideoPlayerState(audioMode: AudioMode = AudioMode(), cacheConfig: CacheConfig = CacheConfig()): VideoPlayerState`
#[kompozable]
pub fn remember_video_player_state(
    #[default(AudioMode::default())] audio_mode: AudioMode,
    #[default(CacheConfig::default())] cache_config: CacheConfig,
) -> Rc<dyn VideoPlayerState> {
    type Made = ((AudioMode, CacheConfig), DefaultVideoPlayerState, Rc<dyn VideoPlayerState>);
    let made: Rc<RefCell<Option<Made>>> = remember(|| Rc::new(RefCell::new(None)));
    let key = (audio_mode, cache_config);
    let (default, state) = {
        let mut slot = made.borrow_mut();
        match slot.as_ref() {
            Some((k, default, state)) if *k == key => (default.clone(), state.clone()),
            _ => {
                if let Some((_, _, old)) = slot.take() {
                    old.dispose();
                }
                let playback = kompoz_runtime::named_args!(create_media_playback_state(
                    audio_mode = audio_mode,
                    cache_config = cache_config
                ));
                let default = DefaultVideoPlayerState::new(playback);
                let state: Rc<dyn VideoPlayerState> = Rc::new(default.clone());
                *slot = Some((key, default.clone(), state.clone()));
                (default, state)
            }
        }
    };
    // (stage 19: its picture-in-picture the activity's where the video has none of its own)
    default.set_activity(kompoz_lifecycle::LocalActivity.current());
    let made = made.clone();
    DisposableEffect(Rc::as_ptr(&made) as usize, move || {
        on_dispose(move || {
            if let Some((_, _, state)) = made.borrow_mut().take() {
                state.dispose();
            }
        })
    });
    state
}

/// A video player state of fixed values, for previews (Nucleus's `PreviewableVideoPlayerState`): it plays nothing;
/// its controls do nothing; what it says is what it was made with (its `var`s set as told). Its
/// [`playback`](VideoPlayerState::playback) is a real one, made only if something asks for it (previews never do).
///
/// Kotlin: `PreviewableVideoPlayerState(hasMedia: Boolean = true, isPlaying: Boolean = true, isLoading: Boolean = false, volume: Float = 1f, sliderPos: Float = 500f, userDragging: Boolean = false, loop: Boolean = true, playbackSpeed: Float = 1f, positionText: String = "00:05", durationText: String = "00:10", currentTime: Double = 5000.0, duration: Double = 10.0, isFullscreen: Boolean = false, aspectRatio: Float = 1.7f, error: VideoPlayerError? = null, metadata: VideoMetadata = VideoMetadata(), subtitlesEnabled: Boolean = false, currentSubtitleTrack: SubtitleTrack? = null, availableSubtitleTracks: MutableList<SubtitleTrack> = mutableListOf(), subtitleTextStyle: TextStyle = TextStyle.Default, subtitleBackgroundColor: Color = Color.Transparent, isPipSupported: Boolean = false, isPipActive: Boolean = false, isPipEnabled: Boolean = false, onPlaybackEnded: (() -> Unit)? = null, onRestart: (() -> Unit)? = null)`
pub struct PreviewableVideoPlayerState {
    has_media: bool,
    is_playing: bool,
    is_loading: bool,
    volume: Cell<f32>,
    slider_pos: Cell<f32>,
    user_dragging: Cell<bool>,
    r#loop: Cell<bool>,
    playback_speed: Cell<f32>,
    position_text: String,
    duration_text: String,
    current_time: f64,
    duration: f64,
    is_fullscreen: Cell<bool>,
    aspect_ratio: f32,
    error: Option<VideoPlayerError>,
    metadata: VideoMetadata,
    subtitles_enabled: Cell<bool>,
    current_subtitle_track: RefCell<Option<SubtitleTrack>>,
    available_subtitle_tracks: SnapshotStateList<SubtitleTrack>,
    subtitle_text_style: RefCell<TextStyle>,
    subtitle_background_color: Cell<Color>,
    is_pip_supported: bool,
    is_pip_active: Cell<bool>,
    is_pip_enabled: Cell<bool>,
    on_playback_ended: RefCell<Option<Rc<dyn Fn()>>>,
    on_restart: RefCell<Option<Rc<dyn Fn()>>>,
    playback: OnceCell<MediaPlaybackState>,
}

/// A preview's player state (Kotlin's constructor, every value defaulted to a media half played).
#[kompoz_runtime::named(type)]
#[allow(clippy::too_many_arguments)]
pub fn PreviewableVideoPlayerState(
    #[default(true)] has_media: bool,
    #[default(true)] is_playing: bool,
    #[default(false)] is_loading: bool,
    #[default(1.0)] volume: f32,
    #[default(500.0)] slider_pos: f32,
    #[default(false)] user_dragging: bool,
    #[default(true)] r#loop: bool,
    #[default(1.0)] playback_speed: f32,
    #[default("00:05".to_string())] position_text: String,
    #[default("00:10".to_string())] duration_text: String,
    #[default(5000.0)] current_time: f64,
    #[default(10.0)] duration: f64,
    #[default(false)] is_fullscreen: bool,
    #[default(1.7)] aspect_ratio: f32,
    #[default(None)] error: Option<VideoPlayerError>,
    #[default(VideoMetadata::default())] metadata: VideoMetadata,
    #[default(false)] subtitles_enabled: bool,
    #[default(None)] current_subtitle_track: Option<SubtitleTrack>,
    #[default(SnapshotStateList::new(Vec::new()))] available_subtitle_tracks: SnapshotStateList<SubtitleTrack>,
    #[default(TextStyle::Default)] subtitle_text_style: TextStyle,
    #[default(Color::Transparent)] subtitle_background_color: Color,
    #[default(false)] is_pip_supported: bool,
    #[default(false)] is_pip_active: bool,
    #[default(false)] is_pip_enabled: bool,
    #[default(None)] on_playback_ended: Option<Rc<dyn Fn()>>,
    #[default(None)] on_restart: Option<Rc<dyn Fn()>>,
) -> PreviewableVideoPlayerState {
    PreviewableVideoPlayerState {
        has_media,
        is_playing,
        is_loading,
        volume: Cell::new(volume),
        slider_pos: Cell::new(slider_pos),
        user_dragging: Cell::new(user_dragging),
        r#loop: Cell::new(r#loop),
        playback_speed: Cell::new(playback_speed),
        position_text,
        duration_text,
        current_time,
        duration,
        is_fullscreen: Cell::new(is_fullscreen),
        aspect_ratio,
        error,
        metadata,
        subtitles_enabled: Cell::new(subtitles_enabled),
        current_subtitle_track: RefCell::new(current_subtitle_track),
        available_subtitle_tracks,
        subtitle_text_style: RefCell::new(subtitle_text_style),
        subtitle_background_color: Cell::new(subtitle_background_color),
        is_pip_supported,
        is_pip_active: Cell::new(is_pip_active),
        is_pip_enabled: Cell::new(is_pip_enabled),
        on_playback_ended: RefCell::new(on_playback_ended),
        on_restart: RefCell::new(on_restart),
        playback: OnceCell::new(),
    }
}

impl Default for PreviewableVideoPlayerState {
    fn default() -> Self {
        kompoz_runtime::named_args!(PreviewableVideoPlayerState())
    }
}

impl VideoPlayerState for PreviewableVideoPlayerState {
    fn playback(&self) -> MediaPlaybackState {
        self.playback.get_or_init(|| kompoz_runtime::named_args!(create_media_playback_state())).clone()
    }
    fn has_media(&self) -> bool {
        self.has_media
    }
    fn is_playing(&self) -> bool {
        self.is_playing
    }
    fn is_loading(&self) -> bool {
        self.is_loading
    }
    fn volume(&self) -> f32 {
        self.volume.get()
    }
    fn set_volume(&self, value: f32) {
        self.volume.set(value);
    }
    fn slider_pos(&self) -> f32 {
        self.slider_pos.get()
    }
    fn set_slider_pos(&self, value: f32) {
        self.slider_pos.set(value);
    }
    fn user_dragging(&self) -> bool {
        self.user_dragging.get()
    }
    fn set_user_dragging(&self, value: bool) {
        self.user_dragging.set(value);
    }
    fn r#loop(&self) -> bool {
        self.r#loop.get()
    }
    fn set_loop(&self, value: bool) {
        self.r#loop.set(value);
    }
    fn playback_speed(&self) -> f32 {
        self.playback_speed.get()
    }
    fn set_playback_speed(&self, value: f32) {
        self.playback_speed.set(value);
    }
    fn on_playback_ended(&self) -> Option<Rc<dyn Fn()>> {
        self.on_playback_ended.borrow().clone()
    }
    fn set_on_playback_ended(&self, callback: Option<Rc<dyn Fn()>>) {
        *self.on_playback_ended.borrow_mut() = callback;
    }
    fn on_restart(&self) -> Option<Rc<dyn Fn()>> {
        self.on_restart.borrow().clone()
    }
    fn set_on_restart(&self, callback: Option<Rc<dyn Fn()>>) {
        *self.on_restart.borrow_mut() = callback;
    }
    fn position_text(&self) -> String {
        self.position_text.clone()
    }
    fn duration_text(&self) -> String {
        self.duration_text.clone()
    }
    fn current_time(&self) -> f64 {
        self.current_time
    }
    fn duration(&self) -> f64 {
        self.duration
    }
    fn is_fullscreen(&self) -> bool {
        self.is_fullscreen.get()
    }
    fn set_is_fullscreen(&self, value: bool) {
        self.is_fullscreen.set(value);
    }
    fn aspect_ratio(&self) -> f32 {
        self.aspect_ratio
    }
    fn is_pip_supported(&self) -> bool {
        self.is_pip_supported
    }
    fn is_pip_active(&self) -> bool {
        self.is_pip_active.get()
    }
    fn set_is_pip_active(&self, value: bool) {
        self.is_pip_active.set(value);
    }
    fn is_pip_enabled(&self) -> bool {
        self.is_pip_enabled.get()
    }
    fn set_is_pip_enabled(&self, value: bool) {
        self.is_pip_enabled.set(value);
    }
    fn play(&self) {}
    fn pause(&self) {}
    fn stop(&self) {}
    fn seek_to(&self, _: f32) {}
    fn toggle_fullscreen(&self) {}
    fn open_uri_full(&self, _: String, _: InitialPlayerState) {}
    fn error(&self) -> Option<VideoPlayerError> {
        self.error.clone()
    }
    fn clear_error(&self) {}
    fn metadata(&self) -> VideoMetadata {
        self.metadata.clone()
    }
    fn subtitles_enabled(&self) -> bool {
        self.subtitles_enabled.get()
    }
    fn set_subtitles_enabled(&self, value: bool) {
        self.subtitles_enabled.set(value);
    }
    fn current_subtitle_track(&self) -> Option<SubtitleTrack> {
        self.current_subtitle_track.borrow().clone()
    }
    fn set_current_subtitle_track(&self, value: Option<SubtitleTrack>) {
        *self.current_subtitle_track.borrow_mut() = value;
    }
    fn available_subtitle_tracks(&self) -> SnapshotStateList<SubtitleTrack> {
        self.available_subtitle_tracks.clone()
    }
    fn subtitle_text_style(&self) -> TextStyle {
        self.subtitle_text_style.borrow().clone()
    }
    fn set_subtitle_text_style(&self, value: TextStyle) {
        *self.subtitle_text_style.borrow_mut() = value;
    }
    fn subtitle_background_color(&self) -> Color {
        self.subtitle_background_color.get()
    }
    fn set_subtitle_background_color(&self, value: Color) {
        self.subtitle_background_color.set(value);
    }
    fn select_subtitle_track(&self, _: Option<SubtitleTrack>) {}
    fn disable_subtitles(&self) {}
    fn dispose(&self) {}
}
