#!/usr/bin/env bash
# The HDR10+ fixture of kompoz-graphics' tests (stage 17 V8): two 64x64 HEVC 10-bit PQ frames whose SEI carries
# HDR10+ (ST 2094-40) metadata — maxscl 800/600/400 cd/m², a 400 cd/m² target display — written by x265 (through the
# local ffmpeg's libx265, `dhdr10-info`). Nothing downloaded. Run from this folder.
set -euo pipefail
cd "$(dirname "$0")"
cat > hdr10plus.json <<'EOF'
{"JSONInfo":{"HDR10plusProfile":"B","Version":"1.0"},"SceneInfo":[
{"BezierCurveData":{"Anchors":[102,205,307,410,512,614,717,819,922],"KneePointX":0,"KneePointY":0},
 "LuminanceParameters":{"AverageRGB":1000,"LuminanceDistributions":{"DistributionIndex":[1,5,10,25,50,75,90,95,99],"DistributionValues":[0,10,100,500,1000,2000,3000,4000,5000]},"MaxScl":[8000,6000,4000]},
 "NumberOfWindows":1,"TargetedSystemDisplayMaximumLuminance":400,"SceneFrameIndex":0,"SceneId":0,"SequenceFrameIndex":0},
{"BezierCurveData":{"Anchors":[102,205,307,410,512,614,717,819,922],"KneePointX":0,"KneePointY":0},
 "LuminanceParameters":{"AverageRGB":1000,"LuminanceDistributions":{"DistributionIndex":[1,5,10,25,50,75,90,95,99],"DistributionValues":[0,10,100,500,1000,2000,3000,4000,5000]},"MaxScl":[8000,6000,4000]},
 "NumberOfWindows":1,"TargetedSystemDisplayMaximumLuminance":400,"SceneFrameIndex":1,"SceneId":0,"SequenceFrameIndex":1}]}
EOF
ffmpeg -hide_banner -loglevel error -y -f lavfi -i testsrc2=s=64x64:r=2:d=1 -pix_fmt yuv420p10le -c:v libx265 \
  -x265-params "dhdr10-info=hdr10plus.json:hdr10=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:max-cll=1000,400:log-level=error" \
  -f hevc hdr10plus.hevc
rm hdr10plus.json
