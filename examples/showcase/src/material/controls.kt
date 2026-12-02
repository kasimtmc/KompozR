// Material screen: buttons, chips and selection controls.

@Composable
fun ButtonsSection() {
    val cs = MaterialTheme.colorScheme
    Section("Butonlar") {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { }) { Text("Button") }
            FilledTonalButton(onClick = { }) { Text("Tonal") }
            ElevatedButton(onClick = { }) { Text("Elevated") }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { }) { Text("Outlined") }
            TextButton(onClick = { }) { Text("Text") }
            Button(onClick = { }, enabled = false) { Text("Kapalı") }
        }
        // MotionScheme: the buttons below on Material 3's standard springs or the expressive ones
        // (MaterialExpressiveTheme's), which bounce as the corners morph and the held button grows.
        var expressiveMotion by remember { mutableStateOf(false) }
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = expressiveMotion, onCheckedChange = { expressiveMotion = it })
            Text(if (expressiveMotion) "MotionScheme.expressive()" else "MotionScheme.standard()", style = MaterialTheme.typography.bodyMedium)
        }
        MaterialTheme(colorScheme = MaterialTheme.colorScheme, motionScheme = if (expressiveMotion) MotionScheme.expressive() else MotionScheme.standard(),
                      shapes = MaterialTheme.shapes, typography = MaterialTheme.typography) {
            // M3 Expressive: the corners morph, squarer while held; toggle buttons turn square when checked.
            Button(onClick = { }, shapes = ButtonDefaults.shapes()) { Text("Basılı tut: köşeler") }
            // ButtonGroup: the button held grows and squeezes its neighbours.
            ButtonGroup(overflowIndicator = { }) {
                val labels = listOf("Önceki", "Oynat", "Sonraki")
                for (i in 0 until 3) {
                    customItem(
                        buttonGroupContent = {
                            val source = remember { MutableInteractionSource() }
                            if (i == 1) {
                                Button(onClick = { }, modifier = Modifier.animateWidth(source), interactionSource = source) { Text(labels[i]) }
                            } else {
                                FilledTonalButton(onClick = { }, modifier = Modifier.animateWidth(source), interactionSource = source) { Text(labels[i]) }
                            }
                        },
                        menuContent = { },
                    )
                }
            }
        }
        // From items: what doesn't fit goes into the ⋮ menu at the end. (Not fillMaxWidth: M15's
        // ButtonGroup measures its overflow indicator at most as wide as the room left, which a fixed width's
        // minimum exceeds — Constraints.copy throws there in Compose too.)
        var bold by remember { mutableStateOf(false) }
        var lastAction by remember { mutableStateOf("yok") }
        ButtonGroup(
            overflowIndicator = { menuState ->
                FilledIconButton(onClick = { if (menuState.isShowing) menuState.dismiss() else menuState.show() }) {
                    Icon(Icons.Filled.MoreVert, contentDescription = "Daha fazla")
                }
            },
        ) {
            clickableItem(onClick = { lastAction = "Kopyala" }, label = "Kopyala")
            clickableItem(onClick = { lastAction = "Yapıştır" }, label = "Yapıştır")
            toggleableItem(checked = bold, onCheckedChange = { bold = it }, label = "Kalın")
            clickableItem(onClick = { lastAction = "Sil" }, label = "Sil", icon = { Icon(Icons.Filled.Delete, contentDescription = null) })
            clickableItem(onClick = { lastAction = "Paylaş" }, label = "Paylaş", icon = { Icon(Icons.Filled.Share, contentDescription = null) })
        }
        Text("Son eylem: $lastAction${if (bold) " · kalın" else ""}", color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
        // A split button: the menu button turns round while its menu is open.
        var saveMenu by remember { mutableStateOf(false) }
        Box {
            SplitButtonLayout(
                leadingButton = { SplitButtonDefaults.LeadingButton(onClick = { }) { Text("Kaydet") } },
                trailingButton = {
                    SplitButtonDefaults.TrailingButton(checked = saveMenu, onCheckedChange = { saveMenu = it }) {
                        val rotation by animateFloatAsState(if (saveMenu) 180f else 0f)
                        Icon(Icons.Filled.KeyboardArrowDown, contentDescription = "Diğer kaydetme seçenekleri",
                             modifier = Modifier.size(SplitButtonDefaults.TrailingIconSize).graphicsLayer { rotationZ = rotation })
                    }
                },
            )
            DropdownMenu(expanded = saveMenu, onDismissRequest = { saveMenu = false }) {
                DropdownMenuItem(text = { Text("Farklı kaydet") }, onClick = { saveMenu = false })
                DropdownMenuItem(text = { Text("Taslak olarak kaydet") }, onClick = { saveMenu = false })
            }
        }
        val styles = remember { mutableStateListOf(true, false, false, false) }
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            ToggleButton(checked = styles[0], onCheckedChange = { styles[0] = it }) { Text("Kalın") }
            ElevatedToggleButton(checked = styles[1], onCheckedChange = { styles[1] = it }) { Text("İtalik") }
            FilledTonalToggleButton(checked = styles[2], onCheckedChange = { styles[2] = it }) { Text("Altı çizili") }
            OutlinedToggleButton(checked = styles[3], onCheckedChange = { styles[3] = it }) { Text("Üstü çizili") }
        }
    }
}

