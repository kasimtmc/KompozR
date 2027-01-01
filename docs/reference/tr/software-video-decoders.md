# Yazılım video çözücüleri: VP8 ve VP9

Bir platformun, videonun biçimi için kendi çözücüsü yoksa oynatıcının uygulamanın içinde bir çözücüye ihtiyacı vardır. KompozR'ın kendi çözücüleri var; biçimlerin belirtimlerinden Rust ile yazıldı: `kompoz-vpx`, VP8'i (RFC 6386) ve VP9'u (VP9 Bitstream & Decoding Process Specification) çözer. İçinde C kodu da başka bir çözücünün kaynağı da yoktur; KompozR'ın çalıştığı her platformda, web dahil, yalnızca `cargo` ile derlenir.

## Neyi çözerler

- **VP8**: biçimin bütün özellikleri: anahtar ve ara kareler, işaret eğilimli altın ve alt-ref başvuruları, bölütleme, jeton bölümleri, olağan ve basit döngü süzgeçleri, dört sürümün dördü de. VP8'in saydamlığı (WebM'in `BlockAdditional`'ı) ikinci bir VP8 akışıdır: ikinci bir çözücüyle çözün.
- **VP9**: 0'dan 3'e profiller: 8, 10 ve 12 bit; 4:2:0, 4:2:2, 4:4:0 ve 4:4:4 (ve G, B, R düzlemleri olarak saklanan sRGB); bütün iç ve ara kipler, bileşik öngörü, başka boyuttaki başvurular (ölçekli öngörü), bölütleme, döngü süzgeci, kayıpsız kareler, döşemeler, üst kareler (gizli alt-ref kareleri), `show_existing_frame`, yalnız iç kareler, boyut ve biçim değişiklikleri.

İkisi de biçimlerin başvuru çözücüsü libvpx ile bit bit aynıdır: sınamalar libvpx'in kodlayıcısıyla (ffmpeg ve `vpxenc` üzerinden, pek çok ayarla) akışlar kodlar ve çözülen her karenin MD5'ini libvpx'in kendi çözümüyle karşılaştırır. Küçük akışlar MD5'leriyle birlikte depoda tutulur; böylece denetimin bir kısmı ffmpeg olmadan da çalışır.

## Kullanımı

```rust
let mut decoder = kompoz_vpx::Vp9Decoder::new(); // ya da Vp8Decoder::new()
for packet in packets {
    // Kaptan bir paket (bir üst kare tek pakettir) girer, gösterilecek en çok bir kare çıkar.
    if let Some(frame) = decoder.decode(&packet)? {
        // frame.data: üç düzlemin baytları, paylaşılan tek bir arabellekte; frame.planes[i]: konum, adım, boyut.
    }
}
// Akışın sonunda: kare paralel bir VP9 çözücüsünün hâlâ tuttuğu kareler.
while let Some(frame) = decoder.flush() { /* yukarıdaki gibi */ }
decoder.reset(); // bir atlamadan sonra: sonraki kare bir anahtar kare olmalıdır
```

VP9'un `new()`'ü, makinede iki ya da daha çok iş parçacığı varsa kare paralel çözer (aşağıda); bu yüzden her kareyi bir iki paket geç verir. Kareleri gösterim zamanlarıyla eşleyen bir oynatıcı her paketin zamanını etiket olarak verir (`decode_tagged(&packet, pts)` ve `flush_tagged()`), her kareyi de onu gösteren paketin zamanıyla geri alır.

Bir `Frame` düzlemsel Y'CbCr'dir, üst satır önce: 8 bitlik örnekler birer bayt, 10 ve 12 bitlikler ikişer bayt (küçük sonlu, değer alt bitlerde). Düzlemleri bir GPU video karesinin olduğu gibi aldığı biçimdedir; işlemcide renk dönüşümü yapılmaz. Kare ayrıca bit derinliğini, alt örneklemeyi, renk uzayını (ITU-T H.273 kod noktalarıyla), aralığın tam olup olmadığını, VP9'un resmin gösterilmesini istediği boyutu ve anahtar kare olup olmadığını söyler. Bir kareyi kopyalamak ucuzdur (arabellek paylaşılır); çözücü bir arabelleği hiçbir kare tutmadığında yeniden kullanır. Boş bir paket (kodlayıcının düşürdüğü bir kare) son kareyi `repeated` diye işaretlenmiş olarak yeniden verir.

