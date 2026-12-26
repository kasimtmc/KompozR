# KompozR'ın bileşenleri

<!-- Written by `cargo xtask components-list` from the API index: don't edit by hand. -->

KompozR'ın bütün oluşturulabilir işlevleri, değiştiricileri ve durum işlevleri; Compose'daki gibi gruplanmış, paket ve modüle göre. Adlar Kotlin'deki gibi, Compose'un belgelerinde yazıldığı gibidir; Rust'ta işlev adı aynıdır, parametre, yöntem ve değiştirici adları ise alt çizgilidir (`fillMaxSize` → `fill_max_size`). Bu dosyayı `cargo xtask components-list` API dizininden yazar (sürekli tümleştirme denetler), yani paketlerde ne varsa odur. English: [components.md](components.md).

Toplam: 349 oluşturulabilirler, 257 değiştiriciler, 185 durum ve etkiler.

## runtime

### kompoz-runtime — karşılığı androidx.compose.runtime (+ runtime-saveable, runtime-retain)

**Oluşturulabilirler**

- *context*: `ReusableContent`, `ReusableContentHost`
- *local*: `KompozitionLocalProvider`, `KompozitionLocalProviderContext`
- *remember*: `DisposableEffect`, `SideEffect`
- *retain*: `LocalRetainedValuesStoreProvider`, `RetainedEffect`
- *saveable*: `ProvideSaveableStateRegistry`

### kompoz-coroutines — karşılığı kotlinx.coroutines (Flow, Job, delay)

**Oluşturulabilirler**

- *compose*: `LaunchedEffect`

**Durum ve etkiler**

- *compose*: `produceState`

## ui

### kompoz-ui — karşılığı androidx.compose.ui

**Oluşturulabilirler**

- *back*: `BackHandler`, `PredictiveBackHandler`
- *clipboard_watch*: `ClipboardChangedEffect`
- *draw*: `Group`, `Path`, `RenderVectorGroup`
- *layout*: `Layout`, `LookaheadScope`, `MultiMeasureLayout`, `SubcomposeLayout`
- *platform_text_input*: `InterceptPlatformTextInput`
- *single_instance*: `SecondInstanceHandler`
- *window*: `Dialog`, `FullscreenEffect`, `Popup`, `Window`

**Değiştiriciler**

- *activity_window*: `hideSystemBars`, `pictureInPictureSourceRectHint`, `screenBrightness`, `screenOrientation`, `windowColorMode`
- *draw*: `alpha`, `blur`, `blurSpecWith`, `blurXy`, `blurXyWith`, `clip`, `clipToBounds`, `drawBehind`, `drawWithCache`, `drawWithContent`, `dropShadow`, `graphicsLayer`, `graphicsLayerWith`, `innerShadow`, `paint`, `paintWith`, `recomposeHighlighter`, `rotate`, `scale`, `scaleXy`, `shadow`, `shadowWith`
- *focus*: `focusProperties`, `focusRequester`, `focusRestorer`, `focusRestorerWith`, `focusTarget`, `onFocusChanged`, `onFocusEvent`
- *input*: `nestedScroll`, `onInterceptKeyBeforeSoftKeyboard`, `onKeyEvent`, `onPointerEvent`, `onPreInterceptKeyBeforeSoftKeyboard`, `onPreRotaryScrollEvent`, `onPreviewKeyEvent`, `onRotaryScrollEvent`, `pointerHoverIcon`, `pointerInput`, `stylusHoverIcon`
- *layout*: `approachLayout`, `layout`, `layoutBounds`, `layoutId`, `onDrawnOverChanged`, `onFirstVisible`, `onFirstVisibleWith`, `onGloballyPositioned`, `onLayoutRectChanged`, `onLayoutRectChangedWith`, `onOcclusionsChanged`, `onPlaced`, `onSizeChanged`, `onVisibilityChanged`, `onVisibilityChangedWith`, `zIndex`
- *modifier*: `all`, `any`, `elements`, `foldIn`, `foldOut`, `isEmpty`, `then`, `thenElement`
- *platform*: `keepScreenOn`, `preferredFrameRate`, `secureWindow`, `sensitiveContent`, `systemGestureExclusion`, `systemGestureExclusionWith`
- *semantics*: `clearAndSetSemantics`, `semantics`, `semanticsWith`, `testTag`

**Durum ve etkiler**

