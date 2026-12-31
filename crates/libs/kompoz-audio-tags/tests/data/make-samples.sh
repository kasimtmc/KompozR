#!/usr/bin/env bash
# (stage 20) kompoz-audio-tags' samples, made with the local FFmpeg (nothing downloaded): a 440 Hz tone of 0.3 s,
# 8 kHz mono (Opus: 48 kHz), tagged as each format's usual writer tags it, Turkish text in its fields, an 8 x 8
# picture as its cover where the format has one.
#
#   tone.flac        Vorbis comments, a PICTURE block (PNG), FFmpeg's padding
#   tone-v23.mp3     ID3v2.3 (UTF-16 text), an APIC frame (JPEG), ID3v1.1
#   tone-v24.mp3     ID3v2.4 (UTF-8 text), no ID3v1
#   tone.m4a         AAC, iTunes' ilst items, a covr (PNG), moov after mdat
#   tone-fast.m4a    ALAC, the same items, moov before mdat (faststart)
#   tone.ogg         Vorbis, its comment header
#   tone.opus        Opus, its OpusTags
#   tone.wav         a LIST INFO chunk
#   tone.aiff        an ID3 chunk (ID3v2.4)
#   tone.wv          (stage 21) WavPack, APEv2 at its end
#   tone.caf         (stage 21) PCM, an info chunk
#
# Run from this folder.
set -euo pipefail
cd "$(dirname "$0")"
tone=(-f lavfi -i "sine=f=440:d=0.3:r=8000")
meta=(-metadata "title=Şarkı Türkçe" -metadata "artist=Işıl Ğüneş" -metadata "album=Çağ" -metadata "album_artist=Öykü"
  -metadata "track=3/12" -metadata "disc=1/2" -metadata "date=1987" -metadata "genre=Türk Sanat Müziği"
  -metadata "comment=İyi dinlemeler" -metadata "composer=Ümit")
ffmpeg -v error -y -f lavfi -i "color=c=red:s=8x8" -frames:v 1 cover.png
ffmpeg -v error -y -f lavfi -i "color=c=blue:s=8x8" -frames:v 1 -q:v 10 cover.jpg
pic=(-map 0 -map 1 -c:v copy -disposition:v attached_pic -metadata:s:v "title=Ön kapak" -metadata:s:v "comment=Cover (front)")

ffmpeg -v error -y "${tone[@]}" -i cover.png "${pic[@]}" -c:a flac "${meta[@]}" -metadata REPLAYGAIN_TRACK_GAIN="-6.48 dB" \
  -metadata REPLAYGAIN_TRACK_PEAK=0.988547 tone.flac
ffmpeg -v error -y "${tone[@]}" -i cover.jpg "${pic[@]}" -c:a libmp3lame -b:a 8k "${meta[@]}" -id3v2_version 3 \
  -write_id3v1 1 tone-v23.mp3
ffmpeg -v error -y "${tone[@]}" -c:a libmp3lame -b:a 8k "${meta[@]}" -id3v2_version 4 tone-v24.mp3
ffmpeg -v error -y "${tone[@]}" -i cover.png "${pic[@]}" -c:a aac -b:a 16k "${meta[@]}" tone.m4a
ffmpeg -v error -y "${tone[@]}" -c:a alac "${meta[@]}" -movflags +faststart tone-fast.m4a
ffmpeg -v error -y "${tone[@]}" -c:a libvorbis -q:a 0 "${meta[@]}" tone.ogg
ffmpeg -v error -y -f lavfi -i "sine=f=440:d=0.3:r=48000" -c:a libopus -b:a 8k "${meta[@]}" tone.opus
ffmpeg -v error -y "${tone[@]}" -c:a pcm_s16le "${meta[@]}" tone.wav
ffmpeg -v error -y "${tone[@]}" -c:a pcm_s16be "${meta[@]}" -write_id3v2 1 -id3v2_version 4 tone.aiff
ffmpeg -v error -y "${tone[@]}" -c:a wavpack "${meta[@]}" tone.wv
ffmpeg -v error -y "${tone[@]}" -c:a pcm_s16be "${meta[@]}" tone.caf
rm -f cover.png cover.jpg