İki çözücü de iş parçacıkları kullanır (kaç tane olacağını `Vp9Decoder::with_threads(n)` ve `Vp8Decoder::with_threads(n)` belirler, 1 hepsini çağıranın iş parçacığında tutar; `new()` 8'e kadar kendisi seçer). Çözücü iş parçacıklarını kareden kareye elinde tutar: her kare için yeniden başlatılan iş parçacıkları bir telefonun yavaş çekirdeklerinde başlıyor, birlikte tek iş parçacığından yavaş kalıyordu. `new()` ve oynatıcı, makinede kaç hızlı çekirdek varsa o kadar iş parçacığı alır (`kompoz_cpus::fast_cores()`: bir telefonun ya da karma bir işlemcinin yavaş çekirdekleri sayılmaz); VP8 en çok 4. Sekiz çekirdeğinden altısı hızlı bir telefonda (1080p): tek simge bölümlü VP8 4 iş parçacığında saniyede 135, 6'da 47-60, 8'de 32-37 kare çözdü (bir karenin iş parçacıkları birbirini bekler ve dördün ötesinde satırların el değiştirmesi getirdiğinden çok götürür), sekiz bölümlüsü 94-98, 96-115 ve 88-93; kare paralel VP9 (`Vp9Decoder::new()`) 116, 156-158 ve 146-155; AV1 234, 290-296 ve 279-281 (SVT-AV1'in akışı: 184-190, 228-236 ve 151-153). VP9 bir karenin döşeme sütunlarını ayrı iş parçacıklarında, süper blok satırı satırı çözer; döşeme sütunundan çok iş parçacığı varsa (libvpx'in satır çoklu iş parçacığı), her döşeme sütununun iş parçacığı yalnızca bloklarını ayrıştırır, her iş parçacığı da ayrıştırılan süper blok satırlarını yeniden kurar, birkaç satırı birden. VP8 çağıranın iş parçacığında çözer; akışta birkaç simge bölümü varsa ve dört ya da daha çok iş parçacığı varsa, libvpx gibi iş parçacıklarının yarısı makro blok satırlarını aynı anda çözer (bir bölüme en çok bir). `Vp9Decoder::with_frame_parallel(n)` ayrıca, libvpx'in kare işçileri gibi kareleri örtüştürür: çözücü `n - 1` iş parçacığını elinde tutar, çağıranın iş parçacığı her kareyi ayrıştırıp onlara verir, onlar da karenin süper blok satırlarını, önceki kareler hâlâ yeniden kurulurken yeniden kurup süzer. Her öngörü, başvuru karesinden okuduğu satırlar son hâlini alana dek (süzülmüş, alttaki satır da) bekler. Hâlâ çözülen bir kare örneklerini süper blok satırlarında tutar, her döşeme sütununun payı kendi arabelleğinde. Bir pay üzerinde çalışan iş parçacığı ona sahiptir; satır son hâlini alınca, ondan öngören kareler için salt okunur yayımlanır ve karenin arabelleğine kopyalanır. Bir başvurunun satırlarını bekleyen iş parçacığı bu arada eski karelerin işini yapar; böylece hiçbir iş parçacığı kimsenin yapmadığı bir işi beklemez. Aynı anda iki kare çözer (altı iş parçacığından itibaren üç), bu yüzden bir kareyi geride tutar (altı iş parçacığından itibaren iki): `decode` daha önceki bir paketin gösterdiği kareyi döndürür, akışın sonunda `flush` kalanları verir, `reset` çözülmekte olanı durdurur. `new()`'ün kullandığı `Vp9Decoder::with_threads_auto(n)` iki iş parçacığından itibaren böyle çözer; ölçülenlerde (aşağıda) hızlı olan yol buydu. `with_threads(n)` düz çözmeyi korur (bir kare girer, resmi çıkar); bir çözücünün nasıl çalıştığını `is_frame_parallel()` söyler. İkisi de çözülen her satırı döngü süzgecine verir; süzgeç öteki iş parçacıklarında aynı anda, satırlardan bir dalga cephesi olarak çalışır (libvpx'in iş parçacıkları gibi, her satır en çok üstündeki satırın bitirdiği bloğun gerisindedir); böylece karenin süzülmesi çözülmesiyle örtüşür. Her iş parçacığı sayısı aynı, bit bit doğru kareleri verir. Döngü süzgeçleri, libvpx'in SIMD süzgeçleri gibi, bir süper bloğun (makro bloğun) bir kenarını bütünüyle bir kerede işler, her örnek kendi süzgeciyle. Sıcak döngüler derleyicinin onları vektörleştireceği biçimde yazıldı; x86-64'te AVX2 için derlenmiş bir kopya, işlemcide AVX2 varsa çalışır, AArch64 NEON kullanır, webde ise uygulama `-C target-feature=+simd128` ile derlendiğinde WebAssembly'nin SIMD'si kullanılır.

