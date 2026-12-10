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
