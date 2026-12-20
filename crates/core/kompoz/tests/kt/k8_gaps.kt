// (stage 17 K8) Kotlin K7 left as KompozR's errors or written another way, written as Kotlin writes it.

// ---- a data class of an open class, its properties given their values by its initializers --------------------

open class Base(val sides: Int) {
    open fun describe() = "base of $sides"
}

data class Tile(val w: Int, val h: Int) : Base(4) {
    val area: Int
    var note: String

    init {
        area = w * h
        note = if (area > 10) "big $sides" else "small $sides"
    }

    override fun describe() = "${super.describe()}, $note"
}

fun tiles(): String {
    val t = Tile(3, 4)
    t.note += "!"
    val copied = t.copy(w = 1)
    return "${t.area} ${t.note} ${t.describe()} ${t == Tile(3, 4)} ${copied.area} ${copied.note} $t"
}

// ---- a nullable compared with a value: the value lent ---------------------------------------------------------

data class Label(val text: String)

fun compared(opt: String?, x: String, labelText: String?): String {
    val label: Label? = labelText?.let { Label(it) }
    val same = opt == x
    val other = x != opt
    val mine = Label(x)
    val sameLabel = label == mine
    return "$same $other $x $sameLabel ${mine.text}"
}

// ---- the player's RepeatMode beside the animations' -------------------------------------------------------------

fun repeatModes(playerState: VideoPlayerState): String {
    playerState.repeatMode = RepeatMode.ALL
    val all = playerState.repeatMode == RepeatMode.ALL
    playerState.repeatMode = when (playerState.repeatMode) {
        RepeatMode.OFF -> RepeatMode.ALL
        RepeatMode.ALL -> RepeatMode.ONE
        RepeatMode.ONE -> RepeatMode.OFF
    }
    playerState.playbackSpeed = VideoPlayerState.MAX_PLAYBACK_SPEED + 1f
    val back: RepeatMode = RepeatMode.Reverse
    return "$all ${playerState.repeatMode} ${playerState.playbackSpeed} ${VideoPlayerState.MIN_PLAYBACK_SPEED} " +
        "${back == RepeatMode.Reverse}"
}

// (the animations' RepeatMode, the prelude's, in the same file)
fun reversing(): InfiniteRepeatableSpec<Float> = infiniteRepeatable(tween(300), RepeatMode.Reverse)

// ---- a String given to the file's own Rust function taking `&str` ----------------------------------------------

fun lent(n: Int, s: String): String {
    val a = shout("hi $n")
    val b = shout("a" + s)
    val c = shout(s)
    val d = shout(s.uppercase())
    return "$a $b $c $d $s"
}

// ---- classes' Kotlin names ----------------------------------------------------------------------------------------

class Plain(val n: Int)

object Single

fun simpleNames(): String {
    val p: Any = Plain(1)
    return "${Plain(1)::class.simpleName} ${Single::class.simpleName} ${Tile(1, 1)::class.simpleName} " +
        "${p::class.simpleName} ${Single::class.qualifiedName}"
}
