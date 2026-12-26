# KompozR's components

<!-- Written by `cargo xtask components-list` from the API index: don't edit by hand. -->

Every composable, modifier and state function of KompozR, grouped as Compose groups them, by crate and module. Names are Kotlin's, as Compose's documentation has them; in Rust a function's name is the same and a parameter's, a method's or a modifier's is in snake case (`fillMaxSize` → `fill_max_size`). This file is written by `cargo xtask components-list` from the API index (CI checks it), so it is what the crates have. Türkçesi: [components.tr.md](components.tr.md).

In all: 349 composables, 257 modifiers, 185 state and effects.

## runtime

### kompoz-runtime — follows androidx.compose.runtime (+ runtime-saveable, runtime-retain)

**Composables**

- *context*: `ReusableContent`, `ReusableContentHost`
- *local*: `KompozitionLocalProvider`, `KompozitionLocalProviderContext`
- *remember*: `DisposableEffect`, `SideEffect`
- *retain*: `LocalRetainedValuesStoreProvider`, `RetainedEffect`
- *saveable*: `ProvideSaveableStateRegistry`

### kompoz-coroutines — follows kotlinx.coroutines (Flow, Job, delay)

**Composables**

- *compose*: `LaunchedEffect`

**State and effects**

- *compose*: `produceState`

## ui

### kompoz-ui — follows androidx.compose.ui

**Composables**

- *back*: `BackHandler`, `PredictiveBackHandler`
- *clipboard_watch*: `ClipboardChangedEffect`
- *draw*: `Group`, `Path`, `RenderVectorGroup`
- *layout*: `Layout`, `LookaheadScope`, `MultiMeasureLayout`, `SubcomposeLayout`
- *platform_text_input*: `InterceptPlatformTextInput`
- *single_instance*: `SecondInstanceHandler`
- *window*: `Dialog`, `FullscreenEffect`, `Popup`, `Window`

**Modifiers**

- *activity_window*: `hideSystemBars`, `pictureInPictureSourceRectHint`, `screenBrightness`, `screenOrientation`, `windowColorMode`
- *draw*: `alpha`, `blur`, `blurSpecWith`, `blurXy`, `blurXyWith`, `clip`, `clipToBounds`, `drawBehind`, `drawWithCache`, `drawWithContent`, `dropShadow`, `graphicsLayer`, `graphicsLayerWith`, `innerShadow`, `paint`, `paintWith`, `recomposeHighlighter`, `rotate`, `scale`, `scaleXy`, `shadow`, `shadowWith`
- *focus*: `focusProperties`, `focusRequester`, `focusRestorer`, `focusRestorerWith`, `focusTarget`, `onFocusChanged`, `onFocusEvent`
- *input*: `nestedScroll`, `onInterceptKeyBeforeSoftKeyboard`, `onKeyEvent`, `onPointerEvent`, `onPreInterceptKeyBeforeSoftKeyboard`, `onPreRotaryScrollEvent`, `onPreviewKeyEvent`, `onRotaryScrollEvent`, `pointerHoverIcon`, `pointerInput`, `stylusHoverIcon`
- *layout*: `approachLayout`, `layout`, `layoutBounds`, `layoutId`, `onDrawnOverChanged`, `onFirstVisible`, `onFirstVisibleWith`, `onGloballyPositioned`, `onLayoutRectChanged`, `onLayoutRectChangedWith`, `onOcclusionsChanged`, `onPlaced`, `onSizeChanged`, `onVisibilityChanged`, `onVisibilityChangedWith`, `zIndex`
- *modifier*: `all`, `any`, `elements`, `foldIn`, `foldOut`, `isEmpty`, `then`, `thenElement`
- *platform*: `keepScreenOn`, `preferredFrameRate`, `secureWindow`, `sensitiveContent`, `systemGestureExclusion`, `systemGestureExclusionWith`
- *semantics*: `clearAndSetSemantics`, `semantics`, `semanticsWith`, `testTag`

**State and effects**

- *draw*: `rememberGraphicsLayer`, `rememberVectorPainter`
- *media_query*: `derivedMediaQuery`
- *permissions*: `rememberMultiplePermissionsState`, `rememberPermissionState`
- *text*: `rememberTextMeasurer`
- *window*: `rememberComponentRectPositionProvider`, `rememberCursorPositionProvider`, `rememberPopupPositionProviderAtPosition`, `rememberWindowState`

## foundation

### kompoz-foundation — follows androidx.compose.foundation

**Composables**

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

**Modifiers**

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