Hız, 1, 2, 4 ve 8 iş parçacığında saniyedeki kare sayısı (VP9 iki iş parçacığından itibaren `new()`'ün çözdüğü gibi kare paralel; ayraç içinde düz `with_threads`). Bir masaüstü x86-64'te (16 iş parçacığı, AVX2), makine başka işlerle meşgulken: 4 döşeme sütunlu 1080p VP9 60, 94, 151, 206 (düz 93, 147, 158); tek döşeme sütunlu 74, 118, 165, 170 (düz 116, 149, 148); 4 döşeme sütunlu 4K 20, 30, 43, 61 (düz 30, 40, 60), tek sütunlu 19, 27, 37, 57 (düz 30, 38, 54); tek simge bölümlü 1080p VP8 152, 161, 212, 203, sekiz bölümlü 104, 131, 167, 217. Bir telefonda (Snapdragon 8 Gen 3, 8 çekirdek; en hızlı çekirdeği telefonun güç ve ısı sınırlarıyla 2,25-2,75 GHz'e sınırlı): 4 döşeme sütunlu 1080p VP9 47, 56, 111, 147 (düz 25, 41, 34); tek döşeme sütunlu 57, 66, 105, 123 (düz 27, 30, 36); 4 döşeme sütunlu 4K 16, 23, 38, 50 (düz 16, 24, 18), tek sütunlu 10, 18, 34, 46 (düz 13, 13, 14). Telefonun düz sayıları her kare için başlatılan iş parçacıklarıyla ölçüldü; böyle bir iş parçacığı yavaş bir çekirdekte başladığı için tek iş parçacığından yavaştılar (sekiz bölümlü VP8 de öyle: tek iş parçacığında saniyede 44 kare, 2, 4, 8'de 32, 26, 30). Çözücüler iş parçacıklarını, kare paralel çözmenin yaptığı gibi, kareden kareye elinde tutar; iş parçacıkları tutulduğundaki sayılar yukarıdaki paragraftakilerdir. Bir platform çözücüsü, varsa, yine ilk seçenektir.

## Karelerin gösterilmesi

Bir `Frame`, kopyalanmadan video çizicisinin karesi olur. `kompoz-media-codec-vpx` kodek kütüphanesi onu betimler (`planar(frame)`: kompoz-video'nun `PlanarFrame`'i, `kompoz_video::software`), `into_video_frame(&hints)` de onu çizici işini bitirene dek çözücünün arabelleğini tutan bir `GpuVideoFrame` yapar; çözücü arabelleği sonra yeniden kullanır. `StreamHints`, kabın söyleyip bit akışının söylemediğini taşır: VP8 ve VP9 renk ana değerlerini ya da aktarımı (WebM'in `Colour` öğesi söyleyebilir), renk örneklerinin konumunu ve piksel en-boy oranını vermez. Çizici çözücülerin verdiği her düzeni (8, 10 ve 12 bitte 4:2:0, 4:2:2, 4:4:0 ve 4:4:4, ve sRGB'nin G, B, R düzlemleri) çizer, RGB'ye GPU'da, H.273'ün adını verdiği matris hangisiyse onunla çevirir (BT.2020'nin sabit parlaklığı, ICtCp ve YCgCo-R de) ve H.273'ün adını verdiği ana değerler ve aktarım hangisiyse onlarla gösterir (XYZ, DCI-P3, sRGB'ninki, logaritmik eğriler, xvYCC'ninki ve kalanı da). Video oynatıcı, platformun bir videoyu çözemediği yerde onları kullanır: aşağıda.

