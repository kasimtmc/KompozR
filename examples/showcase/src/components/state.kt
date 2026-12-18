// Components screen: icons, state flows, movable content, channels, the lifecycle, platform services, a chat.

@Kompozable
fun IconGallery() {
    val icons = listOf("Add" to Icons.Filled.Add, "ArrowBack" to Icons.AutoMirrored.Filled.ArrowBack, "Check" to Icons.Filled.Check, "Close" to Icons.Filled.Close,
                       "Delete" to Icons.Filled.Delete, "Edit" to Icons.Filled.Edit, "Favorite" to Icons.Filled.Favorite, "FavoriteBorder" to Icons.Filled.FavoriteBorder,
                       "Home" to Icons.Filled.Home, "Info" to Icons.Filled.Info, "Menu" to Icons.Filled.Menu, "MoreVert" to Icons.Filled.MoreVert,
                       "Notifications" to Icons.Filled.Notifications, "Person" to Icons.Filled.Person, "Search" to Icons.Filled.Search, "Settings" to Icons.Filled.Settings,
                       "Share" to Icons.Filled.Share, "Star" to Icons.Filled.Star, "Email" to Icons.Filled.Email, "Lock" to Icons.Filled.Lock,
                       "Place" to Icons.Filled.Place, "Refresh" to Icons.Filled.Refresh, "Visibility" to Icons.Filled.Visibility, "DarkMode" to Icons.Filled.DarkMode,
                       "PlayArrow" to Icons.Filled.PlayArrow, "Pause" to Icons.Filled.Pause, "List" to Icons.AutoMirrored.Filled.List, "CheckCircle" to Icons.Filled.CheckCircle,
                       "AccountCircle" to Icons.Filled.AccountCircle, "KeyboardArrowUp" to Icons.Filled.KeyboardArrowUp)
    Section("Icon") {
        for (row in 0 until icons.size step 5) {
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                for (i in row until min(icons.size, row + 5)) {
                    val (name, icon) = icons[i]
                    Column(modifier = Modifier.width(60.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        Icon(icon, contentDescription = name)
                        Text(name, fontSize = 9.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

@Kompozable
fun IconButtons() {
    var liked by remember { mutableStateOf(false) }
    Section("IconButton") {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { liked = !liked }) {
                Icon(if (liked) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder, contentDescription = "Beğen",
                     tint = if (liked) MaterialTheme.colorScheme.error else LocalContentColor.current)
            }
            FilledIconButton(onClick = {}) { Icon(Icons.Filled.Add, contentDescription = "Ekle") }
            FilledTonalIconButton(onClick = {}) { Icon(Icons.Filled.Edit, contentDescription = "Düzenle") }
            IconButton(onClick = {}, enabled = false) { Icon(Icons.Filled.Delete, contentDescription = "Sil") }
            OutlinedIconButton(onClick = {}) { Icon(Icons.Filled.Share, contentDescription = "Paylaş") }
            Icon(Icons.Filled.Star, contentDescription = "Büyük yıldız", modifier = Modifier.size(40.dp), tint = MaterialTheme.colorScheme.primary)
        }
        // The toggles: each keeps its own on/off; `checked` picks the colors.
        var starred by remember { mutableStateOf(false) }
        var bell by remember { mutableStateOf(true) }
        var pinned by remember { mutableStateOf(false) }
        var locked by remember { mutableStateOf(false) }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconToggleButton(checked = starred, onCheckedChange = { starred = it }) { Icon(Icons.Filled.Star, contentDescription = "Yıldızla") }
            FilledIconToggleButton(checked = bell, onCheckedChange = { bell = it }) { Icon(Icons.Filled.Notifications, contentDescription = "Bildirimler") }
            FilledTonalIconToggleButton(checked = pinned, onCheckedChange = { pinned = it }) { Icon(Icons.Filled.Place, contentDescription = "Sabitle") }
            OutlinedIconToggleButton(checked = locked, onCheckedChange = { locked = it }) { Icon(Icons.Filled.Lock, contentDescription = "Kilitle") }
            FilledIconToggleButton(checked = true, onCheckedChange = {}, enabled = false) { Icon(Icons.Filled.Check, contentDescription = "Seçili") }
        }
        // Under the toggles: beside them (48 dp of room each) it would be squeezed on a phone.
        Text((if (bell) "Bildirim açık" else "Bildirim kapalı") + (if (locked) ", kilitli" else ""), style = MaterialTheme.typography.bodySmall)
    }
}

// A ViewModel: the screen's state as StateFlows, set by a coroutine of its own (viewModelScope); the
// screen reads them with collectAsState(). It belongs to the Components entry of the NavHost, so a
// download goes on while another tab is shown, and stops when the entry is gone (viewModelScope
// cancelled). (KompozR's coroutines run on the UI thread — its worker threads are withBackground's, whose work
// can't write the ViewModel's flows —: a pause between the steps is a delay.)
class DownloadViewModel : ViewModel() {
    val progress = MutableStateFlow(0f)
    val status = MutableStateFlow("Hazır")
    private var job: Job? = null

    fun start() {
        cancel()
        job = viewModelScope.launch {
            for (i in 1..100) {
                delay(30)
                progress.value = i / 100f
                status.value = "İndiriliyor… %$i"
            }
            status.value = "Tamamlandı"
        }
    }

    fun cancel() {
        val running = job
        if (running != null && running.isActive) {
            running.cancel()
            status.value = "İptal edildi"
        }
        job = null
    }
}

@Kompozable
fun StateFlowSection() {
    val vm = viewModel<DownloadViewModel>()
    val progress by vm.progress.collectAsState()
    val status by vm.status.collectAsState()
    Section("StateFlow · collectAsState · viewModel()") {
        Text("İş bir iş parçacığında yürür ve StateFlow'ları günceller; ekran onları collectAsState() ile okur. " +
                 "ViewModel bu ekranın gezinme girdisine ait: başka sekmeye geçip dönünce indirme sürmüş olur.",
             color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        LinearProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth().padding(0.dp, 12.dp))
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Button(onClick = { vm.start() }) { Text("İndir") }
            OutlinedButton(onClick = { vm.cancel() }) { Text("İptal") }
            Text(status, modifier = Modifier.weight(1f), textAlign = TextAlign.End, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

// What a city search gives: searching, or the cities found.
data class CityResults(val searching: Boolean, val cities: List<String>)

// A search as Compose apps write it with flows: the query waits until typing stops
// (debounce), each query is searched (a pretend 600 ms lookup; a newer query cancels it:
// flatMapLatest), and the results are a StateFlow the screen reads (stateIn). The query lives in
// the SavedStateHandle: Android ending the app in the background and bringing it back finds it
// still typed (and searched).
class CitySearchViewModel(private val state: SavedStateHandle) : ViewModel() {
    val query: StateFlow<String> = state.getStateFlow("query", "")
    // One-off events for the screen (a SharedFlow: nothing is kept for when nobody listens).
    val events = MutableSharedFlow<String>()
    // Searched only while the screen collects the results, and five seconds after it stopped.
    val results: StateFlow<CityResults> = query.debounce(300).flatMapLatest { search(it) }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5000), CityResults(false, emptyList()))

    fun setQuery(q: String) {
        state["query"] = q
    }

    private fun search(q: String): Flow<CityResults> = flow {
        val all = listOf("Adana", "Ankara", "Antalya", "Bursa", "Çanakkale", "Denizli", "Diyarbakır",
                         "Edirne", "Erzurum", "Eskişehir", "Gaziantep", "İstanbul", "İzmir", "Kayseri",
                         "Konya", "Malatya", "Mardin", "Samsun", "Trabzon", "Van")
        if (q.isEmpty()) {
            emit(CityResults(false, emptyList()))
        } else {
            emit(CityResults(true, emptyList()))
            delay(600)
            val found = all.filter { it.lowercase().contains(q.lowercase()) }  // ASCII letters; enough for a demo
            events.tryEmit("\"$q\": ${found.size} şehir")
            emit(CityResults(false, found))
        }
    }
}

@Kompozable
fun FlowSearchSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val vm = viewModel<CitySearchViewModel>()
    val query by vm.query.collectAsState()
    // Collected only while the screen is at least started: in the background (or on another
    // tab) it lets go, and five seconds later stateIn stops searching.
    val results by vm.results.collectAsStateWithLifecycle()
    var lastEvent by remember { mutableStateOf("") }
    LaunchedEffect(vm) {  // the events, while this is shown
        vm.events.collect { lastEvent = it }
    }
    Section("Flow · debounce · flatMapLatest · stateIn · SharedFlow") {
        Text("Yazmayı bırakınca (300 ms) aranır; yeni bir sorgu süren aramayı iptal eder. Sonuçlar ViewModel'de " +
                 "bir StateFlow (WhileSubscribed: yalnızca ekran dinlerken aranır); biten arama bir SharedFlow olayı yayınlar. " +
                 "Sorgu SavedStateHandle'da: uygulama arka planda kapatılıp geri gelince yazılı kalır.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        OutlinedTextField(value = query, onValueChange = { vm.setQuery(it) }, modifier = Modifier.fillMaxWidth(),
                          singleLine = true, placeholder = { Text("örn. an") }, label = { Text("Şehir ara") })
        if (results.searching) Text("aranıyor…", color = cs.primary, style = typography.bodyMedium)
        else if (query.isNotEmpty() && results.cities.isEmpty()) Text("bulunamadı", style = typography.bodyMedium)
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (city in results.cities) SuggestionChip(onClick = {}, label = { Text(city) })
        }
        if (lastEvent.isNotEmpty())
            Text("Son olay (SharedFlow): $lastEvent", color = cs.onSurfaceVariant, style = typography.bodySmall)
    }
}

// movableContentOf: a card with a count and a running timer moves between a Row and a Column
// without starting over.
@Kompozable
fun MovableContentSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var sideBySide by remember { mutableStateOf(true) }
    val card = remember {
        movableContentOf {
            var taps by remember { mutableStateOf(0) }
            var seconds by remember { mutableStateOf(0) }
            LaunchedEffect(Unit) {  // keeps running wherever the card goes
                while (true) {
                    delay(1000)
                    seconds++
                }
            }
            Column(modifier = Modifier.background(cs.primaryContainer, RoundedCornerShape(12.dp)).clickable { taps++ }.padding(12.dp)) {
                Text("Dokunuş: $taps", color = cs.onPrimaryContainer, style = typography.titleMedium)
                Text("$seconds sn önce başladı", color = cs.onPrimaryContainer, style = typography.bodySmall)
            }
        }
    }
    val other: @Kompozable () -> Unit = {
        Box(modifier = Modifier.background(cs.surfaceContainerHighest, RoundedCornerShape(12.dp)).padding(12.dp)) {
            Text("Öbür içerik", color = cs.onSurfaceVariant, style = typography.bodyMedium)
        }
    }
    Section("movableContentOf") {
        Text("Kart Row ile Column arasında taşınır: dokunuş sayısı ve çalışan zamanlayıcısı baştan başlamaz.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        FilledTonalButton(onClick = { sideBySide = !sideBySide }) { Text(if (sideBySide) "Alt alta diz" else "Yan yana diz") }
        if (sideBySide)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                card()
                other()
            }
        else
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                other()
                card()
            }
    }
}

// A Channel between a button and a slow kitchen: each order made once, in turn, at most three
// waiting (trySend says no when it is full); produce counts down from a coroutine.
@Kompozable
fun ChannelSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val orders = remember { Channel<Int>(3) }
    var kitchen by remember { mutableStateOf("Mutfak boş") }
    var waiting by remember { mutableStateOf(0) }
    var next by remember { mutableStateOf(1) }
    var refused by remember { mutableStateOf(false) }
    var countdown by remember { mutableStateOf("") }
    val scope = rememberCoroutineScope()
    LaunchedEffect(Unit) {  // one order at a time
        orders.consumeEach { order ->
            waiting--
            kitchen = "Sipariş $order hazırlanıyor…"
            delay(1500)
            kitchen = "Sipariş $order hazır"
        }
    }
    Section("Channel · trySend · receive · produce") {
        Text("Mutfak siparişleri sırayla ve birer kez hazırlar; kanalda en çok 3 sipariş bekler, dolunca trySend reddeder.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Button(onClick = {
                val taken = orders.trySend(next).isSuccess
                refused = !taken
                if (taken) {
                    next++
                    waiting++
                }
            }) { Text("Sipariş ver") }
            Text("Bekleyen: $waiting")
        }
        Text(kitchen, style = typography.titleMedium)
        if (refused) Text("Kanal dolu: sipariş alınmadı", color = cs.error, style = typography.bodySmall)
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            OutlinedButton(onClick = {
                scope.launch {
                    val numbers = scope.produce<Int> {
                        for (i in 5 downTo 1) {
                            send(i)
                            delay(600)
                        }
                    }
                    numbers.consumeEach { countdown = it.toString() }
                    countdown = "Başla!"
                }
            }) { Text("Geri say (produce)") }
            Text(countdown, color = cs.primary, style = typography.titleLarge)
        }
    }
}