- *draw*: `rememberGraphicsLayer`, `rememberVectorPainter`
- *media_query*: `derivedMediaQuery`
- *permissions*: `rememberMultiplePermissionsState`, `rememberPermissionState`
- *text*: `rememberTextMeasurer`
- *window*: `rememberComponentRectPositionProvider`, `rememberCursorPositionProvider`, `rememberPopupPositionProviderAtPosition`, `rememberWindowState`

## foundation

### kompoz-foundation — karşılığı androidx.compose.foundation

**Oluşturulabilirler**

- *basic_tooltip*: `BasicTooltipBox`
- *canvas*: `Canvas`
- *context_menu*: `ContextMenuArea`, `ContextMenuDataProvider`
- *external_surface*: `AndroidEmbeddedExternalSurface`, `AndroidExternalSurface`
- *image*: `Image`
- *layout*: `Box`, `BoxWithConstraints`, `Column`, `ContextualFlowColumn`, `ContextualFlowRow`, `FlexBox`, `FlowColumn`, `FlowRow`, `Grid`, `Row`, `Spacer`
- *lazy*: `LazyColumn`, `LazyHorizontalGrid`, `LazyHorizontalStaggeredGrid`, `LazyLayout`, `LazyLayoutPinnableItem`, `LazyRow`, `LazyVerticalGrid`, `LazyVerticalStaggeredGrid`
- *pager*: `HorizontalPager`, `VerticalPager`
- *scrollbar*: `HorizontalScrollbar`, `VerticalScrollbar`
- *text*: `BasicSecureTextField`, `BasicText`, `BasicTextField`, `CursorHandle`, `DisableSelection`, `HandlePopup`, `SelectionContainer`, `SelectionContainerWithSelection`, `SelectionContainerWithState`, `SelectionHandle`, `SelectionHandleIcon`, `SimpleLayout`, `SmoothText`, `TextContextMenuArea`
- *tooltip_area*: `BoxWithTooltip`, `TooltipArea`

**Değiştiriciler**

- *background*: `background`, `backgroundBrushWith`, `backgroundWith`
- *basic_marquee*: `basicMarquee`
- *border*: `border`, `borderBrush`, `borderStrokeWith`, `borderWith`
- *clickable*: `clickable`, `clickableIndicationWith`, `clickableWith`, `combinedClickable`, `combinedClickableIndication`, `combinedClickableIndicationWith`, `combinedClickableWith`
- *clip_scrollable_container*: `clipScrollableContainer`
- *content*: `contentReceiver`
- *context_menu*: `contextMenuOpenDetector`, `contextMenuOpenDetectorWith`
- *draganddrop*: `dragAndDropSource`, `dragAndDropTarget`
- *focusable*: `focusGroup`, `focusable`, `focusableWith`
- *focused_bounds*: `onFocusedBoundsChanged`
- *gestures*: `anchoredDraggable`, `desktopScrollType`, `draggable`, `draggable2D`, `onDrag`, `onDragWith`, `scrollable`, `scrollable2D`, `transformable`
- *hoverable*: `hoverable`, `hoverableWith`
- *indication*: `indication`
- *layout*: `absoluteOffset`, `absoluteOffsetWith`, `absolutePadding`, `absolutePaddingWith`, `align`, `alignBy`, `alignByBaseline`, `aspectRatio`, `aspectRatioWith`, `captionBarPadding`, `consumeWindowInsets`, `defaultMinSize`, `defaultMinSizeWith`, `displayCutoutPadding`, `fillMaxColumnWidth`, `fillMaxHeight`, `fillMaxHeightWith`, `fillMaxRowHeight`, `fillMaxSize`, `fillMaxSizeWith`, `fillMaxWidth`, `fillMaxWidthWith`, `flex`, `gridItem`, `gridItemAreaWith`, `gridItemRangesWith`, `gridItemWith`, `height`, `heightIn`, `heightInWith`, `imePadding`, `mandatorySystemGesturesPadding`, `matchParentSize`, `navigationBarsPadding`, `offset`, `offsetWith`, `onConsumedWindowInsetsChanged`, `padding`, `paddingFrom`, `paddingFromBaseline`, `paddingFromBaselineSp`, `paddingFromBaselineSpWith`, `paddingFromBaselineWith`, `paddingFromSp`, `paddingFromSpWith`, `paddingFromWith`, `paddingHvWith`, `paddingSidesWith`, `recalculateWindowInsets`, `requiredHeight`, `requiredHeightIn`, `requiredHeightInWith`, `requiredSize`, `requiredSizeIn`, `requiredSizeInWith`, `requiredWidth`, `requiredWidthIn`, `requiredWidthInWith`, `safeContentPadding`, `safeDrawingPadding`, `safeGesturesPadding`, `size`, `sizeIn`, `sizeInWith`, `statusBarsPadding`, `systemBarsPadding`, `systemGesturesPadding`, `waterfallPadding`, `weight`, `weightWith`, `width`, `widthIn`, `widthInWith`, `windowInsetsBottomHeight`, `windowInsetsEndWidth`, `windowInsetsPadding`, `windowInsetsStartWidth`, `windowInsetsTopHeight`, `wrapContentHeight`, `wrapContentHeightWith`, `wrapContentSize`, `wrapContentSizeWith`, `wrapContentWidth`, `wrapContentWidthWith`
- *lazy*: `animateItem`, `fillParentMaxHeight`, `fillParentMaxSize`, `fillParentMaxWidth`
- *magnifier*: `magnifier`, `magnifierWith`
- *on_click*: `onClick`, `onClickWith`
- *overscroll*: `overscroll`
- *progress_semantics*: `progressSemantics`, `progressSemanticsIndeterminate`, `progressSemanticsWith`
- *relocation*: `bringIntoViewRequester`, `bringIntoViewResponder`
- *scroll*: `horizontalScroll`, `verticalScroll`
- *scrollable_area*: `scrollableArea`
- *selection*: `selectable`, `selectableGroup`, `selectableIndicationWith`, `selectableWith`, `toggleable`, `toggleableIndicationWith`, `toggleableWith`, `triStateToggleable`, `triStateToggleableIndicationWith`, `triStateToggleableWith`
- *style*: `styleable`, `styleableWith`

