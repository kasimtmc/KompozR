package tests

import plyg.kompozr.media.engine.*

sealed interface Shape2
data class Round(val radius: Int) : Shape2
data class Box4(val side: Int, val name: String?) : Shape2
object Dot : Shape2

fun area(s: Shape2): Int = when {
    s is Round -> s.radius * 3
    s is Box4 && s.side > 10 -> 100
    s is Box4 -> s.side * s.side
    else -> 0
}

// After `x == null ->` the branches below have it non-null, as Kotlin does.
fun size(text: String?): String = when {
    text == null -> "none"
    text.isEmpty() -> "empty"
    text.length > 3, text == "abc" -> "long ${text.length}"
    else -> text.uppercase()
}

fun firstKnown(a: String?, b: Int?): Int {
    when {
        a != null -> return a.length
        b != null -> return b + 1
    }
    return -1
}

fun notRound(s: Shape2): String = when {
    s !is Round -> "other"
    s.radius > 5 -> "big"
    else -> "small ${s.radius}"
}

fun name(s: Shape2): String? = when {
    s is Box4 -> s.name
    s is Round -> "round"
    else -> null
}

fun light(range: DynamicRange): String = when {
    range is DynamicRange.DolbyVision -> "Dolby Vision ${range.profile}"
    range == DynamicRange.Hlg -> "HLG"
    else -> "other"
}

// A condition that reads what it casts, its branch not.
fun longer(text: String?, than: Int): Boolean {
    if (text != null && text.length > than) return true
    return false
}

fun numbers(): List<Int> = listOf(
    area(Round(2)), area(Box4(20, null)), area(Box4(3, null)), area(Dot),
    firstKnown("xy", 1), firstKnown(null, 4), firstKnown(null, null),
)

fun texts(): String = listOf(
    size(null), size(""), size("abc"), size("abcd"), size("ab"),
    notRound(Dot), notRound(Round(6)), notRound(Round(1)),
    name(Box4(1, "b")) ?: "-", name(Box4(1, null)) ?: "-", name(Round(1)) ?: "-", name(Dot) ?: "-",
).joinToString(" ")
