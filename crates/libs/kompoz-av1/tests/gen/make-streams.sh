#!/usr/bin/env bash
# Makes tests/data/kompoz: small AV1 streams of FFmpeg's synthetic test pictures, encoded by libaom, SVT-AV1 and
# rav1e, and tests/data/kompoz.tsv: each one's MD5 as FFmpeg's libdav1d decodes it (every frame's visible rows,
# planes in order, samples little-endian: dav1d's `--verify` MD5). The streams are KompozR's own (made from
# synthetic pictures); rerun this to remake them (an encoder's other version makes other streams, and other MD5s).
#
#   bash crates/libs/kompoz-av1/tests/gen/make-streams.sh [frames] [size]
#   (defaults: 8 frames; sizes as each stream says)
set -euo pipefail

out="$(cd "$(dirname "$0")/../data" && pwd)"
frames="${1:-8}"
mkdir -p "$out/kompoz"
tsv="$out/kompoz.tsv"
echo "# path	md5	film_grain	operating_point	all_layers	decode_frame_type	limit	(made by tests/gen/make-streams.sh)" > "$tsv"

src() { # size, pixel format: a moving test picture with some noise (for the film grain's estimate)
    echo "testsrc2=size=$1:rate=24,noise=alls=12:allf=t,format=$2"
}

# name, size, pixel format, film grain applied when decoding (0/1), container (ivf/obu), encoder arguments...
make() {
    local name="$1" size="$2" fmt="$3" grain="$4" ext="$5"
    shift 5
    local file="kompoz/$name.$ext"
    local muxer="ivf"
    [ "$ext" = obu ] && muxer="obu"
    ffmpeg -hide_banner -loglevel error -y -f lavfi -i "$(src "$size" "$fmt")" -frames:v "$frames" "$@" \
        -f "$muxer" "$out/$file"
    local md5
    md5="$(ffmpeg -hide_banner -loglevel error -c:v libdav1d -i "$out/$file" -noautoscale -f rawvideo - | md5sum | cut -d' ' -f1)"
    printf '%s\t%s\t%s\t0\t0\tall\t0\n' "$file" "$md5" "$grain" >> "$tsv"
    echo "$file $(stat -c %s "$out/$file") bytes $md5"
}

# name, size, pixel format, extension, aomenc arguments...: the same, encoded by aomenc (libaom's own tool)
make_aomenc() {
    local name="$1" size="$2" fmt="$3" ext="$4"
    shift 4
    local file="kompoz/$name.$ext"
    local demuxer=()
    for a in "$@"; do [ "$a" = --annexb=1 ] && demuxer=(-f av1); done
    ffmpeg -hide_banner -loglevel error -y -f lavfi -i "$(src "$size" "$fmt")" -frames:v "$frames" \
        -f yuv4mpegpipe -strict -1 - |
        aomenc --quiet --passes=1 --cpu-used=8 --end-usage=q --cq-level=40 --kf-max-dist=4 "$@" -o "$out/$file" -
    local md5
    md5="$(ffmpeg -hide_banner -loglevel error "${demuxer[@]}" -c:v libdav1d -i "$out/$file" -noautoscale \
        -f rawvideo - | md5sum | cut -d' ' -f1)"
    printf '%s\t%s\t0\t0\t0\tall\t0\n' "$file" "$md5" >> "$tsv"
    echo "$file $(stat -c %s "$out/$file") bytes $md5"
}

aom=(-c:v libaom-av1 -cpu-used 8 -crf 40 -g 4)
# libaom: every bit depth and subsampling.
make aom-8bit-420-odd 97x61 yuv420p 0 ivf "${aom[@]}"
make aom-10bit-420 128x72 yuv420p10le 0 ivf "${aom[@]}"
make aom-12bit-420 128x72 yuv420p12le 0 ivf "${aom[@]}"
make aom-8bit-422 128x72 yuv422p 0 ivf "${aom[@]}"
make aom-10bit-422-odd 99x67 yuv422p10le 0 ivf "${aom[@]}"
make aom-12bit-422 128x72 yuv422p12le 0 ivf "${aom[@]}"
make aom-8bit-444 128x72 yuv444p 0 ivf "${aom[@]}"
make aom-10bit-444 128x72 yuv444p10le 0 ivf "${aom[@]}"
make aom-12bit-444-odd 101x59 yuv444p12le 0 ivf "${aom[@]}"
make aom-8bit-mono 128x72 gray 0 ivf "${aom[@]}"
make aom-10bit-mono-odd 95x63 gray10le 0 ivf "${aom[@]}"
make aom-12bit-mono 128x72 gray12le 0 ivf "${aom[@]}"
# Tiles (2x2, and 4 columns), and film grain (libaom's estimate makes none for 4:2:2, and for monochrome a
# stream FFmpeg's own parser refuses).
make aom-8bit-tiles 640x360 yuv420p 0 ivf "${aom[@]}" -tiles 2x2
make aom-10bit-tiles 1024x128 yuv420p10le 0 obu "${aom[@]}" -tile-columns 2
make aom-8bit-grain 160x90 yuv420p 1 ivf "${aom[@]}" -denoise-noise-level 30
make aom-10bit-grain 160x90 yuv420p10le 1 ivf "${aom[@]}" -denoise-noise-level 30
make aom-12bit-444-grain 160x90 yuv444p12le 1 ivf "${aom[@]}" -denoise-noise-level 30
# (aomenc itself for the frame sizes changing as the stream goes, which FFmpeg's libaom-av1 doesn't offer.)
make_aomenc aom-8bit-resize 192x108 yuv420p ivf --ivf --resize-mode=2
make_aomenc aom-10bit-superres 192x108 yuv420p10le ivf --ivf --superres-mode=2 --bit-depth=10 --input-bit-depth=10
make_aomenc aom-8bit-resize-superres 200x112 yuv420p obu --obu --resize-mode=2 --superres-mode=2
# Annex B (length-prefixed OBUs).
make_aomenc aom-10bit-annexb 128x72 yuv420p10le obu --obu --annexb=1 --bit-depth=10 --input-bit-depth=10
# SVT-AV1 (8 and 10 bits, 4:2:0), with film grain too.
svt=(-c:v libsvtav1 -preset 12 -crf 45 -g 4)
make svt-8bit 128x72 yuv420p 0 ivf "${svt[@]}"
make svt-10bit-odd 131x75 yuv420p10le 0 obu "${svt[@]}"
make svt-10bit-grain 192x108 yuv420p10le 1 ivf "${svt[@]}" -svtav1-params film-grain=8
# HDR10: BT.2020, PQ, full range, mastering display and content light levels (tests/conformance.rs checks them).
make svt-10bit-hdr10 128x72 yuv420p10le 0 ivf "${svt[@]}" -svtav1-params \
    "color-primaries=bt2020:transfer-characteristics=smpte2084:matrix-coefficients=bt2020-ncl:color-range=full:mastering-display=G(0.17,0.797)B(0.131,0.046)R(0.708,0.292)WP(0.3127,0.329)L(1000,0.0001):content-light=1000,400"
# rav1e: 4:2:0 to 4:4:4, 8 to 12 bits, tiles.
rav1e=(-c:v librav1e -speed 10 -qp 200 -g 4)
make rav1e-8bit 128x72 yuv420p 0 obu "${rav1e[@]}"
make rav1e-10bit-422 128x72 yuv422p10le 0 ivf "${rav1e[@]}"
make rav1e-12bit-444-odd 97x61 yuv444p12le 0 ivf "${rav1e[@]}"
make rav1e-8bit-tiles 512x256 yuv420p 0 ivf "${rav1e[@]}" -tiles 4
