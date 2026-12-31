#!/usr/bin/env python3
"""Makes kompoz-archive's zstd and xz reference files with the system's zstd and xz (zstd/, xz/, gnu.tar.xz and
gnu.tar.zst here). The inputs are made again by src/testdata.rs, the same way. Made with zstd 1.6.0 and xz 5.8.5."""
import os, subprocess, struct, sys

root = os.path.dirname(os.path.abspath(__file__))
WORDS = ["the", "archive", "kompoz", "folder", "entry", "zstd", "frame", "block", "match", "literal", "offset",
         "window", "huffman", "state", "table", "of", "and", "a", "to", "is", "in", "stream"]


def corpus(n, seed):
    x = seed
    out = bytearray()
    k = 0
    while len(out) < n:
        x = (x * 6364136223846793005 + 1442695040888963407) & (2**64 - 1)
        r = x >> 33
        if r % 17 == 0:
            out += str(r % 100000).encode()
        else:
            out += WORDS[r % len(WORDS)].encode()
        k += 1
        out += b"\n" if k % 12 == 0 else b" "
    return bytes(out[:n])


def noise(n, seed):
    x = seed
    out = bytearray()
    while len(out) < n:
        x = (x * 6364136223846793005 + 1442695040888963407) & (2**64 - 1)
        out.append(x >> 56)
    return bytes(out)


def run(cmd, data):
    return subprocess.run(cmd, input=data, stdout=subprocess.PIPE, check=True).stdout


inputs = {
    'text': corpus(150_000, 1),
    'noise': noise(20_000, 2),
    'short': corpus(20_000, 7),
    'zeros': bytes(150_000),
    'mixed': corpus(60_000, 3) + noise(10_000, 4) + bytes(40_000) + corpus(60_000, 5),
    'small': b"hello, zstd\n",
    'empty': b"",
}

z = os.path.join(root, 'zstd')
os.makedirs(z, exist_ok=True)
zfiles = {
    'text-1.zst': (['zstd', '-q', '-c', '-1'], 'text'),
    'text-3.zst': (['zstd', '-q', '-c', '-3'], 'text'),
    'text-19.zst': (['zstd', '-q', '-c', '-19'], 'text'),
    'short-long.zst': (['zstd', '-q', '-c', '--ultra', '-22', '--long=24'], 'short'),
    'short-nocheck.zst': (['zstd', '-q', '-c', '-5', '--no-check'], 'short'),
    'short-fast.zst': (['zstd', '-q', '-c', '--fast=5'], 'short'),
    'short-btultra.zst': (['zstd', '-q', '-c', '--zstd=strategy=9,wlog=17,hlog=16,clog=16,slog=6,mml=3,tlen=64'], 'text'),
    'noise.zst': (['zstd', '-q', '-c', '-3'], 'noise'),
    'zeros.zst': (['zstd', '-q', '-c', '-3'], 'zeros'),
    'mixed.zst': (['zstd', '-q', '-c', '-9'], 'mixed'),
    'small.zst': (['zstd', '-q', '-c'], 'small'),
    'empty.zst': (['zstd', '-q', '-c'], 'empty'),
}
for name, (cmd, what) in zfiles.items():
    open(os.path.join(z, name), 'wb').write(run(cmd, inputs[what]))
# (two frames, a skippable frame between them)
a = run(['zstd', '-q', '-c', '-3'], inputs['small'])
b = run(['zstd', '-q', '-c', '-3', '--no-check'], corpus(20_000, 6))
skip = struct.pack('<II', 0x184D2A53, 5) + b'12345'
open(os.path.join(z, 'frames.zst'), 'wb').write(a + skip + b)
# (a frame without its size in the header, streamed)
streamed = subprocess.run(['sh', '-c', 'cat | zstd -q -c -3'], input=inputs['mixed'], stdout=subprocess.PIPE, check=True).stdout
open(os.path.join(z, 'mixed-streamed.zst'), 'wb').write(streamed)

x = os.path.join(root, 'xz')
os.makedirs(x, exist_ok=True)
xfiles = {
    'text-6.xz': (['xz', '-c', '-6'], 'text'),
    'short-0.xz': (['xz', '-c', '-0'], 'short'),
    'short-9e.xz': (['xz', '-c', '-9e'], 'short'),
    'short-sha256.xz': (['xz', '-c', '-3', '--check=sha256'], 'short'),
    'short-crc32.xz': (['xz', '-c', '-3', '--check=crc32'], 'short'),
    'short-none.xz': (['xz', '-c', '-3', '--check=none'], 'short'),
    'short-blocks.xz': (['xz', '-c', '-3', '--block-size=6000'], 'short'),
    'short-x86.xz': (['xz', '-c', '--x86', '--lzma2=preset=3'], 'short'),
    'short-delta.xz': (['xz', '-c', '--delta=dist=4', '--lzma2=preset=3'], 'short'),
    'noise.xz': (['xz', '-c', '-6'], 'noise'),
    'mixed.xz': (['xz', '-c', '-6'], 'mixed'),
    'empty.xz': (['xz', '-c'], 'empty'),
}
for name, (cmd, what) in xfiles.items():
    open(os.path.join(x, name), 'wb').write(run(cmd, inputs[what]))
# (two streams, stream padding after each)
s1 = run(['xz', '-c', '-1'], inputs['small'])
s2 = run(['xz', '-c', '-1'], corpus(20_000, 6))
open(os.path.join(x, 'streams.xz'), 'wb').write(s1 + bytes(4) + s2 + bytes(8))

# (the tar fixture recompressed: the archive-level readers' tar.xz and tar.zst)
tar = subprocess.run(['gzip', '-dc', os.path.join(root, 'gnu.tar.gz')], stdout=subprocess.PIPE, check=True).stdout
open(os.path.join(root, 'gnu.tar.xz'), 'wb').write(run(['xz', '-c', '-6'], tar))
open(os.path.join(root, 'gnu.tar.zst'), 'wb').write(run(['zstd', '-q', '-c', '-19'], tar))
print('ok')