// The screen's lifecycle (its navigation entry's, capped by the app's): an observer that logs
// the events, a "player" that plays only while it is resumed (LifecycleResumeEffect), and a
// clock flow collected with collectAsStateWithLifecycle — in the background it stops.
class LifecycleViewModel : ViewModel() {
    val events = MutableStateFlow(listOf<String>())
    val resumes = MutableStateFlow(0)
    val clockStarts = MutableStateFlow(0)
    // A clock as a flow, kept going only while someone collects it (WhileSubscribed).
    val seconds: StateFlow<Int> = flow {
        clockStarts.value = clockStarts.value + 1
        var s = 0
        while (true) {
            emit(s)
            s++
            delay(1000)
        }
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(0), 0)
    private var watching = false
    private val since: Long = System.currentTimeMillis()

    // Watches the entry's lifecycle for as long as the entry (and so this ViewModel) is there,
    // shown or not: what happens while it is on another tab is logged too.
    fun watch(lifecycle: Lifecycle) {
        if (watching) return
        watching = true
        lifecycle.addObserver(LifecycleEventObserver { _, e ->
            val at = (System.currentTimeMillis() - since) / 1000.0
            val line = "%6.1f sn  %s".format(at, e.name)
            events.value = (events.value + line).takeLast(6)
            if (e == Lifecycle.Event.ON_RESUME) resumes.value = resumes.value + 1
        })
    }
}

