//! A browsable library of the app's media (KompozR's own API, after Media3's `MediaLibraryService`): a tree of
//! folders and playable items the system's media browsers show — Android Auto, Android Automotive, Wear OS, the
//! system's playback resumption — and the items they ask to play sent back to the app.
//!
//! ```ignore
//! #[kompozable]
//! fn Music(player: AudioPlayer) {
//!     let library = LibraryItem::folder("root", "Müzik", vec![
//!         LibraryItem::folder("albums", "Albümler", vec![/* … */]),
//!         LibraryItem::playable("ezgi", "Ezgi", Res::get_uri("files/audio/ezgi.ogg")),
//!     ]);
//!     MediaLibraryEffect(library, move |request| player.play_items(request.media_items(), request.start_index));
//! }
//! ```
//!
//! The platform's library ([`platform_media_library`]): on Android a Media3 `MediaLibrarySession` in
//! `:kompoz-media-session`'s `MediaLibraryService` (this library's Gradle module), the tree kept on disk so that a
//! browser finds it (and plays from it with a player of the service's own) while the app isn't running. Elsewhere no
//! system browses an app's media: [`NoMediaLibrary`].

#![allow(non_snake_case)]

use kompoz_media_engine::MediaItem;
use kompoz_runtime::{DisposableEffect, kompozable, on_dispose, remember};
use std::cell::RefCell;
use std::rc::Rc;

/// How a folder's children are shown by a browser (Android Auto's content style hints: Media3's
/// `MediaConstants.EXTRAS_VALUE_CONTENT_STYLE_*`).
///
/// Kotlin: `LibraryContentStyle`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(clippy::upper_case_acronyms, non_camel_case_types)]
pub enum LibraryContentStyle {
    /// A list, a row each.
    ///
    /// Kotlin: `LibraryContentStyle.LIST`
    LIST,
    /// A grid of their artworks.
    ///
    /// Kotlin: `LibraryContentStyle.GRID`
    GRID,
    /// A list of their children under each as a heading (folders only).
    ///
    /// Kotlin: `LibraryContentStyle.CATEGORY_LIST`
    CATEGORY_LIST,
    /// A grid of their children under each as a heading (folders only).
    ///
    /// Kotlin: `LibraryContentStyle.CATEGORY_GRID`
    CATEGORY_GRID,
}

impl LibraryContentStyle {
    /// Media3's value (`MediaConstants.EXTRAS_VALUE_CONTENT_STYLE_*_ITEM`).
    pub fn media3_value(self) -> i32 {
        match self {
            LibraryContentStyle::LIST => 1,
            LibraryContentStyle::GRID => 2,
            LibraryContentStyle::CATEGORY_LIST => 3,
            LibraryContentStyle::CATEGORY_GRID => 4,
        }
    }
}

/// One entry of the library: a folder (no `uri`: its `children` browsed), a playable item (a `uri`), or both (an
/// album played as a whole, its tracks browsed). `id` is unique in the tree (what a browser asks for); the ids
/// starting with `@kompoz/` are KompozR's own.
///
/// `artwork_uri` is a URL, a file path, a `file:`, `content:` or `android.resource:` URI: browsers in other apps
/// can't read the app's files or the network for it, so Android hands them a `content:` URI of
/// `:kompoz-media-session`'s own that reads it for them.
///
/// Kotlin: `LibraryItem(id: String, title: String, artist: String? = null, album: String? = null, artworkUri: String? = null, uri: String? = null, durationMs: Long = 0, children: List<LibraryItem> = emptyList(), browsableStyle: LibraryContentStyle? = null, playableStyle: LibraryContentStyle? = null, groupTitle: String? = null)`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, kompoz_runtime::KotlinProperties)]
pub struct LibraryItem {
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub artwork_uri: Option<String>,
    /// What plays (as [`MediaItem::uri`]); none: a folder.
    pub uri: Option<String>,
    /// 0: unknown.
    pub duration_ms: i64,
    pub children: Vec<LibraryItem>,
    /// How the folders among `children` are shown (none: as the browser likes).
    pub browsable_style: Option<LibraryContentStyle>,
    /// How the playable items among `children` are shown (none: as the browser likes).
    pub playable_style: Option<LibraryContentStyle>,
    /// The heading this item is shown under among its siblings (consecutive siblings with the same one together).
    pub group_title: Option<String>,
}

