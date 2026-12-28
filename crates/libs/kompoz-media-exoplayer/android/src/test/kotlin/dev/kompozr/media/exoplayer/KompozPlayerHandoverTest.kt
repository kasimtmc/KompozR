package dev.kompozr.media.exoplayer

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** A player made off the main thread, handed over to it: what was asked before and after, release on either side. */
class KompozPlayerHandoverTest {
    private class Player(val log: MutableList<String>)

    @Test
    fun whatWasAskedBeforeItArrivedIsDoneAfterItsSetUpInOrder() {
        val log = ArrayList<String>()
        val handover = KompozPlayerHandover<Player> { log += "disposed" }
        handover.run { it.log += "play" }
        handover.run { it.log += "seek 5000" }
        assertFalse(handover.arrived)
        assertTrue(log.isEmpty())
        assertTrue(handover.arrived(Player(log)) { it.log += "prepared" })
        assertEquals(listOf("prepared", "play", "seek 5000"), log)
        // From then on, at once.
        handover.run { it.log += "pause" }
        assertEquals("pause", log.last())
        assertTrue(handover.arrived)
    }

    @Test
    fun questionsBeforeItArrivesGetTheDefault() {
        val log = ArrayList<String>()
        val handover = KompozPlayerHandover<Player> { }
        assertEquals(7L, handover.ask(7L) { 42L })
        handover.arrived(Player(log)) { }
        assertEquals(42L, handover.ask(7L) { 42L })
        handover.release()
        assertEquals(7L, handover.ask(7L) { 42L })
    }

    @Test
    fun releasedBeforeItArrivesItIsDisposedAndNothingAskedIsDone() {
        val log = ArrayList<String>()
        val handover = KompozPlayerHandover<Player> { it.log += "disposed" }
        handover.run { it.log += "play" }
        assertNull(handover.release())
        assertTrue(handover.released)
        handover.run { it.log += "volume" }
        assertFalse(handover.arrived(Player(log)) { it.log += "prepared" })
        assertEquals(listOf("disposed"), log)
        assertFalse(handover.arrived)
    }

    @Test
    fun releasedAfterItArrivedTheCallerLetsItGoOnce() {
        val log = ArrayList<String>()
        val player = Player(log)
        val handover = KompozPlayerHandover<Player> { it.log += "disposed" }
        handover.arrived(player) { }
        assertSame(player, handover.release())
        // (a second release has nothing to let go)
        assertNull(handover.release())
        handover.run { it.log += "play" }
        assertTrue(log.isEmpty())
    }

    @Test
    fun aReleaseByWhatWasAskedStopsTheRest() {
        val log = ArrayList<String>()
        val handover = KompozPlayerHandover<Player> { }
        handover.run { it.log += "play" }
        handover.run { handover.release() }
        handover.run { it.log += "seek" }
        handover.arrived(Player(log)) { }
        assertEquals(listOf("play"), log)
        assertTrue(handover.released)
    }

    @Test
    fun aReleasedPlayersLastStepRunsOnceWhicheverComesFirst() {
        var runs = 0
        val once = KompozOnce { runs++ }
        // The playback thread's signal, then the time-out's (or the other way round).
        once.run()
        once.run()
        assertEquals(1, runs)
    }
}
