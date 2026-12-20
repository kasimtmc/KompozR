#!/usr/bin/env bash
# The picture-shape fixtures (stage 17 V6d), made with the local ffmpeg; committed, so that the tests need no ffmpeg.
# Each picture is one colour edge to edge, so that a check sees at once which one is shown and whether bars were
# put into it (its edges black) — its shape is the frame's size and pixels' aspect ratio. Run from anywhere:
# `bash crates/libs/kompoz-media/tests/media/streams/make-aspect.sh` (make.sh runs it too).
#
# - ../anamorphic.mp4: 1 s of blue stored 240 x 180, its pixels 4:3 wide (H.264's sample aspect ratio): shown
#   320 x 180 (16:9), never 4:3;
# - three video variants of 6 s (10 fps, a key frame each 1 s segment), fragmented MP4, each its own colour and shape:
#   ar-a: blue, 240 x 180 of pixels 4:3 wide (anamorphic: shown 320 x 180, 16:9), 100 kb/s;
#   ar-s: green, 240 x 180 of square pixels (4:3), 200 kb/s;
#   ar-w: red, 320 x 180 of square pixels (16:9), 300 kb/s;
#   the lowest first, so that an engine adapting upwards goes through every shape;
# - ar.m3u8 (HLS master: RESOLUTION the shown size, as HLS says) and ar.mpd (DASH: width x height stored, `sar` the
#   pixels' shape), the three in one adaptation set.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here"
rm -f ar-* ar.m3u8 ar.mpd ../anamorphic.mp4
x264=(-c:v libx264 -preset veryfast -profile:v baseline -pix_fmt yuv420p -x264-params threads=1 -flags +bitexact)
common=(-hide_banner -loglevel error -y -fflags +bitexact)

ffmpeg "${common[@]}" -f lavfi -i color=c=0x2040e0:size=240x180:rate=10:duration=1 -vf setsar=4/3 "${x264[@]}" \
    -g 10 -map_metadata -1 -movflags +faststart ../anamorphic.mp4

variant() { # name colour size sar bitrate
    ffmpeg "${common[@]}" -f lavfi -i "color=c=$2:size=$3:rate=10:duration=6" -vf "setsar=$4" "${x264[@]}" \
        -g 10 -keyint_min 10 -sc_threshold 0 -b:v "$5" -an -map_metadata -1 \
        -f hls -hls_time 1 -hls_playlist_type vod -hls_segment_type fmp4 -hls_flags independent_segments \
        -hls_fmp4_init_filename "$1-init.mp4" -hls_segment_filename "$1-%d.m4s" "$1.m3u8"
}
variant ar-a 0x2040e0 240x180 4/3 100k
variant ar-s 0x20b020 240x180 1 200k
variant ar-w 0xd02020 320x180 1 300k

cat > ar.m3u8 <<'M3U8'
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-STREAM-INF:BANDWIDTH=120000,AVERAGE-BANDWIDTH=100000,RESOLUTION=320x180,FRAME-RATE=10.000,CODECS="avc1.42c00c"
ar-a.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=240000,AVERAGE-BANDWIDTH=200000,RESOLUTION=240x180,FRAME-RATE=10.000,CODECS="avc1.42c00d"
ar-s.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=360000,AVERAGE-BANDWIDTH=300000,RESOLUTION=320x180,FRAME-RATE=10.000,CODECS="avc1.42c00d"
ar-w.m3u8
M3U8
cat > ar.mpd <<'MPD'
<?xml version="1.0" encoding="UTF-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" profiles="urn:mpeg:dash:profile:isoff-live:2011" type="static" mediaPresentationDuration="PT6S" minBufferTime="PT1S">
  <Period id="0" start="PT0S">
    <AdaptationSet id="0" contentType="video" mimeType="video/mp4" segmentAlignment="true" startWithSAP="1" frameRate="10">
      <SegmentTemplate media="$RepresentationID$-$Number$.m4s" initialization="$RepresentationID$-init.mp4" timescale="1000" duration="1000" startNumber="0"/>
      <Representation id="ar-a" codecs="avc1.42c00c" width="240" height="180" sar="4:3" bandwidth="120000"/>
      <Representation id="ar-s" codecs="avc1.42c00d" width="240" height="180" sar="1:1" bandwidth="240000"/>
      <Representation id="ar-w" codecs="avc1.42c00d" width="320" height="180" sar="1:1" bandwidth="360000"/>
    </AdaptationSet>
  </Period>
</MPD>
MPD
echo "made in $here"
