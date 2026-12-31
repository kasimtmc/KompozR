# KompozR'ın bileşenleri

<!-- Written by `cargo xtask components-list` from the API index: don't edit by hand. -->

KompozR'ın bütün oluşturulabilir işlevleri, değiştiricileri ve durum işlevleri; Compose'daki gibi gruplanmış, paket ve modüle göre. Adlar Kotlin'deki gibi, Compose'un belgelerinde yazıldığı gibidir; Rust'ta işlev adı aynıdır, parametre, yöntem ve değiştirici adları ise alt çizgilidir (`fillMaxSize` → `fill_max_size`). Bu dosyayı `cargo xtask components-list` API dizininden yazar (sürekli tümleştirme denetler), yani paketlerde ne varsa odur. English: [components.md](components.md).

Toplam: 351 oluşturulabilirler, 263 değiştiriciler, 192 durum ve etkiler.

## runtime

### kompoz-runtime — karşılığı androidx.compose.runtime (+ runtime-saveable, runtime-retain)

**Oluşturulabilirler**

- *(kök)*: `DisposableEffect`, `KompozitionLocalProvider`, `KompozitionLocalProviderContext`, `LocalRetainedValuesStoreProvider`, `ProvideSaveableStateRegistry`, `RetainedEffect`, `ReusableContent`, `ReusableContentHost`, `SideEffect`

### kompoz-coroutines — karşılığı kotlinx.coroutines (Flow, Job, delay)

**Oluşturulabilirler**

- *(kök)*: `LaunchedEffect`

**Durum ve etkiler**

- *(kök)*: `produceState`

## ui

### kompoz-ui — karşılığı androidx.compose.ui

**Oluşturulabilirler**

- *back*: `BackHandler`, `PredictiveBackHandler`
- *clipboard_watch*: `ClipboardChangedEffect`
- *draw*: `Group`, `Path`, `RenderVectorGroup`
- *layout*: `Layout`, `LookaheadScope`, `MultiMeasureLayout`, `SubcomposeLayout`
- *platform_text_input*: `InterceptPlatformTextInput`
- *single_instance*: `SecondInstanceHandler`
- *window*: `Dialog`, `FullscreenEffect`, `Popup`, `Window`, `WindowFrameTheme`

**Değiştiriciler**

- *(kök)*: `approachLayout`, `clearAndSetSemantics`, `focusProperties`, `focusRequester`, `focusRestorer`, `focusRestorerWith`, `focusTarget`, `layout`, `layoutBounds`, `layoutId`, `nestedScroll`, `onDrawnOverChanged`, `onFirstVisible`, `onFirstVisibleWith`, `onFocusChanged`, `onFocusEvent`, `onGloballyPositioned`, `onInterceptKeyBeforeSoftKeyboard`, `onKeyEvent`, `onLayoutRectChanged`, `onLayoutRectChangedWith`, `onOcclusionsChanged`, `onPlaced`, `onPointerEvent`, `onPreInterceptKeyBeforeSoftKeyboard`, `onPreRotaryScrollEvent`, `onPreviewKeyEvent`, `onRotaryScrollEvent`, `onSizeChanged`, `onVisibilityChanged`, `onVisibilityChangedWith`, `pointerHoverIcon`, `pointerInput`, `recomposeHighlighter`, `semantics`, `semanticsWith`, `stylusHoverIcon`, `testTag`, `zIndex`
- *activity_window*: `hideSystemBars`, `pictureInPictureSourceRectHint`, `screenBrightness`, `screenOrientation`, `windowColorMode`
- *draw*: `alpha`, `blur`, `blurSpecWith`, `blurXy`, `blurXyWith`, `clip`, `clipToBounds`, `drawBehind`, `drawWithCache`, `drawWithContent`, `dropShadow`, `dropShadowOutside`, `graphicsLayer`, `graphicsLayerWith`, `innerShadow`, `paint`, `paintWith`, `rotate`, `scale`, `scaleXy`, `shadow`, `shadowWith`
- *modifier*: `all`, `any`, `elements`, `foldIn`, `foldOut`, `isEmpty`, `then`, `thenElement`
- *platform*: `keepScreenOn`, `preferredFrameRate`, `secureWindow`, `sensitiveContent`, `systemGestureExclusion`, `systemGestureExclusionWith`