@Kompozable
fun LifecycleSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val owner = LocalLifecycleOwner.current
    val vm = viewModel<LifecycleViewModel>()
    vm.watch(owner.lifecycle)
    val state by owner.lifecycle.currentStateAsState()
    var playing by remember { mutableStateOf(false) }
    var position by remember { mutableStateOf(0f) }
    var inView by remember { mutableStateOf(false) }  // (and only while it shows, as a player plays)
    LifecycleResumeEffect(Unit) {
        playing = true
        onPauseOrDispose { playing = false }  // paused, or left the composition
    }
    LaunchedEffect(playing && inView) {
        while (playing && inView) {
            delay(50)
            position = if (position + 0.004f >= 1f) 0f else position + 0.004f
        }
    }
    val seconds by vm.seconds.collectAsStateWithLifecycle()
    val starts by vm.clockStarts.collectAsState()
    val resumes by vm.resumes.collectAsState()
    val events by vm.events.collectAsState()
    Section("Lifecycle · LifecycleResumeEffect · collectAsStateWithLifecycle") {
        val name = when (state) {
            Lifecycle.State.DESTROYED -> "DESTROYED"
            Lifecycle.State.INITIALIZED -> "INITIALIZED"
            Lifecycle.State.CREATED -> "CREATED"
            Lifecycle.State.STARTED -> "STARTED"
            else -> "RESUMED"
        }
        Text("Masaüstünde pencere odağı kaybedince STARTED, simge durumuna küçültülünce CREATED olur; Android'de uygulama " +
                 "arka plana geçince. Başka sekmeye geçince bu ekranın girdisi CREATED'a iner.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        Text("Bu ekran: $name · öne gelme: $resumes", modifier = Modifier.padding(0.dp, 8.dp, 0.dp, 0.dp), style = typography.titleSmall)
        Row(modifier = Modifier.fillMaxWidth().padding(0.dp, 8.dp).onVisibilityChanged(minFractionVisible = 0f) { inView = it },
            horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(if (playing) Icons.Filled.PlayArrow else Icons.Filled.Pause, contentDescription = if (playing) "Oynatılıyor" else "Duraklatıldı")
            LinearProgressIndicator(progress = { position }, modifier = Modifier.weight(1f))
            Text(if (playing) "oynatılıyor" else "duraklatıldı", style = typography.bodyMedium)
        }
        Text("Saat akışı: $seconds sn (akış $starts kez başladı; arka plandayken toplanmaz, dönünce yeniden başlar)", style = typography.bodyMedium)
        Column(modifier = Modifier.fillMaxWidth().padding(0.dp, 8.dp, 0.dp, 0.dp).background(cs.surfaceContainerHigh, RoundedCornerShape(12.dp)).padding(12.dp)) {
            for (e in events) Text(e, fontFamily = FontFamily.Monospace, style = typography.bodySmall)
        }
    }
}

// A chat message; `mine`: sent from this side.
data class ChatMessage(val id: Int, val text: String, val mine: Boolean)

