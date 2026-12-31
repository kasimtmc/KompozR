# Boşluksuz oynatma ve çapraz geçişler

(21. aşama) Ses dosyalarından oluşan bir çalma listesi, tek bir kayıtsa tek bir kayıt gibi çalar: sonraki öğe önceden açılır ve ilk örneği öncekinin son örneğini aralarında hiçbir şey olmadan izler. Bunu zorlaştıran, çoğu kodlayıcının kayda ait olmayan ses eklemesidir: bir MP3 ya da AAC kodlayıcısı, çözücünün ısınması için gereken sessizlikle başlar (*kodlayıcı gecikmesi*: LAME'de 576 örnek ve fazlası, AAC'de 1024 ya da 2112) ve son çerçeveyi daha fazlasıyla doldurur (*dolgu*); Opus bir pre-skip ile başlar. Çözüldüğü gibi çalınınca iki dosya arasındaki bir kesme bir sessizlik tıkırtısına dönüşür.

## Gecikmeyi ve dolguyu ne söyler

| Biçim | Nerede söylenir |
| --- | --- |
| MP3 | İlk çerçevenin Xing ya da Info başlığındaki LAME etiketi (gecikmesi ve dolgusu, her biri 12 bit), çözücünün kendi 529 örneği eklenerek |
| MP4, M4A (AAC, MP3, ALAC, Opus) | Ses izinin düzenleme listesi (`elst`: ortam zamanı gecikmedir, uzunluğu örneklerdir); Android'in MediaExtractor'ı iTunes'un `iTunSMPB` yorumunu da okur |
| Ogg Opus | `OpusHead`'in pre-skip'i; sesin nerede bittiğini son sayfanın granül konumu söyler |
| Ogg Vorbis, Ogg FLAC | Son sayfanın granül konumu |
| Matroska, WebM | `CodecDelay` ve son bloğun `DiscardPadding`'i |
| FLAC, WAV, AIFF, CAF, WavPack, Monkey's Audio | Kırpılacak bir şey yok: örnekleri tamdır |

## Kim neyi kırpar

- **KompozR'ın kendi motoru** (`kompoz-media-engine`'inki, masaüstünün ve web'in çözdükleri için oynatıcısı): ayırıcıları her pakete gecikmesi sıfırdan önce kalan zamanını, akışa da sonunu verir, çözücünün örnekleri bunlara göre kesilir ve önceden kuyruğa alınan sonraki öğe aynı ses beslemesinde sürer. Sınaması bir taramayı, hiçbir kodekin çerçevesinin denk gelmediği örneklerden üç dosyaya böler, onları FFmpeg ile kodlar (FLAC, WAV, LAME başlıklı MP3, Ogg Vorbis, Opus, MP4, Matroska) ve çalınanın üç parçanın örnekleri olduğunu, onlarınki kadar ve art arda olduğunu denetler.
- **Android'in MediaCodec motoru**: gecikmeyi ve dolguyu MediaExtractor okur (`encoder-delay`, `encoder-padding`); KompozR onları kendisi atar (iki kez atmasın diye çözücüye ikisi de verilmez): gecikmeyi iz başından çözülürken çerçeveleriyle, dolguyu da son gelene dek geri tutarak. Sonraki yerel öğenin çözücüsü önceden açılır ve sesi aynı AAudio akışına öncekinin sesinin ardından yazılır; öğe, ilk çerçevesi duyulunca değişir. Aygıtta değil, ana makinede (kırpma ve zaman çizelgesi) denendi.
- **GStreamer'ın motoru** (Linux): playbin3 sonraki öğeyi kuyruğa alır (`about-to-finish`) ve çözücüleri GStreamer'ın okuduğunu kırpar: kayıpsız biçimleri tam, Vorbis ve AAC'yi bir örnek yakınlığında; mpegaudioparse LAME başlığını okumaz, bu yüzden bir MP3'ün gecikmesi ve dolgusu kalır (KompozR'ın kendi motoru onları kırparak çalar). Bir çalma listesi bir dosyaya çalınıp örnekleri sayılarak denendi.
- **Media Foundation** (Windows) bir seferde tek kaynak oynatır: sonraki öğe önceden açılır ve sonda yerine geçer, boşluksuz değildir. **AVFoundation** (macOS) onu kuyruk oynatıcısına alır.

Bir video öğesi hiç birleştirilmez: eskisi gibi açılır.

## Çapraz geçişler

`MediaPlaybackState.crossfade` öğeleri bunun yerine üst üste bindirir: `MediaCrossfade { duration_ms, curve }` — Kotlin'de `MediaCrossfade(durationMs, curve = CrossfadeCurve.EQUAL_POWER)` —, en çok `MAX_CROSSFADE_MS` (12 sn); hiçbiri, yani varsayılan, boşluksuzdur. Eğriler:

| Eğri | Biten öğenin *x*'teki kazancı (0'dan 1'e) | Sonraki öğeninki |
| --- | --- | --- |
| `EQUAL_POWER` (varsayılan) | cos(*x*·π/2) | sin(*x*·π/2) |
| `LINEAR` | 1 − *x* | *x* |

Eşit güçlü eğri, müzik oynatıcılarının yaptığı gibi bindirme boyunca ses yüksekliğini eşit tutar (kazançların kareleri toplamı birdir); doğrusal olan ortada düşer. KompozR'ın kendi motoru iki öğenin örneklerini eğri boyunca karıştırır, bindirme tam ilk öğenin bittiği yerde biter (örnek örnek denendi). Motorun iki öğeyi bindiremediği yerde (`PlaybackSession::set_crossfade` false: Android'in motorları, GStreamer, Media Foundation, AVFoundation) oynatıcı sonraki öğeyi kendi oturumunda, geçerli öğenin sonunun üstünde çalar; iki ses düzeyi de 20 ms'de bir eğri boyunca adım adım değişir. Öğe, sonrakinin duyulmaya başladığı anda değişir.

## Android'in medya oturumu

Sistemin denetimlerinde gösterilen çalma listesi kompoz-media-session'ındır; Android'de ikisinden biri:

- çerçevenin kendi `android.media.session.MediaSession`'ı (`:kompoz-media-session`, AndroidX'siz): kilit ekranı, hızlı ayarların medya denetimleri, kulaklıkların ve Bluetooth'un tuşları, üst veri ve kapak resmi, çalarken `mediaPlayback` türünde bir ön plan hizmetinin gösterdiği bir `Notification.MediaStyle` bildirimi;
- Android Auto, Wear OS ve sistemin oynatmayı sürdürmesi için gezilebilir kitaplığıyla Media3'ün oturumu (`:kompoz-media-session-media3`, kompoz-media-session'ın `media3` özelliği: şemsiyenin, `media-control` ile birlikte `media-exoplayer`'ın da açtığı `media-session-media3`'ü).

Platformun ne gösterdiğini `is_media_session_available()` ve `is_media_library_available()` söyler. Her birinin neyi dışarıda bıraktığı için [sınırlara](../../limits.tr.md) bakın.

## Ayrıca bakın

- [Yazılım ses çözücüleri](software-sound-decoders.md)
- [Kayıpsız ve DSD ses](lossless-sound-decoders.md)
