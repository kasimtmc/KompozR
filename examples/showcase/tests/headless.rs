//! The showcase: each of the Material tab's and the components tab's sections composes (the test rule, in the
//! showcase's theme, its title there), the shell starts on the home screen and shows the other tabs, the dialogs
//! section's map button opens the places screen (kept on the Material tab's back stack while another tab is shown),
//! the deep links open their screens, the window's menu bar (Compose Desktop's MenuBar) holds the shell's menus and
//! runs them; and run headless as its program runs (`KOMPOZ_HEADLESS=1`, a GPU device: lavapipe, the validation
//! layers' errors failing it where `KOMPOZ_GPU_VALIDATION=1` turns them on, as CI does), its screens shot in every
//! config match the showcase's approved pictures (examples/showcase/reference) outside the regions
//! reference/regions.txt lists with their reasons. The drawing needs a GPU device: without one it is skipped, unless
//! `KOMPOZ_GPU_REQUIRED=1`.

#![allow(non_snake_case)]

use kompoz::gpu::device::{self, NATIVE_BACKEND, Surface};
use kompoz::prelude::*;
use kompoz::test::{InjectionScope, KompozTestRule};
use kompoz::ui::input::{Key, KeyModifiers, PointerType};
use showcase::shots::{self, APP_TOP, Config};
use showcase::*;
use std::path::Path;

// A section in the showcase's theme and strings, as the Material screen shows it (by its index, MaterialScreen's
// order; the dynamic color one with the app's colors chosen).
kompoz::kompoz! {
    @Kompozable
    fun SectionInTheme(index: Int) {
        val source = remember { mutableStateOf(ColorSource.App) }
        MaterialTheme(colorScheme = lightColorScheme()) {
            CompositionLocalProvider(LocalStrings provides Strings.turkish()) {
                Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                    when (index) {
                        0 -> SearchSection()
                        1 -> TooltipSection()
                        2 -> DropdownSection()
                        3 -> DatePickerSection()
                        4 -> TimePickerSection()
                        5 -> InteractionSection()
                        6 -> AnchoredDraggableSection()
                        7 -> RippleSection()
                        8 -> SelectableRowsSection()
                        9 -> SemanticsSection()
                        10 -> DynamicColorSection(source)
                        11 -> InsetsSection()
                        12 -> ImeNestedScrollSection()
                        13 -> FrameRateSection()
                        14 -> TextFieldsSection()
                        15 -> NumberFieldSection()
                        16 -> CodeFieldsSection()
                        17 -> AnimateItemSection()
                        18 -> ButtonsSection()
                        19 -> ChipsSection()
                        20 -> SelectionControlsSection()
                        21 -> TabsSection()
                        22 -> ListItemSection()
                        23 -> DialogsSection(rememberNavController())
                        24 -> FabMenuSection()
                        25 -> ShortNavigationBarSection()
                        26 -> WideNavigationRailSection()
                        27 -> FloatingToolbarsSection()
                        else -> CardsSection()
                    }
                }
            }
        }
    }
}

// A section of the components screen in the showcase's theme and strings (by its name: ComponentSection's).
kompoz::kompoz! {
    @Kompozable
    fun ComponentInTheme(name: String) {
        MaterialTheme(colorScheme = lightColorScheme()) {
            CompositionLocalProvider(LocalStrings provides Strings.turkish()) {
                Column(modifier = Modifier.verticalScroll(rememberScrollState())) {
                    ComponentSection(name)
                }
            }
        }
    }
}

/// Every section composes, its title there (and the dynamic color one its choices).
fn every_section_composes() {
    let titles = [
        "SearchBar · SearchBarState",
        "TooltipBox · PlainTooltip · RichTooltip · TooltipAnchorPosition",
        "ExposedDropdownMenuBox",
        "DatePicker · DateRangePicker",
        "TimePicker",
        "InteractionSource · collectIsPressedAsState · collectIsDraggedAsState",
        "anchoredDraggable · AnchoredDraggableState",
        "Ripple · indication · LocalIndication",
        "selectable · toggleable · selectableGroup · matchParentSize",
        "Erişilebilirlik: merge · clearAndSet · hide · customActions · liveRegion",
        "Dinamik renk (Material You)",
        "WindowInsets (dp: sol, üst, sağ, alt)",
        "Modifier.imeNestedScroll",
        "Modifier.preferredFrameRate",
        "Metin alanları ve odak",
        "NumberField · OutlinedNumberField",
        "MaskVisualTransformation · OtpField",
        "animateItem · SwipeToDismissBox",
        "Butonlar",
        "Chip'ler",
        "Seçim kontrolleri",
        "Sekmeler",
        "ListItem ve Badge",
        "Dialog, menü ve alt sayfa",
        "FloatingActionButtonMenu",
        "ShortNavigationBar",
        "WideNavigationRail",
        "Kayan araç çubukları",
        "Kartlar ve BottomAppBar",
    ];
    for (index, title) in titles.into_iter().enumerate() {
        let rule = KompozTestRule::new(kompozable_lambda!(move || SectionInTheme(index as i32)));
        rule.on_node_with_text(title).assert_exists();
        if index == 10 {
            rule.on_node_with_text("Duvar kağıdı").assert_exists();
            rule.on_node_with_text("lightColorScheme / darkColorScheme: uygulamanın kendi renkleri").assert_exists();
        }
    }
}

