// A Rust program with Kotlin inside it: kompoz! { } translates its Kotlin where it stands, and each side calls the
// other (the Kotlin sees the crate's `pub` Rust items; the Rust sees what the Kotlin declares).

use kompoz::prelude::*;
use std::process::ExitCode;

kompoz! {
    @Kompozable
    fun Greeting(name: String) {
        Text("Hello, ${shout(name)}!")
    }
}

/// A Rust function the Kotlin calls.
pub fn shout(name: String) -> String {
    name.to_uppercase()
}

fn main() -> ExitCode {
    App::new("Greeting").run(kompozable_lambda!(|| Greeting("KompozR".to_string())))
}
