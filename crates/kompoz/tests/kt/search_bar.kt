// Material's search bars as Compose's samples write them: material3 1.5's SearchBarSamples.kt as written (its
// @Sampled/@Preview/@OptIn annotations left out; its imports kept: `motionScheme` is MaterialTheme's, imported), and
// each public search API by Kotlin's named arguments.

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import plyg.kompozr.animation.AnimatedVisibility
import plyg.kompozr.animation.slideIn
import plyg.kompozr.animation.slideOut
import plyg.kompozr.animation.tween
import plyg.kompozr.coroutines.rememberCoroutineScope
import plyg.kompozr.foundation.Arrangement
import plyg.kompozr.foundation.Column
import plyg.kompozr.foundation.LazyColumn
import plyg.kompozr.foundation.clickable
import plyg.kompozr.foundation.fillMaxWidth
import plyg.kompozr.foundation.padding
import plyg.kompozr.foundation.rememberScrollState
import plyg.kompozr.foundation.rememberTextFieldState
import plyg.kompozr.foundation.setTextAndPlaceCursorAtEnd
import plyg.kompozr.foundation.verticalScroll
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.IntOffset
import plyg.kompozr.graphics.dp
import plyg.kompozr.material.icons.core.AccountCircle
import plyg.kompozr.material.icons.core.ArrowBack
import plyg.kompozr.material.icons.core.Icons
import plyg.kompozr.material.icons.core.Menu
import plyg.kompozr.material.icons.core.Search
import plyg.kompozr.material.icons.core.Star
import plyg.kompozr.material.icons.extended.Mic
import plyg.kompozr.material3.AppBarWithSearch
import plyg.kompozr.material3.ExpandedDockedSearchBarWithGap
import plyg.kompozr.material3.ExpandedFullScreenContainedSearchBar
import plyg.kompozr.material3.ExpandedFullScreenSearchBar
import plyg.kompozr.material3.Icon
import plyg.kompozr.material3.IconButton
import plyg.kompozr.material3.ListItem
import plyg.kompozr.material3.ListItemDefaults
import plyg.kompozr.material3.MaterialTheme.motionScheme
import plyg.kompozr.material3.PlainTooltip
import plyg.kompozr.material3.SearchBar
import plyg.kompozr.material3.SearchBarDefaults
import plyg.kompozr.material3.SearchBarState
import plyg.kompozr.material3.SearchBarValue
import plyg.kompozr.material3.Text
import plyg.kompozr.material3.TooltipAnchorPosition
import plyg.kompozr.material3.TooltipBox
import plyg.kompozr.material3.TooltipDefaults
import plyg.kompozr.material3.rememberContainedSearchBarState
import plyg.kompozr.material3.rememberSearchBarScrollState
import plyg.kompozr.material3.rememberSearchBarState
import plyg.kompozr.material3.rememberSearchBarWithGapState
import plyg.kompozr.material3.rememberTooltipState
import plyg.kompozr.runtime.Kompozable
import plyg.kompozr.ui.Modifier
import plyg.kompozr.ui.clearAndSetSemantics
import plyg.kompozr.ui.nestedScroll

// ---- SearchBarSamples.kt ----

@Kompozable
fun SimpleSearchBarSample() {
    val searchBarState = rememberSearchBarState()
    val textFieldState = rememberTextFieldState()
    val scope = rememberCoroutineScope()
    val inputField =
        @Kompozable {
            SearchBarDefaults.InputField(
                textFieldState = textFieldState,
                searchBarState = searchBarState,
                onSearch = { scope.launch { searchBarState.animateToCollapsed() } },
                placeholder = {
                    Text(modifier = Modifier.clearAndSetSemantics {}, text = "Search")
                },
                leadingIcon = { SampleLeadingIcon(searchBarState, scope) },
                trailingIcon = { SampleTrailingIcon() },
            )
        }

    SearchBar(state = searchBarState, inputField = inputField)
    ExpandedFullScreenSearchBar(state = searchBarState, inputField = inputField) {
        SampleSearchResults(
            onResultClick = { result ->
                textFieldState.setTextAndPlaceCursorAtEnd(result)
                scope.launch { searchBarState.animateToCollapsed() }
            }
        )
    }
}