// The opening conversation, newest first.
fun openingMessages(): List<ChatMessage> {
    val lines = listOf("Selam!", "Merhaba, nasılsın?", "İyiyim, KompozR'ı deniyorum.", "Nasıl gidiyor?",
                       "Liste ters: en yenisi altta.", "reverseLayout = true ile mi?", "Evet, sohbetler gibi.")
    return lines.mapIndexed { i, line -> ChatMessage(i, line, i % 2 == 0) }.reversed()
}

// A chat: LazyColumn(reverseLayout) keeps the newest message (item 0) at the bottom; a new one
// comes in there, and the list glides back down to it if it was scrolled up.
@Kompozable
fun ChatSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var messages by remember { mutableStateOf(openingMessages()) }
    var draft by remember { mutableStateOf("") }
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val add: (String, Boolean) -> Unit = { text, mine ->
        val id = if (messages.isEmpty()) 0 else messages.first().id + 1
        messages = listOf(ChatMessage(id, text, mine)) + messages
    }
    val send: () -> Unit = {
        if (draft.isNotEmpty()) {
            add(draft, true)
            draft = ""
            scope.launch {
                list.animateScrollToItem(0)
                delay(700)
                add("👍", false)  // an answer
                list.animateScrollToItem(0)
            }
        }
    }
    Section("Sohbet · reverseLayout · animateScrollToItem") {
        Text("İlk öğe altta durur, yenisi oraya gelir; yukarı kaydırılmışsa liste kayarak en yeniye döner.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        LazyColumn(modifier = Modifier.fillMaxWidth().height(240.dp).background(cs.surfaceContainerLow, RoundedCornerShape(12.dp)),
                   state = list, contentPadding = PaddingValues(12.dp, 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp), reverseLayout = true) {
            items(messages, key = { it.id }) { m ->
                Box(modifier = Modifier.fillMaxWidth().animateItem(), contentAlignment = if (m.mine) Alignment.CenterEnd else Alignment.CenterStart) {
                    Box(modifier = Modifier
                            .widthIn(0.dp, 260.dp)
                            .background(if (m.mine) cs.primary else cs.surfaceContainerHighest, RoundedCornerShape(16.dp))
                            .padding(12.dp, 8.dp)) { Text(m.text, color = if (m.mine) cs.onPrimary else cs.onSurface) }
                }
            }
        }
        Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(value = draft, onValueChange = { draft = it }, modifier = Modifier.weight(1f),
                              singleLine = true, placeholder = { Text("Mesaj") }, keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                              keyboardActions = KeyboardActions(onSend = { send() }))
            IconButton(onClick = send) { Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Gönder") }
        }
    }
}

// Platform services: links (the browser, or this app's own kompoz:// address through the
// system), the software keyboard, haptic feedback and the clipboard.
// The primes below `limit` (a sieve), counted on a worker thread (withBackground: Compose's
// withContext(Dispatchers.Default)), and how long it took.
data class PrimeCount(val count: Int, val millis: Long)

suspend fun countPrimesInBackground(limit: Int): PrimeCount {
    val start = System.currentTimeMillis()
    val count = withBackground {
        val composite = BooleanArray(limit + 1)
        var n = 0
        for (i in 2..limit) {
            if (composite[i]) continue
            n++
            var j = i.toLong() * i
            while (j <= limit) {
                composite[j.toInt()] = true
                j += i
            }
        }
        n
    }
    return PrimeCount(count, System.currentTimeMillis() - start)
}

