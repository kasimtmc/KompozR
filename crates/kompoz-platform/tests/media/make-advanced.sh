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
#   log.mp4, log.mkv, log.webm   8-bit BT.709-tagged grey quadrants (H.264; VP9 in the WebM, for browsers) whose camera metadata (a Sony XAVC-like comment / a
#               Matroska tag) names S-Log3: shown as log, detected_log_curve S-Log3.
#
# (The dvcC records are put in by Python: no tool here writes them without a real RPU; the pictures carry no RPU.)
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

# The hdr10 picture with its moov at the end (offsets of the samples unchanged when the entry grows).
ffmpeg -y -v error -f lavfi -i "$(quadrants 509 573 723 567 477 537 smpte2084)" -c:v libx265 -pix_fmt yuv420p10le \
  -x265-params "log-level=error:lossless=1:keyint=5:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:hdr10=1:max-cll=1000,400" \
  -tag:v hvc1 "${tags_pq[@]}" "$work/base.mp4"

python3 - "$work/base.mp4" <<'EOF'
import struct, sys
src = open(sys.argv[1], "rb").read()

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

open("dv-p81.mp4", "wb").write(inject(src, b"hvc1", dvcc(8, 4, 1)))
open("dv-p5.mp4", "wb").write(inject(src, b"dvh1", dvcc(5, 4, 0)))
EOF
ffmpeg -y -v error -i dv-p81.mp4 -c copy dv-p81.mkv

log_picture="nullsrc=s=128x96:r=10:d=1,format=yuv420p,geq=lum='if(lt(Y,48),if(lt(X,64),100,200),if(lt(X,64),150,60))':cb=128:cr=128,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv"
xavc='<NonRealTimeMeta><AcquisitionRecord><Group name="CameraUnitMetadataSet"><Item name="CaptureGammaEquation" value="s-log3-cine"/></Group></AcquisitionRecord></NonRealTimeMeta>'
ffmpeg -y -v error -f lavfi -i "$log_picture" -c:v libx264 -qp 0 -g 5 -color_primaries bt709 -color_trc bt709 \
  -colorspace bt709 -color_range tv -metadata comment="$xavc" -movflags +faststart log.mp4
ffmpeg -y -v error -i log.mp4 -c copy -metadata comment="$xavc" log.mkv
ffmpeg -y -v error -f lavfi -i "$log_picture" -c:v libvpx-vp9 -lossless 1 -g 5 -color_primaries bt709 -color_trc bt709 \
  -colorspace bt709 -color_range tv -metadata comment="$xavc" log.webm

ls -l hdr10plus.mp4 hdr10plus.mkv dv-p81.mp4 dv-p81.mkv dv-p5.mp4 log.mp4 log.mkv log.webm