```rust
use kompoz_video::software::StreamHints;

if let Some(frame) = decoder.decode(&packet)? {
    // Kabın söylediği gibi BT.709'un ana değerleri, aktarımı ve matrisi.
    let hints = StreamHints { h273: Some((1, 1, 1)), ..StreamHints::default() };
    if let Some(video) = kompoz_media_codec_vpx::planar(frame).into_video_frame(&hints) {
        bitmap.show_video_frame(std::sync::Arc::new(video));
    }
}
```

## Video oynatıcıda

Her platformun oynatıcısı, kendi çözücülerinin bir videoyu çözemediği yerde `kompoz-av1`, `kompoz-vpx` ve
`kompoz-theora`'yı `ExtensionRendererMode`'un dediği gibi kullanır
(`create_media_playback_state(extension_renderer_mode = …)`, Kotlin'de `extensionRendererMode`; Media3'ün
`EXTENSION_RENDERER_MODE_OFF`, `_ON`, `_PREFER` değerleri): `OFF` yalnızca platformun çözücüleri; `ON` (varsayılan)
platformun videonun kodeği, profili ya da bit derinliği için çözücüsü olmadığı yerde KompozR'ınkiler; `PREFER`
çözebildikleri her videoda KompozR'ınkiler. `MediaTrack.playable` (Kotlin'de `playable`), kipe göre iki çözücüden
biri izi alıyorsa doğrudur.