- *animated_content*: `AnimatedContent`
- *animated_visibility*: `AnimatedVisibility`, `ColumnScope.AnimatedVisibility`, `RowScope.AnimatedVisibility`
- *crossfade*: `Crossfade`
- *lookahead_debug*: `CustomizedLookaheadAnimationVisualDebugging`, `LookaheadAnimationVisualDebugging`
- *shared_transition*: `SharedTransitionLayout`, `SharedTransitionScope`

**Modifiers**

- *bounds*: `animateBounds`
- *content_size*: `animateContentHeight`, `animateContentSize`

**State and effects**

- *animate_as_state*: `animateColorAsState`, `animateDpAsState`, `animateFloatAsState`, `animateIntAsState`, `animateIntOffsetAsState`, `animateIntSizeAsState`, `animateOffsetAsState`, `animateRectAsState`, `animateSizeAsState`, `animateValueAsState`
- *infinite_transition*: `rememberInfiniteTransition`
- *spline_decay*: `defaultDecayAnimationSpec`, `rememberSplineBasedDecay`
- *transition*: `rememberTransition`, `updateTransition`

### kompoz-animation-graphics — follows androidx.compose.animation.graphics

**Composables**

- *res*: `AnimatedImageVector.animatedVectorResource`

**State and effects**

- *res*: `rememberAnimatedVectorPainter`

## material3

### kompoz-material3 — follows androidx.compose.material3

**Composables**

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

**Modifiers**

- *carousel*: `carouselParallaxScrollEffect`
- *floating_action_button*: `animateFloatingActionButton`, `animateFloatingActionButtonWith`
- *floating_action_button_menu*: `animateIcon`
- *floating_toolbar*: `floatingToolbarVerticalNestedScroll`
- *horizontal_center_optically*: `horizontalCenterOptically`, `horizontalCenterOpticallyOfWith`, `horizontalCenterOpticallyWith`
- *interactive_component_size*: `minimumInteractiveComponentSize`
- *pulltorefresh*: `pullToRefresh`
- *scrollbar*: `nonInteractiveScrollbar`
- *text_field*: `indicatorLine`, `indicatorLineWith`

**State and effects**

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

### kompoz-material3-adaptive — follows androidx.compose.material3.adaptive

**Composables**

- *layout*: `LevitatedPaneScrim`, `ListDetailPaneScaffold`, `SupportingPaneScaffold`
- *navigation*: `NavigableListDetailPaneScaffold`, `NavigableSupportingPaneScaffold`, `ThreePaneScaffoldPredictiveBackHandler`

**State and effects**

- *layout*: `rememberDragToResizeState`, `rememberPaneExpansionState`
- *navigation*: `rememberListDetailPaneScaffoldNavigator`, `rememberListDetailPaneScaffoldNavigatorOfAny`, `rememberSupportingPaneScaffoldNavigator`, `rememberSupportingPaneScaffoldNavigatorOfAny`
- *window_adaptive_info*: `currentWindowAdaptiveInfo`, `currentWindowAdaptiveInfoV2`, `currentWindowDpSize`, `currentWindowSize`

### kompoz-material3-adaptive-navigation-suite — follows androidx.compose.material3.adaptive.navigationsuite

**Composables**

- *navigation_suite_scaffold*: `NavigationSuite`, `NavigationSuiteItem`, `NavigationSuiteScaffold`, `NavigationSuiteScaffoldLayout`

**State and effects**

- *navigation_suite_scaffold*: `rememberNavigationSuiteScaffoldState`

### kompoz-scaling — follows KompozR's own smooth scaling

**Composables**

- *adaptive_row*: `AdaptiveRow`
- *scaling*: `SmoothScaling`

**Modifiers**

- *reflow*: `smoothReflow`
- *targets*: `minimumTargetSize`, `overflowPriority`, `readableWidth`

**State and effects**

- *fluid_values*: `fluid`
- *hysteresis*: `currentSmoothWindowSizeClass`, `rememberBreakpointIndex`
- *navigation*: `smoothNavigationSuiteType`

## navigation

### kompoz-navigation — follows androidx.navigation (navigation-compose)

**Composables**

- *compose*: `DialogHost`, `NavHost`

**State and effects**

- *compose*: `rememberNavController`

### kompoz-navigation3 — follows androidx.navigation3

**Composables**

- *runtime*: `ResultEffect`
- *scene*: `NavigationBackHandler`
- *ui*: `NavDisplay`

**State and effects**

- *runtime*: `rememberDecoratedNavEntries`, `rememberNavBackStack`, `rememberResultEventBus`, `rememberResultEventBusNavEntryDecorator`, `rememberSaveableStateHolderNavEntryDecorator`
- *scene*: `rememberNavigationEventState`, `rememberSceneState`
- *viewmodel*: `rememberViewModelStoreNavEntryDecorator`

