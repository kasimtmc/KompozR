//! What the UI asks of the platform and what it tells the UI (Compose's `androidx.compose.ui.platform`): the
//! platform's callbacks (each doing nothing by default, so a headless host works),
//! the view configuration, what the system UI covers (kept in states the host updates) and moving the keyboard by
//! hand, the text toolbar (Compose's TextToolbar, the host's handing it to the platform), the ui composition locals
//! the host provides at the root (the font family resolver text resolves its families with among them), and the
//! modifiers whose effect is the window's
//! (`keep_screen_on`, `secure_window`, `sensitive_content`, `preferred_frame_rate`, `system_gesture_exclusion`).

pub use crate::clipboard::{ClipEntry, ClipItem, ClipMetadata};
use crate::graphics_context::GraphicsContext;
use crate::layout::LayoutCoordinates;
use crate::modifier::{Modifier, ModifierNode, ModifierNodeElement, NodeCx};
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_graphics::{Color, Density, ImageBitmap, IntRect, IntSize, LayoutDirection, Offset, Path, Rect, Size};
use kompoz_runtime::{KompozitionLocal, MutableState, SnapshotMutationPolicy, mutable_state_of};
use kompoz_text::{AnnotatedString, FakeFontFamilyResolver, FontFamilyResolver, FontFamilyResolverImpl};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

// ---------------------------------------------------------------------------------------------------------------
// Values the callbacks carry

/// The text, selection and composition of the focused text field, as an input method sees them; indices are byte
/// offsets in `text`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TextEditState {
    pub text: String,
    pub selection_start: usize,
    pub selection_end: usize,
    /// The span an input method is composing, if any.
    pub composition: Option<(usize, usize)>,
}

impl TextEditState {
    /// No text, the caret at its start: what an editor without a field of its own starts a session with.
    ///
    /// Kotlin: `TextEditState()`
    pub fn new() -> TextEditState {
        TextEditState::default()
    }

    /// `text` with the caret at its end.
    pub fn caret_at_end(text: impl Into<String>) -> TextEditState {
        let text = text.into();
        let end = text.len();
        TextEditState { text, selection_start: end, selection_end: end, composition: None }
    }
}

/// The software keyboard a field wants (Compose's KeyboardType): what text-input-v3 is told as the field's content
/// purpose and hints.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum KeyboardType {
    #[default]
    Unspecified,
    Text,
    Ascii,
    Number,
    Phone,
    Uri,
    Email,
    Password,
    NumberPassword,
    Decimal,
    /// A password shown as it is typed.
    PasswordVisible,
    PostalAddress,
    PersonName,
    EmailSubject,
    ShortMessage,
    LongMessage,
    /// Text filtering a list.
    Filter,
    /// Text spelled out phonetically.
    Phonetic,
    DateTime,
    Date,
    Time,
    /// A number that may be negative.
    NumberSigned,
    /// A decimal that may be negative.
    DecimalSigned,
    DecimalPassword,
    NumberPasswordSigned,
    DecimalPasswordSigned,
}

/// The action key a field shows (Compose's ImeAction).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ImeAction {
    #[default]
    Unspecified,
    Default,
    None,
    Go,
    Search,
    Send,
    Previous,
    Next,
    Done,
}

/// How the keyboard capitalizes (Compose's KeyboardCapitalization).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum KeyboardCapitalization {
    #[default]
    Unspecified,
    None,
    Characters,
    Words,
    Sentences,
}

/// What the platform's input method is given beyond the common options (Compose's PlatformImeOptions): Android's
/// private IME options (`EditorInfo.privateImeOptions`); the desktop's input methods take nothing more.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct PlatformImeOptions {
    pub private_ime_options: Option<String>,
}

/// What a focused field asks of the input method (Compose's ImeOptions, as KeyboardOptions makes it with a field's
/// single-lineness).
#[derive(Clone, PartialEq, Debug)]
pub struct ImeOptions {
    pub keyboard_type: KeyboardType,
    pub ime_action: ImeAction,
    pub capitalization: KeyboardCapitalization,
    pub auto_correct: bool,
    pub single_line: bool,
    /// False: the typing goes to the field, the software keyboard stays as it is (Compose's fields decide
    /// it with KeyboardOptions' `showKeyboardOnFocus`).
    pub show_keyboard: bool,
    pub platform_ime_options: Option<PlatformImeOptions>,
    /// The languages the input method is hinted to type in (empty: none).
    pub hint_locales: kompoz_text::LocaleList,
}

impl ImeOptions {
    /// The defaults: no keyboard type or action asked for, autocorrect on, one line (Compose's `ImeOptions()`).
    ///
    /// Kotlin: `ImeOptions()`
    pub fn new() -> ImeOptions {
        ImeOptions::default()
    }
}

impl Default for ImeOptions {
    fn default() -> Self {
        ImeOptions {
            keyboard_type: KeyboardType::Unspecified,
            ime_action: ImeAction::Unspecified,
            capitalization: KeyboardCapitalization::Unspecified,
            auto_correct: true,
            single_line: true,
            show_keyboard: true,
            platform_ime_options: None,
            hint_locales: kompoz_text::LocaleList::empty(),
        }
    }
}

/// The mouse cursor over something (Compose's PointerIcon, and other cursors of KompozR's).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PointerIcon {
    #[default]
    Default,
    Hand,
    Text,
    Crosshair,
    Move,
    ResizeHorizontal,
    ResizeVertical,
    NotAllowed,
    Wait,
    /// A stylus over a field it can write into by hand (Compose's `handwritingPointerIcon`: Android 14's
    /// `PointerIcon.TYPE_HANDWRITING`; the text cursor where the platform has none).
    Handwriting,
    /// (stage 20) Resizing a window from an edge or corner (AWT's `N_RESIZE_CURSOR`… that Compose Desktop's
    /// undecorated windows' resizer shows; CSS's `n-resize`…): the desktop's own cursor for it — Windows' and older
    /// macOS's have one for both ends of a side or a diagonal.
    Resize(crate::window::ResizeEdge),
    /// (stage 20, KompozR's own: Compose has none) No cursor at all while the pointer is over the node (a full-screen
    /// video's controls hidden after a while: the cursor with them), shown again as the node asks for another
    /// (`Default` on the next move): Wayland's `wl_pointer.set_cursor` without a surface, X11's empty cursor on the
    /// window, Windows' `SetCursor(NULL)`, an empty `NSCursor` on macOS, CSS's `cursor: none`, Android's
    /// `PointerIcon.TYPE_NULL`.
    Hidden,
}

/// Whether the platform's input method takes handwriting from a stylus over a text field (Compose's
/// `isStylusHandwritingSupported`: Android 14 and later): set by the platform as it starts, read by the text fields
/// as they compose (their stylus handwriting modifier). False until a platform says so.
static STYLUS_HANDWRITING_SUPPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether stylus handwriting is supported (Compose's `isStylusHandwritingSupported`).
pub fn is_stylus_handwriting_supported() -> bool {
    STYLUS_HANDWRITING_SUPPORTED.load(std::sync::atomic::Ordering::Relaxed)
}

/// The platform's say on stylus handwriting (Android: API 34 and later).
pub fn set_stylus_handwriting_supported(supported: bool) {
    STYLUS_HANDWRITING_SUPPORTED.store(supported, std::sync::atomic::Ordering::Relaxed);
}

/// What opens the system's emoji and symbols palette (Compose desktop's `showCharacterPalette`: macOS's
/// `orderFrontCharacterPalette`), set by a platform that has one as it starts; none: there is none (Linux, Windows,
/// a headless host). Process-wide, as the palette is the system's.
static CHARACTER_PALETTE: std::sync::Mutex<Option<fn()>> = std::sync::Mutex::new(None);

/// Opens the system's emoji and symbols palette where the platform has one (a text field's
/// `KeyCommand::CHARACTER_PALETTE`, macOS's Control-Command-Space); nothing elsewhere.
pub fn show_character_palette() {
    let open = *CHARACTER_PALETTE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(open) = open {
        open();
    }
}

/// The platform's way of opening the character palette ([`show_character_palette`]); none: it has none.
pub fn set_character_palette(open: Option<fn()>) {
    *CHARACTER_PALETTE.lock().unwrap_or_else(|e| e.into_inner()) = open;
}

/// A kind of haptic feedback (Compose's HapticFeedbackType).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HapticFeedbackType {
    LongPress,
    TextHandleMove,
    Confirm,
    Reject,
    ContextClick,
    GestureEnd,
    GestureThresholdActivate,
    KeyboardTap,
    SegmentTick,
    SegmentFrequentTick,
    ToggleOn,
    ToggleOff,
    VirtualKey,
}

/// The size an image is wanted at, for a big one to be decoded smaller: 0 by 0 for the
/// whole image; `fill`, it is to cover that box rather than fit in it (the box of the image as shown: turned as its
/// EXIF orientation says where `exif_orientation` reads it). `exif_orientation`: which files' EXIF orientation is
/// applied (Coil's `ExifOrientationStrategy`; none by default, as BitmapFactory; Coil's requests respect it).
/// `max_width` x `max_height`: the most it is decoded to each way (Coil's `maxBitmapSize`; 4096 x 4096 by default,
/// [`MAX_IMAGE_DIMENSION`](kompoz_graphics::MAX_IMAGE_DIMENSION); 0 or less: none that way, the image at its full
/// size — see [`original`](ImageRequestSize::original)). `jpeg_dct_scaling`: a JPEG decoded smaller is scaled down as it
/// is decoded ([`kompoz_graphics::ImageRequestSize`]'s; false by default; nothing to the browser's decoder, which
/// decodes the web's URLs). `exact`: the image made exactly the size asked for (Coil's `Precision.EXACT`: fit in the
/// box, or cover it, to the pixel, scaled up too), not the power of two nearest above it as by default.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImageRequestSize {
    pub width: i32,
    pub height: i32,
    pub fill: bool,
    pub exif_orientation: kompoz_graphics::ExifOrientationPolicy,
    pub max_width: i32,
    pub max_height: i32,
    pub jpeg_dct_scaling: bool,
    pub exact: bool,
    /// An Ultra HDR picture's gain map kept with it (shown in HDR).
    pub allow_hdr: bool,
    /// An animated GIF's or WebP's other frames kept with its first
    /// ([`ImageBitmap::animation`](kompoz_graphics::ImageBitmap::animation)).
    pub allow_animation: bool,
}

/// The whole image, at most 4096 x 4096, its EXIF orientation not applied.
impl Default for ImageRequestSize {
    fn default() -> ImageRequestSize {
        ImageRequestSize {
            width: 0,
            height: 0,
            fill: false,
            exif_orientation: kompoz_graphics::ExifOrientationPolicy::Ignore,
            max_width: kompoz_graphics::MAX_IMAGE_DIMENSION,
            max_height: kompoz_graphics::MAX_IMAGE_DIMENSION,
            jpeg_dct_scaling: false,
            exact: false,
            allow_hdr: false,
            allow_animation: false,
        }
    }
}

impl ImageRequestSize {
    /// The whole image at its full size, however big (BitmapFactory's `inSampleSize = 1`; Coil's `Size.ORIGINAL` with
    /// `maxBitmapSize(Size.ORIGINAL)`): a photo to edit and save; a bitmap bigger than the GPU's textures is drawn in
    /// tiles.
    pub fn original() -> ImageRequestSize {
        ImageRequestSize { max_width: 0, max_height: 0, ..ImageRequestSize::default() }
    }

    /// As kompoz-graphics' decoders take it.
    pub fn decode_size(&self) -> kompoz_graphics::ImageRequestSize {
        kompoz_graphics::ImageRequestSize::new(self.width, self.height, self.fill)
            .with_max_size(self.max_width, self.max_height)
            .with_jpeg_dct_scaling(self.jpeg_dct_scaling)
            .with_exact(self.exact)
            .with_allow_hdr(self.allow_hdr)
            .with_allow_animation(self.allow_animation)
    }
}

/// The platform's own window the UI is drawn in, for what lays a view of the platform's over it (a `WebView`'s page
/// on Windows, macOS and the web: WebView2's controller, a WKWebView, an `<iframe>`): its native handle, read on the
/// UI thread while the window is there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NativeWindow {
    /// A Win32 window: its `HWND`.
    Win32 { hwnd: isize },
    /// An AppKit window: its content view (the `NSView` KompozR draws into), as an address.
    AppKit { ns_view: usize },
    /// The web page's canvas (there is one: the page's glue knows it).
    Web,
    /// Android's activity (there is one: the platform's own).
    Android,
}

/// (stage 17 V7) A layer of the platform's own under the window's content (a video's native layer: media3's
/// SurfaceView way on the desktops and the web), what another renderer — a player's video sink — draws into, the
/// system compositing it under KompozR's frames: the composable over it leaves a transparent hole (drawn with
/// `BlendMode::Clear`), so what the app draws over it (controls, subtitles) shows over the picture. While a window has
/// one, its frames are composited with their alpha. Dropped: gone.
pub trait NativeLayer {
    /// What a renderer draws into.
    fn handle(&self) -> NativeLayerHandle;
    /// Where it is in the window (px) and the part of it that shows, from its top left (none: hidden).
    fn place(&self, bounds: IntRect, visible: Option<IntRect>);
    /// What the app draws over it (window px), where a layer laid over the content (X11's) is cut so that it shows;
    /// a layer under the content shows the app's drawing over it already (the hole is only where nothing is drawn).
    fn set_covered(&self, covered: &[IntRect]) {
        let _ = covered;
    }
    /// Its size as last placed, in its handle's units (Wayland's: the surface's points; px elsewhere); (0, 0) while
    /// hidden.
    fn size(&self) -> (i32, i32);
}

