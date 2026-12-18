// Components screen: selectable text, context menus, pointers, indications, the text toolbar, multi-touch, the keyboard, drag and drop.

// SelectionContainer: long press a word, drag the handles from text to text, copy;
// DisableSelection keeps a line out of it.
@Kompozable
fun SelectableTextSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    Section("SelectionContainer · DisableSelection") {
        SelectionContainer(modifier = Modifier.fillMaxWidth()) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Bu paragraftaki bir kelimeye uzun basın: seçilir, tutamaçları bir metinden ötekine " +
                         "sürükleyip kopyalayabilirsiniz. Fareyle sürükleyerek de seçilir, Ctrl+C kopyalar.",
                     style = typography.bodyLarge)
                Text("KompozR, Jetpack Compose'un Rust karşılığıdır: seçim bu metne de uzanır.",
                     color = cs.onSurfaceVariant, style = typography.bodyMedium)
                DisableSelection {
                    Text("DisableSelection içindeki bu satır seçilmez.", color = cs.outline, style = typography.labelLarge)
                }
                Text("Tümünü seç, seçilebilen her metni alır; çift tıklama bir kelimeyi.", style = typography.bodyMedium)
            }
        }
    }
}

// ContextMenuArea: a right click on the card opens its menu there; text fields have their own.
@Kompozable
fun ContextMenuSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var last by remember { mutableStateOf("yok") }
    var note by remember { mutableStateOf("Sağ tıkla: kes, kopyala, yapıştır") }
    Section("ContextMenuArea (sağ tık)") {
        Text("Masaüstünde karta sağ tıklayınca menüsü tıklanan yerde açılır; metin alanlarının kendi menüsü var (Kes, Kopyala, " +
                 "Yapıştır, Tümünü seç).",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        ContextMenuArea(items = {
            listOf(ContextMenuItem("Yenile") { last = "Yenile" },
                   ContextMenuItem("Adını kopyala") { last = "Adını kopyala" },
                   ContextMenuItem("Sil (kapalı)", enabled = false, onClick = {}))
        }) {
            Box(modifier = Modifier.fillMaxWidth().height(88.dp).background(cs.secondaryContainer, RoundedCornerShape(16.dp)),
                contentAlignment = Alignment.Center) {
                Text("Buraya sağ tıklayın — son seçim: $last", color = cs.onSecondaryContainer)
            }
        }
        OutlinedTextField(value = note, onValueChange = { note = it }, modifier = Modifier.fillMaxWidth(), singleLine = true)
    }
}

