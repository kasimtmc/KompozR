# 6. Graphics and animation

## Drawing

`Canvas` (and `Modifier.drawBehind`, `drawWithContent`, `drawWithCache`) gives a `DrawScope`: lines, rectangles, circles, arcs, paths, images, text, gradients, in pixels of the element's size. KompozR's GPU renderer draws them with Vulkan, Metal, WebGPU, (on Windows) Direct3D 11 or, with the `gles` library on old hardware, OpenGL ES 3 and WebGL 2 (part 10), with anti-aliased paths, blurred shadows, layers and blend modes.

<!-- example: kr/graphics_animation/gauge.kr -->
```kotlin
package guide.graphics

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.Offset
import dev.kompozr.graphics.Size
import dev.kompozr.graphics.Stroke
import dev.kompozr.graphics.StrokeCap
import dev.kompozr.graphics.dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

// A Canvas draws with DrawScope's functions, in pixels of its size.
@Kompozable
fun Gauge(fraction: Float) {
    Canvas(modifier = Modifier.size(96.dp)) {
        val width = 8.dp.toPx()
        drawCircle(Color.LightGray, radius = size.minDimension / 2 - width / 2, style = Stroke(width))
        drawArc(
            Color(0xFF6750A4),
            startAngle = -90f,
            sweepAngle = 360f * fraction,
            useCenter = false,
            topLeft = Offset(width / 2, width / 2),
            size = Size(size.width - width, size.height - width),
            style = Stroke(width, cap = StrokeCap.Round),
        )
    }
}
```