**Durum ve etkiler**

- *basic_tooltip*: `rememberBasicTooltipState`
- *gestures*: `rememberDraggable2DState`, `rememberDraggableState`, `rememberScrollable2DState`, `rememberScrollableState`, `rememberSnapFlingBehavior`, `rememberTransformableState`
- *lazy*: `rememberLazyGridState`, `rememberLazyListState`, `rememberLazyStaggeredGridState`
- *overscroll*: `rememberOverscrollEffect`
- *overscroll_android*: `rememberPlatformOverscrollFactory`
- *pager*: `rememberPagerState`
- *scroll*: `rememberScrollState`
- *scrollbar*: `rememberOldScrollbarAdapter`, `rememberScrollbarAdapter`
- *style*: `rememberUpdatedStyleState`
- *text*: `rememberSelectionState`, `rememberTextFieldHorizontalScrollState`, `rememberTextFieldScrollState`, `rememberTextFieldState`, `rememberTextFieldVerticalScrollState`

## animation

### kompoz-animation — karşılığı androidx.compose.animation, animation-core

**Oluşturulabilirler**

- *animated_content*: `AnimatedContent`
- *animated_visibility*: `AnimatedVisibility`, `ColumnScope.AnimatedVisibility`, `RowScope.AnimatedVisibility`
- *crossfade*: `Crossfade`
- *lookahead_debug*: `CustomizedLookaheadAnimationVisualDebugging`, `LookaheadAnimationVisualDebugging`
- *shared_transition*: `SharedTransitionLayout`, `SharedTransitionScope`

**Değiştiriciler**

- *bounds*: `animateBounds`
- *content_size*: `animateContentHeight`, `animateContentSize`

**Durum ve etkiler**

- *animate_as_state*: `animateColorAsState`, `animateDpAsState`, `animateFloatAsState`, `animateIntAsState`, `animateIntOffsetAsState`, `animateIntSizeAsState`, `animateOffsetAsState`, `animateRectAsState`, `animateSizeAsState`, `animateValueAsState`
- *infinite_transition*: `rememberInfiniteTransition`
- *spline_decay*: `defaultDecayAnimationSpec`, `rememberSplineBasedDecay`
- *transition*: `rememberTransition`, `updateTransition`

### kompoz-animation-graphics — karşılığı androidx.compose.animation.graphics

**Oluşturulabilirler**

- *res*: `AnimatedImageVector.animatedVectorResource`

**Durum ve etkiler**

- *res*: `rememberAnimatedVectorPainter`

## material3

### kompoz-material3 — karşılığı androidx.compose.material3

**Oluşturulabilirler**