// The mouse on the desktop: onPointerEvent (in, out, moving, buttons, the wheel), onClick by
// button and keys held, TooltipArea.
@Kompozable
fun PointerSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var inside by remember { mutableStateOf(false) }
    var at by remember { mutableStateOf(Offset.Zero) }
    var wheel by remember { mutableStateOf(0f) }
    var button by remember { mutableStateOf("-") }
    var clicks by remember { mutableStateOf(List(3) { 0 }) }
    Section("onPointerEvent · onClick · TooltipArea (fare)") {
        Text("Masaüstünde: fareyi kutunun üstünde gezdirin, tekerleği çevirin (sayfa kaymaz, sayaç değişir), tuşlara basın.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        val bump: (Int) -> Unit = { i -> clicks = clicks.mapIndexed { j, c -> if (j == i) c + 1 else c } }
        Box(modifier = Modifier
                .fillMaxWidth()
                .height(96.dp)
                .background(if (inside) cs.tertiaryContainer else cs.surfaceContainerHigh, RoundedCornerShape(16.dp))
                .onPointerEvent(PointerEventType.Enter) { inside = true }
                .onPointerEvent(PointerEventType.Exit) { inside = false }
                .onPointerEvent(PointerEventType.Move) { at = it.changes.first().position }
                .onPointerEvent(PointerEventType.Press) { e ->
                    val mods = (if (e.keyboardModifiers.isCtrlPressed) "Ctrl+" else "") + (if (e.keyboardModifiers.isShiftPressed) "Shift+" else "")
                    val pressed = e.button
                    val name = if (pressed == null) "parmak" else when (pressed) {
                        PointerButton.Primary -> "birincil"
                        PointerButton.Secondary -> "ikincil"
                        PointerButton.Tertiary -> "orta"
                        PointerButton.Back -> "geri"
                        else -> "ileri"
                    }
                    button = mods + name
                }
                .onPointerEvent(PointerEventType.Scroll) { e ->
                    wheel += e.changes.first().scrollDelta.y
                    e.changes.first().consume()  // the page doesn't scroll
                },
            contentAlignment = Alignment.Center) {
            Text("${if (inside) "içeride" else "dışarıda"} · ${(at.x / LocalDensity.current.density).roundToInt()}, ${(at.y / LocalDensity.current.density).roundToInt()} dp · tekerlek ${"%+.0f".format(wheel)} · son tuş: $button",
                 color = if (inside) cs.onTertiaryContainer else cs.onSurface)
        }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val chip = Modifier.height(48.dp).background(cs.secondaryContainer, RoundedCornerShape(12.dp))
            Box(modifier = chip.weight(1f).onClick(matcher = PointerMatcher.mouse(PointerButton.Secondary)) { bump(0) },
                contentAlignment = Alignment.Center) { Text("Sağ tık: ${clicks[0]}", style = typography.labelLarge) }
            Box(modifier = chip.weight(1f).onClick(matcher = PointerMatcher.mouse(PointerButton.Tertiary)) { bump(1) },
                contentAlignment = Alignment.Center) { Text("Orta tık: ${clicks[1]}", style = typography.labelLarge) }
            Box(modifier = chip.weight(1f).onClick(keyboardModifiers = { it.isCtrlPressed }) { bump(2) },
                contentAlignment = Alignment.Center) { Text("Ctrl+tık: ${clicks[2]}", style = typography.labelLarge) }
        }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TooltipArea(tooltip = {
                Text("İmlecin altında çıkan ipucu", modifier = Modifier.shadow(4.dp, RoundedCornerShape(4.dp)).background(cs.inverseSurface, RoundedCornerShape(4.dp)).padding(8.dp, 4.dp),
                     color = cs.inverseOnSurface, style = typography.bodySmall)
            }, modifier = Modifier.weight(1f)) {
                OutlinedButton(onClick = {}, modifier = Modifier.fillMaxWidth()) { Text("Üstünde bekleyin") }
            }
            TooltipArea(tooltip = {
                Text("Düğmenin altında, ortada", modifier = Modifier.shadow(4.dp, RoundedCornerShape(4.dp)).background(cs.inverseSurface, RoundedCornerShape(4.dp)).padding(8.dp, 4.dp),
                     color = cs.inverseOnSurface, style = typography.bodySmall)
            }, modifier = Modifier.weight(1f), delayMillis = 300,
               tooltipPlacement = TooltipPlacement.ComponentRect(Alignment.BottomCenter, Alignment.BottomCenter, DpOffset(0.dp, 4.dp))) {
                OutlinedButton(onClick = {}, modifier = Modifier.fillMaxWidth()) { Text("ComponentRect") }
            }
        }
    }
}

// Indications of one's own (IndicationNodeFactory): one shrinks what is pressed a little (as
// Compose's ScaleIndication sample), the other lights its outline while pressed, hovered or
// focused.
object ShrinkIndication : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = ShrinkIndicationNode(interactionSource)

    override fun hashCode(): Int = -1

    override fun equals(other: Any?) = other === this
}

private class ShrinkIndicationNode(private val interactionSource: InteractionSource) : Modifier.Node(), DrawModifierNode {
    private val scale = Animatable(1f)
    private var pivot = Offset.Zero

