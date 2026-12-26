//! (stage 17 A1) Picture-in-picture, as Android's `Activity` has it: the parameters of the window shown in a corner
//! of the screen ([`PictureInPictureParams`], built by its [`PictureInPictureParamsBuilder`] — Kotlin's
//! `PictureInPictureParams.Builder()` — : its aspect ratio, where the app's content to animate from is, whether it is
//! entered by itself as the user leaves the app, its actions), entering it and updating them (an activity's
//! [`enter_picture_in_picture_mode`](crate::ComponentActivity::enter_picture_in_picture_mode) and
//! [`set_picture_in_picture_params`](crate::ComponentActivity::set_picture_in_picture_params)), and whether the
//! activity is in it ([`remember_is_in_pip_mode`], what Android's Compose guidance writes as `rememberIsInPipMode`, read
//! by the UI to hide its controls there). The activity's requested orientation ([`ActivityInfo`]'s
//! `SCREEN_ORIENTATION_*`) is the activity's too.
//!
//! An action in the window ([`RemoteAction`]: an icon, a title and what it does) is Android's RemoteAction, whose
//! `PendingIntent` the platform makes: a press comes back to the app as its `on_click`, on the UI thread.
//!
//! Android's (KompozActivity's), and (stage 19) a desktop's and the web's where the platform has it: the app's own
//! window made a small one above the others, KompozR's controls drawn over it (kompoz-platform's `pip`). (stage 20 U2)
//! All of it with the kompoz-pip library (the umbrella's `pip` feature); without it, and where the platform has none,
//! entering it fails (false), the activity is never in it (`max_num_picture_in_picture_actions` 0). The
//! requested orientation is Android's alone (elsewhere the window's: unspecified). The manifest's `android:supportsPictureInPicture="true"` on the
//! activity is the app's (Android refuses picture-in-picture without it).

use kompoz_graphics::IntRect;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// A ratio of two integers (Android's `android.util.Rational`): a picture-in-picture window's aspect ratio
/// (`Rational(16, 9)`).
///
/// Kotlin: `android.util.Rational`
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Rational {
    numerator: i32,
    denominator: i32,
}

/// `numerator / denominator`, reduced as Android's constructor reduces it (`Rational(32, 18)` is 16/9; a negative
/// denominator's sign goes to the numerator; 0/0 is NaN, x/0 an infinity).
///
/// Kotlin: `Rational(numerator: Int, denominator: Int)`
pub fn Rational(numerator: i32, denominator: i32) -> Rational {
    Rational::new(numerator, denominator)
}

fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Rational {
    /// [`Rational()`](fn@Rational).
    pub fn new(numerator: i32, denominator: i32) -> Rational {
        let (mut n, mut d) = (numerator as i64, denominator as i64);
        if d < 0 {
            n = -n;
            d = -d;
        }
        if d == 0 && n > 0 {
            return Rational { numerator: 1, denominator: 0 };
        }
        if d == 0 && n < 0 {
            return Rational { numerator: -1, denominator: 0 };
        }
        if d == 0 {
            return Rational { numerator: 0, denominator: 0 };
        }
        if n == 0 {
            return Rational { numerator: 0, denominator: 1 };
        }
        let g = gcd(n, d);
        Rational { numerator: (n / g) as i32, denominator: (d / g) as i32 }
    }

    pub fn numerator(&self) -> i32 {
        self.numerator
    }

    pub fn denominator(&self) -> i32 {
        self.denominator
    }

    /// Its value (Android's `floatValue()`).
    pub fn float_value(&self) -> f32 {
        self.double_value() as f32
    }

    /// Its value (Android's `doubleValue()`).
    pub fn double_value(&self) -> f64 {
        self.numerator as f64 / self.denominator as f64
    }

    pub fn is_nan(&self) -> bool {
        self.numerator == 0 && self.denominator == 0
    }

    pub fn is_infinite(&self) -> bool {
        self.numerator != 0 && self.denominator == 0
    }

    pub fn is_finite(&self) -> bool {
        self.denominator != 0
    }
}

impl std::fmt::Display for Rational {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_nan() {
            f.write_str("NaN")
        } else if self.is_infinite() {
            f.write_str(if self.numerator > 0 { "Infinity" } else { "-Infinity" })
        } else {
            write!(f, "{}/{}", self.numerator, self.denominator)
        }
    }
}