- *alert_dialog*: `AlertDialog`, `BasicAlertDialog`
- *app_bar*: `CenterAlignedTopAppBar`, `LargeFlexibleTopAppBar`, `LargeTopAppBar`, `MediumFlexibleTopAppBar`, `MediumTopAppBar`, `TopAppBar`, `TwoRowsTopAppBar`
- *app_bar_column*: `AppBarColumn`
- *app_bar_dsl*: `AppBarOverflowIndicator`
- *app_bar_row*: `AppBarRow`
- *badge*: `Badge`, `BadgedBox`
- *bottom_app_bar*: `BottomAppBar`, `FlexibleBottomAppBar`
- *bottom_sheet_scaffold*: `BottomSheetScaffold`
- *button*: `Button`, `ElevatedButton`, `FilledTonalButton`, `OutlinedButton`, `TextButton`
- *button_group*: `ButtonGroup`
- *card*: `Card`, `ElevatedCard`, `OutlinedCard`
- *carousel*: `HorizontalCenteredHeroCarousel`, `HorizontalMultiBrowseCarousel`, `HorizontalUncontainedCarousel`
- *checkbox*: `Checkbox`, `TriStateCheckbox`
- *chip*: `AssistChip`, `AssistChipWithChipBorder`, `AssistChipWithoutArrangement`, `ElevatedAssistChip`, `ElevatedAssistChipWithChipBorder`, `ElevatedAssistChipWithoutArrangement`, `ElevatedFilterChip`, `ElevatedFilterChipWithoutArrangement`, `ElevatedSuggestionChip`, `ElevatedSuggestionChipWithChipBorder`, `ElevatedSuggestionChipWithoutArrangement`, `FilterChip`, `FilterChipWithoutArrangement`, `InputChip`, `InputChipWithoutArrangement`, `SuggestionChip`, `SuggestionChipWithChipBorder`, `SuggestionChipWithoutArrangement`
- *date_picker*: `DatePicker`
- *date_picker_dialog*: `DatePickerDialog`
- *date_range_picker*: `DateRangePicker`
- *divider*: `Divider`, `HorizontalDivider`, `VerticalDivider`
- *drag_handle*: `VerticalDragHandle`
- *exposed_dropdown_menu*: `ExposedDropdownMenuBox`
- *floating_action_button*: `ExtendedFloatingActionButton`, `FloatingActionButton`, `LargeExtendedFloatingActionButton`, `LargeFloatingActionButton`, `MediumExtendedFloatingActionButton`, `MediumFloatingActionButton`, `SmallExtendedFloatingActionButton`, `SmallFloatingActionButton`
- *floating_action_button_menu*: `FloatingActionButtonMenu`, `ToggleFloatingActionButton`
- *floating_toolbar*: `HorizontalFloatingToolbar`, `VerticalFloatingToolbar`
- *icon*: `Icon`
- *icon_button*: `FilledIconButton`, `FilledIconToggleButton`, `FilledTonalIconButton`, `FilledTonalIconToggleButton`, `IconButton`, `IconToggleButton`, `OutlinedIconButton`, `OutlinedIconToggleButton`
- *label*: `Label`
- *list_item*: `ListItem`, `SegmentedListItem`
- *loading_indicator*: `ContainedLoadingIndicator`, `LoadingIndicator`
- *material_theme*: `MaterialExpressiveTheme`, `MaterialTheme`
- *menu*: `CheckableDropdownMenuItem`, `DropdownMenuGroup`, `DropdownMenuItem`, `DropdownMenuPopup`, `SelectableDropdownMenuItem`
- *menu_desktop*: `DropdownMenu`, `DropdownMenuItem`
- *modal_bottom_sheet*: `ModalBottomSheet`
- *navigation_bar*: `NavigationBar`, `RowScope.NavigationBarItem`
- *navigation_drawer*: `DismissibleDrawerSheet`, `DismissibleNavigationDrawer`, `ModalDrawerSheet`, `ModalNavigationDrawer`, `NavigationDrawerItem`, `PermanentDrawerSheet`, `PermanentNavigationDrawer`
- *navigation_rail*: `NavigationRail`, `NavigationRailItem`
- *number_field*: `NumberField`, `OutlinedNumberField`
- *otp_field*: `OtpField`
- *outlined_text_field*: `OutlinedTextField`
- *progress_indicator*: `CircularProgressIndicator`, `LinearProgressIndicator`
- *pulltorefresh*: `PullToRefreshBox`
- *radio_button*: `RadioButton`
- *scaffold*: `Scaffold`
- *scrim*: `Scrim`
- *scroll_field*: `ScrollField`
- *search_bar*: `AppBarWithSearch`, `DockedSearchBar`, `ExpandedDockedSearchBar`, `ExpandedDockedSearchBarWithGap`, `ExpandedFullScreenContainedSearchBar`, `ExpandedFullScreenSearchBar`, `SearchBar`, `TopSearchBar`
- *secure_text_field*: `OutlinedSecureTextField`, `SecureTextField`
- *segmented_button*: `MultiChoiceSegmentedButtonRow`, `SingleChoiceSegmentedButtonRow`
- *sheet_defaults*: `BottomSheet`
- *short_navigation_bar*: `ShortNavigationBar`, `ShortNavigationBarItem`
- *slider*: `RangeSlider`, `Slider`, `VerticalSlider`
- *snackbar*: `Snackbar`
- *snackbar_host*: `SnackbarHost`
- *split_button*: `SplitButtonLayout`
- *surface*: `Surface`
- *swipe_to_dismiss_box*: `SwipeToDismissBox`
- *switch*: `Switch`
- *tab*: `LeadingIconTab`, `Tab`
- *tab_row*: `PrimaryScrollableTabRow`, `PrimaryTabRow`, `ScrollableTabRow`, `SecondaryScrollableTabRow`, `SecondaryTabRow`, `TabRow`
- *text*: `ProvideTextStyle`, `Text`
- *text_field*: `TextField`
- *time_picker*: `TimeInput`, `TimePicker`, `TimeScroll`
- *time_picker_dialog*: `TimePickerDialog`, `VibrantTimePickerDialog`
- *toggle_button*: `ElevatedToggleButton`, `FilledTonalToggleButton`, `OutlinedToggleButton`, `ToggleButton`
- *tooltip*: `TooltipBox`
- *wavy_progress_indicator*: `CircularWavyProgressIndicator`, `LinearWavyProgressIndicator`
- *wide_navigation_rail*: `ModalWideNavigationRail`, `WideNavigationRail`, `WideNavigationRailItem`

