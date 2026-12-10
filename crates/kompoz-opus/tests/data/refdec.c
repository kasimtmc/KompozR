// The tests' reference: packets decoded by the installed libopus's multistream decoder (48 kHz, float, channels
// in the mapping's order, no output gain).
// Input: u8 channels, u8 streams, u8 coupled, u8 mapping[channels], then records {u8 kind, u32 frames, u32 len,
// bytes}; kind 0 decodes, 1 conceals `frames` samples, 2 recovers `frames` samples from the packet's FEC.
// Output: per record u32 final range, u32 samples per channel, f32 samples[samples * channels].
#include <opus/opus_multistream.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
  if (argc != 3) return 2;
  FILE *in = fopen(argv[1], "rb"), *out = fopen(argv[2], "wb");
  if (!in || !out) return 1;
  unsigned char hdr[3], mapping[255];
  if (fread(hdr, 1, 3, in) != 3 || fread(mapping, 1, hdr[0], in) != hdr[0]) return 1;
  int channels = hdr[0], err;
  OpusMSDecoder *d = opus_multistream_decoder_create(48000, channels, hdr[1], hdr[2], mapping, &err);
  if (err != OPUS_OK) return 1;
  float *pcm = malloc(sizeof(float) * 5760 * channels);
  static unsigned char buf[1 << 20];
  unsigned char kind;
  unsigned int frames, len;
  while (fread(&kind, 1, 1, in) == 1) {
    if (fread(&frames, 4, 1, in) != 1 || fread(&len, 4, 1, in) != 1 || len > sizeof buf) return 1;
    if (fread(buf, 1, len, in) != len) return 1;
    int n;
    if (kind == 0) n = opus_multistream_decode_float(d, buf, len, pcm, 5760, 0);
    else if (kind == 1) n = opus_multistream_decode_float(d, NULL, 0, pcm, frames, 0);
    else n = opus_multistream_decode_float(d, buf, len, pcm, frames, 1);
    opus_uint32 rng = 0;
    opus_multistream_decoder_ctl(d, OPUS_GET_FINAL_RANGE(&rng));
    unsigned int un = n < 0 ? 0 : n;
    fwrite(&rng, 4, 1, out);
    fwrite(&un, 4, 1, out);
    fwrite(pcm, 4, un * channels, out);
  }
  fclose(out);
  return 0;
}