Oynatıcıda KompozR'ın çözücülerinden uygulamanın eklediği vardır: her kodek ailesi kendi başına bir kodek
kütüphanesidir, `kompoz-media-codec-av1` (AV1), `kompoz-media-codec-vpx` (VP8 ve VP9) ve `kompoz-media-codec-theora`
(Theora) — ses için de `-opus`, `-vorbis`, `-flac`, `-mp3`, `-alac`, `-wavpack`, `-ape` ve `-dsd` —; şemsiye paketin özellikleri `media-codecs-av1`,
`media-codecs-vpx`, `media-codecs-theora` … (`media-codecs` hepsi). Tek başına `media`'da hiçbiri yoktur: bir uygulama
yalnızca eklediği çözücüleri derler, bekler ve dağıtır (AV1'in çevirici kodunun derlenmesi nasm ister). Bir kodek
kütüphanesi kodeklerini bağlanarak ekler: kendini programın, motorun okuduğu bağlanmış bir bölümüne koyar
(kompoz-media-codec'in kaydı); hiçbir kanca, başlangıçta çalışan hiçbir şey yoktur — web'in çözme işçisi onları sayfa
gibi bulur. Şemsiye paket, özelliklerinin eklediklerini sabitler; paketleri doğrudan kullanan bir uygulama eklediklerini
bir kez `kompoz_media_codec::link_codecs!(kompoz_media_codec_vpx, kompoz_media_codec_opus)` ile sabitler, programında
bağlanmış bölüm olmayan yerde (başka bir bağlayıcıya verilen bir statik kitaplık) onları her paketin `register()`'ı ile
kaydeder. Kütüphanesi bağlanmamış bir kodek KompozR'ın değildir: izleri yalnızca platformun çözdüğü yerde
`playable`'dır. Kökenler arası yalıtılmış bir sayfanın iş parçacıklı çözme modülü (`decoder-threads.wasm`) uygulamanın
bağladığı kodek kütüphaneleriyle derlenir.

Her motor onları şöyle yerleştirir:

- **GStreamer (Linux)**: `kompozav1dec`, `kompozvp9dec`, `kompozvp8dec` ve `kompoztheoradec`; GStreamer yüklenirken
  süreçte kaydedilen, her çözücünün üstünde sıralanan `GstVideoDecoder` alt sınıfları. Her biri yalnızca oturumu onu
  kullanıyorsa açılır (`PREFER`; `ON`'da kodeği marjinal ya da üstü sıradaki başka hiçbir çözücü almıyorsa,
  `GST_PLUGIN_FEATURE_RANK` uygulanmış olarak), yoksa decodebin3 sıradakini alır; bir oynatıcının olmayan bir boru hattı
  (bir küçük resminki) `ON`'dur. Kareleri çözüldüğü gibi çıkar: düzlemleri bir video üst verisiyle sarılır ve her biri,
  karenin kendi düzenini, renklerini ve dinamik HDR üst verisini tutan, KompozR'a ait bir üst veri taşır
  (`GstKompozColorMetaAPI` olarak kaydedilir); uygulama alıcısı onu okur: her düzen (4:4:0 ve 12 bit gri, GStreamer'ın
  adını bildiği en yakın biçimin altında, oldukları gibi) ve GStreamer'ın renk tanımı olsun olmasın H.273'ün her rengi.
  Ardındaki öğe ayırma sorgusunda bu üst veriyi (ya da video üst verisini) bildirmiyorsa kareler GStreamer'ın adını
  bildiği bir biçime dönüştürülür. Renkler ve HDR10'un üst verisi caps'lerinde de vardır. matroskademux WebM'in
  BlockAdditional'ını düşürür: her VP9 karesinin HDR10+'sı, KompozR'ın kap dizini tarafından dosyadan karenin yanından
  okunur (yerel dosyalar).
- **ExoPlayer (Android)**: `KompozVideoRenderer`, `DefaultRenderersFactory`'nin eklenti oluşturucularını yerleştirdiği
  gibi (`OFF` 0, `ON` 1, `PREFER` 2) `MediaCodecVideoRenderer`'ın arkasına ya da önüne konur. Kareleri oturumun
  çıkışına, yerel bir SurfaceView varsa (MediaCodec motorundaki gibi) görünümün penceresinde KompozR'a ait bir katmana
  gider. VP9'un HDR10+'sı her örnekle birlikte Media3'ün Matroska çıkarıcısından gelir (ek verisi: WebM'in
  BlockAdditional'ı).
- **MediaCodec (Android)**: cihazın çözücüsü yalnızca MediaCodecList izin profilini listeliyorsa sayılır (10 bit için
  AV1 Main10, VP9 profil 1-3); yoksa KompozR'ın çözücüsü, kareleri sesin saatine göre zamanlanır. MediaExtractor'ın
  okumadığı Theora'yı KompozR ayıklar; bir Ogg'da onun yanındaki Vorbis'i ya da Opus'u da (KompozR'ın çözücüleri
  çözer; `OFF` hiçbirini oynatmaz: bir çözücü hatası). ExoPlayer bu dosyaları bu motora verir, `OFF` iken de.
  KompozR'ın çözdüğü bir Matroska ya da WebM görüntüsünü de KompozR ayıklar: VP9'un WebM'in BlockAdditional'ındaki
  HDR10+'ı kareleriyle gelir (bazı cihazlarda MediaExtractor hiç vermez). Başka yerlerde anahtar kareye arama,
  hedeften önceki son anahtar kareye bit akışının dediğiyle varır (MediaExtractor işaret noktasına varır). Yerel bir SurfaceView varsa kareler onun penceresinin bir alt yüzeyine gider
  (`ASurfaceControl`): Android'in veri uzayları renkleri adlandırabiliyorsa 4:2:0 çözüldüğü gibi (yanında HDR10'un
  durağan üst verisi), yoksa — ve bir renk dönüşümü, bir görünüş ya da bir sahnenin dinamik HDR'ı gerektirdiğinde —
  KompozR'ın çizicisi onu GPU'da katmanın arabelleğine çizer (sRGB; scRGB ya da Android 14'ten itibaren ekranın payına
  ton eşlenmiş genişletilmiş aralık), arabellekleri havuzdan gelir.
- **Media Foundation (Windows)**: Windows'un çözücüsü olmayan kodekler için (`ON`) ya da üçü için (`PREFER`,
  Windows'unkinin önünde) bir motor istediği sürece süreçte kaydedilen (`MFTRegisterLocal`) KompozR'ın bir çözücü
  dönüşümü. Kip her oynatıcınındır: oturumun ortam motoru uzantısı ortam kaynaklarını yapar ve ortam türlerini oturumla
  etiketler; dönüşüm, oturumunun kipi onu kullanmayan bir türü reddeder (topoloji sıradaki çözücüyü alır). Çözülen her
  kare zamanıyla oturumuna verilir ve çözüldüğü gibi gösterilir: ortam motorunun çıkardığı örnekleri RGB'ye dönüştürmesi
  değil, KompozR'ın renkleri, düzenleri ve dinamik HDR üst verisi — yerel bir DirectComposition katmanında da; orada
  KompozR'ın çizicisi onu motorun aygıtıyla paylaşılan, katmanın takas zincirine kopyalanan bir dokuya çizer (HDR
  monitörde scRGB). Media Foundation'ın kaynaklarının düşürdüğü VP9 HDR10+'sını KompozR'ın kap dizini her karenin
  yanından okur (yerel dosyalar). KompozR'ın ayırıcısının okuduğu dosyaların küçük resimlerini, kip onu kullanıyorsa
  KompozR'ın çözücüsü çözer.