**Değiştiriciler**

- *carousel*: `carouselParallaxScrollEffect`
- *floating_action_button*: `animateFloatingActionButton`, `animateFloatingActionButtonWith`
- *floating_action_button_menu*: `animateIcon`
- *floating_toolbar*: `floatingToolbarVerticalNestedScroll`
- *horizontal_center_optically*: `horizontalCenterOptically`, `horizontalCenterOpticallyOfWith`, `horizontalCenterOpticallyWith`
- *interactive_component_size*: `minimumInteractiveComponentSize`
- *pulltorefresh*: `pullToRefresh`
- *scrollbar*: `nonInteractiveScrollbar`
- *text_field*: `indicatorLine`, `indicatorLineWith`

**Durum ve etkiler**

- *bottom_app_bar*: `rememberBottomAppBarState`
- *bottom_sheet_scaffold*: `rememberBottomSheetScaffoldState`, `rememberStandardBottomSheetState`
- *carousel*: `rememberCarouselState`
- *date_picker*: `rememberDatePickerState`
- *date_picker_java_time*: `rememberDatePickerState`, `rememberDateRangePickerState`
- *date_range_picker*: `rememberDateRangePickerState`
- *floating_toolbar*: `rememberFloatingToolbarState`
- *modal_bottom_sheet*: `rememberModalBottomSheetState`
- *navigation_drawer*: `rememberDrawerState`
- *pulltorefresh*: `rememberPullToRefreshState`
- *scroll_field*: `rememberScrollFieldState`
- *search_bar*: `rememberContainedSearchBarState`, `rememberSearchBarScrollState`, `rememberSearchBarState`, `rememberSearchBarWithGapState`
- *sheet_defaults*: `rememberBottomSheetState`
- *slider*: `rememberRangeSliderState`, `rememberSliderState`
- *swipe_to_dismiss_box*: `rememberSwipeToDismissBoxState`
- *time_picker*: `rememberTimePickerState`
- *tooltip*: `rememberTooltipState`
- *top_app_bar_defaults*: `rememberTopAppBarState`
- *wide_navigation_rail_state*: `rememberWideNavigationRailState`
- *window_size_class*: `calculateWindowSizeClass`

## adaptive

### kompoz-material3-adaptive — karşılığı androidx.compose.material3.adaptive

**Oluşturulabilirler**

- *layout*: `LevitatedPaneScrim`, `ListDetailPaneScaffold`, `SupportingPaneScaffold`
- *navigation*: `NavigableListDetailPaneScaffold`, `NavigableSupportingPaneScaffold`, `ThreePaneScaffoldPredictiveBackHandler`

**Durum ve etkiler**

- *layout*: `rememberDragToResizeState`, `rememberPaneExpansionState`
- *navigation*: `rememberListDetailPaneScaffoldNavigator`, `rememberListDetailPaneScaffoldNavigatorOfAny`, `rememberSupportingPaneScaffoldNavigator`, `rememberSupportingPaneScaffoldNavigatorOfAny`
- *window_adaptive_info*: `currentWindowAdaptiveInfo`, `currentWindowAdaptiveInfoV2`, `currentWindowDpSize`, `currentWindowSize`

