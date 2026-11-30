// What the Kotlin syntax doesn't translate yet: each an error at its Kotlin position saying it comes with stage 16; the
// declarations without one are translated.

fun stillTranslated(x: Int) = x + 1

fun inferred(x: Int) = unknownFunction(x)

fun reset(count: MutableState<Int>?) {
    count?.value = 0
}
