# KompozR's components

<!-- Written by `cargo xtask components-list` from the API index: don't edit by hand. -->

Every composable, modifier and state function of KompozR, grouped as Compose groups them, by crate and module. Names are Kotlin's, as Compose's documentation has them; in Rust a function's name is the same and a parameter's, a method's or a modifier's is in snake case (`fillMaxSize` → `fill_max_size`). This file is written by `cargo xtask components-list` from the API index (CI checks it), so it is what the crates have. Türkçesi: [components.tr.md](components.tr.md).

In all: 351 composables, 263 modifiers, 192 state and effects.

## runtime

### kompoz-runtime — follows androidx.compose.runtime (+ runtime-saveable, runtime-retain)

**Composables**

- *(root)*: `DisposableEffect`, `KompozitionLocalProvider`, `KompozitionLocalProviderContext`, `LocalRetainedValuesStoreProvider`, `ProvideSaveableStateRegistry`, `RetainedEffect`, `ReusableContent`, `ReusableContentHost`, `SideEffect`

### kompoz-coroutines — follows kotlinx.coroutines (Flow, Job, delay)

**Composables**

- *(root)*: `LaunchedEffect`

**State and effects**

- *(root)*: `produceState`

## ui

### kompoz-ui — follows androidx.compose.ui

**Composables**

- *back*: `BackHandler`, `PredictiveBackHandler`
- *clipboard_watch*: `ClipboardChangedEffect`
- *draw*: `Group`, `Path`, `RenderVectorGroup`
- *layout*: `Layout`, `LookaheadScope`, `MultiMeasureLayout`, `SubcomposeLayout`
- *platform_text_input*: `InterceptPlatformTextInput`
- *single_instance*: `SecondInstanceHandler`
- *window*: `Dialog`, `FullscreenEffect`, `Popup`, `Window`, `WindowFrameTheme`

**Modifiers**

- *(root)*: `approachLayout`, `clearAndSetSemantics`, `focusProperties`, `focusRequester`, `focusRestorer`, `focusRestorerWith`, `focusTarget`, `layout`, `layoutBounds`, `layoutId`, `nestedScroll`, `onDrawnOverChanged`, `onFirstVisible`, `onFirstVisibleWith`, `onFocusChanged`, `onFocusEvent`, `onGloballyPositioned`, `onInterceptKeyBeforeSoftKeyboard`, `onKeyEvent`, `onLayoutRectChanged`, `onLayoutRectChangedWith`, `onOcclusionsChanged`, `onPlaced`, `onPointerEvent`, `onPreInterceptKeyBeforeSoftKeyboard`, `onPreRotaryScrollEvent`, `onPreviewKeyEvent`, `onRotaryScrollEvent`, `onSizeChanged`, `onVisibilityChanged`, `onVisibilityChangedWith`, `pointerHoverIcon`, `pointerInput`, `recomposeHighlighter`, `semantics`, `semanticsWith`, `stylusHoverIcon`, `testTag`, `zIndex`
- *activity_window*: `hideSystemBars`, `pictureInPictureSourceRectHint`, `screenBrightness`, `screenOrientation`, `windowColorMode`
- *draw*: `alpha`, `blur`, `blurSpecWith`, `blurXy`, `blurXyWith`, `clip`, `clipToBounds`, `drawBehind`, `drawWithCache`, `drawWithContent`, `dropShadow`, `dropShadowOutside`, `graphicsLayer`, `graphicsLayerWith`, `innerShadow`, `paint`, `paintWith`, `rotate`, `scale`, `scaleXy`, `shadow`, `shadowWith`
- *modifier*: `all`, `any`, `elements`, `foldIn`, `foldOut`, `isEmpty`, `then`, `thenElement`
- *platform*: `keepScreenOn`, `preferredFrameRate`, `secureWindow`, `sensitiveContent`, `systemGestureExclusion`, `systemGestureExclusionWith`

**State and effects**