/// A picture-in-picture action's icon (the parts of Android's `android.graphics.drawable.Icon` an action takes): an
/// image's encoded bytes (PNG, JPEG, WebP: a resource of the app's read with `Res.readBytes`), or a drawable of an
/// Android package by its name (the system's media icons: `createWithResource("android", "ic_media_pause")`).
///
/// Kotlin: `android.graphics.drawable.Icon`
#[derive(Clone, PartialEq, Debug)]
pub enum RemoteActionIcon {
    /// An encoded image.
    Data(Arc<Vec<u8>>),
    /// A drawable resource of `package`, by its name (`ic_media_play`, `ic_launcher`).
    Resource { package: String, name: String },
}

impl RemoteActionIcon {
    /// An icon of an encoded image's bytes, `length` of them from `offset` (Android's `Icon.createWithData`).
    pub fn create_with_data(data: &[u8], offset: i32, length: i32) -> RemoteActionIcon {
        let start = (offset.max(0) as usize).min(data.len());
        let end = start.saturating_add(length.max(0) as usize).min(data.len());
        RemoteActionIcon::Data(Arc::new(data[start..end].to_vec()))
    }

    /// An icon of a drawable of `package`, by its name (Android's `Icon.createWithResource`, the drawable named
    /// rather than by its id: KompozR's resources aren't Android's).
    pub fn create_with_resource(package: &str, name: &str) -> RemoteActionIcon {
        RemoteActionIcon::Resource { package: package.to_string(), name: name.to_string() }
    }
}

static NEXT_ACTION: AtomicU64 = AtomicU64::new(1);

/// An action of the picture-in-picture window (Android's `android.app.RemoteAction`): its icon, its title, what a
/// screen reader says of it, whether it is enabled and shows its icon; `on_click` runs (on the UI thread) when it is
/// pressed — what Android's `PendingIntent` would send (the platform makes it, and its receiver).
///
/// Kotlin: `android.app.RemoteAction`
#[derive(Clone)]
pub struct RemoteAction {
    id: u64,
    icon: RemoteActionIcon,
    title: String,
    content_description: String,
    enabled: Cell<bool>,
    should_show_icon: Cell<bool>,
    on_click: Rc<dyn Fn()>,
}

impl PartialEq for RemoteAction {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.icon == other.icon
            && self.title == other.title
            && self.content_description == other.content_description
            && self.enabled.get() == other.enabled.get()
            && self.should_show_icon.get() == other.should_show_icon.get()
    }
}

impl std::fmt::Debug for RemoteAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteAction")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("enabled", &self.enabled.get())
            .finish()
    }
}

/// An action of `icon` and `title`, `content_description` said of it, running `on_click` when pressed (Android's
/// `RemoteAction(icon, title, contentDescription, intent)`, the intent KompozR's).
///
/// Kotlin: `RemoteAction(icon: Icon, title: CharSequence, contentDescription: CharSequence, onClick: () -> Unit)`
pub fn RemoteAction(
    icon: RemoteActionIcon,
    title: impl Into<String>,
    content_description: impl Into<String>,
    on_click: impl Fn() + 'static,
) -> RemoteAction {
    RemoteAction::new(icon, title, content_description, on_click)
}

impl RemoteAction {
    /// [`RemoteAction()`](fn@RemoteAction).
    pub fn new(
        icon: RemoteActionIcon,
        title: impl Into<String>,
        content_description: impl Into<String>,
        on_click: impl Fn() + 'static,
    ) -> RemoteAction {
        RemoteAction {
            id: NEXT_ACTION.fetch_add(1, Ordering::Relaxed),
            icon,
            title: title.into(),
            content_description: content_description.into(),
            enabled: Cell::new(true),
            should_show_icon: Cell::new(true),
            on_click: Rc::new(on_click),
        }
    }

    /// What tells it apart from the others (what the platform says was pressed).
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn icon(&self) -> &RemoteActionIcon {
        &self.icon
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn content_description(&self) -> &str {
        &self.content_description
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.get()
    }

    /// Enabled (pressable) or shown greyed out.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.set(enabled);
    }

    pub fn should_show_icon(&self) -> bool {
        self.should_show_icon.get()
    }

    /// Its icon shown, or its title alone.
    pub fn set_should_show_icon(&self, should_show_icon: bool) {
        self.should_show_icon.set(should_show_icon);
    }

