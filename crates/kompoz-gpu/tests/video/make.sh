#!/usr/bin/env bash
# The streams tests/gpu/software_video.rs decodes with KompozR's own decoders (kompoz-av1, kompoz-vpx,
# kompoz-theora) and draws, each with FFmpeg's own conversion of its first frame to R'G'B' to compare with:
#   <name>.ivf / <name>.ogv   one or two frames of a smooth picture, encoded by libaom, libvpx or libtheora
#   <name>.gbr16              frame 0 decoded by FFmpeg (libdav1d, its VP9 and Theora decoders: bit-exact with ours)
#                             and made R'G'B' by libswscale (bilinear, exact rounding, chroma at the stream's siting,
#                             the stream's matrix and range): planar G, B, R (FFmpeg's gbrp16le: 16 bits a sample,
#                             little-endian, top row first). (Not packed rgb48le: FFmpeg 9.1's libswscale gets that
#                             output wrong from vertically subsampled chroma.)
# Nothing is downloaded: FFmpeg with libaom, libvpx, libtheora and libdav1d, as installed. Run it from anywhere;
# it writes next to itself. The pictures are small (32 x 24, one odd-sized 33 x 25) to keep the repository light.
set -euo pipefail
cd "$(dirname "$0")"
ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }

# A smooth, colourful picture (no edges: chroma upsampling's filters agree on it), its colours made with the
# matrix and range the stream says.
picture() { # size
  echo "nullsrc=s=$1:r=25,geq=r='128+100*sin(X/6+Y/9+N)':g='128+90*cos(X/8-Y/5)':b='128+95*sin((X+2*Y)/10)',format=gbrp"
}

# name codec pix_fmt matrix range primaries transfer siting size [extra encoder options...]
#   siting: left (H.273's 0: MPEG-2's), topleft (2), center (Theora's, MPEG-1's)
make() {
  local name=$1 codec=$2 pix=$3 matrix=$4 range=$5 primaries=$6 transfer=$7 siting=$8 size=$9
  shift 9
  local ext=ivf enc dec
  case $codec in
    av1) enc=(-c:v libaom-av1 -cpu-used 8 -crf 20 -row-mt 0 -tiles 1x1); dec=(-c:v libdav1d) ;;
    vp9) enc=(-c:v libvpx-vp9 -deadline good -cpu-used 8 -crf 20 -b:v 0); dec=(-c:v vp9) ;;
    theora) enc=(-c:v libtheora -q:v 8); dec=(-c:v theora); ext=ogv ;;
  esac
  local loc=left
  [ "$siting" = topleft ] && loc=topleft
  [ "$siting" = center ] && loc=center
  # (libaom writes AV1's chroma_sample_position only when told it as its own parameter)
  if [ "$codec" = av1 ]; then
    case $siting in left) enc+=(-aom-params chroma-sample-position=vertical) ;;
      topleft) enc+=(-aom-params chroma-sample-position=colocated) ;; esac
  fi
  local scale="scale=out_color_matrix=$matrix:out_range=$range"
  [ "$matrix" = gbr ] && scale="scale"
  # (The frames tagged by setparams: the encoders take the frames' colour description, not -color_* options.)
  local tags="range=$range:color_primaries=$primaries:color_trc=$transfer:colorspace=$matrix:chroma_location=$loc"
  ff -f lavfi -i "$(picture "$size")" -frames:v 2 -vf "$scale,format=$pix,setparams=$tags" \
    -chroma_sample_location "$loc" "${enc[@]}" "$@" "$name.$ext"
  # Chroma's position for libswscale, in 1/256 of a luma sample from the first luma sample (0: with it), in each
  # direction the format subsamples (others: 0).
  local sub_x sub_y h=0 v=0
  case $pix in
    yuv420p*) sub_x=1; sub_y=1 ;; yuv422p*) sub_x=1; sub_y=0 ;; yuv440p*) sub_x=0; sub_y=1 ;; *) sub_x=0; sub_y=0 ;;
  esac
  if [ "$sub_x" = 1 ] && [ "$siting" = center ]; then h=128; fi
  if [ "$sub_y" = 1 ] && [ "$siting" != topleft ]; then v=128; fi
  local in_matrix=$matrix
  [ "$matrix" = bt2020nc ] && in_matrix=bt2020
  [ "$matrix" = smpte170m ] && in_matrix=bt601
  local convert="scale=in_color_matrix=$in_matrix:in_range=$range:in_h_chr_pos=$h:in_v_chr_pos=$v"
  [ "$matrix" = gbr ] && convert="scale=in_range=pc"
  # An odd size: libswscale stretches the chroma plane (rounded up) over luma's, where chroma sample k is at luma
  # 2k (H.273; what the renderer does): converted padded to even (chroma as it is, luma's last column and row
  # repeated), then cropped back. (8-bit 4:2:0 only.)
  local w=${size%x*} h=${size#*x}
  local flags="flags=bilinear+accurate_rnd+full_chroma_int+full_chroma_inp+bitexact"
  if [ $((w % 2)) = 1 ] || [ $((h % 2)) = 1 ]; then
    [ "$pix" = yuv420p ] || { echo "$name: odd sizes are 8-bit 4:2:0 here" >&2; exit 1; }
    local tmp
    tmp=$(mktemp -d)
    ff "${dec[@]}" -i "$name.$ext" -frames:v 1 -f rawvideo -pix_fmt yuv420p "$tmp/odd.yuv"
    python3 -I - "$tmp/odd.yuv" "$w" "$h" "$tmp/even.yuv" <<'PY'
import sys
src, w, h, dst = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
d = open(src, 'rb').read()
cw, ch = (w + 1) // 2, (h + 1) // 2
W, H = cw * 2, ch * 2
y = [d[r * w:(r + 1) * w] for r in range(h)]
y = [row + row[-1:] * (W - w) for row in y]
y += [y[-1]] * (H - h)
open(dst, 'wb').write(b''.join(y) + d[w * h:])
PY
    ff -f rawvideo -pix_fmt yuv420p -s "$(( (w + 1) / 2 * 2 ))x$(( (h + 1) / 2 * 2 ))" -i "$tmp/even.yuv" \
      -vf "$convert:$flags,format=gbrp16le,crop=$w:$h:0:0" -f rawvideo "$name.gbr16"
    rm -r "$tmp"
  else
    ff "${dec[@]}" -i "$name.$ext" -frames:v 1 -vf "$convert:$flags,format=gbrp16le" -f rawvideo "$name.gbr16"
  fi
}