    override fun onAttach() {
        coroutineScope.launch {
            interactionSource.interactions.collect { interaction ->
                val to = when (interaction) {
                    is PressInteraction.Press -> {
                        pivot = interaction.pressPosition
                        0.9f
                    }
                    is PressInteraction.Release -> 1f
                    is PressInteraction.Cancel -> 1f
                    else -> -1f
                }
                if (to > 0f) coroutineScope.launch { scale.animateTo(to, spring(0.5f, 800f)) }
            }
        }
    }

    override fun ContentDrawScope.draw() {
        scale(scale = scale.value, pivot = pivot) { drawContent() }
    }
}

class OutlineIndication(val color: Color) : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = OutlineIndicationNode(interactionSource, color)

    override fun hashCode(): Int = color.toArgb().toInt()

    override fun equals(other: Any?) = other is OutlineIndication && other.color == color
}

private class OutlineIndicationNode(private val interactionSource: InteractionSource, private val color: Color) :
    Modifier.Node(), DrawModifierNode {
    private val alpha = Animatable(0f)
    private var active = 0

    override fun onAttach() {
        coroutineScope.launch {
            interactionSource.interactions.collect { interaction ->
                when (interaction) {
                    is PressInteraction.Press -> active++
                    is HoverInteraction.Enter -> active++
                    is FocusInteraction.Focus -> active++
                    is DragInteraction.Start -> active++
                    is DragInteraction.Stop -> {}
                    is DragInteraction.Cancel -> {}
                    else -> active = max(0, active - 1)
                }
                val to = if (active > 0) 1f else 0f
                coroutineScope.launch { alpha.animateTo(to, tween(150)) }
            }
        }
    }

    override fun ContentDrawScope.draw() {
        drawContent()
        val a = alpha.value
        if (a > 0f) {
            val line = 3.dp.toPx()
            drawRoundRect(color.copy(alpha = a), topLeft = Offset(line / 2, line / 2), size = Size(size.width - line, size.height - line),
                          cornerRadius = CornerRadius(12.dp.toPx()), style = Stroke(line))
        }
    }
}

@Kompozable
fun CustomIndicationSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val shrink = ShrinkIndication
    val outline = remember(cs.primary) { OutlineIndication(cs.primary) }
    var taps by remember { mutableStateOf(0) }
    Section("IndicationNodeFactory · özel göstergeler") {
        // The indication draws what comes after the clickable: put it before the background
        // to shrink the whole button (a Material button's clickable comes after its background).
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            for ((label, bg, fg) in listOf(Triple("Küçülür", cs.primary, cs.onPrimary), Triple("Bu da", cs.secondaryContainer, cs.onSecondaryContainer)))
                Box(modifier = Modifier.clickable(interactionSource = null, indication = shrink) { taps++ }.background(bg, RoundedCornerShape(20.dp)).padding(20.dp, 10.dp),
                    contentAlignment = Alignment.Center) { Text(label, color = fg, style = typography.labelLarge) }
            Text("$taps dokunuş", style = typography.bodyMedium)
        }
        Box(modifier = Modifier
                .fillMaxWidth()
                .height(64.dp)
                .background(cs.surfaceContainerHigh, RoundedCornerShape(12.dp))
                .clickable(interactionSource = null, indication = outline) { taps++ }
                .padding(16.dp, 0.dp),
            contentAlignment = Alignment.Center) { Text("Basınca (fareyle üzerine gelince, odaklanınca) çerçevesi yanar") }
        Text("clickable'ın indication'ı (ya da LocalIndication): kendi IndicationNode'u etkileşimleri dinler, ondan sonrasını sarıp çizer.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
    }
}

// A text toolbar of the app's own (LocalTextToolbar): KompozR tells it where the selection is and
// what can be done; the Kotlin below shows its own pill over it (in a popup, as the platform's
// floats in a window of its own: a press on it doesn't end the selection).
class PillAction(val label: String, val perform: () -> Unit)