@Kompozable
fun FullScreenSearchBarScaffoldSample() {
    val textFieldState = rememberTextFieldState()
    val searchBarState = rememberContainedSearchBarState()
    val scope = rememberCoroutineScope()
    val scrollBehavior = SearchBarDefaults.enterAlwaysSearchBarScrollBehavior()
    val appBarWithSearchColors =
        SearchBarDefaults.appBarWithSearchColors(
            searchBarColors = SearchBarDefaults.containedColors(state = searchBarState)
        )
    val inputField =
        @Kompozable {
            SearchBarDefaults.InputField(
                textFieldState = textFieldState,
                searchBarState = searchBarState,
                colors = appBarWithSearchColors.searchBarColors.inputFieldColors,
                onSearch = { scope.launch { searchBarState.animateToCollapsed() } },
                placeholder = {
                    Text(modifier = Modifier.clearAndSetSemantics {}, text = "Search")
                },
                leadingIcon = { SampleLeadingIcon(searchBarState, scope) },
                trailingIcon = { SampleTrailingIcon() },
            )
        }

    Scaffold(
        modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
        topBar = {
            AppBarWithSearch(
                scrollBehavior = scrollBehavior,
                state = searchBarState,
                colors = appBarWithSearchColors,
                inputField = inputField,
                navigationIcon = { SampleNavigationIcon(searchBarState, isAnimated = true) },
                actions = { SampleActions(searchBarState, isAnimated = true) },
            )
            ExpandedFullScreenContainedSearchBar(
                state = searchBarState,
                inputField = inputField,
                colors = appBarWithSearchColors.searchBarColors,
            ) {
                SampleSearchResults(
                    onResultClick = { result ->
                        textFieldState.setTextAndPlaceCursorAtEnd(result)
                        scope.launch { searchBarState.animateToCollapsed() }
                    }
                )
            }
        },
    ) { padding ->
        LazyColumn(contentPadding = padding, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val list = List(100) { "Text $it" }
            items(count = list.size) {
                Text(
                    text = list[it],
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                )
            }
        }
    }
}

@Kompozable
fun DockedSearchBarScaffoldSample() {
    val textFieldState = rememberTextFieldState()
    val searchBarState = rememberSearchBarWithGapState()
    val scope = rememberCoroutineScope()
    val scrollBehavior = SearchBarDefaults.enterAlwaysSearchBarScrollBehavior()
    val appBarWithSearchColors = SearchBarDefaults.appBarWithSearchColors()
    val inputField =
        @Kompozable {
            SearchBarDefaults.InputField(
                textFieldState = textFieldState,
                searchBarState = searchBarState,
                colors = appBarWithSearchColors.searchBarColors.inputFieldColors,
                onSearch = { scope.launch { searchBarState.animateToCollapsed() } },
                placeholder = {
                    Text(modifier = Modifier.clearAndSetSemantics {}, text = "Search")
                },
                leadingIcon = { SampleLeadingIcon(searchBarState, scope) },
                trailingIcon = { SampleTrailingIcon() },
            )
        }

    Scaffold(
        modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
        topBar = {
            AppBarWithSearch(
                scrollBehavior = scrollBehavior,
                state = searchBarState,
                colors = appBarWithSearchColors,
                inputField = inputField,
                navigationIcon = { SampleNavigationIcon(searchBarState) },
                actions = { SampleActions(searchBarState) },
            )
            ExpandedDockedSearchBarWithGap(state = searchBarState, inputField = inputField) {
                SampleSearchResults(
                    onResultClick = { result ->
                        textFieldState.setTextAndPlaceCursorAtEnd(result)
                        scope.launch { searchBarState.animateToCollapsed() }
                    }
                )
            }
        },
    ) { padding ->
        LazyColumn(contentPadding = padding, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val list = List(100) { "Text $it" }
            items(count = list.size) {
                Text(
                    text = list[it],
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                )
            }
        }
    }
}

@Kompozable
private fun SampleSearchResults(onResultClick: (String) -> Unit, modifier: Modifier = Modifier) {
    Column(modifier.verticalScroll(rememberScrollState())) {
        repeat(10) { idx ->
            val resultText = "Suggestion $idx"
            ListItem(
                content = { Text(resultText) },
                supportingContent = { Text("Additional info") },
                leadingContent = { Icon(Icons.Filled.Star, contentDescription = null) },
                colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                modifier =
                    Modifier.clickable { onResultClick(resultText) }
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 4.dp),
            )
        }
    }
}