/// Every section of the components screen composes, its title there (each group's, in componentGroups' order).
fn every_component_section_composes() {
    let sections = [
        ("StateFlowSection", "StateFlow · collectAsState · viewModel()"),
        ("FlowSearchSection", "Flow · debounce · flatMapLatest · stateIn · SharedFlow"),
        ("ChannelSection", "Channel · trySend · receive · produce"),
        ("MovableContentSection", "movableContentOf"),
        ("LifecycleSection", "Lifecycle · LifecycleResumeEffect · collectAsStateWithLifecycle"),
        ("ChatSection", "Sohbet · reverseLayout · animateScrollToItem"),
        ("LayoutSection", "Layout · IntrinsicSize · FlowRow · updateTransition"),
        ("FlexBoxSection", "FlexBox · FlexConfig (grow, shrink, basis, order)"),
        ("GridSection", "Grid · gridItem (satır, sütun, yayılma, alan)"),
        ("PositionSection", "onGloballyPositioned · onPlaced · LayoutCoordinates"),
        ("ZIndexSection", "Modifier.zIndex"),
        ("ListDetailSection", "ListDetailPaneScaffold"),
        ("SupportingPaneSection", "SupportingPaneScaffold"),
        ("SplitPaneSection", "HorizontalSplitPane · VerticalSplitPane"),
        ("TreeSection", "LazyTree · buildTree · TreeState"),
        ("DataTableSection", "DataTable · DataColumn · TableColumnWidth"),
        ("LayoutInfoSection", "LazyListState.layoutInfo · contentType"),
        ("PagerSection", "HorizontalPager · PageSize · animateContentSize · BoxWithConstraints"),
        ("HorizontalGridSection", "LazyHorizontalGrid · LazyHorizontalStaggeredGrid"),
        ("SnapRowSection", "LazyRow · rememberSnapFlingBehavior · onFirstVisible · onLayoutRectChanged"),
        (
            "CarouselSection",
            "Carousel (HorizontalMultiBrowseCarousel · HorizontalUncontainedCarousel · HorizontalCenteredHeroCarousel)",
        ),
        ("FlingSection", "animateDecay · VelocityTracker · spring(initialVelocity)"),
        ("ScrollableSection", "Modifier.scrollable · rotate · scale"),
        ("OverscrollSection", "OverscrollEffect · rememberOverscrollEffect"),
        ("ScrollbarSection", "VerticalScrollbar · HorizontalScrollbar"),
        ("NestedScrollSection", "İç içe kaydırma (nestedScroll)"),
        ("PullToRefreshSection", "Modifier.pullToRefresh · IndicatorBox"),
        ("BringIntoViewSection", "LocalBringIntoViewSpec · BringIntoViewSpec"),
        ("PredictiveBackSection", "PredictiveBackHandler"),
        ("DrawersSection", "PermanentNavigationDrawer · DismissibleNavigationDrawer"),
        ("AnimationsSection", "AnimatedVisibility · AnimatedContent · Crossfade"),
        ("ProgressSection", "İlerleme ve animasyon"),
        ("SharedElementSection", "SharedTransitionLayout · sharedElement · sharedBounds"),
        ("ShapesSection", "Şekiller (OutlineShape)"),
        ("MaterialShapesSection", "MaterialShapes · Morph"),
        ("ImagesSection", "Image, Shape, clip · Painter"),
        ("AsyncImageSection", "AsyncImage · JPEG · WebP · ağ"),
        ("BlendModeSection", "BlendMode · CompositingStrategy.Offscreen"),
        ("TileModeSection", "Brush · TileMode · Shader"),
        ("ColorSpaceSection", "Color · ColorSpace · Oklab"),
        ("BlurSection", "Modifier.blur"),
        ("ColorVectorSection", "ImageVector::Builder · renkli vektörler"),
        ("IconButtons", "IconButton"),
        ("IconGallery", "Icon"),
        ("DrawingSection", "Çizim ve hareket"),
        ("CanvasSection", "Canvas · Paint · drawVertices"),
        ("PointerPassSection", "PointerEventPass (Initial · Main · Final)"),
        ("CustomIndicationSection", "IndicationNodeFactory · özel göstergeler"),
        ("SelectableTextSection", "SelectionContainer · DisableSelection"),
        ("TextToolbarSection", "LocalTextToolbar · TextToolbar"),
        ("MultiTouchSection", "Çoklu dokunma (transformable)"),
        ("KeyboardSection", "Klavye ve odak (focusable, onKeyEvent)"),
        ("DragAndDropSection", "Sürükle-bırak (dragAndDropSource / dragAndDropTarget)"),
        ("ContentReceiverSection", "contentReceiver · TransferableContent"),
        ("ContextMenuSection", "ContextMenuArea (sağ tık)"),
        ("PointerSection", "onPointerEvent · onClick · TooltipArea (fare)"),
        ("TextSection", "Metin: AnnotatedString · FontFamily · TextOverflow"),
        ("TextMeasureSection", "rememberTextMeasurer · drawText · onTextLayout"),
        ("RichTextSection", "RichTextEditor · RichText · HTML / Markdown"),
        ("MarkdownSection", "Markdown · markdownColor · markdownTypography"),
        ("ChipTextFieldSection", "ChipTextField"),
        ("PlatformServicesSection", "Platform · bağlantı · klavye · titreşim · pano"),
        ("HapticsSection", "LocalHapticEngine · titreşim desenleri"),
        ("FileDialogsSection", "FileKit · dosya aç · kaydet · klasör seç"),
        ("WindowsSection", "Window · transparent · undecorated"),
        ("WebViewSection", "WebView (compose-webview-multiplatform)"),
        ("DisclosureSection", "Disclosure (Compose Unstyled)"),
        ("PlaceholderSection", "Modifier.placeholder · Modifier.shimmer"),
        ("ToastSection", "Toaster (compose-sonner)"),
        ("ZoomableSection", "Modifier.zoomable (telephoto)"),
        ("RatingSection", "RatingBar"),
        ("StepperSection", "KotStep"),
        ("BreadcrumbSection", "BreadcrumbBar (compose-fluent-ui)"),
        ("ColorPickerSection", "HsvColorPicker (colorpicker-compose)"),
        ("SecuritySection", "LocalAuthenticator · secureWindow"),
        ("SecretStoreSection", "SecretStore"),
        ("LineChartSection", "Vico · LineCartesianLayer"),
        ("ColumnChartSection", "Vico · ColumnCartesianLayer"),
        ("CombinedChartSection", "Vico · iki katman, dört eksen"),
        ("ScrollingChartSection", "Vico · kaydırma, yakınlaştırma, işaretçi"),
        ("CandlestickChartSection", "Vico · CandlestickCartesianLayer"),
        ("PieChartSection", "Vico · PieChart"),
        ("QrCodeSection", "rememberQrCodePainter (qrose) · QrScanner"),
        ("ClipboardHistorySection", "Pano geçmişi · ClipboardChangedEffect · tek örnek"),
        ("NotificationsSection", "LocalNotificationManager · bildirimler ve uzun işler"),
        ("MpvSection", "MpvPlayer · rememberMpvPlayerState (libmpv)"),
        ("MouseScrollSection", "DesktopScrollType · LocalDesktopScrollConfig · Modifier.desktopScrollType"),
        ("PermissionsSection", "İzinler · çalışma zamanı izinleri ve tüm dosyalara erişim"),
        ("StorageVolumesSection", "StorageManager · depolama birimleri"),
        ("SmoothScalingSection", "Akıcı ölçekleme"),
        ("MotionIndicatorsSection", "Hareketli göstergeler · KompozR'ın kendi"),
        ("MotionThumbsSection", "Hareketli slider imleçleri · SunThumb, HaloThumb, MorphThumb"),
        ("TrackMarksSection", "İzde işaretler · SliderDefaults.MarkedTrack"),
        ("DesktopServicesSection", "FolderWatchEffect · userDirectory · showInFolder · tam ekran"),
    ];
    for (name, title) in sections {
        // (the clock stepped by hand, as Compose's tests do with `mainClock.autoAdvance = false`: the drawing
        // section's wheel turns for as long as it is shown, so the composition is never idle)
        let rule = KompozTestRule::empty();
        rule.main_clock().set_auto_advance(false);
        rule.set_content(kompozable_lambda!(move || ComponentInTheme(name.to_string())));
        rule.main_clock().advance_time_by_frame();
        rule.on_node_with_text(title).assert_exists();
    }
}