- *draw*: `rememberGraphicsLayer`, `rememberVectorPainter`
- *media_query*: `derivedMediaQuery`
- *permissions*: `rememberMultiplePermissionsState`, `rememberPermissionState`
- *text*: `rememberTextMeasurer`
- *text_format*: `relativeTimeSpanString`, `rememberDateFormat`
- *window*: `rememberComponentRectPositionProvider`, `rememberCursorPositionProvider`, `rememberPopupPositionProviderAtPosition`, `rememberWindowState`

## foundation

### kompoz-foundation — follows androidx.compose.foundation

**Composables**

- *(root)*: `Canvas`, `Image`
- *basic_tooltip*: `BasicTooltipBox`
- *context_menu*: `ContextMenuArea`, `ContextMenuDataProvider`
- *external_surface*: `AndroidEmbeddedExternalSurface`, `AndroidExternalSurface`
- *layout*: `Box`, `BoxWithConstraints`, `Column`, `ContextualFlowColumn`, `ContextualFlowRow`, `FlexBox`, `FlowColumn`, `FlowRow`, `Grid`, `Row`, `Spacer`
- *lazy*: `LazyColumn`, `LazyHorizontalGrid`, `LazyHorizontalStaggeredGrid`, `LazyLayout`, `LazyLayoutPinnableItem`, `LazyRow`, `LazyVerticalGrid`, `LazyVerticalStaggeredGrid`
- *pager*: `HorizontalPager`, `VerticalPager`
- *scrollbar*: `HorizontalScrollbar`, `VerticalScrollbar`
- *text*: `BasicSecureTextField`, `BasicText`, `BasicTextField`, `CursorHandle`, `DisableSelection`, `HandlePopup`, `SelectionContainer`, `SelectionContainerWithSelection`, `SelectionContainerWithState`, `SelectionHandle`, `SelectionHandleIcon`, `SimpleLayout`, `SmoothText`, `TextContextMenuArea`
- *tooltip_area*: `BoxWithTooltip`, `TooltipArea`

**Modifiers**

- *(root)*: `background`, `backgroundBrushWith`, `backgroundWith`, `border`, `borderBrush`, `borderStrokeWith`, `borderWith`
- *basic_marquee*: `basicMarquee`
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
- *platform_context_menu*: `platformContextMenu`
- *progress_semantics*: `progressSemantics`, `progressSemanticsIndeterminate`, `progressSemanticsWith`
- *relocation*: `bringIntoViewRequester`, `bringIntoViewResponder`
- *scroll*: `horizontalScroll`, `verticalScroll`
- *scrollable_area*: `scrollableArea`
- *selection*: `selectable`, `selectableGroup`, `selectableIndicationWith`, `selectableWith`, `toggleable`, `toggleableIndicationWith`, `toggleableWith`, `triStateToggleable`, `triStateToggleableIndicationWith`, `triStateToggleableWith`
- *style*: `styleable`, `styleableWith`
- *text*: `appendTextContextMenuComponents`, `filterTextContextMenuComponents`
- *window*: `windowCaptionButton`, `windowResizeHandle`

**State and effects**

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

### kompoz-animation — follows androidx.compose.animation, animation-core

**Composables**

- *(root)*: `AnimatedContent`, `AnimatedVisibility`, `ColumnScope.AnimatedVisibility`, `Crossfade`, `CustomizedLookaheadAnimationVisualDebugging`, `LookaheadAnimationVisualDebugging`, `RowScope.AnimatedVisibility`, `SharedTransitionLayout`, `SharedTransitionScope`

**Modifiers**

- *(root)*: `animateBounds`, `animateContentHeight`, `animateContentSize`

**State and effects**

- *(root)*: `animateColorAsState`, `animateDpAsState`, `animateFloatAsState`, `animateIntAsState`, `animateIntOffsetAsState`, `animateIntSizeAsState`, `animateOffsetAsState`, `animateRectAsState`, `animateSizeAsState`, `animateValueAsState`, `defaultDecayAnimationSpec`, `rememberInfiniteTransition`, `rememberSplineBasedDecay`, `rememberTransition`, `updateTransition`

### kompoz-animation-graphics — follows androidx.compose.animation.graphics

**Composables**

- *res*: `AnimatedImageVector.animatedVectorResource`

**State and effects**

- *res*: `rememberAnimatedVectorPainter`

