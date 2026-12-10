#!/usr/bin/env bash
# (stage 18) The frames tests/gpu/video_matrices.rs draws in the matrices that are not BT.601's, BT.709's or
# BT.2020's non-constant luminance, and in the primaries and transfers that are not BT.709's, BT.2020's or HDR's, each
# with an independent conversion to compare with:
#   matrices/<name>.yuv     a 16 x 8 picture in Y'CbCr 4:4:4, 4:2:2 or 4:2:0 (FFmpeg's yuv444p, yuv422p, yuv420p and
#                           their 10 and 12-bit forms: planes Y, Cb, Cr; 10 and 12 bits in the low bits of 16-bit
#                           little-endian samples; subsampled chroma sited left — MPEG-2's)
#   matrices/<name>.gbr16   its R'G'B': planar G, B, R, 16 bits a sample, little-endian (FFmpeg's gbrp16le)
#   matrices/<name>.lin     (the primaries and transfers) its linear light in BT.709's primaries, white points adapted
#                           to D65: planar G, B, R, 32-bit floats, little-endian (FFmpeg's gbrpf32le; 1.0 SDR white,
#                           100 cd/m² for PQ)
# Both by zimg (FFmpeg's zscale filter, exact gamma: its own implementation of H.273 and BT.2100 — SMPTE 240M, the
# FCC's, YCgCo, BT.2020's constant luminance, the chromaticity-derived ones, ICtCp's PQ form; every primaries, adapted
# by Bradford's; the transfers on a display, BT.1886's for BT.709's): R'G'B' to Y'CbCr, then the codes back to R'G'B'
# (or linear light) at 32-bit float, kept at 16 bits — subsampled chroma brought up bilinearly, as the renderer
# samples it. Constant luminance and ICtCp come back from zimg as linear light, encoded here (BT.709's OETF; PQ): zimg
# makes R'G'B' of linear light with the display's EOTF (BT.1886) where H.273 has R' = OETF(R). ICtCp's HLG form, whose
# LMS zimg takes as display light (its OOTF applied) where BT.2100 has scene light, YCgCo-R (H.273 16 and 17), BT.1361's
# transfer (12) and SMPTE ST 2085's matrix (11), which zimg hasn't: coded and decoded here, in double precision, by
# BT.2100's and H.273's equations (subsampled chroma brought up bilinearly here, as zimg and the renderer do: with the
# edge's samples past the edge). (A milder picture for ICtCp: its saturated colours' small linear values come out of
# large ones' differences, steep under PQ — f32's arithmetic, ours or zimg's, a few codes apart there.)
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
    -vf "format=gbrpf32le,zscale=min=gbr:rin=full:tin=$transfer:pin=$primaries:m=$matrix:r=$range:t=$transfer:p=$primaries:c=left:$exact,format=$pix" \
    -f rawvideo "$name.yuv"
  local back=$transfer
  [ -n "$curve" ] && back=linear
  ff -f rawvideo -pix_fmt "$pix" -s 16x8 -i "$name.yuv" \
    -vf "zscale=min=$matrix:rin=$range:tin=$transfer:pin=$primaries:cin=left:f=bilinear:m=gbr:r=full:t=$back:p=$primaries:$exact,format=gbrpf32le" \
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
# Subsampled: 4:2:0 and 4:2:2.
make 240m-420-8 yuv420p smpte240m limited 709 709
make fcc-420-10 yuv420p10le fcc limited 709 709
make ycgco-420-10 yuv420p10le ycgco limited 709 709
make cl-420-10 yuv420p10le 2020_cl limited 2020_10 2020 bt709
make derived-420-12 yuv420p12le chroma-derived-nc limited 709 709
make derived-cl-420-10 yuv420p10le chroma-derived-c limited 2020_10 2020 bt709
make ictcp-pq-420-10 yuv420p10le ictcp limited smpte2084 2020 pq mild
make 240m-422-10 yuv422p10le smpte240m limited 709 709
make ycgco-422-12-full yuv422p12le ycgco full 709 709
make cl-422-10 yuv422p10le 2020_cl limited 2020_10 2020 bt709
make ictcp-pq-422-12 yuv422p12le ictcp limited smpte2084 2020 pq mild