**Durum ve etkiler**

- *draw*: `rememberGraphicsLayer`, `rememberVectorPainter`
- *media_query*: `derivedMediaQuery`
- *permissions*: `rememberMultiplePermissionsState`, `rememberPermissionState`
- *text*: `rememberTextMeasurer`
- *text_format*: `relativeTimeSpanString`, `rememberDateFormat`
- *window*: `rememberComponentRectPositionProvider`, `rememberCursorPositionProvider`, `rememberPopupPositionProviderAtPosition`, `rememberWindowState`

## foundation

### kompoz-foundation — karşılığı androidx.compose.foundation

**Oluşturulabilirler**

- *(kök)*: `Canvas`, `Image`
- *basic_tooltip*: `BasicTooltipBox`
- *context_menu*: `ContextMenuArea`, `ContextMenuDataProvider`
- *external_surface*: `AndroidEmbeddedExternalSurface`, `AndroidExternalSurface`
- *layout*: `Box`, `BoxWithConstraints`, `Column`, `ContextualFlowColumn`, `ContextualFlowRow`, `FlexBox`, `FlowColumn`, `FlowRow`, `Grid`, `Row`, `Spacer`
- *lazy*: `LazyColumn`, `LazyHorizontalGrid`, `LazyHorizontalStaggeredGrid`, `LazyLayout`, `LazyLayoutPinnableItem`, `LazyRow`, `LazyVerticalGrid`, `LazyVerticalStaggeredGrid`
- *pager*: `HorizontalPager`, `VerticalPager`
- *scrollbar*: `HorizontalScrollbar`, `VerticalScrollbar`
- *text*: `BasicSecureTextField`, `BasicText`, `BasicTextField`, `CursorHandle`, `DisableSelection`, `HandlePopup`, `SelectionContainer`, `SelectionContainerWithSelection`, `SelectionContainerWithState`, `SelectionHandle`, `SelectionHandleIcon`, `SimpleLayout`, `SmoothText`, `TextContextMenuArea`
- *tooltip_area*: `BoxWithTooltip`, `TooltipArea`

**Değiştiriciler**

- *(kök)*: `background`, `backgroundBrushWith`, `backgroundWith`, `border`, `borderBrush`, `borderStrokeWith`, `borderWith`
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

- *(kök)*: `AnimatedContent`, `AnimatedVisibility`, `ColumnScope.AnimatedVisibility`, `Crossfade`, `CustomizedLookaheadAnimationVisualDebugging`, `LookaheadAnimationVisualDebugging`, `RowScope.AnimatedVisibility`, `SharedTransitionLayout`, `SharedTransitionScope`

**Değiştiriciler**

- *(kök)*: `animateBounds`, `animateContentHeight`, `animateContentSize`

**Durum ve etkiler**

- *(kök)*: `animateColorAsState`, `animateDpAsState`, `animateFloatAsState`, `animateIntAsState`, `animateIntOffsetAsState`, `animateIntSizeAsState`, `animateOffsetAsState`, `animateRectAsState`, `animateSizeAsState`, `animateValueAsState`, `defaultDecayAnimationSpec`, `rememberInfiniteTransition`, `rememberSplineBasedDecay`, `rememberTransition`, `updateTransition`

### kompoz-animation-graphics — karşılığı androidx.compose.animation.graphics

**Oluşturulabilirler**

- *res*: `AnimatedImageVector.animatedVectorResource`

**Durum ve etkiler**

- *res*: `rememberAnimatedVectorPainter`

## material3

### kompoz-material3 — karşılığı androidx.compose.material3

**Oluşturulabilirler**