class PillToolbar(private val changes: MutableState<Int>) : TextToolbar {
    var shown = false
    var rect = Rect.Zero
    var actions: List<PillAction> = emptyList()

    override fun showMenu(
        rect: Rect,
        onCopyRequested: (() -> Unit)?,
        onPasteRequested: (() -> Unit)?,
        onCutRequested: (() -> Unit)?,
        onSelectAllRequested: (() -> Unit)?,
        onAutofillRequested: (() -> Unit)?,
    ) {
        this.rect = rect
        // only what can be done now
        val offered = mutableListOf<PillAction>()
        if (onCutRequested != null) offered.add(PillAction("✂ Kes", onCutRequested))
        if (onCopyRequested != null) offered.add(PillAction("⧉ Kopyala", onCopyRequested))
        if (onPasteRequested != null) offered.add(PillAction("📋 Yapıştır", onPasteRequested))
        if (onSelectAllRequested != null) offered.add(PillAction("▣ Tümü", onSelectAllRequested))
        actions = offered
        shown = true
        changes.value = changes.value + 1
    }

    override fun hide() {
        shown = false
        changes.value = changes.value + 1
    }

    override val status: TextToolbarStatus
        get() = if (shown) TextToolbarStatus.Shown else TextToolbarStatus.Hidden
}

@Kompozable
fun TextToolbarSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val changes = remember { mutableStateOf(0) }
    val pill = remember { PillToolbar(changes) }
    var text by remember { mutableStateOf("Bir kelimeye uzun basın") }
    Section("LocalTextToolbar · TextToolbar") {
        CompositionLocalProvider(LocalTextToolbar provides pill) {
            OutlinedTextField(value = text, onValueChange = { text = it }, modifier = Modifier.fillMaxWidth(),
                              singleLine = true, label = { Text("Kendi araç çubuğumuz") })
            SelectionContainer { Text("Bu metin de seçilebilir: uzun basın, kopyala ve tümünü seç çıkar.") }
        }
        if (changes.value >= 0 && pill.shown) {  // shown and hidden by the toolbar's calls
            val r = pill.rect
            val dp = LocalDensity.current.density
            Popup(popupPositionProvider = object : PopupPositionProvider {
                override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
                    val y = r.top - popupContentSize.height - 12 * dp
                    val x = (r.left + r.width / 2 - popupContentSize.width / 2f).coerceIn(8 * dp, max(8 * dp, windowSize.width - popupContentSize.width - 8 * dp))
                    return IntOffset(x.roundToInt(), (if (y < 0) r.bottom + 36 * dp else y).roundToInt())
                }
            }, properties = PopupProperties(focusable = false)) {
                Row(modifier = Modifier.shadow(4.dp, RoundedCornerShape(24.dp)).background(cs.tertiaryContainer, RoundedCornerShape(24.dp)).padding(4.dp),
                    horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                    for (action in pill.actions)
                        Box(modifier = Modifier.clickable { action.perform() }.padding(12.dp, 8.dp), contentAlignment = Alignment.Center) {
                            Text(action.label, color = cs.onTertiaryContainer, style = typography.labelLarge)
                        }
                }
            }
        }
        Text("Seçim çubuğu KompozR'ınki değil: LocalTextToolbar'a seçimin yeri ve yapılabilecekler bildirilir, o kendisininkini gösterir.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
    }
}

