#!/usr/bin/env bash
# (stage 19) The fixtures of probe_media's readers of the containers it reads besides MP4, Matroska and MPEG-TS, made
# with the local FFmpeg (nothing downloaded): 64 x 48 at 10 fps, 1.5 s of picture; a 440 Hz tone of 1.5 s.
#
#   avi.avi     AVI: MPEG-4 part 2 (FMP4) with MP3 sound
#   ps.mpg      MPEG program stream: MPEG-2 video with MPEG-1 layer II sound
#   flv.flv     FLV: Sorenson H.263 with MP3 sound (its onMetaData says how long it lasts)
#   asf.wmv     ASF: WMV2 with WMA2 sound
#   tone.flac   FLAC, tone.mp3 MP3 (with its Xing header), tone.wav WAV: sound alone
#
# Run from this folder.
set -euo pipefail
cd "$(dirname "$0")"
pic="testsrc2=s=64x48:r=10:d=1.5,format=yuv420p"
tone="sine=f=440:d=1.5:r=44100"
ffmpeg -v error -y -f lavfi -i "$pic" -f lavfi -i "$tone" -c:v mpeg4 -vtag FMP4 -q:v 20 -c:a libmp3lame -b:a 32k -ac 1 \
  avi.avi
ffmpeg -v error -y -f lavfi -i "$pic" -f lavfi -i "$tone" -c:v mpeg2video -q:v 20 -c:a mp2 -b:a 64k -ac 1 -f vob ps.mpg
ffmpeg -v error -y -f lavfi -i "$pic" -f lavfi -i "$tone" -c:v flv1 -q:v 20 -c:a libmp3lame -b:a 32k -ac 1 -ar 44100 \
  flv.flv
ffmpeg -v error -y -f lavfi -i "$pic" -f lavfi -i "$tone" -c:v wmv2 -q:v 20 -c:a wmav2 -b:a 32k -ac 1 asf.wmv
ffmpeg -v error -y -f lavfi -i "$tone" -c:a flac tone.flac
ffmpeg -v error -y -f lavfi -i "$tone" -c:a libmp3lame -b:a 32k -ac 1 tone.mp3
ffmpeg -v error -y -f lavfi -i "$tone" -c:a pcm_s16le -ac 1 -ar 8000 tone.wav