- *(kök)*: `AlertDialog`, `AppBarColumn`, `AppBarOverflowIndicator`, `AppBarRow`, `AppBarWithSearch`, `AssistChip`, `AssistChipWithChipBorder`, `AssistChipWithoutArrangement`, `Badge`, `BadgedBox`, `BasicAlertDialog`, `BottomAppBar`, `BottomSheet`, `BottomSheetScaffold`, `Button`, `ButtonGroup`, `Card`, `CenterAlignedTopAppBar`, `CheckableDropdownMenuItem`, `Checkbox`, `CircularProgressIndicator`, `CircularWavyProgressIndicator`, `ContainedLoadingIndicator`, `DatePicker`, `DatePickerDialog`, `DateRangePicker`, `DismissibleDrawerSheet`, `DismissibleNavigationDrawer`, `Divider`, `DockedSearchBar`, `DropdownMenu`, `DropdownMenuGroup`, `DropdownMenuItem`, `DropdownMenuPopup`, `ElevatedAssistChip`, `ElevatedAssistChipWithChipBorder`, `ElevatedAssistChipWithoutArrangement`, `ElevatedButton`, `ElevatedCard`, `ElevatedFilterChip`, `ElevatedFilterChipWithoutArrangement`, `ElevatedSuggestionChip`, `ElevatedSuggestionChipWithChipBorder`, `ElevatedSuggestionChipWithoutArrangement`, `ElevatedToggleButton`, `ExpandedDockedSearchBar`, `ExpandedDockedSearchBarWithGap`, `ExpandedFullScreenContainedSearchBar`, `ExpandedFullScreenSearchBar`, `ExposedDropdownMenuBox`, `ExtendedFloatingActionButton`, `FilledIconButton`, `FilledIconToggleButton`, `FilledTonalButton`, `FilledTonalIconButton`, `FilledTonalIconToggleButton`, `FilledTonalToggleButton`, `FilterChip`, `FilterChipWithoutArrangement`, `FlexibleBottomAppBar`, `FloatingActionButton`, `FloatingActionButtonMenu`, `HorizontalDivider`, `HorizontalFloatingToolbar`, `Icon`, `IconButton`, `IconToggleButton`, `InputChip`, `InputChipWithoutArrangement`, `Label`, `LargeExtendedFloatingActionButton`, `LargeFlexibleTopAppBar`, `LargeFloatingActionButton`, `LargeTopAppBar`, `LeadingIconTab`, `LinearProgressIndicator`, `LinearWavyProgressIndicator`, `ListItem`, `LoadingIndicator`, `MaterialExpressiveTheme`, `MaterialTheme`, `MediumExtendedFloatingActionButton`, `MediumFlexibleTopAppBar`, `MediumFloatingActionButton`, `MediumTopAppBar`, `ModalBottomSheet`, `ModalDrawerSheet`, `ModalNavigationDrawer`, `ModalWideNavigationRail`, `MultiChoiceSegmentedButtonRow`, `NavigationBar`, `NavigationDrawerItem`, `NavigationRail`, `NavigationRailItem`, `NumberField`, `OtpField`, `OutlinedButton`, `OutlinedCard`, `OutlinedIconButton`, `OutlinedIconToggleButton`, `OutlinedNumberField`, `OutlinedSecureTextField`, `OutlinedTextField`, `OutlinedToggleButton`, `PermanentDrawerSheet`, `PermanentNavigationDrawer`, `PrimaryScrollableTabRow`, `PrimaryTabRow`, `ProvideTextStyle`, `RadioButton`, `RangeSlider`, `RowScope.NavigationBarItem`, `Scaffold`, `Scrim`, `ScrollField`, `ScrollableTabRow`, `SearchBar`, `SecondaryScrollableTabRow`, `SecondaryTabRow`, `SecureTextField`, `SegmentedListItem`, `SelectableDropdownMenuItem`, `ShortNavigationBar`, `ShortNavigationBarItem`, `SingleChoiceSegmentedButtonRow`, `Slider`, `SmallExtendedFloatingActionButton`, `SmallFloatingActionButton`, `Snackbar`, `SnackbarHost`, `SplitButtonLayout`, `SuggestionChip`, `SuggestionChipWithChipBorder`, `SuggestionChipWithoutArrangement`, `Surface`, `SwipeToDismissBox`, `Switch`, `Tab`, `TabRow`, `Text`, `TextButton`, `TextField`, `TimeInput`, `TimePicker`, `TimePickerDialog`, `TimeScroll`, `ToggleButton`, `ToggleFloatingActionButton`, `TooltipBox`, `TopAppBar`, `TopSearchBar`, `TriStateCheckbox`, `TwoRowsTopAppBar`, `VerticalDivider`, `VerticalDragHandle`, `VerticalFloatingToolbar`, `VerticalSlider`, `VibrantTimePickerDialog`, `WideNavigationRail`, `WideNavigationRailItem`
- *carousel*: `HorizontalCenteredHeroCarousel`, `HorizontalMultiBrowseCarousel`, `HorizontalUncontainedCarousel`
- *pulltorefresh*: `PullToRefreshBox`