## material3

### kompoz-material3 — follows androidx.compose.material3

**Composables**

- *(root)*: `AlertDialog`, `AppBarColumn`, `AppBarOverflowIndicator`, `AppBarRow`, `AppBarWithSearch`, `AssistChip`, `AssistChipWithChipBorder`, `AssistChipWithoutArrangement`, `Badge`, `BadgedBox`, `BasicAlertDialog`, `BottomAppBar`, `BottomSheet`, `BottomSheetScaffold`, `Button`, `ButtonGroup`, `Card`, `CenterAlignedTopAppBar`, `CheckableDropdownMenuItem`, `Checkbox`, `CircularProgressIndicator`, `CircularWavyProgressIndicator`, `ContainedLoadingIndicator`, `DatePicker`, `DatePickerDialog`, `DateRangePicker`, `DismissibleDrawerSheet`, `DismissibleNavigationDrawer`, `Divider`, `DockedSearchBar`, `DropdownMenu`, `DropdownMenuGroup`, `DropdownMenuItem`, `DropdownMenuPopup`, `ElevatedAssistChip`, `ElevatedAssistChipWithChipBorder`, `ElevatedAssistChipWithoutArrangement`, `ElevatedButton`, `ElevatedCard`, `ElevatedFilterChip`, `ElevatedFilterChipWithoutArrangement`, `ElevatedSuggestionChip`, `ElevatedSuggestionChipWithChipBorder`, `ElevatedSuggestionChipWithoutArrangement`, `ElevatedToggleButton`, `ExpandedDockedSearchBar`, `ExpandedDockedSearchBarWithGap`, `ExpandedFullScreenContainedSearchBar`, `ExpandedFullScreenSearchBar`, `ExposedDropdownMenuBox`, `ExtendedFloatingActionButton`, `FilledIconButton`, `FilledIconToggleButton`, `FilledTonalButton`, `FilledTonalIconButton`, `FilledTonalIconToggleButton`, `FilledTonalToggleButton`, `FilterChip`, `FilterChipWithoutArrangement`, `FlexibleBottomAppBar`, `FloatingActionButton`, `FloatingActionButtonMenu`, `HorizontalDivider`, `HorizontalFloatingToolbar`, `Icon`, `IconButton`, `IconToggleButton`, `InputChip`, `InputChipWithoutArrangement`, `Label`, `LargeExtendedFloatingActionButton`, `LargeFlexibleTopAppBar`, `LargeFloatingActionButton`, `LargeTopAppBar`, `LeadingIconTab`, `LinearProgressIndicator`, `LinearWavyProgressIndicator`, `ListItem`, `LoadingIndicator`, `MaterialExpressiveTheme`, `MaterialTheme`, `MediumExtendedFloatingActionButton`, `MediumFlexibleTopAppBar`, `MediumFloatingActionButton`, `MediumTopAppBar`, `ModalBottomSheet`, `ModalDrawerSheet`, `ModalNavigationDrawer`, `ModalWideNavigationRail`, `MultiChoiceSegmentedButtonRow`, `NavigationBar`, `NavigationDrawerItem`, `NavigationRail`, `NavigationRailItem`, `NumberField`, `OtpField`, `OutlinedButton`, `OutlinedCard`, `OutlinedIconButton`, `OutlinedIconToggleButton`, `OutlinedNumberField`, `OutlinedSecureTextField`, `OutlinedTextField`, `OutlinedToggleButton`, `PermanentDrawerSheet`, `PermanentNavigationDrawer`, `PrimaryScrollableTabRow`, `PrimaryTabRow`, `ProvideTextStyle`, `RadioButton`, `RangeSlider`, `RowScope.NavigationBarItem`, `Scaffold`, `Scrim`, `ScrollField`, `ScrollableTabRow`, `SearchBar`, `SecondaryScrollableTabRow`, `SecondaryTabRow`, `SecureTextField`, `SegmentedListItem`, `SelectableDropdownMenuItem`, `ShortNavigationBar`, `ShortNavigationBarItem`, `SingleChoiceSegmentedButtonRow`, `Slider`, `SmallExtendedFloatingActionButton`, `SmallFloatingActionButton`, `Snackbar`, `SnackbarHost`, `SplitButtonLayout`, `SuggestionChip`, `SuggestionChipWithChipBorder`, `SuggestionChipWithoutArrangement`, `Surface`, `SwipeToDismissBox`, `Switch`, `Tab`, `TabRow`, `Text`, `TextButton`, `TextField`, `TimeInput`, `TimePicker`, `TimePickerDialog`, `TimeScroll`, `ToggleButton`, `ToggleFloatingActionButton`, `TooltipBox`, `TopAppBar`, `TopSearchBar`, `TriStateCheckbox`, `TwoRowsTopAppBar`, `VerticalDivider`, `VerticalDragHandle`, `VerticalFloatingToolbar`, `VerticalSlider`, `VibrantTimePickerDialog`, `WideNavigationRail`, `WideNavigationRailItem`
- *carousel*: `HorizontalCenteredHeroCarousel`, `HorizontalMultiBrowseCarousel`, `HorizontalUncontainedCarousel`
- *pulltorefresh*: `PullToRefreshBox`