    /// What it does (the platform calls it as it is pressed).
    pub fn click(&self) {
        (self.on_click)();
    }
}

/// A picture-in-picture window's parameters (Android's `android.app.PictureInPictureParams`): built by a
/// [`PictureInPictureParamsBuilder`]; what isn't set is the system's (or, for the source rect and the aspect ratio,
/// a [`picture_in_picture_source_rect_hint`](https://docs.rs/kompoz-ui) modifier's bounds).
///
/// Kotlin: `android.app.PictureInPictureParams`
#[derive(Clone, PartialEq, Debug, Default)]
pub struct PictureInPictureParams {
    aspect_ratio: Option<Rational>,
    expanded_aspect_ratio: Option<Rational>,
    source_rect_hint: Option<IntRect>,
    auto_enter_enabled: Option<bool>,
    seamless_resize_enabled: Option<bool>,
    actions: Option<Vec<RemoteAction>>,
    close_action: Option<RemoteAction>,
    title: Option<String>,
    subtitle: Option<String>,
}

impl PictureInPictureParams {
    /// The window's aspect ratio (none: the system's; Android takes 1:2.39 to 2.39:1).
    pub fn aspect_ratio(&self) -> Option<Rational> {
        self.aspect_ratio
    }

    /// Its aspect ratio expanded (Android 13; none: not expandable).
    pub fn expanded_aspect_ratio(&self) -> Option<Rational> {
        self.expanded_aspect_ratio
    }

    /// Where the app's content shown in the window is in the activity's window (px): what entering animates from.
    pub fn source_rect_hint(&self) -> Option<IntRect> {
        self.source_rect_hint
    }

    /// Entered by itself as the user leaves the app (Android 12; set false or never: not).
    pub fn is_auto_enter_enabled(&self) -> bool {
        self.auto_enter_enabled.unwrap_or(false)
    }

    /// Resized by the system seamlessly (Android 12; true unless set false: a video's content, cross-faded
    /// otherwise).
    pub fn is_seamless_resize_enabled(&self) -> bool {
        self.seamless_resize_enabled.unwrap_or(true)
    }

    /// Its actions (none set: none).
    pub fn actions(&self) -> &[RemoteAction] {
        self.actions.as_deref().unwrap_or(&[])
    }

    /// The action replacing the system's close button (Android 13).
    pub fn close_action(&self) -> Option<&RemoteAction> {
        self.close_action.as_ref()
    }

    /// Its title and subtitle (Android 13).
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn subtitle(&self) -> Option<&str> {
        self.subtitle.as_deref()
    }

    /// Whether the aspect ratio was set.
    pub fn has_set_aspect_ratio(&self) -> bool {
        self.aspect_ratio.is_some()
    }

    /// Whether the actions were set (to none, too).
    pub fn has_set_actions(&self) -> bool {
        self.actions.is_some()
    }

    /// These parameters with `other`'s set ones over them (Android's `copyOnlySet`: what an update to an activity's
    /// parameters keeps of the ones before).
    pub fn copy_only_set(&mut self, other: &PictureInPictureParams) {
        if other.aspect_ratio.is_some() {
            self.aspect_ratio = other.aspect_ratio;
        }
        if other.expanded_aspect_ratio.is_some() {
            self.expanded_aspect_ratio = other.expanded_aspect_ratio;
        }
        if other.source_rect_hint.is_some() {
            self.source_rect_hint = other.source_rect_hint;
        }
        if other.auto_enter_enabled.is_some() {
            self.auto_enter_enabled = other.auto_enter_enabled;
        }
        if other.seamless_resize_enabled.is_some() {
            self.seamless_resize_enabled = other.seamless_resize_enabled;
        }
        if other.actions.is_some() {
            self.actions = other.actions.clone();
        }
        if other.close_action.is_some() {
            self.close_action = other.close_action.clone();
        }
        if other.title.is_some() {
            self.title = other.title.clone();
        }
        if other.subtitle.is_some() {
            self.subtitle = other.subtitle.clone();
        }
    }

    /// The action of `id` among its actions and its close action.
    pub fn action(&self, id: u64) -> Option<&RemoteAction> {
        self.actions().iter().chain(self.close_action.as_ref()).find(|a| a.id() == id)
    }