/// The parts of `visible` that `covered` leaves (disjoint rectangles, px): what a view of the platform's laid over the
/// window shows of itself — the part of it the layouts around it don't clip, less what the app draws over it (a
/// WebView's overlay engine's view, X11's native layer).
pub fn visible_parts(visible: IntRect, covered: &[IntRect]) -> Vec<IntRect> {
    let empty = |r: &IntRect| r.right <= r.left || r.bottom <= r.top;
    let mut parts = if empty(&visible) { Vec::new() } else { vec![visible] };
    for hole in covered.iter().filter(|h| !empty(h)) {
        let mut next = Vec::with_capacity(parts.len() + 3);
        for r in parts {
            if hole.right <= r.left || hole.left >= r.right || hole.bottom <= r.top || hole.top >= r.bottom {
                next.push(r);
                continue;
            }
            // (the bands above and below the hole, then the parts left and right of it between them)
            let (top, bottom) = (hole.top.max(r.top), hole.bottom.min(r.bottom));
            let pieces = [
                IntRect::new(r.left, r.top, r.right, top),
                IntRect::new(r.left, bottom, r.right, r.bottom),
                IntRect::new(r.left, top, hole.left.max(r.left), bottom),
                IntRect::new(hole.right.min(r.right), top, r.right, bottom),
            ];
            next.extend(pieces.into_iter().filter(|p| !empty(p)));
        }
        parts = next;
    }
    parts
}

/// What a [`NativeLayer`] is, for the renderer drawing into it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NativeLayerHandle {
    /// A Wayland surface (a subsurface under the window's, as big as the layer): libwayland's display and the
    /// surface's `wl_surface *`.
    Wayland { display: usize, surface: usize },
    /// A Core Animation layer under the window's content (its `CALayer *`), as big as the layer.
    AppKit { layer: usize },
    /// A DirectComposition visual under the window's content (its `IDCompositionVisual2 *`, at the layer's place,
    /// clipped to the part that shows) and the device that commits it (its `IDCompositionDesktopDevice *`).
    DirectComposition { device: usize, visual: usize },
    /// An element of the page under the canvas, as big as the layer (its id in the page's glue).
    Web { element: u32 },
    /// An X11 child window over the window's content at the layer's place (its XID), cut where the app draws over
    /// it.
    X11 { window: u64 },
}

/// What a platform does for the UI. Every method does nothing by default (a
/// headless host).
pub trait PlatformCallbacks {
    /// What schedules a frame, callable from any thread (the host keeps it).
    fn waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        None
    }
    /// Shows (or shows again) or hides the keyboard or input method for the focused field, over `area`.
    fn text_input(&self, active: bool, area: Rect, state: &TextEditState, options: &ImeOptions) {
        let _ = (active, area, state, options);
    }
    /// The app changed the focused field's text itself: the input method synced again.
    fn text_input_changed(&self, state: &TextEditState) {
        let _ = state;
    }
    /// The focused field's state changed outside the input method, `restart` saying whether the input method starts
    /// over with it (Android's `restartInput`: the field's content changed under it, as Compose's Android sessions
    /// decide — not a key the input method sent, nor typing the field's processor already had) or only hears where
    /// the selection and composition are now (`updateSelection`). By default [`text_input_changed`](Self::text_input_changed)
    /// (a platform whose input method rereads the field either way).
    fn text_input_updated(&self, state: &TextEditState, restart: bool) {
        let _ = restart;
        self.text_input_changed(state);
    }
    /// The focused field's text was laid out again or moved, while its input session is open (Compose's
    /// `updateTextLayoutResult`, what Android's CursorAnchorInfo is made of): where each character and line of what
    /// the input method sees is, in the window. Told only when it changed; it holds until the session closes
    /// (`text_input` inactive) — before the first, only the caret's box (`text_input`'s area) is known.
    fn update_text_layout_result(&self, layout: &crate::platform_text_layout::PlatformTextLayout) {
        let _ = layout;
    }
    fn cursor(&self, icon: PointerIcon) {
        let _ = icon;
    }
    /// The icon a hovering stylus shows, none for the platform's own (Compose's `setStylusHoverIcon`).
    fn stylus_hover_icon(&self, icon: Option<PointerIcon>) {
        let _ = icon;
    }
    /// Decodes an image asset.
    fn load_image(&self, path: &str) -> Option<ImageBitmap> {
        let _ = path;
        None
    }
    /// Loads an image away from the UI thread (an asset or file path, or an http(s) URL) and calls `done` with it,
    /// from any thread; a big one may be decoded smaller for `size`.
    fn load_image_async(&self, model: &str, size: ImageRequestSize, done: Box<dyn FnOnce(Option<ImageBitmap>) + Send>) {
        let _ = (model, size);
        done(None);
    }
    /// The same, `done` given with the image the stamp its file had as it was read
    /// ([`image_stamp_async`](PlatformCallbacks::image_stamp_async)): what tells a cache whether it is still that file's.
    fn load_image_stamped_async(
        &self,
        model: &str,
        size: ImageRequestSize,
        done: Box<dyn FnOnce(Option<ImageBitmap>, Option<String>) + Send>,
    ) {
        self.load_image_async(model, size, Box::new(move |image| done(image, None)));
    }
    /// What tells `model`'s file from what it was before it was changed (its modified time and size, say), read away
    /// from the UI thread, for `done` (called from any thread, at once where there is nothing to read): another text
    /// once the file is another; none for what has none (an http(s) URL, the app's assets) or can't tell it.
    fn image_stamp_async(&self, model: &str, done: Box<dyn FnOnce(Option<String>) + Send>) {
        let _ = model;
        done(None);
    }
    /// Decodes an image file's bytes away from the UI thread, as
    /// [`load_image_async`](PlatformCallbacks::load_image_async) does a file's (in every format it does), and calls
    /// `done` with it, from any thread. By default with KompozR's decoders alone.
    fn decode_image_async(
        &self,
        bytes: Arc<[u8]>,
        size: ImageRequestSize,
        done: Box<dyn FnOnce(Option<ImageBitmap>) + Send>,
    ) {
        kompoz_coroutines::run_in_background(move || {
            done(kompoz_graphics::decode_image_oriented(&bytes, size.decode_size(), size.exif_orientation));
        });
    }
    /// What the clipboard holds (Compose's `Clipboard.getClipEntry`): another app's read only as its items are asked
    /// for ([`ClipItem::from_reader`](crate::clipboard::ClipItem::from_reader)); the app's own as it put it there.
    /// None when it holds nothing.
    fn get_clip_entry(&self) -> Option<ClipEntry> {
        None
    }
    /// Puts `entry` on the clipboard, offered to other apps as its types (Compose's `Clipboard.setClipEntry`); none
    /// clears it.
    fn set_clip_entry(&self, entry: Option<ClipEntry>) {
        let _ = entry;
    }
    /// (stage 19) Follows the system's clipboard (`watching`) or no longer: while it does, each change of its
    /// content is told with [`primary_clip_changed`](crate::clipboard_watch::primary_clip_changed) (the app core's
    /// `ClipboardChanged` event). Told as the first listener comes and the last goes
    /// ([`Clipboard::add_primary_clip_changed_listener`]).
    fn watch_clipboard(&self, watching: bool) {
        let _ = watching;
    }
    /// (stage 19) How the platform tells the clipboard's changes.
    fn clipboard_watch_support(&self) -> crate::clipboard_watch::ClipboardWatchSupport {
        crate::clipboard_watch::ClipboardWatchSupport::Unsupported
    }
    /// The window edge to edge with its system bars looking as `style` says (the app's
    /// [`enable_edge_to_edge`](crate::edge_to_edge::EnableEdgeToEdge::enable_edge_to_edge), worked out for the
    /// configuration now): each bar's scrim, the navigation bar's contrast, dark icons over light bars or light ones
    /// over dark. Android's; the platforms without system bars ignore it.
    fn enable_edge_to_edge(&self, style: crate::edge_to_edge::EdgeToEdgeStyle) {
        let _ = style;
    }
    /// The screen shown changed (a NavHost's top entry, as its path): the web puts it in the address.
    fn location_changed(&self, path: &str) {
        let _ = path;
    }
    fn open_uri(&self, uri: &str) {
        let _ = uri;
    }
    fn haptic_feedback(&self, kind: HapticFeedbackType) {
        let _ = kind;
    }
    fn hide_software_keyboard(&self) {}
    /// The input method's handwriting started for the focused field's session (a stylus moved past the
    /// handwriting slop over it: Compose's `startStylusHandwriting`, Android 14's
    /// `InputMethodManager.startStylusHandwriting`).
    fn start_stylus_handwriting(&self) {}
    /// Whether the keyboard can be moved by hand (Android 11+'s WindowInsetsAnimationController): what
    /// `ime_nested_scroll` drives through `ime_control_by` and `ime_control_end`.
    fn can_control_ime(&self) -> bool {
        false
    }
    /// The keyboard moved by hand (Android 11+): by `px` up (down if negative).
    fn ime_control_by(&self, px: f32) {
        let _ = px;
    }
    /// Let go with a velocity (px/s, up positive), to finish shown or hidden.
    fn ime_control_end(&self, velocity: f32) {
        let _ = velocity;
    }
    /// Draws `draw` (px, from 0, 0) offscreen and returns the pixels (a GraphicsLayer's `toImageBitmap`).
    fn render_image(&self, size: Size, draw: &dyn Fn(&mut dyn GraphicsContext)) -> Option<ImageBitmap> {
        let _ = (size, draw);
        None
    }
    /// Autofill: a field (by its semantics id) got the focus (with its bounds) or lost it.
    fn autofill_focus(&self, id: u64, bounds: Rect, entered: bool) {
        let _ = (id, bounds, entered);
    }
    /// Autofill: its text changed.
    fn autofill_value(&self, id: u64, text: &str) {
        let _ = (id, text);
    }
    /// Autofill: it came into the layout or went.
    fn autofill_visibility(&self, id: u64, visible: bool) {
        let _ = (id, visible);
    }
    /// Autofill: the form was sent (commit) or dropped.
    fn autofill_done(&self, commit: bool) {
        let _ = commit;
    }
    /// Autofill: a field (by its semantics id, at its bounds in the window) asks to be filled (a text toolbar's
    /// autofill item: Compose's `requestAutofill`).
    fn autofill_request(&self, id: u64, bounds: Rect) {
        let _ = (id, bounds);
    }
    /// Where the system's edge swipes (back, home) are kept off, px in the window: told whenever it changes
    /// (Android's `View.setSystemGestureExclusionRects`).
    fn system_gesture_exclusion(&self, rects: &[IntRect]) {
        let _ = rects;
    }
    /// An asset's bytes (the app's assets, or a file next to the binary).
    fn read_asset(&self, path: &str) -> Option<Vec<u8>> {
        let _ = path;
        None
    }
    /// Shows (or shows again) the platform's floating text toolbar over `rect` (px in the window) with the actions
    /// it offers (the host's [`TextToolbar`], Android's floating ActionMode).
    fn show_text_toolbar(&self, rect: Rect, actions: &TextToolbarActions) {
        let _ = (rect, actions);
    }
    /// Hides the text toolbar.
    fn hide_text_toolbar(&self) {}
    /// (stage 20, KompozR's own) Shows `menu` as the platform's own context menu (Windows' popup menu, macOS's
    /// `NSMenu`, Android's floating toolbar), or — the same number again, a floating toolbar shown — moves it and
    /// shows its items: whether the platform shows it (none where it has no menu of its own, or not of that style).
    /// Once it closes the platform tells the host which item was picked, if any
    /// ([`KompozHost::platform_context_menu_closed`](crate::KompozHost::platform_context_menu_closed), with its
    /// number), however it closed but by [`dismiss_context_menu`](Self::dismiss_context_menu).
    fn show_context_menu(&self, menu: &crate::context_menu::PlatformContextMenuRequest<'_>) -> bool {
        let _ = menu;
        false
    }
    /// (stage 20) Closes context menu `id` if it is still shown (the app closed it: nothing is told back).
    fn dismiss_context_menu(&self, id: u64) {
        let _ = id;
    }
    /// (stage 20, KompozR's own) The color the platform's context menus of `style` draw their items' texts in, in
    /// their dark form or their light one (`dark`: the app's, [`PlatformContextMenuRequest::dark`]) — what an item's
    /// icon drawn by the app is drawn in, as the app's own menus draw a leading icon in the item's color: none where
    /// it doesn't say.
    ///
    /// [`PlatformContextMenuRequest::dark`]: crate::context_menu::PlatformContextMenuRequest::dark
    fn context_menu_content_color(
        &self,
        style: crate::context_menu::PlatformContextMenuStyle,
        dark: bool,
    ) -> Option<Color> {
        let _ = (style, dark);
        None
    }
    /// (stage 20, KompozR's own) The app set its night mode ([`set_default_night_mode`]: told at each call, and as
    /// the callbacks are given to a host if it was set before): the platform draws its own UI light or dark with it
    /// — Android's app night mode, Windows' frames and menus, macOS's app appearance, X11's frames, the web page's
    /// `color-scheme`. Nothing on a headless host.
    ///
    /// [`set_default_night_mode`]: crate::night_mode::set_default_night_mode
    fn night_mode_changed(&self, mode: crate::night_mode::NightMode) {
        let _ = mode;
    }
    /// (stage 20, KompozR's own) Other apps' actions on a selected text the platform offers (Android's
    /// `ACTION_PROCESS_TEXT` activities: Translate, a dictionary's, …), in the system's order: none where it has
    /// none.
    fn process_text_actions(&self) -> Vec<crate::context_menu::ProcessTextAction> {
        Vec::new()
    }
    /// (stage 20, KompozR's own) Runs `action` on `text` (a text's selection): whether it started. An editable
    /// text's action may give back a text to put in place of the selection: the platform tells it to the host
    /// ([`KompozHost::process_text_result`](crate::KompozHost::process_text_result), with `id`); a read-only text's
    /// gives nothing back.
    fn process_text(
        &self,
        id: u64,
        action: &crate::context_menu::ProcessTextAction,
        text: &str,
        editable: bool,
    ) -> bool {
        let _ = (id, action, text, editable);
        false
    }
    /// Starts the platform's own drag and drop of `drag`, a drag within the app that left the window (as Compose's
    /// drags are the platform's: Wayland's data device with an icon surface of its decoration, X11's XDND source):
    /// whether it took it. It reports the drag over the window again as `external_drag_*` (the host knows it for
    /// its own: what it carries comes back with it) and its end with `KompozHost::platform_drag_ended`.
    fn start_drag_and_drop(&self, drag: &crate::draganddrop::PlatformDragAndDrop) -> bool {
        let _ = drag;
        false
    }
    /// Enters picture-in-picture with `params` (the activity's, with its tree's source: Android's
    /// `enterPictureInPictureMode`): whether the system did. None but Android's has one.
    fn enter_picture_in_picture(&self, params: &kompoz_lifecycle::PictureInPictureParams) -> bool {
        let _ = params;
        false
    }
    /// How many actions the platform's picture-in-picture window shows (0: it has none).
    fn max_picture_in_picture_actions(&self) -> i32 {
        0
    }
    /// The orientation the activity asks for now, as the platform has it (Android's `getRequestedOrientation`:
    /// the manifest's until the app asks for another).
    fn requested_orientation(&self) -> i32 {
        kompoz_lifecycle::ActivityInfo::SCREEN_ORIENTATION_UNSPECIFIED
    }
    /// Whether the system may keep a picture of the activity for the recents screen (Android 13's
    /// `setRecentsScreenshotEnabled`).
    fn set_recents_screenshot_enabled(&self, enabled: bool) {
        let _ = enabled;
    }
    /// (stage 19, KompozR's own) The least size the content of `owner` (a `SmoothScaling`'s layout: its number) needs
    /// the window to be, px of the window's content, title bar and all; none: it asks no longer (it left the tree).
    /// A desktop keeps the largest its owners ask as the window's minimum size (the size the user can't drag it
    /// under); a platform whose windows the system sizes keeps none.
    fn set_content_min_size(&self, owner: u64, size: Option<IntSize>) {
        let _ = (owner, size);
    }
    /// (stage 20, KompozR's own) What a window's own chrome asks of the window the host is in (an undecorated
    /// window's title bar and frame the app draws: `WindowDraggableArea`, `Modifier.window_resize_handle`), at `at`
    /// (px in the window): done by the platform's app core once the host's events are handled (the window manager's
    /// move, resizing, maximizing, menu). Nothing where the platform has no windows of the app's to move.
    fn window_action(&self, action: crate::window::WindowAction, at: Offset) {
        let _ = (action, at);
    }
    /// (stage 20, KompozR's own) What a part of the window's own chrome is to the window system, `owner` its
    /// node's number: `area` at `bounds` (px in the window), or none (it left the tree). Windows answers its hit test
    /// there by it (`HTMAXBUTTON`: its snap layouts; `HTLEFT`…: its own sizing); elsewhere nothing needs it.
    fn set_window_hit_area(&self, owner: u64, area: Option<(crate::window::WindowHitArea, Rect)>) {
        let _ = (owner, area);
    }
    /// The platform's own window the UI is in (what a platform view is laid over: a `WebView`'s page on Windows,
    /// macOS and the web); none for a headless host.
    fn native_window(&self) -> Option<NativeWindow> {
        None
    }
    /// (stage 17 V7) A layer of the platform's own under the window's content (see [`NativeLayer`]); none where the
    /// platform has none.
    fn native_layer(&self) -> Option<Rc<dyn NativeLayer>> {
        None
    }
    /// [`render_image`](PlatformCallbacks::render_image) where the device reads its pixels back later (WebGPU maps
    /// a buffer a turn after): `draw` drawn now, `done` given the image once it is read (on the UI thread). By default
    /// `render_image`'s, at once.
    fn render_image_async(
        &self,
        size: Size,
        draw: &dyn Fn(&mut dyn GraphicsContext),
        done: Box<dyn FnOnce(Option<ImageBitmap>)>,
    ) {
        done(self.render_image(size, draw));
    }
    /// A drag within the app began (the host gave it the pointer): what a platform whose own drag needs the drag's
    /// icon at once when it begins (the web's `dragstart`: `setDragImage`) prepares now.
    fn in_app_drag_started(&self, drag: &crate::draganddrop::PlatformDragAndDrop) {
        let _ = drag;
    }
    /// The window as another process's dialogs name it, to be shown over it and modal to it: the XDG desktop
    /// portal's `parent_window` (`x11:<its XID in hex>`, or `wayland:<its handle>` as xdg-foreign exported it) on
    /// Linux; none elsewhere (Windows and macOS name it by [`native_window`](Self::native_window)), or where there is
    /// none (no window yet, a compositor without xdg-foreign). What a KompozR library's dialogs and portal requests
    /// are given (kompoz-filekit's file dialogs).
    fn portal_parent_window(&self) -> Option<String> {
        None
    }
}