**Modifiers**

- *(root)*: `animateFloatingActionButton`, `animateFloatingActionButtonWith`, `animateIcon`, `floatingToolbarVerticalNestedScroll`, `indicatorLine`, `indicatorLineWith`, `minimumInteractiveComponentSize`, `nonInteractiveScrollbar`
- *carousel*: `carouselParallaxScrollEffect`
- *horizontal_center_optically*: `horizontalCenterOptically`, `horizontalCenterOpticallyOfWith`, `horizontalCenterOpticallyWith`
- *pulltorefresh*: `pullToRefresh`

**State and effects**

- *(root)*: `calculateWindowSizeClass`, `rememberBottomAppBarState`, `rememberBottomSheetScaffoldState`, `rememberBottomSheetState`, `rememberContainedSearchBarState`, `rememberDatePickerState`, `rememberDateRangePickerState`, `rememberDrawerState`, `rememberFloatingToolbarState`, `rememberModalBottomSheetState`, `rememberRangeSliderState`, `rememberScrollFieldState`, `rememberSearchBarScrollState`, `rememberSearchBarState`, `rememberSearchBarWithGapState`, `rememberSliderState`, `rememberStandardBottomSheetState`, `rememberSwipeToDismissBoxState`, `rememberTimePickerState`, `rememberTooltipState`, `rememberTopAppBarState`, `rememberWideNavigationRailState`
- *carousel*: `rememberCarouselState`
- *pulltorefresh*: `rememberPullToRefreshState`

## adaptive

### kompoz-material3-adaptive — follows androidx.compose.material3.adaptive

**Composables**

- *layout*: `LevitatedPaneScrim`, `ListDetailPaneScaffold`, `SupportingPaneScaffold`
- *navigation*: `NavigableListDetailPaneScaffold`, `NavigableSupportingPaneScaffold`, `ThreePaneScaffoldPredictiveBackHandler`

**State and effects**

- *(root)*: `collectFoldingFeaturesAsState`, `currentWindowAdaptiveInfo`, `currentWindowAdaptiveInfoV2`, `currentWindowDpSize`, `currentWindowSize`
- *layout*: `rememberDragToResizeState`, `rememberPaneExpansionState`
- *navigation*: `rememberListDetailPaneScaffoldNavigator`, `rememberListDetailPaneScaffoldNavigatorOfAny`, `rememberSupportingPaneScaffoldNavigator`, `rememberSupportingPaneScaffoldNavigatorOfAny`

### kompoz-material3-adaptive-navigation-suite — follows androidx.compose.material3.adaptive.navigationsuite

**Composables**

- *(root)*: `NavigationSuite`, `NavigationSuiteItem`, `NavigationSuiteScaffold`, `NavigationSuiteScaffoldLayout`

**State and effects**

- *(root)*: `rememberNavigationSuiteScaffoldState`

### kompoz-scaling — follows KompozR's own smooth scaling

**Composables**

- *(root)*: `AdaptiveRow`, `SmoothScaling`

**Modifiers**