@Composable
fun ChipsSection() {
    val cs = MaterialTheme.colorScheme
    val drinks = remember { mutableStateListOf("Kahve") }
    val people = remember { mutableStateListOf("Ayşe", "Mehmet") }
    var openOnly by remember { mutableStateOf(false) }
    Section("Chip'ler") {
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (drink in listOf("Kahve", "Çay", "Su", "Ayran")) {
                val on = drink in drinks
                FilterChip(selected = on, onClick = { if (on) drinks.remove(drink) else drinks.add(drink) }, label = { Text(drink) },
                           leadingIcon = if (on) { { Icon(Icons.Filled.Check, contentDescription = "Seçili", modifier = Modifier.size(18.dp)) } } else null)
            }
        }
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            AssistChip(onClick = { }, label = { Text("Yol tarifi") },
                       leadingIcon = { Icon(Icons.Filled.Place, contentDescription = "Konum", modifier = Modifier.size(18.dp)) })
            SuggestionChip(onClick = { }, label = { Text("Bugün") })
            // Elevated: a shadow instead of the border.
            ElevatedAssistChip(onClick = { }, label = { Text("Paylaş") },
                               leadingIcon = { Icon(Icons.Filled.Share, contentDescription = "Paylaş", modifier = Modifier.size(18.dp)) })
            ElevatedFilterChip(selected = openOnly, onClick = { openOnly = !openOnly }, label = { Text("Şu an açık") })
            ElevatedSuggestionChip(onClick = { }, label = { Text("Yarın") })
            for (person in people) {
                InputChip(selected = false, onClick = { }, label = { Text(person) },
                          trailingIcon = {
                              IconButton(onClick = { people.remove(person) }, modifier = Modifier.size(24.dp)) {
                                  Icon(Icons.Filled.Close, contentDescription = "Kaldır", modifier = Modifier.size(18.dp))
                              }
                          })
            }
        }
        Text("Seçilen içecekler: ${drinks.joinToString(", ").ifEmpty { "yok" }}", color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
    }
}