/// What the home screen shows (its counter's title).
const HOME: &str = "Sayaç";

/// The shell starts on the home screen; its navigation items show the list, components and Material screens; a row
/// of the list opens its item, whose likes the list's ViewModel keeps (shown back on the list).
fn the_shell_opens_its_tabs() {
    let rule = KompozTestRule::new(showcase::ShowcaseOnPhone);
    rule.on_node_with_text(HOME).assert_exists();
    rule.on_all_nodes_with_text("Liste").on_first().perform_click();
    rule.on_node_with_text("Öğe 0").perform_click();
    rule.on_node_with_text("Beğen · 0").perform_click();
    rule.on_node_with_text("Beğen · 1").assert_exists();
    rule.on_node_with_text("Listeye dön").perform_click();
    rule.on_node_with_text("1 öğede 1 beğeni (liste grafiğinin ViewModel'i)").assert_exists();
    rule.on_all_nodes_with_text("Bileşenler").on_first().perform_click();
    rule.on_node_with_text("StateFlow · collectAsState · viewModel()").assert_exists();
    rule.on_all_nodes_with_text("Material").on_first().perform_click();
    rule.on_node_with_text("SearchBar · SearchBarState").assert_exists();
    rule.on_node_with_text(HOME).assert_does_not_exist();
}

/// The dialogs section's "Harita" opens the places screen: its sheet peeking, dragged open,
/// closed by its button. It is on the Material tab's back stack: the home tab saves it (popUpTo the start with saveState), the
/// Material tab brings it back (restoreState), and back leads to the Material screen, then home.
fn the_map_button_opens_the_places_screen() {
    let rule = KompozTestRule::new(showcase::ShowcaseOnPhone);
    rule.on_all_nodes_with_text("Material").on_first().perform_click();
    rule.on_node_with_text("Harita (BottomSheetScaffold)").perform_scroll_to().perform_click();
    rule.on_node_with_text("Yakındaki yerler").assert_exists();
    rule.on_node_with_text("Sayfa: kısmen açık").assert_exists();
    rule.on_node_with_text("SearchBar · SearchBarState").assert_does_not_exist();
    // (dragged up by its title: its buttons are below the 128 dp it peeks)
    rule.on_node_with_text("Yakındaki yerler").perform_touch_input(|t| {
        let y = t.center_y();
        t.swipe_up_with(y, y - 600.0, 300)
    });
    rule.wait_for_idle();
    rule.on_node_with_text("Sayfa: açık").assert_exists();
    rule.on_node_with_text("Daralt").perform_click();
    rule.on_node_with_text("Sayfa: kısmen açık").assert_exists();
    rule.on_all_nodes_with_text("Ana sayfa").on_first().perform_click();
    rule.on_node_with_text(HOME).assert_exists();
    rule.on_node_with_text("Yakındaki yerler").assert_does_not_exist();
    rule.on_all_nodes_with_text("Material").on_first().perform_click();
    rule.on_node_with_text("Yakındaki yerler").assert_exists();
    assert!(rule.host().key_down(Key::Escape, KeyModifiers::default()));
    rule.wait_for_idle();
    rule.on_node_with_text("SearchBar · SearchBarState").assert_exists();
    assert!(rule.host().key_down(Key::Escape, KeyModifiers::default()));
    rule.wait_for_idle();
    rule.on_node_with_text(HOME).assert_exists();
}

/// The showcase's deep links (`showcase kompoz://item/42`): an item of the list graph (its typed route's path
/// argument), the components, Material and places screens.
fn deep_links_open_their_screens() {
    let rule = KompozTestRule::new(showcase::ShowcaseOnPhone);
    rule.host().open_deep_link("kompoz://item/42");
    rule.wait_for_idle();
    rule.on_node_with_text("Öğe 42").assert_exists();
    rule.on_node_with_text("Beğen · 0").assert_exists();
    rule.host().open_deep_link("kompoz://places");
    rule.wait_for_idle();
    rule.on_node_with_text("Yakındaki yerler").assert_exists();
    rule.host().open_deep_link("kompoz://components");
    rule.wait_for_idle();
    rule.on_node_with_text("StateFlow · collectAsState · viewModel()").assert_exists();
    rule.host().open_deep_link("kompoz://material");
    rule.wait_for_idle();
    rule.on_node_with_text("SearchBar · SearchBarState").assert_exists();
}