/// The callbacks of a headless host: nothing.
pub struct NoPlatform;
impl PlatformCallbacks for NoPlatform {}

// ---------------------------------------------------------------------------------------------------------------
// The view configuration

/// The platform's gesture thresholds (Compose's ViewConfiguration), in px for the lengths.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ViewConfiguration {
    pub long_press_timeout: Duration,
    pub double_tap_timeout: Duration,
    pub double_tap_min_time: Duration,
    /// How far a pointer moves before it is a drag.
    pub touch_slop: f32,
    /// The least size of something touched (48 dp at density 1: Compose's default).
    pub minimum_touch_target_size: Size,
    /// The fastest fling, px/s.
    pub maximum_fling_velocity: f32,
    /// The slowest fling, px/s.
    pub minimum_fling_velocity: f32,
    /// How far a mouse moves before a press is a drag (Compose desktop's handwriting slop is separate).
    pub handwriting_slop: f32,
    // KompozR's, what a desktop's settings say where Compose has fixed values:
    /// The rectangle, centered on a click, a second click lands within to count with it (a double click; Windows'
    /// SM_CXDOUBLECLK × SM_CYDOUBLECLK), px; none: within the pointer's slop (Compose's click counting).
    pub double_click_area: Option<Size>,
    /// How long a text field's cursor shows, then hides (Windows' caret blink time); none: it doesn't blink (the
    /// system's "none", as `LocalCursorBlinkEnabled` off). Compose's: 500 ms.
    pub cursor_blink_interval: Option<Duration>,
    /// What a mouse wheel's notch scrolls (Windows' "lines to scroll at a time").
    pub wheel_scroll_amount: WheelScrollAmount,
}

/// What a mouse wheel's notch scrolls, as the system says (Windows' SPI_GETWHEELSCROLLLINES): lines, three of them
/// KompozR's notch of 64 dp (Compose's, Android's scroll factor) — Windows' default —, or a page: the scrollable's
/// size along the wheel's axis.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WheelScrollAmount {
    Lines(f32),
    Page,
}

impl WheelScrollAmount {
    /// The lines a notch is where the system says nothing (Windows' default).
    pub const DEFAULT_LINES: f32 = 3.0;
}

impl Default for WheelScrollAmount {
    fn default() -> Self {
        WheelScrollAmount::Lines(WheelScrollAmount::DEFAULT_LINES)
    }
}

impl Default for ViewConfiguration {
    /// Android's at density 1.
    fn default() -> Self {
        ViewConfiguration {
            long_press_timeout: Duration::from_millis(400),
            double_tap_timeout: Duration::from_millis(300),
            double_tap_min_time: Duration::from_millis(40),
            touch_slop: 8.0,
            minimum_touch_target_size: Size::new(48.0, 48.0),
            maximum_fling_velocity: 8000.0,
            minimum_fling_velocity: 50.0,
            handwriting_slop: 2.0,
            double_click_area: None,
            cursor_blink_interval: Some(Duration::from_millis(500)),
            wheel_scroll_amount: WheelScrollAmount::default(),
        }
    }
}

impl ViewConfiguration {
    /// The defaults scaled to `density` (the lengths are dp in Android's defaults).
    pub fn for_density(density: Density) -> ViewConfiguration {
        let d = density.density;
        let base = ViewConfiguration::default();
        ViewConfiguration {
            touch_slop: base.touch_slop * d,
            minimum_touch_target_size: Size::new(48.0 * d, 48.0 * d),
            maximum_fling_velocity: base.maximum_fling_velocity * d,
            minimum_fling_velocity: base.minimum_fling_velocity * d,
            handwriting_slop: base.handwriting_slop * d,
            ..base
        }
    }
    pub fn long_press_timeout_millis(&self) -> i64 {
        self.long_press_timeout.as_millis() as i64
    }
    pub fn double_tap_timeout_millis(&self) -> i64 {
        self.double_tap_timeout.as_millis() as i64
    }
    pub fn double_tap_min_time_millis(&self) -> i64 {
        self.double_tap_min_time.as_millis() as i64
    }
    /// Compose's `touchSlop` property (the field's value): how far a pointer moves before it is a drag.
    pub fn touch_slop(&self) -> f32 {
        self.touch_slop
    }
    /// Compose's `maximumFlingVelocity` property (the field's value): the fastest fling, px/s.
    pub fn maximum_fling_velocity(&self) -> f32 {
        self.maximum_fling_velocity
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Handles the locals give

/// The window the UI is in (Compose's WindowInfo): whether it has the focus, its size, the keyboard modifiers
/// held. Read through states: what reads them is told when they change. And where the last pointer event was (Compose
/// for desktop's scene's `lastKnownPointerPosition`: not a state, read when wanted).
///
/// (stage 19) Following Android ([`LocalWindowBehavior`](crate::window::LocalWindowBehavior)), each popup and dialog
/// is a window of its own here, as each is one of Android's: the focused one is the topmost focusable popup or dialog
/// (else the main content) while the host's window has the focus — the content under a dialog isn't focused, a
/// non-focusable popup never is. On the desktops a popup or a dialog is a layer of the window it is in (Compose for
/// desktop's), so its content reads that window's focus.
#[derive(Clone)]
pub struct WindowInfo {
    pub(crate) is_window_focused: MutableState<bool>,
    pub(crate) container_size: MutableState<IntSize>,
    pub(crate) keyboard_modifiers: MutableState<u32>,
    pub(crate) last_known_pointer_position: Rc<Cell<Option<Offset>>>,
    /// (stage 19) Which of the host's windows this is: 0 the main one, else a popup's or a dialog's own number.
    pub(crate) window: u64,
    /// The host's windows that can take the focus, shared by its WindowInfos.
    pub(crate) windows: Rc<WindowStack>,
}

/// The windows of a host that can have the focus, bottom first (the main one is 0, always at the bottom), and the
/// top one as a state.
pub(crate) struct WindowStack {
    stack: std::cell::RefCell<Vec<(u64, bool)>>,
    top: MutableState<u64>,
    next: Cell<u64>,
}

impl Default for WindowStack {
    fn default() -> Self {
        WindowStack { stack: std::cell::RefCell::new(Vec::new()), top: mutable_state_of(0), next: Cell::new(1) }
    }
}

impl WindowStack {
    /// A new window's number.
    pub(crate) fn next_window(&self) -> u64 {
        let id = self.next.get();
        self.next.set(id + 1);
        id
    }

    /// Window `id` shown above the others (or its focusability changed in place).
    pub(crate) fn shown(&self, id: u64, focusable: bool) {
        {
            let mut stack = self.stack.borrow_mut();
            match stack.iter_mut().find(|(w, _)| *w == id) {
                Some(entry) => entry.1 = focusable,
                None => stack.push((id, focusable)),
            }
        }
        self.retop();
    }

    /// Window `id` gone.
    pub(crate) fn gone(&self, id: u64) {
        self.stack.borrow_mut().retain(|(w, _)| *w != id);
        self.retop();
    }

    fn retop(&self) {
        let top = self.stack.borrow().iter().rev().find(|(_, focusable)| *focusable).map_or(0, |(w, _)| *w);
        if self.top.peek() != top {
            self.top.set(top);
        }
    }
}

impl PartialEq for WindowInfo {
    fn eq(&self, other: &Self) -> bool {
        self.is_window_focused == other.is_window_focused
            && self.window == other.window
            && Rc::ptr_eq(&self.windows, &other.windows)
            && self.container_size == other.container_size
            && self.keyboard_modifiers == other.keyboard_modifiers
            && Rc::ptr_eq(&self.last_known_pointer_position, &other.last_known_pointer_position)
    }
}

impl Default for WindowInfo {
    fn default() -> Self {
        WindowInfo {
            is_window_focused: mutable_state_of(true),
            container_size: mutable_state_of(IntSize::Zero),
            keyboard_modifiers: mutable_state_of(0),
            last_known_pointer_position: Rc::new(Cell::new(None)),
            window: 0,
            windows: Rc::new(WindowStack::default()),
        }
    }
}

impl WindowInfo {
    /// Whether this window has the focus: the host's window has it and (stage 19, Android's behavior) no focusable
    /// popup or dialog is above this one.
    pub fn is_window_focused(&self) -> bool {
        self.is_window_focused.get() && self.windows.top.get() == self.window
    }
    /// The window's size in px.
    pub fn container_size(&self) -> IntSize {
        self.container_size.get()
    }
    /// The keyboard modifiers held (the input package's bit set).
    pub fn keyboard_modifiers(&self) -> u32 {
        self.keyboard_modifiers.get()
    }
    /// Where the last pointer event was, px in the window; none once the mouse left it, or before any (Compose for
    /// desktop's `ComposeScene.lastKnownPointerPosition`).
    pub fn last_known_pointer_position(&self) -> Option<Offset> {
        self.last_known_pointer_position.get()
    }
}

/// How the user is interacting (Compose's InputMode): touch, or keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InputMode {
    Touch,
    Keyboard,
}

/// The input mode and asking for another (Compose's InputModeManager).
#[derive(Clone, PartialEq)]
pub struct InputModeManager {
    pub(crate) mode: MutableState<InputMode>,
}

impl InputMode {
    /// The mode a window starts in, its platform's: `Keyboard` on the desktops and the web (Compose Desktop's
    /// `DefaultInputModeManager`, whose start is `InputMode.Keyboard`), `Touch` on Android and iOS (Compose
    /// Android's start in touch mode). A finger or a touching stylus puts a window in touch mode, a key (Tab, the
    /// arrows moving the focus) in keyboard mode, on every platform.
    pub const fn platform_start() -> InputMode {
        if cfg!(any(target_os = "android", target_os = "ios")) { InputMode::Touch } else { InputMode::Keyboard }
    }
}

impl Default for InputModeManager {
    /// One starting in the platform's mode ([`InputMode::platform_start`]).
    fn default() -> Self {
        InputModeManager::new(InputMode::platform_start())
    }
}

impl InputModeManager {
    /// One starting in `mode`.
    pub fn new(mode: InputMode) -> InputModeManager {
        InputModeManager { mode: mutable_state_of(mode) }
    }
    pub fn input_mode(&self) -> InputMode {
        self.mode.get()
    }
    /// Asks for `mode`; whether it is the mode now.
    pub fn request_input_mode(&self, mode: InputMode) -> bool {
        self.mode.set(mode);
        true
    }
}

/// What a handle of the platform's reaches: the host's callbacks, whichever they are now (the host can be given
/// others without its locals changing).
#[derive(Clone)]
pub struct PlatformHandle(pub(crate) Rc<std::cell::RefCell<Rc<dyn PlatformCallbacks>>>);

impl PlatformHandle {
    pub(crate) fn new(callbacks: Rc<dyn PlatformCallbacks>) -> PlatformHandle {
        PlatformHandle(Rc::new(std::cell::RefCell::new(callbacks)))
    }
    /// The callbacks now.
    pub fn get(&self) -> Rc<dyn PlatformCallbacks> {
        self.0.borrow().clone()
    }
    pub(crate) fn set(&self, callbacks: Rc<dyn PlatformCallbacks>) {
        *self.0.borrow_mut() = callbacks;
        crate::clipboard_watch::callbacks_changed(self);
    }
}

impl PartialEq for PlatformHandle {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Default for PlatformHandle {
    fn default() -> Self {
        PlatformHandle::new(Rc::new(NoPlatform))
    }
}

/// Haptic feedback (Compose's HapticFeedback).
#[derive(Clone, PartialEq, Default)]
pub struct HapticFeedback(pub(crate) PlatformHandle);

impl HapticFeedback {
    pub fn perform_haptic_feedback(&self, kind: HapticFeedbackType) {
        self.0.get().haptic_feedback(kind);
    }
}

/// The clipboard (Compose's Clipboard): what it holds as a [`ClipEntry`] (text, HTML, images, URIs, any type),
/// read and set through the platform. Compose's suspend; KompozR's platforms answer at once (another app's items
/// are read as they are asked for), so the `_now` forms do the same without a coroutine.
#[derive(Clone, PartialEq, Default)]
pub struct Clipboard(pub(crate) PlatformHandle);

impl Clipboard {
    /// What the clipboard holds (Compose's `getClipEntry`); none when it holds nothing.
    pub async fn get_clip_entry(&self) -> Option<ClipEntry> {
        self.get_clip_entry_now()
    }

