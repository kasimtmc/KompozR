// (stage 20) A statement that does nothing, as Kotlin says it: a function's bare name is an error (its call
// expected), a class's without a companion object too; a value's, a lambda's left unused are warnings.

use kompoz::prelude::*;

kompoz! {
    class Plain

    @Kompozable
    fun Screen(count: Int) {
        { Text("never shown") }
        LazyColumn
        Text
        Plain
        count
        Column {
            Text("$count")
        }
    }
}

fn main() {}
