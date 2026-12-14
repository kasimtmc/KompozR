// (stage 19) How a mouse scrolls (KompozR's own): DesktopScrollType on a row and a pager by
// Modifier.desktopScrollType, a vertical list's by LocalDesktopScrollConfig, and a dialog that fits, where a vertical
// wheel's turn scrolls the rows.

@Kompozable
fun MouseScrollSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var type by remember { mutableStateOf(DesktopScrollType.WheelAndSwipe) }
    var verticalSwipe by remember { mutableStateOf(false) }
    var clicked by remember { mutableStateOf(-1) }
    var dialog by remember { mutableStateOf(false) }
    val pager = rememberPagerState(pageCount = { 5 })
    val caption: @Kompozable (String) -> Unit = { text -> Text(text, color = cs.onSurfaceVariant, style = typography.bodyMedium) }
    Section("DesktopScrollType · LocalDesktopScrollConfig · Modifier.desktopScrollType") {
        caption("Fareyle: tekerlek (Shift ile yana), birincil düğmeyle basıp sürükleme ve fırlatma ya da ikisi. " +
                    "Parmak, kalem ve dokunmatik yüzey her yerde aynı kaydırır.")
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(selected = type == DesktopScrollType.Wheel, onClick = { type = DesktopScrollType.Wheel }, label = { Text("Tekerlek (Wheel)") })
            FilterChip(selected = type == DesktopScrollType.Swipe, onClick = { type = DesktopScrollType.Swipe }, label = { Text("Sürükleme (Swipe)") })
            FilterChip(selected = type == DesktopScrollType.WheelAndSwipe, onClick = { type = DesktopScrollType.WheelAndSwipe },
                       label = { Text("İkisi (WheelAndSwipe)") })
        }
        caption("LazyRow: kartlara tıklamak yine tıklar, sürüklemek tıklamayı iptal eder.")
        LazyRow(modifier = Modifier.fillMaxWidth().height(72.dp).desktopScrollType(type), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            items(24) { i ->
                Box(modifier = Modifier.size(96.dp, 64.dp).clip(RoundedCornerShape(12.dp))
                        .background(if (clicked == i) cs.primary else hueColor(i * 260 + 400)).clickable { clicked = i },
                    contentAlignment = Alignment.Center) { Text("Kart ${i + 1}", fontWeight = FontWeight.Bold, color = Color.White) }
            }
        }
        Text(if (clicked < 0) "Henüz tıklanmadı" else "Tıklanan: Kart ${clicked + 1}", color = cs.primary, style = typography.bodySmall)
        caption("HorizontalPager:")
        HorizontalPager(state = pager, modifier = Modifier.fillMaxWidth().height(72.dp).desktopScrollType(type), pageSpacing = 12.dp) { page ->
            Box(modifier = Modifier.fillMaxSize().background(hueColor(page * 1900 + 900), RoundedCornerShape(16.dp)), contentAlignment = Alignment.Center) {
                Text("Sayfa ${page + 1} / 5", fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Color.White)
            }
        }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = verticalSwipe, onCheckedChange = { verticalSwipe = it })
            Text("Dikey liste de sürüklensin (LocalDesktopScrollConfig)", modifier = Modifier.weight(1f), style = typography.bodyMedium)
        }
        val config = if (verticalSwipe) DesktopScrollConfig(vertical = DesktopScrollType.WheelAndSwipe) else DesktopScrollConfig()
        CompositionLocalProvider(LocalDesktopScrollConfig provides config) {
            LazyColumn(modifier = Modifier.fillMaxWidth().height(150.dp).background(cs.surfaceContainerHighest, RoundedCornerShape(12.dp)),
                       contentPadding = PaddingValues(16.dp, 6.dp)) {
                items(30) { i -> Text("Dikey satır ${i + 1}", modifier = Modifier.padding(0.dp, 6.dp)) }
            }
        }
        caption("Bu sayfa dikey kaydığından tekerlek satırların üstünde de sayfayı kaydırır; sığan bir iletişim kutusunda " +
                    "tekerleğin dikey dönüşü satırı kaydırır.")
        OutlinedButton(onClick = { dialog = true }) { Text("Sığan bir pencerede dene") }
    }
    if (dialog) {
        Dialog(onDismissRequest = { dialog = false }) {
            Card {
                Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("Tekerlekle yana", style = typography.titleMedium)
                    for (r in 0 until 3) {
                        LazyRow(modifier = Modifier.fillMaxWidth().height(56.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            items(16) { i ->
                                Box(modifier = Modifier.size(72.dp, 56.dp).background(hueColor(r * 3100 + i * 300), RoundedCornerShape(12.dp)),
                                    contentAlignment = Alignment.Center) { Text("${r + 1}·${i + 1}", color = Color.White) }
                            }
                        }
                    }
                    TextButton(onClick = { dialog = false }, modifier = Modifier.align(Alignment.End)) { Text("Kapat") }
                }
            }
        }
    }
}
