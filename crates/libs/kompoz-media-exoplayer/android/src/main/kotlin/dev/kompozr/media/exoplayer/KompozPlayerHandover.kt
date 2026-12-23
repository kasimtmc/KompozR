package dev.kompozr.media.exoplayer

/**
 * (stage 18) A session's player as it is made off the main thread and handed over to it ([KompozMediaPlayer]'s
 * lifecycle; plain Kotlin, tested on the host). Until it [arrived], what the native session asks is kept and done to
 * it then, in order, once it is set up — as ExoPlayer keeps what it is asked before it is prepared —, and what the
 * session asks to know is answered by [ask]'s default; once [released], nothing is done, and a player arriving after
 * that is given to [dispose]. Every call on the main thread.
 */
internal class KompozPlayerHandover<P : Any>(private val dispose: (P) -> Unit) {
    private var player: P? = null
    private val pending = ArrayList<(P) -> Unit>()

    /** Whether the session was released (whatever became of its player). */
    var released = false
        private set

    /** Whether the player has arrived (and the session isn't released). */
    val arrived: Boolean get() = player != null && !released

    /** [action] done to the player: now if it has arrived, else as it arrives; never once released. */
    fun run(action: (P) -> Unit) {
        if (released) return
        val p = player
        if (p != null) action(p) else pending += action
    }

    /** [question] asked of the player if it has arrived (and the session isn't released), else [otherwise]. */
    fun <R> ask(otherwise: R, question: (P) -> R): R {
        val p = player
        return if (p == null || released) otherwise else question(p)
    }

    /**
     * The player made: [setUp], then what was asked meanwhile done to it in order (what one of them releases stops
     * the rest). Released before, it goes to [dispose] instead (false).
     */
    fun arrived(made: P, setUp: (P) -> Unit): Boolean {
        check(player == null) { "a session's player arrives once" }
        if (released) {
            dispose(made)
            return false
        }
        player = made
        setUp(made)
        while (pending.isNotEmpty() && !released) pending.removeAt(0)(made)
        pending.clear()
        return true
    }

    /** Released: the player if it has arrived, for the caller to let go; none if it hasn't (disposed as it does). */
    fun release(): P? {
        if (released) return null
        released = true
        pending.clear()
        return player
    }
}

/** [action] done once, however many times it is run (a released player's last step: whichever comes first). */
internal class KompozOnce(private val action: () -> Unit) {
    private var done = false

    fun run() {
        if (done) return
        done = true
        action()
    }
}