@Kompozable
fun PlatformServicesSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val links = LocalUriHandler.current
    val keyboard = LocalSoftwareKeyboardController.current
    val haptics = LocalHapticFeedback.current
    val clipboard = LocalClipboardManager.current
    val board = LocalClipboard.current  // Compose 1.8's
    val scope = rememberCoroutineScope()
    var screenOn by remember { mutableStateOf(false) }
    var sensitive by remember { mutableStateOf(false) }
    var card by remember { mutableStateOf("4111 1111 1111 1111") }
    var email by remember { mutableStateOf("") }
    val password = rememberTextFieldState()
    var signedIn by remember { mutableStateOf("") }
    val autofill = LocalAutofillManager.current
    var note by remember { mutableStateOf("KompozR") }
    var pasted by remember { mutableStateOf("") }
    Section("Platform · bağlantı · klavye · titreşim · pano") {
        Text("LocalUriHandler, LocalSoftwareKeyboardController, LocalHapticFeedback, LocalClipboardManager: Compose'daki " +
                 "gibi. kompoz:// adresini uygulamanın kendi NavHost'u tanıdığı için doğrudan içeride açar. " +
                 "Titreşim Android'de sistemin dokunma geri bildirimi ayarına uyar; uzun basışlar ve seçim tutamaçları " +
                 "kendileri titreşir.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { links.openUri("https://developer.android.com/compose") }) { Text("Compose belgeleri") }
            OutlinedButton(onClick = { links.openUri("kompoz://item/7") }) { Text("kompoz://item/7") }
        }
        OutlinedTextField(value = note, onValueChange = { note = it }, modifier = Modifier.fillMaxWidth(), singleLine = true,
                          label = { Text("Not (Bitti klavyeyi gizler)") },
                          keyboardActions = KeyboardActions(onDone = { keyboard?.hide() }))
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = { keyboard?.hide() }) { Text("Klavyeyi gizle") }
            TextButton(onClick = { keyboard?.show() }) { Text("Klavyeyi göster") }
        }
        // keepScreenOn: the screen stays on while the switch is on (a Box with it is laid out).
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = screenOn, onCheckedChange = { screenOn = it })
            Text("Ekranı açık tut (keepScreenOn)", modifier = Modifier.weight(1f))
            if (screenOn) Box(modifier = Modifier.size(1.dp).keepScreenOn())
        }
        // sensitiveContent: while the switch is on, the card field hides the window from screen
        // shares and recordings (Android 15+: they show it blank).
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = sensitive, onCheckedChange = { sensitive = it })
            Text("Hassas içerik (sensitiveContent)", modifier = Modifier.weight(1f))
        }
        OutlinedTextField(value = card, onValueChange = { card = it }, modifier = Modifier.fillMaxWidth().sensitiveContent(sensitive),
                          singleLine = true, label = { Text(if (sensitive) "Kart numarası (paylaşımda gizli)" else "Kart numarası") })
        // Autofill: a password manager fills the fields marked with a contentType, and offers to
        // keep them when the form is sent (commit).
        Text("Giriş formu (autofill): parola yöneticisi doldurur, Giriş'te kaydetmeyi önerir.", color = cs.onSurfaceVariant, style = typography.bodyMedium)
        OutlinedTextField(value = email, onValueChange = { email = it },
                          modifier = Modifier.fillMaxWidth().semantics { contentType = ContentType.Username + ContentType.EmailAddress },
                          singleLine = true, label = { Text("E-posta") }, keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email))
        OutlinedSecureTextField(state = password, modifier = Modifier.fillMaxWidth().semantics { contentType = ContentType.Password }, label = { Text("Parola") })
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Button(onClick = {
                autofill?.commit()
                signedIn = if (email.isEmpty()) "" else "Giriş: $email"
            }) { Text("Giriş yap") }
            TextButton(onClick = {
                autofill?.cancel()
                email = ""
                password.setTextAndPlaceCursorAtEnd("")
                signedIn = ""
            }) { Text("Temizle") }
            Text(signedIn, modifier = Modifier.weight(1f), style = typography.bodyMedium)
        }
        // LocalViewConfiguration: the platform's gesture thresholds (Android's own there).
        val gestures = LocalViewConfiguration.current
        Text("ViewConfiguration: uzun basma ${gestures.longPressTimeoutMillis} ms · çift dokunma ${gestures.doubleTapTimeoutMillis} ms · " +
                 "eşik ${"%.1f".format(gestures.touchSlop / LocalDensity.current.density)} dp · en hızlı fırlatma ${(gestures.maximumFlingVelocity / LocalDensity.current.density).roundToInt()} dp/s",
             color = cs.onSurfaceVariant, style = typography.bodySmall)
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((type, label) in listOf(HapticFeedbackType.LongPress to "Uzun basma", HapticFeedbackType.Confirm to "Onay",
                                         HapticFeedbackType.Reject to "Ret", HapticFeedbackType.SegmentTick to "Tık", HapticFeedbackType.ToggleOn to "Açma"))
                FilledTonalButton(onClick = { haptics.performHapticFeedback(type) }) { Text(label) }
        }
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { clipboard.setText(AnnotatedString(note)) }) { Text("Notu kopyala") }
            OutlinedButton(onClick = { pasted = if (clipboard.hasText()) clipboard.getText()?.text ?: "" else "(boş)" }) { Text("Panoda ne var?") }
            // Clipboard / ClipEntry, in a coroutine: the entry into the note.
            OutlinedButton(onClick = {
                scope.launch {
                    val entry = board.getClipEntry()
                    val text = entry?.readPlainText()
                    if (text != null) note = text
                    pasted = if (entry != null) "getClipEntry: " + (text ?: "") else "getClipEntry: boş"
                }
            }) { Text("Notun yerine yapıştır") }
        }
        if (pasted.isNotEmpty()) Text("Panoda: $pasted", color = cs.onSurfaceVariant, style = typography.bodySmall)
        // withBackground (Compose's withContext(Dispatchers.Default)) in a suspend function: the primes
        // below thirty million counted on a worker thread; the spinner keeps turning meanwhile.
        var primes by remember { mutableStateOf("—") }
        var counting by remember { mutableStateOf(false) }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            FilledTonalButton(onClick = {
                if (!counting) {
                    counting = true
                    scope.launch {
                        val result = countPrimesInBackground(30000000)
                        primes = "${result.count} asal (${result.millis} ms)"
                        counting = false
                    }
                }
            }) { Text("Arkada hesapla") }
            if (counting) CircularProgressIndicator(modifier = Modifier.size(24.dp))
            Text(primes, style = typography.bodyMedium)
        }
    }
}

// The system's authentication prompt in front of a note; the window out of screenshots and the recents screen while a
// switch is on; what Android says of the activity in front.
@Kompozable
fun SecuritySection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val authenticator = LocalAuthenticator.current
    val activity = LocalActivity.current
    val inFront = rememberIsTopResumedActivity()
    val scope = rememberCoroutineScope()
    var open by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf("Not kilitli") }
    var secure by remember { mutableStateOf(false) }
    var recents by remember { mutableStateOf(true) }
    var left by remember { mutableStateOf(0) }
    DisposableEffect(activity) {
        val listener = Consumer { info: TopResumedActivityChangedInfo -> if (!info.isTopResumed) left++ }
        activity?.addOnTopResumedActivityChangedListener(listener)
        onDispose { activity?.removeOnTopResumedActivityChangedListener(listener) }
    }
    fun ask(allowed: AllowedAuthenticators) {
        scope.launch {
            val can = authenticator.availability(allowed)
            if (!can.isAvailable()) {
                status = if (can == AuthenticationAvailability.NoneEnrolled) "Kayıtlı bir kilit ya da biyometri yok" else "Burada kullanılamıyor ($can)"
                return@launch
            }
            val result = authenticator.authenticate(
                AuthenticationRequest(title = "Notu göster", subtitle = "KompozR vitrini", allowedAuthenticators = allowed),
            )
            open = result is AuthenticationResult.Succeeded
            status = when (result) {
                is AuthenticationResult.Succeeded -> "Doğrulandı"
                is AuthenticationResult.Cancelled -> "Vazgeçildi"
                is AuthenticationResult.Failed -> "Olmadı: ${result.reason} ${result.message}"
            }
        }
    }
    Section("LocalAuthenticator · secureWindow") {
        Text("Sistemin kendi kimlik doğrulama istemi: Android'de BiometricPrompt, Windows'ta Hello, macOS'ta Touch ID ya da " +
                 "parola, Linux'ta polkit. secureWindow pencereyi ekran görüntülerinin ve son uygulamaların dışında tutar.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { ask(AllowedAuthenticators.BiometricOrDeviceCredential) }) { Text("Kilidi aç") }
            OutlinedButton(onClick = { ask(AllowedAuthenticators.Biometric) }) { Text("Yalnız biyometri") }
            OutlinedButton(onClick = { ask(AllowedAuthenticators.DeviceCredential) }) { Text("Yalnız ekran kilidi") }
            if (open) TextButton(onClick = {
                open = false
                status = "Not kilitli"
            }) { Text("Kilitle") }
        }
        Text(status, color = cs.primary, style = typography.bodyMedium)
        if (open) Text(if (inFront) "Gizli not: çay 80 derecede demlenir." else "•••")
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = secure, onCheckedChange = { secure = it })
            Text("Güvenli pencere (secureWindow)", modifier = Modifier.weight(1f))
            if (secure) Box(modifier = Modifier.size(1.dp).secureWindow())
        }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = recents, onCheckedChange = {
                recents = it
                activity?.setRecentsScreenshotEnabled(it)
            })
            Text("Son uygulamalarda resmi görünsün (Android 13+)", modifier = Modifier.weight(1f))
        }
        Text("Öndeki etkinlik: ${if (inFront) "evet" else "hayır"} · çoklu pencere: ${if (activity?.isInMultiWindowMode == true) "evet" else "hayır"} · önden ayrılış: $left",
             color = cs.onSurfaceVariant, style = typography.bodySmall)
    }
}