    /// The same with a source rect hint and, where none was set, the aspect ratio of `source` (a modifier's bounds,
    /// px): what the platform is given.
    pub fn with_source(&self, source: Option<IntRect>) -> PictureInPictureParams {
        let mut p = self.clone();
        if let Some(r) = source.filter(|r| r.right > r.left && r.bottom > r.top) {
            if p.source_rect_hint.is_none() {
                p.source_rect_hint = Some(r);
            }
            if p.aspect_ratio.is_none() {
                p.aspect_ratio = Some(Rational::new(r.right - r.left, r.bottom - r.top));
            }
        }
        p
    }
}

/// Builds [`PictureInPictureParams`] (Android's `PictureInPictureParams.Builder`).
///
/// Kotlin: `PictureInPictureParams.Builder`
#[derive(Clone, Default, Debug)]
pub struct PictureInPictureParamsBuilder {
    params: PictureInPictureParams,
}

/// A builder of nothing set (Kotlin's `PictureInPictureParams.Builder()`).
///
/// Kotlin: `PictureInPictureParams.Builder()`
pub fn PictureInPictureParamsBuilder() -> PictureInPictureParamsBuilder {
    PictureInPictureParamsBuilder::default()
}

impl PictureInPictureParamsBuilder {
    pub fn new() -> PictureInPictureParamsBuilder {
        PictureInPictureParamsBuilder::default()
    }

    /// The window's aspect ratio (none: the system's).
    pub fn set_aspect_ratio(mut self, aspect_ratio: Option<Rational>) -> PictureInPictureParamsBuilder {
        self.params.aspect_ratio = aspect_ratio;
        self
    }

    /// Its aspect ratio expanded (Android 13).
    pub fn set_expanded_aspect_ratio(
        mut self,
        expanded_aspect_ratio: Option<Rational>,
    ) -> PictureInPictureParamsBuilder {
        self.params.expanded_aspect_ratio = expanded_aspect_ratio;
        self
    }

    /// Where the content shown is in the activity's window, px (Android's `setSourceRectHint(Rect)`).
    pub fn set_source_rect_hint(mut self, launch_bounds: Option<IntRect>) -> PictureInPictureParamsBuilder {
        self.params.source_rect_hint = launch_bounds;
        self
    }

    /// Entered by itself as the user leaves the app (Android 12; on older ones KompozActivity enters it as the user
    /// leaves, as Android's guidance does in `onUserLeaveHint`).
    pub fn set_auto_enter_enabled(mut self, auto_enter_enabled: bool) -> PictureInPictureParamsBuilder {
        self.params.auto_enter_enabled = Some(auto_enter_enabled);
        self
    }

    /// Resized seamlessly (Android 12): false for a video, which the system then cross-fades.
    pub fn set_seamless_resize_enabled(mut self, seamless_resize_enabled: bool) -> PictureInPictureParamsBuilder {
        self.params.seamless_resize_enabled = Some(seamless_resize_enabled);
        self
    }

    /// Its actions (at most the activity's `max_num_picture_in_picture_actions`; the system shows the first ones).
    pub fn set_actions(mut self, actions: Vec<RemoteAction>) -> PictureInPictureParamsBuilder {
        self.params.actions = Some(actions);
        self
    }

    /// The action replacing the system's close button (Android 13).
    pub fn set_close_action(mut self, action: Option<RemoteAction>) -> PictureInPictureParamsBuilder {
        self.params.close_action = action;
        self
    }

    /// Its title (Android 13).
    pub fn set_title(mut self, title: Option<String>) -> PictureInPictureParamsBuilder {
        self.params.title = title;
        self
    }

    /// Its subtitle (Android 13).
    pub fn set_subtitle(mut self, subtitle: Option<String>) -> PictureInPictureParamsBuilder {
        self.params.subtitle = subtitle;
        self
    }

    pub fn build(&self) -> PictureInPictureParams {
        self.params.clone()
    }
}

/// What a picture-in-picture listener is told (androidx.core's `PictureInPictureModeChangedInfo`).
///
/// Kotlin: `androidx.core.app.PictureInPictureModeChangedInfo`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PictureInPictureModeChangedInfo {
    is_in_picture_in_picture_mode: bool,
}

