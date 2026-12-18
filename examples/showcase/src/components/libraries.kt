// Components screen: the libraries KompozR brings with the same APIs as their Compose originals — chips typed in a
// field (dokar3's ChipTextField), accordions (Compose Unstyled), placeholders and shimmer, toasts (compose-sonner),
// zooming (telephoto), rating bars, steppers (KotStep), breadcrumbs (compose-fluent-ui), color pickers
// (colorpicker-compose), web pages (compose-webview-multiplatform) and QR codes (qrose, and KompozR's scanner).

// A tag of one's own: a chip with a color of its own, the dot before it.
class TagChip(text: String, val tint: Color) : Chip(text)

// ChipTextField: tags typed one after another (Enter), each a chip edited where it is, removed with its × or
// Backspace; chips of a class of one's own with a dot of their color before them.
@Kompozable
fun ChipTextFieldSection() {
    val cs = MaterialTheme.colorScheme
    val tags = rememberChipTextFieldState(chips = listOf(TagChip("kompozr", cs.primary), TagChip("rust", cs.tertiary)))
    var value by remember { mutableStateOf("") }
    Section("ChipTextField") {
        Text("Yazıp Enter'a basın: her etiket bir çip olur; çipi tıklayıp düzenleyin, × ya da Backspace ile silin.",
             color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        OutlinedChipTextField(state = tags, value = value, onValueChange = { value = it },
                              onSubmit = { text -> TagChip(text, cs.secondary) }, label = { Text("Etiketler") },
                              chipLeadingIcon = { chip -> Box(modifier = Modifier.padding(4.dp).size(8.dp).background(chip.tint, CircleShape)) },
                              modifier = Modifier.fillMaxWidth())
        Text("${tags.chips.size} etiket: ${tags.chips.joinToString { it.text }}", style = MaterialTheme.typography.bodyMedium)
    }
}

// The questions the accordion answers.
private val faq: List<Pair<String, String>> = listOf(
    "KompozR nedir?" to "Jetpack Compose gibi yazılan, Rust için çok platformlu bir uygulama platformu.",
    "Hangi platformlarda çalışır?" to "Linux, Windows, macOS, Android ve web.",
    "Kotlin mi, Rust mı?" to "İkisi de: bu ekranlar Kotlin'in sözdizimiyle yazıldı ve derlenirken Rust'a çevrilir; aynı API Rust'tan da kullanılır.")

// Disclosure: an accordion, one section open at a time, its arrow turning as it opens.
@Kompozable
fun DisclosureSection() {
    var open by remember { mutableStateOf(0) }
    Section("Disclosure (Compose Unstyled)") {
        faq.forEachIndexed { i, qa ->
            val turn by animateFloatAsState(if (open == i) 180f else 0f)
            Disclosure(expanded = open == i, onExpandedChange = { open = if (it) i else -1 }) {
                DisclosureButton(modifier = Modifier.fillMaxWidth(), contentPadding = PaddingValues(12.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(qa.first, style = MaterialTheme.typography.titleSmall, modifier = Modifier.weight(1f))
                        Icon(Icons.Filled.KeyboardArrowDown, contentDescription = null, modifier = Modifier.rotate(turn))
                    }
                }
                DisclosedContent(enter = expandVertically(), exit = shrinkVertically()) {
                    Text(qa.second, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(12.dp, 0.dp, 12.dp, 12.dp))
                }
            }
            HorizontalDivider()
        }
    }
}

// Placeholders while a profile "loads" (a button loads it again), and a shimmering skeleton list in step.
@Kompozable
fun PlaceholderSection() {
    var loading by remember { mutableStateOf(true) }
    LaunchedEffect(loading) {
        if (loading) {
            delay(2500)
            loading = false
        }
    }
    val shimmer = rememberShimmer(shimmerBounds = ShimmerBounds.Window)
    val cs = MaterialTheme.colorScheme
    Section("Modifier.placeholder · Modifier.shimmer") {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(modifier = Modifier.size(48.dp).placeholder(visible = loading, shape = CircleShape, highlight = PlaceholderHighlight.shimmer())
                .background(cs.primaryContainer, CircleShape))
            Column(modifier = Modifier.padding(12.dp, 0.dp, 0.dp, 0.dp)) {
                Text("Ada Lovelace", style = MaterialTheme.typography.titleMedium,
                     modifier = Modifier.placeholder(visible = loading, highlight = PlaceholderHighlight.shimmer()))
                Text("Matematikçi, ilk programcı", style = MaterialTheme.typography.bodyMedium,
                     modifier = Modifier.padding(0.dp, 4.dp, 0.dp, 0.dp).placeholder(visible = loading, highlight = PlaceholderHighlight.fade()))
            }
        }
        TextButton(onClick = { loading = true }) { Text("Yeniden yükle") }
        repeat(3) {
            Row(modifier = Modifier.shimmer(shimmer).padding(0.dp, 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(modifier = Modifier.size(40.dp).background(cs.surfaceContainerHighest, CircleShape))
                Column(modifier = Modifier.padding(12.dp, 0.dp, 0.dp, 0.dp)) {
                    Box(modifier = Modifier.size(160.dp, 14.dp).background(cs.surfaceContainerHighest, RoundedCornerShape(4.dp)))
                    Box(modifier = Modifier.padding(0.dp, 6.dp, 0.dp, 0.dp).size(100.dp, 12.dp).background(cs.surfaceContainerHighest, RoundedCornerShape(4.dp)))
                }
            }
        }
    }
}

// Toasts: one of each type (rich colors), one with an action, one updated in place; the toaster at the bottom of
// the window, over everything.
@Kompozable
fun ToastSection() {
    val toaster = rememberToasterState()
    var count by remember { mutableStateOf(0) }
    Section("Toaster (compose-sonner)") {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { toaster.show("Kaydedildi", type = ToastType.Success) }) { Text("Başarılı") }
            OutlinedButton(onClick = { toaster.show("Bağlantı yavaş", type = ToastType.Warning) }) { Text("Uyarı") }
            OutlinedButton(onClick = { toaster.show("Yüklenemedi", type = ToastType.Error) }) { Text("Hata") }
            OutlinedButton(onClick = {
                count++
                toaster.show("$count dosya silindi", action = TextToastAction("Geri al") { count = 0 }, duration = 6.seconds)
            }) { Text("Eylemli") }
            OutlinedButton(onClick = { toaster.show("Yükleniyor…", id = "yükleme", type = ToastType.Info, duration = 2.seconds) }) {
                Text("Güncellenen")
            }
        }
    }
    Toaster(state = toaster, richColors = true, showCloseButton = true)
}