@Kompozable
private fun SampleLeadingIcon(searchBarState: SearchBarState, scope: CoroutineScope) =
    if (searchBarState.currentValue == SearchBarValue.Expanded) {
        TooltipBox(
            positionProvider =
                TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Above),
            tooltip = { PlainTooltip { Text("Back") } },
            state = rememberTooltipState(),
        ) {
            IconButton(onClick = { scope.launch { searchBarState.animateToCollapsed() } }) {
                Icon(Icons.AutoMirrored.Default.ArrowBack, contentDescription = "Back")
            }
        }
    } else {
        Icon(Icons.Default.Search, contentDescription = null)
    }

@Kompozable
private fun SampleTrailingIcon() =
    TooltipBox(
        positionProvider =
            TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Above),
        tooltip = { PlainTooltip { Text("Mic") } },
        state = rememberTooltipState(),
    ) {
        IconButton(onClick = { /* doSomething() */ }) {
            Icon(imageVector = Icons.Default.Mic, contentDescription = "Mic")
        }
    }

@Kompozable
private fun SampleNavigationIcon(state: SearchBarState, isAnimated: Boolean = false) =
    AnimatedVisibility(
        visible = !isAnimated || state.targetValue == SearchBarValue.Collapsed,
        enter =
            slideIn(
                animationSpec = motionScheme.fastSpatialSpec(),
                initialOffset = { IntOffset(-it.width, 0) },
            ),
        exit =
            slideOut(
                animationSpec = tween(durationMillis = 150, delayMillis = 0),
                targetOffset = { IntOffset(-it.width, 0) },
            ),
    ) {
        TooltipBox(
            positionProvider =
                TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Above),
            tooltip = { PlainTooltip { Text("Menu") } },
            state = rememberTooltipState(),
        ) {
            IconButton(onClick = { /* doSomething() */ }) {
                Icon(imageVector = Icons.Default.Menu, contentDescription = "Menu")
            }
        }
    }

@Kompozable
private fun SampleActions(state: SearchBarState, isAnimated: Boolean = false) =
    AnimatedVisibility(
        visible = !isAnimated || state.targetValue == SearchBarValue.Collapsed,
        enter =
            slideIn(
                animationSpec = motionScheme.fastSpatialSpec(),
                initialOffset = { IntOffset(it.width, 0) },
            ),
        exit =
            slideOut(
                animationSpec = tween(durationMillis = 150, delayMillis = 0),
                targetOffset = { IntOffset(it.width, 0) },
            ),
    ) {
        TooltipBox(
            positionProvider =
                TooltipDefaults.rememberTooltipPositionProvider(TooltipAnchorPosition.Above),
            tooltip = { PlainTooltip { Text("Account") } },
            state = rememberTooltipState(),
        ) {
            IconButton(onClick = { /* doSomething() */ }) {
                Icon(imageVector = Icons.Default.AccountCircle, contentDescription = "Account")
            }
        }
    }

// ---- each public search API by name ----