/// Picture-in-picture (the activity's, as Android tells it): the video player section's video alone fills the window
/// — no tabs, no app bar, no navigation bar, none of the section's controls —, and back from it the app is as it was:
/// the components screen at the section, the same player (its second clip still chosen: a new one would start at the
/// first). The section keeps picture-in-picture's parameters (16:9 from the surface, entered by itself only while the
/// video plays: here paused), and turns its auto-enter off when another screen is shown.
fn picture_in_picture_shows_the_video_alone() {
    use kompoz::test::{has_any_descendant, has_scroll_action, has_text};
    const TITLE: &str = "Video oynatıcı (Nucleus media-player)";
    let rule = KompozTestRule::new(showcase::ShowcaseOnPhone);
    rule.on_all_nodes_with_text("Bileşenler").on_first().perform_click();
    // (the components' list scrolled to the section: its item's key is its name)
    let first = has_text("StateFlow · collectAsState · viewModel()", false, false);
    rule.on_node_with(has_scroll_action().and(has_any_descendant(first)), false)
        .perform_scroll_to_key(&"VideoPlayerSection".to_string());
    rule.wait_for_idle();
    rule.on_node_with_content_description("Sonraki").perform_scroll_to().perform_click();
    rule.on_node_with_text("2 / 2 · Top").assert_exists();
    let params = rule.host().picture_in_picture_params().expect("the section's");
    assert_eq!(params.aspect_ratio(), Some(kompoz::lifecycle::Rational(16, 9)));
    assert!(params.source_rect_hint().is_some() && !params.is_auto_enter_enabled());
    // (no actions of its own, said so: the window's play / pause are the media session's — Android keeps actions set
    // before otherwise)
    assert!(params.has_set_actions() && params.actions().is_empty());

    rule.host().set_in_picture_in_picture_mode(true);
    rule.wait_for_idle();
    rule.on_node_with_tag("pip-video").assert_exists();
    for gone in [TITLE, "2 / 2 · Top", "KompozR", "Ana sayfa", "Bileşenler", "Platform"] {
        rule.on_all_nodes_with_text(gone).assert_count_equals(0);
    }
    let window = rule.on_root().get_bounds_in_root();
    let video = rule.on_node_with_tag("pip-video").get_bounds_in_root();
    assert_eq!((video.width(), video.height()), (window.width(), window.height()), "the video fills the window");

    rule.host().set_in_picture_in_picture_mode(false);
    rule.wait_for_idle();
    rule.on_node_with_tag("pip-video").assert_does_not_exist();
    rule.on_node_with_text(TITLE).assert_exists(); // (the list where it was: its state kept meanwhile)
    rule.on_node_with_text("2 / 2 · Top").assert_exists();
    rule.on_all_nodes_with_text("Ana sayfa").on_first().perform_click();
    rule.on_node_with_text(TITLE).assert_does_not_exist();
    assert!(!rule.host().picture_in_picture_params().expect("the section's").is_auto_enter_enabled());
}

/// (stage 19, a phone's finding) Picture-in-picture without a video (the app's window made small): a card with the
/// app's name and the screen it is on fills the small window, not the app's UI squeezed into it; back from it the
/// app is as it was.
fn picture_in_picture_without_a_video_shows_a_card() {
    let rule = KompozTestRule::new(showcase::ShowcaseOnPhone);
    rule.on_all_nodes_with_text("Bileşenler").on_first().perform_click();
    rule.on_node_with_text("StateFlow · collectAsState · viewModel()").assert_exists();
    rule.host().set_in_picture_in_picture_mode(true);
    rule.wait_for_idle();
    rule.on_node_with_tag("pip-video").assert_does_not_exist();
    let window = rule.on_root().get_bounds_in_root();
    let card = rule.on_node_with_tag("pip-app").get_bounds_in_root();
    assert_eq!((card.width(), card.height()), (window.width(), window.height()), "the card fills the window");
    rule.on_node_with_text("KompozR").assert_exists();
    rule.on_node_with_text("Bileşenler").assert_exists(); // (the screen it is on, in the card alone)
    for gone in ["Ana sayfa", "Material", "StateFlow · collectAsState · viewModel()"] {
        rule.on_all_nodes_with_text(gone).assert_count_equals(0);
    }
    rule.host().set_in_picture_in_picture_mode(false);
    rule.wait_for_idle();
    rule.on_node_with_tag("pip-app").assert_does_not_exist();
    rule.on_node_with_text("StateFlow · collectAsState · viewModel()").assert_exists();
}