- *(root)*: `minimumTargetSize`, `overflowPriority`, `readableWidth`, `smoothReflow`

**State and effects**

- *(root)*: `currentSmoothWindowSizeClass`, `fluid`, `rememberBreakpointIndex`, `smoothNavigationSuiteType`

## navigation

### kompoz-navigation — follows androidx.navigation (navigation-compose)

**Composables**

- *(root)*: `DialogHost`, `NavHost`

**State and effects**

- *(root)*: `rememberNavController`

### kompoz-navigation3 — follows androidx.navigation3

**Composables**

- *runtime*: `ResultEffect`
- *scene*: `NavigationBackHandler`
- *ui*: `NavDisplay`

**State and effects**

- *runtime*: `rememberDecoratedNavEntries`, `rememberNavBackStack`, `rememberResultEventBus`, `rememberResultEventBusNavEntryDecorator`, `rememberRetainedValuesStoreNavEntryDecorator`, `rememberSaveableStateHolderNavEntryDecorator`
- *scene*: `rememberNavigationEventState`, `rememberSceneState`
- *viewmodel*: `rememberViewModelStoreNavEntryDecorator`

### kompoz-navigationevent — follows androidx.navigationevent, activity-compose's BackHandler

**Composables**

- *(root)*: `NavigationBackHandler`, `NavigationEventHandler`, `NavigationForwardHandler`

**State and effects**

- *(root)*: `rememberNavigationEventDispatcherOwner`, `rememberNavigationEventState`

## lifecycle

### kompoz-lifecycle — follows androidx.lifecycle (+ viewmodel, savedstate)

**Composables**

- *(root)*: `LifecycleEventEffect`, `LifecycleResumeEffect`, `LifecycleStartEffect`

**State and effects**

- *(root)*: `dropUnlessResumed`, `dropUnlessStarted`, `rememberIsInPipMode`, `rememberIsTopResumedActivity`, `rememberLifecycleOwner`, `rememberViewModelStoreOwner`, `rememberViewModelStoreProvider`, `viewModel`

## resources

### kompoz-resources — follows Compose Multiplatform's resources

**Composables**

- *font*: `Font`

**State and effects**

- *environment*: `defaultRememberEnvironment`, `rememberResourceEnvironment`
- *ids*: `painterResource`, `pluralStringResource`, `stringArrayResource`, `stringResource`
- *image*: `imageResource`, `painterResource`, `vectorResource`
- *strings*: `pluralStringResource`, `stringArrayResource`, `stringResource`

## libraries

### kompoz-coil — follows Coil 3 (coil-compose)

**Composables**

- *compose*: `AsyncImage`, `SubcomposeAsyncImage`, `SubcomposeAsyncImageContent`

**State and effects**

- *compose*: `rememberAsyncImagePainter`, `rememberConstraintsSizeResolver`

### kompoz-webview — follows compose-webview-multiplatform

**Composables**

- *(root)*: `WebView`

**State and effects**

- *(root)*: `rememberSaveableWebViewState`, `rememberWebViewJsBridge`, `rememberWebViewNavigator`, `rememberWebViewState`, `rememberWebViewStateWithHTMLData`, `rememberWebViewStateWithHTMLFile`

### kompoz-filekit — follows FileKit

**State and effects**

- *(root)*: `filePickerLauncher`, `rememberDirectoryPickerLauncher`, `rememberFilePickerLauncher`, `rememberFileSaverLauncher`

### kompoz-media-player — follows Nucleus's media-player

**Composables**

- *(root)*: `AutoUpdatingSubtitleDisplay`, `ComposeSubtitleLayer`, `SubtitleDisplay`, `VideoPlayerSurface`

**State and effects**

- *(root)*: `rememberVideoPlayerState`

### kompoz-media-transformer — follows Media3's transformer

**State and effects**

- *player*: `rememberCompositionPlayer`

### kompoz-media-session — follows Nucleus's media-session

**Composables**

- *(root)*: `MediaSessionEffect`
- *library*: `MediaLibraryEffect`

### kompoz-audio-player — follows Nucleus's audio-player

**State and effects**