fun keyName(key: Key): String = when (key) {
    Key.A -> "A"
    Key.B -> "B"
    Key.C -> "C"
    Key.D -> "D"
    Key.E -> "E"
    Key.F -> "F"
    Key.G -> "G"
    Key.H -> "H"
    Key.I -> "I"
    Key.J -> "J"
    Key.K -> "K"
    Key.L -> "L"
    Key.M -> "M"
    Key.N -> "N"
    Key.O -> "O"
    Key.P -> "P"
    Key.Q -> "Q"
    Key.R -> "R"
    Key.S -> "S"
    Key.T -> "T"
    Key.U -> "U"
    Key.V -> "V"
    Key.W -> "W"
    Key.X -> "X"
    Key.Y -> "Y"
    Key.Z -> "Z"
    Key.Zero -> "0"
    Key.One -> "1"
    Key.Two -> "2"
    Key.Three -> "3"
    Key.Four -> "4"
    Key.Five -> "5"
    Key.Six -> "6"
    Key.Seven -> "7"
    Key.Eight -> "8"
    Key.Nine -> "9"
    Key.F1 -> "F1"
    Key.F2 -> "F2"
    Key.F3 -> "F3"
    Key.F4 -> "F4"
    Key.F5 -> "F5"
    Key.F6 -> "F6"
    Key.F7 -> "F7"
    Key.F8 -> "F8"
    Key.F9 -> "F9"
    Key.F10 -> "F10"
    Key.F11 -> "F11"
    Key.F12 -> "F12"
    Key.Enter -> "Enter"
    Key.Escape -> "Escape"
    Key.Tab -> "Tab"
    Key.Backspace -> "Backspace"
    Key.Delete -> "Delete"
    Key.Spacebar -> "Space"
    Key.DirectionLeft -> "←"
    Key.DirectionRight -> "→"
    Key.DirectionUp -> "↑"
    Key.DirectionDown -> "↓"
    Key.MoveHome -> "Home"
    Key.MoveEnd -> "End"
    Key.PageUp -> "PageUp"
    Key.PageDown -> "PageDown"
    else -> "?"
}

// Pinch and twist the photo; zoomed in, one finger pans it (otherwise it scrolls the page).
@Kompozable
fun MultiTouchSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var scale by remember { mutableStateOf(1f) }
    var rotation by remember { mutableStateOf(0f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    val state = rememberTransformableState { _, zoom, pan, turn ->
        scale = (scale * zoom).coerceIn(1f, 6f)
        rotation += turn
        offset += pan
    }
    val photo = imageResource(Res.drawable.landscape)
    Section("Çoklu dokunma (transformable)") {
        Text("İki parmakla yakınlaştırın ve döndürün; yakınken tek parmakla kaydırın, çift dokunuş sıfırlar.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        Box(modifier = Modifier
                .fillMaxWidth()
                .height(220.dp)
                .clip(RoundedCornerShape(16.dp))
                .background(cs.surfaceContainerHighest)
                .transformable(state, canPan = { scale > 1.01f })
                .pointerInput(Unit) {
                    detectTapGestures(onDoubleTap = {
                        scale = 1f
                        rotation = 0f
                        offset = Offset.Zero
                    })
                },
            contentAlignment = Alignment.Center) {
            // Read while drawing: the gesture doesn't recompose the image.
            Image(bitmap = photo, contentDescription = "Manzara",
                  modifier = Modifier.fillMaxSize().graphicsLayer {
                      scaleX = scale
                      scaleY = scale
                      rotationZ = rotation
                      translationX = offset.x
                      translationY = offset.y
                  },
                  contentScale = ContentScale.Crop)
        }
        Text("Ölçek ×${"%.2f".format(scale)} · açı ${rotation.roundToInt()}°", color = cs.onSurfaceVariant, style = typography.bodyMedium)
    }
}

// Hardware keyboard: Tab / arrows move focus between clickables, Enter / Space click them, and
// a focusable() box reports the keys it gets.
@Kompozable
fun KeyboardSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var clicks by remember { mutableStateOf(List(9) { 0 }) }
    var lastKey by remember { mutableStateOf("yok") }
    var boxFocused by remember { mutableStateOf(false) }
    Section("Klavye ve odak (focusable, onKeyEvent)") {
        DesktopNote("Masaüstü için: telefonda yalnızca bir donanım klavyesi (Bluetooth ya da USB) bağlıyken çalışır.")
        Text("Tab / Shift+Tab ve oklarla gezin, Enter ya da Space ile tıklayın (masaüstü, donanım klavyesi).",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        for (row in 0 until 3)
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (col in 0 until 3) {
                    val i = row * 3 + col
                    Box(modifier = Modifier.weight(1f).height(48.dp).background(cs.secondaryContainer, RoundedCornerShape(12.dp))
                            .clickable { clicks = clicks.mapIndexed { j, c -> if (j == i) c + 1 else c } },
                        contentAlignment = Alignment.Center) {
                        Text("${i + 1} · ${clicks[i]}", color = cs.onSecondaryContainer)
                    }
                }
            }
        Box(modifier = Modifier
                .fillMaxWidth()
                .height(56.dp)
                .border(2.dp, if (boxFocused) cs.primary else cs.outlineVariant, RoundedCornerShape(12.dp))
                .onFocusChanged { boxFocused = it.isFocused }
                .onKeyEvent { e ->
                    if (e.key == Key.Tab || e.key == Key.Escape) false  // keep moving focus / leaving
                    else {
                        lastKey = (if (e.isCtrlPressed) "Ctrl+" else "") + (if (e.isShiftPressed) "Shift+" else "") + keyName(e.key) +
                            (if (e.type == KeyEventType.KeyDown) " basıldı" else " bırakıldı")
                        true
                    }
                }
                .focusable()
                .padding(16.dp, 0.dp),
            contentAlignment = Alignment.CenterStart) {
            Text(if (boxFocused) "Son tuş: $lastKey" else "Tab ile bu kutuya gelin, sonra bir tuşa basın",
                 color = if (boxFocused) cs.onSurface else cs.onSurfaceVariant)
        }
    }
}