/// Picture-in-picture's window closed (its X: Android stops the activity while it is in picture-in-picture) pauses
/// the video, as Android's guidance does — the engine told at once, while the app is stopped (no frames then, as on
/// Android: the sound stops as the window closes, not as the app is opened again) —; back to full screen from it the
/// video plays on; going to picture-in-picture itself (the activity paused, not stopped) doesn't pause it either.
fn closing_picture_in_picture_pauses_the_video() {
    use kompoz::lifecycle::LifecycleState;
    use kompoz::media_engine::test_engine::TestEngine;
    use kompoz::test::{has_any_descendant, has_scroll_action, has_text};
    // (the media engine's scripted one: its clip ready, it plays)
    let engine = TestEngine::new();
    engine.install();
    let rule = KompozTestRule::new(showcase::ShowcaseOnPhone);
    rule.on_all_nodes_with_text("Bileşenler").on_first().perform_click();
    let first = has_text("StateFlow · collectAsState · viewModel()", false, false);
    rule.on_node_with(has_scroll_action().and(has_any_descendant(first)), false)
        .perform_scroll_to_key(&"VideoPlayerSection".to_string());
    rule.wait_for_idle();
    engine.last().ready_default();
    rule.wait_for_idle();
    rule.on_node_with_content_description("Oynat").perform_scroll_to().perform_click();
    rule.on_node_with_content_description("Duraklat").assert_exists(); // (playing)
    // While it plays, picture-in-picture is entered by itself as the user leaves the app.
    assert!(rule.host().picture_in_picture_params().expect("the section's").is_auto_enter_enabled());
    let host = rule.host();
    // To picture-in-picture and back to full screen: playing on.
    host.set_lifecycle_state(LifecycleState::Started);
    host.set_in_picture_in_picture_mode(true);
    rule.wait_for_idle();
    rule.on_node_with_tag("pip-video").assert_exists();
    host.set_in_picture_in_picture_mode(false);
    host.set_lifecycle_state(LifecycleState::Resumed);
    rule.wait_for_idle();
    rule.on_node_with_content_description("Duraklat").assert_exists();
    // (and the app hidden later, from full screen: that is not picture-in-picture's to pause)
    host.set_lifecycle_state(LifecycleState::Created);
    rule.wait_for_idle();
    assert_eq!(engine.last().commands().last().map(String::as_str), Some("play"));
    host.set_lifecycle_state(LifecycleState::Resumed);
    rule.wait_for_idle();
    rule.on_node_with_content_description("Duraklat").assert_exists();
    // (the engine's last word: what the user hears)
    let last_command = || engine.last().commands().last().cloned();
    assert_eq!(last_command().as_deref(), Some("play"));
    // Closed by its X: stopped in picture-in-picture, then out of it: paused — the engine told while the app is still
    // stopped (its frames with it: the picture-in-picture screen still composed).
    host.set_lifecycle_state(LifecycleState::Started);
    host.set_in_picture_in_picture_mode(true);
    rule.wait_for_idle();
    host.set_lifecycle_state(LifecycleState::Created);
    host.set_in_picture_in_picture_mode(false);
    rule.wait_for_idle();
    assert!(host.frames_paused());
    assert_eq!(last_command().as_deref(), Some("pause"), "paused as picture-in-picture closed, not later");
    rule.on_node_with_tag("pip-video").assert_exists(); // (nothing composed while stopped)
    host.set_lifecycle_state(LifecycleState::Resumed); // (the app opened again)
    rule.wait_for_idle();
    rule.on_node_with_content_description("Oynat").assert_exists();
    // The other order (picture-in-picture's end told before the stop): paused as well.
    rule.on_node_with_content_description("Oynat").perform_click();
    rule.on_node_with_content_description("Duraklat").assert_exists();
    host.set_lifecycle_state(LifecycleState::Started);
    host.set_in_picture_in_picture_mode(true);
    rule.wait_for_idle();
    host.set_in_picture_in_picture_mode(false);
    rule.wait_for_idle();
    host.set_lifecycle_state(LifecycleState::Created);
    rule.wait_for_idle();
    assert_eq!(last_command().as_deref(), Some("pause"), "paused as picture-in-picture closed, not later");
    host.set_lifecycle_state(LifecycleState::Resumed);
    rule.wait_for_idle();
    rule.on_node_with_content_description("Oynat").assert_exists();
    drop(rule);
    kompoz::media_engine::set_playback_engine_factory(None);
}

/// The keyboard up on a phone leaves no band between the screen's content and the keyboard (A5, a Xiaomi 14 Ultra:
/// 1080x2400 at 2.625, gesture navigation, Gboard): the navigation suite consumes only its bar's insets, not its
/// height, so the content finds what it consumes from where it is (`recalculateWindowInsets`) before padding by the
/// keyboard — with the bar's insets alone the keyboard's padding counted the bar's height again.
fn the_keyboard_leaves_no_band_above_it() {
    use kompoz::test::{has_any_descendant, has_scroll_action, has_text};
    use kompoz::ui::platform::{Insets, SystemInsets};
    let rule = KompozTestRule::with_viewport(showcase::ShowcaseOnPhone, IntSize::new(1080, 2400));
    rule.host().set_density(Density::new(2.625, 1.0));
    // As Android tells them for that phone: the status bar, the 16 dp gesture handle, the keyboard's 972 px
    // (the navigation bar's part in it).
    let bars = SystemInsets {
        status_bars: Insets::new(0, 126, 0, 0),
        navigation_bars: Insets::new(0, 0, 0, 42),
        ..Default::default()
    };
    rule.host().set_system_insets(bars.clone());
    rule.wait_for_idle();
    rule.host().open_deep_link("kompoz://material");
    rule.wait_for_idle();
    // (the screen's own scroller, the vertical one: where the Material screen needs more than the phone's 411 dp —
    // its frame rate section's four segmented buttons, 439 dp with the screen's padding — the SmoothScaling lays it
    // out that wide and scrolls it sideways, a scroller around it too)
    let screen = || {
        let title = has_text("SearchBar · SearchBarState", false, false);
        let vertical = kompoz::test::SemanticsMatcher::key_is_defined(
            kompoz::ui::semantics::SemanticsProperties::VerticalScrollAxisRange,
        );
        rule.on_node_with(has_scroll_action().and(vertical).and(has_any_descendant(title)), true).get_bounds_in_root()
    };
    let without = screen();
    rule.host().set_system_insets(SystemInsets { ime: Insets::new(0, 0, 0, 972), ime_visible: true, ..bars });
    rule.wait_for_idle();
    let with = screen();
    assert_eq!(with.top, without.top);
    assert_eq!(with.bottom, 2400.0 - 972.0, "the screen's content ends where the keyboard starts");
}