    /// Puts `clip_entry` on the clipboard (Compose's `setClipEntry`); none clears it.
    pub async fn set_clip_entry(&self, clip_entry: Option<ClipEntry>) {
        self.set_clip_entry_now(clip_entry);
    }

    /// [`get_clip_entry`](Clipboard::get_clip_entry) without suspending.
    pub fn get_clip_entry_now(&self) -> Option<ClipEntry> {
        self.0.get().get_clip_entry()
    }

    /// [`set_clip_entry`](Clipboard::set_clip_entry) without suspending.
    pub fn set_clip_entry_now(&self, clip_entry: Option<ClipEntry>) {
        self.0.get().set_clip_entry(clip_entry);
    }

    /// (stage 19) Runs `listener` each time the clipboard's content changes (Android's
    /// `ClipboardManager.addPrimaryClipChangedListener`): another app copied, or this one; on the UI thread, until it
    /// is taken back. The listeners are the process's: the first starts the platform following the clipboard, the
    /// last taken back stops it. How much the platform tells: [`watch_support`](Clipboard::watch_support).
    /// [`ClipboardChangedEffect`](crate::clipboard_watch::ClipboardChangedEffect) does this for a composition.
    pub fn add_primary_clip_changed_listener(&self, listener: Rc<dyn Fn()>) {
        crate::clipboard_watch::add_listener(&self.0, listener);
    }

    /// Takes `listener` back (the same `Rc` as was added: Android's `removePrimaryClipChangedListener`).
    pub fn remove_primary_clip_changed_listener(&self, listener: &Rc<dyn Fn()>) {
        crate::clipboard_watch::remove_listener(listener);
    }

    /// How many changes of the clipboard the platform told since the app started (macOS's
    /// `NSPasteboard.changeCount`, as KompozR counts them: while there are listeners).
    pub fn change_count(&self) -> u64 {
        crate::clipboard_watch::change_count()
    }

    /// (stage 19) How the platform tells the clipboard's changes: always, only while the app has the focus, or not
    /// at all.
    pub fn watch_support(&self) -> crate::clipboard_watch::ClipboardWatchSupport {
        self.0.get().clipboard_watch_support()
    }
}

/// The clipboard as text (Compose's ClipboardManager, deprecated there for [`Clipboard`]): its text, and its entry
/// without suspending (Android's `getClip`/`setClip`).
#[derive(Clone, PartialEq, Default)]
pub struct ClipboardManager(pub(crate) PlatformHandle);

impl ClipboardManager {
    /// Puts `annotated_string` on the clipboard (its styles kept within the app).
    pub fn set_text(&self, annotated_string: AnnotatedString) {
        self.0.get().set_clip_entry(Some(ClipEntry::with_annotated_string(annotated_string)));
    }

    /// The clipboard's text: its first item's (with the styles the app gave it); none if it has none.
    pub fn get_text(&self) -> Option<AnnotatedString> {
        self.0.get().get_clip_entry()?.read_annotated_string()
    }

    /// Whether the clipboard holds text that isn't empty.
    pub fn has_text(&self) -> bool {
        self.get_text().is_some_and(|t| !t.text().is_empty())
    }

    /// What the clipboard holds (Compose's `getClip`).
    pub fn get_clip(&self) -> Option<ClipEntry> {
        self.0.get().get_clip_entry()
    }

    /// Puts `clip_entry` on the clipboard (Compose's `setClip`); none clears it.
    pub fn set_clip(&self, clip_entry: Option<ClipEntry>) {
        self.0.get().set_clip_entry(clip_entry);
    }
}

/// Whether a text toolbar is shown (Compose's TextToolbarStatus).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TextToolbarStatus {
    Shown,
    Hidden,
}

/// An action a text toolbar offers: none when it isn't offered.
pub type TextToolbarAction = Option<Rc<dyn Fn()>>;

/// The floating toolbar over selected text (Compose's TextToolbar): copy, paste, cut, select all and autofill for
/// a selection or a field. What shows one (a SelectionContainer, a text field) calls `show_menu` with the rect of
/// the selection (px in the window) and the actions that can be done now — none for the others — while it should
/// show, again when they change, and `hide` once it shouldn't. Provided through [`LocalTextToolbar`]: the host's
/// hands it to the platform, an app's own draws it its own way.
pub trait TextToolbar: kompoz_runtime::kt::KtClassOf {
    /// Shows the toolbar over `rect` with the actions given (Compose's `showMenu`).
    fn show_menu(
        &self,
        rect: Rect,
        on_copy_requested: TextToolbarAction,
        on_paste_requested: TextToolbarAction,
        on_cut_requested: TextToolbarAction,
        on_select_all_requested: TextToolbarAction,
        on_autofill_requested: TextToolbarAction,
    );
    /// Hides it.
    fn hide(&self);
    /// Whether it is shown.
    fn status(&self) -> TextToolbarStatus;
}

/// The actions of a text toolbar as the platform is given them ([`PlatformCallbacks::show_text_toolbar`]): each
/// one it offers, none for those it doesn't.
#[derive(Clone, Default)]
pub struct TextToolbarActions {
    pub on_copy_requested: TextToolbarAction,
    pub on_paste_requested: TextToolbarAction,
    pub on_cut_requested: TextToolbarAction,
    pub on_select_all_requested: TextToolbarAction,
    pub on_autofill_requested: TextToolbarAction,
}

impl std::fmt::Debug for TextToolbarActions {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("TextToolbarActions")
            .field("copy", &self.on_copy_requested.is_some())
            .field("paste", &self.on_paste_requested.is_some())
            .field("cut", &self.on_cut_requested.is_some())
            .field("select_all", &self.on_select_all_requested.is_some())
            .field("autofill", &self.on_autofill_requested.is_some())
            .finish()
    }
}

/// The host's text toolbar (Compose's AndroidTextToolbar): it hands the menu to the platform
/// ([`PlatformCallbacks::show_text_toolbar`] and `hide_text_toolbar`, which do nothing on a headless host) and
/// keeps whether it is shown.
pub struct PlatformTextToolbar {
    platform: PlatformHandle,
    status: Cell<TextToolbarStatus>,
}

impl PlatformTextToolbar {
    pub fn new(platform: PlatformHandle) -> PlatformTextToolbar {
        PlatformTextToolbar { platform, status: Cell::new(TextToolbarStatus::Hidden) }
    }
}

impl TextToolbar for PlatformTextToolbar {
    fn show_menu(
        &self,
        rect: Rect,
        on_copy_requested: TextToolbarAction,
        on_paste_requested: TextToolbarAction,
        on_cut_requested: TextToolbarAction,
        on_select_all_requested: TextToolbarAction,
        on_autofill_requested: TextToolbarAction,
    ) {
        self.status.set(TextToolbarStatus::Shown);
        let actions = TextToolbarActions {
            on_copy_requested,
            on_paste_requested,
            on_cut_requested,
            on_select_all_requested,
            on_autofill_requested,
        };
        self.platform.get().show_text_toolbar(rect, &actions);
    }

    fn hide(&self) {
        self.status.set(TextToolbarStatus::Hidden);
        self.platform.get().hide_text_toolbar();
    }

    fn status(&self) -> TextToolbarStatus {
        self.status.get()
    }
}

/// Opens links (Compose's UriHandler): the app's own (those a navigation controller handles, see [`DeepLinks`]) in
/// it, the others by the platform.
#[derive(Clone, PartialEq, Default)]
pub struct UriHandler(pub(crate) PlatformHandle, pub(crate) DeepLinks);

impl UriHandler {
    pub fn open_uri(&self, uri: &str) {
        if !self.1.offer(uri) {
            self.0.get().open_uri(uri);
        }
    }
}

struct DeepLinkState {
    /// The link the app was opened with or sent that no handler took, until something takes it.
    pending: std::cell::RefCell<Option<String>>,
    /// What handles links (the navigation controllers of the composition), by owner, in the order added.
    handlers: std::cell::RefCell<Vec<(usize, Rc<dyn Fn(&str) -> bool>)>>,
}

/// The links the app is opened with or sent while it runs (Android's activity intents: a URI such as
/// "kompoz://item/42", or a route's path), for navigation's deep links. A navigation controller handles them as
/// Compose's does an intent's: one waiting when its graph is set (Kotlin's `checkDeepLinkHandled`), and those sent
/// later as they come (an activity's `onNewIntent` → `handleDeepLink`) through the handler it adds; a link no
/// handler takes waits for one that will. Provided at the root by the host ([`LocalDeepLinks`]); cheap to clone,
/// equal when the same.
#[derive(Clone)]
pub struct DeepLinks(Rc<DeepLinkState>);

impl DeepLinks {
    pub fn new() -> DeepLinks {
        DeepLinks(Rc::new(DeepLinkState {
            pending: std::cell::RefCell::new(None),
            handlers: std::cell::RefCell::new(Vec::new()),
        }))
    }

    /// A link to go to: the first handler that takes it does; if none does, it waits.
    pub fn open(&self, link: &str) {
        if !self.offer(link) {
            *self.0.pending.borrow_mut() = Some(link.to_string());
        }
    }

    /// Offers `link` to the handlers in turn: whether one took it.
    pub fn offer(&self, link: &str) -> bool {
        let handlers: Vec<Rc<dyn Fn(&str) -> bool>> = self.0.handlers.borrow().iter().map(|(_, h)| h.clone()).collect();
        handlers.iter().any(|h| h(link))
    }

    /// The link waiting, taken, if `accepts` it (what a controller does as its graph is set).
    pub fn take(&self, accepts: impl FnOnce(&str) -> bool) -> Option<String> {
        let waiting = self.0.pending.borrow().clone();
        match waiting {
            Some(link) if accepts(&link) => {
                *self.0.pending.borrow_mut() = None;
                Some(link)
            }
            _ => None,
        }
    }