**Değiştiriciler**

- *(kök)*: `animateFloatingActionButton`, `animateFloatingActionButtonWith`, `animateIcon`, `floatingToolbarVerticalNestedScroll`, `indicatorLine`, `indicatorLineWith`, `minimumInteractiveComponentSize`, `nonInteractiveScrollbar`
- *carousel*: `carouselParallaxScrollEffect`
- *horizontal_center_optically*: `horizontalCenterOptically`, `horizontalCenterOpticallyOfWith`, `horizontalCenterOpticallyWith`
- *pulltorefresh*: `pullToRefresh`

**Durum ve etkiler**

- *(kök)*: `calculateWindowSizeClass`, `rememberBottomAppBarState`, `rememberBottomSheetScaffoldState`, `rememberBottomSheetState`, `rememberContainedSearchBarState`, `rememberDatePickerState`, `rememberDateRangePickerState`, `rememberDrawerState`, `rememberFloatingToolbarState`, `rememberModalBottomSheetState`, `rememberRangeSliderState`, `rememberScrollFieldState`, `rememberSearchBarScrollState`, `rememberSearchBarState`, `rememberSearchBarWithGapState`, `rememberSliderState`, `rememberStandardBottomSheetState`, `rememberSwipeToDismissBoxState`, `rememberTimePickerState`, `rememberTooltipState`, `rememberTopAppBarState`, `rememberWideNavigationRailState`
- *carousel*: `rememberCarouselState`
- *pulltorefresh*: `rememberPullToRefreshState`

## adaptive

### kompoz-material3-adaptive — karşılığı androidx.compose.material3.adaptive

**Oluşturulabilirler**

- *layout*: `LevitatedPaneScrim`, `ListDetailPaneScaffold`, `SupportingPaneScaffold`
- *navigation*: `NavigableListDetailPaneScaffold`, `NavigableSupportingPaneScaffold`, `ThreePaneScaffoldPredictiveBackHandler`

**Durum ve etkiler**

- *(kök)*: `collectFoldingFeaturesAsState`, `currentWindowAdaptiveInfo`, `currentWindowAdaptiveInfoV2`, `currentWindowDpSize`, `currentWindowSize`
- *layout*: `rememberDragToResizeState`, `rememberPaneExpansionState`
- *navigation*: `rememberListDetailPaneScaffoldNavigator`, `rememberListDetailPaneScaffoldNavigatorOfAny`, `rememberSupportingPaneScaffoldNavigator`, `rememberSupportingPaneScaffoldNavigatorOfAny`

### kompoz-material3-adaptive-navigation-suite — karşılığı androidx.compose.material3.adaptive.navigationsuite

**Oluşturulabilirler**

- *(kök)*: `NavigationSuite`, `NavigationSuiteItem`, `NavigationSuiteScaffold`, `NavigationSuiteScaffoldLayout`

**Durum ve etkiler**

- *(kök)*: `rememberNavigationSuiteScaffoldState`

### kompoz-scaling — karşılığı KompozR's own smooth scaling

**Oluşturulabilirler**

- *(kök)*: `AdaptiveRow`, `SmoothScaling`

**Değiştiriciler**