// One end of the price range: bold while that thumb is held.
@Composable
private fun RangeEnd(value: Float, source: MutableInteractionSource) {
    val pressed by source.collectIsPressedAsState()
    val dragged by source.collectIsDraggedAsState()
    val held = pressed || dragged
    Text("%.0f".format(value), fontWeight = if (held) FontWeight.Bold else null,
         color = if (held) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
}

// The thumbs the slider section picks from. Material 3's bar is Compose's SliderDefaults.Thumb; the others are the
// app's own: the classic circle (a halo while held), any shape and an icon in a circle (a little bigger while held),
// and a pill with the value.
@Composable
fun CircleThumb(source: MutableInteractionSource) {
    val color = SliderDefaults.colors().thumbColor
    val pressed by source.collectIsPressedAsState()
    val dragged by source.collectIsDraggedAsState()
    val halo = pressed || dragged
    Box(modifier = Modifier.size(20.dp).drawBehind {
        if (halo) drawCircle(color.copy(alpha = 0.12f), radius = 20.dp.toPx())
        drawCircle(color, radius = 10.dp.toPx())
    })
}

@Composable
fun ShapeThumb(source: MutableInteractionSource, shape: Shape, size: DpSize) {
    val pressed by source.collectIsPressedAsState()
    val grow by animateFloatAsState(if (pressed) 1.15f else 1f, animationSpec = tween(120))
    Box(modifier = Modifier.size(size).graphicsLayer { scaleX = grow; scaleY = grow }.background(SliderDefaults.colors().thumbColor, shape))
}

@Composable
fun IconThumb(source: MutableInteractionSource, icon: ImageVector) {
    val pressed by source.collectIsPressedAsState()
    val grow by animateFloatAsState(if (pressed) 1.1f else 1f, animationSpec = tween(120))
    Box(modifier = Modifier.size(28.dp).graphicsLayer { scaleX = grow; scaleY = grow }.background(SliderDefaults.colors().thumbColor, CircleShape),
        contentAlignment = Alignment.Center) {
        Icon(icon, contentDescription = null, modifier = Modifier.size(16.8.dp), tint = MaterialTheme.colorScheme.onPrimary)
    }
}

@Composable
fun ValueThumb(source: MutableInteractionSource, value: Float) {
    val pressed by source.collectIsPressedAsState()
    val grow by animateFloatAsState(if (pressed) 1.1f else 1f, animationSpec = tween(120))
    Box(modifier = Modifier.graphicsLayer { scaleX = grow; scaleY = grow }.heightIn(min = 28.dp).widthIn(min = 40.dp)
            .background(SliderDefaults.colors().thumbColor, RoundedCornerShape(14.dp)).padding(8.dp, 4.dp),
        contentAlignment = Alignment.Center) {
        Text("%.0f".format(value), color = MaterialTheme.colorScheme.onPrimary, style = MaterialTheme.typography.labelMedium)
    }
}

// The thumb picked in the section (kind: the chip's index).
@Composable
fun PickedThumb(kind: Int, source: MutableInteractionSource, value: Float) {
    when (kind) {
        1 -> SliderDefaults.Thumb(interactionSource = source)
        2 -> ShapeThumb(source, RoundedCornerShape(6.dp), DpSize(22.dp, 22.dp))
        3 -> ShapeThumb(source, MaterialShapes.Diamond.toShape(), DpSize(26.dp, 26.dp))
        4 -> ShapeThumb(source, MaterialShapes.Cookie9Sided.toShape(), DpSize(28.dp, 28.dp))
        5 -> ShapeThumb(source, MaterialShapes.Sunny.toShape(), DpSize(28.dp, 28.dp))
        6 -> IconThumb(source, Icons.Filled.Favorite)
        7 -> ValueThumb(source, value)
        else -> CircleThumb(source)  // the classic circle
    }
}

// The classic thin track (4 dp, a dot for each step), the app's own beside Material 3's thick SliderDefaults.Track:
// the active part from `from` to `to` (fractions of its length).
@Composable
fun ClassicTrack(from: Float, to: Float, steps: Int) {
    val cs = MaterialTheme.colorScheme
    Box(modifier = Modifier.fillMaxWidth().height(4.dp).drawBehind {
        val length = size.width
        val corner = CornerRadius(2.dp.toPx())
        drawRoundRect(cs.surfaceContainerHighest, size = Size(length, size.height), cornerRadius = corner)
        drawRoundRect(cs.primary, topLeft = Offset(length * from, 0f), size = Size(length * (to - from), size.height), cornerRadius = corner)
        if (steps > 0) {
            for (i in 0..steps + 1) {
                val f = i / (steps + 1f)
                drawCircle(if (f >= from && f <= to) cs.onPrimary else cs.onSurfaceVariant, radius = 1.dp.toPx(), center = Offset(length * f, size.height / 2))
            }
        }
    })
}

@Composable
fun SelectionControlsSection() {
    val cs = MaterialTheme.colorScheme
    var size by remember { mutableStateOf("Orta") }
    var volume by remember { mutableStateOf(40f) }
    val toppings = remember { mutableStateListOf(true, false, false) }
    var rating by remember { mutableStateOf(3f) }
    var price by remember { mutableStateOf(200f..800f) }
    // The sliders' interaction sources: the value being moved stands out while held.
    val volumeSource = remember { MutableInteractionSource() }
    val priceFrom = remember { MutableInteractionSource() }
    val priceTo = remember { MutableInteractionSource() }
    var period by remember { mutableStateOf(1) }
    val transport = remember { mutableStateListOf(true, false, false) }
    var touchRoom by remember { mutableStateOf(true) }
    Section("Seçim kontrolleri") {
        // minimumInteractiveComponentSize: 48 dp of room to touch the controls (0: just their own size).
        Row(verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = touchRoom, onCheckedChange = { touchRoom = it })
            Text("48 dp dokunma alanı", modifier = Modifier.padding(start = 12.dp))
        }
        CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides if (touchRoom) 48.dp else 0.dp) {
            // TriStateCheckbox: all, none or some of the toppings (Indeterminate: a dash).
            val all = if (toppings.all { it }) ToggleableState.On else if (toppings.any { it }) ToggleableState.Indeterminate else ToggleableState.Off
            Row(verticalAlignment = Alignment.CenterVertically) {
                TriStateCheckbox(state = all, onClick = {
                    val on = all != ToggleableState.On
                    for (i in 0 until 3) toppings[i] = on
                })
                Text("Hepsi (TriStateCheckbox)")
            }
            // Each box with its label, onto the next line together where the row is narrow.
            FlowRow(modifier = Modifier.padding(start = 24.dp)) {
                val names = listOf("Peynir", "Zeytin", "Mantar")
                for (i in 0 until 3) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = toppings[i], onCheckedChange = { toppings[i] = it })
                        Text(names[i], modifier = Modifier.padding(end = 8.dp))
                    }
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                for (option in listOf("Küçük", "Orta", "Büyük")) {
                    RadioButton(selected = size == option, onClick = { size = option })
                    Text(option, modifier = Modifier.padding(end = 12.dp))
                }
            }
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Filled.Notifications, contentDescription = "Ses")
                Slider(value = volume, onValueChange = { volume = it }, modifier = Modifier.weight(1f).padding(8.dp, 0.dp),
                       valueRange = 0f..100f, interactionSource = volumeSource)
                val pressed by volumeSource.collectIsPressedAsState()
                val dragged by volumeSource.collectIsDraggedAsState()
                val held = pressed || dragged
                Text("%.0f".format(volume), modifier = Modifier.width(32.dp), fontWeight = if (held) FontWeight.Bold else null,
                     color = if (held) cs.primary else LocalContentColor.current, textAlign = TextAlign.End)
            }
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Icon(Icons.Filled.Star, contentDescription = "Puan")
                Slider(value = rating, onValueChange = { rating = it }, modifier = Modifier.weight(1f).padding(8.dp, 0.dp), valueRange = 1f..5f, steps = 3)
                Text("%.0f".format(rating), modifier = Modifier.width(32.dp), textAlign = TextAlign.End)
            }
            // systemGestureExclusion: two sliders out to the window's edges; a drag
            // from the edge moves the first, but is the system's back on the second.
            var edgeA by remember { mutableStateOf(0.05f) }
            var edgeB by remember { mutableStateOf(0.05f) }
            val window: Dp = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.width.toDp() }
            Text("Kenardan kenara (üstteki systemGestureExclusion ile korunur):", color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            Slider(value = edgeA, onValueChange = { edgeA = it }, modifier = Modifier.requiredWidth(window).systemGestureExclusion())
            Slider(value = edgeB, onValueChange = { edgeB = it }, modifier = Modifier.requiredWidth(window))
            Row {  // the end being dragged is shown bold
                Text("Fiyat aralığı: ", color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                RangeEnd(price.start, priceFrom)
                Text(" – ", color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                RangeEnd(price.endInclusive, priceTo)
                Text(" ₺", color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            }
            // (material3 1.6: a range slider of its own state, told each change)
            val priceState = rememberRangeSliderState(startValue = price.start, endValue = price.endInclusive, steps = 19, trackRange = 0f..1000f)
            RangeSlider(state = priceState, onValueChange = { priceState.startValue = it.start; priceState.endValue = it.endInclusive; price = it },
                        modifier = Modifier.fillMaxWidth(), startThumbInteractionSource = priceFrom, endThumbInteractionSource = priceTo)
            // M3 Expressive's vertical sliders: up for more (the second one in five steps).
            val loudness = rememberSliderState(value = 0.6f)
            val light = rememberSliderState(value = 0.5f, steps = 3)
            Row(modifier = Modifier.height(160.dp), horizontalArrangement = Arrangement.spacedBy(24.dp), verticalAlignment = Alignment.CenterVertically) {
                VerticalSlider(state = loudness, onValueChange = { loudness.value = it }, topToBottom = false)
                VerticalSlider(state = light, onValueChange = { light.value = it }, topToBottom = false)
                Text("Ses %${(loudness.value * 100).roundToInt()} · Işık %${(light.value * 100).roundToInt()}", color = cs.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
            }
            // The thumb and track to pick: the classic circle, Material 3's bar, shapes, an icon
            // or the value; the classic thin track or Material 3's thick one; steps or none.
            var thumbKind by remember { mutableStateOf(0) }
            var thickTrack by remember { mutableStateOf(false) }
            var stepped by remember { mutableStateOf(false) }
            var bubble by remember { mutableStateOf(true) }
            var picked by remember { mutableStateOf(40f) }
            val pickedSource = remember { MutableInteractionSource() }
            val rangeFrom = remember { MutableInteractionSource() }
            val rangeTo = remember { MutableInteractionSource() }
            Text("Slider imleci", style = MaterialTheme.typography.titleSmall)
            val thumbs = listOf("Daire", "M3 çubuk", "Kare", "Elmas", "Kurabiye", "Güneş", "Simge", "Değer")
            FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (i in 0 until 8) FilterChip(selected = thumbKind == i, onClick = { thumbKind = i }, label = { Text(thumbs[i]) })
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                FilterChip(selected = thickTrack, onClick = { thickTrack = !thickTrack }, label = { Text("M3 iz") })
                FilterChip(selected = stepped, onClick = { stepped = !stepped }, label = { Text("10 adım") })
                FilterChip(selected = bubble, onClick = { bubble = !bubble }, label = { Text("Değer balonu") })
            }
            // With the bubble: the thumb picked, in a Label showing the value while it is held.
            val pickedState = remember(stepped) { SliderState(value = picked, steps = if (stepped) 9 else 0, trackRange = 0f..100f) }
            Slider(state = pickedState, onValueChange = { pickedState.value = it; picked = it }, modifier = Modifier.fillMaxWidth(),
                   interactionSource = pickedSource,
                   thumb = { s ->
                       if (bubble) {
                           Label(label = { PlainTooltip { Text("%.0f".format(s.value)) } }, interactionSource = pickedSource) {
                               PickedThumb(thumbKind, pickedSource, s.value)
                           }
                       } else {
                           PickedThumb(thumbKind, pickedSource, s.value)
                       }
                   },
                   track = { s ->
                       if (thickTrack) SliderDefaults.Track(sliderState = s)
                       else ClassicTrack(0f, (s.value - 0f) / 100f, s.steps)
                   })
            // The same thumbs on a range (each its own), the track picked alike.
            var pickedRange by remember { mutableStateOf(20f..70f) }
            val pickedRangeState = remember(stepped) {
                RangeSliderState(startValue = pickedRange.start, endValue = pickedRange.endInclusive, steps = if (stepped) 9 else 0, trackRange = 0f..100f)
            }
            RangeSlider(state = pickedRangeState,
                        onValueChange = { pickedRangeState.startValue = it.start; pickedRangeState.endValue = it.endInclusive; pickedRange = it },
                        modifier = Modifier.fillMaxWidth(), startThumbInteractionSource = rangeFrom, endThumbInteractionSource = rangeTo,
                        startThumb = { s -> PickedThumb(thumbKind, rangeFrom, s.startValue) },
                        endThumb = { s -> PickedThumb(thumbKind, rangeTo, s.endValue) },
                        track = { s ->
                            if (thickTrack) SliderDefaults.Track(rangeSliderState = s)
                            else ClassicTrack(s.startValue / 100f, s.endValue / 100f, s.steps)
                        })
            // States of their own (rememberSliderState, rememberRangeSliderState): Material 3's look, values shown.
            val hours = rememberRangeSliderState(startValue = 9f, endValue = 17f, steps = 23, trackRange = 0f..24f)
            val hoursFrom = remember { MutableInteractionSource() }
            val hoursTo = remember { MutableInteractionSource() }
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("Saat: %02.0f–%02.0f".format(hours.startValue, hours.endValue), modifier = Modifier.width(120.dp), style = MaterialTheme.typography.bodyMedium)
                RangeSlider(state = hours, onValueChange = { hours.startValue = it.start; hours.endValue = it.endInclusive }, modifier = Modifier.weight(1f),
                            startThumbInteractionSource = hoursFrom, endThumbInteractionSource = hoursTo,
                            startThumb = { ValueThumb(hoursFrom, it.startValue) }, endThumb = { ValueThumb(hoursTo, it.endValue) },
                            track = { SliderDefaults.Track(rangeSliderState = it) })
            }
            val stars = rememberSliderState(value = 3f, steps = 3, trackRange = 1f..5f)
            val starsSource = remember { MutableInteractionSource() }
            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("SliderState: %.0f ★".format(stars.value), modifier = Modifier.width(120.dp), style = MaterialTheme.typography.bodyMedium)
                Slider(state = stars, onValueChange = { stars.value = it }, modifier = Modifier.weight(1f), interactionSource = starsSource,
                       thumb = { ValueThumb(starsSource, it.value) },
                       track = { SliderDefaults.Track(sliderState = it) })
            }
            SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                val labels = listOf("Gün", "Hafta", "Ay")
                for (i in 0 until 3) {
                    SegmentedButton(selected = period == i, onClick = { period = i }, shape = SegmentedButtonDefaults.itemShape(i, 3)) { Text(labels[i]) }
                }
            }
            // Several at once (MultiChoiceSegmentedButtonRow): each on or off; one that can't be picked.
            MultiChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                val ways = listOf("Yürüyüş", "Bisiklet", "Araba")
                for (i in 0 until 3) {
                    SegmentedButton(checked = transport[i], onCheckedChange = { transport[i] = it }, shape = SegmentedButtonDefaults.itemShape(i, 3),
                                    enabled = i != 2) { Text(ways[i]) }
                }
            }
            // M3 Expressive's connected button group: toggle buttons 2 dp apart, the checked one round.
            var view by remember { mutableStateOf(0) }
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(ButtonGroupDefaults.ConnectedSpaceBetween)) {
                val views = listOf("Liste", "Izgara", "Harita")
                for (i in 0 until 3) {
                    FilledTonalToggleButton(checked = view == i, onCheckedChange = { view = i }, modifier = Modifier.weight(1f),
                                            shapes = when (i) {
                                                0 -> ButtonGroupDefaults.connectedLeadingButtonShapes()
                                                2 -> ButtonGroupDefaults.connectedTrailingButtonShapes()
                                                else -> ButtonGroupDefaults.connectedMiddleButtonShapes()
                                            }) { Text(views[i]) }
                }
            }
        }
    }
}
