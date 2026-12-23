// (stage 16 K5) The API's interfaces with the user's classes: `is`/`as`/`as?`/`when` of a user's class on an API
// interface's object; a plain class implementing a thread-safe API interface (`Shape`); an object's Kotlin names
// from its first reference; `x::class.simpleName` as Kotlin's `String?`; `ApiType::class`; a WithState mode's
// `is FileKitPickerState.Completed` of a list; `withContext(Dispatchers.IO)`.

data class Tri(val inset: Float = 0f) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline =
        Outline.Rectangle(size.toRect())
}

class Blob(var grown: Int) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        grown += 1
        return Outline.Rectangle(size.toRect())
    }
}

object NoIndication : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = object : Modifier.Node() {}
    override fun hashCode(): Int = -1
    override fun equals(other: Any?) = other === this
}

fun kind(s: Shape): String = when (s) {
    is Tri -> "tri ${s.inset}"
    is Blob -> "blob ${s.grown}"
    else -> "other"
}

fun asTri(s: Shape): Tri? = s as? Tri

fun blobOf(s: Shape): Blob = s as Blob

fun isBlob(s: Shape?): Boolean = s is Blob

fun nameOf(s: Shape): String? = s::class.simpleName

fun orDash(n: String?): String = n ?: "-"

fun names(s: Shape): String {
    val n: String? = s::class.simpleName
    return "${orDash(n)} ${orDash(s::class.qualifiedName)} ${s::class.simpleName ?: "?"}"
}

fun indication(): String {
    val i: Indication = NoIndication
    return "${i::class.simpleName} ${NoIndication::class.qualifiedName}"
}

fun apiClasses(): String =
    "${Shape::class.simpleName} ${RoundedCornerShape::class.simpleName} ${LayoutDirection::class.simpleName} " +
        "${Modifier.Node::class.simpleName} ${Shape::class == RoundedCornerShape::class}"

@Kompozable
fun Picks(log: (String) -> Unit) {
    val many = rememberFilePickerLauncher(mode = FileKitMode.MultipleWithState(maxItems = 3)) { state ->
        when (state) {
            is FileKitPickerState.Completed -> log("${state.result.size}")
            else -> {}
        }
        if (state is FileKitPickerState.Completed) log(state.result.joinToString { it.name })
        val done = state as? FileKitPickerState.Completed
        log("${done?.result?.size}")
    }
    Button(onClick = { many.launch() }) { Text("Çok") }
}

suspend fun load(path: String): Int = withContext(Dispatchers.IO) {
    delay(5)
    path.length * 2
}

suspend fun here(n: Int): Int = withContext(Dispatchers.Main) { n + 1 }

suspend fun offUi(): Boolean = withContext(Dispatchers.Default) { onWorkerThread() }