    /// The link waiting, if any.
    pub fn pending(&self) -> Option<String> {
        self.0.pending.borrow().clone()
    }

    /// `owner` (a navigation controller) handles links with `handle` (whether it took the link): opening one goes to
    /// it rather than to the platform; a later call of the same owner replaces it.
    pub fn add_handler(&self, owner: usize, handle: impl Fn(&str) -> bool + 'static) {
        self.remove_handler(owner);
        self.0.handlers.borrow_mut().push((owner, Rc::new(handle)));
    }

    pub fn remove_handler(&self, owner: usize) {
        self.0.handlers.borrow_mut().retain(|(o, _)| *o != owner);
    }
}

impl Default for DeepLinks {
    fn default() -> Self {
        DeepLinks::new()
    }
}

impl PartialEq for DeepLinks {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// The software keyboard (Compose's SoftwareKeyboardController, desktop's DelegatingSoftwareKeyboardController over
/// the text input service): shown again for the field taking typing, hidden on request. On the desktop the
/// platform's input method is the keyboard (text-input-v3 enabled, an XIM context focused).
#[derive(Clone, PartialEq, Default)]
pub struct SoftwareKeyboardController(pub(crate) crate::text_input::TextInputService);

impl SoftwareKeyboardController {
    /// One showing and hiding through `service`'s sessions.
    pub fn new(service: crate::text_input::TextInputService) -> SoftwareKeyboardController {
        SoftwareKeyboardController(service)
    }

    /// Shows the keyboard for the session open now, if one is (Compose's `show`).
    pub fn show(&self) {
        self.0.show_software_keyboard();
    }

    /// Hides the keyboard (Compose's `hide`).
    pub fn hide(&self) {
        self.0.hide_software_keyboard();
    }
}

/// The system's theme (Compose desktop's SystemTheme).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SystemTheme {
    #[default]
    Light,
    Dark,
    Unknown,
}

/// What each kind of system UI covers of the window, in px (the window insets of the layout
/// package are made from it).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Insets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Insets {
    pub const Zero: Insets = Insets { left: 0, top: 0, right: 0, bottom: 0 };
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Insets {
        Insets { left, top, right, bottom }
    }
}

/// A kind of system UI the platform reports insets for (Android's WindowInsetsCompat types; the waterfall is the
/// display cutout's curved edges).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum InsetsKind {
    StatusBars,
    NavigationBars,
    CaptionBar,
    Ime,
    DisplayCutout,
    SystemGestures,
    MandatorySystemGestures,
    TappableElement,
    Waterfall,
}

impl InsetsKind {
    /// Every kind.
    pub const All: [InsetsKind; 9] = [
        InsetsKind::StatusBars,
        InsetsKind::NavigationBars,
        InsetsKind::CaptionBar,
        InsetsKind::Ime,
        InsetsKind::DisplayCutout,
        InsetsKind::SystemGestures,
        InsetsKind::MandatorySystemGestures,
        InsetsKind::TappableElement,
        InsetsKind::Waterfall,
    ];

    fn index(self) -> usize {
        self as usize
    }
}

/// A kind of system UI moving (Android's WindowInsetsAnimationCompat): from where it was to where it goes, how far
/// along (its interpolated fraction), its alpha and how long it lasts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct InsetsAnimation {
    pub kind: InsetsKind,
    pub source: Insets,
    pub target: Insets,
    pub fraction: f32,
    pub alpha: f32,
    pub duration_millis: i64,
}

/// What the system UI covers (Android's WindowInsetsCompat types): what each kind covers now,
/// whether it is shown and what it would cover shown, the display cutouts, and what is moving.
#[derive(Clone, PartialEq, Debug)]
pub struct SystemInsets {
    pub status_bars: Insets,
    pub navigation_bars: Insets,
    pub ime: Insets,
    pub display_cutout: Insets,
    pub system_gestures: Insets,
    pub caption_bar: Insets,
    pub mandatory_system_gestures: Insets,
    pub tappable_element: Insets,
    pub waterfall: Insets,
    /// Whether each kind is shown (Android's `isVisible`): one hidden covers nothing now (its insets above are
    /// none), though it would cover what its `*_ignoring_visibility` says. Shown unless told otherwise; the
    /// waterfall is shown when it covers something.
    pub status_bars_visible: bool,
    pub navigation_bars_visible: bool,
    pub caption_bar_visible: bool,
    pub display_cutout_visible: bool,
    pub system_gestures_visible: bool,
    pub mandatory_system_gestures_visible: bool,
    pub tappable_element_visible: bool,
    /// What each kind would cover shown (Android's `getInsetsIgnoringVisibility`; the keyboard has none): none,
    /// what it covers now.
    pub status_bars_ignoring_visibility: Option<Insets>,
    pub navigation_bars_ignoring_visibility: Option<Insets>,
    pub caption_bar_ignoring_visibility: Option<Insets>,
    pub display_cutout_ignoring_visibility: Option<Insets>,
    pub system_gestures_ignoring_visibility: Option<Insets>,
    pub mandatory_system_gestures_ignoring_visibility: Option<Insets>,
    pub tappable_element_ignoring_visibility: Option<Insets>,
    /// The display cutouts' shape (Android's `DisplayCutout.getCutoutPath`, px in the window), if the platform
    /// knows it, and each cutout's bounds (`getBoundingRects`).
    pub cutout_path: Option<Path>,
    pub cutout_rects: Vec<IntRect>,
    /// The keyboard sliding in or out: `ime` follows it frame by frame from `ime_animation_source` to
    /// `ime_animation_target`.
    pub ime_animating: bool,
    /// Whether the keyboard is up or on its way up.
    pub ime_visible: bool,
    pub ime_animation_source: Insets,
    pub ime_animation_target: Insets,
    /// Other kinds moving (and the keyboard's animation in full, in place of `ime_animating`'s).
    pub animations: Vec<InsetsAnimation>,
}

impl Default for SystemInsets {
    /// Nothing covered; every kind shown but the keyboard.
    fn default() -> Self {
        SystemInsets {
            status_bars: Insets::Zero,
            navigation_bars: Insets::Zero,
            ime: Insets::Zero,
            display_cutout: Insets::Zero,
            system_gestures: Insets::Zero,
            caption_bar: Insets::Zero,
            mandatory_system_gestures: Insets::Zero,
            tappable_element: Insets::Zero,
            waterfall: Insets::Zero,
            status_bars_visible: true,
            navigation_bars_visible: true,
            caption_bar_visible: true,
            display_cutout_visible: true,
            system_gestures_visible: true,
            mandatory_system_gestures_visible: true,
            tappable_element_visible: true,
            status_bars_ignoring_visibility: None,
            navigation_bars_ignoring_visibility: None,
            caption_bar_ignoring_visibility: None,
            display_cutout_ignoring_visibility: None,
            system_gestures_ignoring_visibility: None,
            mandatory_system_gestures_ignoring_visibility: None,
            tappable_element_ignoring_visibility: None,
            cutout_path: None,
            cutout_rects: Vec::new(),
            ime_animating: false,
            ime_visible: false,
            ime_animation_source: Insets::Zero,
            ime_animation_target: Insets::Zero,
            animations: Vec::new(),
        }
    }
}

impl SystemInsets {
    /// What `kind` covers now.
    pub fn insets(&self, kind: InsetsKind) -> Insets {
        match kind {
            InsetsKind::StatusBars => self.status_bars,
            InsetsKind::NavigationBars => self.navigation_bars,
            InsetsKind::CaptionBar => self.caption_bar,
            InsetsKind::Ime => self.ime,
            InsetsKind::DisplayCutout => self.display_cutout,
            InsetsKind::SystemGestures => self.system_gestures,
            InsetsKind::MandatorySystemGestures => self.mandatory_system_gestures,
            InsetsKind::TappableElement => self.tappable_element,
            InsetsKind::Waterfall => self.waterfall,
        }
    }

    /// Whether `kind` is shown.
    pub fn is_visible(&self, kind: InsetsKind) -> bool {
        match kind {
            InsetsKind::StatusBars => self.status_bars_visible,
            InsetsKind::NavigationBars => self.navigation_bars_visible,
            InsetsKind::CaptionBar => self.caption_bar_visible,
            InsetsKind::Ime => self.ime_visible,
            InsetsKind::DisplayCutout => self.display_cutout_visible,
            InsetsKind::SystemGestures => self.system_gestures_visible,
            InsetsKind::MandatorySystemGestures => self.mandatory_system_gestures_visible,
            InsetsKind::TappableElement => self.tappable_element_visible,
            InsetsKind::Waterfall => self.waterfall != Insets::Zero,
        }
    }

    /// What `kind` would cover shown (the keyboard: none; the waterfall: what it covers).
    pub fn ignoring_visibility(&self, kind: InsetsKind) -> Option<Insets> {
        let given = match kind {
            InsetsKind::StatusBars => self.status_bars_ignoring_visibility,
            InsetsKind::NavigationBars => self.navigation_bars_ignoring_visibility,
            InsetsKind::CaptionBar => self.caption_bar_ignoring_visibility,
            InsetsKind::Ime => return None,
            InsetsKind::DisplayCutout => self.display_cutout_ignoring_visibility,
            InsetsKind::SystemGestures => self.system_gestures_ignoring_visibility,
            InsetsKind::MandatorySystemGestures => self.mandatory_system_gestures_ignoring_visibility,
            InsetsKind::TappableElement => self.tappable_element_ignoring_visibility,
            InsetsKind::Waterfall => None,
        };
        Some(given.unwrap_or_else(|| self.insets(kind)))
    }

    /// How `kind` is moving, if it is: its entry in `animations`, else (the keyboard) `ime_animating`'s.
    pub fn animation(&self, kind: InsetsKind) -> Option<InsetsAnimation> {
        if let Some(a) = self.animations.iter().find(|a| a.kind == kind) {
            return Some(*a);
        }
        (kind == InsetsKind::Ime && self.ime_animating).then_some(InsetsAnimation {
            kind,
            source: self.ime_animation_source,
            target: self.ime_animation_target,
            fraction: 0.0,
            alpha: 1.0,
            duration_millis: 0,
        })
    }
}

/// One kind's states.
struct KindStates {
    insets: MutableState<Insets>,
    visible: MutableState<bool>,
    ignoring_visibility: MutableState<Option<Insets>>,
    animation: MutableState<Option<InsetsAnimation>>,
}

struct HolderStates {
    kinds: Vec<KindStates>,
    cutout_path: MutableState<Option<Path>>,
    cutout_rects: MutableState<Vec<IntRect>>,
}

/// What the system UI covers as the host keeps it, each kind in states of its own (Compose's WindowInsetsHolder and
/// InsetsListener's values): what reads a kind (a layout measuring by it, a composable) is told when the platform
/// reports another value for it, and only then: the keyboard sliding in measures again what reads the keyboard,
/// nothing else, and composes nothing. Cheap to clone; equal when the same.
#[derive(Clone)]
pub struct SystemInsetsHolder(Rc<HolderStates>);

impl SystemInsetsHolder {
    /// One holding `insets`.
    pub fn new(insets: &SystemInsets) -> SystemInsetsHolder {
        let kinds = InsetsKind::All
            .iter()
            .map(|&k| KindStates {
                insets: mutable_state_of(insets.insets(k)),
                visible: mutable_state_of(insets.is_visible(k)),
                ignoring_visibility: mutable_state_of(insets.ignoring_visibility(k)),
                animation: mutable_state_of(insets.animation(k)),
            })
            .collect();
        SystemInsetsHolder(Rc::new(HolderStates {
            kinds,
            cutout_path: mutable_state_of(insets.cutout_path.clone()),
            cutout_rects: mutable_state_of(insets.cutout_rects.clone()),
        }))
    }

    fn kind(&self, kind: InsetsKind) -> &KindStates {
        &self.0.kinds[kind.index()]
    }

    /// What `kind` covers now (read: the reader is told when it changes).
    pub fn insets(&self, kind: InsetsKind) -> Insets {
        self.kind(kind).insets.get()
    }

    /// The same, read by no one.
    pub fn peek_insets(&self, kind: InsetsKind) -> Insets {
        self.kind(kind).insets.peek()
    }

    /// Whether `kind` is shown (read).
    pub fn is_visible(&self, kind: InsetsKind) -> bool {
        self.kind(kind).visible.get()
    }

    /// What `kind` would cover shown (read); the keyboard: none.
    pub fn ignoring_visibility(&self, kind: InsetsKind) -> Option<Insets> {
        self.kind(kind).ignoring_visibility.get()
    }

    /// The same, read by no one.
    pub fn peek_ignoring_visibility(&self, kind: InsetsKind) -> Option<Insets> {
        self.kind(kind).ignoring_visibility.peek()
    }

    /// How `kind` is moving, if it is (read).
    pub fn animation(&self, kind: InsetsKind) -> Option<InsetsAnimation> {
        self.kind(kind).animation.get()
    }

    /// The display cutouts' shape, if known (read).
    pub fn cutout_path(&self) -> Option<Path> {
        self.0.cutout_path.get()
    }

    /// Each display cutout's bounds, px in the window (read).
    pub fn cutout_rects(&self) -> Vec<IntRect> {
        self.0.cutout_rects.get()
    }