// A card that animates several values together when it gets selected.
@Kompozable
fun SelectableCard(index: Int, selected: MutableState<Int>) {
    val cs = MaterialTheme.colorScheme
    val t = updateTransition(selected.value == index)
    val container by t.animateColor { on -> if (on) cs.primaryContainer else cs.surfaceContainerHigh }
    val content by t.animateColor { on -> if (on) cs.onPrimaryContainer else cs.onSurfaceVariant }
    val lift by t.animateFloat(transitionSpec = { spring(Spring.DampingRatioMediumBouncy) }) { on -> if (on) 1f else 0f }
    Column(modifier = Modifier.weight(1f).height(84.dp).graphicsLayer(scaleX = 1 + 0.05f * lift, scaleY = 1 + 0.05f * lift)
               .background(container, RoundedCornerShape(16.dp)).clickable { selected.value = index }.padding(12.dp),
           verticalArrangement = Arrangement.SpaceBetween) {
        Icon(when (index) {
                 0 -> Icons.Filled.Home
                 1 -> Icons.Filled.Star
                 else -> Icons.Filled.Favorite
             }, contentDescription = "Kart", tint = content)
        Text(if (t.currentState) "Seçili" else if (t.isRunning) "…" else "Kart ${index + 1}",
             color = content, style = MaterialTheme.typography.labelLarge)
    }
}

// A card to drag between the columns.
data class TaskCard(val id: Int, val text: String, val column: Int)  // column 0: to do, 1: done

