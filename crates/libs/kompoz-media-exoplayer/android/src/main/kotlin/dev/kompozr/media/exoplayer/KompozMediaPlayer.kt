package dev.kompozr.media.exoplayer

import android.content.Context
import android.graphics.Bitmap
import android.media.AudioAttributes as SystemAudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Xml
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MediaItem
import androidx.media3.common.Metadata
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.text.CueGroup
import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSourceInputStream
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.SeekParameters
import androidx.media3.exoplayer.analytics.AnalyticsListener
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.source.MediaLoadData
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import androidx.media3.extractor.DefaultExtractorsFactory
import androidx.media3.extractor.metadata.emsg.EventMessage
import androidx.media3.extractor.metadata.id3.TextInformationFrame
import androidx.media3.extractor.metadata.id3.UrlLinkFrame
import androidx.media3.extractor.ts.DefaultTsPayloadReaderFactory
import java.io.File
import java.nio.ByteBuffer
import kotlin.math.floor
import org.xmlpull.v1.XmlPullParser
/**
 * One opened source of KompozR's media player on Android (kompoz-media-exoplayer's android/player.rs, the engine
 * contract's session; Nucleus's AndroidPlaybackSession): a Media3 ExoPlayer of its own, on the main looper — KompozR's
 * UI thread, where the native session calls it. What the player does comes back as this class's natives, with the
 * session's id: the main thread's events, the GL thread's frames ([KompozVideoFrames]). The common code (Rust's
 * MediaPlaybackState) holds every policy: this only plays, and reports.
 *
 * (stage 18) Neither the player's making nor its release holds the UI thread (each took 20-60 ms of a phone's, a
 * frame or more, as a video scrolled into view and out of it): the player is built on a worker of its own ([MAKER]:
 * ExoPlayer may be built on any thread, its application looper given) with what it decodes into and its media's
 * source, and handed over on the main thread ([KompozPlayerHandover]: what the native session asked before then done
 * to it in order, as it arrives); a player released is stopped — its decoders, its sound and its loads let go on its
 * own playback thread — and released only once that thread is done with it ([letGo]).
 *
 * Text crosses as UTF-8 `byte[]`; a list of texts as one, each ended by a NUL (the tracks: nine fields a track).
 */