    /// All of it as one value (every state read).
    pub fn get(&self) -> SystemInsets {
        let k = |kind| self.insets(kind);
        let v = |kind| self.is_visible(kind);
        let i = |kind| self.ignoring_visibility(kind);
        let ime = self.animation(InsetsKind::Ime);
        SystemInsets {
            status_bars: k(InsetsKind::StatusBars),
            navigation_bars: k(InsetsKind::NavigationBars),
            ime: k(InsetsKind::Ime),
            display_cutout: k(InsetsKind::DisplayCutout),
            system_gestures: k(InsetsKind::SystemGestures),
            caption_bar: k(InsetsKind::CaptionBar),
            mandatory_system_gestures: k(InsetsKind::MandatorySystemGestures),
            tappable_element: k(InsetsKind::TappableElement),
            waterfall: k(InsetsKind::Waterfall),
            status_bars_visible: v(InsetsKind::StatusBars),
            navigation_bars_visible: v(InsetsKind::NavigationBars),
            caption_bar_visible: v(InsetsKind::CaptionBar),
            display_cutout_visible: v(InsetsKind::DisplayCutout),
            system_gestures_visible: v(InsetsKind::SystemGestures),
            mandatory_system_gestures_visible: v(InsetsKind::MandatorySystemGestures),
            tappable_element_visible: v(InsetsKind::TappableElement),
            status_bars_ignoring_visibility: i(InsetsKind::StatusBars),
            navigation_bars_ignoring_visibility: i(InsetsKind::NavigationBars),
            caption_bar_ignoring_visibility: i(InsetsKind::CaptionBar),
            display_cutout_ignoring_visibility: i(InsetsKind::DisplayCutout),
            system_gestures_ignoring_visibility: i(InsetsKind::SystemGestures),
            mandatory_system_gestures_ignoring_visibility: i(InsetsKind::MandatorySystemGestures),
            tappable_element_ignoring_visibility: i(InsetsKind::TappableElement),
            cutout_path: self.cutout_path(),
            cutout_rects: self.cutout_rects(),
            ime_animating: ime.is_some(),
            ime_visible: v(InsetsKind::Ime),
            ime_animation_source: ime.map_or(Insets::Zero, |a| a.source),
            ime_animation_target: ime.map_or(Insets::Zero, |a| a.target),
            animations: InsetsKind::All.iter().filter_map(|&kind| self.animation(kind)).collect(),
        }
    }

    /// Holds `insets` from now on: the states whose values changed are set (their readers told), the others left
    /// (a state set to the value it has tells no one).
    pub fn set(&self, insets: &SystemInsets) {
        for &kind in &InsetsKind::All {
            let k = self.kind(kind);
            k.insets.set(insets.insets(kind));
            k.visible.set(insets.is_visible(kind));
            k.ignoring_visibility.set(insets.ignoring_visibility(kind));
            k.animation.set(insets.animation(kind));
        }
        self.0.cutout_path.set(insets.cutout_path.clone());
        self.0.cutout_rects.set(insets.cutout_rects.clone());
    }
}

impl Default for SystemInsetsHolder {
    /// Holding nothing covered (what nothing provides: a host updates its own).
    fn default() -> Self {
        SystemInsetsHolder::new(&SystemInsets::default())
    }
}

impl PartialEq for SystemInsetsHolder {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for SystemInsetsHolder {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "SystemInsetsHolder({:?})", kompoz_runtime::without_read_observation(|| self.get()))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Moving the keyboard by hand

struct ImeControlState {
    platform: PlatformHandle,
    insets: SystemInsetsHolder,
    /// The host's owner: the focus of the window taking the keys says which field the keyboard is for.
    owner: Option<std::rc::Weak<crate::node::Owner>>,
    controlling: Cell<bool>,
    /// Where the keyboard's top is (its height, px) as it is moved.
    height: Cell<f32>,
}

/// Moving the software keyboard by hand (what `ime_nested_scroll` drives; Android 11+'s
/// WindowInsetsAnimationController): the host keeps whether it is being moved and where it is, so content composed
/// again mid-drag loses nothing. Cheap to clone; equal when the same.
#[derive(Clone)]
pub struct ImeController(Rc<ImeControlState>);

impl ImeController {
    pub(crate) fn new(
        platform: PlatformHandle,
        insets: SystemInsetsHolder,
        owner: Option<std::rc::Weak<crate::node::Owner>>,
    ) -> ImeController {
        ImeController(Rc::new(ImeControlState {
            platform,
            insets,
            owner,
            controlling: Cell::new(false),
            height: Cell::new(0.0),
        }))
    }

    /// Whether the keyboard is being moved by hand.
    pub fn is_controlling(&self) -> bool {
        self.0.controlling.get()
    }

    /// Whether a field that can be edited has the focus (what the keyboard is for).
    fn editable_focused(&self) -> bool {
        let Some(focus) = self.0.owner.as_ref().and_then(|o| o.upgrade()).and_then(|o| o.active_focus()) else {
            return false;
        };
        let Some(node) = focus.focused_layout_node() else { return false };
        node.semantics_configuration()
            .and_then(|c| c.get(crate::semantics::SemanticsProperties::IsEditable))
            .unwrap_or(false)
    }

    /// Moves the keyboard by `px` up (down if negative) under the finger, as far as it goes (no lower than hidden,
    /// no higher than its height when it is sliding up to it); what it moved. It starts
    /// being moved only with a field that can be edited focused and a platform that can move it; otherwise
    /// nothing moves.
    pub fn control_by(&self, px: f32) -> f32 {
        let s = &self.0;
        let platform = s.platform.get();
        if !s.controlling.get() {
            if !platform.can_control_ime() || !self.editable_focused() {
                return 0.0;
            }
            s.controlling.set(true);
            s.height.set(s.insets.peek_insets(InsetsKind::Ime).bottom as f32);
        }
        let mut next = (s.height.get() + px).max(0.0);
        // (shown: its height)
        if let Some(a) = kompoz_runtime::without_read_observation(|| s.insets.animation(InsetsKind::Ime))
            && a.target.bottom > 0
        {
            next = next.min(a.target.bottom as f32);
        }
        let used = next - s.height.get();
        s.height.set(next);
        if used != 0.0 {
            platform.ime_control_by(used);
        }
        used
    }

    /// Lets go of the keyboard with `velocity` (px/s, up positive): the platform finishes it shown or hidden.
    pub fn control_end(&self, velocity: f32) {
        if !self.0.controlling.replace(false) {
            return;
        }
        self.0.platform.get().ime_control_end(velocity);
    }
}

impl Default for ImeController {
    /// One that moves nothing (what nothing provides: headless).
    fn default() -> Self {
        ImeController::new(PlatformHandle::default(), SystemInsetsHolder::default(), None)
    }
}

impl PartialEq for ImeController {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Accessibility

/// What the platform's accessibility settings say (Compose's `androidx.compose.ui.platform.AccessibilityManager`):
/// how long what times out by itself (a snackbar, a tooltip) stays for a user who needs longer.
pub trait AccessibilityManager: kompoz_runtime::kt::KtClassOf {
    /// How long something shown for `original_timeout_millis` should stay given what it holds: icons, text,
    /// controls (Compose's `calculateRecommendedTimeoutMillis`; `Long.MAX_VALUE` stays until dismissed).
    ///
    /// Kotlin: `calculateRecommendedTimeoutMillis(originalTimeoutMillis: Long, containsIcons: Boolean = false, containsText: Boolean = false, containsControls: Boolean = false)`
    fn calculate_recommended_timeout_millis(
        &self,
        original_timeout_millis: i64,
        contains_icons: bool,
        contains_text: bool,
        contains_controls: bool,
    ) -> i64;
}

/// Which of the platform's accessibility services are on, as Android's AccessibilityManager tells its listeners
/// (what material3's internal `rememberAccessibilityServiceState` listens to): accessibility at all, touch
/// exploration (a screen reader), switch access, voice access (Android 13+: by the enabled services' settings
/// activities). Only Android's platform tells them; on the desktop and the web none is on (Compose for desktop's
/// actual listens to nothing).
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub struct AccessibilityServices {
    pub enabled: bool,
    pub touch_exploration: bool,
    pub switch_access: bool,
    pub voice_access: bool,
}

/// The services as the platform last told them, one state for all hosts (Android's AccessibilityManager is the
/// process's).
fn accessibility_services_state() -> MutableState<AccessibilityServices> {
    static STATE: std::sync::OnceLock<MutableState<AccessibilityServices>> = std::sync::OnceLock::new();
    STATE.get_or_init(|| mutable_state_of(AccessibilityServices::default())).clone()
}

/// Which accessibility services are on (read in a composition or a snapshot reader: it hears when they change).
pub fn accessibility_services() -> AccessibilityServices {
    accessibility_services_state().get()
}

/// The platform tells which accessibility services are on (Android's listeners; a test of Android's behaviour).
pub fn set_accessibility_services(services: AccessibilityServices) {
    let state = accessibility_services_state();
    if kompoz_runtime::without_read_observation(|| state.get()) != services {
        state.set(services);
    }
}

/// The desktop's accessibility manager (Compose for desktop's `DefaultAccessibilityManager`): what times out does
/// so when it was going to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DefaultAccessibilityManager;

impl AccessibilityManager for DefaultAccessibilityManager {
    fn calculate_recommended_timeout_millis(&self, original_timeout_millis: i64, _: bool, _: bool, _: bool) -> i64 {
        original_timeout_millis
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The locals

/// Pixels per dp and the font scale (Compose's LocalDensity).
pub static LocalDensity: KompozitionLocal<Density> = KompozitionLocal::new_static(Density::default);
/// Which way layouts go (Compose's LocalLayoutDirection).
pub static LocalLayoutDirection: KompozitionLocal<LayoutDirection> =
    KompozitionLocal::new_static(|| LayoutDirection::Ltr);
/// The gesture thresholds (Compose's LocalViewConfiguration).
pub static LocalViewConfiguration: KompozitionLocal<ViewConfiguration> =
    KompozitionLocal::new_static(ViewConfiguration::default);
/// The window (Compose's LocalWindowInfo).
pub static LocalWindowInfo: KompozitionLocal<WindowInfo> = KompozitionLocal::new_static(WindowInfo::default);
/// The input mode (Compose's LocalInputModeManager).
pub static LocalInputModeManager: KompozitionLocal<InputModeManager> =
    KompozitionLocal::new_static(InputModeManager::default);
/// Haptic feedback (Compose's LocalHapticFeedback).
pub static LocalHapticFeedback: KompozitionLocal<HapticFeedback> =
    KompozitionLocal::new_static(HapticFeedback::default);
/// The clipboard (Compose's LocalClipboard).
pub static LocalClipboard: KompozitionLocal<Clipboard> = KompozitionLocal::new_static(Clipboard::default);
/// The clipboard as text (Compose's LocalClipboardManager, deprecated there for [`LocalClipboard`]).
pub static LocalClipboardManager: KompozitionLocal<ClipboardManager> =
    KompozitionLocal::new_static(ClipboardManager::default);
/// Whether a text field's cursor blinks (Compose's LocalCursorBlinkEnabled): on unless provided off (a screenshot
/// test's steady cursor).
pub static LocalCursorBlinkEnabled: KompozitionLocal<bool> = KompozitionLocal::new_static(|| true);
/// The floating toolbar over selected text (Compose's LocalTextToolbar): the host's, which hands it to the
/// platform; an app provides its own to draw it itself. Readers are told when it is another one.
/// Text toolbars are the same when they are the same toolbar (an app's own given to `LocalTextToolbar`).
impl PartialEq for dyn TextToolbar {
    fn eq(&self, other: &dyn TextToolbar) -> bool {
        std::ptr::addr_eq(self as *const dyn TextToolbar, other as *const dyn TextToolbar)
    }
}

/// No system insets: what a part of the window away from its edges is given,
/// `LocalSystemInsets provides noSystemInsets()`.
pub fn no_system_insets() -> SystemInsetsHolder {
    SystemInsetsHolder::default()
}

pub static LocalTextToolbar: KompozitionLocal<Rc<dyn TextToolbar>> =
    KompozitionLocal::with_policy(SnapshotMutationPolicy::new(same_text_toolbar), || {
        Rc::new(PlatformTextToolbar::new(PlatformHandle::default()))
    });

fn same_text_toolbar(a: &Rc<dyn TextToolbar>, b: &Rc<dyn TextToolbar>) -> bool {
    Rc::ptr_eq(a, b)
}

/// Opening links (Compose's LocalUriHandler).
pub static LocalUriHandler: KompozitionLocal<UriHandler> = KompozitionLocal::new_static(UriHandler::default);
/// The software keyboard (Compose's LocalSoftwareKeyboardController).
pub static LocalSoftwareKeyboardController: KompozitionLocal<SoftwareKeyboardController> =
    KompozitionLocal::new_static(SoftwareKeyboardController::default);
/// The focus manager (Compose's LocalFocusManager).
pub static LocalFocusManager: KompozitionLocal<crate::focus::FocusManager> =
    KompozitionLocal::new_static(crate::focus::FocusManager::default);
/// The system's theme (Compose desktop's LocalSystemTheme; what `is_system_in_dark_theme` reads). Dynamic, unlike
/// Compose desktop's: the theme changing composes again only what reads it.
pub static LocalSystemTheme: KompozitionLocal<SystemTheme> = KompozitionLocal::new(SystemTheme::default);
/// What the system UI covers, as the host keeps it (what the window insets read; Compose's WindowInsetsHolder).
pub static LocalSystemInsets: KompozitionLocal<SystemInsetsHolder> =
    KompozitionLocal::new_static(SystemInsetsHolder::default);
/// Moving the keyboard by hand (what `ime_nested_scroll` drives).
pub static LocalImeController: KompozitionLocal<ImeController> = KompozitionLocal::new_static(ImeController::default);
/// The links the app is opened with (the host's; what navigation's deep links take).
pub static LocalDeepLinks: KompozitionLocal<DeepLinks> = KompozitionLocal::new_static(DeepLinks::new);
/// An HDR format a display shows (Android's `Display.HdrCapabilities` HDR types).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HdrType {
    /// HDR10: PQ (SMPTE ST 2084) in BT.2020, static metadata.
    Hdr10,
    /// HLG (ARIB STD-B67).
    Hlg,
    /// HDR10+: HDR10 with dynamic metadata.
    Hdr10Plus,
    /// Dolby Vision.
    DolbyVision,
}

/// What HDR the display a window is on shows (Android's `Display.HdrCapabilities`, Apple's EDR headroom, Windows'
/// advanced color): the HDR formats it takes (none: SDR), the luminances content is best mastered to (cd/m²: its
/// peak, its peak average, its black), and the luminance SDR white (the UI's white) is shown at. An HDR video is
/// shown as HDR on such a display (the window then in an HDR color space while it shows one); on an SDR one it is
/// tone mapped.
#[derive(Clone, PartialEq, Debug)]
pub struct HdrCapabilities {
    pub supported_hdr_types: Vec<HdrType>,
    pub desired_max_luminance: f32,
    pub desired_max_average_luminance: f32,
    pub desired_min_luminance: f32,
    /// The luminance SDR white is shown at (Windows' SDR content brightness, Apple's reference white; BT.2408's
    /// 203 cd/m² where the system doesn't say).
    pub sdr_white_luminance: f32,
    /// How many times SDR white the display shows now (Android 14's `Display.getHdrSdrRatio`, Apple's current EDR
    /// headroom): it follows the display's brightness, and whether HDR is on the screen. 0 where the system doesn't say.
    pub hdr_sdr_ratio: f32,
}

impl Default for HdrCapabilities {
    /// An SDR display's.
    fn default() -> HdrCapabilities {
        HdrCapabilities {
            supported_hdr_types: Vec::new(),
            desired_max_luminance: 203.0,
            desired_max_average_luminance: 203.0,
            desired_min_luminance: 0.0,
            sdr_white_luminance: 203.0,
            hdr_sdr_ratio: 0.0,
        }
    }
}

impl HdrCapabilities {
    /// An HDR display's: HDR10 and HLG up to `max_luminance`, SDR white at `sdr_white_luminance`.
    pub fn hdr(max_luminance: f32, sdr_white_luminance: f32) -> HdrCapabilities {
        HdrCapabilities {
            supported_hdr_types: vec![HdrType::Hdr10, HdrType::Hlg],
            desired_max_luminance: max_luminance,
            desired_max_average_luminance: max_luminance,
            desired_min_luminance: 0.0,
            sdr_white_luminance,
            hdr_sdr_ratio: 0.0,
        }
    }

