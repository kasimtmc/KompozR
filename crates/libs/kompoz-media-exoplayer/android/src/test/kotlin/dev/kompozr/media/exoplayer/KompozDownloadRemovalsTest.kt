package dev.kompozr.media.exoplayer

import androidx.media3.exoplayer.offline.Download
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A removed download is never read from the cache again, whatever Media3's index still says while it removes it. */
class KompozDownloadRemovalsTest {
    private val uri = "http://127.0.0.1:8080/~smooth/smooth.ism/Manifest"

    @Test
    fun aStoredDownloadIsRead() {
        val removals = KompozDownloadRemovals()
        assertTrue(removals.readsStored(uri, Download.STATE_COMPLETED))
        assertFalse(removals.readsStored(uri, Download.STATE_DOWNLOADING))
        assertFalse(removals.readsStored(uri, Download.STATE_STOPPED))
        assertFalse(removals.readsStored(uri, null))
    }

    @Test
    fun removedItIsNotReadWhileMedia3sIndexStillSaysCompleted() {
        val removals = KompozDownloadRemovals()
        removals.started(uri)
        assertTrue(uri in removals)
        // (Media3's thread hasn't marked it removing yet; its cache still has every file)
        assertFalse(removals.readsStored(uri, Download.STATE_COMPLETED))
        assertFalse(removals.readsStored(uri, Download.STATE_REMOVING))
        // Removed: Media3's index forgot it.
        removals.ended(uri)
        assertFalse(uri in removals)
        assertFalse(removals.readsStored(uri, null))
    }

    @Test
    fun downloadedAgainItIsReadOnceStoredAgain() {
        val removals = KompozDownloadRemovals()
        removals.started(uri)
        removals.ended(uri)
        assertTrue(removals.readsStored(uri, Download.STATE_COMPLETED))
    }

    @Test
    fun anotherDownloadIsntTouched() {
        val removals = KompozDownloadRemovals()
        removals.started("$uri?other")
        assertTrue(removals.readsStored(uri, Download.STATE_COMPLETED))
    }
}