# What the Python below shares: the subsampling of a 16 x 8 picture's chroma (`sub`: 444, 422, 420; sited left —
# with luma's even columns, between its rows) and its bilinear bringing up (the edge's samples past the edge); the
# planes written.
cat > common.py <<'PY'
import struct
W, H = 16, 8
def chroma_size(sub):
    return (W // 2 if sub != "444" else W, H // 2 if sub == "420" else H)
def subsample(plane, sub):
    cw, ch = chroma_size(sub)
    def at(x, y):
        if sub == "444":
            return plane[y * W + x]
        if sub == "422":
            return plane[y * W + 2 * x]
        return (plane[2 * y * W + 2 * x] + plane[(2 * y + 1) * W + 2 * x] + 1) // 2
    return [at(x, y) for y in range(ch) for x in range(cw)]
def upsample(plane, sub, x, y):
    cw, ch = chroma_size(sub)
    fx = x / 2 if sub != "444" else x
    fy = (y - 0.5) / 2 if sub == "420" else y
    fx, fy = min(max(fx, 0), cw - 1), min(max(fy, 0), ch - 1)
    x0, y0 = int(fx), int(fy)
    x1, y1 = min(x0 + 1, cw - 1), min(y0 + 1, ch - 1)
    ax, ay = fx - x0, fy - y0
    p = lambda x, y: plane[y * cw + x]
    return (p(x0, y0) * (1 - ax) + p(x1, y0) * ax) * (1 - ay) + (p(x0, y1) * (1 - ax) + p(x1, y1) * ax) * ay
def write_yuv(name, bits, planes):
    fmt = "<%dB" if bits == 8 else "<%dH"
    open(name + ".yuv", "wb").write(b"".join(struct.pack(fmt % len(p), *p) for p in planes))
def write_gbr16(name, rgb):
    # rgb: per pixel (R, G, B) of 0..1
    planes = [[min(max(round(px[k] * 65535), 0), 65535) for px in rgb] for k in (1, 2, 0)]
    open(name + ".gbr16", "wb").write(b"".join(struct.pack("<%dH" % len(p), *p) for p in planes))
def write_lin(name, rgb):
    planes = [[px[k] for px in rgb] for k in (1, 2, 0)]
    open(name + ".lin", "wb").write(b"".join(struct.pack("<%df" % len(p), *p) for p in planes))
def read_gbr16(path):
    n = W * H
    d = open(path, "rb").read()
    g, b, r = (struct.unpack("<%dH" % n, d[k * 2 * n:(k + 1) * 2 * n]) for k in range(3))
    return [(r[i] / 65535, g[i] / 65535, b[i] / 65535) for i in range(n)]
def mul(m, v):
    return [sum(m[i][j] * v[j] for j in range(3)) for i in range(3)]
def inv3(m):
    (a, b, c), (d, e, f), (g, h, i) = m
    det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
    return [[(e * i - f * h) / det, (c * h - b * i) / det, (b * f - c * e) / det],
            [(f * g - d * i) / det, (a * i - c * g) / det, (c * d - a * f) / det],
            [(d * h - e * g) / det, (b * g - a * h) / det, (a * e - b * d) / det]]
def bt709_inverse(v):
    return v / 4.5 if v < 0.081 else ((v + 0.099) / 1.099) ** (1 / 0.45)
PY

# YCgCo-R: name coded_bits even(1)/odd(0) [sub]: the codes, their chroma subsampled; decoded by H.273's lifting
# (equations 62 to 65) on them, subsampled chroma brought up and rounded first (4:4:4's reference the RGB it was
# coded from: the coding is lossless).
ycgco_r() {
  ff -f lavfi -i "$(picture)" -frames:v 1 -vf format=gbrp16le -f rawvideo "$1.src"
  python3 -I - "$1" "$2" "$3" "${4:-444}" <<'PY'
import math, sys
sys.path.insert(0, ".")
from common import *
name, bits, even, sub = sys.argv[1], int(sys.argv[2]), sys.argv[3] == "1", sys.argv[4]
rgb_bits = bits - (2 if even else 1)
rgb_max = (1 << rgb_bits) - 1
n = W * H
q = lambda v: (round(v * 65535) * rgb_max + 32767) // 65535  # RGB at its depth
ys, cgs, cos = [], [], []
for R, G, B in ([q(v) for v in px] for px in read_gbr16(name + ".src")):
    co = R - B
    t = B + (co >> 1)
    cg = G - t
    ys.append(t + (cg >> 1))
    cgs.append(cg + (1 << (bits - 1)))
    cos.append(co + (1 << (bits - 1)))
cgs, cos = subsample(cgs, sub), subsample(cos, sub)
write_yuv(name, bits, [ys, cgs, cos])
ref = []
for i in range(n):
    x, y = i % W, i // W
    half = 1 << (bits - 1)
    cg = math.floor(upsample(cgs, sub, x, y) + 0.5) - half
    co = math.floor(upsample(cos, sub, x, y) + 0.5) - half
    t = ys[i] - (cg >> 1)
    G = t + cg
    B = t - (co >> 1)
    R = B + co
    ref.append([min(max(v, 0), rgb_max) / rgb_max for v in (R, G, B)])
write_gbr16(name, ref)
PY
  rm "$1.src"
}
ycgco_r ycgco-re-8 8 1
ycgco_r ycgco-re-10 10 1
ycgco_r ycgco-ro-10 10 0
ycgco_r ycgco-re-12 12 1
ycgco_r ycgco-ro-12 12 0
ycgco_r ycgco-re-420-10 10 1 420
ycgco_r ycgco-ro-422-12 12 0 422

# ICtCp's HLG form (BT.2100: LMS of scene light, HLG's OETF, HLG's matrix): name bits full(1)/limited(0) [sub]
ictcp_hlg() {
  ff -f lavfi -i "$(picture mild)" -frames:v 1 -vf format=gbrp16le -f rawvideo "$1.src"
  python3 -I - "$1" "$2" "$3" "${4:-444}" <<'PY'
import math, sys
sys.path.insert(0, ".")
from common import *
name, bits, full, sub = sys.argv[1], int(sys.argv[2]), sys.argv[3] == "1", sys.argv[4]
n = W * H
A, B, C = 0.17883277, 1 - 4 * 0.17883277, 0.5 - 0.17883277 * math.log(4 * 0.17883277)
oetf = lambda l: math.sqrt(3 * max(l, 0.0)) if l <= 1 / 12 else A * math.log(12 * l - B) + C
inverse = lambda e: e * e / 3 if e <= 0.5 else (math.exp((e - C) / A) + B) / 12
to_lms = [[x / 4096 for x in row] for row in [[1688, 2146, 262], [683, 2951, 462], [99, 309, 3688]]]
to_ictcp = [[x / 4096 for x in row] for row in [[2048, 2048, 0], [3625, -7465, 3840], [9500, -9212, -288]]]
k = 1 << (bits - 8)
max_code = (1 << bits) - 1
y0, ys, c0, cs = (0, max_code, 128 * k, max_code) if full else (16 * k, 219 * k, 128 * k, 224 * k)
planes = [[], [], []]
for px in read_gbr16(name + ".src"):
    scene = [inverse(v) for v in px]
    itp = mul(to_ictcp, [oetf(v) for v in mul(to_lms, scene)])
    codes = [round(itp[0] * ys + y0), round(itp[1] * cs + c0), round(itp[2] * cs + c0)]
    for q in range(3):
        planes[q].append(min(max(codes[q], 0), max_code))
planes[1], planes[2] = subsample(planes[1], sub), subsample(planes[2], sub)
write_yuv(name, bits, planes)
ref = []
for i in range(n):
    x, y = i % W, i // W
    back = [(planes[0][i] - y0) / ys, (upsample(planes[1], sub, x, y) - c0) / cs, (upsample(planes[2], sub, x, y) - c0) / cs]
    rgb = mul(inv3(to_lms), [inverse(v) for v in mul(inv3(to_ictcp), back)])
    ref.append([oetf(v) for v in rgb])
write_gbr16(name, ref)
PY
  rm "$1.src"
}
ictcp_hlg ictcp-hlg-10 10 0
ictcp_hlg ictcp-hlg-12-full 12 1
ictcp_hlg ictcp-hlg-420-10 10 0 420
ictcp_hlg ictcp-hlg-422-12-full 12 1 422

# ---- Primaries and transfers ----------------------------------------------------------------------------------------

# name pix_fmt matrix range transfer primaries: the picture's R'G'B' as they are, tagged; back as linear light in
# BT.709's primaries (zimg's display light: BT.1886's for BT.709's transfer, SMPTE 240M's, and xvYCC's within 0..1).
colors() {
  local name=$1 pix=$2 matrix=$3 range=$4 transfer=$5 primaries=$6
  local exact=agamma=false:npl=100
  ff -f lavfi -i "$(picture)" -frames:v 1 \
    -vf "format=gbrpf32le,zscale=min=gbr:rin=full:tin=$transfer:pin=$primaries:m=$matrix:r=$range:t=$transfer:p=$primaries:$exact,format=$pix" \
    -f rawvideo "$name.yuv"
  ff -f rawvideo -pix_fmt "$pix" -s 16x8 -i "$name.yuv" \
    -vf "zscale=min=$matrix:rin=$range:tin=$transfer:pin=$primaries:m=gbr:r=full:t=linear:p=709:$exact,format=gbrpf32le" \
    -f rawvideo "$name.lin"
}

# A 10-bit limited-range BT.709 picture whose R'G'B' go past 0..1 (chroma to the codes' ends): xvYCC's and BT.1361's
# extended gamut.
wide() {
  python3 -I - "$1" <<'PY'
import sys
sys.path.insert(0, ".")
from common import *
name = sys.argv[1]
ys = [64 + (876 * ((3 * x + 5 * y) % 17)) // 16 for y in range(H) for x in range(W)]
cbs = [4 + (1015 * ((7 * x + 3 * y) % 19)) // 18 for y in range(H) for x in range(W)]
crs = [4 + (1015 * ((5 * x + 11 * y) % 23)) // 22 for y in range(H) for x in range(W)]
write_yuv(name, 10, [ys, cbs, crs])
PY
}

colors bt470m-gamma22-10 yuv444p10le 709 limited bt470m bt470m
colors film-gamma28-10 yuv444p10le 709 limited bt470bg film
colors 240m-transfer-10 yuv444p10le smpte240m limited smpte240m smpte240m
colors log100-10 yuv444p10le 709 limited log100 709
colors log316-2020-10 yuv444p10le 2020_ncl limited log316 2020
colors srgb-10 yuv444p10le 709 limited iec61966-2-1 709
colors srgb-p3-10 yuv444p10le 709 limited iec61966-2-1 smpte432
colors dci-p3-10 yuv444p10le 709 limited 709 smpte431
colors ebu3213-10 yuv444p10le 709 limited 709 ebu3213
# (X'Y'Z' in planes, as GBR: Y', Z', X' — the identity matrix's planes)
colors xyz-st428-12-full gbrp12le gbr full 17 smpte428
# (xvYCC through zimg, its extended gamut on SMPTE 170M's primaries)
wide xvycc-wide-10
ff -f rawvideo -pix_fmt yuv444p10le -s 16x8 -i xvycc-wide-10.yuv \
  -vf "zscale=min=709:rin=limited:tin=iec61966-2-4:pin=170m:m=gbr:r=full:t=linear:p=709:agamma=false,format=gbrpf32le" \
  -f rawvideo xvycc-wide-10.lin

# BT.1361's transfer (H.273 12) on BT.470BG's primaries, and SMPTE ST 2085's Y'D'zD'x of PQ X'Y'Z' (H.273 matrix 11,
# primaries 10): decoded here. name kind
by_python() {
  [ "$2" = bt1361 ] && wide "$1"
  [ "$2" = st2085 ] && ff -f lavfi -i "$(picture mild)" -frames:v 1 -vf format=gbrp16le -f rawvideo "$1.src"
  python3 -I - "$1" "$2" <<'PY'
import struct, sys
sys.path.insert(0, ".")
from common import *
name, kind = sys.argv[1], sys.argv[2]
n = W * H
# Bradford's adaptation of a white to D65, and the primaries' RGB to XYZ.
BRADFORD = [[0.8951, 0.2664, -0.1614], [-0.7502, 1.7135, 0.0367], [0.0389, -0.0685, 1.0296]]
def white(x, y):
    return [x / y, 1.0, (1 - x - y) / y]
def rgb_to_xyz(c):
    m = [[c[k][0] for k in range(3)], [c[k][1] for k in range(3)], [1 - c[k][0] - c[k][1] for k in range(3)]]
    s = mul(inv3(m), white(*c[3]))
    return [[m[i][j] * s[j] for j in range(3)] for i in range(3)]
def matmul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(3)) for j in range(3)] for i in range(3)]
def to_709(c):
    d65 = (0.3127, 0.3290)
    src, dst = mul(BRADFORD, white(*c[3])), mul(BRADFORD, white(*d65))
    scale = [[dst[i] / src[i] if i == j else 0.0 for j in range(3)] for i in range(3)]
    adapt = matmul(inv3(BRADFORD), matmul(scale, BRADFORD))
    bt709 = [(0.64, 0.33), (0.30, 0.60), (0.15, 0.06), d65]
    return matmul(inv3(rgb_to_xyz(bt709)), matmul(adapt, rgb_to_xyz(c)))
planes = None
if kind == "bt1361":
    d = open(name + ".yuv", "rb").read()
    planes = [struct.unpack("<%dH" % n, d[k * 2 * n:(k + 1) * 2 * n]) for k in range(3)]
    kr, kb = 0.2126, 0.0722
    m = to_709([(0.64, 0.33), (0.29, 0.60), (0.15, 0.06), (0.3127, 0.3290)])
    def light(v):
        # BT.1886's within 0..1; past it the OETF's inverse (BT.709's; below zero a quarter of it at four times)
        if 0 <= v <= 1:
            return v ** 2.4
        return -bt709_inverse(-4 * v) / 4 if v < 0 else bt709_inverse(v)
    out = []
    for i in range(n):
        y, pb, pr = (planes[0][i] - 64) / 876, (planes[1][i] - 512) / 896, (planes[2][i] - 512) / 896
        r, b = y + 2 * (1 - kr) * pr, y + 2 * (1 - kb) * pb
        g = (y - kr * r - kb * b) / (1 - kr - kb)
        out.append(mul(m, [light(v) for v in (r, g, b)]))
    write_lin(name, out)
else:
    # X'Y'Z' (PQ) as R'G'B' = X', Y', Z', to Y'D'zD'x (H.273's equations for matrix 11), 12 bits limited range.
    c1, c2 = 0.986566, 0.991902
    m1, m2, k1, k2, k3 = 2610 / 16384, 2523 / 4096 * 128, 3424 / 4096, 2413 / 4096 * 32, 2392 / 4096 * 32
    pq = lambda e: 10000 * (max(e ** (1 / m2) - k1, 0) / (k2 - k3 * e ** (1 / m2))) ** (1 / m1)
    planes = [[], [], []]
    for x_, y_, z_ in read_gbr16(name + ".src"):
        codes = [y_ * 3504 + 256, (c1 * z_ - y_) / 2 * 3584 + 2048, (x_ - c2 * y_) / 2 * 3584 + 2048]
        for k in range(3):
            planes[k].append(min(max(round(codes[k]), 0), 4095))
    write_yuv(name, 12, planes)
    m = to_709([(1, 0), (0, 1), (0, 0), (1 / 3, 1 / 3)])
    out = []
    for i in range(n):
        y, dz, dx = (planes[0][i] - 256) / 3504, (planes[1][i] - 2048) / 3584, (planes[2][i] - 2048) / 3584
        xyz = [2 * dx + c2 * y, y, (2 * dz + y) / c1]
        out.append([v / 100 for v in mul(m, [pq(min(max(e, 0), 1)) for e in xyz])])
    write_lin(name, out)
PY
  rm -f "$1.src"
}
by_python bt1361-wide-10 bt1361
by_python st2085-xyz-pq-12 st2085

rm common.py
rm -rf __pycache__