- **AVFoundation (macOS)**: VideoToolbox'ın çözemediği yerde (`VTIsHardwareDecodeSupported`, profil ve bit derinliği)
  öğenin video izi kapatılır, görüntüyü KompozR öğenin zamanıyla adım adım çözer.
- **Web**: tarayıcıda kodek varsa WebCodecs, yoksa KompozR çözücüleri; ikisi de bir çözme işçisinde (uygulamanın
  modülünün bir Web Worker'daki ikinci örneği): dosyayı HTTP aralık istekleriyle okur (kaydedilmiş bir indirmeyi
  Cache Storage'dan, bir blob'u dilim dilim), sayfanın iş parçacığı dışında ayrıştırıp çözer, kareleri geri gönderir
  (WebCodecs'in `VideoFrame`'leri aktarılarak; KompozR'ın düzlemleri ve WebCodecs'in HDR, geniş gamlı ya da 10/12
  bitlik kareleri H.273 renkleri ve HDR üst verisiyle düzlem olarak, aktarılan arabelleklerde). `<video>` sesi
  çalabildiği yerde çalar (KompozR görüntüyü gösterdiğinde yerini bir `<audio>` öğesi alır; tarayıcı göstermediği
  videoyu çözmez). Tarayıcının Media Source Extensions'ının almadığı HLS ve DASH sürümleri (`PREFER` kipinde
  KompozR'ın çözdüğü her biri) aynı yoldan geçer: KompozR'ın yayın oynatıcısı parçalarını işçiye verir, ses öğenin
  arabelleğinde kalır.
- **Başsız (headless)**: KompozR'ın kendi motoru.

