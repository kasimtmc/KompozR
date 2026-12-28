// (stage 20) Kotlin's `@Deprecated`: Rust's `#[deprecated(note = …)]` on the function (its replacement in the note),
// so rustc warns at each use; `@Suppress("DEPRECATION")` keeps a caller quiet.
@Deprecated("Use Greeting", ReplaceWith("Greeting(name)"))
@Kompozable
fun Hello(name: String = "you") {
    Text("Hello $name")
}

@Deprecated(message = "Too loud")
fun shout(text: String): String = text.uppercase()

@Kompozable
fun Greeting(name: String) {
    Text("Hi $name")
}

@Suppress("DEPRECATION")
@Kompozable
fun Caller() {
    Hello()
    Text(shout("hey"))
}