### kompoz-material3-adaptive-navigation-suite — karşılığı androidx.compose.material3.adaptive.navigationsuite

**Oluşturulabilirler**

- *navigation_suite_scaffold*: `NavigationSuite`, `NavigationSuiteItem`, `NavigationSuiteScaffold`, `NavigationSuiteScaffoldLayout`

**Durum ve etkiler**

- *navigation_suite_scaffold*: `rememberNavigationSuiteScaffoldState`

### kompoz-scaling — karşılığı KompozR's own smooth scaling

**Oluşturulabilirler**

- *adaptive_row*: `AdaptiveRow`
- *scaling*: `SmoothScaling`

**Değiştiriciler**

- *reflow*: `smoothReflow`
- *targets*: `minimumTargetSize`, `overflowPriority`, `readableWidth`

**Durum ve etkiler**

- *fluid_values*: `fluid`
- *hysteresis*: `currentSmoothWindowSizeClass`, `rememberBreakpointIndex`
- *navigation*: `smoothNavigationSuiteType`

## navigation

### kompoz-navigation — karşılığı androidx.navigation (navigation-compose)

**Oluşturulabilirler**

- *compose*: `DialogHost`, `NavHost`

**Durum ve etkiler**

- *compose*: `rememberNavController`

### kompoz-navigation3 — karşılığı androidx.navigation3

**Oluşturulabilirler**

- *runtime*: `ResultEffect`
- *scene*: `NavigationBackHandler`
- *ui*: `NavDisplay`

**Durum ve etkiler**

- *runtime*: `rememberDecoratedNavEntries`, `rememberNavBackStack`, `rememberResultEventBus`, `rememberResultEventBusNavEntryDecorator`, `rememberSaveableStateHolderNavEntryDecorator`
- *scene*: `rememberNavigationEventState`, `rememberSceneState`
- *viewmodel*: `rememberViewModelStoreNavEntryDecorator`

### kompoz-navigationevent — karşılığı androidx.navigationevent, activity-compose's BackHandler

**Oluşturulabilirler**

- *compose*: `NavigationBackHandler`, `NavigationEventHandler`, `NavigationForwardHandler`

**Durum ve etkiler**

- *compose*: `rememberNavigationEventDispatcherOwner`, `rememberNavigationEventState`

## lifecycle

### kompoz-lifecycle — karşılığı androidx.lifecycle (+ viewmodel, savedstate)

**Oluşturulabilirler**

- *compose*: `LifecycleEventEffect`, `LifecycleResumeEffect`, `LifecycleStartEffect`

**Durum ve etkiler**

- *activity*: `rememberIsInPipMode`, `rememberIsTopResumedActivity`
- *compose*: `dropUnlessResumed`, `dropUnlessStarted`, `rememberLifecycleOwner`
- *viewmodel*: `rememberViewModelStoreOwner`, `rememberViewModelStoreProvider`, `viewModel`

## resources

### kompoz-resources — karşılığı Compose Multiplatform's resources

**Oluşturulabilirler**

- *font*: `Font`

**Durum ve etkiler**

- *environment*: `defaultRememberEnvironment`, `rememberResourceEnvironment`
- *ids*: `painterResource`, `pluralStringResource`, `stringArrayResource`, `stringResource`
- *image*: `imageResource`, `painterResource`, `vectorResource`
- *strings*: `pluralStringResource`, `stringArrayResource`, `stringResource`

## libraries

### kompoz-coil — karşılığı Coil 3 (coil-compose)

**Oluşturulabilirler**

- *compose*: `AsyncImage`, `SubcomposeAsyncImage`, `SubcomposeAsyncImageContent`

**Durum ve etkiler**

- *compose*: `rememberAsyncImagePainter`, `rememberConstraintsSizeResolver`

### kompoz-webview — karşılığı compose-webview-multiplatform

**Oluşturulabilirler**

- *web_view*: `WebView`

**Durum ve etkiler**

- *bridge*: `rememberWebViewJsBridge`
- *navigator*: `rememberWebViewNavigator`
- *state*: `rememberSaveableWebViewState`, `rememberWebViewState`, `rememberWebViewStateWithHTMLData`, `rememberWebViewStateWithHTMLFile`

### kompoz-filekit — karşılığı FileKit

**Durum ve etkiler**

