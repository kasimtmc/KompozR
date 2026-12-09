#!/usr/bin/env bash
# (stage 18) The frames tests/gpu/video_matrices.rs draws in the matrices that are not BT.601's, BT.709's or
# BT.2020's non-constant luminance, each with an independent conversion back to R'G'B' to compare with:
#   matrices/<name>.yuv     a 16 x 8 picture in Y'CbCr 4:4:4 (FFmpeg's yuv444p, yuv444p10le or yuv444p12le: planes
#                           Y, Cb, Cr; 10 and 12 bits in the low bits of 16-bit little-endian samples)
#   matrices/<name>.gbr16   its R'G'B': planar G, B, R, 16 bits a sample, little-endian (FFmpeg's gbrp16le)
# Both by zimg (FFmpeg's zscale filter, exact gamma: its own implementation of H.273 and BT.2100 — SMPTE 240M, the
# FCC's, YCgCo, BT.2020's constant luminance, the chromaticity-derived ones, ICtCp's PQ form): R'G'B' to Y'CbCr,
# then the codes back to R'G'B' at 32-bit float, kept at 16 bits. Constant luminance and ICtCp come back from zimg
# as linear light, encoded here (BT.709's OETF; PQ): zimg makes R'G'B' of linear light with the display's EOTF
# (BT.1886) where H.273 has R' = OETF(R). ICtCp's HLG form, whose LMS zimg takes as display light (its OOTF
# applied) where BT.2100 has scene light, and YCgCo-R (H.273 16 and 17), which zimg hasn't: coded and decoded here,
# in double precision, by BT.2100's and H.273's equations (YCgCo-R's reference the RGB it was coded from: the coding
# is lossless). (A milder picture for ICtCp: its saturated colours' small linear values come out of large ones'
# differences, steep under PQ — f32's arithmetic, ours or zimg's, a few codes apart there.)
# Nothing is downloaded: FFmpeg with zimg, and Python 3, as installed. Run it from anywhere; it writes next to itself.
set -euo pipefail
cd "$(dirname "$0")/matrices"
ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }

# A smooth, colourful picture with saturated corners (R'G'B', 0..1); `mild`: its colours nearer grey.
picture() {
  local a=127 b=120 c=126
  [ "${1:-}" = mild ] && { a=80; b=70; c=75; }
  echo "nullsrc=s=16x8:r=25,geq=r='128+$a*sin(X/3+Y/2)':g='128+$b*cos(X/4-Y/3)':b='128+$c*sin((X+2*Y)/5)',format=gbrp"
}

