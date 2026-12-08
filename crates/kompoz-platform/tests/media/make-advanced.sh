#!/usr/bin/env bash
# (stage 17 V9) The fixtures of the advanced-colour checks, made with the local FFmpeg/x265 and Python (nothing
# downloaded), 1 s at 10 fps of 128 x 96:
#
#   hdr10plus.mp4, hdr10plus.mkv   make-hdr.sh's hdr10 picture (HEVC Main 10, PQ) whose frames carry HDR10+
#               (ST 2094-40) SEI written by x265: frames 0-4 maxscl 800/600/400 cd/m², frames 5-9 400/300/200 cd/m²
#               (scene peaks 800 then 400), a 400 cd/m² target display;
#   dv-p81.mp4  the hdr10 picture as Dolby Vision profile 8.1 (an `hvc1` entry with a dvcC record: rpu + base layer,
#               base compatible with HDR10): played by a Dolby Vision decoder, or as its HDR10 base;
#   dv-p81.mkv  the same in Matroska (FFmpeg writes the record as a block addition mapping);
#   dv-p5.mp4   a `dvh1` entry with a profile 5 record (no compatible base): refused without a Dolby Vision decoder;
#   log.mp4, log.mkv, log.webm   8-bit BT.709-tagged grey quadrants (H.264 Main, which every system decodes: lossless would be High 4:4:4; VP9 in the WebM, for browsers) whose camera metadata (a Sony XAVC-like comment / a
#               Matroska tag) names S-Log3: shown as log, detected_log_curve S-Log3.
#
# (The dvcC records and the RPU NAL units are written by Python: each picture carries an RPU of its profile — an identity
# reshaping, the profile's usual matrices, a level 1 block —, as AVFoundation's Dolby Vision decoder needs.)
# Run from this folder.
set -euo pipefail
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

quadrants() { # as make-hdr.sh
  echo "nullsrc=s=128x96:r=10:d=1,format=yuv420p10le,geq=lum='if(lt(Y,48),if(lt(X,64),$1,$2),if(lt(X,64),$3,$4))':cb='if(gte(X,32)*gte(Y,24),$5,512)':cr='if(gte(X,32)*gte(Y,24),$6,512)',setparams=color_primaries=bt2020:color_trc=$7:colorspace=bt2020nc:range=tv"
}
tags_pq=(-color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc -color_range tv)