- *(kök)*: `minimumTargetSize`, `overflowPriority`, `readableWidth`, `smoothReflow`

**Durum ve etkiler**

- *(kök)*: `currentSmoothWindowSizeClass`, `fluid`, `rememberBreakpointIndex`, `smoothNavigationSuiteType`

## navigation

### kompoz-navigation — karşılığı androidx.navigation (navigation-compose)

**Oluşturulabilirler**

- *(kök)*: `DialogHost`, `NavHost`

**Durum ve etkiler**

- *(kök)*: `rememberNavController`

### kompoz-navigation3 — karşılığı androidx.navigation3

**Oluşturulabilirler**

- *runtime*: `ResultEffect`
- *scene*: `NavigationBackHandler`
- *ui*: `NavDisplay`

**Durum ve etkiler**

- *runtime*: `rememberDecoratedNavEntries`, `rememberNavBackStack`, `rememberResultEventBus`, `rememberResultEventBusNavEntryDecorator`, `rememberRetainedValuesStoreNavEntryDecorator`, `rememberSaveableStateHolderNavEntryDecorator`
- *scene*: `rememberNavigationEventState`, `rememberSceneState`
- *viewmodel*: `rememberViewModelStoreNavEntryDecorator`

### kompoz-navigationevent — karşılığı androidx.navigationevent, activity-compose's BackHandler

**Oluşturulabilirler**

- *(kök)*: `NavigationBackHandler`, `NavigationEventHandler`, `NavigationForwardHandler`

**Durum ve etkiler**

- *(kök)*: `rememberNavigationEventDispatcherOwner`, `rememberNavigationEventState`

## lifecycle

### kompoz-lifecycle — karşılığı androidx.lifecycle (+ viewmodel, savedstate)

**Oluşturulabilirler**

- *(kök)*: `LifecycleEventEffect`, `LifecycleResumeEffect`, `LifecycleStartEffect`

**Durum ve etkiler**

- *(kök)*: `dropUnlessResumed`, `dropUnlessStarted`, `rememberIsInPipMode`, `rememberIsTopResumedActivity`, `rememberLifecycleOwner`, `rememberViewModelStoreOwner`, `rememberViewModelStoreProvider`, `viewModel`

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

- *(kök)*: `WebView`

**Durum ve etkiler**

- *(kök)*: `rememberSaveableWebViewState`, `rememberWebViewJsBridge`, `rememberWebViewNavigator`, `rememberWebViewState`, `rememberWebViewStateWithHTMLData`, `rememberWebViewStateWithHTMLFile`

### kompoz-filekit — karşılığı FileKit

**Durum ve etkiler**

- *(kök)*: `filePickerLauncher`, `rememberDirectoryPickerLauncher`, `rememberFilePickerLauncher`, `rememberFileSaverLauncher`

### kompoz-media-player — karşılığı Nucleus's media-player

**Oluşturulabilirler**

- *(kök)*: `AutoUpdatingSubtitleDisplay`, `ComposeSubtitleLayer`, `SubtitleDisplay`, `VideoPlayerSurface`

**Durum ve etkiler**

- *(kök)*: `rememberVideoPlayerState`

### kompoz-media-transformer — karşılığı Media3's transformer

**Durum ve etkiler**

- *player*: `rememberCompositionPlayer`

### kompoz-media-session — karşılığı Nucleus's media-session

**Oluşturulabilirler**

- *(kök)*: `MediaSessionEffect`
- *library*: `MediaLibraryEffect`

### kompoz-audio-player — karşılığı Nucleus's audio-player

**Durum ve etkiler**

- *(kök)*: `rememberAudioPlayerLiveState`

### kompoz-audio-spectrum — KompozR'ın kendi

**Durum ve etkiler**

- *(kök)*: `rememberAudioSpectrum`

### kompoz-mpv — karşılığı libmpv (mpv's client and render API)

**Oluşturulabilirler**

- *(kök)*: `MpvPlayer`

**Durum ve etkiler**

- *(kök)*: `rememberMpvPlayerState`

### kompoz-richtext — karşılığı Compose Rich Editor