    /// Whether the display shows HDR (any HDR format).
    pub fn is_hdr(&self) -> bool {
        !self.supported_hdr_types.is_empty()
    }

    /// How much brighter than SDR white it shows now: `hdr_sdr_ratio` where the system says it, no more than
    /// [`headroom`](HdrCapabilities::headroom); else that.
    pub fn current_headroom(&self) -> f32 {
        let most = self.headroom();
        if self.hdr_sdr_ratio > 0.0 { self.hdr_sdr_ratio.clamp(1.0, most) } else { most }
    }

    /// How much brighter than SDR white it shows at most (Apple's potential EDR headroom): 1 on SDR.
    pub fn headroom(&self) -> f32 {
        if self.is_hdr() { (self.desired_max_luminance / self.sdr_white_luminance.max(1.0)).max(1.0) } else { 1.0 }
    }
}

/// The HDR the window's display shows (stage 17 V7; what Android's `Display.getHdrCapabilities()` tells): SDR's
/// (no HDR types) where the platform doesn't say.
pub static LocalHdrCapabilities: KompozitionLocal<HdrCapabilities> = KompozitionLocal::new(HdrCapabilities::default);

/// The system's palettes as Android 12+ gives them ("Material You"; on a Linux
/// desktop made from its accent color): what a dynamic color scheme reads; none where the system has none.
pub static LocalDynamicTonalPalette: KompozitionLocal<Option<DynamicTonalPalette>> = KompozitionLocal::new(|| None);
/// Palettes made from the wallpaper's own colors where they are read: what a wallpaper color scheme reads (Material
/// 3's, its baseline without them); none where they aren't. (stage 20 U2) The core's hook: the KompozR library
/// kompoz-wallpaper-color-scheme reads the wallpaper and sets them ([`set_wallpaper_tonal_palette`]); without it, none.
pub static LocalWallpaperTonalPalette: KompozitionLocal<Option<DynamicTonalPalette>> = KompozitionLocal::new(|| None);

kompoz_runtime::tls::thread_local! {
    /// The wallpaper's palettes as kompoz-wallpaper-color-scheme last set them on this (UI) thread: what every host's
    /// root provides as [`LocalWallpaperTonalPalette`].
    static WALLPAPER_PALETTE: MutableState<Option<DynamicTonalPalette>> = mutable_state_of(None);
    /// What hears the system's theme change (a library's: kompoz-wallpaper-color-scheme' dark picture).
    static THEME_HOOKS: std::cell::RefCell<Vec<fn(SystemTheme)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// (stage 20 U2) The wallpaper's palettes every host of this (UI) thread provides as [`LocalWallpaperTonalPalette`]
/// from now on (none: none): the core's hook the KompozR library kompoz-wallpaper-color-scheme sets as the wallpaper is
/// read and changes. What reads them is composed again.
pub fn set_wallpaper_tonal_palette(palette: Option<DynamicTonalPalette>) {
    WALLPAPER_PALETTE.with(|p| {
        if p.peek() != palette {
            p.set(palette);
        }
    });
}

/// The wallpaper's palettes as last set on this thread ([`set_wallpaper_tonal_palette`]); read in a composition, it
/// is composed again as they change.
pub fn wallpaper_tonal_palette() -> Option<DynamicTonalPalette> {
    WALLPAPER_PALETTE.with(MutableState::get)
}

/// (stage 20 U2) `hook` hears the system's theme as a platform tells it a different one (on the UI thread; the same
/// hook again: kept once): a KompozR library's (kompoz-wallpaper-color-scheme reads a wallpaper's picture for the dark
/// theme).
pub fn on_system_theme_changed(hook: fn(SystemTheme)) {
    THEME_HOOKS.with(|h| {
        let mut hooks = h.borrow_mut();
        if !hooks.iter().any(|known| std::ptr::fn_addr_eq(*known, hook)) {
            hooks.push(hook);
        }
    });
}
/// The platform's accessibility settings (Compose's LocalAccessibilityManager): the host's
/// ([`DefaultAccessibilityManager`], as Compose for desktop's owner gives); none outside a host.
pub static LocalAccessibilityManager: KompozitionLocal<Option<Rc<dyn AccessibilityManager>>> =
    KompozitionLocal::with_policy(SnapshotMutationPolicy::new(same_accessibility_manager), || None);

fn same_accessibility_manager(
    a: &Option<Rc<dyn AccessibilityManager>>,
    b: &Option<Rc<dyn AccessibilityManager>>,
) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// Whether the composition is being inspected (Compose's LocalInspectionMode: a preview, a layout inspector): what
/// can't run there (a wallpaper read, an animation's clock) does less. False unless provided.
pub static LocalInspectionMode: KompozitionLocal<bool> = KompozitionLocal::new_static(|| false);
/// The platform's callbacks, for what calls them directly (images, assets, autofill).
pub static LocalPlatform: KompozitionLocal<PlatformHandle> = KompozitionLocal::new_static(PlatformHandle::default);
/// What text resolves its font families with, and shapes and measures through (Compose's
/// LocalFontFamilyResolver): the host's (see [`crate::KompozHost::set_font_family_resolver`]); readers are told
/// when it is another one. Without a host: one over kompoz-text's FakeBackend.
pub static LocalFontFamilyResolver: KompozitionLocal<Rc<dyn FontFamilyResolver>> =
    KompozitionLocal::with_policy(SnapshotMutationPolicy::new(same_resolver), fake_resolver);

fn same_resolver(a: &Rc<dyn FontFamilyResolver>, b: &Rc<dyn FontFamilyResolver>) -> bool {
    Rc::ptr_eq(a, b)
}

/// A resolver over kompoz-text's FakeBackend: what the test rule installs (text measured by fixed numbers: half an
/// em a code point).
pub fn fake_resolver() -> Rc<dyn FontFamilyResolver> {
    Rc::new(FakeFontFamilyResolver::new())
}

/// The thread's resolver over the system's fonts (kompoz-text's `FontFamilyResolverImpl::system()`, the fonts
/// scanned when text first needs them): what a host starts with (Compose's `createFontFamilyResolver(context)`).
pub fn system_resolver() -> Rc<dyn FontFamilyResolver> {
    FontFamilyResolverImpl::system()
}

static SYSTEM_THEME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static SYSTEM_DENSITY: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The system's theme as the platform last told a host (skiko's `currentSystemTheme`: what code outside a
/// composition reads, CMP's `getSystemResourceEnvironment`), the app's night mode applied (as the hosts'
/// `is_system_in_dark_theme`); light until told.
pub fn current_system_theme() -> SystemTheme {
    match SYSTEM_THEME.load(std::sync::atomic::Ordering::Relaxed) {
        1 => SystemTheme::Dark,
        2 => SystemTheme::Unknown,
        _ => SystemTheme::Light,
    }
}

/// The screen's density (px a dp) as the platform last told a host; none until told (a headless process).
pub fn current_system_density() -> Option<f32> {
    let bits = SYSTEM_DENSITY.load(std::sync::atomic::Ordering::Relaxed);
    (bits != 0).then(|| f32::from_bits(bits))
}

pub(crate) fn set_current_system_theme(theme: SystemTheme) {
    let v = match theme {
        SystemTheme::Light => 0,
        SystemTheme::Dark => 1,
        SystemTheme::Unknown => 2,
    };
    if SYSTEM_THEME.swap(v, std::sync::atomic::Ordering::Relaxed) != v {
        let hooks = THEME_HOOKS.with(|h| h.borrow().clone());
        for hook in hooks {
            hook(theme);
        }
    }
}

pub(crate) fn set_current_system_density(density: f32) {
    SYSTEM_DENSITY.store(density.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// Whether the system is in its dark theme (Compose's `isSystemInDarkTheme`): reading it recomposes the reader when
/// the platform says otherwise. (stage 20) The app's night mode
/// ([`set_default_night_mode`](crate::night_mode::set_default_night_mode)) decides where it is set: it answers the
/// app's choice then, as Compose's does on Android under AppCompat's night mode.
pub fn is_system_in_dark_theme() -> bool {
    LocalSystemTheme.current() == SystemTheme::Dark
}

/// (stage 20) The desktops whose dark or light theme is a setting of the desktop's own, for every app alike, as
/// `XDG_CURRENT_DESKTOP` names them: Yurt (its Kilim keeps the setting and writes it where the system's color scheme
/// is, which the settings portal gives every app).
pub const DARK_THEME_SETTING_DESKTOPS: &[&str] = &["Yurt"];

static DARK_THEME_SETTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// (stage 20) Whether the desktops `desktops` names (`XDG_CURRENT_DESKTOP`'s value, a list split by `:`, each name's
/// case aside; none: no desktop) keep the dark or light theme as a setting of their own
/// ([`DARK_THEME_SETTING_DESKTOPS`]).
pub fn desktop_keeps_dark_theme(desktops: Option<&str>) -> bool {
    desktops.is_some_and(|d| {
        d.split(':').any(|name| DARK_THEME_SETTING_DESKTOPS.iter().any(|ours| name.trim().eq_ignore_ascii_case(ours)))
    })
}

/// (stage 20) Whether the dark or light theme is a system setting on this desktop, the same for every app (KompozR's
/// own): true on Yurt, whose Kilim keeps it; an app hides its own theme setting (light, dark, the system's) then and
/// follows the system's ([`is_system_in_dark_theme`]). False on the other Linux desktops, Windows, macOS, Android,
/// the web and the headless platform (the app's own setting kept), and before a platform started. Known as Linux's
/// desktop platform (Wayland, X11) starts, from its `XDG_CURRENT_DESKTOP` ([`desktop_keeps_dark_theme`]); never
/// changes while it runs. The wallpaper-color-scheme library's `is_wallpaper_color_system_setting` is the
/// wallpaper's color's.
pub fn is_dark_theme_system_setting() -> bool {
    DARK_THEME_SETTING.load(std::sync::atomic::Ordering::Relaxed)
}

/// (stage 20) What [`is_dark_theme_system_setting`] answers: Linux's desktop platforms' as they start (from their
/// `XDG_CURRENT_DESKTOP`, [`desktop_keeps_dark_theme`]), false again as they stop.
#[doc(hidden)]
pub fn set_dark_theme_system_setting(desktop_keeps_it: bool) {
    DARK_THEME_SETTING.store(desktop_keeps_it, std::sync::atomic::Ordering::Relaxed);
}

// ---------------------------------------------------------------------------------------------------------------
// The window's modifiers

impl Modifier {
    /// Keeps the screen on while the layout is in the tree (Compose's `Modifier.keepScreenOn`).
    pub fn keep_screen_on(self) -> Modifier {
        self.then_element(KeepScreenOnElement)
    }

    /// Keeps the window out of screenshots, screen recordings and shares, and its picture off the recents screen,
    /// while the layout is in the tree (Android's `FLAG_SECURE`; Windows' display affinity, macOS's window sharing
    /// type; without effect on Linux and the web). Several at once are counted; in a popup or a dialog it covers the
    /// window it is shown in, and the `Window`s a secure window opens are secure with it.
    pub fn secure_window(self) -> Modifier {
        self.then_element(SecureWindowElement)
    }

    /// Marks the layout's content sensitive while it is in the tree: the platform protects the window (from
    /// screen sharing; Compose's `Modifier.sensitiveContent`).
    pub fn sensitive_content(self, is_content_sensitive: bool) -> Modifier {
        self.then_element(SensitiveContentElement { sensitive: is_content_sensitive })
    }

    /// The refresh rate the layout would like while it is in the tree: a rate in Hz, or a category (Compose's
    /// `Modifier.preferredFrameRate`). The host gathers the fastest rate and the highest category asked.
    pub fn preferred_frame_rate(self, frame_rate: impl Into<FrameRate>) -> Modifier {
        self.then_element(FrameRateElement { rate: frame_rate.into() })
    }

    /// Keeps the system's edge swipes (back, home) off the layout's bounds: a drag starting on it stays the app's
    /// (Compose's foundation `Modifier.systemGestureExclusion`). The host gathers the rects of all of them and
    /// tells the platform as they change.
    pub fn system_gesture_exclusion(self) -> Modifier {
        self.then_element(GestureExclusionElement { exclusion: None })
    }

    /// The same for the part of it `exclusion` gives, in its own coordinates (Compose's
    /// `systemGestureExclusion(exclusion)`): a slider's edge, say.
    pub fn system_gesture_exclusion_with(self, exclusion: impl Fn(&LayoutCoordinates) -> Rect + 'static) -> Modifier {
        self.then_element(GestureExclusionElement { exclusion: Some(Rc::new(exclusion)) })
    }
}

type GestureExclusion = Rc<dyn Fn(&LayoutCoordinates) -> Rect>;

struct GestureExclusionElement {
    exclusion: Option<GestureExclusion>,
}

impl PartialEq for GestureExclusionElement {
    fn eq(&self, other: &Self) -> bool {
        match (&self.exclusion, &other.exclusion) {
            (None, None) => true,
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl ModifierNodeElement for GestureExclusionElement {
    type Node = GestureExclusionNode;
    fn create(&self) -> GestureExclusionNode {
        GestureExclusionNode { exclusion: self.exclusion.clone(), owner: None }
    }
    fn update(&self, node: &mut GestureExclusionNode) {
        node.exclusion = self.exclusion.clone();
    }
    fn name(&self) -> &'static str {
        "systemGestureExclusion"
    }
}

/// The node of `Modifier.system_gesture_exclusion` (Compose's ExcludeFromSystemGestureNode over RectListNode):
/// where it is in the window after each layout pass that moved it, its rect kept by the host until it is detached.
pub struct GestureExclusionNode {
    exclusion: Option<GestureExclusion>,
    owner: Option<std::rc::Weak<crate::node::Owner>>,
}

impl GestureExclusionNode {
    /// Its rect in the root, rounded out as Compose's `calcBounds` (the bounds of the rect's corners).
    fn rect(&self, coordinates: &LayoutCoordinates) -> IntRect {
        let round = |v: f32| (v + 0.5).floor() as i32;
        let bounds = match &self.exclusion {
            None => coordinates.bounds_in_root(),
            Some(exclusion) => {
                let r = exclusion(coordinates);
                let root = coordinates.find_root_coordinates();
                let corners = [r.top_left(), r.top_right(), r.bottom_left(), r.bottom_right()]
                    .map(|c| root.local_position_of(coordinates, c));
                let xs = corners.map(|c| c.x);
                let ys = corners.map(|c| c.y);
                Rect::new(
                    xs.iter().copied().fold(f32::INFINITY, f32::min),
                    ys.iter().copied().fold(f32::INFINITY, f32::min),
                    xs.iter().copied().fold(f32::NEG_INFINITY, f32::max),
                    ys.iter().copied().fold(f32::NEG_INFINITY, f32::max),
                )
            }
        };
        IntRect::new(round(bounds.left), round(bounds.top), round(bounds.right), round(bounds.bottom))
    }

    fn key(&self) -> usize {
        self as *const GestureExclusionNode as usize
    }
}

impl ModifierNode for GestureExclusionNode {
    crate::node_capabilities!(global_position_aware);

    fn on_attach(&mut self, cx: &NodeCx) {
        self.owner = cx.layout_node().and_then(|n| n.owner()).map(|o| Rc::downgrade(&o));
    }

    fn on_detach(&mut self, _: &NodeCx) {
        if let Some(owner) = self.owner.take().and_then(|o| o.upgrade()) {
            owner.set_gesture_exclusion(self.key(), None);
        }
    }
}

impl crate::layout::GlobalPositionAwareModifierNode for GestureExclusionNode {
    fn on_globally_positioned(&mut self, coordinates: &LayoutCoordinates) {
        let rect = self.rect(coordinates);
        if let Some(owner) = self.owner.as_ref().and_then(|o| o.upgrade()) {
            // (an empty rect excludes nothing: none kept)
            let kept = (rect.right > rect.left && rect.bottom > rect.top).then_some(rect);
            owner.set_gesture_exclusion(self.key(), kept);
        }
    }
}

#[derive(PartialEq)]
struct KeepScreenOnElement;

impl ModifierNodeElement for KeepScreenOnElement {
    type Node = KeepScreenOnNode;
    fn create(&self) -> KeepScreenOnNode {
        KeepScreenOnNode
    }
    fn update(&self, _: &mut KeepScreenOnNode) {}
    fn name(&self) -> &'static str {
        "keepScreenOn"
    }
}

/// The node of `Modifier.keep_screen_on`: counted by the host while attached.
pub struct KeepScreenOnNode;

impl ModifierNode for KeepScreenOnNode {
    fn on_attach(&mut self, cx: &NodeCx) {
        if let Some(owner) = cx.layout_node().and_then(|n| n.owner()) {
            owner.keep_screen_on.set(owner.keep_screen_on.get() + 1);
        }
    }
    fn on_detach(&mut self, cx: &NodeCx) {
        if let Some(owner) = cx.layout_node().and_then(|n| n.owner()) {
            owner.keep_screen_on.set(owner.keep_screen_on.get() - 1);
        }
    }
}

#[derive(PartialEq)]
struct SecureWindowElement;

impl ModifierNodeElement for SecureWindowElement {
    type Node = SecureWindowNode;
    fn create(&self) -> SecureWindowNode {
        SecureWindowNode
    }
    fn update(&self, _: &mut SecureWindowNode) {}
    fn name(&self) -> &'static str {
        "secureWindow"
    }
}

/// The node of `Modifier.secure_window`: counted by the host while attached.
pub struct SecureWindowNode;

impl ModifierNode for SecureWindowNode {
    fn on_attach(&mut self, cx: &NodeCx) {
        if let Some(owner) = cx.layout_node().and_then(|n| n.owner()) {
            owner.secure_window.set(owner.secure_window.get() + 1);
        }
    }
    fn on_detach(&mut self, cx: &NodeCx) {
        if let Some(owner) = cx.layout_node().and_then(|n| n.owner()) {
            owner.secure_window.set(owner.secure_window.get() - 1);
        }
    }
}

#[derive(PartialEq)]
struct SensitiveContentElement {
    sensitive: bool,
}

impl ModifierNodeElement for SensitiveContentElement {
    type Node = SensitiveContentNode;
    fn create(&self) -> SensitiveContentNode {
        SensitiveContentNode { sensitive: self.sensitive, counted: false, handle: None }
    }
    fn update(&self, node: &mut SensitiveContentNode) {
        node.sensitive = self.sensitive;
        node.recount();
    }
    fn name(&self) -> &'static str {
        "sensitiveContent"
    }
}

/// The node of `Modifier.sensitive_content`: counted by the host while attached and sensitive.
pub struct SensitiveContentNode {
    sensitive: bool,
    counted: bool,
    handle: Option<crate::modifier::NodeHandle>,
}

impl SensitiveContentNode {
    fn recount(&mut self) {
        let attached = self.handle.as_ref().is_some_and(|h| h.is_attached());
        let want = attached && self.sensitive;
        if want == self.counted {
            return;
        }
        if let Some(owner) = self.handle.as_ref().and_then(|h| h.layout_node()).and_then(|n| n.owner()) {
            owner.sensitive_content.set(owner.sensitive_content.get() + if want { 1 } else { -1 });
            self.counted = want;
        }
    }
}

impl ModifierNode for SensitiveContentNode {
    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
        self.recount();
    }
    fn on_detach(&mut self, cx: &NodeCx) {
        if self.counted
            && let Some(owner) = cx.layout_node().and_then(|n| n.owner())
        {
            owner.sensitive_content.set(owner.sensitive_content.get() - 1);
            self.counted = false;
        }
        self.handle = None;
    }
}

/// How often a layout would like the screen refreshed (Compose's frame rate category, or a rate).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FrameRate {
    /// A rate in Hz.
    Rate(f32),
    Category(FrameRateCategory),
}

/// Compose's FrameRateCategory.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum FrameRateCategory {
    #[default]
    Default,
    NoPreference,
    Normal,
    High,
}

impl From<f32> for FrameRate {
    fn from(rate: f32) -> FrameRate {
        FrameRate::Rate(rate)
    }
}

impl From<FrameRateCategory> for FrameRate {
    fn from(category: FrameRateCategory) -> FrameRate {
        FrameRate::Category(category)
    }
}

#[derive(PartialEq)]
struct FrameRateElement {
    rate: FrameRate,
}

impl ModifierNodeElement for FrameRateElement {
    type Node = FrameRateNode;
    fn create(&self) -> FrameRateNode {
        FrameRateNode { rate: self.rate, handle: None }
    }
    fn update(&self, node: &mut FrameRateNode) {
        node.rate = self.rate;
        node.publish();
    }
    fn name(&self) -> &'static str {
        "preferredFrameRate"
    }
}

/// The node of `Modifier.preferred_frame_rate`: its rate known to the host while attached.
pub struct FrameRateNode {
    rate: FrameRate,
    handle: Option<crate::modifier::NodeHandle>,
}

impl FrameRateNode {
    fn publish(&self) {
        let Some(node) = self.handle.as_ref().and_then(|h| h.layout_node()) else { return };
        let Some(owner) = node.owner() else { return };
        let mut rates = owner.frame_rates.borrow_mut();
        rates.retain(|(id, _)| *id != node.id());
        rates.push((node.id(), self.rate));
    }
}

impl ModifierNode for FrameRateNode {
    fn on_attach(&mut self, cx: &NodeCx) {
        self.handle = Some(cx.handle());
        self.publish();
    }
    fn on_detach(&mut self, cx: &NodeCx) {
        if let Some(node) = cx.layout_node()
            && let Some(owner) = node.owner()
        {
            owner.frame_rates.borrow_mut().retain(|(id, _)| *id != node.id());
        }
        self.handle = None;
    }
}

#[cfg(test)]
mod visible_parts_tests {
    use super::*;

