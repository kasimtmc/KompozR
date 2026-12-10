#!/usr/bin/env bash
# (stage 18) The fixtures of the web's check of KompozR's video decoders (`cargo xtask web media-check --software`),
# made with the local FFmpeg (nothing downloaded): 160 x 96, 10 fps, 2 s, a key frame every 10 frames; white,
# yellow, green and red bars on the top half, and at the foot (rows 64 to 87) a white bar 8 x (n + 1) pixels wide on
# frame n (a picture tells its frame's number: exact seeks and key-frame seeks checked by it).
#
#   sw-vp9.webm    VP9 (libvpx-vp9), no sound
#   sw-vp8.webm    VP8 (libvpx), no sound
#   sw-av1.mkv     AV1 (libaom) in Matroska (its av1C record as CodecPrivate), no sound
#   sw-theora.ogv  Theora with a 440 Hz Vorbis tone, in Ogg (Chrome plays neither the picture nor, since, the file)
#   sw-sound.ogg   (stage 18) the 440 Hz Vorbis tone alone, 2 s: a sound-only file KompozR plays itself
#
# Run from this folder.
set -euo pipefail
cd "$(dirname "$0")"
pic="color=c=black:s=160x96:r=10:d=2,drawbox=x=0:y=0:w=40:h=48:c=white:t=fill,drawbox=x=40:y=0:w=40:h=48:c=yellow:t=fill,drawbox=x=80:y=0:w=40:h=48:c=lime:t=fill,drawbox=x=120:y=0:w=40:h=48:c=red:t=fill,format=yuv420p,geq=lum='if(between(Y\,64\,87)*lt(X\,8*(N+1))\,235\,p(X\,Y))':cb='p(X\,Y)':cr='p(X\,Y)'"
ffmpeg -v error -y -f lavfi -i "$pic" -c:v libvpx-vp9 -g 10 -b:v 200k -deadline realtime -cpu-used 8 sw-vp9.webm
ffmpeg -v error -y -f lavfi -i "$pic" -c:v libvpx -g 10 -b:v 200k sw-vp8.webm
ffmpeg -v error -y -f lavfi -i "$pic" -c:v libaom-av1 -g 10 -cpu-used 8 -crf 30 sw-av1.mkv
ffmpeg -v error -y -f lavfi -i "$pic" -f lavfi -i "sine=f=440:d=2:r=48000" -c:v libtheora -g 10 -q:v 7 \
  -c:a libvorbis -q:a 0 sw-theora.ogv
ffmpeg -v error -y -f lavfi -i "sine=f=440:d=2:r=48000" -c:a libvorbis -q:a 0 sw-sound.ogg

# (stage 18) The adaptive streams of the same pictures KompozR decodes on the web (streams/sw-*): fragmented MP4
# segments of 1 s (key frames every 10), a 440 Hz AAC rendition of their own.
#   streams/sw-hls.m3u8   HLS: a VP9 variant (sw-vp9.m3u8) with its audio (sw-a.m3u8)
#   streams/sw-dash.mpd   DASH: an AV1 representation (sw-av1-*) with the same audio
cd streams
rm -f sw-vp9* sw-av1* sw-a-* sw-a.m3u8
hls=(-f hls -hls_time 1 -hls_playlist_type vod -hls_segment_type fmp4 -hls_flags independent_segments)
ffmpeg -v error -y -f lavfi -i "$pic" -c:v libvpx-vp9 -g 10 -b:v 200k -deadline realtime -cpu-used 8 "${hls[@]}" \
  -hls_fmp4_init_filename sw-vp9-init.mp4 -hls_segment_filename 'sw-vp9-%d.m4s' sw-vp9.m3u8
ffmpeg -v error -y -f lavfi -i "$pic" -c:v libaom-av1 -g 10 -cpu-used 8 -crf 30 "${hls[@]}" \
  -hls_fmp4_init_filename sw-av1-init.mp4 -hls_segment_filename 'sw-av1-%d.m4s' sw-av1.m3u8
rm -f sw-av1.m3u8
ffmpeg -v error -y -f lavfi -i "sine=f=440:d=2:r=48000" -c:a aac -b:a 48k -ac 2 "${hls[@]}" \
  -hls_fmp4_init_filename sw-a-init.mp4 -hls_segment_filename 'sw-a-%d.m4s' sw-a.m3u8
cat > sw-hls.m3u8 <<'M3U8'
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="aud",NAME="Tone",LANGUAGE="en",DEFAULT=YES,AUTOSELECT=YES,CHANNELS="2",URI="sw-a.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=250000,RESOLUTION=160x96,FRAME-RATE=10.000,CODECS="vp09.00.10.08,mp4a.40.2",AUDIO="aud"
sw-vp9.m3u8
M3U8
cat > sw-dash.mpd <<'MPD'
<?xml version="1.0" encoding="UTF-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" profiles="urn:mpeg:dash:profile:isoff-live:2011" type="static" mediaPresentationDuration="PT2S" minBufferTime="PT1S">
  <Period id="0" start="PT0S">
    <AdaptationSet id="0" contentType="video" mimeType="video/mp4" segmentAlignment="true" startWithSAP="1" frameRate="10">
      <SegmentTemplate media="$RepresentationID$-$Number$.m4s" initialization="$RepresentationID$-init.mp4" timescale="1000" duration="1000" startNumber="0"/>
      <Representation id="sw-av1" codecs="av01.0.00M.08" width="160" height="96" bandwidth="200000"/>
    </AdaptationSet>
    <AdaptationSet id="1" contentType="audio" mimeType="audio/mp4" lang="en" segmentAlignment="true">
      <SegmentTemplate media="sw-a-$Number$.m4s" initialization="sw-a-init.mp4" timescale="1000" duration="1000" startNumber="0"/>
      <Representation id="sw-a" codecs="mp4a.40.2" audioSamplingRate="48000" bandwidth="48000"/>
    </AdaptationSet>
  </Period>
</MPD>
MPD