python3 - "$work/hdr10plus.json" <<'EOF'
import json, sys
def scene(i, maxscl):
    return {"BezierCurveData": {"Anchors": [102,205,307,410,512,614,717,819,922], "KneePointX": 0, "KneePointY": 0},
            "LuminanceParameters": {"AverageRGB": 1000, "LuminanceDistributions": {
                "DistributionIndex": [1,5,10,25,50,75,90,95,99],
                "DistributionValues": [0,10,100,500,1000,2000,3000,4000,5000]}, "MaxScl": maxscl},
            "NumberOfWindows": 1, "TargetedSystemDisplayMaximumLuminance": 400,
            "SceneFrameIndex": i % 5, "SceneId": i // 5, "SequenceFrameIndex": i}
scenes = [scene(i, [8000, 6000, 4000] if i < 5 else [4000, 3000, 2000]) for i in range(10)]
json.dump({"JSONInfo": {"HDR10plusProfile": "B", "Version": "1.0"}, "SceneInfo": scenes}, open(sys.argv[1], "w"))
EOF

ffmpeg -y -v error -f lavfi -i "$(quadrants 509 573 723 567 477 537 smpte2084)" -c:v libx265 -pix_fmt yuv420p10le \
  -x265-params "log-level=error:lossless=1:keyint=5:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:hdr10=1:max-cll=1000,400:dhdr10-info=$work/hdr10plus.json" \
  -tag:v hvc1 "${tags_pq[@]}" -movflags +faststart hdr10plus.mp4
ffmpeg -y -v error -i hdr10plus.mp4 -c copy hdr10plus.mkv

# The hdr10 picture as an elementary stream, an RPU put after each picture, then in MP4s with their moov at the end
# (offsets of the samples unchanged when the entry grows).
ffmpeg -y -v error -f lavfi -i "$(quadrants 509 573 723 567 477 537 smpte2084)" -c:v libx265 -pix_fmt yuv420p10le \
  -x265-params "log-level=error:lossless=1:keyint=5:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:hdr10=1:max-cll=1000,400:bframes=0:slices=1" \
  "${tags_pq[@]}" -f hevc "$work/base.hevc"

python3 - "$work" <<'EOF'
import re, sys
work = sys.argv[1]

def crc32_mpeg2(data):
    crc = 0xFFFFFFFF
    for b in data:
        crc ^= b << 24
        for _ in range(8):
            crc = ((crc << 1) ^ 0x04C11DB7 if crc & 0x80000000 else crc << 1) & 0xFFFFFFFF
    return crc

def rpu(profile):
    bits = []
    def u(n, v): bits.extend((v >> i) & 1 for i in range(n - 1, -1, -1))
    def ue(v): n = (v + 1).bit_length(); u(n - 1, 0); u(n, v + 1)
    def se(v): ue(2 * v - 1 if v > 0 else -2 * v)
    p5 = profile == 5
    u(6, 2); u(11, 18); u(4, 0 if p5 else 1); u(4, 0)  # rpu_type, rpu_format, vdr_rpu_profile, level
    u(1, 1); u(1, 0); u(2, 0); ue(23); u(2, 1); u(1, int(p5))  # sequence info: fixed point, 23 bits; full range
    ue(2); ue(2); ue(4); u(1, 0); u(3, 0); u(1, 0); u(1, 1)  # 10-bit base, 12-bit VDR, no residual
    u(1, 1); u(1, 0); ue(0); ue(0); ue(0)  # DM metadata; no previous RPU; id, mapping colour space, chroma format
    for _ in range(3): ue(0); u(10, 0); u(10, 1023)  # one piece from 0 to 1023
    ue(0); ue(0)  # one partition
    for _ in range(3): ue(0); ue(0); u(1, 0); se(0); u(23, 0); se(1); u(23, 0)  # y = 0 + 1 x
    ue(0); ue(0); ue(1)  # DM ids, a scene refresh
    if p5:
        ycc, off = [8192, 799, 1681, 8192, -933, 1091, 8192, 267, -5545], [0, 134217728, 134217728]
        lms = [17081, -349, -349, -349, 17081, -349, -349, -349, 17081]
    else:
        ycc, off = [9574, 0, 13802, 9574, -1540, -5348, 9574, 17610, 0], [16777216, 134217728, 134217728]
        lms = [7222, 8771, 390, 2654, 12430, 1300, 0, 422, 15962]
    for v in ycc: u(16, v & 0xFFFF)
    for v in off: u(32, v)
    for v in lms: u(16, v & 0xFFFF)
    u(16, 65535); u(16, 0); u(16, 0); u(32, 0)  # PQ
    u(5, 12); u(2, 2 if p5 else 0); u(2, 0); u(2, 1)  # 12 bits; IPT or YCbCr; 4:2:0; full range
    u(12, 7); u(12, 3079); u(10, 42)  # 0.0001 to 1000 cd/m2, 42 inches
    ue(1)  # one extension block
    while len(bits) % 8: u(1, 0)
    ue(5); u(8, 1); u(12, 0); u(12, 3079); u(12, 1500); u(4, 0)  # level 1: min, max, average
    while len(bits) % 8: u(1, 0)
    body = bytes(int("".join(map(str, bits[i:i + 8])), 2) for i in range(0, len(bits), 8))
    raw = b"\x19" + body + crc32_mpeg2(body).to_bytes(4, "big") + b"\x80"
    out, zeros = bytearray(b"\x7c\x01"), 0
    for b in raw:  # emulation prevention
        if zeros >= 2 and b <= 3:
            out.append(3)
            zeros = 0
        out.append(b)
        zeros = zeros + 1 if b == 0 else 0
    return bytes(out)

units = [n for n in re.split(b"\x00\x00\x00\x01|\x00\x00\x01", open(f"{work}/base.hevc", "rb").read()) if n]
for profile in (5, 8):
    with open(f"{work}/p{profile}.hevc", "wb") as f:
        for n in units:
            f.write(b"\x00\x00\x00\x01" + n)
            if (n[0] >> 1) & 63 < 32:  # (a picture: one slice each)
                f.write(b"\x00\x00\x00\x01" + rpu(profile))
EOF
for p in 5 8; do ffmpeg -y -v error -r 10 -f hevc -i "$work/p$p.hevc" -c copy -tag:v hvc1 "${tags_pq[@]}" "$work/p$p.mp4"; done

python3 - "$work" <<'EOF'
import struct, sys
work = sys.argv[1]

def dvcc(profile, level, compat):
    bits = (profile << 9) | (level << 3) | 4 | 1  # rpu + bl
    return struct.pack(">I4s", 32, b"dvcC") + bytes([1, 0]) + struct.pack(">H", bits) + bytes([compat << 4]) + bytes(19)

def inject(data, entry_kind, record):
    # moov/trak/mdia/minf/stbl/stsd/<entry>: the record appended to the entry, every size on the way grown
    path = [b"moov", b"trak", b"mdia", b"minf", b"stbl", b"stsd"]
    out = bytearray(data)
    def walk(start, end, depth, grown):
        at = start
        while at + 8 <= end:
            size, kind = struct.unpack(">I4s", out[at:at + 8])
            if depth < len(path) and kind == path[depth]:
                body = at + 8 + (8 if kind == b"stsd" else 0)
                if kind == b"stsd":
                    entry = body
                    esize = struct.unpack(">I", out[entry:entry + 4])[0]
                    out[entry + 4:entry + 8] = entry_kind
                    out[entry + esize:entry + esize] = record
                    struct.pack_into(">I", out, entry, esize + len(record))
                    struct.pack_into(">I", out, at, size + len(record))
                    for g in grown:
                        struct.pack_into(">I", out, g, struct.unpack(">I", out[g:g + 4])[0] + len(record))
                    return True
                if walk(body, at + size, depth + 1, grown + [at]):
                    return True
            at += size
        return False
    assert walk(0, len(out), 0, [])
    return bytes(out)

open("dv-p81.mp4", "wb").write(inject(open(f"{work}/p8.mp4", "rb").read(), b"hvc1", dvcc(8, 4, 1)))
open("dv-p5.mp4", "wb").write(inject(open(f"{work}/p5.mp4", "rb").read(), b"dvh1", dvcc(5, 4, 0)))
EOF
ffmpeg -y -v error -i dv-p81.mp4 -c copy dv-p81.mkv

log_picture="nullsrc=s=128x96:r=10:d=1,format=yuv420p,geq=lum='if(lt(Y,48),if(lt(X,64),100,200),if(lt(X,64),150,60))':cb=128:cr=128,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv"
xavc='<NonRealTimeMeta><AcquisitionRecord><Group name="CameraUnitMetadataSet"><Item name="CaptureGammaEquation" value="s-log3-cine"/></Group></AcquisitionRecord></NonRealTimeMeta>'
ffmpeg -y -v error -f lavfi -i "$log_picture" -c:v libx264 -profile:v main -crf 4 -g 5 -color_primaries bt709 -color_trc bt709 \
  -colorspace bt709 -color_range tv -metadata comment="$xavc" -movflags +faststart log.mp4
ffmpeg -y -v error -i log.mp4 -c copy -metadata comment="$xavc" log.mkv
ffmpeg -y -v error -f lavfi -i "$log_picture" -c:v libvpx-vp9 -lossless 1 -g 5 -color_primaries bt709 -color_trc bt709 \
  -colorspace bt709 -color_range tv -metadata comment="$xavc" log.webm

ls -l hdr10plus.mp4 hdr10plus.mkv dv-p81.mp4 dv-p81.mkv dv-p5.mp4 log.mp4 log.mkv log.webm
