// Components screen: smooth scaling (stage 19 WP-N, WP-N2) — values between a floor and a ceiling by the window's
// width, a row's overflow (wrap, a menu, scrolling, hiding by priority), lines kept readable, the window's least size
// the app found by itself, a navigation that glides as it changes form, and texts whose height glides as they wrap
// differently (SmoothText, WP-T).

// A row of actions in a box whose width the slider sets: what doesn't fit wraps, goes into a menu, scrolls or is
// hidden (the lowest priority first); nothing is cut. The text above it grows with the window (fluid), never under
// the readable floor, the user's font scale on top.
@Kompozable
fun SmoothScalingSection() {
    val cs = MaterialTheme.colorScheme
    var mode by remember { mutableStateOf(0) }
    var fraction by remember { mutableStateOf(1f) }
    val modes = listOf("Sar", "Menü", "Kaydır", "Önceliğe göre gizle")
    val overflow = when (mode) {
        1 -> Overflow.Menu
        2 -> Overflow.Scroll
        3 -> Overflow.HideByPriority
        else -> Overflow.Wrap
    }
    Section("Akıcı ölçekleme") {
        Text("Bu başlık pencerenin genişliğiyle 16 sp'den 24 sp'ye büyür.", fontSize = fluid(16.sp, 24.sp))
        Text("Satır en çok 48 karakter genişliğinde kalır; dar pencerede taşmaz, geniş pencerede de gözü yormaz.",
             color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodySmall,
             modifier = Modifier.readableWidth(maxCharacters = 48))
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            modes.forEachIndexed { i, name ->
                FilterChip(selected = mode == i, onClick = { mode = i }, label = { Text(name) })
            }
        }
        Slider(value = fraction, onValueChange = { fraction = it }, valueRange = 0.3f..1f)
        Box(modifier = Modifier.fillMaxWidth(fraction).background(cs.surfaceContainerHigh, RoundedCornerShape(12.dp)).padding(8.dp)) {
            AdaptiveRow(overflow = overflow) {
                Button(onClick = {}, modifier = Modifier.overflowPriority(3)) { Text("Kaydet") }
                OutlinedButton(onClick = {}, modifier = Modifier.overflowPriority(2)) { Text("Paylaş") }
                OutlinedButton(onClick = {}, modifier = Modifier.overflowPriority(1)) { Text("Kopyala") }
                TextButton(onClick = {}) { Text("Yazdır") }
                TextButton(onClick = {}) { Text("Dışa aktar") }
            }
        }
        // The window's least size the app's SmoothScaling found for the screen shown (this one: its widest label;
        // the home screen's: its cards whole, the button not over them).
        val minimum = LocalSmoothScaling.current?.minimumSize()
        Text(if (minimum != null) "Bu ekranın en küçük penceresi: %.0f × %.0f dp".format(minimum.width.value, minimum.height.value)
             else "En küçük pencere henüz bulunmadı",
             color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        SmoothNavigationDemo()
        SmoothTextDemo()
    }
}

// A status that grows to more lines and back under SmoothText: its height glides and the box below moves with it;
// with the crossfade its words fade into each other too.
@Kompozable
fun SmoothTextDemo() {
    val cs = MaterialTheme.colorScheme
    var long by remember { mutableStateOf(false) }
    var crossfade by remember { mutableStateOf(false) }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Switch(checked = long, onCheckedChange = { long = it }, modifier = Modifier.testTag("smooth-text-long"))
        Text("Uzun durum", style = MaterialTheme.typography.bodyMedium)
        Switch(checked = crossfade, onCheckedChange = { crossfade = it })
        Text("Geçişli", style = MaterialTheme.typography.bodyMedium)
    }
    Column(modifier = Modifier.fillMaxWidth(0.6f).background(cs.surfaceContainerHigh, RoundedCornerShape(12.dp)).padding(12.dp)) {
        SmoothText(if (crossfade) TextTransitionDefaults.crossfade() else TextTransitionDefaults.standard()) {
            Text(if (long) "Eşitleniyor · 128 öğeden 37'si gönderildi · bağlantı yavaş, biraz sürebilir" else "Eşitlendi",
                 style = MaterialTheme.typography.bodyMedium)
        }
        Box(modifier = Modifier.padding(top = 8.dp).fillMaxWidth().height(24.dp).background(cs.primaryContainer, RoundedCornerShape(6.dp)))
    }
}

// A navigation that changes form (here by the switch; in the app's shell by the window's width) glides from one form
// to the other under SmoothScaling: the bar slides in from the bottom as the rail's room eases out, and back.
@Kompozable
fun SmoothNavigationDemo() {
    val cs = MaterialTheme.colorScheme
    var rail by remember { mutableStateOf(false) }
    var page by remember { mutableStateOf(0) }
    val pages = listOf("Ana sayfa" to Icons.Filled.Home, "Liste" to Icons.AutoMirrored.Filled.List, "Ayarlar" to Icons.Filled.Settings)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Switch(checked = rail, onCheckedChange = { rail = it }, modifier = Modifier.testTag("scaling-rail"))
        Text(if (rail) "Ray (geniş pencere)" else "Alt çubuk (dar pencere)", style = MaterialTheme.typography.bodyMedium)
    }
    Box(modifier = Modifier.fillMaxWidth().height(220.dp).clip(RoundedCornerShape(12.dp)).background(cs.surfaceContainerHigh)) {
        val type = if (rail) NavigationSuiteType.WideNavigationRailCollapsed else NavigationSuiteType.ShortNavigationBarCompact
        NavigationSuiteScaffold(
            navigationSuiteType = type,
            navigationItems = {
                pages.forEachIndexed { i, (label, icon) ->
                    NavigationSuiteItem(selected = page == i, onClick = { page = i }, icon = { Icon(icon, contentDescription = null) },
                                        label = { Text(label) }, navigationSuiteType = type)
                }
            },
            containerColor = cs.surfaceContainerHigh,
        ) {
            Box(modifier = Modifier.fillMaxSize().padding(12.dp), contentAlignment = Alignment.Center) {
                Text(pages[page].first, style = MaterialTheme.typography.titleMedium)
            }
        }
    }
}