**Oluşturulabilirler**

- *(kök)*: `BasicRichText`, `BasicRichTextEditor`, `OutlinedRichTextEditor`, `RichText`, `RichTextEditor`

**Durum ve etkiler**

- *(kök)*: `rememberRichTextState`

### kompoz-markdown — karşılığı multiplatform-markdown-renderer

**Oluşturulabilirler**

- *(kök)*: `Markdown`

**Durum ve etkiler**

- *(kök)*: `buildMarkdownAnnotatedString`, `markdownColor`, `markdownComponents`, `markdownPadding`, `markdownTypography`

### kompoz-colorpicker — karşılığı colorpicker-compose

**Oluşturulabilirler**

- *(kök)*: `AlphaSlider`, `AlphaTile`, `BrightnessSlider`, `HsvColorPicker`, `HueSlider`, `ImageColorPicker`, `SaturationSlider`

**Durum ve etkiler**

- *(kök)*: `rememberColorPickerController`

### kompoz-qr — karşılığı qrose

**Oluşturulabilirler**

- *(kök)*: `QrScanner`

**Durum ve etkiler**

- *(kök)*: `rememberQrCodePainter`

### kompoz-reorderable — karşılığı Reorderable

**Oluşturulabilirler**

- *(kök)*: `ReorderableColumn`, `ReorderableItem`, `ReorderableRow`

**Değiştiriciler**

- *(kök)*: `draggableHandle`, `longPressDraggableHandle`

**Durum ve etkiler**

- *(kök)*: `rememberReorderableLazyGridState`, `rememberReorderableLazyListState`, `rememberReorderableLazyStaggeredGridState`

### kompoz-splitpane — karşılığı Compose Multiplatform's SplitPane

**Oluşturulabilirler**

- *(kök)*: `HorizontalSplitPane`, `VerticalSplitPane`

**Değiştiriciler**

- *(kök)*: `cursorForHorizontalResize`, `cursorForVerticalResize`, `markAsHandle`

**Durum ve etkiler**

- *(kök)*: `rememberSplitPaneState`

### kompoz-jewel — karşılığı Jewel's LazyTree

**Oluşturulabilirler**

- *(kök)*: `LazyTree`

**Durum ve etkiler**

- *(kök)*: `rememberTreeState`

### kompoz-datatable — karşılığı compose-data-table

**Oluşturulabilirler**

- *(kök)*: `DataTable`

**Durum ve etkiler**

- *(kök)*: `cell`, `rememberDataTableState`, `row`

### kompoz-vico — karşılığı Vico

**Oluşturulabilirler**

- *(kök)*: `CandlestickCartesianLayer.CandleProvider.rememberAbsolute`, `CandlestickCartesianLayer.CandleProvider.rememberAbsoluteRelative`, `CartesianChartHost`, `CartesianMarkerController.rememberShowOnHover`, `CartesianMarkerController.rememberShowOnPress`, `CartesianMarkerController.rememberToggleOnTap`, `HorizontalAxis.rememberBottom`, `HorizontalAxis.rememberTop`, `LineCartesianLayer.rememberLine`, `PieChartHost`, `ProvideVicoTheme`, `VerticalAxis.rememberEnd`, `VerticalAxis.rememberStart`

**Durum ve etkiler**

- *(kök)*: `rememberAxisGuidelineComponent`, `rememberAxisLabelComponent`, `rememberAxisLineComponent`, `rememberAxisTickComponent`, `rememberCandlestickCartesianLayer`, `rememberCartesianChart`, `rememberColumnCartesianLayer`, `rememberDefaultCartesianMarker`, `rememberFadingEdges`, `rememberHorizontalLegend`, `rememberLineCartesianLayer`, `rememberLineComponent`, `rememberM3VicoTheme`, `rememberPieChart`, `rememberPieRotationState`, `rememberShapeComponent`, `rememberTextComponent`, `rememberVerticalLegend`, `rememberVicoScrollState`, `rememberVicoZoomState`, `vicoTheme`

### kompoz-zoomable — karşılığı telephoto (zoomable)