- *launcher*: `filePickerLauncher`, `rememberDirectoryPickerLauncher`, `rememberFilePickerLauncher`, `rememberFileSaverLauncher`

### kompoz-media-player — karşılığı Nucleus's media-player

**Oluşturulabilirler**

- *subtitle*: `AutoUpdatingSubtitleDisplay`, `ComposeSubtitleLayer`, `SubtitleDisplay`
- *surface*: `VideoPlayerSurface`

**Durum ve etkiler**

- *state*: `rememberVideoPlayerState`

### kompoz-media-session — karşılığı Nucleus's media-session

**Oluşturulabilirler**

- *binding*: `MediaSessionEffect`
- *library*: `MediaLibraryEffect`

### kompoz-audio-player — karşılığı Nucleus's audio-player

**Durum ve etkiler**

- *(kök)*: `rememberAudioPlayerLiveState`

### kompoz-mpv — karşılığı libmpv (mpv's client and render API)

**Oluşturulabilirler**

- *player*: `MpvPlayer`

**Durum ve etkiler**

- *state*: `rememberMpvPlayerState`

### kompoz-richtext — karşılığı Compose Rich Editor

**Oluşturulabilirler**

- *editor*: `BasicRichText`, `BasicRichTextEditor`, `OutlinedRichTextEditor`, `RichText`, `RichTextEditor`

**Durum ve etkiler**

- *state*: `rememberRichTextState`

### kompoz-markdown — karşılığı multiplatform-markdown-renderer

**Oluşturulabilirler**

- *markdown*: `Markdown`

**Durum ve etkiler**

- *markdown*: `buildMarkdownAnnotatedString`
- *model*: `markdownColor`, `markdownComponents`, `markdownPadding`, `markdownTypography`

### kompoz-colorpicker — karşılığı colorpicker-compose

**Oluşturulabilirler**

- *picker*: `HsvColorPicker`, `ImageColorPicker`
- *slider*: `AlphaSlider`, `AlphaTile`, `BrightnessSlider`, `HueSlider`, `SaturationSlider`

**Durum ve etkiler**

- *controller*: `rememberColorPickerController`

### kompoz-qr — karşılığı qrose

**Oluşturulabilirler**

- *scanner*: `QrScanner`

**Durum ve etkiler**

- *painter*: `rememberQrCodePainter`

### kompoz-reorderable — karşılığı Reorderable

**Oluşturulabilirler**

- *collection*: `ReorderableItem`
- *linear*: `ReorderableColumn`, `ReorderableItem`, `ReorderableRow`

**Değiştiriciler**

- *handle*: `draggableHandle`, `longPressDraggableHandle`

**Durum ve etkiler**

- *collection*: `rememberReorderableLazyGridState`, `rememberReorderableLazyListState`, `rememberReorderableLazyStaggeredGridState`

### kompoz-splitpane — karşılığı Compose Multiplatform's SplitPane

**Oluşturulabilirler**

- *(kök)*: `HorizontalSplitPane`, `VerticalSplitPane`

**Değiştiriciler**

- *(kök)*: `cursorForHorizontalResize`, `cursorForVerticalResize`, `markAsHandle`

**Durum ve etkiler**

- *(kök)*: `rememberSplitPaneState`

### kompoz-jewel — karşılığı Jewel's LazyTree

**Oluşturulabilirler**

- *lazy_tree*: `LazyTree`

**Durum ve etkiler**

- *state*: `rememberTreeState`

### kompoz-datatable — karşılığı compose-data-table

**Oluşturulabilirler**

- *(kök)*: `DataTable`

**Durum ve etkiler**

- *(kök)*: `cell`, `rememberDataTableState`, `row`

### kompoz-vico — karşılığı Vico

**Oluşturulabilirler**

- *cartesian*: `CandlestickCartesianLayer.CandleProvider.rememberAbsolute`, `CandlestickCartesianLayer.CandleProvider.rememberAbsoluteRelative`, `CartesianChartHost`, `CartesianMarkerController.rememberShowOnHover`, `CartesianMarkerController.rememberShowOnPress`, `CartesianMarkerController.rememberToggleOnTap`, `HorizontalAxis.rememberBottom`, `HorizontalAxis.rememberTop`, `LineCartesianLayer.rememberLine`, `VerticalAxis.rememberEnd`, `VerticalAxis.rememberStart`
- *common*: `ProvideVicoTheme`
- *pie*: `PieChartHost`

**Durum ve etkiler**