// A note kept in the system's secret store (the keychain, the Credential Manager, the Secret Service, the Android
// Keystore), read back and deleted; what each call answered.
@Kompozable
fun SecretStoreSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val store = remember { SecretStore() }
    val scope = rememberCoroutineScope()
    var note by remember { mutableStateOf("çay 80 derecede demlenir") }
    var status by remember { mutableStateOf(if (store.isSupported()) "Hizmet: ${store.service()}" else "Bu platformda gizli bilgi deposu yok") }
    Section("SecretStore") {
        Text("Küçük gizli bilgiler sistemin kendi deposunda: macOS'ta anahtar zinciri, Windows'ta Kimlik Bilgisi Yöneticisi, " +
                 "Linux'ta Secret Service, Android'de Keystore'un anahtarıyla mühürlenmiş bir dosya. Web'de yok.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        OutlinedTextField(value = note, onValueChange = { note = it }, modifier = Modifier.fillMaxWidth(), singleLine = true, label = { Text("Gizli not") })
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = {
                scope.launch {
                    val saved = store.setString("vitrin-notu", note)
                    status = if (saved.isSuccess) "Kaydedildi" else "Kaydedilemedi: ${saved.exceptionOrNull()}"
                }
            }) { Text("Kaydet") }
            OutlinedButton(onClick = {
                scope.launch {
                    val read = store.getString("vitrin-notu")
                    status = if (read.isSuccess) "Okundu: ${read.getOrThrow() ?: "(kayıtlı not yok)"}" else "Okunamadı: ${read.exceptionOrNull()}"
                }
            }) { Text("Oku") }
            OutlinedButton(onClick = {
                scope.launch {
                    val deleted = store.delete("vitrin-notu")
                    status = if (deleted.isFailure) "Silinemedi: ${deleted.exceptionOrNull()}"
                        else if (deleted.getOrThrow()) "Silindi" else "Silinecek not yoktu"
                }
            }) { Text("Sil") }
        }
        Text(status, color = cs.primary, style = typography.bodyMedium)
    }
}

// A pattern to try by hand, with its name.
data class HapticSample(val name: String, val pattern: HapticPattern)

// Taps alone, a vibration rising and falling, both together, a vibration getting sharper.
val hapticSamples: List<HapticSample> = listOf(
    HapticSample("Kalp atışı", HapticPattern(
        listOf(HapticTransient(), HapticTransient(timeMillis = 150, intensity = 0.6f, sharpness = 0.2f)), durationMillis = 900)),
    HapticSample("Dalga", HapticPattern(
        listOf(HapticContinuous(durationMillis = 1200)),
        curves = listOf(HapticParameterCurve(HapticParameter.Intensity,
            listOf(HapticCurvePoint(0, 0f), HapticCurvePoint(600, 1f), HapticCurvePoint(1200, 0f)))))),
    HapticSample("Vuruş ve yankı", HapticPattern(
        listOf(HapticTransient(sharpness = 0.8f), HapticContinuous(durationMillis = 500, timeMillis = 60, intensity = 0.5f, sharpness = 0.1f)),
        curves = listOf(HapticParameterCurve(HapticParameter.Intensity, listOf(HapticCurvePoint(0, 1f), HapticCurvePoint(500, 0f)), timeMillis = 60)),
        durationMillis = 800)),
    HapticSample("Keskinleşen", HapticPattern(
        listOf(HapticContinuous(durationMillis = 1000, intensity = 0.7f, sharpness = 0f)),
        curves = listOf(HapticParameterCurve(HapticParameter.Sharpness, listOf(HapticCurvePoint(0, 0f), HapticCurvePoint(1000, 1f)))))),
    HapticSample("Motor", HapticPattern(listOf(HapticContinuous(durationMillis = 1000, intensity = 0.8f, sharpness = 0.3f)))),
)