/// Kotlin's constructor.
#[allow(clippy::too_many_arguments)]
#[kompoz_runtime::named(type)]
pub fn LibraryItem(
    id: impl Into<String>,
    title: impl Into<String>,
    #[default(None)] artist: Option<String>,
    #[default(None)] album: Option<String>,
    #[default(None)] artwork_uri: Option<String>,
    #[default(None)] uri: Option<String>,
    #[default(0)] duration_ms: i64,
    #[default(Vec::new())] children: Vec<LibraryItem>,
    #[default(None)] browsable_style: Option<LibraryContentStyle>,
    #[default(None)] playable_style: Option<LibraryContentStyle>,
    #[default(None)] group_title: Option<String>,
) -> LibraryItem {
    LibraryItem {
        id: id.into(),
        title: title.into(),
        artist,
        album,
        artwork_uri,
        uri,
        duration_ms,
        children,
        browsable_style,
        playable_style,
        group_title,
    }
}

impl LibraryItem {
    /// A folder of `children`.
    pub fn folder(id: impl Into<String>, title: impl Into<String>, children: Vec<LibraryItem>) -> LibraryItem {
        LibraryItem { id: id.into(), title: title.into(), children, ..LibraryItem::default() }
    }

    /// A playable item of `uri`.
    pub fn playable(id: impl Into<String>, title: impl Into<String>, uri: impl Into<String>) -> LibraryItem {
        LibraryItem { id: id.into(), title: title.into(), uri: Some(uri.into()), ..LibraryItem::default() }
    }

    /// Whether it plays (it has a `uri`).
    pub fn is_playable(&self) -> bool {
        self.uri.is_some()
    }

    /// Whether it is browsed (no `uri`, or children).
    pub fn is_browsable(&self) -> bool {
        self.uri.is_none() || !self.children.is_empty()
    }

    /// The playlist entry it is (its uri, title, artist and artwork; a folder's: an empty uri).
    pub fn to_media_item(&self) -> MediaItem {
        MediaItem {
            title: Some(self.title.clone()),
            artist: self.artist.clone(),
            artwork_uri: self.artwork_uri.clone(),
            ..MediaItem::new(self.uri.clone().unwrap_or_default())
        }
    }

    /// The item `id` in this tree (itself included), depth first.
    pub fn find(&self, id: &str) -> Option<&LibraryItem> {
        if self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(id))
    }

    /// The folder `id` is a child of.
    pub fn parent_of(&self, id: &str) -> Option<&LibraryItem> {
        if self.children.iter().any(|c| c.id == id) {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.parent_of(id))
    }

    /// Every item depth first, each before its children (the order Android's side numbers them in).
    pub fn preorder(&self) -> Vec<&LibraryItem> {
        let mut all = Vec::new();
        fn walk<'a>(item: &'a LibraryItem, all: &mut Vec<&'a LibraryItem>) {
            all.push(item);
            for c in &item.children {
                walk(c, all);
            }
        }
        walk(self, &mut all);
        all
    }

    /// The playable items whose title, artist or album has `query` in it (any case), depth first; the query's
    /// words each somewhere when it has several.
    pub fn search(&self, query: &str) -> Vec<&LibraryItem> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Vec::new();
        }
        self.preorder()
            .into_iter()
            .filter(|i| i.is_playable())
            .filter(|i| {
                let text = [Some(&i.title), i.artist.as_ref(), i.album.as_ref()]
                    .into_iter()
                    .flatten()
                    .map(|s| s.to_lowercase())
                    .collect::<Vec<_>>()
                    .join(" ");
                words.iter().all(|w| text.contains(w.as_str()))
            })
            .collect()
    }

    /// What playing `id` from a browser plays: the playable items of its folder from it on, as a browser's queue
    /// (Android Auto's way: an album's track plays on into the album's next ones), starting at it.
    pub fn play_request(&self, id: &str) -> Option<LibraryPlayRequest> {
        let item = self.find(id).filter(|i| i.is_playable())?;
        let Some(parent) = self.parent_of(id) else {
            return Some(LibraryPlayRequest { items: vec![item.clone()], start_index: 0 });
        };
        let items: Vec<LibraryItem> = parent.children.iter().filter(|c| c.is_playable()).cloned().collect();
        let start_index = items.iter().position(|c| c.id == id).unwrap_or(0) as i32;
        Some(LibraryPlayRequest { items, start_index })
    }
}

