//! The video player in Kotlin's syntax, as Nucleus's media-player (ComposeMediaPlayer's successor) is written: a
//! remembered player state, its surface with an overlay of controls (play / pause, a seek slider, the times, previous
//! and next, repeat and shuffle), a playlist set in an effect, the tracks offered as buttons, an external subtitle
//! track, the error said by its kind, the metadata — over the media engine's scripted test engine, its sessions driven
//! by the test.

#![allow(non_snake_case, non_upper_case_globals)]
// (Compose's deprecated overloads are tested too: their uses warn since `#[deprecated]` reaches callers)
#![allow(deprecated)]

mod common;

use kompoz::media_engine::test_engine::TestEngine;
use kompoz::media_engine::{MediaInfo, SessionErrorKind, set_playback_engine_factory};
use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

kompoz! {
    @Kompozable
    fun Player() {
        val playerState = rememberVideoPlayerState()
        val items = listOf(
            MediaItem("https://example.org/a.mp4", title = "Bir"),
            MediaItem("https://example.org/b.mp4", title = "İki", headers = mapOf("Authorization" to "Bearer x")),
        )
        LaunchedEffect(Unit) {
            playerState.setPlaylist(items, startIndex = 0)
            playerState.availableSubtitleTracks.add(SubtitleTrack(label = "Türkçe", language = "tr", src = "tr.vtt"))
        }
        Column {
            VideoPlayerSurface(
                playerState = playerState,
                modifier = Modifier.fillMaxWidth().aspectRatio(playerState.aspectRatio),
                contentScale = ContentScale.Fit,
                overlay = {
                    Row {
                        IconButton(onClick = { playerState.previous() }, modifier = Modifier.testTag("önceki")) {
                            Icon(Icons.Filled.SkipPrevious, contentDescription = "Önceki")
                        }
                        IconButton(onClick = { if (playerState.isPlaying) playerState.pause() else playerState.play() }, modifier = Modifier.testTag("oynat")) {
                            Icon(if (playerState.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow, contentDescription = "Oynat")
                        }
                        IconButton(onClick = { playerState.next() }, enabled = playerState.currentIndex < playerState.playlist.size - 1, modifier = Modifier.testTag("sonraki")) {
                            Icon(Icons.Filled.SkipNext, contentDescription = "Sonraki")
                        }
                        IconButton(onClick = { playerState.repeatMode = if (playerState.repeatMode == RepeatMode.ALL) RepeatMode.OFF else RepeatMode.ALL }, modifier = Modifier.testTag("tekrar")) {
                            Icon(Icons.Filled.Repeat, contentDescription = "Tekrar")
                        }
                        IconButton(onClick = { playerState.shuffle = !playerState.shuffle }, modifier = Modifier.testTag("karıştır")) {
                            Icon(Icons.Filled.Shuffle, contentDescription = "Karıştır")
                        }
                    }
                },
            )
            Slider(
                value = playerState.sliderPos,
                onValueChange = { playerState.seekStart(it) },
                onValueChangeFinished = { playerState.seekFinished() },
                valueRange = 0f..1000f,
                modifier = Modifier.testTag("konum"),
            )
            Text("${playerState.positionText} / ${playerState.durationText}", modifier = Modifier.testTag("süre"))
            Text("${playerState.currentIndex}: ${playerState.metadata.title ?: "-"}", modifier = Modifier.testTag("şimdi"))
            Text("tekrar=${playerState.repeatMode} karışık=${playerState.shuffle}", modifier = Modifier.testTag("kip"))
            Row {
                playerState.tracks.filter { it.type == TrackType.AUDIO }.forEach { track ->
                    TextButton(onClick = { playerState.selectTrack(track) }) {
                        Text(track.language ?: track.id)
                    }
                }
                Text(
                    playerState.tracks.map { "${it.sampleMimeType ?: "-"}${if (it.playable) "" else "!"}" }.joinToString(","),
                    modifier = Modifier.testTag("kodekler"),
                )
                playerState.availableSubtitleTracks.forEach { track ->
                    TextButton(onClick = { playerState.selectSubtitleTrack(track) }) {
                        Text(track.label)
                    }
                }
            }
            val error = playerState.error
            if (error != null) {
                Text(
                    when (error) {
                        is VideoPlayerError.CodecError -> "Kodek: ${error.message}"
                        is VideoPlayerError.NetworkError -> "Ağ: ${error.message}"
                        is VideoPlayerError.SourceError -> "Kaynak: ${error.message}"
                        is VideoPlayerError.UnknownError -> "Bilinmeyen: ${error.message}"
                    },
                    modifier = Modifier.testTag("hata"),
                )
            }
        }
    }
}

fn video_player_as_nucleus_writes_it() {
    let engine = TestEngine::with_video();
    engine.install();
    let rule = KompozTestRule::new(kompozable_lambda!(|| Player()));
    // The playlist opened its first item, its headers none, the second's kept for it.
    assert_eq!(engine.last().uri(), "https://example.org/a.mp4");
    let a = engine.last();
    a.listener().on_ready(MediaInfo { title: Some("Bir".into()), ..MediaInfo::new(65_000, 1280, 720) });
    a.listener().on_tracks(vec![
        MediaTrack {
            language: Some("en".into()),
            selected: true,
            sample_mime_type: Some("audio/eac3".into()),
            ..MediaTrack::new("a:0", TrackType::AUDIO)
        },
        MediaTrack {
            language: Some("fr".into()),
            playable: false,
            sample_mime_type: Some("audio/vnd.dts".into()),
            ..MediaTrack::new("a:1", TrackType::AUDIO)
        },
    ]);
    rule.wait_for_idle();
    // Each track's codec (Media3's sampleMimeType), and whether it plays.
    rule.on_node_with_tag("kodekler").assert_text_equals(&["audio/eac3,audio/vnd.dts!"]);
    rule.on_node_with_tag("süre").assert_text_equals(&["00:00 / 01:05"]);
    rule.on_node_with_tag("şimdi").assert_text_equals(&["0: Bir"]);
    // Tracks as buttons: French (DTS, no decoder) does nothing; English chosen again.
    rule.on_node_with_text("fr").perform_click();
    assert_ne!(a.commands().last().map(String::as_str), Some("select:a:1"));
    rule.on_node_with_text("en").perform_click();
    assert_eq!(a.commands().last().map(String::as_str), Some("select:a:0"));
    // Pause and play.
    rule.on_node_with_tag("oynat").perform_click();
    assert_eq!(a.commands().last().map(String::as_str), Some("pause"));
    rule.on_node_with_tag("oynat").perform_click();
    assert_eq!(a.commands().last().map(String::as_str), Some("play"));
    // Repeat all, shuffle.
    rule.on_node_with_tag("tekrar").perform_click();
    rule.on_node_with_tag("karıştır").perform_click();
    rule.on_node_with_tag("kip").assert_text_equals(&["tekrar=ALL karışık=true"]);
    rule.on_node_with_tag("karıştır").perform_click();
    // Next: the second item, its headers with it.
    rule.on_node_with_tag("sonraki").perform_click();
    let b = engine.last();
    assert_eq!(b.uri(), "https://example.org/b.mp4");
    assert_eq!(b.headers().get("Authorization").map(String::as_str), Some("Bearer x"));
    b.ready(10_000, 640, 360);
    rule.wait_for_idle();
    rule.on_node_with_tag("şimdi").assert_text_equals(&["1: -"]);
    // The subtitle track the app offers.
    rule.on_node_with_text("Türkçe").perform_click();
    // An error said by its kind.
    b.listener().on_error(SessionErrorKind::Network, "bağlantı koptu");
    rule.wait_for_idle();
    rule.on_node_with_tag("hata").assert_text_equals(&["Ağ: bağlantı koptu"]);
    drop(rule);
    set_playback_engine_factory(None);
}

fn main() {
    common::run(&[("video_player_as_nucleus_writes_it", video_player_as_nucleus_writes_it)]);
}
