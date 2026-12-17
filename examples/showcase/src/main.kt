// KompozR's showcase: its shell — the window's menu bar (on a desktop), the drawer, the navigation suite, the app bar
// that scrolls away, the snackbars, the about dialog — around its screens. Turn on the eye in the app bar (or the
// menu's Görünüm › Kompozisyonları göster) to see which parts actually run again.
//
// The screens are routes of a NavHost (Compose's typed routes: Kotlin's top-level @Serializable objects, common.kt's):
// home, the list and its items (a nested graph with its LikesViewModel), the components, Material and places.

// `window`: the desktop window it is in (Compose Desktop's FrameWindowScope: its menu bar), none on a phone.
@Kompozable
fun ShowcaseApp(window: FrameWindowScope? = null) {
    val system = isSystemInDarkTheme()
    var dark by remember { mutableStateOf(system) }
    // The system's, as it changes, until the switch is used: then the user's.
    var darkChosen by remember { mutableStateOf(false) }
    LaunchedEffect(system) {
        if (!darkChosen) dark = system
    }
    val colorSource = rememberSaveable { mutableStateOf(ColorSource.System) }  // Material You where the system has it
    var showRekompozitions by remember { mutableStateOf(false) }
    // The screens are routes of a NavHost; the tabs keep their own back stacks (and scroll
    // positions), saved while another tab is shown, as Compose's bottom navigation does.
    val nav = rememberNavController()
    val entry by nav.currentBackStackEntryAsState()
    val destination = entry?.destination
    val route = destination?.route ?: "home"
    val tab = when {
        destination?.hierarchy?.any { it.hasRoute<ListGraph>() } == true -> 1
        destination?.hierarchy?.any { it.hasRoute<Components>() } == true -> 2
        destination?.hierarchy?.any { it.hasRoute<Material>() } == true -> 3
        else -> 0
    }
    val tabs = navOptions {
        popUpTo<Home> { saveState = true }
        launchSingleTop = true
        restoreState = true
    }
    val goTab: (Int) -> Unit = { i ->
        when (i) {
            0 -> nav.navigate(Home, tabs)
            1 -> nav.navigate(ListGraph, tabs)
            2 -> nav.navigate(Components, tabs)
            else -> nav.navigate(Material, tabs)
        }
    }
    val listState = rememberLazyListState()
    val snackbar = remember { SnackbarHostState() }
    var overflow by remember { mutableStateOf(false) }
    // The whole app laid out right to left: the system language's direction at first, then the menu's.
    val systemDirection = LocalLayoutDirection.current
    var rightToLeft by remember { mutableStateOf(systemDirection == LayoutDirection.Rtl) }
    var about by remember { mutableStateOf(false) }
    val drawer = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    // The app bar scrolls away with the content and comes back when it scrolls the other way.
    val barScroll = TopAppBarDefaults.enterAlwaysScrollBehavior()
    // A new screen starts with the bar shown; the screen it was on keeps it as it was (after the app was ended
    // too: the screen seen last is saved).
    var seen by rememberSaveable { mutableStateOf(route) }
    LaunchedEffect(route) {
        if (seen != route) {
            barScroll.state.heightOffset = 0f
            barScroll.state.contentOffset = 0f
            seen = route
        }
    }
    val destinations = listOf("Ana sayfa" to Icons.Filled.Home, "Liste" to Icons.AutoMirrored.Filled.List,
                              "Bileşenler" to Icons.Filled.Star, "Material" to Icons.Filled.CheckCircle)
    val closeDrawer: () -> Unit = { scope.launch { drawer.close() } }
    var notified by remember { mutableStateOf(0) }
    // Picture-in-picture (Android): the video alone in the small window, as Compose apps show it — the video player
    // section's (LocalPipVideo), its player kept by its ViewModel —, else a small card saying what the app is on. The
    // app's UI leaves the composition meanwhile, its saveable state kept (the screen, its scroll position) for when it
    // comes back.
    val inPip = rememberIsInPipMode()
    val pipVideo = remember { PipVideoHolder() }
    val appState = rememberSaveableStateHolder()
    PauseWhenPipClosed(inPip, pipVideo)
    // The clipboard's texts and later launches, followed while the app runs (the components tab's Pano section shows
    // them).
    val clipboardHistory = remember { ClipboardHistory() }
    ClipboardHistoryEffects(clipboardHistory)

    // On a desktop (and the web), the window's menus and their shortcuts (Compose Desktop's MenuBar): drawn across the
    // window's top on Linux, Windows' and macOS's own menus there, a global menu where the desktop has one.
    window?.MenuBar {
        Menu("Dosya", mnemonic = 'D') {
            Item("Hakkında", shortcut = KeyShortcut(Key.F1), onClick = { about = true })
        }
        Menu("Görünüm", mnemonic = 'G') {
            CheckboxItem("Koyu tema", checked = dark, shortcut = KeyShortcut(Key.D, ctrl = true), onCheckedChange = {
                dark = it
                darkChosen = true
            })
            Separator()
            RadioButtonItem("Uygulamanın renkleri", selected = colorSource.value == ColorSource.App,
                            onClick = { colorSource.value = ColorSource.App })
            RadioButtonItem("Sistemin renkleri", selected = colorSource.value == ColorSource.System,
                            onClick = { colorSource.value = ColorSource.System })
            RadioButtonItem("Duvar kağıdının renkleri", selected = colorSource.value == ColorSource.Wallpaper,
                            onClick = { colorSource.value = ColorSource.Wallpaper })
            Separator()
            CheckboxItem("Sağdan sola", checked = rightToLeft, shortcut = KeyShortcut(Key.R, ctrl = true, shift = true),
                         onCheckedChange = { rightToLeft = it })
            Separator()
            CheckboxItem("Kompozisyonları göster", checked = showRekompozitions, onCheckedChange = { showRekompozitions = it })
        }
        Menu("Git", mnemonic = 'i') {
            val keys = listOf(Key.One, Key.Two, Key.Three, Key.Four)
            for (i in 0 until 4) {
                RadioButtonItem(destinations[i].first, selected = tab == i, shortcut = KeyShortcut(keys[i], ctrl = true),
                                onClick = { goTab(i) })
            }
            Separator()
            Item("Geri", enabled = nav.previousBackStackEntry != null, shortcut = KeyShortcut(Key.DirectionLeft, alt = true),
                 onClick = { nav.popBackStack() })
        }
    }

    val drawerContent: @Kompozable () -> Unit = {
        ModalDrawerSheet {
            Text("KompozR", modifier = Modifier.padding(16.dp, 8.dp, 16.dp, 16.dp), style = MaterialTheme.typography.titleLarge)
            for (i in 0 until 4) {
                val (label, icon) = destinations[i]
                NavigationDrawerItem(
                    label = { Text(label) },
                    selected = tab == i,
                    onClick = {
                        goTab(i)
                        closeDrawer()
                    },
                    icon = { Icon(icon, contentDescription = label) },
                    badge = if (i == 3) { { Badge { Text("Yeni") } } } else null)
            }
            HorizontalDivider(modifier = Modifier.padding(16.dp, 8.dp))
            NavigationDrawerItem(
                label = { Text("Hakkında") },
                selected = false,
                onClick = {
                    about = true
                    closeDrawer()
                },
                icon = { Icon(Icons.Filled.Info, contentDescription = "Hakkında") })
        }
    }

    val topBar: @Kompozable () -> Unit = {
        TopAppBar(
            // (one line, cut short where the window is too narrow, as Compose's AppBarSamples have their titles:
            // without it the title wraps a glyph a line over the actions there, in Compose too)
            title = { Text("KompozR", maxLines = 1, overflow = TextOverflow.Ellipsis) },
            navigationIcon = {
                IconButton(onClick = { scope.launch { drawer.open() } }) { Icon(Icons.Filled.Menu, contentDescription = "Menü") }
            },
            actions = {
                IconButton(onClick = {
                    dark = !dark
                    darkChosen = true
                }) { Icon(Icons.Filled.DarkMode, contentDescription = "Koyu tema") }
                IconButton(onClick = {
                    showRekompozitions = !showRekompozitions
                    scope.launch {
                        snackbar.showSnackbar(if (showRekompozitions) "Recomposition vurgusu açık" else "Recomposition vurgusu kapalı")
                    }
                }) {
                    Icon(Icons.Filled.Visibility, contentDescription = "Recomposition'ları göster",
                         tint = if (showRekompozitions) MaterialTheme.colorScheme.primary else LocalContentColor.current)
                }
                Box {  // the menu opens below its anchor, this Box
                    IconButton(onClick = { overflow = true }) { Icon(Icons.Filled.MoreVert, contentDescription = "Diğer seçenekler") }
                    DropdownMenu(expanded = overflow, onDismissRequest = { overflow = false }) {
                        DropdownMenuItem(
                            text = { Text("Hakkında") },
                            onClick = {
                                overflow = false
                                about = true
                            },
                            leadingIcon = { Icon(Icons.Filled.Info, contentDescription = "Hakkında") })
                        DropdownMenuItem(
                            text = { Text("Material bileşenleri") },
                            onClick = {
                                overflow = false
                                goTab(3)
                            },
                            leadingIcon = { Icon(Icons.Filled.CheckCircle, contentDescription = "Material") })
                        // LocalLayoutDirection: rows from the right, Start is the right, horizontal lists start there.
                        DropdownMenuItem(
                            text = { Text(if (rightToLeft) "Soldan sağa (LTR)" else "Sağdan sola (RTL)") },
                            onClick = {
                                overflow = false
                                rightToLeft = !rightToLeft
                            },
                            leadingIcon = { Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Yön") })
                    }
                }
            },
            scrollBehavior = barScroll)
    }

    val fab: @Kompozable () -> Unit = {
        if (destination?.hasRoute<Home>() == true) {
            ExtendedFloatingActionButton(
                onClick = {
                    // As Compose apps do: wait for how it went (with an action it stays until answered or closed).
                    // Every other one has a long action, which goes on a line of its own (see snackbarHost).
                    val longAction = notified++ % 2 == 1
                    scope.launch {
                        val result = snackbar.showSnackbar(
                            if (longAction) "Bildirimler kapalı; önemli haberleri kaçırabilirsiniz." else "Merhaba! Bu bir Snackbar.",
                            actionLabel = if (longAction) "Bildirimleri aç" else "Geri al",
                            withDismissAction = true)
                        if (result == SnackbarResult.ActionPerformed) snackbar.showSnackbar(if (longAction) "Bildirimler açıldı" else "Geri alındı")
                    }
                },
                icon = { Icon(Icons.Filled.Notifications, contentDescription = null) },
                text = { Text("Bildir") })
        } else if (destination?.hasRoute<ListAll>() == true) {
            ScrollToTopButton(listState)
        }
    }

    val screen: @Kompozable (PaddingValues) -> Unit = { padding ->
        // Clear of the bars; the keyboard only takes what the bars don't already cover. The navigation suite
        // consumes only its bar's insets, not the bar's height (as Compose's does), so the screen first finds what it
        // consumes from where it is in the window (recalculateWindowInsets: the bar below it, or the rail beside it);
        // otherwise the keyboard's padding would count the bar again and leave a band of its height above it.
        NavHost(
            navController = nav,
            startDestination = Home,
            modifier = Modifier.fillMaxSize().recalculateWindowInsets().padding(padding).consumeWindowInsets(padding).imePadding(),
            enterTransition = { fadeIn(animationSpec = tween(220, delayMillis = 60)) },
            exitTransition = { fadeOut(animationSpec = tween(120)) },
        ) {
            kompozable<Home> { HomeScreen(Modifier.fillMaxSize()) }
            // The list and its items: a nested graph, with a ViewModel of its own.
            navigation<ListGraph>(startDestination = ListAll) {
                kompozable<ListAll> { e ->
                    ListScreen(Modifier.fillMaxSize(), listState, nav, viewModel<LikesViewModel>(remember(e) { nav.getBackStackEntry<ListGraph>() }))
                }
                // Also opened by a link: `showcase kompoz://item/42`, an Android intent, or #item/42 on the web.
                kompozable<Item>(deepLinks = listOf(navDeepLink<Item>("kompoz://item"))) { e ->
                    ItemScreen(e.toRoute<Item>().n, nav, viewModel<LikesViewModel>(remember(e) { nav.getBackStackEntry<ListGraph>() }))
                }
            }
            kompozable<Components>(deepLinks = listOf(navDeepLink { uriPattern = "kompoz://components" })) {
                ComponentsScreen(Modifier.fillMaxSize())
            }
            kompozable<Material>(deepLinks = listOf(navDeepLink { uriPattern = "kompoz://material" })) {
                MaterialScreen(Modifier.fillMaxSize(), colorSource, nav)
            }
            kompozable<Places>(deepLinks = listOf(navDeepLink { uriPattern = "kompoz://places" })) {
                PlacesScreen(Modifier.fillMaxSize())
            }
        }
        if (about) {
            AlertDialog(
                onDismissRequest = { about = false },
                confirmButton = { TextButton(onClick = { about = false }) { Text("Tamam") } },
                icon = { Icon(Icons.Filled.Info, contentDescription = "Bilgi") },
                title = { Text("KompozR") },
                text = {
                    Text("Rust ile Jetpack Compose tarzı, çok platformlu bir uygulama platformu: Linux, Windows, macOS, " +
                             "Android ve web; arayüzü Kotlin'in sözdizimiyle de yazılır. Apache 2.0 lisanslı.\n\n" +
                             "İçindekiler: Noto Sans fontları (SIL OFL 1.1), resimler (assets/images/NOTICE.txt). " +
                             "Lisans metinleri uygulamanın licenses klasöründe.\n\n" +
                             "Çizen: " + activeGpuName())
                })
        }
    }

    val app: @Kompozable () -> Unit = {
        ModalNavigationDrawer(drawerContent = drawerContent, drawerState = drawer) {
            // The tabs where they suit the window, as M3 Expressive's: a short bar on a phone (its labels beside the
            // icons when it lies on its side), a wide rail on a wider window, expanded on a wide one —
            // smoothNavigationSuiteType: with the size classes' margin, and a rail only where the screen fits beside
            // it; the change of form glides (SmoothScaling).
            val navType = smoothNavigationSuiteType()
            NavigationSuiteScaffold(
                navigationSuiteType = navType,
                navigationItems = {
                    for (i in 0 until 4) {
                        val (label, icon) = destinations[i]
                        NavigationSuiteItem(selected = tab == i, onClick = { goTab(i) }, icon = { Icon(icon, contentDescription = null) },
                                            label = { Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis) }, navigationSuiteType = navType)
                    }
                },
                modifier = Modifier.fillMaxSize(),
            ) {
                Scaffold(
                    modifier = Modifier.fillMaxSize().nestedScroll(barScroll.nestedScrollConnection),
                    topBar = topBar,
                    floatingActionButton = fab,
                    // A snackbar of the app's own (here the standard one): a long action under the text.
                    snackbarHost = {
                        SnackbarHost(snackbar) { data ->
                            Snackbar(data, actionOnNewLine = (data.visuals.actionLabel?.length ?: 0) > 12)
                        }
                    },
                ) { padding -> screen(padding) }
            }
        }
    }

    // The colors from where the user chose, the app's own where that has none.
    val scheme = when {
        colorSource.value == ColorSource.System && isDynamicColorAvailable() -> if (dark) dynamicDarkColorScheme() else dynamicLightColorScheme()
        colorSource.value == ColorSource.Wallpaper && isWallpaperColorAvailable() -> if (dark) wallpaperDarkColorScheme() else wallpaperLightColorScheme()
        else -> if (dark) darkColorScheme() else lightColorScheme()
    }
    MaterialTheme(colorScheme = animateColorScheme(scheme)) {
        // The showcase speaks Turkish, and so do the library's own texts in it (LocalStrings).
        CompositionLocalProvider(
            LocalStrings provides Strings.turkish(),
            LocalShowRekompozitions provides showRekompozitions,
            LocalLayoutDirection provides (if (rightToLeft) LayoutDirection.Rtl else LayoutDirection.Ltr),
            LocalPipVideo provides pipVideo,
            LocalClipboardHistory provides clipboardHistory,
        ) {
            // (read in picture-in-picture alone: the section setting it doesn't compose the shell again)
            val video = if (inPip) pipVideo.playerState else null
            if (video != null) {
                PipVideo(video)
            } else if (inPip) {
                // The app's window made small without a video (the picture-in-picture section's button): what
                // matters alone, as Android's guidance has it — not the app's UI squeezed into the small window.
                PipAppCard(destinations[tab].first)
            } else {
                // The whole app scales smoothly (SmoothScaling): the window can't be made smaller than its screen
                // needs — no label wrapping, the home screen's cards whole, the button not over them —, the
                // navigation changing form glides. (No reflows of its own: its screens are laid out once, without a
                // lookahead pass.)
                appState.SaveableStateProvider("app") {
                    SmoothScaling(policy = SmoothScalingPolicy(reflow = false)) { app() }
                }
            }
        }
    }
}