// The haptics engine: what the device can do, the ready-made effects, patterns played once or over and over, their
// intensity and sharpness moved as they play.
@Kompozable
fun HapticsSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val haptics = LocalHapticEngine.current
    val can = haptics.capabilities()
    var chosen by remember { mutableStateOf(0) }
    var looping by remember { mutableStateOf(false) }
    var intensity by remember { mutableStateOf(1f) }
    var sharpness by remember { mutableStateOf(0f) }
    val player = rememberHapticPlayer(hapticSamples[chosen].pattern, isLooping = looping)
    Section("LocalHapticEngine · titreşim desenleri") {
        Text("Core Haptics gibi: hazır etkiler ve uygulamanın kendi desenleri (vuruşlar, süren titreşimler, eğriler). " +
                 "Android'de sistemin dokunma geri bildirimi ayarına uyar.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        Text(if (can.hasVibrator) "Titreşim motoru var · güç denetimi: ${if (can.hasAmplitudeControl) "var" else "yok"} · " +
                 "keskinlik denetimi: ${if (can.hasSharpnessControl) "var" else "yok"} · hazır vuruşlar: ${can.primitives.joinToString().ifEmpty { "yok" }}"
             else if (can.hasEffects) "Yalnız hazır etkiler"
             else if (can.isPermissionMissing) "Uygulamanın titreşim izni (VIBRATE) yok" else "Bu aygıtta titreşim yok",
             color = cs.primary, style = typography.bodyMedium)
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((effect, label) in listOf(HapticEffect.ImpactLight to "Hafif", HapticEffect.ImpactMedium to "Orta", HapticEffect.ImpactHeavy to "Ağır",
                                           HapticEffect.ImpactSoft to "Yumuşak", HapticEffect.ImpactRigid to "Sert", HapticEffect.Selection to "Seçim",
                                           HapticEffect.Success to "Başarı", HapticEffect.Warning to "Uyarı", HapticEffect.Error to "Hata"))
                FilledTonalButton(onClick = { haptics.perform(effect, intensity = intensity) }) { Text(label) }
        }
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            hapticSamples.forEachIndexed { i, sample ->
                FilterChip(selected = chosen == i, onClick = { chosen = i }, label = { Text(sample.name) })
            }
        }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Button(onClick = {
                if (player.isPlaying()) {
                    player.stop()
                } else {
                    player.intensity = intensity
                    player.sharpness = sharpness
                    player.start()
                }
            }) { Text(if (player.isPlaying()) "Durdur" else "Çal") }
            Switch(checked = looping, onCheckedChange = { looping = it })
            Text("Yinele", modifier = Modifier.weight(1f))
        }
        Text("Güç", style = typography.bodyMedium)
        Slider(value = intensity, onValueChange = {
            intensity = it
            player.intensity = it
        })
        Text("Keskinlik", style = typography.bodyMedium)
        Slider(value = sharpness, valueRange = -1f..1f, onValueChange = {
            sharpness = it
            player.sharpness = it
        })
    }
}

// The system's file dialogs, with FileKit's API: a text opened and saved, images picked, a folder's
// files listed (on Android the picked files are content:// URIs, read and written all the same).
@Kompozable
fun FileDialogsSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val scope = rememberCoroutineScope()
    var text by remember { mutableStateOf("KompozR'dan merhaba!") }
    var status by remember { mutableStateOf("") }
    val images = remember { mutableStateListOf<ImageBitmap>() }
    val entries = remember { mutableStateListOf<String>() }
    val openText = rememberFilePickerLauncher(type = FileKitType.File("txt", "md", "json", "csv"),
                                              onError = { status = "Açılamadı: ${it.message}" }) { file ->
        if (file != null) scope.launch {
            text = file.readString().take(4000)
            status = "${file.name} açıldı (${file.size()} bayt)"
        }
    }
    val save = rememberFileSaverLauncher(onError = { status = "Kaydedilemedi: ${it.message}" }) { file ->
        if (file != null) scope.launch {
            file.writeString(text)
            status = "${file.name} kaydedildi"
        }
    }
    val pickImages = rememberFilePickerLauncher(type = FileKitType.Image, mode = FileKitMode.Multiple(maxItems = 6)) { files ->
        if (files != null) scope.launch {
            images.clear()
            for (file in files) images.add(file.readBytes().decodeToImageBitmap())
            status = "${files.size} resim seçildi"
        }
    }
    val pickFolder = rememberDirectoryPickerLauncher { folder ->
        if (folder != null) scope.launch {
            // (listed here, on the UI thread: Compose's would go to withContext(Dispatchers.IO), which KompozR's
            // coroutines don't have — its worker threads are withBackground's; a folder's names come quickly)
            val names = folder.list().map { if (it.isDirectory()) "${it.name}/" else it.name }.sorted()
            entries.clear()
            entries.addAll(names.take(40))
            status = "${folder.name}: ${names.size} öğe"
        }
    }
    Section("FileKit · dosya aç · kaydet · klasör seç") {
        Text("Sistemin kendi diyalogları: Linux'ta masaüstü portalı (GNOME, KDE), Windows'ta ortak dosya diyaloğu, macOS'ta " +
                 "NSOpenPanel, Android'de belge ve fotoğraf seçici, web'de tarayıcınınki. Seçilen dosya PlatformFile olarak gelir; " +
                 "readString, readBytes, writeString ile okunup yazılır.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        OutlinedTextField(value = text, onValueChange = { text = it }, modifier = Modifier.fillMaxWidth().heightIn(max = 160.dp),
                          label = { Text("Metin") })
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { openText.launch() }) { Text("Metin aç") }
            Button(onClick = { save.launch(suggestedName = "kompoz-not", defaultExtension = "txt") }) { Text("Kaydet") }
            OutlinedButton(onClick = { pickImages.launch() }) { Text("Resim seç") }
            OutlinedButton(onClick = { pickFolder.launch() }) { Text("Klasör seç") }
        }
        if (status.isNotEmpty()) Text(status, color = cs.primary, style = typography.bodyMedium)
        if (images.isNotEmpty()) {
            Row(modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (image in images) {
                    Image(bitmap = image, contentDescription = null, contentScale = ContentScale.Crop,
                          modifier = Modifier.size(88.dp).clip(RoundedCornerShape(12.dp)))
                }
            }
        }
        for (entry in entries) Text(entry, style = typography.bodySmall, maxLines = 1)
    }
}

