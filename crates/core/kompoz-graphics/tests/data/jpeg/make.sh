#!/usr/bin/env bash
# The JPEGs tests/jpeg.rs decodes (its hashes are of these files: run again, they may differ). Needs ImageMagick and
# libjpeg-turbo's cjpeg.
set -eu
cd "$(dirname "$0")"
T=$(mktemp -d)
trap 'rm -r "$T"' EXIT
magick ../../../../../../examples/showcase/kompozResources/drawable/mountains.jpg -resize 59x43\! -depth 8 "$T/p.ppm"
make() { # make <name> <cjpeg's options>
  cjpeg -quality 88 "${@:2}" -outfile "$1.jpg" "$T/p.ppm"
}
for s in 1x1 2x1 1x2 2x2 4x1 1x4 3x1; do
  make "$s" -sample "$s"
  make "${s}_progressive" -sample "$s" -progressive
done
make 2x2_optimized -sample 2x2 -optimize
make 2x2_restart -sample 2x2 -restart 3B
make 2x2_restart_row -sample 2x2 -restart 1
make 2x2_progressive_restart -sample 2x2 -progressive -restart 1
# (Chroma not subsampled in step with luma: 2x2, 1x2, 2x1.)
make mixed -sample 2x2,1x2,2x1
make gray -grayscale
make gray_progressive -grayscale -progressive
make rgb -rgb
make tables_16_bit -sample 2x2 -quality 2
printf '0;\n1;\n2;\n' >"$T/scans"
make 2x2_scans -sample 2x2 -scans "$T/scans"
printf '0;\n1 2;\n' >"$T/scans"
make 2x2_scans_restart -sample 2x2 -scans "$T/scans" -restart 5B
magick "$T/p.ppm" -colorspace CMYK -strip -sampling-factor 4:2:0 -quality 88 cmyk.jpg
magick "$T/p.ppm" -colorspace CMYK -strip -sampling-factor 4:4:4 -quality 88 -interlace JPEG cmyk_progressive.jpg
# Big enough to be decoded by several threads.
magick "$T/p.ppm" -resize 2304x2000\! -depth 8 "$T/big.ppm"
cjpeg -quality 30 -sample 2x2 -progressive -outfile big_progressive.jpg "$T/big.ppm"