/// What a browser asked to play: `items` (its queue), from `start_index`.
///
/// Kotlin: `LibraryPlayRequest`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, kompoz_runtime::KotlinProperties)]
pub struct LibraryPlayRequest {
    pub items: Vec<LibraryItem>,
    pub start_index: i32,
}

impl LibraryPlayRequest {
    /// The items as a playlist (an [`AudioPlayer`'s or a `MediaPlaybackState`'s), in order.
    pub fn media_items(&self) -> Vec<MediaItem> {
        self.items.iter().map(LibraryItem::to_media_item).collect()
    }

    /// The item it starts at.
    pub fn item(&self) -> Option<&LibraryItem> {
        usize::try_from(self.start_index).ok().and_then(|i| self.items.get(i))
    }
}

/// The system's media library of the app (one per app): the platform's own — Android's `MediaLibrarySession` —
/// shows a tree and sends what its browsers ask to play. Called on the UI thread.
///
/// Kotlin: `PlatformMediaLibrary`
pub trait PlatformMediaLibrary {
    /// Shows `root`'s tree; called on every change.
    fn show(&self, root: &LibraryItem);
    /// Starts sending what browsers ask to play to `on_play` (on the UI thread).
    fn start(&self, on_play: Rc<dyn Fn(LibraryPlayRequest)>);
    /// Takes the tree back from the app (on Android the one kept on disk stays, for browsers while the app isn't
    /// running); nothing is sent afterwards.
    fn release(&self);
}

/// Where no system browses an app's media (the desktop, the web): nothing is shown or sent.
///
/// Kotlin: `NoMediaLibrary`
#[derive(Default)]
pub struct NoMediaLibrary;

impl PlatformMediaLibrary for NoMediaLibrary {
    fn show(&self, _: &LibraryItem) {}
    fn start(&self, _: Rc<dyn Fn(LibraryPlayRequest)>) {}
    fn release(&self) {}
}

/// The platform's library maker (this library's own for Android).
pub type PlatformMediaLibraryFactory = Rc<dyn Fn() -> Rc<dyn PlatformMediaLibrary>>;

kompoz_runtime::tls::thread_local! {
    static FACTORY: RefCell<Option<PlatformMediaLibraryFactory>> = const { RefCell::new(None) };
}

/// Sets the platform's library maker on the UI thread (the platform as it starts; a test's own); none:
/// [`NoMediaLibrary`].
pub fn set_platform_media_library_factory(factory: Option<PlatformMediaLibraryFactory>) {
    FACTORY.with(|f| *f.borrow_mut() = factory);
}

/// (stage 21) Whether the platform shows a browsable media library: Android with Media3's session (the `media3`
/// feature: `:kompoz-media-session-media3`), where Android Auto, Wear OS and the system's other media browsers browse
/// it. False — the framework's own session on Android, the desktop, the web —: [`platform_media_library`]'s is
/// [`NoMediaLibrary`], which shows nothing.
///
/// Kotlin: `isMediaLibraryAvailable(): Boolean`
pub fn is_media_library_available() -> bool {
    FACTORY.with(|f| f.borrow().is_some())
}

