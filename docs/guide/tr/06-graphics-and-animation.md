# 6. Grafik ve animasyon

## Çizim

`Canvas` (ve `Modifier.drawBehind`, `drawWithContent`, `drawWithCache`) bir `DrawScope` verir: çizgiler, dikdörtgenler, daireler, yaylar, yollar, resimler, metin, renk geçişleri; öğenin boyutunda, piksel cinsinden. KompozR'ın GPU çizicisi bunları Vulkan, Metal, WebGPU, (Windows'ta) Direct3D 11 ya da eski donanımda `gles` kütüphanesiyle OpenGL ES 3 ve WebGL 2 (10. bölüm) ile; kenarları yumuşatılmış yollar, bulanık gölgeler, katmanlar ve karıştırma kiplerine kadar çizer.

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

Rust'ta `DrawScope`'un yöntemleri Kotlin'in adlı bağımsız değişkenlerini `named_args!` ile alır (çizim kapanışı bir `#[kompozable]` gövdesi değildir); bir `Stroke`, `.into()` ile `style` olur.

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

`graphicsLayer` (saydamlık, ölçek, döndürme, kırpma, gölgeler, çizim efektleri), `Path` ve işlemleri, `ImageVector` ve Android'in vektör çizimleri, `ImageBitmap` (PNG, JPEG, WebP, GIF, BMP) ve renk uzayları Compose'daki gibi vardır.

