#!/usr/bin/env bash
# The adaptive stream fixtures (stage 17 V6a): HLS, MPEG-DASH and Smooth Streaming of ../clip.mp4 (3 s, H.264
# 320x240 30 fps, AAC English and French, Turkish subtitles), made with the local ffmpeg; committed, so that the tests
# need no ffmpeg. Run from anywhere: `bash crates/libs/kompoz-media/tests/media/streams/make.sh`.
#
# - one set of fragmented MP4 segments (1 s each: a key frame every 30 frames) per rendition: video in two variants
#   (v240: 320x240, v120: 160x120), audio in two languages (a-en, a-fr), each with its init segment;
# - hls-master.m3u8 (handwritten): both variants, both audio renditions, WebVTT subtitles (subs-tr.vtt, one 3 s
#   segment); each rendition's media playlist made by ffmpeg;
# - hls-ts.m3u8: a muxed transport stream (H.264 + AAC) playlist, what KompozR's web player remuxes;
# - dash.mpd (handwritten): the same segments by a SegmentTemplate ($Number$), the subtitles as a WebVTT file, and an
#   EventStream of three events;
# - dash-sidx.mp4 + dash-sidx.mpd: one file (video) with a segment index (SegmentBase);
# - smooth.ism/: ffmpeg's Smooth Streaming muxer (fragments of 1 s).
# Nucleus's own fixture manifests (nucleus/) are copied from its sources (MIT) for the parsers' tests.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
clip="$here/../clip.mp4"
out="$here"
cd "$out"
rm -f v240* v120* a-en* a-fr* ts-* hls-ts.m3u8 dash-sidx.mp4
rm -rf smooth.ism
common=(-hide_banner -loglevel error -y -fflags +bitexact -i "$clip" -map_metadata -1)
x264=(-c:v libx264 -preset veryfast -profile:v baseline -g 30 -keyint_min 30 -sc_threshold 0 -x264-params threads=1 -flags +bitexact)
hls=(-f hls -hls_time 1 -hls_playlist_type vod -hls_segment_type fmp4 -hls_flags independent_segments)

ffmpeg "${common[@]}" -map 0:v "${x264[@]}" -b:v 250k -an "${hls[@]}" \
    -hls_fmp4_init_filename v240-init.mp4 -hls_segment_filename 'v240-%d.m4s' v240.m3u8
ffmpeg "${common[@]}" -map 0:v "${x264[@]}" -vf scale=160:120 -b:v 80k -an "${hls[@]}" \
    -hls_fmp4_init_filename v120-init.mp4 -hls_segment_filename 'v120-%d.m4s' v120.m3u8
for lang in en:0 fr:1; do
    name="a-${lang%%:*}"
    ffmpeg "${common[@]}" -map "0:a:${lang##*:}" -c:a aac -b:a 64k -ac 2 -ar 48000 -vn "${hls[@]}" \
        -hls_fmp4_init_filename "$name-init.mp4" -hls_segment_filename "$name-%d.m4s" "$name.m3u8"
done
ffmpeg "${common[@]}" -map 0:v -map 0:a:0 "${x264[@]}" -b:v 250k -c:a aac -b:a 64k -ac 2 -ar 48000 \
    -f hls -hls_time 1 -hls_playlist_type vod -hls_segment_type mpegts -hls_segment_filename 'ts-%d.ts' hls-ts.m3u8
ffmpeg "${common[@]}" -map 0:v "${x264[@]}" -b:v 250k -an \
    -f mp4 -movflags +frag_keyframe+empty_moov+default_base_moof+global_sidx -frag_duration 1000000 dash-sidx.mp4
mkdir -p smooth.ism
ffmpeg "${common[@]}" -map 0:v -map 0:a:0 "${x264[@]}" -b:v 250k -c:a aac -b:a 64k -ac 2 -ar 48000 \
    -min_frag_duration 1000000 -f smoothstreaming smooth.ism
# ffmpeg's manifest gives its first chunks no time (0) while it names their fragments by their real start: the
# first video chunk gets its `t` (the audio's starts at 0), and its FragmentInfo files (its own) go.
first_video="$(ls 'smooth.ism/QualityLevels(250000)' | sed -n 's/^Fragments(video=\([0-9]*\))$/\1/p' | sort -n | head -1)"
sed -i "0,/<c n=\"0\"/s//<c n=\"0\" t=\"$first_video\"/" smooth.ism/Manifest
rm -f smooth.ism/QualityLevels*/FragmentInfo*