// Zoomable (telephoto's Modifier.zoomable): a map pinched, panned, flung, double-tapped (in and back out) or zoomed
// with one finger (a double tap held and dragged); Ctrl and = or -, and Alt and the wheel, once clicked. How far it
// is zoomed under it; buttons zoom from code.
@Kompozable
fun ZoomableSection() {
    val zoomableState = rememberZoomableState(zoomSpec = ZoomSpec(maxZoomFactor = 6f))
    val scope = rememberCoroutineScope()
    val focus = remember { FocusRequester() }
    val cs = MaterialTheme.colorScheme
    Section("Modifier.zoomable (telephoto)") {
        Box(modifier = Modifier.fillMaxWidth().height(240.dp).clip(RoundedCornerShape(12.dp))) {
            Canvas(modifier = Modifier.fillMaxSize().focusRequester(focus).zoomable(zoomableState, onClick = { focus.requestFocus() })) {
                drawRect(cs.surfaceContainerHighest)
                drawRect(Color(0x734F8FBF), topLeft = Offset(0f, size.height * 0.62f), size = Size(size.width, size.height * 0.38f))
                drawRoundRect(Color(0x806FAF6F), topLeft = Offset(size.width * 0.55f, size.height * 0.12f),
                              size = Size(size.width * 0.3f, size.height * 0.2f), cornerRadius = CornerRadius(24.dp.toPx()))
                for (i in 1 until 6) {
                    drawLine(cs.outlineVariant, start = Offset(size.width * i / 6, 0f), end = Offset(size.width * i / 6 - 40.dp.toPx(), size.height),
                             strokeWidth = 3.dp.toPx())
                    drawLine(cs.outlineVariant, start = Offset(0f, size.height * i / 8), end = Offset(size.width, size.height * i / 8 + 30.dp.toPx()),
                             strokeWidth = 2.dp.toPx())
                }
                for (p in listOf(Offset(0.3f, 0.3f), Offset(0.7f, 0.45f), Offset(0.45f, 0.55f), Offset(0.2f, 0.5f))) {
                    drawCircle(cs.error, radius = 6.dp.toPx(), center = Offset(size.width * p.x, size.height * p.y))
                    drawCircle(Color.White, radius = 2.5f.dp.toPx(), center = Offset(size.width * p.x, size.height * p.y))
                }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Yakınlık %${((zoomableState.zoomFraction ?: 0f) * 100).roundToInt()}", modifier = Modifier.weight(1f))
            OutlinedButton(onClick = { scope.launch { zoomableState.zoomTo(zoomFactor = 2f) } }) { Text("2×") }
            OutlinedButton(onClick = { scope.launch { zoomableState.resetZoom() } }) { Text("Sıfırla") }
        }
    }
}

// RatingBar (compose-ratingbar's): stars pressed or dragged across, by whole stars or halves; what was let go on
// under them; an indicator showing a fraction of a star.
@Kompozable
fun RatingSection() {
    var rating by remember { mutableStateOf(3f) }
    var halves by remember { mutableStateOf(2.5f) }
    var saved by remember { mutableStateOf("—") }
    Section("RatingBar") {
        RatingBar(value = rating, onValueChange = { rating = it }) { saved = "$it" }
        RatingBar(value = halves, stepSize = StepSize.HALF, style = RatingBarStyle.Fill(), onValueChange = { halves = it }) { saved = "$it" }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            RatingBar(value = 4.3f, isIndicator = true, size = 18.dp, spaceBetween = 1.dp, style = RatingBarStyle.Fill(),
                      onValueChange = {}, onRatingChanged = {})
            Text("4,3 (1.284 değerlendirme)", style = MaterialTheme.typography.bodyMedium)
        }
        Text("Son verilen: $saved", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
    }
}

// KotStep: a checkout's steps across, moved on and back by halves (the line fills as it goes); a delivery's
// timeline down, labels on both sides lined up, dotted lines, a step that folds.
@Kompozable
fun StepperSection() {
    var checkout by remember { mutableStateOf(0f) }
    val cs = MaterialTheme.colorScheme
    val current = StepStyle(stepColor = cs.primary, textStyle = TextStyle(color = cs.onPrimary, fontSize = 14.sp), iconStyle = IconStyle(iconTint = cs.onPrimary))
    val done = StepStyle(stepColor = cs.tertiary, iconStyle = IconStyle(iconTint = cs.onTertiary))
    val todo = StepStyle(stepColor = cs.surfaceContainerHighest, textStyle = TextStyle(color = cs.onSurfaceVariant, fontSize = 14.sp))
    Section("KotStep") {
        KotStep(
            currentStep = { checkout },
            style = KotStepStyle(
                stepLayoutStyle = StepLayoutStyle.Horizontal,
                stepStyle = StepStyles.default(onTodo = todo, onCurrent = current, onDone = done),
                lineStyle = LineStyles.default(onCurrent = LineStyle(lineLength = 56.dp, progressColor = cs.primary, lineColor = cs.outlineVariant),
                                               onTodo = LineStyle(lineLength = 56.dp, lineColor = cs.outlineVariant, progressColor = cs.outlineVariant),
                                               onDone = LineStyle(lineLength = 56.dp, progressColor = cs.tertiary, lineColor = cs.outlineVariant)),
            ),
        ) {
            step(title = "1", trailingLabel = { Text("Sepet", style = MaterialTheme.typography.labelMedium) }, onClick = { checkout = 0f })
            step(title = "2", trailingLabel = { Text("Adres", style = MaterialTheme.typography.labelMedium) }, onClick = { checkout = 1f })
            step(title = "3", trailingLabel = { Text("Ödeme", style = MaterialTheme.typography.labelMedium) }, onClick = { checkout = 2f })
            step(icon = Icons.Default.Done, trailingLabel = { Text("Onay", style = MaterialTheme.typography.labelMedium) }, onClick = { checkout = 3f })
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { checkout = (checkout - 0.5f).coerceAtLeast(0f) }) { Text("Geri") }
            Button(onClick = { checkout = (checkout + 0.5f).coerceAtMost(4f) }) { Text("İleri") }
        }
        KotStep(
            currentStep = { 2f },
            style = KotStepStyle(
                ignoreCurrentState = true,
                stepStyle = StepStyles.default(onDone = StepStyle(stepColor = cs.primary, stepSize = 16.dp, iconStyle = IconStyle(iconTint = cs.onPrimary, iconSize = 12.dp)),
                                               onTodo = StepStyle(stepColor = cs.outline, stepSize = 16.dp)),
                lineStyle = LineStyles.default(onDone = LineStyle(lineColor = cs.primary, progressColor = cs.primary, lineLength = 24.dp),
                                               onTodo = LineStyle(lineType = LineType.Dotted(gapLength = 4.dp), lineColor = cs.outline, lineLength = 24.dp)),
            ),
        ) {
            step(leadingLabel = { Text("09:12", style = MaterialTheme.typography.labelSmall) }, trailingLabel = { Text("  Sipariş alındı") })
            step(leadingLabel = { Text("11:40", style = MaterialTheme.typography.labelSmall) },
                 trailingLabel = { Column { Text("  Kargoya verildi"); Text("  İstanbul aktarma merkezi", style = MaterialTheme.typography.bodySmall) } },
                 isCollapsible = true)
            step(leadingLabel = { Text("14:05", style = MaterialTheme.typography.labelSmall) }, trailingLabel = { Text("  Dağıtımda") })
            step(leadingLabel = { Text("—", style = MaterialTheme.typography.labelSmall) }, trailingLabel = { Text("  Teslim edildi") })
        }
    }
}