**Değiştiriciler**

- *(kök)*: `zoomable`

**Durum ve etkiler**

- *(kök)*: `rememberZoomableState`

### kompoz-ratingbar — karşılığı compose-ratingbar

**Oluşturulabilirler**

- *(kök)*: `RatingBar`

### kompoz-kotstep — karşılığı KotStep

**Oluşturulabilirler**

- *(kök)*: `KotStep`

### kompoz-fluent — karşılığı compose-fluent-ui's BreadcrumbBar

**Oluşturulabilirler**

- *(kök)*: `BreadcrumbBar`, `BreadcrumbBarItem`, `LargeBreadcrumbBarItem`, `OverflowBreadcrumbBarItem`

**Durum ve etkiler**

- *(kök)*: `collectVisualState`

### kompoz-chiptextfield — karşılığı ChipTextField

**Oluşturulabilirler**

- *(kök)*: `BasicChipTextField`, `ChipTextField`, `CloseButton`, `OutlinedChipTextField`

**Durum ve etkiler**

- *(kök)*: `rememberChipTextFieldState`

### kompoz-sonner — karşılığı compose-sonner

**Oluşturulabilirler**

- *(kök)*: `ToastCloseButton`, `Toaster`

**Durum ve etkiler**

- *(kök)*: `rememberToasterState`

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

- *(kök)*: `DisclosedContent`, `Disclosure`, `DisclosureButton`, `UnstyledDisclosedContent`, `UnstyledDisclosure`, `UnstyledDisclosureButton`

## motion

### kompoz-motion — KompozR'ın kendi

**Oluşturulabilirler**

- *indicators*: `DotsProgressIndicator`, `GradientCircularProgressIndicator`, `PulsingLinearProgressIndicator`, `SegmentedLinearProgressIndicator`, `StripedLinearProgressIndicator`
- *thumbs*: `HaloThumb`, `MorphThumb`, `SunThumb`

## window frame

### kompoz-window-frame — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `WindowTitleBar`

## services

### kompoz-updater — karşılığı Play's in-app updates

**Oluşturulabilirler**

- *(kök)*: `AppUpdateCard`

**Durum ve etkiler**

- *(kök)*: `appUpdateStatus`, `rememberAppUpdateState`

### kompoz-folder-watch — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `FolderWatchEffect`

### kompoz-storage-volumes — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `StorageVolumeChangeHandler`

**Durum ve etkiler**

- *(kök)*: `rememberStorageVolumes`

### kompoz-file-manager-service — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `FileManagerService`

### kompoz-haptics — KompozR'ın kendi

**Durum ve etkiler**

- *(kök)*: `rememberHapticPlayer`

### kompoz-notifications — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `NotificationActionHandler`

**Durum ve etkiler**

- *(kök)*: `rememberNotification`

### kompoz-tray — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `Tray`

**Durum ve etkiler**

- *(kök)*: `rememberTrayState`

### kompoz-audio — KompozR'ın kendi

**Durum ve etkiler**

- *(kök)*: `rememberAudioOutputDevices`

## files

### kompoz-textviewer — KompozR'ın kendi

**Oluşturulabilirler**

- *(kök)*: `TextViewer`

**Durum ve etkiler**

- *(kök)*: `rememberTextViewerState`

### kompoz-pdf — karşılığı Android's PdfRenderer

**Oluşturulabilirler**

- *(kök)*: `PdfPageImage`

**Durum ve etkiler**

- *(kök)*: `rememberPdfDocument`, `rememberPdfPage`

---

Bunların dışında, dizinde olmayanlar: `kompoz-gpu` (çizici: Vulkan, Metal, WebGPU), `kompoz-platform`'un platformları (Wayland, X11, Win32, AppKit, Android, web, başsız), `kompoz-preview` (`#[preview]`, `@Preview`), `kompoz-material-icons-extended` (geniş simge takımı, `Icons.Filled.Tune`), Kotlin yazımı (`kompoz-kotlin`, `kompoz-kotlin-macro`) ve dil sunucusu (`kompoz-lsp`).
