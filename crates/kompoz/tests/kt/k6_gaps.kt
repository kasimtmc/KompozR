// (stage 16 K6) Kotlin the guide and the macro packages found the generator refusing, written as Kotlin writes it.

// A lambda given to an API function that may call it again, using a parameter of the method around it.
class Cart : ViewModel() {
    private val _items = MutableStateFlow(listOf<String>())
    val items: StateFlow<List<String>> = _items.asStateFlow()

    fun add(item: String) {
        _items.update { it + item }
    }
}

fun cartItems(): List<String> {
    val cart = Cart()
    cart.add("apple")
    cart.add("pear")
    return cart.items.value
}

// A sealed interface's nested objects (`Filter.Open` beside the interface's own members), an extension whose
// parameter is named as the receiver's member it calls, `when`s whose branches are different cases.
data class Task(val title: String, val done: Boolean = false)

sealed interface Filter {
    val label: String

    object All : Filter {
        override val label = "all"
    }

    object Open : Filter {
        override val label = "open"
    }

    data class Search(val text: String) : Filter {
        override val label = "search $text"
    }
}

fun List<Task>.visible(filter: Filter): List<Task> = when (filter) {
    Filter.All -> this
    Filter.Open -> filter { !it.done }
    is Filter.Search -> filter { it.title.contains(filter.text, ignoreCase = true) }
}

fun filterOf(which: Int): Filter = when (which) {
    0 -> Filter.All
    1 -> Filter.Open
    else -> Filter.Search("guide")
}

fun visibleTitles(which: Int): List<String> {
    val tasks = listOf(Task("Write the guide", done = true), Task("Translate it"), Task("Check the guide"))
    return tasks.visible(filterOf(which)).map { it.title }
}

fun describe(f: Filter): String = f.label

fun whenTyped(which: Int): String {
    val declared: Filter = when (which) {
        0 -> Filter.All
        1 -> Filter.Open
        else -> Filter.Search("a")
    }
    val inferred = when (which) {
        0 -> Filter.All
        else -> Filter.Search("b")
    }
    val ifed = if (which == 0) Filter.Open else Filter.All
    var assigned: Filter = Filter.All
    val before = describe(assigned)
    assigned = when (which) {
        0 -> Filter.Open
        else -> Filter.Search("c")
    }
    val given = describe(when (which) { 0 -> Filter.All else -> Filter.Open })
    return listOf(describe(declared), describe(inferred), describe(ifed), before, describe(assigned), given)
        .joinToString(", ")
}

// A composable given where the API takes what a composition composes: a test of it, written in Kotlin.
@Composable
fun Likes() {
    var likes by remember { mutableStateOf(0) }
    Button(onClick = { likes++ }) { Text("Likes: $likes") }
}

fun likesAreCounted() {
    val rule = createComposeRule()
    rule.setContent { Likes() }
    rule.onNodeWithText("Likes: 0").assertExists()
    rule.onNodeWithText("Likes: 0").performClick()
    rule.onNodeWithText("Likes: 1").assertExists()
}

fun likesByReference(): Boolean {
    val rule = createComposeRule()
    rule.setContent(::Likes)
    rule.onNodeWithText("Likes: 0").performClick()
    rule.onNodeWithText("Likes: 1").performClick()
    return rule.onAllNodesWithText("Likes: 2").fetchSemanticsNodes().size == 1
}

// Objects and local classes of the type parameters of the function or class around them.
interface Source<T> {
    fun get(): T
}

fun <T> sourceOf(value: T): Source<T> = object : Source<T> {
    override fun get(): T = value
}

fun <T> counting(value: T): Source<T> = object : Source<T> {
    var reads = 0
    override fun get(): T {
        reads++
        return value
    }
}

fun <T> helped(value: T): Source<T> = object : Source<T> {
    fun twice(): List<T> = listOf(value, value)
    override fun get(): T = twice().first()
}

fun <T> unrelated(value: T): Source<String> {
    println(value)
    return object : Source<String> {
        override fun get(): String = "unrelated"
    }
}

fun <T> localHolder(value: T): Source<T> {
    class Holder : Source<T> {
        override fun get(): T = value
    }
    return Holder()
}

fun <T : Comparable<T>> larger(a: T, b: T): Source<T> {
    class Pick(val x: T, val y: T) : Source<T> {
        override fun get(): T = if (x > y) x else y
    }
    val pick: Pick = Pick(a, b)
    return pick
}

class Shelf<T>(val item: T) {
    fun boxed(): Source<T> = object : Source<T> {
        override fun get(): T = item
    }
}

class Labelled(val label: String) {
    fun source(): Source<String> = object : Source<String> {
        override fun get(): String = label
    }
}

fun generics(): String {
    val c = counting(3)
    c.get()
    return listOf(
        sourceOf("a").get(),
        c.get().toString(),
        helped('h').get().toString(),
        localHolder(4.5).get().toString(),
        larger(2, 7).get().toString(),
        larger("pear", "apple").get(),
        Shelf(listOf(1, 2)).boxed().get().toString(),
        Labelled("own").source().get(),
        unrelated(1).get(),
    ).joinToString(" ")
}

// Lifecycle's own store, made as Kotlin makes one.
fun storeKeys(): Int {
    val store = ViewModelStore()
    store.put("cart", Cart())
    val n = store.keys().size
    store.clear()
    return n + store.keys().size
}

// A case of a sealed type the API has as an enum's variant (`DragData.Text`): `is`, `as?`, `when` and smart casts.
fun dragKinds(): String {
    val data: DragData = DragData.of(ClipEntry.withPlainText("plum"))
    val kind = when (data) {
        is DragData.Text -> "text " + data.readText()
        is DragData.FilesList -> "files"
        else -> "other"
    }
    val image = (data as? DragData.Image)?.readImage()
    val isText = data is DragData.Text
    if (data !is DragData.Text) return "not text"
    return kind + " " + (image == null) + " " + isText + " " + data.bestMimeType()
}
