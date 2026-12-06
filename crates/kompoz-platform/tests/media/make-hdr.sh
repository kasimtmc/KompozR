#!/usr/bin/env bash
# (stage 17 V7) The HDR fixtures, made with the local FFmpeg (nothing downloaded): 1 s at 10 fps of 128 x 96, four
# flat quadrants of exact 10-bit Y'CbCr codes (lossless where the codec has it), tagged as their transfer says:
#
#   hdr10.mp4   HEVC Main 10, BT.2020 / PQ, mastering display (P3-D65 primaries in BT.2020, 1000 / 0.0001 cd/m²),
#               MaxCLL 1000, MaxFALL 400: grays of 100, 203 and 1000 cd/m² (Y' 509, 573, 723) and a BT.709 color
#               (0.9, 0.4, 0.2) x 400 cd/m² written in BT.2020 (Y'CbCr 567, 477, 537) at the bottom right;
#   hlg.mp4     HEVC Main 10, BT.2020 / HLG: grays of signal 0.25, 0.5, 0.75 (Y' 283, 502, 721) and the BT.709 scene
#               color (0.5, 0.2, 0.1) in BT.2020 (706, 438, 566);
#   vp9-hdr10.webm   VP9 profile 2 (10 bits), the hdr10 picture;
#   av1-hdr10.mkv    AV1 (10 bits), the hdr10 picture.
#
# The codes are what tests/media_common's HDR checks expect (worked out there from ST 2084, ARIB STD-B67 and BT.2020's
# matrix). Run from this folder.
set -euo pipefail
cd "$(dirname "$0")"

quadrants() { # luma top-left top-right bottom-left bottom-right, the bottom right's Cb and Cr, then the transfer
  # (The frames tagged as what they are, so that FFmpeg converts nothing on the way to the encoder.)
  echo "nullsrc=s=128x96:r=10:d=1,format=yuv420p10le,geq=lum='if(lt(Y,48),if(lt(X,64),$1,$2),if(lt(X,64),$3,$4))':cb='if(gte(X,32)*gte(Y,24),$5,512)':cr='if(gte(X,32)*gte(Y,24),$6,512)',setparams=color_primaries=bt2020:color_trc=$7:colorspace=bt2020nc:range=tv"
}

tags_pq=(-color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc -color_range tv)
tags_hlg=(-color_primaries bt2020 -color_trc arib-std-b67 -colorspace bt2020nc -color_range tv)

ffmpeg -y -v error -f lavfi -i "$(quadrants 509 573 723 567 477 537 smpte2084)" -c:v libx265 -pix_fmt yuv420p10le \
  -x265-params "log-level=error:lossless=1:keyint=5:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:hdr10=1:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,1):max-cll=1000,400" \
  -tag:v hvc1 "${tags_pq[@]}" -movflags +faststart hdr10.mp4

ffmpeg -y -v error -f lavfi -i "$(quadrants 283 502 721 706 438 566 arib-std-b67)" -c:v libx265 -pix_fmt yuv420p10le \
  -x265-params "log-level=error:lossless=1:keyint=5:colorprim=bt2020:transfer=arib-std-b67:colormatrix=bt2020nc" \
  -tag:v hvc1 "${tags_hlg[@]}" -movflags +faststart hlg.mp4

ffmpeg -y -v error -f lavfi -i "$(quadrants 509 573 723 567 477 537 smpte2084)" -c:v libvpx-vp9 -profile:v 2 -pix_fmt yuv420p10le \
  -lossless 1 -g 5 "${tags_pq[@]}" vp9-hdr10.webm

ffmpeg -y -v error -f lavfi -i "$(quadrants 509 573 723 567 477 537 smpte2084)" -c:v libaom-av1 -pix_fmt yuv420p10le \
  -lossless 1 -cpu-used 8 -g 5 "${tags_pq[@]}" av1-hdr10.mkv

ls -l hdr10.mp4 hlg.mp4 vp9-hdr10.webm av1-hdr10.mkv