### kompoz-navigationevent — follows androidx.navigationevent, activity-compose's BackHandler

**Composables**

- *compose*: `NavigationBackHandler`, `NavigationEventHandler`, `NavigationForwardHandler`

**State and effects**

- *compose*: `rememberNavigationEventDispatcherOwner`, `rememberNavigationEventState`

## lifecycle

### kompoz-lifecycle — follows androidx.lifecycle (+ viewmodel, savedstate)

**Composables**

- *compose*: `LifecycleEventEffect`, `LifecycleResumeEffect`, `LifecycleStartEffect`

**State and effects**

- *activity*: `rememberIsInPipMode`, `rememberIsTopResumedActivity`
- *compose*: `dropUnlessResumed`, `dropUnlessStarted`, `rememberLifecycleOwner`
- *viewmodel*: `rememberViewModelStoreOwner`, `rememberViewModelStoreProvider`, `viewModel`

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

- *web_view*: `WebView`

**State and effects**

- *bridge*: `rememberWebViewJsBridge`
- *navigator*: `rememberWebViewNavigator`
- *state*: `rememberSaveableWebViewState`, `rememberWebViewState`, `rememberWebViewStateWithHTMLData`, `rememberWebViewStateWithHTMLFile`

### kompoz-filekit — follows FileKit

**State and effects**

- *launcher*: `filePickerLauncher`, `rememberDirectoryPickerLauncher`, `rememberFilePickerLauncher`, `rememberFileSaverLauncher`

### kompoz-media-player — follows Nucleus's media-player

**Composables**

- *subtitle*: `AutoUpdatingSubtitleDisplay`, `ComposeSubtitleLayer`, `SubtitleDisplay`
- *surface*: `VideoPlayerSurface`

**State and effects**

- *state*: `rememberVideoPlayerState`

### kompoz-media-session — follows Nucleus's media-session

**Composables**

- *binding*: `MediaSessionEffect`
- *library*: `MediaLibraryEffect`

### kompoz-audio-player — follows Nucleus's audio-player

**State and effects**

- *(root)*: `rememberAudioPlayerLiveState`

### kompoz-mpv — follows libmpv (mpv's client and render API)

**Composables**

- *player*: `MpvPlayer`

**State and effects**

- *state*: `rememberMpvPlayerState`

### kompoz-richtext — follows Compose Rich Editor

**Composables**

- *editor*: `BasicRichText`, `BasicRichTextEditor`, `OutlinedRichTextEditor`, `RichText`, `RichTextEditor`

**State and effects**

- *state*: `rememberRichTextState`

### kompoz-markdown — follows multiplatform-markdown-renderer

**Composables**

- *markdown*: `Markdown`

**State and effects**

- *markdown*: `buildMarkdownAnnotatedString`
- *model*: `markdownColor`, `markdownComponents`, `markdownPadding`, `markdownTypography`

### kompoz-colorpicker — follows colorpicker-compose

**Composables**

- *picker*: `HsvColorPicker`, `ImageColorPicker`
- *slider*: `AlphaSlider`, `AlphaTile`, `BrightnessSlider`, `HueSlider`, `SaturationSlider`

**State and effects**

- *controller*: `rememberColorPickerController`

### kompoz-qr — follows qrose

**Composables**

- *scanner*: `QrScanner`

**State and effects**

- *painter*: `rememberQrCodePainter`

### kompoz-reorderable — follows Reorderable

**Composables**

- *collection*: `ReorderableItem`
- *linear*: `ReorderableColumn`, `ReorderableItem`, `ReorderableRow`

**Modifiers**

- *handle*: `draggableHandle`, `longPressDraggableHandle`

**State and effects**

- *collection*: `rememberReorderableLazyGridState`, `rememberReorderableLazyListState`, `rememberReorderableLazyStaggeredGridState`

### kompoz-splitpane — follows Compose Multiplatform's SplitPane

**Composables**

- *(root)*: `HorizontalSplitPane`, `VerticalSplitPane`

**Modifiers**

- *(root)*: `cursorForHorizontalResize`, `cursorForVerticalResize`, `markAsHandle`

**State and effects**

- *(root)*: `rememberSplitPaneState`

### kompoz-jewel — follows Jewel's LazyTree

**Composables**

- *lazy_tree*: `LazyTree`

**State and effects**

- *state*: `rememberTreeState`

### kompoz-datatable — follows compose-data-table

**Composables**

- *(root)*: `DataTable`

**State and effects**

- *(root)*: `cell`, `rememberDataTableState`, `row`

### kompoz-vico — follows Vico

**Composables**

