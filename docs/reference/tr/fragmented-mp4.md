# Parçalı MP4 dışa aktarmaları

Medya dönüştürücüsünün birleştirici fabrikası `InAppFragmentedMp4Muxer::Factory(…)` olduğunda (Media3'ün
`Transformer.Builder.setMuxerFactory`'si) ne yazdığı ve bir uygulamanın onu yapılırken nasıl gönderdiği. API'yi
rehberin "Video düzenleme ve dışa aktarma" kısmı gösterir. In English: [fragmented-mp4.md](../en/fragmented-mp4.md).

## Çıktı

ISO 14496-12'nin film parçaları, CMAF'ın ve HLS'in fMP4'ünün taşıdığı gibi:

- **Başlatma kesimi**: `ftyp`, ardından her tür için bir izi (video, ses) olan `moov`; izin örnek girdisi (`avcC` ile
  `avc1`, `hvcC` ile `hvc1`, AudioSpecificConfig'iyle `mp4a`, `dOps` ile `Opus`) ve `mvex`. İzlerinde örnek yoktur.
- **Parçalar**: `moof` (`mfhd`, her iz için bir `traf`: `tfhd`, `tfdt`, `trun`), ardından `mdat`. Her parçanın videosu
  bir anahtar karede başlar. Bir parça en az fabrikanın süresi kadar sürer (resimlere yuvarlanan zamanlar için
  yirmide bir eksiği de sayılır), kodlayıcı anahtar kareyi daha geç koyduysa daha uzun; dışa aktarma kodlayıcıdan her
  parça süresinde bir anahtar kare ister. Son parça daha kısadır.
- B-kareleriyle yeniden sıralanan resimler (KompozR'ın kendi birleştiricisi, Android'inki ve Linux'unki): Media3'ün
  birleştiricisinin çözdüğü gibi gösterim zamanlarında sırayla çözülür ve her biri çözüldükten sonra gösterilir —
  bileşim kaymaları ilk parçanın en derin yeniden sıralaması kadar artar, video izinin düzenleme listesi (`elst`)
  oradan başlar, böylece ilk resim 0'da gösterilir. Media3'ünki bunun yerine eksi kaymalar yazar; ikisi de ISO
  14496-12'nindir, ama bir çözücü bir resmi çözme zamanından önce alamaz, bu yüzden her okuyucu eksi kaymaları kendi
  yoluyla kaydırır (GStreamer'ın `qtdemux`'u her koşunun en eksi kaymasıyla), bir düzenleme listesi ise her okuyucuya
  aynısını söyler.
- Akışta parçalarının dizini yoktur (`sidx` yok, `mfra` yok). KompozR'ın kendi birleştiricisinin yazdığı dosya
  (Android, Linux) bir dizinle biter, bir `mfra` ile (her izin `tfra`'sı: her parçanın konumu ve ilk örneğinin zamanı,
  ardından `mfro`'su), FFmpeg'in ve GStreamer'ın birleştiricilerinin parçalı bir dosyayı bitirdiği gibi: dosyanın bir
  okuyucusunun atlarken baktığı şey (GStreamer'ın `qtdemux`'u yoksa parçaları tek tek arar, aradığı sırada gelen
  boşaltan bir atlama da bir sonraki parçanın örneklerini yanlış yerden okutur). Bir oynatıcı bir akışı başından okur;
  hepsine sahip olunca onda atlar, yoksa hiç atlamaz (ExoPlayer onun bir akışını atlanamaz olarak oynatır). Bir izleyicinin bir
  akışta atlamasına izin vermek için uygulama istenen konumdan başka bir dışa aktarma başlatır: bir kırpmanın
  başlangıcı (`ClippingConfiguration::set_start_position_ms`) her platformda ondan önceki anahtar karede başlar,
  böylece yeni dışa aktarmanın ilk parçası medyanın başından başlamış kadar çabuk gelir.

## Parçalar

`start` dosyaya yazar; `start_to_stream(composition, stream)` uygulamanın bir `impl Write + Send`'ine yazar;
`start_to_file_and_stream` ikisine birden, aynı baytları (KompozR'ın birleştiricisinin yazdığı yerde dosyada
ardından dizini gelir). Akış **parçaları** alır: başlatma kesimi (`moov`'un sonuna
dek), ardından her parça (`moof` ve `mdat`); her biri bütün olur olmaz dışa aktarmanın iş parçacığında tek bir
`write_all` ve ardından bir `flush` ile. Bir parça hiç bölünmez: bir sunucu her birini parçalı bir HTTP yanıtının tek
bir öbeği, bir WebSocket iletisi ya da bir kanalın iletisi olarak gönderebilir, bir alıcı da her birini bir oynatıcıya
verebilir (Media Source Extensions'ın `appendBuffer`'ı, HTTP akışı üzerinden ExoPlayer'ın aşamalı kaynağı).

- `write`'ı bekleten bir akış dışa aktarmayı bekletir (kodlayıcılar bekler): yavaş bir istemci dışa aktarmayı
  yavaşlatır, bellekte hiçbir şey birikmez.
- Başarısız olan bir akış (istemci gitmiş) dışa aktarmayı `ERROR_CODE_MUXING_FAILED` ile, iletisi akışın hatası
  olarak bitirir; dosya varsa silinir. `cancel()` onu aynı biçimde, hiçbir dinleyiciye söylemeden durdurur.
- Platformun yazıcısının önceden yazdığı baytları düzeltmek için geri döndüğü yerde (Windows'un hedefi) düzeltme
  dosyaya girer; o baytları zaten almış olan akışa girmez (parçaları gönderildikleri gibi, geçerli bir parçalı MP4
  olarak kalır).

## Her platformun yazıcısı

| Platform | Yazıcı | Parçaların başladığı yer |
|---|---|---|
| Android | MediaCodec'in kodlanmış örnekleri üzerinde KompozR'ın kendi birleştiricisi (kompoz-media-engine'in `FragmentedMp4Muxer`'ı); ses kodlayıcısının hazırlık örnekleri izin düzenleme listesinde | her parça süresinde bir anahtar kare (`i-frame-interval`) |
| Linux | GStreamer'ın kodlanmış akışları üzerinde KompozR'ın kendi birleştiricisi (`h264parse`, `h265parse`, `aacparse`, `opusparse` sonrasındaki uygulama hedeflerinden alınır) | her parça süresinde bir anahtar kare (kodlayıcının GOP'u) |
| Windows | Dışa aktarmanın bir bayt akışına yazan, Media Foundation'ın parçalı MP4 hedefi (`MFTranscodeContainerType_FMPEG4`) | her anahtar kare (kodlayıcının GOP'u: `CODECAPI_AVEncMPVGOPSize`) |
| macOS 11 ve sonrası | Kesimlerini bir temsilciye veren AVAssetWriter'ın kesim çıktısı (`initWithContentType:`, Apple'ın HLS profili, `preferredOutputSegmentInterval`) | her kesim aralığında, bir anahtar karede |
| Web | yok: web'de medya dışa aktarması yok | |

MediaMuxer ve GStreamer'ın `mp4mux`'u bir uygulamanın yapıldıkça alabileceği parçalar yazmaz; bu yüzden Android ve
Linux, Media3'ün `InAppFragmentedMp4Muxer`'ının Media3'ün kendisininki olduğu gibi, KompozR'ın kendi birleştiricisini
kullanır. macOS 11'den önce parçalı bir dışa aktarma macOS 11 gerektiğini söyleyerek başarısız olur.

## Bir web sayfası

Bir tarayıcıda dışa aktarma yoktur (dönüştürücünün sürdüğü bir kodlayıcı yok). Bir sayfanın elindekiyle
yapabileceği: WebCodecs'in `VideoEncoder`'ı ve `AudioEncoder`'ı kodlanmış öbekler verir; KompozR'ın kendi
birleştiricisi (Android'inki ve Linux'unkiyle aynı) onları parçalara koyabilir. KompozR bunları bağlamaz: web'de `Transformer::is_supported()` false
döner, oradaki bir dışa aktarma da hemen başarısız olur; dinleyicinin `on_error`'ı `ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED`
alır (platformda medya dışa aktarması yoktur).