# The subtitles (Turkish, from ../clip.mkv's SubRip) as WebVTT, one segment.
ffmpeg -hide_banner -loglevel error -y -i "$here/../clip.mkv" -map 0:s:0 -f webvtt subs-tr.vtt
cat > subs-tr.m3u8 <<'M3U8'
#EXTM3U
#EXT-X-VERSION:3
#EXT-X-TARGETDURATION:3
#EXT-X-MEDIA-SEQUENCE:0
#EXT-X-PLAYLIST-TYPE:VOD
#EXTINF:3.000,
subs-tr.vtt
#EXT-X-ENDLIST
M3U8
cat > hls-master.m3u8 <<'M3U8'
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",NAME="English",LANGUAGE="en",DEFAULT=YES,AUTOSELECT=YES,CHANNELS="2",URI="a-en.m3u8"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",NAME="Français",LANGUAGE="fr",DEFAULT=NO,AUTOSELECT=YES,CHANNELS="2",URI="a-fr.m3u8"
#EXT-X-MEDIA:TYPE=SUBTITLES,GROUP-ID="subs",NAME="Türkçe",LANGUAGE="tr",DEFAULT=NO,AUTOSELECT=NO,FORCED=NO,URI="subs-tr.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=180000,AVERAGE-BANDWIDTH=150000,RESOLUTION=160x120,FRAME-RATE=30.000,CODECS="avc1.42c00b,mp4a.40.2",AUDIO="aud",SUBTITLES="subs"
v120.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=400000,AVERAGE-BANDWIDTH=320000,RESOLUTION=320x240,FRAME-RATE=30.000,CODECS="avc1.42c00d,mp4a.40.2",AUDIO="aud",SUBTITLES="subs"
v240.m3u8
M3U8
# The DASH of the same segments: video by $Number$ (1 s each), audio by its timeline (1024-sample frames: 47 a
# segment, then the last one), subtitles as one WebVTT file, three events.
cat > dash.mpd <<'MPD'
<?xml version="1.0" encoding="UTF-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" profiles="urn:mpeg:dash:profile:isoff-live:2011" type="static" mediaPresentationDuration="PT3S" minBufferTime="PT1S">
  <Period id="0" start="PT0S">
    <EventStream schemeIdUri="urn:kompozr:test" value="marker" timescale="1000">
      <Event presentationTime="500" duration="300" id="1">bir</Event>
      <Event presentationTime="1500" duration="300" id="2">iki</Event>
      <Event presentationTime="2500" duration="300" id="3">üç</Event>
    </EventStream>
    <AdaptationSet id="0" contentType="video" mimeType="video/mp4" segmentAlignment="true" startWithSAP="1" frameRate="30">
      <SegmentTemplate media="$RepresentationID$-$Number$.m4s" initialization="$RepresentationID$-init.mp4" timescale="1000" duration="1000" startNumber="0"/>
      <Representation id="v120" codecs="avc1.42c00b" width="160" height="120" bandwidth="180000"/>
      <Representation id="v240" codecs="avc1.42c00d" width="320" height="240" bandwidth="400000"/>
    </AdaptationSet>
    <AdaptationSet id="1" contentType="audio" mimeType="audio/mp4" lang="en" segmentAlignment="true">
      <Role schemeIdUri="urn:mpeg:dash:role:2011" value="main"/>
      <Label>English</Label>
      <SegmentTemplate media="$RepresentationID$-$Number$.m4s" initialization="$RepresentationID$-init.mp4" timescale="48000" startNumber="0">
        <SegmentTimeline><S t="0" d="48128" r="2"/><S d="1024"/></SegmentTimeline>
      </SegmentTemplate>
      <Representation id="a-en" codecs="mp4a.40.2" audioSamplingRate="48000" bandwidth="64000"/>
    </AdaptationSet>
    <AdaptationSet id="2" contentType="audio" mimeType="audio/mp4" lang="fr" segmentAlignment="true">
      <Role schemeIdUri="urn:mpeg:dash:role:2011" value="alternate"/>
      <Label>Français</Label>
      <SegmentTemplate media="$RepresentationID$-$Number$.m4s" initialization="$RepresentationID$-init.mp4" timescale="48000" startNumber="0">
        <SegmentTimeline><S t="0" d="48128" r="2"/><S d="1024"/></SegmentTimeline>
      </SegmentTemplate>
      <Representation id="a-fr" codecs="mp4a.40.2" audioSamplingRate="48000" bandwidth="64000"/>
    </AdaptationSet>
    <AdaptationSet id="3" contentType="text" mimeType="text/vtt" lang="tr">
      <Label>Türkçe</Label>
      <Representation id="subs-tr" bandwidth="256"><BaseURL>subs-tr.vtt</BaseURL></Representation>
    </AdaptationSet>
  </Period>
</MPD>
MPD
# One file with its segment index (SegmentBase; video only: ffmpeg's sidx of a second track gives the first a wrong
# first_offset): its init before the sidx, the index's own range.
sidx="$(python3 -c "
import struct
d = open('dash-sidx.mp4', 'rb').read()
i = d.find(b'sidx') - 4
print(i, i + struct.unpack('>I', d[i:i + 4])[0] - 1)
")"
cat > dash-sidx.mpd <<MPD
<?xml version="1.0" encoding="UTF-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" profiles="urn:mpeg:dash:profile:isoff-on-demand:2011" type="static" mediaPresentationDuration="PT3S" minBufferTime="PT1S">
  <Period id="0">
    <AdaptationSet id="0" contentType="video" mimeType="video/mp4">
      <Representation id="video" codecs="avc1.42c00d" width="320" height="240" bandwidth="400000">
        <BaseURL>dash-sidx.mp4</BaseURL>
        <SegmentBase indexRange="${sidx% *}-${sidx#* }" timescale="1000"><Initialization range="0-$((${sidx% *} - 1))"/></SegmentBase>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>
MPD
# The picture-shape fixtures (an anamorphic clip, variants of three shapes).
bash "$here/make-aspect.sh"
echo "made in $out"