#    name             codec  pix_fmt       matrix    range prim.     transfer      siting  size
make av1-420-8        av1    yuv420p       bt709     tv    bt709     bt709         left    32x24
make av1-420-8-top    av1    yuv420p       bt709     tv    bt709     bt709         topleft 32x24
make av1-420-10       av1    yuv420p10le   bt709     tv    bt709     bt709         left    32x24
make av1-420-12       av1    yuv420p12le   bt709     tv    bt709     bt709         left    32x24
make av1-422-8        av1    yuv422p       bt709     tv    bt709     bt709         left    32x24
make av1-422-10       av1    yuv422p10le   bt709     tv    bt709     bt709         left    32x24
make av1-422-12       av1    yuv422p12le   bt709     tv    bt709     bt709         left    32x24
make av1-444-8        av1    yuv444p       bt709     tv    bt709     bt709         left    32x24
make av1-444-10       av1    yuv444p10le   bt709     pc    bt709     bt709         left    32x24
make av1-444-12       av1    yuv444p12le   bt709     tv    bt709     bt709         left    32x24
make av1-gbr-8        av1    gbrp          gbr       pc    bt709     iec61966-2-1  left    32x24
make av1-gbr-10       av1    gbrp10le      gbr       pc    bt709     iec61966-2-1  left    32x24
make av1-gbr-12       av1    gbrp12le      gbr       pc    bt709     iec61966-2-1  left    32x24
make av1-gray-8       av1    gray          bt709     pc    bt709     bt709         left    32x24
make av1-gray-10      av1    gray10le      bt709     pc    bt709     bt709         left    32x24
make av1-gray-12      av1    gray12le      bt709     pc    bt709     bt709         left    32x24
make av1-420-8-601    av1    yuv420p       smpte170m pc    bt709     bt709         left    32x24
make av1-pq-10        av1    yuv420p10le   bt2020nc  tv    bt2020    smpte2084     topleft 32x24
make av1-hlg-10       av1    yuv420p10le   bt2020nc  tv    bt2020    arib-std-b67  topleft 32x24
make vp9-420-8        vp9    yuv420p       bt709     tv    bt709     bt709         left    32x24
make vp9-420-8-odd    vp9    yuv420p       bt709     tv    bt709     bt709         left    33x25
make vp9-420-10       vp9    yuv420p10le   bt709     tv    bt709     bt709         left    32x24
make vp9-420-12       vp9    yuv420p12le   bt709     tv    bt709     bt709         left    32x24
make vp9-422-8        vp9    yuv422p       bt709     tv    bt709     bt709         left    32x24
make vp9-422-10       vp9    yuv422p10le   bt709     tv    bt709     bt709         left    32x24
make vp9-422-12       vp9    yuv422p12le   bt709     tv    bt709     bt709         left    32x24
make vp9-440-8        vp9    yuv440p       bt709     tv    bt709     bt709         left    32x24
make vp9-440-10       vp9    yuv440p10le   bt709     tv    bt709     bt709         left    32x24
make vp9-440-12       vp9    yuv440p12le   bt709     tv    bt709     bt709         left    32x24
make vp9-444-8        vp9    yuv444p       bt709     tv    bt709     bt709         left    32x24
make vp9-444-10       vp9    yuv444p10le   bt709     tv    bt709     bt709         left    32x24
make vp9-444-12       vp9    yuv444p12le   bt709     pc    bt709     bt709         left    32x24
make vp9-gbr-8        vp9    gbrp          gbr       pc    bt709     iec61966-2-1  left    32x24
make vp9-gbr-10       vp9    gbrp10le      gbr       pc    bt709     iec61966-2-1  left    32x24
make vp9-gbr-12       vp9    gbrp12le      gbr       pc    bt709     iec61966-2-1  left    32x24
make theora-420       theora yuv420p       smpte170m tv    bt709     bt709         center  32x24
make theora-422       theora yuv422p       smpte170m tv    bt709     bt709         center  32x24
make theora-444       theora yuv444p       smpte170m tv    bt709     bt709         center  32x24