// BreadcrumbBar (compose-fluent-ui's, in Material's look): a folder's path; narrowed, the first crumbs fold behind
// "…", which opens them in a menu; clicking a crumb goes back up to it.
@Kompozable
fun BreadcrumbSection() {
    var path by remember { mutableStateOf(listOf("Ana sayfa", "Belgeler", "Tasarım", "Kuzeyrüzgârı", "Görseller", "2026", "Aralık")) }
    var narrow by remember { mutableStateOf(true) }
    Section("BreadcrumbBar (compose-fluent-ui)") {
        BreadcrumbBar(modifier = Modifier.width(if (narrow) 280.dp else 640.dp)) {
            items(path.size) { index ->
                if (isOverflow) {
                    OverflowBreadcrumbBarItem(onClick = { path = path.take(index + 1) }) { Text(path[index]) }
                } else {
                    BreadcrumbBarItem(onClick = { path = path.take(index + 1) }, content = { Text(path[index]) },
                                      chevronVisible = index < path.size - 1, inactive = index < path.size - 1)
                }
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { narrow = !narrow }) { Text(if (narrow) "Genişlet" else "Daralt") }
            OutlinedButton(onClick = { path = path + "Klasör ${path.size}" }) { Text("İçeri gir") }
        }
    }
}