- *(root)*: `rememberAudioPlayerLiveState`

### kompoz-audio-spectrum — KompozR's own

**State and effects**

- *(root)*: `rememberAudioSpectrum`

### kompoz-mpv — follows libmpv (mpv's client and render API)

**Composables**

- *(root)*: `MpvPlayer`

**State and effects**

- *(root)*: `rememberMpvPlayerState`

### kompoz-richtext — follows Compose Rich Editor

**Composables**

- *(root)*: `BasicRichText`, `BasicRichTextEditor`, `OutlinedRichTextEditor`, `RichText`, `RichTextEditor`

**State and effects**

- *(root)*: `rememberRichTextState`

### kompoz-markdown — follows multiplatform-markdown-renderer

**Composables**

- *(root)*: `Markdown`

**State and effects**

- *(root)*: `buildMarkdownAnnotatedString`, `markdownColor`, `markdownComponents`, `markdownPadding`, `markdownTypography`

### kompoz-colorpicker — follows colorpicker-compose

**Composables**

- *(root)*: `AlphaSlider`, `AlphaTile`, `BrightnessSlider`, `HsvColorPicker`, `HueSlider`, `ImageColorPicker`, `SaturationSlider`

**State and effects**

- *(root)*: `rememberColorPickerController`

### kompoz-qr — follows qrose

**Composables**

- *(root)*: `QrScanner`

**State and effects**

- *(root)*: `rememberQrCodePainter`

### kompoz-reorderable — follows Reorderable

**Composables**

- *(root)*: `ReorderableColumn`, `ReorderableItem`, `ReorderableRow`

**Modifiers**

- *(root)*: `draggableHandle`, `longPressDraggableHandle`

**State and effects**

- *(root)*: `rememberReorderableLazyGridState`, `rememberReorderableLazyListState`, `rememberReorderableLazyStaggeredGridState`

### kompoz-splitpane — follows Compose Multiplatform's SplitPane

**Composables**

- *(root)*: `HorizontalSplitPane`, `VerticalSplitPane`

**Modifiers**

- *(root)*: `cursorForHorizontalResize`, `cursorForVerticalResize`, `markAsHandle`

**State and effects**

- *(root)*: `rememberSplitPaneState`

### kompoz-jewel — follows Jewel's LazyTree

**Composables**

- *(root)*: `LazyTree`

**State and effects**

- *(root)*: `rememberTreeState`

### kompoz-datatable — follows compose-data-table

**Composables**

- *(root)*: `DataTable`

**State and effects**

- *(root)*: `cell`, `rememberDataTableState`, `row`

### kompoz-vico — follows Vico

**Composables**

- *(root)*: `CandlestickCartesianLayer.CandleProvider.rememberAbsolute`, `CandlestickCartesianLayer.CandleProvider.rememberAbsoluteRelative`, `CartesianChartHost`, `CartesianMarkerController.rememberShowOnHover`, `CartesianMarkerController.rememberShowOnPress`, `CartesianMarkerController.rememberToggleOnTap`, `HorizontalAxis.rememberBottom`, `HorizontalAxis.rememberTop`, `LineCartesianLayer.rememberLine`, `PieChartHost`, `ProvideVicoTheme`, `VerticalAxis.rememberEnd`, `VerticalAxis.rememberStart`

**State and effects**

- *(root)*: `rememberAxisGuidelineComponent`, `rememberAxisLabelComponent`, `rememberAxisLineComponent`, `rememberAxisTickComponent`, `rememberCandlestickCartesianLayer`, `rememberCartesianChart`, `rememberColumnCartesianLayer`, `rememberDefaultCartesianMarker`, `rememberFadingEdges`, `rememberHorizontalLegend`, `rememberLineCartesianLayer`, `rememberLineComponent`, `rememberM3VicoTheme`, `rememberPieChart`, `rememberPieRotationState`, `rememberShapeComponent`, `rememberTextComponent`, `rememberVerticalLegend`, `rememberVicoScrollState`, `rememberVicoZoomState`, `vicoTheme`

### kompoz-zoomable — follows telephoto (zoomable)

**Modifiers**

- *(root)*: `zoomable`