// Drag and drop: cards moved between two columns. A finger holds a card, then drags it (the
// mouse just drags); the other column lights up as it takes part, more under the pointer.
@Kompozable
fun DragAndDropSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var cards by remember {
        mutableStateOf(listOf(TaskCard(0, "Taslağı yaz", 0), TaskCard(1, "Testleri çalıştır", 0), TaskCard(2, "Ekran görüntüsü", 0),
                              TaskCard(3, "Derle", 1)))
    }
    var taking by remember { mutableStateOf(-1) }  // the column a drag could go to
    var over by remember { mutableStateOf(-1) }    // the column under the pointer
    var dropped by remember { mutableStateOf("") }
    var overDrop by remember { mutableStateOf(false) }
    Section("Sürükle-bırak (dragAndDropSource / dragAndDropTarget)") {
        Text("Bir kartı basılı tutup öbür sütuna sürükleyin (fareyle doğrudan sürükleyin); Escape vazgeçer. Masaüstünde " +
                 "dosya yöneticisinden ya da tarayıcıdan, Android'de bölünmüş ekrandaki bir uygulamadan aşağıdaki alana " +
                 "dosya / metin de bırakabilirsiniz.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (column in 0 until 2) {
                val tint = if (over == column) cs.primaryContainer else if (taking == column) cs.secondaryContainer else cs.surfaceContainerHigh
                Column(modifier = Modifier
                           .weight(1f)
                           .heightIn(180.dp)
                           .background(tint, RoundedCornerShape(16.dp))
                           .dragAndDropTarget(
                               shouldStartDragAndDrop = { e: DragAndDropEvent ->
                                   val card = e.localState<TaskCard>()
                                   card != null && card.column != column  // from the other column
                               },
                               target = remember(column) {
                                   object : DragAndDropTarget {
                                       override fun onDrop(event: DragAndDropEvent): Boolean {
                                           val moved = event.localState<TaskCard>()
                                           if (moved != null) cards = cards.map { if (it.id == moved.id) it.copy(column = column) else it }
                                           return true
                                       }

                                       override fun onStarted(event: DragAndDropEvent) {
                                           taking = column
                                       }

                                       override fun onEntered(event: DragAndDropEvent) {
                                           over = column
                                       }

                                       override fun onExited(event: DragAndDropEvent) {
                                           over = -1
                                       }

                                       override fun onEnded(event: DragAndDropEvent) {
                                           taking = -1
                                           over = -1
                                       }
                                   }
                               })
                           .padding(10.dp),
                       verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(if (column == 0) "Yapılacak" else "Bitti", style = typography.titleSmall)
                    for (card in cards) {
                        if (card.column != column) continue
                        key(card.id) {
                            Box(modifier = Modifier
                                    .fillMaxWidth()
                                    // (first: what it holds — the background too — is what is dragged)
                                    .dragAndDropSource { DragAndDropTransferData(text = card.text, localState = card) }
                                    .shadow(1.dp, RoundedCornerShape(12.dp))
                                    .background(cs.surface, RoundedCornerShape(12.dp))
                                    .padding(12.dp, 10.dp)) { Text(card.text, style = typography.bodyMedium) }
                        }
                    }
                }
            }
        }
        // Anything: a card, files from a file manager (their paths), text from a browser, and on Android what another
        // app shares as a content URI of its own type (a gallery's photo is image/jpeg, not text/uri-list).
        Box(modifier = Modifier
                .fillMaxWidth()
                .heightIn(64.dp)
                .background(if (overDrop) cs.primaryContainer else cs.surfaceContainerHigh, RoundedCornerShape(16.dp))
                .border(1.dp, cs.outlineVariant, RoundedCornerShape(16.dp))
                .dragAndDropTarget(shouldStartDragAndDrop = { true },
                                   target = remember {
                                       object : DragAndDropTarget {
                                           override fun onDrop(event: DragAndDropEvent): Boolean {
                                               val files: List<String> = event.clipEntry?.files ?: emptyList()
                                               val uris: List<String> = event.clipEntry?.uris ?: emptyList()
                                               val text = event.text()
                                               val names = if (files.isNotEmpty()) files else uris
                                               dropped = if (names.isNotEmpty()) {
                                                   names.take(3).joinToString(", ") { it.substringAfterLast('/').substringAfterLast('\\') } +
                                                       (if (names.size > 3) " (+${names.size - 3})" else "") +
                                                       (if (files.isEmpty()) " (" + event.mimeTypes().joinToString(", ") + ")" else "")
                                               } else if (text.length > 80) text.substring(0, 80) + "…" else text
                                               return true
                                           }

                                           override fun onEntered(event: DragAndDropEvent) {
                                               overDrop = true
                                           }

                                           override fun onExited(event: DragAndDropEvent) {
                                               overDrop = false
                                           }

                                           override fun onEnded(event: DragAndDropEvent) {
                                               overDrop = false
                                           }
                                       }
                                   })
                .padding(14.dp, 10.dp),
            contentAlignment = Alignment.CenterStart) {
            Text(if (dropped.isEmpty()) "Buraya bırakın" else "Bırakılan: $dropped", color = cs.onSurfaceVariant, style = typography.bodyMedium)
        }
    }
}