In Rust, `DrawScope`'s methods take Kotlin's named arguments through `named_args!` (the drawing closure isn't a `#[kompozable]` body), and a `Stroke` becomes the `style` with `.into()`.

<!-- example: rs/graphics_animation/gauge.rs -->
```rust
use kompoz::prelude::*;
use kompoz::ui::draw::DrawScope;

// A Canvas draws with DrawScope's methods, in pixels of its size.
#[kompozable]
pub fn Gauge(fraction: f32) {
    Canvas(
        Modifier.size(96.dp()),
        on_draw = |scope: &mut DrawScope| {
            let width = scope.to_px(8.dp());
            let size = scope.size();
            named_args!(scope.draw_circle(
                Color::LightGray,
                radius = size.min_dimension() / 2.0 - width / 2.0,
                style = Stroke(width).into(),
            ));
            named_args!(scope.draw_arc(
                Color(0xFF6750A4_i64),
                -90.0,
                360.0 * fraction,
                false,
                top_left = Offset::new(width / 2.0, width / 2.0),
                size = Size::new(size.width - width, size.height - width),
                style = Stroke(width, cap = StrokeCap::Round).into(),
            ));
        },
    );
}
```

`graphicsLayer` (alpha, scale, rotation, clips, shadows, render effects), `Path` and its operations, `ImageVector` and Android's vector drawables, `ImageBitmap` (PNG, JPEG, WebP, GIF, BMP) and color spaces are there as in Compose.

A painter of your own is written as Compose's: `object : Painter() { override val intrinsicSize … ; override fun DrawScope.onDraw() { … } }`, and `applyAlpha`, `applyColorFilter` and `applyLayoutDirection` overridden where it draws those itself (returning `true`); what it leaves, `draw` puts it in a layer for. In Rust it is the `Painter` trait (`intrinsic_size`, `on_draw`, the `apply_…` hooks; `AppliedPaint` keeps what a painter took). `Modifier.dropShadow` and `innerShadow` take `ui.graphics.shadow`'s `Shadow(radius = 8.dp, spread = …, offset = DpOffset(…), color = …)` in dp (Rust's `ShapeShadow`), or a block setting it in pixels.

## Images: decoding, drawing offscreen, saving

Images are decoded at the size they are shown at: `ImageRequestSize` (and Coil's request size) lets a big photo be decoded smaller, by a power of two, and at most 4096 px each way by default — Coil's `maxBitmapSize` — so that what goes to the screen fits a texture. To edit a photo at its full size, ask for it: `ImageRequestSize::original()` in Rust (`decode_image(bytes, ImageRequestSize::original())`, BitmapFactory's `inSampleSize = 1`), `maxBitmapSize(Size.ORIGINAL)` on a Coil request or loader. `decode_image_oriented` turns a camera's photo upright as its EXIF orientation says.

A picture is shown in the colors its file says: the ICC profile of a JPEG, PNG or WebP (Display P3, Adobe RGB, ProPhoto RGB and the like), a PNG's cICP, sRGB, gAMA and cHRM chunks; there is nothing to set. `colorSpace` tells which (Rust: `color_space()`). Its pixels stay in those colors and the renderer converts them as it draws, so a Display P3 photo decodes as fast as an sRGB one, and its wide colors show where a window is in HDR output or in a wide gamut: `Modifier.windowColorMode(ActivityInfo.COLOR_MODE_WIDE_COLOR_GAMUT)` (Android's `Window.colorMode`) asks for Display P3 while its layout is there, on Android, macOS and the web, where the display shows it. A photo viewer wants it; it costs half-float frames, so a window without it stays as it is. `readPixels` and `compress` give sRGB. Raw pixels an app has itself are drawn the same way when it says what they are in: `ImageBitmap::from_pixels_with_color_space(width, height, rgba, &ColorSpaces::DisplayP3)`, or `from_pixels_with_icc_profile` with a photo's own profile (`ImageBitmap.fromPixelsWithColorSpace`, `fromPixelsWithIccProfile` in Kotlin's syntax); `from_pixels` takes them as sRGB.

Where a JPEG is decoded smaller, its rows are averaged as they are decoded (as any picture's, below); with `allowJpegDctScaling(true)` on a Coil request or loader (the request's choice over its loader's; Rust: `allow_jpeg_dct_scaling`, `ImageRequestSize::with_jpeg_dct_scaling` for `decode_image`) it is scaled down to 1/2, 1/4 or 1/8 as it is decoded, as libjpeg's `scale_denom` and BitmapFactory's `inSampleSize` do. An 8064 x 4536 photo of 37 MB then takes about half the time at 1/2 and a third at 1/4 (340, 184 and 130 ms on one desktop core). The image is as big either way and turned by its EXIF orientation the same; its pixels differ a little, so each way has its own in the memory cache. It is for JPEGs only; on the web it does nothing to http(s) URLs, which the browser decodes.

<!-- example: kr/graphics_animation/photo.kr -->
```kotlin
package guide.graphics

import dev.kompozr.coil.*
import dev.kompozr.graphics.ContentScale
import dev.kompozr.runtime.Kompozable
import dev.kompozr.ui.Modifier

// A camera's photo in a gallery: a JPEG much bigger than its place, scaled down as it is decoded.
@Kompozable
fun GalleryPhoto(uri: String, modifier: Modifier = Modifier) {
    AsyncImage(
        model = ImageRequest.Builder(LocalPlatformContext.current)
            .data(uri)
            .allowJpegDctScaling(true)
            .build(),
        contentDescription = "Photo",
        modifier = modifier,
        contentScale = ContentScale.Crop,
    )
}
```

<!-- example: rs/graphics_animation/photo.rs -->
```rust
use kompoz::prelude::*;

// A camera's photo in a gallery: a JPEG much bigger than its place, scaled down as it is decoded.
#[kompozable]
pub fn GalleryPhoto(uri: String, #[default(Modifier)] modifier: Modifier) {
    AsyncImage(
        ImageRequest::Builder(&LocalPlatformContext.current()).data(uri).allow_jpeg_dct_scaling(true).build(),
        "Photo".to_string(),
        modifier = modifier,
        content_scale = ContentScale::Crop,
    );
}
```

A PNG, WebP, JPEG, GIF or BMP asked for smaller is scaled down a row at a time as it is decoded, so it is never in memory whole: a 3000 x 2000 PNG, JPEG or BMP decoded to 1/8 holds 0.4 to 0.8 MB at most rather than 24 MB, and its pixels are those of the whole picture averaged, to the bit. HEIC and AVIF photos are decoded smaller by the system's decoder (Android's BitmapFactory, Windows' WIC, macOS' ImageIO), and where the file has a thumbnail at least as big as asked — a phone's HEIC has one — that is decoded in its place: on one PC a 4000 x 3000 HEIC shown at 250 px took 65 ms rather than 254 ms. Nothing is to be set for either.

An image's own size, where only the bitmap it is decoded to is at hand (a scaled down one), is read from its file's header alone, nothing decoded — Android's `BitmapFactory.Options(inJustDecodeBounds = true)`: `imageSize(path)` gives the size as shown, the file's EXIF orientation applied (a photo stored on its side is the other way round), for JPEG, PNG, WebP, GIF, BMP, HEIC and AVIF; on Android a `content://` URI from the system's picker too. Only the head of the file is read, what lies between seeked past (a 50 MB photo on a network disk costs a few small reads); none for what isn't an image. `imageSizeOfBytes(bytes)` is the same for bytes; in Rust `image_size_of_reader` reads any `Read + Seek`, and `decode_image_bounds(reader, policy)` gives the size as stored, the orientation as a policy reads it and the MIME type (BitmapFactory's `outWidth`, `outHeight`, `outMimeType`). The orientation is read by the code `decodeImageOriented` turns a picture by, so the size is the one its full decode has.

<!-- example: kr/graphics_animation/resolution.kr -->
```kotlin
package guide.graphics

import dev.kompozr.graphics.*

// A file's "Resolution" row in its details: the picture's size as shown (a camera's portrait photo, stored on its
// side, turned by its EXIF orientation), read from the file's header alone, nothing decoded. Null for what isn't an
// image.
fun resolution(path: String): String? {
    val size = imageSize(path) ?: return null
    return "${size.width} × ${size.height}"
}
```

<!-- example: rs/graphics_animation/resolution.rs -->
```rust
use kompoz::graphics::*;

// A file's "Resolution" row in its details: the picture's size as shown (a camera's portrait photo, stored on its
// side, turned by its EXIF orientation), read from the file's header alone, nothing decoded. None for what isn't an
// image.
pub fn resolution(path: &str) -> Option<String> {
    let size = image_size(path)?;
    Some(format!("{} × {}", size.width, size.height))
}
```

How exactly the size is met is Coil's `precision`. `Precision.EXACT`, a request's default, makes the image exactly the size resolved — fitted in it or covering it as `scale` says, scaled up too — by decoding it smaller by a power of two first, then averaging the rest; `Precision.INEXACT`, what `AsyncImage` asks when the request says nothing, keeps the power of two (the image at least that big) and lets the painter scale it as it draws. `ImageRequest.Builder(context).data(uri).size(300, 300).precision(Precision.EXACT)`, or `ImageLoader.Builder(context).precision(…)` for a loader's requests (Rust: `.precision(Precision::Exact)`). Without Coil, `decodeImage(bytes, ImageRequestSize(300, 300, false).withExact(true))` gives 300 x 225 for a 4000 x 3000 photo (Rust: `decode_image(&bytes, ImageRequestSize::new(300, 300, false).with_exact(true))`); `exactImageSize` says what size that is, `resizeExact` resamples a bitmap so.

An Ultra HDR photo (a JPEG with a gain map, as Android's cameras write) is shown as its SDR picture unless the request allows more: with `allowHdr(true)` on a Coil request or loader (Rust: `allow_hdr`, `ImageRequestSize::with_allow_hdr` for `decode_image`) it is as bright as the display shows now, its window in HDR output while the photo is there, as for an HDR video. A viewer of one photo wants that, a grid of them doesn't. Crop, zoom and the EXIF orientation are the same either way, and where the display or the platform has no HDR it is the SDR picture. An `ImageBitmap`'s gain map is `gainmap()` (`set_gainmap` gives it one), as Android's `Bitmap.getGainmap`; `decode_gainmap` reads a file's whole.

<!-- example: kr/graphics_animation/viewed.kr -->
```kotlin
package guide.graphics

import dev.kompozr.coil.*
import dev.kompozr.graphics.ContentScale
import dev.kompozr.lifecycle.ActivityInfo
import dev.kompozr.runtime.Kompozable
import dev.kompozr.ui.*

// One photo, looked at: an Ultra HDR one as bright as the display shows it, a Display P3 one in all its colors.
@Kompozable
fun ViewedPhoto(uri: String, modifier: Modifier = Modifier) {
    AsyncImage(
        model = ImageRequest.Builder(LocalPlatformContext.current)
            .data(uri)
            .allowHdr(true)
            .build(),
        contentDescription = "Photo",
        modifier = modifier.windowColorMode(ActivityInfo.COLOR_MODE_WIDE_COLOR_GAMUT),
        contentScale = ContentScale.Fit,
    )
}
```

<!-- example: rs/graphics_animation/viewed.rs -->
```rust
use kompoz::prelude::*;

// One photo, looked at: an Ultra HDR one as bright as the display shows it, a Display P3 one in all its colors.
#[kompozable]
pub fn ViewedPhoto(uri: String, #[default(Modifier)] modifier: Modifier) {
    AsyncImage(
        ImageRequest::Builder(&LocalPlatformContext.current()).data(uri).allow_hdr(true).build(),
        "Photo".to_string(),
        modifier = modifier.window_color_mode(ActivityInfo::COLOR_MODE_WIDE_COLOR_GAMUT),
        content_scale = ContentScale::Fit,
    );
}
```

Animated GIFs and WebPs are played by `AsyncImage` and the painters, from a URI or bytes, on every platform by KompozR's own decoders: each frame for as long as the file says (one of 10 ms or less for 100, as browsers do), as many times as it says. A new frame is only drawn (no recomposition, no layout), decoded on a worker thread just before; two or so are in memory however many there are. It stops where it isn't drawn — scrolled away, the window minimized, the app in the background — and goes on from there. As coil-gif has them on a request: `repeatCount` (`ImageRequest.REPEAT_INFINITE`, `ENCODED_LOOP_COUNT` by default), `onAnimationStart`, `onAnimationEnd`; `allowAnimation(false)` on a request or loader shows the first frame alone. `decode_image` gives the first frame; with `ImageRequestSize::with_allow_animation(true)` the bitmap's `animation()` gives the others.

<!-- example: kr/graphics_animation/sticker.kr -->
```kotlin
package guide.graphics

import dev.kompozr.coil.*
import dev.kompozr.runtime.Kompozable
import dev.kompozr.ui.Modifier

// An animated sticker (a GIF or a WebP) played twice, then told of; where `still`, its first frame alone.
@Kompozable
fun Sticker(uri: String, still: Boolean, onPlayed: () -> Unit, modifier: Modifier = Modifier) {
    AsyncImage(
        model = ImageRequest.Builder(LocalPlatformContext.current)
            .data(uri)
            .allowAnimation(!still)
            .repeatCount(1)
            .onAnimationEnd { onPlayed() }
            .build(),
        contentDescription = "Sticker",
        modifier = modifier,
    )
}
```

<!-- example: rs/graphics_animation/sticker.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

// An animated sticker (a GIF or a WebP) played twice, then told of; where `still`, its first frame alone.
#[kompozable]
pub fn Sticker(uri: String, still: bool, on_played: Rc<dyn Fn()>, #[default(Modifier)] modifier: Modifier) {
    AsyncImage(
        ImageRequest::Builder(&LocalPlatformContext.current())
            .data(uri)
            .allow_animation(!still)
            .repeat_count(1)
            .on_animation_end(move || on_played())
            .build(),
        "Sticker".to_string(),
        modifier = modifier,
    );
}
```

The memory cache keeps an image by its data. A local file's (a path, `file://`, `content://` where its provider tells) goes with the file's modified time and size: the cached image is shown at once, the file looked at on a worker thread, and loaded again if it changed. `memoryCacheKey("avatar-$version")` on a request (Rust: `memory_cache_key`) is the key in the data's place, and the file isn't looked at then.

A bitmap can be any size up to 32768 px each way and 2^28 pixels in all (a 50 MP photo with a frame round it is 8192 x 7000): `ImageBitmap(width, height)` and `Canvas(imageBitmap)` (Rust: `ImageBitmap::new`, `Canvas::from_image`) draw into it with everything a `DrawScope` has, as Android's `Bitmap.createBitmap` and `Canvas(bitmap)` do. Where a bitmap is bigger than a GPU texture (KompozR's tiles are at most 4096 px, less where the device's textures are smaller), the renderer draws into it, keeps it and draws it in tiles, transparently: each tile gets the drawing moved by its corner, and `pixels()` reads all of it back. What comes back is what one texture of all of it makes, bit for bit: each pixel of a bitmap's drawing is worked out from where it is in the bitmap, and images' texels are fetched where they are in their source (meshes and shapes in perspective aside: see the limits). A bitmap too big for a texture is drawn on the screen from its tiles too (sampled as one texture would be), or scaled down to one for an image shader. Memory: the pixels (4 bytes each: 229 MB at 8192 x 7000), the GPU's copy while it keeps it, and one more copy while what was drawn is read back; uploads and readbacks go in bands of a few MB.

Bitmaps are written as PNG or JPEG: `ImageBitmap.compress(CompressFormat.JPEG, quality, out)` as Android's `Bitmap.compress` (into an `io::Write` in Rust), `encodeToByteArray(format, quality)` for the bytes. JPEG is baseline, 4:2:0 as Android writes it (4:4:4 with `JpegOptions.withSubsampling(ChromaSubsampling.Yuv444)`), libjpeg's quantization tables scaled by the quality; what isn't opaque is written over black, as Android's premultiplied bitmaps are. `bitmap.encodeJpeg(JpegOptions(quality).withExif(exif))` (or `encodeJpegWith(width, height, rgba, options)`) puts a photo's EXIF metadata into the file: `readExif(bytes)` takes it from the original, and `exifWithOrientation(exif, ExifOrientation.NORMAL)` marks it upright once the pixels were turned.

What a canvas over a bitmap draws reaches the bitmap as the canvas goes — at the end of its statement or block —, so read the pixels after it.

<!-- example: kr/graphics_animation/framed.kr -->
```kotlin
package guide.graphics

import dev.kompozr.graphics.*
import dev.kompozr.ui.Canvas
import dev.kompozr.ui.Paint

// A photo at its full size with a frame round it, written as a JPEG with the photo's EXIF metadata (marked
// upright: its pixels were turned as it said). A bitmap bigger than the GPU's textures is drawn in tiles.
fun framed(photoFile: ByteArray, border: Int): ByteArray? {
    val photo = decodeImageOriented(photoFile, ImageRequestSize.original(), ExifOrientationPolicy.RespectAll)
        ?: return null
    val width = photo.width + 2 * border
    val height = photo.height + 2 * border
    val framed = ImageBitmap(width, height)
    // (What a canvas draws reaches the bitmap as the canvas goes: here, at the end of the statement.)
    Canvas(framed).apply {
        drawRect(Rect(0f, 0f, width.toFloat(), height.toFloat()), Paint().apply { color = Color.White })
        drawImage(photo, Offset(border.toFloat(), border.toFloat()), Paint())
    }
    val exif = readExif(photoFile)?.let { exifWithOrientation(it, ExifOrientation.NORMAL) }
    return framed.encodeJpeg(JpegOptions(92).withExif(exif))
}
```

<!-- example: rs/graphics_animation/framed.rs -->
```rust
use kompoz::graphics::colorspace::ColorSpaces;
use kompoz::graphics::*;
use kompoz::ui::draw::{Canvas, Paint};

// A photo at its full size with a frame round it, written as a JPEG with the photo's EXIF metadata (marked
// upright: its pixels were turned as it said). A bitmap bigger than the GPU's textures is drawn in tiles.
pub fn framed(photo_file: &[u8], border: i32) -> Option<Vec<u8>> {
    let photo = decode_image_oriented(photo_file, ImageRequestSize::original(), ExifOrientationPolicy::RespectAll)?;
    let (width, height) = (photo.width() + 2 * border, photo.height() + 2 * border);
    let framed = ImageBitmap::new(width, height, ImageBitmapConfig::Argb8888, true, &ColorSpaces::Srgb);
    {
        let mut canvas = Canvas::from_image(&framed);
        let all = Rect::new(0.0, 0.0, width as f32, height as f32);
        canvas.draw_rect(all, &Paint { color: Color::White, ..Paint::default() });
        canvas.draw_image(&photo, Offset::new(border as f32, border as f32), &Paint::default());
    }
    let exif = read_exif(photo_file).and_then(|exif| exif_with_orientation(&exif, ExifOrientation::NORMAL));
    framed.encode_jpeg(&JpegOptions::new(92).with_exif(exif))
}
```

A JPEG also takes the ICC profile its colors are in and a gain map: `JpegOptions.withIccProfile(readIccProfile(photoFile))` writes a bitmap's pixels in the photo's own colors (Display P3, say; without it, sRGB; `encodeJpegWith` takes raw pixels that are in them already), and `withGainmap(gainmap)` makes it an Ultra HDR photo, which what knows nothing of gain maps shows as the SDR picture. `decodeGainmap(photoFile)` gives a file's gain map as it is stored, `gainmap()` on a photo decoded with `withAllowHdr(true)` the one turned and scaled with it: its `gainmapContents` is a bitmap to crop, turn and warp as the photo.

<!-- example: kr/graphics_animation/cropped.kr -->
```kotlin
package guide.graphics

import dev.kompozr.graphics.*
import dev.kompozr.ui.Canvas
import dev.kompozr.ui.Paint

// A part of a photo written as a JPEG: an Ultra HDR one stays one, its gain map (a smaller picture of its own,
// stretched over the photo) cropped the same, and a photo in colors of its own (a phone's, Display P3) is written in
// them, with its profile.
fun cropped(photoFile: ByteArray, left: Float, top: Float, width: Float, height: Float): ByteArray? {
    val size = ImageRequestSize.original().withAllowHdr(true)
    val photo = decodeImageOriented(photoFile, size, ExifOrientationPolicy.RespectAll) ?: return null
    fun part(of: ImageBitmap): ImageBitmap {
        val x = of.width.toFloat() / photo.width.toFloat()
        val y = of.height.toFloat() / photo.height.toFloat()
        val part = ImageBitmap((width * x).toInt(), (height * y).toInt())
        Canvas(part).drawImage(of, Offset(-left * x, -top * y), Paint())
        return part
    }
    val gainmap = photo.gainmap()?.let { it.withGainmapContents(part(it.gainmapContents)) }
    val exif = readExif(photoFile)?.let { exifWithOrientation(it, ExifOrientation.NORMAL) }
    val options = JpegOptions(92).withExif(exif).withIccProfile(readIccProfile(photoFile))
    return part(photo).encodeJpeg(options.withGainmap(gainmap))
}
```

<!-- example: rs/graphics_animation/cropped.rs -->
```rust
use kompoz::graphics::colorspace::ColorSpaces;
use kompoz::graphics::*;
use kompoz::ui::draw::{Canvas, Paint};

// A part of a photo written as a JPEG: an Ultra HDR one stays one, its gain map (a smaller picture of its own,
// stretched over the photo) cropped the same, and a photo in colors of its own (a phone's, Display P3) is written in
// them, with its profile.
pub fn cropped(photo_file: &[u8], left: f32, top: f32, width: f32, height: f32) -> Option<Vec<u8>> {
    let size = ImageRequestSize::original().with_allow_hdr(true);
    let photo = decode_image_oriented(photo_file, size, ExifOrientationPolicy::RespectAll)?;
    let part = |of: &ImageBitmap| {
        let x = of.width() as f32 / photo.width() as f32;
        let y = of.height() as f32 / photo.height() as f32;
        let (w, h) = ((width * x) as i32, (height * y) as i32);
        let part = ImageBitmap::new(w, h, ImageBitmapConfig::Argb8888, true, &ColorSpaces::Srgb);
        Canvas::from_image(&part).draw_image(of, Offset::new(-left * x, -top * y), &Paint::default());
        part
    };
    let gainmap = photo.gainmap().map(|map| {
        let contents = part(&map.gainmap_contents);
        map.with_gainmap_contents(contents)
    });
    let exif = read_exif(photo_file).and_then(|exif| exif_with_orientation(&exif, ExifOrientation::NORMAL));
    let options = JpegOptions::new(92).with_exif(exif).with_icc_profile(read_icc_profile(photo_file));
    part(&photo).encode_jpeg(&options.with_gainmap(gainmap))
}
```

## Animation

`animate*AsState` animates a value to its target each time the target changes; `AnimatedVisibility` animates content in and out.

<!-- example: kr/graphics_animation/expand.kr -->
```kotlin
package guide.graphics

import dev.kompozr.animation.AnimatedVisibility
import dev.kompozr.animation.animateColorAsState
import dev.kompozr.animation.animateDpAsState
import dev.kompozr.animation.tween
import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.ui.testTag

@Kompozable
fun ExpandingCard() {
    var open by remember { mutableStateOf(false) }
    // A value animated to its target whenever the target changes.
    val color by animateColorAsState(if (open) Color(0xFFD0BCFF) else Color(0xFFE7E0EC), tween(300))
    val padding by animateDpAsState(if (open) 24.dp else 12.dp)
    Column(
        modifier = Modifier.testTag("card").background(color).clickable { open = !open }.padding(padding),
    ) {
        Text("Details")
        // Content that comes in and goes out with a transition (fade and expand by default).
        AnimatedVisibility(visible = open) {
            Text("Shown when open")
        }
    }
}
```

An animation spec is shared, so in Rust it is given as an `Arc` (`Arc::new(tween(300))`):

<!-- example: rs/graphics_animation/expand.rs -->
```rust
use kompoz::prelude::*;
use std::sync::Arc;

#[kompozable]
pub fn ExpandingCard() {
    let mut open = remember(mutable_state_of(false));
    // A value animated to its target whenever the target changes.
    let color =
        animate_color_as_state(if open { Color(0xFFD0BCFF_i64) } else { Color(0xFFE7E0EC_i64) }, Arc::new(tween(300)));
    let padding = animate_dp_as_state(if open { 24.dp() } else { 12.dp() });
    Column(
        modifier = Modifier
            .test_tag("card")
            .background(color.get())
            .clickable(on_click = { open = !open })
            .padding(padding.get()),
        content = {
            Text("Details");
            // Content that comes in and goes out with a transition (fade and expand by default).
            AnimatedVisibility(open, content = { Text("Shown when open") });
        },
    );
}
```

All of Compose's animation is there: `Animatable`, `updateTransition` and `rememberInfiniteTransition`, springs, tweens, keyframes and decay, `AnimatedContent`, `Crossfade`, `animateContentSize` (and KompozR's own `animateContentHeight`, which texts under a `SmoothText` use: part 5), shared elements (`SharedTransitionLayout`), animated vector drawables. Animations run on the frame clock, so tests step them frame by frame (part 12).