// Color pickers (colorpicker-compose's): the HSV wheel, the brightness and alpha sliders and the tile sharing a
// controller; the picked color's hex code; buttons picking by color.
@Kompozable
fun ColorPickerSection() {
    val controller = rememberColorPickerController()
    var hex by remember { mutableStateOf("") }
    Section("HsvColorPicker (colorpicker-compose)") {
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
            HsvColorPicker(modifier = Modifier.size(200.dp), controller = controller, initialColor = Color(0xFF6750A4),
                           onColorChanged = { envelope: ColorEnvelope -> hex = envelope.hexCode })
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                AlphaTile(modifier = Modifier.size(64.dp).clip(RoundedCornerShape(12.dp)), controller = controller)
                Text("#$hex", style = MaterialTheme.typography.labelLarge)
            }
        }
        BrightnessSlider(modifier = Modifier.fillMaxWidth().height(28.dp), controller = controller)
        AlphaSlider(modifier = Modifier.fillMaxWidth().height(28.dp), controller = controller)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { controller.selectByColor(Color(0xFF0B57D0), fromUser = false) }) { Text("Mavi") }
            OutlinedButton(onClick = { controller.selectByColor(Color(0xFF146C2E), fromUser = false) }) { Text("Yeşil") }
        }
    }
}