- *cartesian*: `rememberAxisGuidelineComponent`, `rememberAxisLabelComponent`, `rememberAxisLineComponent`, `rememberAxisTickComponent`, `rememberCandlestickCartesianLayer`, `rememberCartesianChart`, `rememberColumnCartesianLayer`, `rememberDefaultCartesianMarker`, `rememberFadingEdges`, `rememberLineCartesianLayer`, `rememberVicoScrollState`, `rememberVicoZoomState`
- *common*: `rememberHorizontalLegend`, `rememberLineComponent`, `rememberM3VicoTheme`, `rememberShapeComponent`, `rememberTextComponent`, `rememberVerticalLegend`, `vicoTheme`
- *pie*: `rememberPieChart`, `rememberPieRotationState`

### kompoz-zoomable — karşılığı telephoto (zoomable)

**Değiştiriciler**

- *gestures*: `zoomable`

**Durum ve etkiler**

- *state*: `rememberZoomableState`

### kompoz-ratingbar — karşılığı compose-ratingbar

**Oluşturulabilirler**

- *(kök)*: `RatingBar`

### kompoz-kotstep — karşılığı KotStep

**Oluşturulabilirler**

- *(kök)*: `KotStep`

### kompoz-fluent — karşılığı compose-fluent-ui's BreadcrumbBar

**Oluşturulabilirler**

- *breadcrumb*: `BreadcrumbBar`, `BreadcrumbBarItem`, `LargeBreadcrumbBarItem`, `OverflowBreadcrumbBarItem`

**Durum ve etkiler**

- *breadcrumb*: `collectVisualState`

### kompoz-chiptextfield — karşılığı ChipTextField

**Oluşturulabilirler**

- *field*: `BasicChipTextField`, `ChipTextField`, `CloseButton`, `OutlinedChipTextField`

**Durum ve etkiler**

- *(kök)*: `rememberChipTextFieldState`

### kompoz-sonner — karşılığı compose-sonner

**Oluşturulabilirler**

- *toaster*: `ToastCloseButton`, `Toaster`

**Durum ve etkiler**

- *state*: `rememberToasterState`

### kompoz-placeholder — karşılığı compose-placeholder

**Değiştiriciler**

- *(kök)*: `placeholder`

### kompoz-shimmer — karşılığı compose-shimmer

**Değiştiriciler**

- *(kök)*: `shimmer`

**Durum ve etkiler**

- *(kök)*: `rememberShimmer`

### kompoz-unstyled — karşılığı Compose Unstyled

**Oluşturulabilirler**

- *disclosure*: `DisclosedContent`, `Disclosure`, `DisclosureButton`, `UnstyledDisclosedContent`, `UnstyledDisclosure`, `UnstyledDisclosureButton`

## motion

### kompoz-motion — KompozR'ın kendi

**Oluşturulabilirler**

- *indicators*: `DotsProgressIndicator`, `GradientCircularProgressIndicator`, `PulsingLinearProgressIndicator`, `SegmentedLinearProgressIndicator`, `StripedLinearProgressIndicator`
- *thumbs*: `HaloThumb`, `MorphThumb`, `SunThumb`

## services

### kompoz-folder-watch — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `FolderWatchEffect`

### kompoz-storage-volumes — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `StorageVolumeChangeHandler`

**Durum ve etkiler**

- *(kök)*: `rememberStorageVolumes`

### kompoz-haptics — KompozR'ın kendi

**Durum ve etkiler**

- *(kök)*: `rememberHapticPlayer`

### kompoz-notifications — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `NotificationActionHandler`

**Durum ve etkiler**

- *data*: `rememberNotification`

### kompoz-tray — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `Tray`

**Durum ve etkiler**

- *(kök)*: `rememberTrayState`

## files

### kompoz-textviewer — KompozR'ın kendi

**Oluşturulabilirler**

- *viewer*: `TextViewer`

**Durum ve etkiler**

- *viewer*: `rememberTextViewerState`

### kompoz-pdf — karşılığı Android's PdfRenderer

**Oluşturulabilirler**

- *compose*: `PdfPageImage`

**Durum ve etkiler**

- *compose*: `rememberPdfDocument`, `rememberPdfPage`

---

Bunların dışında, dizinde olmayanlar: `kompoz-gpu` (çizici: Vulkan, Metal, WebGPU), `kompoz-platform`'un platformları (Wayland, X11, Win32, AppKit, Android, web, başsız), `kompoz-preview` (`#[preview]`, `@Preview`), `kompoz-material-icons-extended` (geniş simge takımı, `Icons.Filled.Tune`), Kotlin yazımı (`kompoz-kotlin`, `kompoz-kotlin-macro`) ve dil sunucusu (`kompoz-lsp`).