Kendi boyayıcınız Compose'daki gibi yazılır: `object : Painter() { override val intrinsicSize … ; override fun DrawScope.onDraw() { … } }`; saydamlığı, renk süzgecini ya da yerleşim yönünü kendisi uyguluyorsa `applyAlpha`, `applyColorFilter` ve `applyLayoutDirection` da ezilir (`true` döndürerek); bıraktıkları için `draw` onu bir katmana koyar. Rust'ta bu `Painter` özelliğidir (`intrinsic_size`, `on_draw`, `apply_…` kancaları; `AppliedPaint` bir boyayıcının aldıklarını tutar). `Modifier.dropShadow` ve `innerShadow`, `ui.graphics.shadow`'un dp cinsinden `Shadow(radius = 8.dp, spread = …, offset = DpOffset(…), color = …)`'unu (Rust'ta `ShapeShadow`) ya da onu piksel olarak kuran bir bloğu alır.

## Resimler: çözme, ekran dışında çizme, kaydetme

Resimler gösterildikleri boyutta çözülür: `ImageRequestSize` (ve Coil'in istek boyutu) büyük bir fotoğrafın ikinin kuvvetleriyle küçültülerek çözülmesini sağlar; ekrana gidenin bir dokuya sığması için varsayılan olarak her yönde en çok 4096 px (Coil'in `maxBitmapSize`'ı). Bir fotoğrafı tam boyutunda düzenlemek için bunu isteyin: Rust'ta `ImageRequestSize::original()` (`decode_image(bytes, ImageRequestSize::original())`, BitmapFactory'nin `inSampleSize = 1`'i), bir Coil isteğinde ya da yükleyicisinde `maxBitmapSize(Size.ORIGINAL)`. `decode_image_oriented` bir kamera fotoğrafını EXIF yönünün dediği gibi dik çevirir.

Bir resim, dosyasının söylediği renklerde gösterilir: JPEG'in, PNG'nin ya da WebP'nin ICC profili (Display P3, Adobe RGB, ProPhoto RGB ve benzerleri), PNG'nin cICP, sRGB, gAMA ve cHRM parçaları; ayarlanacak bir şey yoktur. Hangisi olduğunu `colorSpace` söyler (Rust: `color_space()`). Pikselleri o renklerde kalır, çizici onları çizerken çevirir; bu yüzden Display P3 bir fotoğraf sRGB olan kadar hızlı çözülür, geniş renkleri de HDR çıkışındaki ya da geniş gamuttaki bir pencerede görünür: `Modifier.windowColorMode(ActivityInfo.COLOR_MODE_WIDE_COLOR_GAMUT)` (Android'in `Window.colorMode`'u), yerleşimi oradayken Android'de, macOS'ta ve web'de, ekran gösterebiliyorsa Display P3 ister. Bir fotoğraf görüntüleyici bunu ister; kareleri yarım kayan noktalı yaptığından, istemeyen bir pencere olduğu gibi kalır. `readPixels` ve `compress` sRGB verir. Uygulamanın elindeki ham pikseller de neyin içinde oldukları söylenirse aynı biçimde çizilir: `ImageBitmap::from_pixels_with_color_space(width, height, rgba, &ColorSpaces::DisplayP3)` ya da fotoğrafın kendi profiliyle `from_pixels_with_icc_profile` (Kotlin yazımında `ImageBitmap.fromPixelsWithColorSpace`, `fromPixelsWithIccProfile`); `from_pixels` onları sRGB sayar.

Daha küçük çözülen bir JPEG'in satırlarının ortalaması, her resminki gibi (aşağıda), çözülürken alınır; bir Coil isteğinde ya da yükleyicisinde `allowJpegDctScaling(true)` ile (isteğin seçimi yükleyicisininkinden önce gelir; Rust: `allow_jpeg_dct_scaling`, `decode_image` için `ImageRequestSize::with_jpeg_dct_scaling`), libjpeg'in `scale_denom`'u ve BitmapFactory'nin `inSampleSize`'ı gibi, çözülürken 1/2, 1/4 ya da 1/8'ine küçültülür. 37 MB'lik 8064 x 4536 bir fotoğraf o zaman 1/2'de yaklaşık yarı sürede, 1/4'te üçte birinde çözülür (tek masaüstü çekirdeğinde 340, 184 ve 130 ms). Resim iki yolda da aynı boyuttadır ve EXIF yönüne göre aynı biçimde çevrilir; pikselleri biraz farklıdır, bu yüzden her yolun resmi bellek önbelleğinde ayrıdır. Yalnız JPEG'ler içindir; web'de tarayıcının çözdüğü http(s) adreslerine etkisi yoktur.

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

Daha küçük istenen bir PNG, WebP, JPEG, GIF ya da BMP çözülürken satır satır küçültülür, yani hiçbir zaman bütünüyle bellekte olmaz: 1/8'e çözülen 3000 x 2000'lik bir PNG, JPEG ya da BMP 24 MB yerine en çok 0,4 ile 0,8 MB tutar, pikselleri de bütün resmin ortalamasıyla bitine kadar aynıdır. HEIC ve AVIF fotoğraflarını sistemin çözücüsü küçük çözer (Android'in BitmapFactory'si, Windows'un WIC'i, macOS'un ImageIO'su); dosyada istenenden küçük olmayan bir küçük resim varsa (bir telefonun HEIC'inde vardır) onun yerine o çözülür: bir PC'de 250 px'te gösterilen 4000 x 3000'lik bir HEIC 254 ms yerine 65 ms sürdü. İkisi için de ayarlanacak bir şey yoktur.

Elde yalnızca çözüldüğü bitmap (küçültülmüş bir bitmap) varken bir resmin kendi boyutu, hiçbir şey çözülmeden yalnızca dosyasının üstbilgisinden okunur — Android'in `BitmapFactory.Options(inJustDecodeBounds = true)`'su: `imageSize(path)` boyutu gösterildiği gibi, dosyanın EXIF yönü uygulanmış olarak verir (yan yatık saklanan bir fotoğrafın eni boyu yer değiştirir); JPEG, PNG, WebP, GIF, BMP, HEIC ve AVIF için; Android'de sistemin seçicisinden gelen bir `content://` URI'si için de. Dosyanın yalnızca baş kısmı okunur, aradakinin üstünden atlanır (ağ diskindeki 50 MB'lık bir fotoğraf birkaç küçük okumaya mal olur); resim olmayan bir dosya için sonuç yoktur. `imageSizeOfBytes(bytes)` aynısını baytlar için yapar; Rust'ta `image_size_of_reader` herhangi bir `Read + Seek`'ten okur, `decode_image_bounds(reader, policy)` de saklandığı haliyle boyutu, bir politikanın okuduğu yönü ve MIME türünü verir (BitmapFactory'nin `outWidth`, `outHeight`, `outMimeType`'ı). Yön, `decodeImageOriented`'ın bir resmi döndürdüğü kodla okunur; boyut, resmin tam çözüldüğündeki boyutudur.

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

Boyutun ne kadar tam tutturulacağı Coil'in `precision`'ıdır. Bir isteğin varsayılanı olan `Precision.EXACT` resmi tam çözülen boyuta getirir (`scale`'in dediği gibi içine sığdırarak ya da onu kaplayarak, büyüterek de): önce ikinin bir kuvvetiyle küçük çözer, kalanının ortalamasını alır; istek bir şey demediğinde `AsyncImage`'ın istediği `Precision.INEXACT` ikinin kuvvetinde kalır (resim en az o kadar büyüktür) ve çizerken ölçeklemeyi boyayıcıya bırakır. `ImageRequest.Builder(context).data(uri).size(300, 300).precision(Precision.EXACT)`, bir yükleyicinin istekleri için `ImageLoader.Builder(context).precision(…)` (Rust: `.precision(Precision::Exact)`). Coil olmadan `decodeImage(bytes, ImageRequestSize(300, 300, false).withExact(true))` 4000 x 3000'lik bir fotoğraf için 300 x 225 verir (Rust: `decode_image(&bytes, ImageRequestSize::new(300, 300, false).with_exact(true))`); `exactImageSize` bunun hangi boyut olduğunu söyler, `resizeExact` bir bitmap'i öyle yeniden örnekler.

Bir Ultra HDR fotoğraf (Android kameralarının yazdığı gibi kazanç haritalı bir JPEG), istek fazlasına izin vermedikçe SDR resmiyle gösterilir: bir Coil isteğinde ya da yükleyicisinde `allowHdr(true)` ile (Rust: `allow_hdr`, `decode_image` için `ImageRequestSize::with_allow_hdr`) ekranın o an gösterebildiği kadar parlaktır; fotoğraf oradayken penceresi, HDR videoda olduğu gibi HDR çıkışındadır. Tek fotoğraf gösteren bir görüntüleyici bunu ister, bir fotoğraf ızgarası istemez. Kırpma, yakınlaştırma ve EXIF yönü iki yolda da aynıdır; ekranda ya da platformda HDR yoksa SDR resmi gösterilir. Bir `ImageBitmap`'in kazanç haritası, Android'in `Bitmap.getGainmap`'i gibi `gainmap()`'tir (`set_gainmap` ona bir tane verir); `decode_gainmap` bir dosyanınkini bütünüyle okur.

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

Animasyonlu GIF'leri ve WebP'leri `AsyncImage` ve boyayıcılar, bir URI'den ya da baytlardan, her platformda KompozR'ın kendi çözücüleriyle oynatır: her kareyi dosyanın dediği kadar (10 ms ve daha kısasını, tarayıcılar gibi, 100 ms), dosyanın dediği kez. Yeni bir kare yalnızca çizilir (yeniden birleştirme de yerleşim de olmaz), hemen öncesinde bir işçi iş parçacığında çözülür; kaç kare olursa olsun bellekte iki kadarı durur. Çizilmediği yerde — kaydırılıp gittiğinde, pencere simge durumundayken, uygulama arka plandayken — durur, sonra kaldığı yerden sürer. İstekte coil-gif'teki gibi `repeatCount` (`ImageRequest.REPEAT_INFINITE`, varsayılan olarak `ENCODED_LOOP_COUNT`), `onAnimationStart`, `onAnimationEnd` vardır; bir istekte ya da yükleyicide `allowAnimation(false)` yalnız ilk kareyi gösterir. `decode_image` ilk kareyi verir; `ImageRequestSize::with_allow_animation(true)` ile ötekileri bitmap'in `animation()`'ı verir.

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

Bellek önbelleği bir resmi verisine göre tutar. Yerel bir dosyanınki (bir yol, `file://`, sağlayıcısı söylüyorsa `content://`) dosyanın değiştirilme zamanı ve boyutuyla tutulur: önbellekteki resim hemen gösterilir, dosyaya bir işçi iş parçacığında bakılır, değiştiyse yeniden yüklenir. Bir istekteki `memoryCacheKey("avatar-$version")` (Rust: `memory_cache_key`) verinin yerine geçen anahtardır; o zaman dosyaya bakılmaz.

Bir bitmap her yönde 32768 px'e, toplamda 2^28 piksele kadar her boyutta olabilir (çevresine çerçeve çizilmiş 50 MP'lik bir fotoğraf 8192 x 7000'dir): `ImageBitmap(width, height)` ve `Canvas(imageBitmap)` (Rust: `ImageBitmap::new`, `Canvas::from_image`), Android'in `Bitmap.createBitmap`'i ve `Canvas(bitmap)`'i gibi, bir `DrawScope`'un her şeyiyle ona çizer. Bir bitmap GPU dokusundan büyükse (KompozR'ın karoları en çok 4096 px'tir, aygıtın dokuları daha küçükse daha az) çizici ona karolar hâlinde, fark ettirmeden çizer, onu karolar hâlinde tutar ve çizer: her karoya çizim karonun köşesi kadar kaydırılarak gider, `pixels()` hepsini geri okur. Geri gelen, hepsini tutan tek bir dokunun verdiğidir, bit bit: bir bitmap'in çiziminin her pikseli bitmap'te bulunduğu yerden hesaplanır, resimlerin dokuları kaynaklarında bulundukları yerden okunur (ağlar ve perspektifteki şekiller dışında: sınırlara bakın). Bir dokuya sığmayan bir bitmap ekrana da karolarından çizilir (tek bir doku gibi örneklenerek), bir resim gölgelendiricisi içinse bir dokuya küçültülür. Bellek: pikseller (her biri 4 bayt: 8192 x 7000'de 229 MB), GPU tuttuğu sürece onun kopyası ve çizilen geri okunurken bir kopya daha; yüklemeler ve geri okumalar birkaç MB'lik bantlar hâlinde gider.

Bitmap'ler PNG ya da JPEG olarak yazılır: Android'in `Bitmap.compress`'i gibi `ImageBitmap.compress(CompressFormat.JPEG, quality, out)` (Rust'ta bir `io::Write`'a), baytlar için `encodeToByteArray(format, quality)`. JPEG temel (baseline) kipte, Android'in yazdığı gibi 4:2:0'dır (`JpegOptions.withSubsampling(ChromaSubsampling.Yuv444)` ile 4:4:4), libjpeg'in nicemleme tabloları kaliteye göre ölçeklenir; opak olmayan, Android'in önçarpımlı bitmap'lerindeki gibi siyahın üstüne yazılır. `bitmap.encodeJpeg(JpegOptions(quality).withExif(exif))` (ya da `encodeJpegWith(width, height, rgba, options)`) bir fotoğrafın EXIF bilgisini dosyaya koyar: `readExif(bytes)` onu asıl dosyadan alır, `exifWithOrientation(exif, ExifOrientation.NORMAL)` pikseller çevrildikten sonra onu dik olarak işaretler.

Bir bitmap üzerindeki tuvalin çizdiği, tuval giderken — deyiminin ya da bloğunun sonunda — bitmap'e ulaşır; pikselleri ondan sonra okuyun.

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

Bir JPEG, renklerinin ICC profilini ve bir kazanç haritasını da alır: `JpegOptions.withIccProfile(readIccProfile(photoFile))` bir bitmap'in piksellerini fotoğrafın kendi renklerinde yazar (örneğin Display P3; o olmadan sRGB; `encodeJpegWith` zaten o renklerde olan ham pikselleri alır), `withGainmap(gainmap)` onu bir Ultra HDR fotoğraf yapar; kazanç haritası bilmeyen, SDR resmi gösterir. `decodeGainmap(photoFile)` bir dosyanın kazanç haritasını saklandığı gibi, `withAllowHdr(true)` ile çözülen bir fotoğrafın `gainmap()`'i onunla birlikte çevrilmiş ve küçültülmüş olanı verir: `gainmapContents`'i, fotoğraf gibi kırpılacak, çevrilecek, bükülecek bir bitmap'tir.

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

## Animasyon

`animate*AsState`, hedefi her değiştiğinde bir değeri hedefine doğru canlandırır; `AnimatedVisibility` içeriği canlandırarak gösterip gizler.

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

Animasyon özelliği paylaşılır; bu yüzden Rust'ta `Arc` olarak verilir (`Arc::new(tween(300))`):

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

Compose'un animasyonunun hepsi vardır: `Animatable`, `updateTransition` ve `rememberInfiniteTransition`, yaylar, tween'ler, anahtar kareler ve sönümlenme, `AnimatedContent`, `Crossfade`, `animateContentSize` (ve `SmoothText` altındaki metinlerin kullandığı, KompozR'ın kendi `animateContentHeight`'ı: 5. bölüm), ortak öğeler (`SharedTransitionLayout`), canlandırılmış vektör çizimleri. Animasyonlar kare saatinde çalışır; bu yüzden sınamalar onları kare kare ilerletir (12. bölüm).