// QR codes (qrose's painter, KompozR's scanner): the code of what is typed, in qrose's rounded pixels, round balls
// and the theme's color; where there is a camera, a button that scans one in a dialog of its own (the camera's
// permission asked there), what it read shown.
@Kompozable
fun QrCodeSection() {
    // Saveable: the section is an item of the screen's LazyColumn, so what was typed and read outlives scrolling it
    // out of view and back (a plain remember is dropped with the item).
    var text by rememberSaveable { mutableStateOf("KompozR ile QR kodu") }
    var scanning by remember { mutableStateOf(false) }
    var read by rememberSaveable { mutableStateOf("") }
    val ink = MaterialTheme.colorScheme.primary
    val painter = rememberQrCodePainter(text) {
        shapes {
            darkPixel = QrPixelShape.roundCorners()
            ball = QrBallShape.circle()
            frame = QrFrameShape.roundCorners(0.25f)
        }
        colors {
            dark = QrBrush.solid(ink)
        }
    }
    Section("rememberQrCodePainter (qrose) · QrScanner") {
        OutlinedTextField(value = text, onValueChange = { text = it }, modifier = Modifier.fillMaxWidth(), singleLine = true,
                          label = { Text("Metin") })
        Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
            Image(painter, contentDescription = "QR kodu", modifier = Modifier.size(180.dp))
        }
        if (LocalCamera.current.isAvailable()) {
            Button(onClick = { scanning = true }) { Text("QR kodu tara") }
        }
        if (read.isNotEmpty()) Text("Okunan: $read", style = MaterialTheme.typography.bodyMedium)
    }
    if (scanning) {
        Dialog(onDismissRequest = { scanning = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            QrScanner(onResult = { read = it.text; scanning = false }, onCancel = { scanning = false }, modifier = Modifier.fillMaxSize())
        }
    }
}

// The page the web view starts with: a button that sets its title, a field, and one that asks the app through the
// JS bridge (its answer shown in the page and logged to its console).
private const val welcomePage =
    "<html><head><title>KompozR</title></head><body style='font-family:sans-serif'><h2>Merhaba</h2>" +
        "<p>Bu sayfayı WebView gösteriyor.</p><button onclick=\"document.title='Tıklandı'\">Tıkla</button> <input placeholder='Yaz'>" +
        "<p><button onclick=\"window.kmpJsBridge.callNative('Saat', '', function (r) { document.getElementById('cevap').textContent = r; " +
        "console.log('Uygulama yanıtladı'); })\">Uygulamaya sor</button> <span id=cevap></span></p></body></html>"

// Web pages (compose-webview-multiplatform's WebView, each platform's own engine): a page of its own, its title and
// loading progress from the state, the navigator going back, reloading, loading kotlinlang.org; the page calling the
// app through the JS bridge, its console's last message.
@Kompozable
fun WebViewSection() {
    val state = rememberWebViewStateWithHTMLData(welcomePage)
    val navigator = rememberWebViewNavigator()
    val jsBridge = rememberWebViewJsBridge(navigator)
    var consoleMessage by remember { mutableStateOf("") }
    LaunchedEffect(jsBridge) {
        jsBridge.register(object : IJsMessageHandler {
            override fun methodName(): String = "Saat"
            override fun handle(message: JsMessage, navigator: WebViewNavigator?, callback: (String) -> Unit) {
                callback("KompozR'dan merhaba")
            }
        })
    }
    Section("WebView (compose-webview-multiplatform)") {
        val loadingState = state.loadingState
        if (loadingState is LoadingState.Loading) {
            LinearProgressIndicator(progress = { loadingState.progress }, modifier = Modifier.fillMaxWidth())
        }
        Text(state.pageTitle ?: "", style = MaterialTheme.typography.titleSmall)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { navigator.navigateBack() }, enabled = navigator.canGoBack) { Text("Geri") }
            OutlinedButton(onClick = { navigator.reload() }) { Text("Yenile") }
            OutlinedButton(onClick = { navigator.loadUrl("https://kotlinlang.org") }) { Text("kotlinlang.org") }
        }
        WebView(state = state, navigator = navigator, webViewJsBridge = jsBridge, consoleBridge = ConsoleBridge(onLog = { consoleMessage = it }),
                modifier = Modifier.fillMaxWidth().height(300.dp).border(1.dp, MaterialTheme.colorScheme.outlineVariant))
        if (consoleMessage.isNotEmpty()) Text(consoleMessage, style = MaterialTheme.typography.bodySmall, maxLines = 2)
    }
}