// Windows of their own (desktops): a plain one, and a transparent, undecorated one whose content
// draws its own rounded shape (a tray panel's look).
@Kompozable
fun WindowsSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    var plain by remember { mutableStateOf(false) }
    var rounded by remember { mutableStateOf(false) }
    Section("Window · transparent · undecorated") {
        Text("Masaüstünde ayrı pencereler. Saydam pencere (transparent = true) çerçevesizdir; köşeleri içeriğin kendi " +
                 "şeklidir. Android'de ve web'de uygulamanın tek penceresi olduğundan açılmazlar.",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { plain = true }) { Text("Pencere aç") }
            Button(onClick = { rounded = true }) { Text("Saydam pencere aç") }
        }
    }
    if (plain) {
        Window(onCloseRequest = { plain = false }, title = "KompozR penceresi", state = rememberWindowState(size = DpSize(360.dp, 240.dp))) {
            Surface(modifier = Modifier.fillMaxSize()) {
                Box(modifier = Modifier.padding(24.dp)) { Text("Ayrı bir pencere, uygulamanın durumunu paylaşır.") }
            }
        }
    }
    if (rounded) {
        Window(onCloseRequest = { rounded = false }, title = "Saydam", transparent = true,
               state = rememberWindowState(size = DpSize(340.dp, 220.dp))) {
            Surface(shape = RoundedCornerShape(24.dp), color = cs.surfaceContainer, border = BorderStroke(1.dp, cs.outlineVariant),
                    modifier = Modifier.fillMaxSize()) {
                Column(modifier = Modifier.padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("Yuvarlak köşeli panel", style = typography.titleLarge)
                    Text("Köşelerin dışı saydam: masaüstü görünür.", color = cs.onSurfaceVariant)
                    Button(onClick = { rounded = false }) { Text("Kapat") }
                }
            }
        }
    }
}

// The windows' section on its own (KOMPOZ_PREVIEW=WindowsPreview).
@Preview(widthDp = 420, heightDp = 260)
@Kompozable
fun WindowsPreview() {
    MaterialTheme(colorScheme = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme()) {
        Surface(modifier = Modifier.fillMaxSize()) { Column(modifier = Modifier.padding(16.dp)) { WindowsSection() } }
    }
}

// The clipboard's texts and the app's launches (its first one's files and links, then its later ones), followed for as
// long as the app runs (ShowcaseApp's ClipboardHistoryEffects, provided as LocalClipboardHistory): not only while the
// section is on the screen.
class ClipboardHistory {
    val texts = mutableStateListOf<String>()
    var launched by mutableStateOf(launchArguments().let { if (it.isEmpty()) "" else "Açıldı: " + it.joinToString(" ") })
}

val LocalClipboardHistory = staticCompositionLocalOf { ClipboardHistory() }

// The clipboard followed (ClipboardChangedEffect: KompozR's, Android's OnPrimaryClipChangedListener as a composable):
// each text copied while the showcase runs, in this app or another, newest first; and the app's later launches (on
// the desktop the showcase runs as a single instance: started again, it comes to the front, its address opened).
@Kompozable
fun ClipboardHistoryEffects(history: ClipboardHistory) {
    val board = LocalClipboard.current
    ClipboardChangedEffect {
        val text = board.getClipEntryNow()?.readPlainText()
        if (text != null && text.isNotBlank()) {
            history.texts.remove(text)
            history.texts.add(0, text)
            while (history.texts.size > 6) history.texts.removeAt(history.texts.size - 1)
        }
    }
    SecondInstanceHandler { launch ->
        val args = launch.args.drop(1).joinToString(" ")
        history.launched = "Yeniden açıldı: ${if (args.isEmpty()) "argümansız" else args}" + (if (launch.cwd.isEmpty()) "" else " · ${launch.cwd}")
    }
}

// What ClipboardHistoryEffects followed: the texts copied, the latest later launch.
@Kompozable
fun ClipboardHistorySection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val board = LocalClipboard.current
    val clips = LocalClipboardHistory.current
    val history = clips.texts
    val launched = clips.launched
    Section("Pano geçmişi · ClipboardChangedEffect · tek örnek") {
        Text("ClipboardChangedEffect panonun her değişikliğinde çağrılır: bu uygulama ya da bir başkası bir şey kopyalayınca " +
                 "metni aşağıya eklenir (en yenisi üstte).",
             color = cs.onSurfaceVariant, style = typography.bodyMedium)
        Text(when (board.watchSupport()) {
                 ClipboardWatchSupport.InBackground -> "Bu platform her değişikliği bildirir, uygulama arka plandayken de."
                 ClipboardWatchSupport.WhileFocused -> "Bu platform değişiklikleri yalnız uygulama öndeyken bildirir."
                 else -> "Bu platform pano değişikliklerini bildirmez (web): geçmiş boş kalır."
             },
             color = cs.primary, style = typography.bodyMedium)
        if (history.isEmpty()) {
            Text("Henüz bir şey kopyalanmadı.", color = cs.onSurfaceVariant, style = typography.bodySmall)
        } else {
            for (text in history) {
                Text(text.lines().first(), modifier = Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
                     style = typography.bodyMedium)
            }
            TextButton(onClick = { history.clear() }) { Text("Geçmişi temizle") }
        }
        Text("Tek örnek: masaüstünde vitrin ikinci kez başlatılınca yeni süreç argümanlarını çalışana verip kapanır; " +
                 "pencere öne gelir, kompoz:// adresi açılır, SecondInstanceHandler burada gösterir. Kurulu vitrin " +
                 "resim ve videoları \"Birlikte aç\" menüsünde açar; ilk açılışta verilen dosyalar da burada görünür.",
             color = cs.onSurfaceVariant, style = typography.bodySmall)
        if (launched.isNotEmpty()) Text(launched, color = cs.primary, style = typography.bodySmall)
    }
}