// The bars of a state and their expanded forms, the deprecated bars of a query, the states, the scroll behavior and
// SearchBarDefaults' members by Kotlin's names; what each gave handed to `seen`.
@Suppress("DEPRECATION")
@Kompozable
fun SearchBarsByName(form: Int, seen: (String) -> Unit) {
    val text = rememberTextFieldState()
    val state = rememberSearchBarState(
        initialValue = SearchBarValue.Collapsed,
        animationSpecForExpand = snap(),
        animationSpecForCollapse = snap(),
    )
    val contained = rememberContainedSearchBarState(initialValue = SearchBarValue.Collapsed)
    val withGap = rememberSearchBarWithGapState(initialValue = SearchBarValue.Collapsed)
    var expanded by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    val behavior = SearchBarDefaults.enterAlwaysSearchBarScrollBehavior(
        initialOffset = 0f,
        initialOffsetLimit = -Float.MAX_VALUE,
        initialContentOffset = 0f,
        canScroll = { true },
        snapAnimationSpec = spring(),
        flingAnimationSpec = rememberSplineBasedDecay(),
        reverseLayout = false,
    )
    // (1.6: the behavior of a scroll state, its offsets apart from it)
    val scrollState = rememberSearchBarScrollState(initialScrollOffsetLimit = -100f, initialScrollOffset = -20f)
    val stateBehavior = SearchBarDefaults.enterAlwaysSearchBarScrollBehavior(scrollState = scrollState, canScroll = { true })
    val colors = SearchBarDefaults.colors(
        containerColor = Color.Red,
        dividerColor = Color.Blue,
        inputFieldColors = SearchBarDefaults.inputFieldColors(focusedTextColor = Color.Green),
    )
    val appBarColors = SearchBarDefaults.appBarWithSearchColors(
        searchBarColors = colors,
        scrolledSearchBarContainerColor = Color.Gray,
        appBarContainerColor = Color.White,
        scrolledAppBarContainerColor = Color.Black,
        appBarNavigationIconColor = Color.Cyan,
        appBarActionIconColor = Color.Magenta,
    )
    seen("colors ${colors.containerColor == Color.Red} ${colors.dividerColor == Color.Blue} ${colors.inputFieldColors.focusedTextColor == Color.Green}")
    seen("app bar ${appBarColors.searchBarColors == colors} ${appBarColors.appBarActionIconColor == Color.Magenta}")
    seen("contained ${SearchBarDefaults.containedColors(state = contained).containerColor == SearchBarDefaults.collapsedContainedSearchBarColor}")
    val copied = colors.copy(containerColor = Color.Yellow, inputFieldColors = colors.inputFieldColors)
    seen("copy ${copied.containerColor == Color.Yellow && copied.dividerColor == Color.Blue}")
    val made = SearchBarColors(containerColor = Color.Red, dividerColor = Color.Blue, inputFieldColors = colors.inputFieldColors)
    val old = SearchBarColors(containerColor = Color.Red, dividerColor = Color.Blue)
    seen("made ${made == colors} ${old.inputFieldColors.focusedTextColor == Color.Unspecified}")
    val appMade = AppBarWithSearchColors(
        searchBarColors = colors,
        scrolledSearchBarContainerColor = Color.Gray,
        appBarContainerColor = Color.White,
        scrolledAppBarContainerColor = Color.Black,
        appBarNavigationIconColor = Color.Cyan,
        appBarActionIconColor = Color.Magenta,
    )
    val appOld = AppBarWithSearchColors(
        searchBarColors = colors,
        appBarContainerColor = Color.White,
        appBarNavigationIconColor = Color.Cyan,
        appBarActionIconColor = Color.Magenta,
    )
    seen("app made ${appMade == appBarColors} ${appOld.scrolledAppBarContainerColor == Color.Unspecified}")
    seen(
        "defaults ${SearchBarDefaults.TonalElevation} ${SearchBarDefaults.ShadowElevation} ${SearchBarDefaults.Elevation} " +
            "${SearchBarDefaults.InputFieldHeight} ${SearchBarDefaults.dockedDropdownGapSize} " +
            "${SearchBarDefaults.AppBarContentPadding == PaddingValues(0.dp)} " +
            "${SearchBarDefaults.inputFieldShape == CircleShape} ${SearchBarDefaults.fullScreenShape == RectangleShape} " +
            "${SearchBarDefaults.dockedShape == MaterialTheme.shapes.extraLarge} " +
            "${SearchBarDefaults.dockedDropdownShape == RoundedCornerShape(12.dp)} " +
            "${SearchBarDefaults.dockedDropdownScrimColor != Color.Unspecified} " +
            "${SearchBarDefaults.fullScreenContainedSearchBarColor == MaterialTheme.colorScheme.surfaceContainerLow}"
    )
    val insets = SearchBarDefaults.windowInsets
    val fullScreenInsets = SearchBarDefaults.fullScreenWindowInsets
    seen("insets ${insets.getTop(LocalDensity.current)} ${fullScreenInsets.getTop(LocalDensity.current)}")
    seen("state ${state.currentValue} ${state.targetValue} ${state.progress} ${state.isAnimating} ${withGap.currentValue}")
    seen("behavior ${behavior.scrollState.scrollOffset} ${behavior.scrollState.contentOffset}")
    seen("scroll state ${stateBehavior.scrollState == scrollState} ${scrollState.scrollOffsetLimit} ${scrollState.scrollOffset}")
    val spec: AnimationSpec<Float> = snap()
    val saved = rememberSaveable(
        saver = SearchBarState.Saver(
            animationSpecForExpand = spec,
            animationSpecForCollapse = spec,
            animationSpecForContentFadeIn = spec,
            animationSpecForContentFadeOut = spec,
        )
    ) {
        SearchBarState(
            initialValue = SearchBarValue.Expanded,
            animationSpecForExpand = spec,
            animationSpecForCollapse = spec,
            animationSpecForContentFadeIn = spec,
            animationSpecForContentFadeOut = spec,
        )
    }
    seen("made state ${saved.currentValue} ${saved.progress}")
    val field = @Kompozable {
        SearchBarDefaults.InputField(
            textFieldState = text,
            searchBarState = state,
            onSearch = { seen("searched $it") },
            modifier = Modifier.testTag("alan"),
            enabled = true,
            readOnly = false,
            textStyle = LocalTextStyle.current,
            placeholder = { Text("Ara") },
            leadingIcon = { Icon(Icons.Default.Search, contentDescription = null) },
            trailingIcon = null,
            prefix = null,
            suffix = null,
            inputTransformation = null,
            outputTransformation = null,
            scrollState = rememberScrollState(),
            shape = SearchBarDefaults.inputFieldShape,
            colors = SearchBarDefaults.inputFieldColors(),
            interactionSource = null,
            keyboardOptions = KeyboardOptions.Default,
            lineLimits = TextFieldLineLimits.SingleLine,
        )
    }
    Column {
        when (form) {
            0 -> {
                SearchBar(
                    state = state,
                    inputField = field,
                    modifier = Modifier.testTag("durum"),
                    shape = SearchBarDefaults.inputFieldShape,
                    colors = colors,
                    tonalElevation = SearchBarDefaults.TonalElevation,
                    shadowElevation = SearchBarDefaults.ShadowElevation,
                )
                ExpandedFullScreenSearchBar(
                    state = state,
                    inputField = field,
                    modifier = Modifier,
                    collapsedShape = SearchBarDefaults.inputFieldShape,
                    colors = colors,
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                    windowInsets = { SearchBarDefaults.fullScreenWindowInsets },
                    properties = DialogProperties(),
                ) {
                    Text("tam ekran", Modifier.weight(1f))
                }
            }
            1 -> {
                AppBarWithSearch(
                    state = state,
                    inputField = field,
                    modifier = Modifier.testTag("çubuk"),
                    navigationIcon = { Icon(Icons.Default.Menu, contentDescription = "Menü") },
                    actions = { Icon(Icons.Default.AccountCircle, contentDescription = "Hesap", Modifier.weight(1f)) },
                    shape = SearchBarDefaults.inputFieldShape,
                    colors = appBarColors,
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                    contentPadding = SearchBarDefaults.AppBarContentPadding,
                    windowInsets = SearchBarDefaults.windowInsets,
                    scrollBehavior = behavior,
                )
                TopSearchBar(
                    state = state,
                    inputField = field,
                    modifier = Modifier.testTag("üst"),
                    shape = SearchBarDefaults.inputFieldShape,
                    colors = colors,
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                    windowInsets = SearchBarDefaults.windowInsets,
                    scrollBehavior = null,
                )
                ExpandedDockedSearchBar(
                    state = state,
                    inputField = field,
                    modifier = Modifier,
                    shape = SearchBarDefaults.dockedShape,
                    colors = colors,
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                    properties = PopupProperties(focusable = true, clippingEnabled = false),
                ) {
                    Text("yerleşik", Modifier.weight(1f))
                }
            }
            2 -> {
                SearchBar(state = contained, inputField = {
                    SearchBarDefaults.InputField(textFieldState = text, searchBarState = contained, onSearch = {})
                })
                ExpandedFullScreenContainedSearchBar(
                    state = contained,
                    inputField = { SearchBarDefaults.InputField(textFieldState = text, searchBarState = contained, onSearch = {}) },
                    modifier = Modifier,
                    collapsedShape = SearchBarDefaults.inputFieldShape,
                    colors = SearchBarDefaults.containedColors(state = contained),
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                    windowInsets = { SearchBarDefaults.fullScreenWindowInsets },
                    properties = DialogProperties(),
                ) {
                    Text("içeren", Modifier.weight(1f))
                }
                SearchBar(state = withGap, inputField = {
                    SearchBarDefaults.InputField(textFieldState = text, searchBarState = withGap, onSearch = {})
                }, modifier = Modifier.testTag("aralıklı"))
                ExpandedDockedSearchBarWithGap(
                    state = withGap,
                    inputField = { SearchBarDefaults.InputField(textFieldState = text, searchBarState = withGap, onSearch = {}) },
                    modifier = Modifier,
                    shape = SearchBarDefaults.dockedShape,
                    dropdownShape = SearchBarDefaults.dockedDropdownShape,
                    dropdownGapSize = SearchBarDefaults.dockedDropdownGapSize,
                    dropdownScrimColor = SearchBarDefaults.dockedDropdownScrimColor,
                    colors = colors,
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                    properties = PopupProperties(focusable = true, clippingEnabled = false),
                ) {
                    Text("aralıklı sonuç", Modifier.weight(1f))
                }
            }
            3 -> {
                SearchBar(
                    inputField = {
                        SearchBarDefaults.InputField(
                            state = text,
                            onSearch = { seen("searched $it") },
                            expanded = expanded,
                            onExpandedChange = { expanded = it },
                            modifier = Modifier.testTag("alan"),
                            enabled = true,
                            readOnly = false,
                            textStyle = LocalTextStyle.current,
                            placeholder = { Text("Ara") },
                            leadingIcon = null,
                            trailingIcon = null,
                            prefix = null,
                            suffix = null,
                            inputTransformation = null,
                            outputTransformation = null,
                            scrollState = rememberScrollState(),
                            shape = SearchBarDefaults.inputFieldShape,
                            colors = SearchBarDefaults.inputFieldColors(),
                            interactionSource = null,
                        )
                    },
                    expanded = expanded,
                    onExpandedChange = { expanded = it },
                    modifier = Modifier.testTag("genişleyen"),
                    shape = SearchBarDefaults.inputFieldShape,
                    colors = colors,
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                    windowInsets = SearchBarDefaults.windowInsets,
                ) {
                    Text("öneri", Modifier.weight(1f))
                }
            }
            4 -> {
                DockedSearchBar(
                    inputField = {
                        SearchBarDefaults.InputField(
                            query = query,
                            onQueryChange = { query = it },
                            onSearch = { seen("searched $it") },
                            expanded = expanded,
                            onExpandedChange = { expanded = it },
                            modifier = Modifier.testTag("alan"),
                            enabled = true,
                            placeholder = { Text("Ara") },
                            leadingIcon = null,
                            trailingIcon = null,
                            colors = SearchBarDefaults.inputFieldColors(),
                            interactionSource = null,
                        )
                    },
                    expanded = expanded,
                    onExpandedChange = { expanded = it },
                    modifier = Modifier.testTag("yerleşik"),
                    shape = SearchBarDefaults.dockedShape,
                    colors = colors,
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                ) {
                    Text("öneri", Modifier.weight(1f))
                }
            }
            5 -> {
                SearchBar(
                    query = query,
                    onQueryChange = { query = it },
                    onSearch = { seen("searched $it") },
                    active = expanded,
                    onActiveChange = { expanded = it },
                    modifier = Modifier.testTag("eski"),
                    enabled = true,
                    placeholder = { Text("Ara") },
                    leadingIcon = null,
                    trailingIcon = null,
                    shape = SearchBarDefaults.inputFieldShape,
                    colors = colors,
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                    windowInsets = SearchBarDefaults.windowInsets,
                    interactionSource = null,
                ) {
                    Text("öneri", Modifier.weight(1f))
                }
            }
            else -> {
                DockedSearchBar(
                    query = query,
                    onQueryChange = { query = it },
                    onSearch = { seen("searched $it") },
                    active = expanded,
                    onActiveChange = { expanded = it },
                    modifier = Modifier.testTag("eski yerleşik"),
                    enabled = true,
                    placeholder = { Text("Ara") },
                    leadingIcon = null,
                    trailingIcon = null,
                    shape = SearchBarDefaults.dockedShape,
                    colors = colors,
                    tonalElevation = 0.dp,
                    shadowElevation = 0.dp,
                    interactionSource = null,
                ) {
                    Text("öneri", Modifier.weight(1f))
                }
            }
        }
    }
}
