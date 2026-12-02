// A String where an Int goes, in a .kt file (tests/compile-fail/file_errors.rs).

package com.example.errors

@Kompozable
fun Count(n: Int) {
    BasicText("sayı: $n")
}

@Kompozable
fun Screen() {
    Count("üç")
}
