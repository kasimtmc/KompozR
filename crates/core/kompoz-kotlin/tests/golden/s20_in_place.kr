// (stage 20) An object changed in place by its type's method from a kept lambda (the `val` shared, changed through
// its cell), a method named as a scope function (EditProcessor's `apply`: the member, through its type), an API's
// text given to a `String` place, and an `Int`'s `toChar()`.
@Kompozable
fun Console() {
    var line by remember { mutableStateOf("") }
    val input = LocalTextInputService.current
    DisposableEffect(Unit) {
        val processor = EditProcessor()
        val session = input.startInput(TextEditState(), ImeOptions(), { commands -> line = processor.apply(commands).text }, { action -> })
        onDispose { session.dispose() }
    }
    Text("> $line")
}

fun typed(code: Int): String {
    var s = ""
    s += code.toChar()
    return s
}