// Compose foundation's contentReceiver: images pasted, dropped or sent by the keyboard (a GIF from
// Gboard) are taken here; what isn't an image goes on to the field (its text).
@Kompozable
fun ContentReceiverSection() {
    val cs = MaterialTheme.colorScheme
    val state = rememberTextFieldState()
    var links by remember { mutableStateOf(listOf<String>()) }        // images by their URI (Android, dropped files)
    var pictures by remember { mutableStateOf(listOf<ImageBitmap>()) }  // images as bytes (a desktop clipboard's)
    var hovering by remember { mutableStateOf(false) }
    var last by remember { mutableStateOf("") }
    val listener = remember {
        object : ReceiveContentListener {
            override fun onDragEnter() { hovering = true }
            override fun onDragExit() { hovering = false }
            override fun onDragEnd() { hovering = false }
            override fun onReceive(transferableContent: TransferableContent): TransferableContent? {
                last = when (transferableContent.source) {
                    TransferableContent.Source.Keyboard -> "klavyeden"
                    TransferableContent.Source.DragAndDrop -> "bırakıldı"
                    else -> "yapıştırıldı"
                }
                if (!transferableContent.hasMediaType(MediaType.Image)) return transferableContent
                return transferableContent.consume { item ->
                    val uri = item.uri
                    val mime = item.mimeTypes.firstOrNull { it.startsWith("image/") }
                    val bytes: ByteArray? = if (mime != null) item.bytes(mime)?.toList() else null
                    if (uri != null) {
                        links = links + listOf(uri)
                        true
                    } else if (bytes != null) {
                        val picture: ImageBitmap? = decodeToImageBitmap(bytes)
                        if (picture != null) pictures = pictures + picture
                        true
                    } else {
                        false
                    }
                }
            }
        }
    }
    Section("contentReceiver · TransferableContent") {
        Column(modifier = Modifier
                   .fillMaxWidth()
                   .contentReceiver(listener)
                   .border(if (hovering) 2.dp else 1.dp, if (hovering) cs.primary else cs.outlineVariant, RoundedCornerShape(16.dp))
                   .padding(12.dp),
               verticalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(state, modifier = Modifier.fillMaxWidth(), label = { Text("Resim yapıştırın ya da bırakın") })
            if (links.isNotEmpty() || pictures.isNotEmpty()) {
                Row(modifier = Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (link in links)
                        AsyncImage(model = link, contentDescription = "Alınan resim", contentScale = ContentScale.Crop,
                                   modifier = Modifier.size(72.dp).clip(RoundedCornerShape(12.dp)))
                    for (picture in pictures)
                        Image(bitmap = picture, contentDescription = "Alınan resim", contentScale = ContentScale.Crop,
                              modifier = Modifier.size(72.dp).clip(RoundedCornerShape(12.dp)))
                }
            }
            Text(if (last.isEmpty()) "Henüz bir şey gelmedi" else "Son gelen: $last · ${links.size + pictures.size} resim",
                 color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        }
        Text("Alana bir resim yapıştırın (Ctrl+V), sürükleyip bırakın ya da Android'de klavyeden bir GIF / çıkartma gönderin: " +
                 "resimleri çevreleyen contentReceiver alır, metin alana gider.",
             color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
    }
}
