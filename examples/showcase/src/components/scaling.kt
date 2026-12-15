// Components screen: smooth scaling (stage 19 WP-N) — values between a floor and a ceiling by the window's width,
// a row's overflow (wrap, a menu, scrolling, hiding by priority) and lines kept readable.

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
    }
}