/// The window's menu bar (Compose Desktop's MenuBar, the showcase in a window as its program shows it): Dosya,
/// Görünüm and Git, their items' kinds and shortcuts; a click by where an item is (the platform's menu, the drawn bar)
/// runs it — Git's Liste opens the list, Görünüm's Koyu tema ticks itself —, a shortcut runs its item (Ctrl+3: the
/// components, F1: the about dialog), Git's Geri goes back once there is somewhere to go.
fn the_menu_bar_runs_the_shell() {
    use kompoz::ui::input::{KeyEvent, KeyEventType};
    use kompoz::ui::window::{
        FrameWindowScope, KeyShortcut, KompozWindow, MenuItemKind, WindowProperties, WindowRequest, WindowState,
    };
    use std::rc::Rc;
    let request = Rc::new(WindowRequest::new(
        WindowProperties { title: showcase::TITLE.into(), ..WindowProperties::default() },
        WindowState::default(),
        Rc::new(|| {}),
        Rc::new(|_: &FrameWindowScope| {}),
        Default::default(),
    ));
    let r = request.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || showcase::ShowcaseWindow(FrameWindowScope::new(KompozWindow::new(&r)))),
        IntSize::new(440, 872),
    );
    rule.wait_for_idle();
    let menus = request.menu_bar_menus().expect("the window's menu bar");
    let texts: Vec<&str> = menus.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["Dosya", "Görünüm", "Git"]);
    let go: Vec<&str> = menus[2].items.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(go, ["Ana sayfa", "Liste", "Bileşenler", "Material", "", "Geri"]);
    assert_eq!(menus[2].items[0].kind, MenuItemKind::RadioButton { selected: true });
    assert_eq!(
        menus[2].items[2].shortcut,
        Some(KeyShortcut { key: Key::Three, ctrl: true, meta: false, alt: false, shift: false })
    );
    assert!(!menus[2].items[5].enabled, "nowhere to go back to yet");
    assert_eq!(menus[1].items[0].kind, MenuItemKind::Checkbox { checked: false });
    // Git › Liste, by where it is.
    assert!(request.click_menu_bar_item(&[2, 1]));
    rule.wait_for_idle();
    rule.on_node_with_text("Aşağı çekip yenileyin (PullToRefreshBox)").assert_exists();
    assert_eq!(request.menu_bar_menus().unwrap()[2].items[1].kind, MenuItemKind::RadioButton { selected: true });
    // Ctrl+3: the components.
    let ctrl_3 = KeyEvent::new(Key::Three, KeyEventType::KeyDown, KeyModifiers::Ctrl);
    assert!(request.menu_bar_key(&ctrl_3, true));
    rule.wait_for_idle();
    rule.on_node_with_text("StateFlow · collectAsState · viewModel()").assert_exists();
    // Görünüm › Koyu tema ticks itself.
    assert!(request.click_menu_bar_item(&[1, 0]));
    rule.wait_for_idle();
    assert_eq!(request.menu_bar_menus().unwrap()[1].items[0].kind, MenuItemKind::Checkbox { checked: true });
    // F1: the about dialog.
    let f1 = KeyEvent::new(Key::F1, KeyEventType::KeyDown, KeyModifiers::default());
    assert!(request.menu_bar_key(&f1, true));
    rule.wait_for_idle();
    rule.on_node_with_text("Tamam").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("Tamam").assert_does_not_exist();
}

/// The showcase's program, headless, through every config's screens: no validation errors (the layers on), and the
/// pictures its approved ones outside the listed regions.
fn it_draws_as_its_references() {
    let binary = Path::new(env!("CARGO_BIN_EXE_showcase"));
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("showcase-shots");
    let reference = shots::reference_dir();
    let regions = shots::read_regions(&reference.join("regions.txt")).expect("the regions");
    let mut comparisons = Vec::new();
    for config in Config::all() {
        let dir = out.join(config.name());
        shots::shoot(binary, config, &dir).unwrap_or_else(|e| panic!("{e}"));
        let parts = shots::run_parts(&dir, config, APP_TOP).expect("its pictures");
        comparisons.extend(shots::compare(config, &parts, &reference, &regions, &dir));
    }
    let report = shots::report(&comparisons);
    assert!(
        shots::all_match(&comparisons),
        "the shots differ from the showcase's references (in {}):\n{report}",
        out.display()
    );
}

/// The components screen flung up and down at random, its list's next items composed a piece at a time in pauses of
/// random lengths between the frames: nothing panics, and what is kept of a frame is what drawing it all gives (the
/// rule's keep check). `SEED=<n>` runs eight long ones from that seed.
fn random_flings_break_nothing() {
    let seed: Option<u64> = std::env::var("SEED").ok().and_then(|s| s.parse().ok());
    let (seeds, flings) = seed.map_or((2..3, 120), |s| (s..s + 8, 400));
    for seed in seeds {
        println!("seed {seed}");
        let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut random = move |below: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 8) % below
        };
        let rule = KompozTestRule::new(showcase::ShowcaseOnPhone);
        rule.host().open_deep_link("kompoz://components");
        rule.wait_for_idle();
        rule.main_clock().set_auto_advance(false);
        for i in 0..flings {
            let mostly_down = (i / 60) % 2 == 0;
            let down = (random(10) < 7) == mostly_down;
            let length = 150.0 + random(450) as f32;
            let (from, to) = if down { (690.0, 690.0 - length) } else { (110.0, 110.0 + length) };
            let millis = 30 + random(120) as i64;
            // (at the edge: beside the sections' own sliders and lists)
            let (from, to) = (Offset::new(392.0, from), Offset::new(392.0, to));
            rule.on_root().perform_touch_input(|s| s.swipe_with(from, to, millis));
            for _ in 0..random(60) {
                rule.main_clock().advance_time_by_frame();
                rule.host().idle(random(6_000_000) as i64);
            }
        }
    }
}

/// The vertical scroll (value, max) of the scrollable node holding `text`.
fn page_scroll(rule: &KompozTestRule, text: &str) -> (f32, f32) {
    use kompoz::test::{has_any_descendant, has_scroll_action, has_text};
    use kompoz::ui::semantics::SemanticsProperties;
    let node = rule
        .on_node_with(has_scroll_action().and(has_any_descendant(has_text(text, false, false))), true)
        .fetch_semantics_node();
    let range = node.config().get(SemanticsProperties::VerticalScrollAxisRange).expect("a vertical scroll");
    ((range.value)(), (range.max_value)())
}

