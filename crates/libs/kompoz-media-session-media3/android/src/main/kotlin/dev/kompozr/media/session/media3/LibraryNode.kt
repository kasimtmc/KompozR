package dev.kompozr.media.session.media3

import android.content.Context
import android.net.Uri
import android.os.Bundle
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.session.MediaConstants
import org.json.JSONObject
import java.util.Locale

/**
 * One entry of the app's media library (kompoz-media-session's `LibraryItem`), read from the JSON
 * kompoz-media-session's android/library.rs writes; [number] its place in the tree depth first, each before its
 * children, as the native side numbers them.
 */
internal class LibraryNode(
    val id: String,
    val title: String,
    val artist: String?,
    val album: String?,
    val artwork: String?,
    val uri: String?,
    val durationMs: Long,
    val groupTitle: String?,
    val browsableStyle: Int?,
    val playableStyle: Int?,
    val children: List<LibraryNode>,
) {
    var number = 0
        private set
    var parent: LibraryNode? = null
        private set

    val playable get() = uri != null
    val browsable get() = uri == null || children.isNotEmpty()

    /** Every entry depth first, itself before its children. */
    fun all(): List<LibraryNode> {
        val out = mutableListOf<LibraryNode>()

        fun walk(node: LibraryNode) {
            out += node
            node.children.forEach(::walk)
        }
        walk(this)
        return out
    }

    private val byId: Map<String, LibraryNode> by lazy { all().associateBy { it.id } }

    fun find(id: String): LibraryNode? = byId[id]

    fun numberOf(id: String): Int? = byId[id]?.number

    /** The playable entries with every word of `query` in their title, artist or album (any case). */
    fun search(query: String): List<LibraryNode> {
        val words = query.lowercase(Locale.ROOT).split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (words.isEmpty()) return emptyList()
        return all().filter { node ->
            node.playable &&
                listOfNotNull(node.title, node.artist, node.album).joinToString(" ").lowercase(Locale.ROOT).let { text ->
                    words.all { it in text }
                }
        }
    }

    /** What playing `node` plays: its folder's playable entries, from it (kompoz-media-session's play_request). */
    fun queueOf(node: LibraryNode): Pair<List<LibraryNode>, Int> {
        val siblings = node.parent?.children?.filter { it.playable } ?: return listOf(node) to 0
        return siblings to siblings.indexOf(node).coerceAtLeast(0)
    }

    /**
     * As Media3 shows it to browsers: browsable and playable said (a library's items must), the content style
     * hints and the group title in its extras (Android Auto reads them there), its artwork as a `content:` URI any
     * app can read ([KompozArtworkProvider]); with what plays it when `withUri` (a player's, not a browser's).
     */
    fun toMediaItem(
        context: Context,
        withUri: Boolean,
    ): MediaItem {
        val extras = Bundle()
        browsableStyle?.let { extras.putInt(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_BROWSABLE, it) }
        playableStyle?.let { extras.putInt(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_PLAYABLE, it) }
        groupTitle?.let { extras.putString(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_GROUP_TITLE, it) }
        val metadata =
            MediaMetadata
                .Builder()
                .setTitle(title)
                .setDisplayTitle(title)
                .setArtist(artist)
                .setSubtitle(artist)
                .setAlbumTitle(album)
                .setIsBrowsable(browsable)
                .setIsPlayable(playable)
                .apply {
                    artwork?.let { setArtworkUri(KompozArtworkProvider.uriOf(context, it)) }
                    if (durationMs > 0) setDurationMs(durationMs)
                    if (uri == null) setMediaType(MediaMetadata.MEDIA_TYPE_FOLDER_MIXED)
                    if (!extras.isEmpty) setExtras(extras)
                }.build()
        val builder = MediaItem.Builder().setMediaId(id).setMediaMetadata(metadata)
        if (withUri && uri != null) builder.setUri(playableUri(uri))
        return builder.build()
    }

    companion object {
        fun parse(json: JSONObject): LibraryNode {
            val root = read(json)
            root.all().forEachIndexed { n, node -> node.number = n }
            return root
        }

        private fun read(json: JSONObject): LibraryNode {
            val children = json.optJSONArray("c")
            val node =
                LibraryNode(
                    id = json.getString("i"),
                    title = json.getString("t"),
                    artist = json.text("a"),
                    album = json.text("l"),
                    artwork = json.text("w"),
                    uri = json.text("u"),
                    durationMs = json.optLong("d", 0),
                    groupTitle = json.text("g"),
                    browsableStyle = if (json.has("bs")) json.getInt("bs") else null,
                    playableStyle = if (json.has("ps")) json.getInt("ps") else null,
                    children = (0 until (children?.length() ?: 0)).map { read(children!!.getJSONObject(it)) },
                )
            node.children.forEach { it.parent = node }
            return node
        }

        private fun JSONObject.text(key: String): String? = if (has(key)) getString(key) else null

        fun empty(
            id: String,
            title: String,
        ) = LibraryNode(id, title, null, null, null, null, 0, null, null, null, emptyList())

        /** A file path as a `file:` URI (Media3's players take URIs). */
        fun playableUri(uri: String): Uri = if (uri.startsWith("/")) Uri.fromFile(java.io.File(uri)) else Uri.parse(uri)
    }
}