- *cartesian*: `CandlestickCartesianLayer.CandleProvider.rememberAbsolute`, `CandlestickCartesianLayer.CandleProvider.rememberAbsoluteRelative`, `CartesianChartHost`, `CartesianMarkerController.rememberShowOnHover`, `CartesianMarkerController.rememberShowOnPress`, `CartesianMarkerController.rememberToggleOnTap`, `HorizontalAxis.rememberBottom`, `HorizontalAxis.rememberTop`, `LineCartesianLayer.rememberLine`, `VerticalAxis.rememberEnd`, `VerticalAxis.rememberStart`
- *common*: `ProvideVicoTheme`
- *pie*: `PieChartHost`

**State and effects**

- *cartesian*: `rememberAxisGuidelineComponent`, `rememberAxisLabelComponent`, `rememberAxisLineComponent`, `rememberAxisTickComponent`, `rememberCandlestickCartesianLayer`, `rememberCartesianChart`, `rememberColumnCartesianLayer`, `rememberDefaultCartesianMarker`, `rememberFadingEdges`, `rememberLineCartesianLayer`, `rememberVicoScrollState`, `rememberVicoZoomState`
- *common*: `rememberHorizontalLegend`, `rememberLineComponent`, `rememberM3VicoTheme`, `rememberShapeComponent`, `rememberTextComponent`, `rememberVerticalLegend`, `vicoTheme`
- *pie*: `rememberPieChart`, `rememberPieRotationState`

### kompoz-zoomable — follows telephoto (zoomable)

**Modifiers**

- *gestures*: `zoomable`

**State and effects**

- *state*: `rememberZoomableState`

### kompoz-ratingbar — follows compose-ratingbar

**Composables**

- *(root)*: `RatingBar`

### kompoz-kotstep — follows KotStep

**Composables**

- *(root)*: `KotStep`

### kompoz-fluent — follows compose-fluent-ui's BreadcrumbBar

**Composables**

- *breadcrumb*: `BreadcrumbBar`, `BreadcrumbBarItem`, `LargeBreadcrumbBarItem`, `OverflowBreadcrumbBarItem`

**State and effects**

- *breadcrumb*: `collectVisualState`

### kompoz-chiptextfield — follows ChipTextField

**Composables**

- *field*: `BasicChipTextField`, `ChipTextField`, `CloseButton`, `OutlinedChipTextField`

**State and effects**

- *(root)*: `rememberChipTextFieldState`

### kompoz-sonner — follows compose-sonner

**Composables**

- *toaster*: `ToastCloseButton`, `Toaster`

**State and effects**

- *state*: `rememberToasterState`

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

- *disclosure*: `DisclosedContent`, `Disclosure`, `DisclosureButton`, `UnstyledDisclosedContent`, `UnstyledDisclosure`, `UnstyledDisclosureButton`

## motion

### kompoz-motion — KompozR's own

**Composables**

- *indicators*: `DotsProgressIndicator`, `GradientCircularProgressIndicator`, `PulsingLinearProgressIndicator`, `SegmentedLinearProgressIndicator`, `StripedLinearProgressIndicator`
- *thumbs*: `HaloThumb`, `MorphThumb`, `SunThumb`

## services

### kompoz-folder-watch — KompozR's own

**Composables**

- *(root)*: `FolderWatchEffect`

### kompoz-storage-volumes — KompozR's own

**Composables**

- *(root)*: `StorageVolumeChangeHandler`

**State and effects**

- *(root)*: `rememberStorageVolumes`

### kompoz-haptics — KompozR's own

**State and effects**

- *(root)*: `rememberHapticPlayer`

### kompoz-notifications — KompozR's own

**Composables**

- *(root)*: `NotificationActionHandler`

**State and effects**

- *data*: `rememberNotification`

### kompoz-tray — KompozR's own

**Composables**

- *(root)*: `Tray`

**State and effects**

- *(root)*: `rememberTrayState`

## files

### kompoz-textviewer — KompozR's own

**Composables**

- *viewer*: `TextViewer`

**State and effects**

- *viewer*: `rememberTextViewerState`

### kompoz-pdf — follows Android's PdfRenderer

**Composables**

- *compose*: `PdfPageImage`

**State and effects**

- *compose*: `rememberPdfDocument`, `rememberPdfPage`

---

Besides these, in no index: `kompoz-gpu` (the renderer: Vulkan, Metal, WebGPU), `kompoz-platform`'s platforms (Wayland, X11, Win32, AppKit, Android, web, headless), `kompoz-preview` (`#[preview]`, `@Preview`), `kompoz-material-icons-extended` (the extended icons, `Icons.Filled.Tune`), the Kotlin syntax (`kompoz-kotlin`, `kompoz-kotlin-macro`) and the language server (`kompoz-lsp`).