impl PictureInPictureModeChangedInfo {
    pub fn new(is_in_picture_in_picture_mode: bool) -> PictureInPictureModeChangedInfo {
        PictureInPictureModeChangedInfo { is_in_picture_in_picture_mode }
    }

    pub fn is_in_picture_in_picture_mode(&self) -> bool {
        self.is_in_picture_in_picture_mode
    }
}

/// An activity's screen orientations (Android's `android.content.pm.ActivityInfo`'s `SCREEN_ORIENTATION_*`): what
/// [`set_requested_orientation`](crate::ComponentActivity::set_requested_orientation) and kompoz-ui's
/// `Modifier.screen_orientation` take; and its window's color modes (`COLOR_MODE_*`): what `Modifier.window_color_mode`
/// takes.
///
/// Kotlin: `android.content.pm.ActivityInfo`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ActivityInfo;

impl ActivityInfo {
    /// The window in sRGB.
    pub const COLOR_MODE_DEFAULT: i32 = 0;
    /// The window in a wide gamut (Display P3), where its display shows one.
    pub const COLOR_MODE_WIDE_COLOR_GAMUT: i32 = 1;
    pub const SCREEN_ORIENTATION_UNSET: i32 = -2;
    pub const SCREEN_ORIENTATION_UNSPECIFIED: i32 = -1;
    pub const SCREEN_ORIENTATION_LANDSCAPE: i32 = 0;
    pub const SCREEN_ORIENTATION_PORTRAIT: i32 = 1;
    pub const SCREEN_ORIENTATION_USER: i32 = 2;
    pub const SCREEN_ORIENTATION_BEHIND: i32 = 3;
    pub const SCREEN_ORIENTATION_SENSOR: i32 = 4;
    pub const SCREEN_ORIENTATION_NOSENSOR: i32 = 5;
    pub const SCREEN_ORIENTATION_SENSOR_LANDSCAPE: i32 = 6;
    pub const SCREEN_ORIENTATION_SENSOR_PORTRAIT: i32 = 7;
    pub const SCREEN_ORIENTATION_REVERSE_LANDSCAPE: i32 = 8;
    pub const SCREEN_ORIENTATION_REVERSE_PORTRAIT: i32 = 9;
    pub const SCREEN_ORIENTATION_FULL_SENSOR: i32 = 10;
    pub const SCREEN_ORIENTATION_USER_LANDSCAPE: i32 = 11;
    pub const SCREEN_ORIENTATION_USER_PORTRAIT: i32 = 12;
    pub const SCREEN_ORIENTATION_FULL_USER: i32 = 13;
    pub const SCREEN_ORIENTATION_LOCKED: i32 = 14;
}

/// What a top resumed listener is told ([`ComponentActivity::add_on_top_resumed_activity_changed_listener`]
/// (crate::ComponentActivity::add_on_top_resumed_activity_changed_listener)).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TopResumedActivityChangedInfo {
    is_top_resumed: bool,
    is_in_multi_window_mode: bool,
}

impl TopResumedActivityChangedInfo {
    pub fn new(is_top_resumed: bool, is_in_multi_window_mode: bool) -> TopResumedActivityChangedInfo {
        TopResumedActivityChangedInfo { is_top_resumed, is_in_multi_window_mode }
    }

    /// Whether the activity is the one the user interacts with.
    pub fn is_top_resumed(&self) -> bool {
        self.is_top_resumed
    }

    /// Whether its window is beside others: no longer top resumed, it is still seen there.
    pub fn is_in_multi_window_mode(&self) -> bool {
        self.is_in_multi_window_mode
    }
}