**State and effects**

- *(root)*: `rememberZoomableState`

### kompoz-ratingbar — follows compose-ratingbar

**Composables**

- *(root)*: `RatingBar`

### kompoz-kotstep — follows KotStep

**Composables**

- *(root)*: `KotStep`

### kompoz-fluent — follows compose-fluent-ui's BreadcrumbBar

**Composables**

- *(root)*: `BreadcrumbBar`, `BreadcrumbBarItem`, `LargeBreadcrumbBarItem`, `OverflowBreadcrumbBarItem`

**State and effects**

- *(root)*: `collectVisualState`

### kompoz-chiptextfield — follows ChipTextField

**Composables**

- *(root)*: `BasicChipTextField`, `ChipTextField`, `CloseButton`, `OutlinedChipTextField`

**State and effects**

- *(root)*: `rememberChipTextFieldState`

### kompoz-sonner — follows compose-sonner

**Composables**

- *(root)*: `ToastCloseButton`, `Toaster`

**State and effects**

- *(root)*: `rememberToasterState`

### kompoz-placeholder — follows compose-placeholder

**Modifiers**

- *(root)*: `placeholder`

### kompoz-shimmer — follows compose-shimmer

**Modifiers**

- *(root)*: `shimmer`

**State and effects**

- *(root)*: `rememberShimmer`

### kompoz-unstyled — follows Compose Unstyled

**Composables**

- *(root)*: `DisclosedContent`, `Disclosure`, `DisclosureButton`, `UnstyledDisclosedContent`, `UnstyledDisclosure`, `UnstyledDisclosureButton`

## motion

### kompoz-motion — KompozR's own

**Composables**

- *indicators*: `DotsProgressIndicator`, `GradientCircularProgressIndicator`, `PulsingLinearProgressIndicator`, `SegmentedLinearProgressIndicator`, `StripedLinearProgressIndicator`
- *thumbs*: `HaloThumb`, `MorphThumb`, `SunThumb`

## window frame

### kompoz-window-frame — KompozR's own

**Composables**

- *(root)*: `WindowTitleBar`

## services

### kompoz-updater — follows Play's in-app updates

**Composables**

- *(root)*: `AppUpdateCard`

**State and effects**

- *(root)*: `appUpdateStatus`, `rememberAppUpdateState`

### kompoz-folder-watch — KompozR's own

**Composables**

- *(root)*: `FolderWatchEffect`

### kompoz-storage-volumes — KompozR's own

**Composables**

- *(root)*: `StorageVolumeChangeHandler`

**State and effects**

- *(root)*: `rememberStorageVolumes`

### kompoz-file-manager-service — KompozR's own

**Composables**

- *(root)*: `FileManagerService`

### kompoz-haptics — KompozR's own

**State and effects**

- *(root)*: `rememberHapticPlayer`

### kompoz-notifications — KompozR's own

**Composables**

- *(root)*: `NotificationActionHandler`

**State and effects**

- *(root)*: `rememberNotification`

### kompoz-tray — KompozR's own

**Composables**

- *(root)*: `Tray`

**State and effects**

- *(root)*: `rememberTrayState`

### kompoz-audio — KompozR's own

**State and effects**

- *(root)*: `rememberAudioOutputDevices`

## files

### kompoz-textviewer — KompozR's own

**Composables**

- *(root)*: `TextViewer`

**State and effects**

- *(root)*: `rememberTextViewerState`

### kompoz-pdf — follows Android's PdfRenderer

**Composables**

- *(root)*: `PdfPageImage`

**State and effects**

- *(root)*: `rememberPdfDocument`, `rememberPdfPage`

---

Besides these, in no index: `kompoz-gpu` (the renderer: Vulkan, Metal, WebGPU), `kompoz-platform`'s platforms (Wayland, X11, Win32, AppKit, Android, web, headless), `kompoz-preview` (`#[preview]`, `@Preview`), `kompoz-material-icons-extended` (the extended icons, `Icons.Filled.Tune`), the Kotlin syntax (`kompoz-kotlin`, `kompoz-kotlin-macro`) and the language server (`kompoz-lsp`).
