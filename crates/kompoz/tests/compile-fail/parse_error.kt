// A parse error and a construct Kotlin refuses (a local type alias) in a .kt file (tests/compile-fail/file_errors.rs).

package com.example.errors

@Kompozable
fun Greeting(name: ) {
    BasicText("Merhaba, $name")
}

fun outer() {
    fun inner() {
        typealias Name = String
    }
}
