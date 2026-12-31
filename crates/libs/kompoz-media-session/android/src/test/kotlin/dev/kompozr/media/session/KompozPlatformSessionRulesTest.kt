package dev.kompozr.media.session

import android.media.session.PlaybackState
import org.junit.Assert.assertEquals
import org.junit.Test

/** What the framework session (stage 21, without AndroidX) shows the system's controls, as its rules decide it. */
class KompozPlatformSessionRulesTest {
    private fun shown(
        playing: Boolean = true,
        durationMs: Long = 180_000,
        hasNext: Boolean = true,
    ) = KompozPlatformSessionRules.Shown("Song", "Artist", null, playing, 1_000, durationMs, hasNext, false)

    @Test
    fun theActionsFollowWhatThePlaybackCanDo() {
        val always =
            PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
                PlaybackState.ACTION_STOP or PlaybackState.ACTION_REWIND or PlaybackState.ACTION_FAST_FORWARD or
                PlaybackState.ACTION_SKIP_TO_PREVIOUS
        assertEquals(
            always or PlaybackState.ACTION_SEEK_TO or PlaybackState.ACTION_SKIP_TO_NEXT,
            KompozPlatformSessionRules.actions(shown()),
        )
        // (a live stream's no length: no seeking; the last item: no next)
        assertEquals(always, KompozPlatformSessionRules.actions(shown(durationMs = 0, hasNext = false)))
    }

    @Test
    fun theNotificationsButtonsArePreviousPlayOrPauseAndNext() {
        assertEquals(
            listOf(KompozPlatformMediaSession.PREVIOUS, KompozPlatformMediaSession.PAUSE, KompozPlatformMediaSession.NEXT),
            KompozPlatformSessionRules.buttons(shown()),
        )
        assertEquals(
            listOf(KompozPlatformMediaSession.PREVIOUS, KompozPlatformMediaSession.PLAY),
            KompozPlatformSessionRules.buttons(shown(playing = false, hasNext = false)),
        )
    }

    @Test
    fun theArtworkIsReadAtMostTwiceAsLargeAsKept() {
        assertEquals(1, KompozPlatformSessionRules.sampleSize(800, 600, 1024))
        assertEquals(1, KompozPlatformSessionRules.sampleSize(2000, 2000, 1024))
        assertEquals(2, KompozPlatformSessionRules.sampleSize(3000, 1000, 1024))
        assertEquals(4, KompozPlatformSessionRules.sampleSize(4096, 4096, 1024))
    }
}