# The R'G'B' of planar float linear light (FFmpeg's gbrpf32le, 1.0 = 100 cd/m² for PQ) by `curve` (bt709, pq), as
# gbrp16le.
encode() { # in out curve
  python3 -I - "$@" <<'PY'
import struct, sys
src, dst, curve = sys.argv[1], sys.argv[2], sys.argv[3]
d = open(src, "rb").read()
v = struct.unpack("<%df" % (len(d) // 4), d)
def bt709(l):
    return 4.5 * l if l < 0.018 else 1.099 * l ** 0.45 - 0.099
def pq(l):
    y = min(max(l * 100 / 10000, 0.0), 1.0) ** (2610 / 16384)
    return ((3424 / 4096 + 2413 / 4096 * 32 * y) / (1 + 2392 / 4096 * 32 * y)) ** (2523 / 4096 * 128)
f = bt709 if curve == "bt709" else pq
out = [min(max(round(f(x) * 65535), 0), 65535) for x in v]
open(dst, "wb").write(struct.pack("<%dH" % len(out), *out))
PY
}

# name pix_fmt matrix range transfer primaries [linear curve [mild]]
make() {
  local name=$1 pix=$2 matrix=$3 range=$4 transfer=$5 primaries=$6 curve=${7:-} mild=${8:-}
  local exact=agamma=false:npl=100
  ff -f lavfi -i "$(picture "$mild")" -frames:v 1 \
    -vf "format=gbrpf32le,zscale=min=gbr:rin=full:tin=$transfer:pin=$primaries:m=$matrix:r=$range:t=$transfer:p=$primaries:$exact,format=$pix" \
    -f rawvideo "$name.yuv"
  local back=$transfer
  [ -n "$curve" ] && back=linear
  ff -f rawvideo -pix_fmt "$pix" -s 16x8 -i "$name.yuv" \
    -vf "zscale=min=$matrix:rin=$range:tin=$transfer:pin=$primaries:m=gbr:r=full:t=$back:p=$primaries:$exact,format=gbrpf32le" \
    -f rawvideo "$name.f32"
  if [ -n "$curve" ]; then
    encode "$name.f32" "$name.gbr16" "$curve"
  else
    ff -f rawvideo -pix_fmt gbrpf32le -s 16x8 -i "$name.f32" -vf format=gbrp16le -f rawvideo "$name.gbr16"
  fi
  rm "$name.f32"
}

make 240m-8 yuv444p smpte240m limited 709 709
make 240m-10-full yuv444p10le smpte240m full 709 709
make fcc-8 yuv444p fcc limited 709 709
make ycgco-8-full yuv444p ycgco full 709 709
make ycgco-10 yuv444p10le ycgco limited 709 709
make ycgco-12 yuv444p12le ycgco limited 709 709
make cl-8 yuv444p 2020_cl limited 2020_10 2020 bt709
make cl-10 yuv444p10le 2020_cl limited 2020_10 2020 bt709
make cl-12-full yuv444p12le 2020_cl full 2020_10 2020 bt709
make derived-10 yuv444p10le chroma-derived-nc limited 709 709
make derived-cl-10 yuv444p10le chroma-derived-c limited 2020_10 2020 bt709
make ictcp-pq-10 yuv444p10le ictcp limited smpte2084 2020 pq mild
make ictcp-pq-12-full yuv444p12le ictcp full smpte2084 2020 pq mild

# YCgCo-R: name coded_bits even(1)/odd(0)
ycgco_r() {
  ff -f lavfi -i "$(picture)" -frames:v 1 -vf format=gbrp16le -f rawvideo "$1.src"
  python3 -I - "$1" "$2" "$3" <<'PY'
import struct, sys
name, bits, even = sys.argv[1], int(sys.argv[2]), sys.argv[3] == "1"
rgb_bits = bits - (2 if even else 1)
src = open(name + ".src", "rb").read()
n = 16 * 8
g, b, r = (struct.unpack("<%dH" % n, src[k * 2 * n:(k + 1) * 2 * n]) for k in range(3))
q = lambda v: (v * ((1 << rgb_bits) - 1) + 32767) // 65535  # RGB at its depth
ys, cgs, cos, ref = [], [], [], [[], [], []]
for i in range(n):
    R, G, B = q(r[i]), q(g[i]), q(b[i])
    co = R - B
    t = B + (co >> 1)
    cg = G - t
    ys.append(t + (cg >> 1))
    cgs.append(cg + (1 << (bits - 1)))
    cos.append(co + (1 << (bits - 1)))
    for k, v in enumerate((G, B, R)):
        ref[k].append(round(v * 65535 / ((1 << rgb_bits) - 1)))
fmt = ("<%dB" if bits == 8 else "<%dH") % n
open(name + ".yuv", "wb").write(b"".join(struct.pack(fmt, *p) for p in (ys, cgs, cos)))
open(name + ".gbr16", "wb").write(b"".join(struct.pack("<%dH" % n, *p) for p in ref))
PY
  rm "$1.src"
}
ycgco_r ycgco-re-8 8 1
ycgco_r ycgco-re-10 10 1
ycgco_r ycgco-ro-10 10 0
ycgco_r ycgco-re-12 12 1
ycgco_r ycgco-ro-12 12 0

# ICtCp's HLG form (BT.2100: LMS of scene light, HLG's OETF, HLG's matrix): name bits full(1)/limited(0)
ictcp_hlg() {
  ff -f lavfi -i "$(picture mild)" -frames:v 1 -vf format=gbrp16le -f rawvideo "$1.src"
  python3 -I - "$1" "$2" "$3" <<'PY'
import math, struct, sys
name, bits, full = sys.argv[1], int(sys.argv[2]), sys.argv[3] == "1"
n = 16 * 8
src = open(name + ".src", "rb").read()
g, b, r = ([v / 65535 for v in struct.unpack("<%dH" % n, src[k * 2 * n:(k + 1) * 2 * n])] for k in range(3))
A, B, C = 0.17883277, 1 - 4 * 0.17883277, 0.5 - 0.17883277 * math.log(4 * 0.17883277)
oetf = lambda l: math.sqrt(3 * max(l, 0.0)) if l <= 1 / 12 else A * math.log(12 * l - B) + C
inverse = lambda e: e * e / 3 if e <= 0.5 else (math.exp((e - C) / A) + B) / 12
mul = lambda m, v: [sum(m[i][j] * v[j] for j in range(3)) for i in range(3)]
def inv3(m):
    (a, b, c), (d, e, f), (g, h, i) = m
    det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
    return [[(e * i - f * h) / det, (c * h - b * i) / det, (b * f - c * e) / det],
            [(f * g - d * i) / det, (a * i - c * g) / det, (c * d - a * f) / det],
            [(d * h - e * g) / det, (b * g - a * h) / det, (a * e - b * d) / det]]
to_lms = [[x / 4096 for x in row] for row in [[1688, 2146, 262], [683, 2951, 462], [99, 309, 3688]]]
to_ictcp = [[x / 4096 for x in row] for row in [[2048, 2048, 0], [3625, -7465, 3840], [9500, -9212, -288]]]
k = 1 << (bits - 8)
max_code = (1 << bits) - 1
y0, ys, c0, cs = (0, max_code, 128 * k, max_code) if full else (16 * k, 219 * k, 128 * k, 224 * k)
planes, ref = [[], [], []], [[], [], []]
for p in range(n):
    scene = [inverse(v) for v in (r[p], g[p], b[p])]
    itp = mul(to_ictcp, [oetf(v) for v in mul(to_lms, scene)])
    codes = [round(itp[0] * ys + y0), round(itp[1] * cs + c0), round(itp[2] * cs + c0)]
    codes = [min(max(c, 0), max_code) for c in codes]
    for q in range(3):
        planes[q].append(codes[q])
    back = [(codes[0] - y0) / ys, (codes[1] - c0) / cs, (codes[2] - c0) / cs]
    rgb = mul(inv3(to_lms), [inverse(v) for v in mul(inv3(to_ictcp), back)])
    for q, v in enumerate((rgb[1], rgb[2], rgb[0])):
        ref[q].append(min(max(round(oetf(v) * 65535), 0), 65535))
fmt = ("<%dB" if bits == 8 else "<%dH") % n
open(name + ".yuv", "wb").write(b"".join(struct.pack(fmt, *p) for p in planes))
open(name + ".gbr16", "wb").write(b"".join(struct.pack("<%dH" % n, *p) for p in ref))
PY
  rm "$1.src"
}
ictcp_hlg ictcp-hlg-10 10 0
ictcp_hlg ictcp-hlg-12-full 12 1