/// The platform's media library.
///
/// Kotlin: `platformMediaLibrary(): PlatformMediaLibrary`
pub fn platform_media_library() -> Rc<dyn PlatformMediaLibrary> {
    match FACTORY.with(|f| f.borrow().clone()) {
        Some(make) => make(),
        None => Rc::new(NoMediaLibrary),
    }
}

/// A tree shown by a [`PlatformMediaLibrary`] until [`close`](Self::close), what its browsers ask to play sent to
/// `on_play`.
///
/// Kotlin: `MediaLibraryBinding(root: LibraryItem, onPlay: (LibraryPlayRequest) -> Unit, library: PlatformMediaLibrary = platformMediaLibrary())`
#[derive(Clone)]
pub struct MediaLibraryBinding {
    library: Rc<dyn PlatformMediaLibrary>,
    shown: Rc<RefCell<Option<LibraryItem>>>,
}

#[kompoz_runtime::named(type)]
pub fn MediaLibraryBinding(
    root: LibraryItem,
    on_play: impl Fn(LibraryPlayRequest) + 'static,
    #[default(platform_media_library())] library: Rc<dyn PlatformMediaLibrary>,
) -> MediaLibraryBinding {
    MediaLibraryBinding::new(root, Rc::new(on_play), library)
}

impl MediaLibraryBinding {
    /// Shows `root` in `library`, its play requests sent to `on_play`.
    pub fn new(
        root: LibraryItem,
        on_play: Rc<dyn Fn(LibraryPlayRequest)>,
        library: Rc<dyn PlatformMediaLibrary>,
    ) -> MediaLibraryBinding {
        library.start(on_play);
        library.show(&root);
        MediaLibraryBinding { library, shown: Rc::new(RefCell::new(Some(root))) }
    }

    /// Shows `root` instead (nothing when it is the tree shown; nothing after [`close`](Self::close)).
    pub fn update(&self, root: LibraryItem) {
        let mut shown = self.shown.borrow_mut();
        if shown.is_none() || shown.as_ref() == Some(&root) {
            return;
        }
        self.library.show(&root);
        *shown = Some(root);
    }

    /// Takes the tree back; nothing is sent afterwards.
    pub fn close(&self) {
        if self.shown.borrow_mut().take().is_some() {
            self.library.release();
        }
    }
}

/// Shows `root`'s tree to the system's media browsers while this is in the composition (a [`MediaLibraryBinding`]
/// of the platform's library, the tree shown again as it changes, closed as it leaves); what they ask to play goes to
/// the `on_play` given last.
///
/// Kotlin: `MediaLibraryEffect(root: LibraryItem, onPlay: (LibraryPlayRequest) -> Unit)`
#[kompozable]
pub fn MediaLibraryEffect(root: LibraryItem, on_play: impl Fn(LibraryPlayRequest) + 'static) {
    let on_play = kompoz_runtime::remember_updated_state!(Rc::new(on_play) as Rc<dyn Fn(LibraryPlayRequest)>);
    let binding: Rc<RefCell<Option<MediaLibraryBinding>>> = remember(|| Rc::new(RefCell::new(None)));
    let (bound, first) = (binding.clone(), root.clone());
    DisposableEffect((), move || {
        let made = MediaLibraryBinding::new(first, Rc::new(move |r| (on_play.get())(r)), platform_media_library());
        *bound.borrow_mut() = Some(made.clone());
        on_dispose(move || {
            made.close();
            bound.borrow_mut().take();
        })
    });
    DisposableEffect(root.clone(), move || {
        if let Some(b) = binding.borrow().as_ref() {
            b.update(root);
        }
        on_dispose(|| {})
    });
}