@OptIn(UnstableApi::class)
internal class KompozMediaPlayer private constructor(
    private val session: Long,
    context: Context,
    private val audioOnly: Boolean,
    private val interruption: Int,
) {
    /** The player as it is made off the main thread and handed over to it; released, it is let go as it arrives. */
    private val handover = KompozPlayerHandover<Made> { made -> letGo(made.player, made.frames, made.buffers) }

    /** The player (set as it is handed over: what reads it runs from then on). */
    private lateinit var player: ExoPlayer
    /**
     * The frames (stage 17 V7): the decoder's buffers imported by KompozR's renderer where it can ([buffers]), else
     * drawn into memory ([frames]: also where the renderer said it couldn't import one, switched to then).
     */
    private var buffers: KompozVideoBuffers? = null
    private var frames: KompozVideoFrames? = null
    private val audio = context.getSystemService(AudioManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private var focus: AudioFocusRequest? = null
    private val appContext: Context = context.applicationContext

    /** The session's HTTP (and file, content, asset) reads, with its headers. */
    private lateinit var upstream: DataSource.Factory

    /** What the session reads a media through that isn't stored: [upstream], through the disk cache when it is on. */
    private lateinit var source: DataSource.Factory

    private val released: Boolean get() = handover.released
    private var ready = false
    private var buffering = false
    private var commandedPlaying = false
    private var ended = false

    /** Where a seek asked before the player was handed over goes (the position until then). */
    private var startMs = 0L

    // Written by the playback thread (frames) and the main thread (drops), read on the main thread.
    @Volatile private var renderedFrames = 0L
    @Volatile private var droppedFrames = 0L

    /** The video variant the renderer reads (its manifest format), none before the first chunk or for a plain file. */
    private var downstreamVideo: Format? = null
    @Volatile private var presentedMs = -1L
    @Volatile private var frameRate = 0f

    /** The previous frame handed to the surface (µs), to learn an unknown frame rate from playback. */
    private var lastPresentedUs = -1L

    /** What the worker made for the session: the player, what it decodes into, how it reads, its media's source. */
    private class Made(
        val player: ExoPlayer,
        val buffers: KompozVideoBuffers?,
        val frames: KompozVideoFrames?,
        val upstream: DataSource.Factory,
        val source: DataSource.Factory,
        /** The media's source; none where the app lacks its format's module ([missing] says which). */
        val media: MediaSource?,
        val missing: String?,
    )

    /** The player made on [MAKER] for [uri], then handed over on the main thread. */
    private fun start(context: Context, uri: String, headers: Map<String, String>, cacheBytes: Long, softwareVideo: Int) {
        MAKER.execute {
            val made = try {
                make(context, uri, headers, cacheBytes, softwareVideo)
            } catch (e: Exception) {
                val why = "ExoPlayer couldn't be made: $e".toByteArray()
                MAIN.post { if (!released) nativeError(session, ERROR_CODE_UNSPECIFIED, why) }
                return@execute
            }
            // (when the main thread is next idle: right after a frame, not in the middle of one)
            whenIdle { handover.arrived(made) { adopt(it, uri) } }
        }
    }

    /** On [MAKER]: the session's reads, what it decodes into, its media's source and the player (not yet prepared). */
    private fun make(context: Context, uri: String, headers: Map<String, String>, cacheBytes: Long, softwareVideo: Int): Made {
        val manageFocus = interruption == INTERRUPTION_DO_NOT_MIX
        // Every HTTP request of the session (the media and what it refers to) carries the headers.
        val upstream = DefaultDataSource.Factory(
            context,
            DefaultHttpDataSource.Factory().setAllowCrossProtocolRedirects(true).setDefaultRequestProperties(headers),
        )
        val source = if (cacheBytes > 0) {
            CacheDataSource.Factory()
                .setCache(cache(context, cacheBytes))
                .setUpstreamDataSourceFactory(upstream)
                .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
        } else {
            upstream
        }
        val missing = KompozStreamingModules.missing(uri)
        val media = if (missing == null) mediaSource(uri, upstream, source) else null
        val buffers = if (audioOnly || !nativeUsesHardwareBuffers()) null else KompozVideoBuffers(session) { fallBackToCopies() }
        val frames = if (audioOnly || buffers?.surface != null) null else KompozVideoFrames(session)
        val player = try {
            ExoPlayer.Builder(context)
                // (built here, used on the main thread: KompozR's UI thread, where the native session calls it)
                .setLooper(Looper.getMainLooper())
                // (the audio effects in the audio chain: KompozAudioEffects)
                .setRenderersFactory(KompozRenderersFactory(context, KompozAudioEffects(session), session, softwareVideo).setEnableDecoderFallback(true))
                .setHandleAudioBecomingNoisy(manageFocus)
                .setWakeMode(if (manageFocus) C.WAKE_MODE_LOCAL else C.WAKE_MODE_NONE)
                .setAudioAttributes(
                    AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(),
                    manageFocus,
                )
                .setPauseAtEndOfMediaItems(false)
                // Start as soon as a little is buffered (ExoPlayer waits for 2.5 s by default), and never retry a
                // request the server refused: an HTTP 4xx is the source's error.
                .setLoadControl(
                    DefaultLoadControl.Builder()
                        .setBufferDurationsMs(MIN_BUFFER_MS, MAX_BUFFER_MS, START_BUFFER_MS, REBUFFER_MS)
                        .build(),
                )
                .build()
        } catch (e: Exception) {
            frames?.release()
            buffers?.release()
            throw e
        }
        return Made(player, buffers, frames, upstream, source, media, missing)
    }

    /** On the main thread: the player handed over, set up and prepared (what was asked meanwhile is done next). */
    private fun adopt(made: Made, uri: String) {
        val p = made.player
        player = p
        buffers = made.buffers
        frames = made.frames
        upstream = made.upstream
        source = made.source
        p.trackSelectionParameters = p.trackSelectionParameters.buildUpon()
            // The stream's default audio plays, as on every platform: not the one in the device's languages.
            .setPreferredAudioLanguages()
            // An audio player: the video renderer off, the picture never decoded.
            .setTrackTypeDisabled(C.TRACK_TYPE_VIDEO, audioOnly)
            .build()
        // The frame handed to the surface: the paused position's (the engine contract's displayed frame).
        p.setVideoFrameMetadataListener { presentationTimeUs, releaseTimeNs, format, _ ->
            // (stage 18) The frame's own format told before its image is handed over: the size change reaches the
            // main thread after the first frames (a paused HDR video's first frame went out as SDR, its HDR10+
            // unread).
            if (format !== describedFormat) {
                describedFormat = format
                describeFormat(format, format.pixelWidthHeightRatio)
            }
            // (stage 17 V9) Which media time the image released at that time is (its HDR10+ is looked up by it).
            buffers?.noteRelease(releaseTimeNs, presentationTimeUs)
            renderedFrames++
            presentedMs = (presentationTimeUs + US_PER_MS - 1) / US_PER_MS
            if (format.frameRate > 0f) {
                frameRate = format.frameRate
            } else {
                // (fMP4 carries no frame rate: the shortest step between two frames shown tells it; a seek only
                // ever skips more than one)
                val delta = presentationTimeUs - lastPresentedUs
                if (lastPresentedUs >= 0 && delta in 1..MAX_FRAME_INTERVAL_US && US_PER_S / delta > frameRate) {
                    frameRate = US_PER_S / delta
                }
            }
            lastPresentedUs = presentationTimeUs
        }
        p.addAnalyticsListener(object : AnalyticsListener {
            override fun onDroppedVideoFrames(eventTime: AnalyticsListener.EventTime, droppedFrames: Int, elapsedMs: Long) {
                this@KompozMediaPlayer.droppedFrames += droppedFrames
            }

            // The variant the renderer reads now: the manifest's format of the chunks going downstream (the very
            // Format of its track group's), what the video tracks mark selected while ExoPlayer adapts.
            override fun onDownstreamFormatChanged(eventTime: AnalyticsListener.EventTime, mediaLoadData: MediaLoadData) {
                val format = mediaLoadData.trackFormat ?: return
                if (released || format.width <= 0) return
                // (a muxed variant's chunks are of the default type: its format has the picture's size)
                if (mediaLoadData.trackType != C.TRACK_TYPE_VIDEO && mediaLoadData.trackType != C.TRACK_TYPE_DEFAULT) return
                if (format == downstreamVideo) return
                downstreamVideo = format
                if (ready) nativeTracks(session, tracks(player.currentTracks))
            }
        })
        p.repeatMode = Player.REPEAT_MODE_OFF
        p.addListener(Events())
        (buffers?.surface ?: frames?.surface)?.let(p::setVideoSurface)
        buffers?.let { BUFFERS[session] = it }
        val media = made.media
        if (media != null) {
            p.setMediaSource(media)
            p.playWhenReady = false
            p.prepare()
            readSampleAspects(uri)
        } else {
            // (after this returns: what was asked meanwhile is done first, as it was before the error came)
            val missing = made.missing.orEmpty()
            main.post { if (!released) nativeError(session, ERROR_MANIFEST_UNSUPPORTED, missing.toByteArray()) }
        }
    }

    /**
     * (stage 17 V6d) A DASH manifest's representations' sample aspect ratios (`sar`, which Media3's parser leaves out:
     * an anamorphic variant's track would be listed at its stored width), read once more on a thread of its own
     * through the same reads as the player's (its stored copy, its headers), the tracks reported again then.
     */
    private fun readSampleAspects(uri: String) {
        val path = Uri.parse(uri).path.orEmpty()
        if (!path.endsWith(".mpd", ignoreCase = true)) return
        val stored = if (uri.startsWith("http://") || uri.startsWith("https://")) {
            KompozMediaDownloads.storedSource(appContext, uri, upstream)
        } else {
            null
        }
        val factory = stored ?: source
        Thread {
            val ratios = HashMap<String, Float>()
            try {
                DataSourceInputStream(factory.createDataSource(), DataSpec(Uri.parse(uri))).use { input ->
                    val xml = Xml.newPullParser()
                    xml.setFeature(XmlPullParser.FEATURE_PROCESS_NAMESPACES, false)
                    xml.setInput(input, null)
                    var setSar: String? = null
                    while (xml.next() != XmlPullParser.END_DOCUMENT) {
                        if (xml.eventType != XmlPullParser.START_TAG) continue
                        when (xml.name) {
                            "AdaptationSet" -> setSar = xml.getAttributeValue(null, "sar")
                            "Representation" -> {
                                val id = xml.getAttributeValue(null, "id") ?: continue
                                val sar = xml.getAttributeValue(null, "sar") ?: setSar ?: continue
                                val (a, b) = sar.split(':').mapNotNull { it.trim().toFloatOrNull() }.takeIf { it.size == 2 } ?: continue
                                if (a > 0f && b > 0f) ratios[id] = a / b
                            }
                        }
                    }
                }
            } catch (e: Exception) {
                return@Thread // (unreadable: the tracks keep their stored widths)
            }
            if (ratios.isEmpty()) return@Thread
            main.post {
                if (released) return@post
                sampleAspects = ratios
                if (ready) nativeTracks(session, tracks(player.currentTracks))
            }
        }.apply { name = "kompoz-media-sar" }.start()
    }

    /** A DASH manifest's representations' sample aspect ratios, by representation id. */
    private var sampleAspects: Map<String, Float> = emptyMap()

    /** A track's width as it is shown (its pixels' aspect ratio applied): what every platform's tracks give. */
    private fun shownWidth(f: Format): Int {
        val ratio = f.pixelWidthHeightRatio.takeIf { it > 0f && it != 1f } ?: f.id?.let(sampleAspects::get) ?: 1f
        return if (f.width <= 0) 0 else if (ratio != 1f) Math.round(f.width * ratio) else f.width
    }

    /**
     * [uri]'s media source: read from its stored copy when it is downloaded whole (KompozMediaDownloads' cache,
     * network or not), else through the session's own reads; its format's (progressive, HLS, DASH, Smooth Streaming)
     * as DefaultMediaSourceFactory finds it. One source an item, so that a queued item is read from where it is too.
     * (The first on [MAKER], the session's reads given: the stored copy's lookup reads a database.)
     */
    private fun mediaSource(
        uri: String,
        upstream: DataSource.Factory = this.upstream,
        source: DataSource.Factory = this.source,
    ): MediaSource {
        val stored = if (uri.startsWith("http://") || uri.startsWith("https://")) {
            KompozMediaDownloads.storedSource(appContext, uri, upstream)
        } else {
            null
        }
        // (DTS in MPEG-TS as ffmpeg and Blu-ray write it, stream type 0x82: Media3 reads it only when asked)
        val extractors = DefaultExtractorsFactory()
            .setTsExtractorFlags(DefaultTsPayloadReaderFactory.FLAG_ENABLE_HDMV_DTS_AUDIO_STREAMS)
        return DefaultMediaSourceFactory(stored ?: source, extractors)
            .setLoadErrorHandlingPolicy(NoRetryOnRefusal)
            .createMediaSource(item(uri))
    }

    private inner class Events : Player.Listener {
        override fun onPlaybackStateChanged(state: Int) {
            if (released) return
            when (state) {
                Player.STATE_READY -> {
                    ended = false
                    if (!ready) {
                        ready = true
                        player.videoSize.let { if (it.width > 0 && it.height > 0) resizeFrames(it) }
                        // (with its tracks: sound no decoder plays and no picture is the native side's error, as
                        // the MediaCodec engine's)
                        nativeReady(session, info(), title(), mime(), tracks(player.currentTracks))
                    } else if (buffering) {
                        buffering = false
                        nativeBuffering(session, false)
                    }
                }
                Player.STATE_BUFFERING -> if (ready && !buffering) {
                    buffering = true
                    nativeBuffering(session, true)
                }
                Player.STATE_ENDED -> {
                    ended = true
                    if (buffering) {
                        buffering = false
                        nativeBuffering(session, false)
                    }
                    abandonFocus()
                    nativeEnded(session)
                }
                else -> Unit
            }
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            // Only the engine's own pauses (audio focus lost, headphones unplugged): ours cleared commandedPlaying.
            if (!released && !playWhenReady && commandedPlaying &&
                reason != Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST &&
                reason != Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM
            ) {
                commandedPlaying = false
                abandonFocus()
                nativePausedByEngine(session)
            }
        }

        override fun onPositionDiscontinuity(oldPosition: Player.PositionInfo, newPosition: Player.PositionInfo, reason: Int) {
            if (released) return
            if (reason == Player.DISCONTINUITY_REASON_SEEK || reason == Player.DISCONTINUITY_REASON_SEEK_ADJUSTMENT) {
                nativeSeekCompleted(session, newPosition.positionMs)
            } else if (reason == Player.DISCONTINUITY_REASON_AUTO_TRANSITION) {
                if (newPosition.mediaItemIndex == oldPosition.mediaItemIndex) {
                    // REPEAT_MODE_ONE wrapped, gaplessly.
                    nativeLooped(session)
                } else {
                    // The queued item started, gaplessly: the one played is dropped from the player's list.
                    frameRate = 0f
                    lastPresentedUs = -1L
                    downstreamVideo = null
                    nativeItemTransition(session, info(), title(), mime(), tracks(player.currentTracks))
                    player.videoSize.let { if (it.width > 0 && it.height > 0) resizeFrames(it) }
                    // (after the listeners: the player's list isn't changed while it reports)
                    main.post { if (!released && player.currentMediaItemIndex > 0) player.removeMediaItems(0, player.currentMediaItemIndex) }
                }
            }
        }

        // A DASH EventStream event, or an ID3 frame (timed ID3 in HLS, emsg-wrapped in fMP4): at its time. (An ID3
        // frame's scheme left empty: the native side names it, with the common code's ID3 scheme.)
        override fun onMetadata(metadata: Metadata) {
            if (released) return
            val now = player.currentPosition
            for (i in 0 until metadata.length()) {
                when (val entry = metadata.get(i)) {
                    is EventMessage -> nativeMetadata(
                        session,
                        texts(listOf(entry.schemeIdUri, entry.value, entry.id.toString(), entry.messageData.decodeToString())),
                        now,
                        entry.durationMs.takeIf { it != C.TIME_UNSET } ?: 0L,
                    )
                    is TextInformationFrame -> nativeMetadata(
                        session,
                        texts(listOf("", entry.id, entry.description.orEmpty(), entry.values.joinToString("\n"))),
                        now,
                        0L,
                    )
                    is UrlLinkFrame -> nativeMetadata(
                        session,
                        texts(listOf("", entry.id, entry.description.orEmpty(), entry.url)),
                        now,
                        0L,
                    )
                    else -> Unit
                }
            }
        }

        override fun onVideoSizeChanged(videoSize: VideoSize) {
            if (released || videoSize.width <= 0 || videoSize.height <= 0) return
            resizeFrames(videoSize)
            describeVideo(videoSize)
            if (!ready) return
            nativeTracks(session, tracks(player.currentTracks))
            nativeVideoSize(session, displayedWidth(videoSize), videoSize.height)
        }

        override fun onTracksChanged(tracks: Tracks) {
            if (!released && ready) nativeTracks(session, tracks(tracks))
        }

        override fun onCues(cueGroup: CueGroup) {
            if (!released) nativeCues(session, texts(cueGroup.cues.mapNotNull { it.text?.toString()?.takeIf(String::isNotBlank) }))
        }

        override fun onPlayerError(error: PlaybackException) {
            if (released) return
            abandonFocus()
            nativeError(session, error.errorCode, "${error.errorCodeName}: ${error.message}".toByteArray())
        }
    }

    /**
     * What the native side makes of the decoder's buffers (stage 17 V7): how its values are colors (media3's
     * ColorInfo: space, range, transfer, its HDR static info, the bit depth), how it is turned (the buffers come as
     * decoded: an ImageReader applies no rotation) and its pixels' aspect ratio.
     */
    private fun describeVideo(v: VideoSize) =
        describeFormat(player.videoFormat, v.pixelWidthHeightRatio)

    /** The format last described from the playback thread (the frames' own). */
    @Volatile private var describedFormat: Format? = null

    private fun describeFormat(format: Format?, pixelRatio: Float) {
        if (buffers == null) return
        val color = format?.colorInfo
        nativeVideoColor(
            session,
            color?.colorSpace ?: Format.NO_VALUE,
            color?.colorRange ?: Format.NO_VALUE,
            color?.colorTransfer ?: Format.NO_VALUE,
            color?.lumaBitdepth ?: Format.NO_VALUE,
            format?.rotationDegrees ?: 0,
            if (pixelRatio > 0f) pixelRatio else 1f,
            color?.hdrStaticInfo,
        )
    }

    /** A SurfaceView's surface the video goes into (stage 17 V7: VideoSurfaceType.NativeLayer), if any. */
    private var native: android.view.Surface? = null

    /** The video into a SurfaceView's [surface] (composited by the system), or (null) frames to KompozR again. */
    fun setNativeSurface(surface: android.view.Surface?) = handover.run {
        native = surface
        player.setVideoSurface(surface ?: buffers?.surface ?: frames?.surface)
    }

    /** The renderer couldn't import a buffer: frames drawn into memory from now on (on the main thread). */
    private fun fallBackToCopies() {
        main.post {
            if (released || buffers == null) return@post
            val copies = KompozVideoFrames(session)
            frames = copies
            BUFFERS.remove(session)
            buffers?.release()
            buffers = null
            if (native == null) copies.surface?.let(player::setVideoSurface)
            val v = player.videoSize
            if (v.width > 0 && v.height > 0) resizeFrames(v)
        }
    }

    /** The frames' reader at the displayed size (ExoPlayer's video size is after rotation; the pixel aspect too). */
    private fun resizeFrames(v: VideoSize) {
        frames?.resize(displayedWidth(v), v.height)
    }

    /**
     * What the media is (the engine contract's MediaInfo): `[duration, width, height, hasVideo, hasAudio, bitrate,
     * channels, sampleRate, frameRate × 1000, seekable]`, -1 for what isn't known; the title and the MIME type apart.
     */
    private fun info(): LongArray {
        var width = 0
        var height = 0
        var rate = -1f
        var bitrate = -1L
        var channels = -1L
        var sampleRate = -1L
        var hasVideo = false
        var hasAudio = false
        for (group in player.currentTracks.groups) {
            for (i in 0 until group.length) {
                val f = group.getTrackFormat(i)
                when (group.type) {
                    C.TRACK_TYPE_VIDEO -> {
                        hasVideo = true
                        if (width <= 0) width = f.width
                        if (height <= 0) height = f.height
                        if (f.frameRate > 0) rate = f.frameRate
                        if (f.bitrate > 0) bitrate = f.bitrate.toLong()
                    }
                    // (sound no decoder plays isn't heard: listed by tracks() only)
                    C.TRACK_TYPE_AUDIO -> if (group.isTrackSupported(i, true)) {
                        hasAudio = true
                        if (f.channelCount > 0) channels = f.channelCount.toLong()
                        if (f.sampleRate > 0) sampleRate = f.sampleRate.toLong()
                    }
                }
            }
        }
        val v = player.videoSize
        if (v.width > 0 && v.height > 0) {
            width = displayedWidth(v)
            height = v.height
        } else {
            // (no frame decoded yet: the format playing, else the first track's, at the size it is shown — its
            // pixels' aspect ratio applied, then turned)
            val format = player.videoFormat
            if (format != null && format.width > 0 && format.height > 0) {
                width = format.width
                height = format.height
            }
            val ratio = format?.pixelWidthHeightRatio ?: 1f
            if (ratio > 0f && ratio != 1f) width = Math.round(width * ratio)
            val rotation = format?.rotationDegrees ?: 0
            if (rotation == QUARTER_TURN || rotation == THREE_QUARTER_TURN) width = height.also { height = width }
        }
        if (audioOnly) hasVideo = false
        // A live stream is unbounded: its window's duration is no duration (the contract's 0).
        val duration = player.duration.takeIf { it != C.TIME_UNSET && it > 0 && !player.isCurrentMediaItemLive } ?: 0L
        return longArrayOf(
            duration,
            if (hasVideo) width.toLong() else 0L,
            if (hasVideo) height.toLong() else 0L,
            if (hasVideo) 1L else 0L,
            if (hasAudio) 1L else 0L,
            bitrate,
            channels,
            sampleRate,
            if (rate > 0) (rate * FRAME_RATE_SCALE).toLong() else -1L,
            // (stage 20: an unseekable media — a progressive live stream's — is sought in no further)
            if (player.isCurrentMediaItemSeekable) 1L else 0L,
        )
    }

    private fun title(): ByteArray? = player.mediaMetadata.title?.toString()?.toByteArray()

    private fun mime(): ByteArray? {
        for (group in player.currentTracks.groups) {
            if (group.type != C.TRACK_TYPE_VIDEO && group.type != C.TRACK_TYPE_AUDIO) continue
            for (i in 0 until group.length) {
                val f = group.getTrackFormat(i)
                (f.containerMimeType ?: f.sampleMimeType)?.let { return it.toByteArray() }
            }
        }
        return null
    }

    /**
     * The tracks the common code knows (audio, video, text), ten texts each: id ("group:track"), type (0 audio,
     * 1 video, 2 text), label, language, width, height, bitrate, selected (1/0), playable (1/0), the codec's MIME
     * type (sampleMimeType; empty: unknown). Of the ones this
     * device can't play only the sound is listed (DTS without a decoder: an app can tell why a film is silent), as
     * the MediaCodec engine lists it. An adaptive video group selects all its variants: the selected one is the variant on screen.
     */
    private fun tracks(tracks: Tracks): ByteArray {
        val playing: Format? = player.videoFormat
        val downstream = downstreamVideo
        val out = ArrayList<String>()
        tracks.groups.forEachIndexed { gi, group ->
            val type = when (group.type) {
                C.TRACK_TYPE_AUDIO -> 0
                C.TRACK_TYPE_VIDEO -> 1
                C.TRACK_TYPE_TEXT -> 2
                else -> return@forEachIndexed
            }
            for (ti in 0 until group.length) {
                // (sound past a decoder's stated capabilities is tried all the same, as ExoPlayer's selector does)
                val playable = group.isTrackSupported(ti, type == 0)
                if (!playable && type != 0) continue
                val f = group.getTrackFormat(ti)
                // (a video variant: one track selected in its group, a variant chosen, is the one played; several,
                // ExoPlayer adapts among them: the one whose chunks the renderer reads — two variants of one size, or
                // one whose manifest size is its shown one and not its stored one, would be wrong by size alone)
                val alone = (0 until group.length).count { group.isTrackSelected(it) } == 1
                // (the downstream variant told by its identity — that very Format, its id or its manifest bitrate —
                // where exactly one track is it; else by size)
                val identified = if (type == 1 && downstream != null) {
                    (0 until group.length).filter { isVariant(group.getTrackFormat(it), downstream) }.singleOrNull()
                } else {
                    null
                }
                val selected = group.isTrackSelected(ti) &&
                    (type != 1 || alone || (identified?.let { it == ti } ?: sameSize(f, playing)))
                out += listOf(
                    "$gi:$ti",
                    type.toString(),
                    f.label.orEmpty(),
                    f.language.orEmpty(),
                    shownWidth(f).toString(),
                    f.height.coerceAtLeast(0).toString(),
                    (f.bitrate.takeIf { it > 0 } ?: f.peakBitrate.coerceAtLeast(0)).toString(),
                    if (selected) "1" else "0",
                    if (playable) "1" else "0",
                    sampleMime(f),
                )
            }
        }
        return texts(out)
    }

    /**
     * A track's sample MIME type as the media has it: subtitles Media3 parses while it extracts them come as its own
     * cues ("application/x-media3-cues"), with the format they were in kept in `codecs`.
     */
    private fun sampleMime(f: Format): String =
        if (f.sampleMimeType == MimeTypes.APPLICATION_MEDIA3_CUES) f.codecs ?: f.sampleMimeType.orEmpty()
        else f.sampleMimeType.orEmpty()

    // ---- What the native session calls (on the main thread) --------------------------------------------------
    //
    // (stage 18) Before the player is handed over, what is asked is kept and done to it as it arrives, in order
    // ([KompozPlayerHandover.run]); what is asked to know is answered as of a player not yet prepared.

    fun play() = handover.run {
        commandedPlaying = true
        requestFocus()
        // (at the end, ExoPlayer stays ended until a seek: the common code seeks back before it plays again)
        player.play()
    }

    fun pause() = handover.run {
        commandedPlaying = false
        player.pause()
        abandonFocus()
    }

    /** A seek to [positionMs], already where the contract wants it (the native side aims frame-exact seeks). */
    fun seekTo(positionMs: Long) {
        if (released) return
        if (!handover.arrived) startMs = positionMs
        handover.run {
            ended = false
            player.seekTo(positionMs)
        }
    }

    fun setSeekMode(closestSync: Boolean) = handover.run {
        player.setSeekParameters(if (closestSync) SeekParameters.CLOSEST_SYNC else SeekParameters.EXACT)
    }

    /** The frame rate of the video (its format's, else what playback showed); 0 when unknown. */
    fun frameRate(): Float = handover.ask(0f) { _ ->
        frameRate.takeIf { it > 0f } ?: player.videoFormat?.frameRate?.takeIf { it > 0f } ?: 0f
    }

    fun setVolume(volume: Float) = handover.run { player.volume = volume }

    /**
     * (stage 21) The sound sent to the output device `id` (an AudioDeviceInfo's id; 0: Android's media route), Media3's
     * `setPreferredAudioDevice`.
     */
    fun setPreferredAudioDevice(id: Int) = handover.run {
        val device = if (id == 0) null else audio?.getDevices(AudioManager.GET_DEVICES_OUTPUTS)?.firstOrNull { it.id == id }
        player.setPreferredAudioDevice(device)
    }

    fun setPlayback(rate: Float, pitch: Float) = handover.run { player.playbackParameters = PlaybackParameters(rate, pitch) }

    fun setSkipSilence(skip: Boolean) = handover.run { player.skipSilenceEnabled = skip }

    fun setLooping(looping: Boolean) = handover.run {
        player.repeatMode = if (looping) Player.REPEAT_MODE_ONE else Player.REPEAT_MODE_OFF
    }

    fun queueNext(uri: ByteArray) = handover.run {
        clearQueued()
        val next = String(uri)
        // (a format the app has no module for isn't queued: the common code opens it after this one, and says why)
        if (KompozStreamingModules.missing(next) == null) player.addMediaSource(mediaSource(next))
    }

    fun clearNext() = handover.run { clearQueued() }

    private fun clearQueued() {
        val after = player.currentMediaItemIndex + 1
        if (player.mediaItemCount > after) player.removeMediaItems(after, player.mediaItemCount)
    }

    fun selectTrack(groupIndex: Int, trackIndex: Int) = handover.run {
        val group = player.currentTracks.groups.getOrNull(groupIndex) ?: return@run
        if (trackIndex !in 0 until group.length) return@run
        // (one no decoder plays would leave nothing playing)
        if (!group.isTrackSupported(trackIndex, true)) return@run
        player.trackSelectionParameters = player.trackSelectionParameters.buildUpon()
            .setTrackTypeDisabled(group.type, false)
            .setOverrideForType(TrackSelectionOverride(group.mediaTrackGroup, trackIndex))
            .build()
    }

    /** Back to ExoPlayer's own choice for type (0 audio, 1 video, 2 text: none). */
    fun clearTrackSelection(type: Int) = handover.run {
        val c = when (type) {
            0 -> C.TRACK_TYPE_AUDIO
            1 -> C.TRACK_TYPE_VIDEO
            else -> C.TRACK_TYPE_TEXT
        }
        player.trackSelectionParameters = player.trackSelectionParameters.buildUpon()
            .clearOverridesOfType(c)
            .setTrackTypeDisabled(c, c == C.TRACK_TYPE_TEXT || (c == C.TRACK_TYPE_VIDEO && audioOnly))
            .build()
        if (c == C.TRACK_TYPE_TEXT) nativeCues(session, ByteArray(0))
    }

    /** The position (at the end: the duration, where ExoPlayer may stop a little short of it). */
    fun position(): Long {
        if (released) return 0L
        return handover.ask(startMs) { _ ->
            if (ended) player.duration.takeIf { it != C.TIME_UNSET } ?: player.currentPosition else player.currentPosition
        }
    }

    /** `[rendered, dropped, bufferedAhead, displayedFrame (-1: none), seekableStart, seekableEnd (-1: no window)]`. */
    fun snapshot(): LongArray = handover.ask(longArrayOf(0, 0, 0, -1, -1, -1)) {
        var start = -1L
        var end = -1L
        if (player.isCurrentMediaItemLive && player.isCurrentMediaItemSeekable && !player.currentTimeline.isEmpty) {
            val window = player.currentTimeline.getWindow(player.currentMediaItemIndex, Timeline.Window())
            if (window.durationMs != C.TIME_UNSET && window.durationMs > 0) {
                start = 0L
                end = window.durationMs
            }
        }
        longArrayOf(renderedFrames, droppedFrames, player.totalBufferedDuration, presentedMs, start, end)
    }

    fun release() {
        if (released) return
        val made = handover.release()
        main.removeCallbacksAndMessages(null)
        abandonFocus()
        // (one not handed over yet is let go as it arrives)
        if (made != null) letGo(player, frames, buffers)
    }

    /**
     * (stage 18) [p] let go without holding the main thread: stopped — its decoders, its sound and its loads released
     * on its playback thread, where ExoPlayer's release would have waited for them (20-35 ms of a phone's UI thread)
     * —, then released once that thread is done with the stop (its release then only ends the thread, a moment), and
     * what it decoded into after it. A playback thread that doesn't get there within [RELEASE_WAIT_MS] (a decoder
     * stuck) is waited for by the release itself, as before (ExoPlayer's own time-out).
     */
    private fun letGo(p: ExoPlayer, frames: KompozVideoFrames?, buffers: KompozVideoBuffers?) {
        p.stop()
        val done = KompozOnce {
            p.release()
            frames?.release()
            if (buffers != null) {
                BUFFERS.remove(session, buffers)
                buffers.release()
            }
        }
        // (the playback thread's messages are handled in order: this one after the stop; then when the main thread
        // is next idle, right after a frame)
        Handler(p.playbackLooper).post { whenIdle(done::run) }
        MAIN.postDelayed(done::run, RELEASE_WAIT_MS)
    }

    // ---- Audio focus beyond ExoPlayer's -------------------------------------------------------------------------

    /**
     * Ducking others (InterruptionMode.DuckOthers): ExoPlayer's own focus handling asks only for the full focus, so
     * this one asks for a transient focus that lets the others play lower, while it plays.
     */
    private fun requestFocus() {
        if (interruption != INTERRUPTION_DUCK_OTHERS || focus != null || audio == null) return
        val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
            .setAudioAttributes(
                SystemAudioAttributes.Builder()
                    .setUsage(SystemAudioAttributes.USAGE_MEDIA)
                    .setContentType(SystemAudioAttributes.CONTENT_TYPE_MOVIE)
                    .build(),
            )
            .setOnAudioFocusChangeListener { }
            .build()
        if (audio.requestAudioFocus(request) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) focus = request
    }

    private fun abandonFocus() {
        focus?.let { audio?.abandonAudioFocusRequest(it) }
        focus = null
    }

    /** The default policy, except that an HTTP 4xx answer is final instead of being retried. */
    private object NoRetryOnRefusal : DefaultLoadErrorHandlingPolicy() {
        override fun getRetryDelayMsFor(info: LoadErrorHandlingPolicy.LoadErrorInfo): Long {
            val e = info.exception
            if (e is HttpDataSource.InvalidResponseCodeException && e.responseCode in HTTP_CLIENT_ERRORS) {
                return C.TIME_UNSET
            }
            return super.getRetryDelayMsFor(info)
        }
    }

    companion object {
        const val INTERRUPTION_DO_NOT_MIX = 0
        const val INTERRUPTION_DUCK_OTHERS = 2
        private const val MIN_BUFFER_MS = 15_000
        private const val MAX_BUFFER_MS = 50_000
        private const val START_BUFFER_MS = 250
        private const val REBUFFER_MS = 1_000
        private const val QUARTER_TURN = 90
        private const val THREE_QUARTER_TURN = 270
        private const val US_PER_MS = 1_000L
        private const val US_PER_S = 1_000_000f
        private const val MAX_FRAME_INTERVAL_US = 100_000L
        private const val FRAME_RATE_SCALE = 1000f
        private val HTTP_CLIENT_ERRORS = 400..499

        /** PlaybackException.ERROR_CODE_PARSING_MANIFEST_UNSUPPORTED: the source's error (a format the app can't play). */
        private const val ERROR_MANIFEST_UNSUPPORTED = 3004

        /** PlaybackException.ERROR_CODE_UNSPECIFIED: the player couldn't be made. */
        private const val ERROR_CODE_UNSPECIFIED = 1000

        /** How long a released player's playback thread is given to be done with its stop before it is released all the same. */
        private const val RELEASE_WAIT_MS = 1_000L

        /** The application's context (the activity's, given as it is created): the players' and thumbnails'. */
        @Volatile private var context: Context? = null

        private var cache: SimpleCache? = null
        private var cacheBytes = 0L

        /** The application's context, once attached (the downloads' too). */
        internal fun appContext(): Context? = context

        /** The context the players are made with (the native side gives the activity as the app is created). */
        @JvmStatic
        fun attach(activity: Context) {
            context = activity.applicationContext
        }

        /**
         * A session for the native session `session` playing [uri]: `headers` as NUL-ended texts, name then value;
         * `interruption` InterruptionMode's ordinal; `cacheBytes` the disk cache's size (0: none); `softwareVideo`
         * (stage 18) where KompozR's own video decoders go among the renderers (Media3's EXTENSION_RENDERER_MODE_*:
         * [KompozRenderersFactory]). Null without a context (the native side reports the error).
         */
        @JvmStatic
        fun open(
            session: Long,
            uri: ByteArray,
            headers: ByteArray,
            audioOnly: Boolean,
            interruption: Int,
            cacheBytes: Long,
            softwareVideo: Int,
        ): KompozMediaPlayer? {
            val c = context ?: return null
            val fields = String(headers).split('\u0000').dropLast(1)
            val map = LinkedHashMap<String, String>()
            for (i in 0 until fields.size / 2) map[fields[2 * i]] = fields[2 * i + 1]
            return KompozMediaPlayer(session, c, audioOnly, interruption).also {
                it.start(c, String(uri), map, cacheBytes, softwareVideo)
            }
        }

        /** (stage 18) Where the players are made: a worker of their own, one at a time. */
        private val MAKER = java.util.concurrent.Executors.newSingleThreadExecutor { work ->
            Thread(work, "kompoz-media-open").apply { isDaemon = true }
        }

        /** The main thread's handler for what outlives a session's own posts (a player handed over, let go). */
        private val MAIN = Handler(Looper.getMainLooper())

        /**
         * [work] on the main thread when it is next idle (any thread): its queue empty, as it is right after a frame
         * until the display's next beat, so that a millisecond or two of it (a player's set-up or its last release)
         * doesn't make a frame late. (Posted first: a message wakes a main thread asleep with nothing to do, whose
         * idle handlers then run at once.)
         */
        private fun whenIdle(work: () -> Unit) {
            MAIN.post {
                Looper.myQueue().addIdleHandler {
                    work()
                    false
                }
            }
        }

        /** The players' disk cache, shared by them all (made again with another size). */
        @Synchronized
        private fun cache(context: Context, bytes: Long): SimpleCache {
            cache?.takeIf { cacheBytes == bytes }?.let { return it }
            cache?.release()
            val made = SimpleCache(
                File(context.cacheDir, "kompoz-media-cache"),
                LeastRecentlyUsedCacheEvictor(bytes),
                StandaloneDatabaseProvider(context),
            )
            cache = made
            cacheBytes = bytes
            return made
        }

        /** The disk cache emptied (its files, whatever size it was made with). */
        @JvmStatic
        @Synchronized
        fun clearCache(bytes: Long) {
            val c = context ?: return
            val made = cache(c, bytes)
            made.keys.toList().forEach(made::removeResource)
        }

        /**
         * The frame of [uri] containing [positionMs] (or, [closestSync], its sync frame nearest it:
         * OPTION_CLOSEST_SYNC), as `[width, height, ARGB…]` (null: unreadable), decoded apart from any player
         * (MediaMetadataRetriever, on the calling worker thread), `headers` as in [open].
         */
        @JvmStatic
        fun thumbnail(uri: ByteArray, positionMs: Long, closestSync: Boolean, headers: ByteArray): IntArray? {
            val text = String(uri)
            val fields = String(headers).split('\u0000').dropLast(1)
            val map = LinkedHashMap<String, String>()
            for (i in 0 until fields.size / 2) map[fields[2 * i]] = fields[2 * i + 1]
            val retriever = MediaMetadataRetriever()
            return try {
                when {
                    text.startsWith("http://") || text.startsWith("https://") -> retriever.setDataSource(text, map)
                    text.startsWith("/") -> retriever.setDataSource(text)
                    text.startsWith("file://") -> retriever.setDataSource(Uri.parse(text).path)
                    text.startsWith("asset:///") -> {
                        val c = context ?: return null
                        c.assets.openFd(text.removePrefix("asset:///")).use {
                            retriever.setDataSource(it.fileDescriptor, it.startOffset, it.length)
                        }
                    }
                    else -> retriever.setDataSource(context ?: return null, Uri.parse(text))
                }
                val bitmap = if (closestSync) {
                    retriever.getFrameAtTime(positionMs.coerceAtLeast(0) * 1000, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                } else {
                    val timeUs = frameMiddleUs(text, map, positionMs.coerceAtLeast(0))
                    retriever.getFrameAtTime(timeUs, MediaMetadataRetriever.OPTION_CLOSEST)
                } ?: return null
                val argb = if (bitmap.config == Bitmap.Config.ARGB_8888) bitmap else bitmap.copy(Bitmap.Config.ARGB_8888, false)
                val out = IntArray(2 + argb.width * argb.height)
                out[0] = argb.width
                out[1] = argb.height
                argb.getPixels(out, 2, argb.width, 0, 0, argb.width, argb.height)
                out
            } catch (e: Exception) {
                null // unreadable media: no thumbnail, as documented
            } finally {
                retriever.release()
            }
        }

        /**
         * OPTION_CLOSEST takes the frame nearest a time, the contract the frame containing it: aimed at the middle of
         * that frame, the nearest is the one containing [positionMs]. The frame rate is the video track's (the
         * container's duration includes the audio); without one, [positionMs] itself.
         */
        private fun frameMiddleUs(uri: String, headers: Map<String, String>, positionMs: Long): Long {
            val fps = videoFrameRate(uri, headers) ?: return positionMs * US_PER_MS
            val frame = floor(positionMs * fps / 1000.0 + 1e-6)
            return ((frame + 0.5) / fps * 1_000_000.0).toLong()
        }

        private fun videoFrameRate(uri: String, headers: Map<String, String>): Double? {
            val extractor = MediaExtractor()
            return try {
                when {
                    uri.startsWith("http://") || uri.startsWith("https://") -> extractor.setDataSource(uri, headers)
                    uri.startsWith("/") -> extractor.setDataSource(uri)
                    uri.startsWith("file://") -> extractor.setDataSource(Uri.parse(uri).path!!)
                    uri.startsWith("asset:///") -> {
                        val c = context ?: return null
                        c.assets.openFd(uri.removePrefix("asset:///")).use { extractor.setDataSource(it) }
                    }
                    else -> extractor.setDataSource(context ?: return null, Uri.parse(uri), headers)
                }
                (0 until extractor.trackCount)
                    .map { extractor.getTrackFormat(it) }
                    .firstOrNull { it.getString(MediaFormat.KEY_MIME)?.startsWith("video/") == true }
                    ?.takeIf { it.containsKey(MediaFormat.KEY_FRAME_RATE) }
                    ?.let { format ->
                        runCatching { format.getFloat(MediaFormat.KEY_FRAME_RATE).toDouble() }
                            .getOrElse { format.getInteger(MediaFormat.KEY_FRAME_RATE).toDouble() }
                    }?.takeIf { it > 0 }
            } catch (e: Exception) {
                null // no frame rate: the position itself is aimed at
            } finally {
                extractor.release()
            }
        }

        /** A source as ExoPlayer takes it: a path as a file's URI (its `%` and `#` its own), else the URI. */
        private fun item(uri: String): MediaItem =
            MediaItem.fromUri(if (uri.startsWith("/")) Uri.fromFile(File(uri)) else Uri.parse(uri))

        /** Texts as one `byte[]`, each ended by a NUL. */
        private fun texts(list: List<String>): ByteArray {
            val out = StringBuilder()
            for (t in list) out.append(t.replace('\u0000', ' ')).append('\u0000')
            return out.toString().toByteArray()
        }

        /**
         * Whether [f], a video track of the manifest's, is the variant whose chunks go downstream (the renderer
         * reads them): that very Format, or its id or its manifest bitrate the same.
         */
        private fun isVariant(f: Format, downstream: Format): Boolean =
            f == downstream || (f.id != null && f.id == downstream.id) ||
                (f.peakBitrate > 0 && f.peakBitrate == downstream.peakBitrate)

        /** Whether [f] is of [playing]'s size (the player's video format; any without one). */
        private fun sameSize(f: Format, playing: Format?): Boolean =
            playing == null || (f.width == playing.width && f.height == playing.height)

        /** The displayed width: the stored one stretched by the pixel aspect ratio (anamorphic video). */
        private fun displayedWidth(v: VideoSize): Int =
            if (v.pixelWidthHeightRatio > 0f && v.pixelWidthHeightRatio != 1f) {
                Math.round(v.width * v.pixelWidthHeightRatio)
            } else {
                v.width
            }

        /** The sessions' buffers (by session): what the native side closes images through ([releaseImage]). */
        private val BUFFERS = java.util.concurrent.ConcurrentHashMap<Long, KompozVideoBuffers>()

        /** The renderer let go of a decoder's buffer (any thread: the render thread's, attached). */
        @JvmStatic fun releaseImage(session: Long, id: Long) {
            BUFFERS[session]?.releaseImage(id)
        }

        /** A decoder's buffer for the native session ([KompozVideoBuffers]). */
        internal fun hardwareFrame(
            session: Long, id: Long, presentationTimeUs: Long, buffer: android.hardware.HardwareBuffer, width: Int,
            height: Int, left: Int, top: Int, right: Int, bottom: Int,
        ) = nativeHardwareFrame(session, id, presentationTimeUs, buffer, width, height, left, top, right, bottom)

        /** Whether the renderer couldn't import a buffer. */
        internal fun importFailed(): Boolean = nativeImportFailed()

        @JvmStatic private external fun nativeUsesHardwareBuffers(): Boolean
        @JvmStatic private external fun nativeImportFailed(): Boolean
        @JvmStatic private external fun nativeHardwareFrame(
            session: Long, id: Long, presentationTimeUs: Long, buffer: android.hardware.HardwareBuffer, width: Int,
            height: Int, left: Int, top: Int, right: Int, bottom: Int,
        )
        @JvmStatic private external fun nativeVideoColor(
            session: Long, space: Int, range: Int, transfer: Int, bits: Int, rotation: Int, pixelRatio: Float,
            hdrStaticInfo: ByteArray?,
        )

        /** A frame from the GL thread ([KompozVideoFrames]). */
        internal fun frame(session: Long, pixels: ByteBuffer, width: Int, height: Int, rowStride: Int) =
            nativeFrame(session, pixels, width, height, rowStride)

        @JvmStatic private external fun nativeReady(session: Long, info: LongArray, title: ByteArray?, mime: ByteArray?, tracks: ByteArray)
        @JvmStatic private external fun nativeItemTransition(session: Long, info: LongArray, title: ByteArray?, mime: ByteArray?, tracks: ByteArray)
        @JvmStatic private external fun nativeBuffering(session: Long, buffering: Boolean)
        @JvmStatic private external fun nativeSeekCompleted(session: Long, positionMs: Long)
        @JvmStatic private external fun nativeEnded(session: Long)
        @JvmStatic private external fun nativeLooped(session: Long)
        @JvmStatic private external fun nativePausedByEngine(session: Long)
        @JvmStatic private external fun nativeVideoSize(session: Long, width: Int, height: Int)
        @JvmStatic private external fun nativeTracks(session: Long, tracks: ByteArray)
        @JvmStatic private external fun nativeCues(session: Long, cues: ByteArray)
        @JvmStatic private external fun nativeMetadata(session: Long, fields: ByteArray, presentationMs: Long, durationMs: Long)
        @JvmStatic private external fun nativeError(session: Long, code: Int, message: ByteArray)
        @JvmStatic private external fun nativeFrame(session: Long, pixels: ByteBuffer, width: Int, height: Int, rowStride: Int)

        /**
         * The audio effects' format, samples (at their presentation time: whether the session's tap is observed is
         * answered) and flushes, and (stage 20) the sink's position while the tap is observed, from ExoPlayer's playback
         * thread ([KompozAudioEffects], [KompozAudioSink]).
         */
        internal fun audioFormat(session: Long, channels: Int, rate: Int) = nativeAudioFormat(session, channels, rate)
        internal fun processAudio(session: Long, samples: ByteBuffer, count: Int, float: Boolean, timeUs: Long): Boolean =
            nativeAudio(session, samples, count, float, timeUs)
        internal fun flushAudio(session: Long) = nativeAudioFlush(session)
        internal fun heardPosition(session: Long, positionUs: Long, speed: Float) = nativeHeard(session, positionUs, speed)

        @JvmStatic private external fun nativeAudioFormat(session: Long, channels: Int, rate: Int)
        @JvmStatic private external fun nativeAudio(session: Long, samples: ByteBuffer, count: Int, float: Boolean, timeUs: Long): Boolean
        @JvmStatic private external fun nativeAudioFlush(session: Long)
        @JvmStatic private external fun nativeHeard(session: Long, positionUs: Long, speed: Float)
    }
}