    #[test]
    fn visible_parts_leave_out_what_covers() {
        let area = |parts: &[IntRect]| parts.iter().map(|r| (r.right - r.left) * (r.bottom - r.top)).sum::<i32>();
        let visible = IntRect::new(0, 0, 100, 50);
        assert_eq!(visible_parts(visible, &[]), [visible]);
        // (outside it, or empty: no change; all of it: nothing)
        assert_eq!(visible_parts(visible, &[IntRect::new(100, 0, 150, 50), IntRect::new(5, 5, 5, 40)]), [visible]);
        assert!(visible_parts(visible, &[IntRect::new(-10, -10, 200, 200)]).is_empty());
        assert!(visible_parts(IntRect::new(0, 0, 0, 10), &[]).is_empty());
        // Two holes, overlapping each other: what is left, disjoint, as much as the rest.
        let holes = [IntRect::new(10, 10, 40, 30), IntRect::new(30, 20, 60, 45)];
        let parts = visible_parts(visible, &holes);
        assert_eq!(area(&parts), 100 * 50 - (30 * 20 + 30 * 25 - 10 * 10));
        for (i, a) in parts.iter().enumerate() {
            assert!(a.left >= 0 && a.top >= 0 && a.right <= 100 && a.bottom <= 50, "{a:?}");
            for h in &holes {
                let overlaps = a.left < h.right && h.left < a.right && a.top < h.bottom && h.top < a.bottom;
                assert!(!overlaps, "{a:?} overlaps {h:?}");
            }
            for b in &parts[i + 1..] {
                let overlaps = a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
                assert!(!overlaps, "{a:?} overlaps {b:?}");
            }
        }
    }
}

#[cfg(test)]
mod system_setting_tests {
    use super::*;

    /// The dark theme is the desktop's setting on Yurt alone (anywhere in the list, its case aside), and only as a
    /// Linux desktop platform tells it.
    #[test]
    fn the_dark_theme_is_yurt_s_setting() {
        for yes in ["Yurt", "yurt", "YURT", "ubuntu:Yurt", "Yurt:GNOME", " Yurt "] {
            assert!(desktop_keeps_dark_theme(Some(yes)), "{yes}");
        }
        for no in ["", "KDE", "GNOME", "ubuntu:GNOME", "Yurtish", "COSMIC", "X-Cinnamon", "Yurt-Test"] {
            assert!(!desktop_keeps_dark_theme(Some(no)), "{no}");
        }
        assert!(!desktop_keeps_dark_theme(None));
        assert!(!is_dark_theme_system_setting(), "before a platform tells it");
        set_dark_theme_system_setting(true);
        assert!(is_dark_theme_system_setting());
        set_dark_theme_system_setting(false);
        assert!(!is_dark_theme_system_setting());
    }
}