/// The user's Windows test, in a narrow window (400 × 900, the showcase's phone layout): the home screen scrolled
/// down to its end by the wheel, a notch at a time at a hand's pace, and back up to its start. The app bar scrolls
/// away, and the page, a little taller than its room, fitted once it had: the page could scroll neither way, so the
/// wheel's turns went nowhere and the bar never came back (the page stuck).
fn the_wheel_scrolls_the_home_screen_down_and_back() {
    for size in [IntSize::new(400, 800), IntSize::new(400, 900)] {
        let rule = KompozTestRule::with_viewport(showcase::ShowcaseOnPhone, size);
        rule.wait_for_idle();
        let p = Offset::new(205.0, 300.0);
        rule.host().pointer_move(p, -1, 0);
        let (_, max) = page_scroll(&rule, HOME);
        let bar = rule.on_node_with_content_description("Menü").get_bounds_in_root();
        assert!(max > 0.0, "{size:?}: the home screen scrolls ({max})");
        for _ in 0..30 {
            rule.host().scroll(p, Offset::new(0.0, 1.0));
            rule.advance_time_by(40);
        }
        rule.wait_for_idle();
        let (value, end) = page_scroll(&rule, HOME);
        assert_eq!(value, end, "{size:?}: at its end");
        for _ in 0..30 {
            rule.host().scroll(p, Offset::new(0.0, -1.0));
            rule.advance_time_by(40);
        }
        rule.wait_for_idle();
        assert_eq!(page_scroll(&rule, HOME), (0.0, max), "{size:?}: back at its start, the bar back");
        assert_eq!(rule.on_node_with_content_description("Menü").get_bounds_in_root(), bar, "{size:?}");
    }
}

/// The user's Windows test, in a narrow window (the showcase's phone layout, its screens in a ModalNavigationDrawer's
/// content): the components screen's mouse scrolling section's LazyRow dragged by the mouse, a pixel at a time,
/// scrolls; the drawer (which took the drag at its first pixel) stays shut.
fn a_mouse_drags_the_mouse_scrolling_row_not_the_drawer() {
    let rule = KompozTestRule::with_viewport(showcase::ShowcaseOnPhone, IntSize::new(400, 800));
    rule.host().open_deep_link("kompoz://components");
    rule.wait_for_idle();
    {
        // (the screen's row of chips, one for each group: the mouse scrolling one's jumps to it)
        use kompoz::test::{SemanticsMatcher, has_scroll_action, has_text};
        use kompoz::ui::semantics::SemanticsProperties;
        let chips = SemanticsMatcher::new("the screen's chips", |n| {
            n.config().contains(SemanticsProperties::HorizontalScrollAxisRange) && n.bounds_in_root().width() == 400.0
        });
        rule.on_node_with(has_scroll_action().and(chips), false).perform_scroll_to_node(has_text(
            "Fareyle kaydırma",
            false,
            false,
        ));
        rule.on_node_with_text("Fareyle kaydırma").perform_click();
    }
    rule.wait_for_idle();
    let card = rule.on_node_with_text("Kart 2").get_bounds_in_root();
    let (from, to) = (Offset::new(card.right - 4.0, card.center().y), Offset::new(card.right - 154.0, card.center().y));
    let h = rule.host();
    h.pointer_move(from, -1, 0);
    h.pointer_down(from, -1, 0, PointerType::Mouse);
    for i in 1..=150 {
        h.pointer_move(Offset::new(from.x - i as f32, from.y), -1, 0);
        if i % 3 == 0 {
            rule.advance_frame();
        }
    }
    rule.advance_time_by(200);
    h.pointer_up(to, -1, 0);
    rule.wait_for_idle();
    let moved = card.left - rule.on_node_with_text("Kart 2").get_unclipped_bounds_in_root().left;
    assert!(moved > 140.0, "the row scrolled by {moved}");
    rule.on_node_with_text("Hakkında").assert_is_not_displayed();
    rule.on_node_with_text("Henüz tıklanmadı").assert_exists();
}

/// What the showcase's `SmoothScaling` asks of its window (px, by owner).
#[derive(Default)]
struct MinSizes(std::cell::RefCell<std::collections::BTreeMap<u64, IntSize>>);

impl kompoz::ui::platform::PlatformCallbacks for MinSizes {
    fn set_content_min_size(&self, owner: u64, size: Option<IntSize>) {
        let mut sizes = self.0.borrow_mut();
        match size {
            Some(size) => sizes.insert(owner, size),
            None => sizes.remove(&owner),
        };
    }
}

impl MinSizes {
    fn largest(&self) -> Option<IntSize> {
        let sizes = self.0.borrow();
        sizes.values().copied().reduce(|a, b| IntSize::new(a.width.max(b.width), a.height.max(b.height)))
    }
}