Webde çözücüler, sayfa çapraz köken yalıtımlıysa (`crossOriginIsolated`) birden çok iş parçacığında çalışır. İşçi o
zaman iş parçacıklı çözme modülünü, `decoder-threads.wasm`'ı yükler: paylaşılan bellekle (`+atomics,+bulk-memory`,
kendi std'siyle) wasm32 için derlenmiş kompoz-web-decoder (web platformunun işçi tarafı ve çözücüler).
`kompoz web build --threads` onu uygulamanın modülünün yanına koyar; `web serve --threads` ya da
`dev web --threads` sayfayı yalıtımlı sunar; `kompoz package web --threads` onu, sayfayı yalıtımlı sunan bir
barındırma için durağan sayfanın arşivine koyar. Uygulamanın bağladıklarından derlenir: uygulamanın kompoz-media'yı
aldığı KompozR'dan kompoz-web-decoder, uygulamanın bağladığı kodek kütüphaneleriyle (kompoz-media'sız bir uygulama
hiç almaz: çözecek bir şeyi yoktur). `--threads` olmadan hiçbir sayfada yoktur; onsuz yalıtımlı sunulan bir sayfa
işçinin tek iş parçacığında çözer. Çözücülerin iş parçacıkları (`kompoz-thread`; yerelde std'nin iş
parçacıkları), aynı belleğin üzerinde aynı modülü çalıştıran Worker'lardır; her birinin kendi yığını ve iş
parçacığına özgü değişkenleri vardır. Onları kullanan çözücülerden önce başlatılırlar, çünkü bir Worker ancak onu
yapan iş parçacığı olay döngüsüne dönünce başlar. Bir çözücü, makinenin çekirdeklerinin ve boştaki iş parçacıklarının
izin verdiği kadar iş parçacığı alır, en çok 8. Uygulamanın kendi modülü böyle derlenmez: sayfanın iş parçacığında bir
kilidi beklemek modülü durdururdu. Başka yerlerde ve modül yüklenemediğinde işçi, uygulamanın modülüyle tek iş
parçacığında çözer. Chrome'da bir masaüstü x86-64'te (16 iş parçacığı) ölçüldü, sürüm derlemesi 1080p bir VP9
klibini olabildiğince hızlı çözerken (`cargo xtask web media-check`'in hız ölçümü): işçinin tek iş parçacığında
saniyede 29,8 kare, 8 iş parçacığında 110,8; sayfanın iş parçacığı bu arada 10 ms'lik zamanlayıcısını 11 ms içinde
tuttu.

Bir uygulamayı böyle barındırmak için sayfanın her dosyasını (sayfa, betikleri, modüller, işçinin betiği) şu
başlıklarla sunun:

```text
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

Sayfanın başka bir kökenden yüklediği her kaynağın da buna izin vermesi gerekir: CORS ile (KompozR'ın kendi okumaları
CORS ile ister) ya da `Cross-Origin-Resource-Policy: cross-origin` ile (bir öğenin CORS'suz yüklediği şey için
gerekir, örneğin başka bir sunucudan bir `<video>`'nun sesi). Başka bir kökenden açılır pencerede açılan sayfa
`window.opener`'ını yitirir.

Platform kabı okuyamıyorsa görüntüyü `kompoz_media_engine::software_video`'nun kendi motoru oynatır: ayıklayıcıları
(Matroska ve WebM, MP4 ve parçalı MP4, Ogg, IVF), işçi iş parçacıklarında bir sunucu (dört kare önde; Media3 gibi,
yarım saniyeden çok geride kalınca bir sonraki anahtar kareye atlar), tam atlamalar (önceki anahtar kare, sonra hedefe
dek çözme) ve anahtar kare atlamaları. Bir dosyayı oynatıp oynatmadığını `SoftwareEngine::plays_file` söyler.

## Lisanslar ve patentler

Bu bir hukuki görüş değildir.

**Telif.** `kompoz-vpx`, KompozR'ın lisansı (Apache-2.0) altında KompozR'ın kendi kodudur. Üçüncü taraf kodu içermez (libvpx yalnızca sınamaların başvurusu olarak kullanıldı); bu yüzden bir uygulamanın taşıdığı NOTICE'a bir şey eklemez.

**VP8.** libvpx ile gelen Google patent izni (WebM Projesi'nin "Additional IP Rights Grant" metni) Google'ın patentlerini Google'ın kendi uygulaması için kapsar; bizim çözücümüz aynı biçimin ayrı bir uygulamasıdır, bu yüzden o iznin sözcüklerinin açıkça içinde değildir. Google 2013'te MPEG LA'dan, VP8 için zorunlu olabilecek 11 sahibin patentleri altında bir lisans aldı ve bunu, uygulaması hangisi olursa olsun her VP8 kullanıcısına **VP8 Patent Cross-License Agreement** olarak sunar (https://www.webmproject.org/cross-license/). Kendiliğinden geçerli değildir: her şirket onu kendisi için, ücretsiz, kendi VP8 için zorunlu patentlerini de aynı biçimde lisanslamak karşılığında kabul eder. VP8 çözümü içeren bir uygulamanın yapımcısı onu imzalayabilir.

**VP9.** Google'ın izni yine Google'ın patentlerini, libvpx için, Google'ın dağıttığı haliyle kapsar. Bir patent havuzu, Sisvel'in VP9 programı, VP9 için zorunlu olduğunu söylediği başka sahiplerin patentlerini lisanslar; tüketici cihazlarının yapımcılarından cihaz başına ücret alır, bileşenleri dışarıda bırakır ve yazılım, uygulama ya da tarayıcılar hakkında bir şey söylemez. Bu patentlerin zorunluluğu hakkında henüz bir mahkeme kararı yoktur. Tarayıcılar ve oynatıcılar yıllardır yazılım VP9 çözücüleri dağıtıyor ve yayımlanmış bir yazılım ücreti talebi olmadı; ama yazılım için yazılı bir muafiyet de yoktur. KompozR uygulama yapımcılarına tazminat güvencesi vermez; kesinlik isteyen bir yapımcı bir hukukçuya danışmalıdır.

## Ayrıca bakın

- Her platformun video oynatıcısının [bilinen sınırları](../../limits.tr.md#video-oynatıcı).
- Paketin API belgeleri: `cargo doc -p kompoz-vpx --open`.