/// What an activity's window does for it (the host's, over its platform: Android's KompozActivity, a desktop's or
/// the web's window). Set on the activity's base part ([`ComponentActivityImpl::set_window`](crate::ComponentActivityImpl::set_window)).
pub trait ActivityWindow {
    /// Enters picture-in-picture with these parameters: whether the system did.
    fn enter_picture_in_picture_mode(&self, params: &PictureInPictureParams) -> bool;
    /// The parameters the activity's picture-in-picture is entered with (and shown with, in it) from now on.
    fn set_picture_in_picture_params(&self, params: &PictureInPictureParams);
    /// How many actions the window shows (Android's; 0 where there is none).
    fn max_num_picture_in_picture_actions(&self) -> i32;
    /// Whether the system may keep a picture of the activity for the recents screen.
    fn set_recents_screenshot_enabled(&self, enabled: bool) {
        let _ = enabled;
    }
    /// The orientation the activity asks for now.
    fn requested_orientation(&self) -> i32;
    /// The orientation the activity asks for from now on (`SCREEN_ORIENTATION_UNSET`: the one it had).
    fn set_requested_orientation(&self, orientation: i32);
    /// The window as its own type, for what the UI's crates add to an activity of theirs (edge to edge: the host's
    /// window); none by default.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rationals_are_reduced_as_androids() {
        assert_eq!(Rational(32, 18), Rational(16, 9));
        assert_eq!((Rational(32, 18).numerator(), Rational(32, 18).denominator()), (16, 9));
        assert_eq!((Rational(3, -6).numerator(), Rational(3, -6).denominator()), (-1, 2));
        assert!(Rational(0, 0).is_nan() && Rational(5, 0).is_infinite() && !Rational(5, 0).is_finite());
        assert_eq!(Rational(0, 7), Rational(0, 1));
        assert_eq!(Rational(16, 9).to_string(), "16/9");
        assert_eq!(Rational(-1, 0).to_string(), "-Infinity");
        assert!((Rational(16, 9).float_value() - 1.777_777_8).abs() < 1e-6);
    }

    #[test]
    fn params_are_built_and_updated_as_androids() {
        let clicks = Rc::new(Cell::new(0));
        let c = clicks.clone();
        let play = RemoteAction(
            RemoteActionIcon::create_with_resource("android", "ic_media_play"),
            "Play",
            "Play the video",
            move || c.set(c.get() + 1),
        );
        let params = PictureInPictureParamsBuilder()
            .set_aspect_ratio(Some(Rational(16, 9)))
            .set_auto_enter_enabled(true)
            .set_seamless_resize_enabled(false)
            .set_actions(vec![play.clone()])
            .build();
        assert_eq!(params.aspect_ratio(), Some(Rational(16, 9)));
        assert!(params.is_auto_enter_enabled() && !params.is_seamless_resize_enabled());
        assert_eq!(params.actions().len(), 1);
        params.action(play.id()).expect("its action").click();
        assert_eq!(clicks.get(), 1);
        assert!(params.action(play.id() + 1000).is_none());
        // An update keeps what it doesn't set (Activity.setPictureInPictureParams's copyOnlySet).
        let mut now = params.clone();
        now.copy_only_set(&PictureInPictureParamsBuilder().set_actions(Vec::new()).build());
        assert_eq!(now.aspect_ratio(), Some(Rational(16, 9)));
        assert!(now.actions().is_empty() && now.has_set_actions());
        // Defaults: Android's.
        let none = PictureInPictureParamsBuilder().build();
        assert!(!none.is_auto_enter_enabled() && none.is_seamless_resize_enabled() && !none.has_set_aspect_ratio());
    }

    #[test]
    fn a_source_gives_the_hint_and_the_ratio_where_they_arent_set() {
        let source = Some(IntRect::new(0, 100, 1080, 708));
        let p = PictureInPictureParamsBuilder().build().with_source(source);
        assert_eq!(p.source_rect_hint(), source);
        assert_eq!(p.aspect_ratio(), Some(Rational(1080, 608)));
        let set = PictureInPictureParamsBuilder()
            .set_aspect_ratio(Some(Rational(4, 3)))
            .set_source_rect_hint(Some(IntRect::new(1, 2, 3, 4)))
            .build()
            .with_source(source);
        assert_eq!(
            (set.aspect_ratio(), set.source_rect_hint()),
            (Some(Rational(4, 3)), Some(IntRect::new(1, 2, 3, 4)))
        );
        // (an empty source: nothing)
        let empty = PictureInPictureParamsBuilder().build().with_source(Some(IntRect::new(5, 5, 5, 9)));
        assert_eq!((empty.aspect_ratio(), empty.source_rect_hint()), (None, None));
    }

    #[test]
    fn icons_take_their_part_of_the_data() {
        let icon = RemoteActionIcon::create_with_data(&[1, 2, 3, 4, 5], 1, 3);
        assert_eq!(icon, RemoteActionIcon::Data(Arc::new(vec![2, 3, 4])));
        assert_eq!(RemoteActionIcon::create_with_data(&[1, 2], 1, 10), RemoteActionIcon::Data(Arc::new(vec![2])));
    }
}
