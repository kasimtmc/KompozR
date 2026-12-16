"""Writes the WebP test pictures of kompoz-graphics' downscale tests (stage 19 WP-K) into the directory given."""
import sys
import numpy as np
from PIL import Image

out = sys.argv[1]
rng = np.random.default_rng(1234)


def photo(w, h, seed):
    """Something like a photo: smooth gradients, blobs and a little noise."""
    r = np.random.default_rng(seed)
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    img = np.zeros((h, w, 3), np.float32)
    for c in range(3):
        acc = np.zeros((h, w), np.float32)
        for _ in range(6):
            fx, fy = r.uniform(0.002, 0.05, 2)
            px, py = r.uniform(0, 6.28, 2)
            acc += np.sin(x * fx + px) * np.cos(y * fy + py)
        img[..., c] = 128 + 60 * acc / 3
    img += r.normal(0, 6, img.shape)
    return np.clip(img, 0, 255).astype(np.uint8)


def alpha(w, h, seed):
    r = np.random.default_rng(seed)
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    a = 128 + 127 * np.sin(x * 0.05 + r.uniform(0, 3)) * np.cos(y * 0.07)
    a[: h // 5, :] = 0  # a band fully transparent
    a[-(h // 6):, :] = 255  # one opaque
    return np.clip(a, 0, 255).astype(np.uint8)


def rgba(w, h, seed):
    return np.dstack([photo(w, h, seed), alpha(w, h, seed + 1)])


Image.fromarray(photo(333, 177, 7)).save(f"{out}/lossy_odd.webp", quality=80)
Image.fromarray(rgba(333, 177, 9), "RGBA").save(f"{out}/lossy_alpha.webp", quality=75)
Image.fromarray(photo(301, 203, 5)).save(f"{out}/lossless_photo.webp", lossless=True)
Image.fromarray(rgba(129, 67, 15), "RGBA").save(f"{out}/lossless_alpha.webp", lossless=True)
for n in (2, 4, 16, 200):
    p = Image.fromarray(photo(157, 91, 11)).quantize(n).convert("RGB")
    p.save(f"{out}/lossless_pal{n}.webp", lossless=True)
# Bigger than the lossless window (2^20 pixels and a row): a tiled picture, its references far back.
tile = photo(97, 89, 13)
big = np.tile(tile, (1000 // 89 + 1, 1500 // 97 + 1, 1))[:1000, :1500]
Image.fromarray(big).save(f"{out}/lossless_big.webp", lossless=True)
# A big lossy photo (the memory and time test).
Image.fromarray(photo(3000, 2000, 21)).save(f"{out}/lossy_big.webp", quality=70)
# Animated: frames of other sizes and places, blended and not, disposed and not.
frames = []
base = photo(120, 90, 31)
for i in range(4):
    f = np.dstack([base, alpha(120, 90, 40 + i)])
    f = np.roll(f, i * 13, axis=1)
    frames.append(Image.fromarray(f, "RGBA"))
frames[0].save(f"{out}/animated_alpha.webp", save_all=True, append_images=frames[1:], duration=[50, 60, 70, 80],
               loop=0, lossless=False, quality=80, minimize_size=True, allow_mixed=True)