/// The home screen finds its window's least size by itself (stage 19, WP-N2: the user's screenshot of the showcase
/// on Windows at scale 1, "Pencere: Compact × Medium (565 × 841 dp)"): as narrow as its widest label allows, as
/// short as what the window shows besides its cards needs — the cards scroll, under the "Bildir" button too (stage
/// 20, Raf's finding: what is in a scroller needs none of its height) —, which is the modal drawer's sheet (its title
/// and five items, whole when it opens; the top bar, the bottom bar and the button need less); the same from a wide
/// window (a rail then), whose least size is worked out for the bar (the bar's room counted in the navigation suite,
/// not added to the drawer beside it: with the rail it was 413 dp).
///
/// The numbers are the fonts': the test rule measures text in its own fonts (kompoz-text's fake backend, the same on
/// every system), which give 445 × 349, checked within 4 dp. The width is the to-do card's field and button: the
/// text field's least width (280 dp), 8 dp, "Ekle" (77 dp), the card's and the screen's padding (2 × 40 dp) — the
/// widest whole label is narrower. Windows' Segoe UI gave the screenshot's 565 dp while the media line (83
/// characters, 437 dp on one line in Segoe UI, under 75 of its "0") passed for a label kept whole; since a label
/// kept whole is at most 75 characters (4b422b59) it is a paragraph in any fonts, wrapping in the info card as in the
/// test fonts, and Windows gives 445 too (the Windows test, windows.rs, in the system's fonts). What holds in any
/// fonts is checked at the size found — the cards' labels on one line, the last card reached by scrolling, the bar
/// of four tabs at the bottom, the drawer's last item whole.
fn the_home_screen_finds_its_least_window() {
    use kompoz::ui::media_query::{MediaInfo, PointerPrecision, ViewingDistance};
    let rule = KompozTestRule::empty_with_viewport(IntSize::new(1280, 900));
    let sizes = std::rc::Rc::new(MinSizes::default());
    rule.host().set_callbacks(sizes.clone());
    // (as the user's Windows PC tells it: a mouse, a keyboard, no microphone, no camera)
    rule.host().set_media_info(MediaInfo {
        pointer_precision: PointerPrecision::Fine,
        physical_keyboard: true,
        has_microphone: false,
        has_camera: false,
        viewing_distance: ViewingDistance::Near,
        ..MediaInfo::default()
    });
    rule.set_content(showcase::ShowcaseOnPhone);
    rule.wait_for_idle();
    let title = "Rust ile Compose tarzı arayüz";
    let line = rule.on_node_with_text(title).get_unclipped_bounds_in_root().height();
    // From a wide window (a rail at the start): the bar's least size.
    let wide = sizes.largest().expect("a least size");
    rule.host().set_viewport_size(IntSize::new(565, 841));
    rule.wait_for_idle();
    rule.on_node_with_text("Pencere: Compact × Medium (565 × 841 dp)").assert_exists();
    let found = sizes.largest().expect("a least size");
    // (the same in either form: the bar's)
    assert_eq!(found, wide, "the least size is the bar's in either form");
    println!("the home screen's least window: {found:?} (dp: the headless density is 1)");
    // (the test rule's fonts, the same on every system: Windows' own give the same width, windows.rs)
    assert!(
        (found.width - 445).abs() <= 4 && (found.height - 349).abs() <= 4,
        "{found:?}, not near the test fonts' 445 × 349"
    );
    // At the size found: the labels on one line, the last card reached by scrolling, the bar of four along the bottom.
    rule.host().set_viewport_size(found);
    rule.wait_for_idle();
    assert_eq!(rule.on_node_with_text(title).get_unclipped_bounds_in_root().height(), line);
    // The height is the drawer's: opened at the size found, its sheet shows its last item whole, at the bottom — what
    // the bars and the button around the cards need is less.
    rule.on_node_with_content_description("Menü").perform_click();
    rule.wait_for_idle();
    let about = rule.on_node_with_text("Hakkında").get_unclipped_bounds_in_root();
    assert!((0.0..=4.0).contains(&(found.height as f32 - about.bottom)), "the drawer's last item: {about:?}");
    // (closed by a click on the scrim beside its sheet)
    let scrim = Offset::new(found.width as f32 - 8.0, found.height as f32 / 2.0);
    rule.host().pointer_down(scrim, -1, 0, PointerType::Mouse);
    rule.host().pointer_up(scrim, -1, 0);
    rule.wait_for_idle();
    rule.on_node_with_text("Hakkında").assert_is_not_displayed();
    rule.on_node_with_text("Android'de çalıştır").perform_scroll_to();
    rule.wait_for_idle();
    rule.on_node_with_text("Android'de çalıştır").assert_is_displayed();
    for tab in ["Ana sayfa", "Liste", "Bileşenler", "Material"] {
        // (a tab's label in the bar; "Ana sayfa" is the top bar's title too)
        let all = rule.on_all_nodes_with_text(tab).fetch_semantics_nodes();
        let bottom = all.iter().map(|n| n.bounds_in_root()).map(|b| b.top).fold(f32::MIN, f32::max);
        assert!(bottom > found.height as f32 - 80.0, "{tab} not in the bar: {bottom}");
    }
    // A window under it asks the same (a desktop grows the window to it; the headless one stays).
    rule.host().set_viewport_size(IntSize::new(400, 700));
    rule.wait_for_idle();
    assert_eq!(sizes.largest(), Some(found));
}

fn main() {
    kompoz::runtime::set_ui_thread();
    let mut tests: Vec<(&str, fn())> = vec![
        ("every_section_composes", every_section_composes),
        ("every_component_section_composes", every_component_section_composes),
        ("the_shell_opens_its_tabs", the_shell_opens_its_tabs),
        ("the_menu_bar_runs_the_shell", the_menu_bar_runs_the_shell),
        ("the_map_button_opens_the_places_screen", the_map_button_opens_the_places_screen),
        ("deep_links_open_their_screens", deep_links_open_their_screens),
        ("picture_in_picture_shows_the_video_alone", picture_in_picture_shows_the_video_alone),
        ("picture_in_picture_without_a_video_shows_a_card", picture_in_picture_without_a_video_shows_a_card),
        ("closing_picture_in_picture_pauses_the_video", closing_picture_in_picture_pauses_the_video),
        ("the_keyboard_leaves_no_band_above_it", the_keyboard_leaves_no_band_above_it),
        ("random_flings_break_nothing", random_flings_break_nothing),
        ("the_wheel_scrolls_the_home_screen_down_and_back", the_wheel_scrolls_the_home_screen_down_and_back),
        ("a_mouse_drags_the_mouse_scrolling_row_not_the_drawer", a_mouse_drags_the_mouse_scrolling_row_not_the_drawer),
        ("the_home_screen_finds_its_least_window", the_home_screen_finds_its_least_window),
    ];
    let required = std::env::var_os("KOMPOZ_GPU_REQUIRED").is_some_and(|v| v == "1");
    match device::create(NATIVE_BACKEND, Surface::default()) {
        Ok(d) => {
            println!("device: {}", d.device_name());
            tests.push(("it_draws_as_its_references", it_draws_as_its_references));
        }
        Err(why) if required => panic!("no GPU device (KOMPOZ_GPU_REQUIRED=1): {why}"),
        Err(why) => println!("skipped it_draws_as_its_references: {why}"),
    }
    // (Every screen drawn on the GPU and compared: 7 minutes on CI's Windows runner, whose GPU is software.)
    kompoz_test_runner::Runner::new()
        .deadline_of("it_draws_as_its_references", std::time::Duration::from_secs(1200))
        .run(&tests)
        .exit_if_failed();
}
