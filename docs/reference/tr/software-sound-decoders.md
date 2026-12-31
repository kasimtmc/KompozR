# Yazılım ses çözücüleri: Opus, Vorbis, FLAC ve MPEG sesi

Platformun bir sesin biçimi için kendi çözücüsü yoksa oynatıcının uygulamada bir çözücüye ihtiyacı vardır. KompozR'ın kendi çözücüleri, biçimlerin belirtimlerinden Rust ile yazılmıştır; içlerinde C kodu ve başka bir çözücünün kaynağı yoktur; KompozR'ın çalıştığı her platformda, web dahil, yalnızca `cargo` ile derlenirler:

| Paket | Biçim | Belirtim |
| --- | --- | --- |
| `kompoz-opus` | Opus: SILK, CELT ve karma çerçeveler, her bant genişliği, tek ve iki kanal, çoklu akış (kanal eşleme aileleri 0, 1 ve 255) | RFC 6716 ve RFC 8251'in düzeltmeleri; RFC 7845 (Ogg), Matroska'nın ve MP4'ün (`dOps`) eşlemeleri |
| `kompoz-vorbis` | Vorbis I: 0 ve 1 tabanları, 0, 1 ve 2 kalıntıları, her eşleme ve bağlaşım | Xiph'in Vorbis I belirtimi |
| `kompoz-flac` | FLAC: her alt çerçeve (sabit, olduğu gibi, sabit kestirim, LPC), 4 ile 32 bit, 1 ile 8 kanal, değişken blok boyları | RFC 9639 |
| `kompoz-mp3` | MPEG sesi Katman I, II ve III; MPEG-1, MPEG-2 (LSF) ve MPEG-2.5; serbest biçim | ISO/IEC 11172-3, 13818-3 |

PCM'i (tam sayı ve kayan nokta, küçük ve büyük uçlu, A-law ve μ-law) oynatıcının kendisi dönüştürür.

## Nasıl denetlenirler

- **FLAC**: libFLAC'ın çözücüsüyle aynı örnekler; her çerçevenin CRC'si ve akışın MD5'i denetlenir; `flac` ve ffmpeg'in yaptığı 200'den çok akış (her blok boyu ve bit derinliği, LPC dereceleri, Rice parametreleri, boşa giden bitler, değişken blok boyları).
- **Opus**: her paketin son aralığı libopus'unkiyle aynıdır (paketten sonraki çözücü durumu: biçimin verdiği bir denetim) ve çıktı, `opusdec`'e (libopus 1.6) karşı RFC 8251'in `opus_compare` ölçüsünden geçer: SILK bit bit aynı, CELT ve karma ölçünün içinde; kayıp gizleme ve FEC, kurulu libopus ile paket paket karşılaştırılır.
- **Vorbis**: `oggenc`'in ve ffmpeg'in her kalitede, tek kanaldan 8 kanala yaptığı akışlarda libvorbis'ten bir kayan nokta yuvarlaması (6 × 10⁻⁷) kadar ayrılır; 0 tabanlı akışlar sınama için yapılır.
- **MPEG sesi**: LAME'in, TwoLAME'in ve ffmpeg'in yaptığı 200'den çok akışta (kurulu hiçbir kodlayıcının yapmadığı Katman I'i sınamaların kendi kodlayıcısı yapar) mpg123'ün çözümüne karşı ISO/IEC 11172-4'ün tanımladığı "tam doğruluk": üç katman ve MPEG sürümü, tek kanal, iki kanal, M/S ve yoğunluklu ortak stereo, değişken bit hızı, serbest biçim, CRC'ler.

Akışları sınamaları çalıştıran makinede kurulu kodlayıcılar yapar; hiçbir şey indirilmez.

## Kullanımları

```rust
// Opus: tanıtım başlığı (OpusHead: bir Ogg akışının ilk paketi, Matroska'nın CodecPrivate'ı; MP4'ün dOps'u).
let head = kompoz_opus::OpusHead::parse(&codec_private)?;
let mut opus = kompoz_opus::OpusDecoder::new(&head)?;
let mut out = Vec::new();
let frames = opus.decode(&packet, &mut out)?; // 48 kHz'de, başlığın kanallarında iç içe f32
opus.conceal(960, &mut out)?; // kaybolan bir paketin 20 ms'si
opus.decode_fec(&next_packet, 960, &mut out)?; // kaybolan bir paket, sonrakinin FEC'inden

// Vorbis: üç başlığı (ya da Matroska'nın Xiph bağlamalı CodecPrivate'ı).
let mut vorbis = kompoz_vorbis::VorbisDecoder::new(&ident, &comment, &setup)?;
vorbis.decode(&packet, &mut out)?;

// FLAC: STREAMINFO'su, sonra her seferinde bir çerçeve.
let (meta, _) = kompoz_flac::Metadata::parse_native(&file_head)?;
let mut flac = kompoz_flac::FlacDecoder::new(&meta.stream_info);
flac.decode(&frame, &mut out)?;

// MPEG sesi: her seferinde bir çerçeve (biçim, hız ve kanallar her çerçevenin başlığından).
let mut mp3 = kompoz_mp3::Mp3Decoder::new();
mp3.decode(&frame, &mut out)?;
```

Her çözücü iç içe `f32` örnekler verir (FLAC `i32` olarak da: `decode_i32`), hızını ve kanallarını söyler ve bir atlamadan önce `reset` ile sıfırlanır. Kabın baş ve son kırpması oynatıcınındır: Ogg'un ön atlaması ve son granül konumu, Matroska'nın `CodecDelay` ve `DiscardPadding` değerleri, MP4'ün düzenleme listesi, LAME'in kodlayıcı gecikmesi ve dolgusu.

## Oynatıcıda

KompozR'ın kendi motoru (`kompoz-media-engine`'in `software_video` bölümü) Matroska ve WebM, Ogg, MP4 ve QuickTime, yerel FLAC, MP3 ve WAV (RIFF ve RF64) dosyalarının (21. aşamadan beri AIFF, CAF, WavPack, Monkey's Audio, DSF ve DSDIFF dosyalarının da: [kayıpsız ve DSD ses](lossless-sound-decoders.md)) sesini okur, kendi iş parçacığında çözer (webde, dosyayı aralıklarla okuyan çözme işçisinde; örnekleri sayfaya gönderilir), oturumun etkilerini uygular (ekolayzır, ses yüksekliği, perdesi korunan ya da hıza uyan hız, ses düzeyi, atlanan sessizlikler) ve platformun çıkışında çalar: macOS'ta Core Audio'nun varsayılan çıkış birimi, Windows'ta WASAPI'nin paylaşılan akışı, Linux'ta kompoz-audio'nun PulseAudio çıkışı (PipeWire'ın pulse sunucusu da), Android'de MediaCodec motorunun çıkışı, webde bir `AudioContext`; uygulamanın seçtiği çıkış aygıtında (`setPreferredAudioDevice`), bir çalma listesinin sonraki öğesi ona boşluksuz eklenerek ya da çapraz geçişle ([boşluksuz oynatma ve çapraz geçişler](gapless-playback.md)). Saat sestir: görüntü, ExoPlayer'daki gibi duyulan çerçeveye uyar ve bir atlama, zamanının örneğine iner.

Platformların kendi motorları aynı çözücüleri kendi içlerinde çalıştırır: GStreamer öğeleri (`kompozopusdec`, `kompozvorbisdec`, `kompozflacdec`, `kompozmpadec`), bir Media Foundation ses çözücü dönüştürücüsü, ExoPlayer'ın `KompozAudioRenderer`'ı (bir Media3 eklenti oluşturucusu) olarak; çözücü almayan AVFoundation, sesini AudioToolbox'ın çözemediği bir dosyayı, o motor tamamını çalabildiğinde KompozR'ın kendi motoruna bırakır.

Bir sesi hangi çözücünün çalacağı, videolardaki gibi oynatıcının `ExtensionRendererMode` değerine bağlıdır: önce platformunki (`ON`, varsayılan: platformda yoksa KompozR'ınki), önce KompozR'ınki (`PREFER`) ya da hiçbir zaman KompozR'ınki değil (`OFF`). Her platformun onları nerede kullandığı için [kılavuza](../../guide/tr/10-platform-services.md#kompozrın-kendisinin-çözdüğü-sesler), sınırlar için [sınırlara](../../limits.tr.md#video-oynatıcı) bakın.

## Lisanslar ve patentler

Paketler KompozR'ındır, onun lisansıyla; başkalarından aldıkları KompozR'ın `NOTICE` dosyasında adlandırılır ve bu dosya onların her kopyasıyla (bir uygulamanın yasal bildirimleri de) birlikte gider:

- `kompoz-opus`, RFC 6716'nın başvuru çözücüsünü ve libopus 1.6'yı (aynı kod) izler, tabloları libopus'unkilerdir: BSD 3 Maddeli Lisans (Xiph.Org, Skype Limited, Octasic, Jean-Marc Valin, Timothy B. Terriberry, CSIRO, Gregory Maxwell, Mark Borgerding, Erik de Castro Lopo, Mozilla, Amazon). Opus'un telif ücretsiz patent lisansları, lisans dosyasının adlandırdıklarıdır.
- `kompoz-vorbis`, Vorbis I belirtimini; çıktısının libvorbis'inkine yuvarlamasına dek uyması gereken yerde (taban eğrileri, blokların örtüşmesi) libvorbis 1.3.7'yi izler: BSD 3 Maddeli Lisans (Xiph.Org Foundation).
- `kompoz-flac` (RFC 9639, RFC 1321) ve `kompoz-mp3` (ISO/IEC 11172-3, ISO/IEC 13818-3) yalnızca standartlardan yazılmıştır; tabloları standartların kendi biçimindedir ya da hesaplanır. libFLAC, FFmpeg ve mpg123'ü yalnızca testler, çıktıları karşılaştırmak için çalıştırır.

Opus, Vorbis ve FLAC telif ücretsiz biçimlerdir; MPEG sesi Katman III patentlerinin süresi her yerde dolmuştur (2017).

## Ayrıca bakın

- [Yazılım video çözücüleri](software-video-decoders.md)
- [AV1 çözücüsü](av1-decoder.md)
- [Kayıpsız ve DSD ses](lossless-sound-decoders.md) (aşama 21: ALAC, WavPack, Monkey's Audio, DSD)
- [Boşluksuz oynatma ve çapraz geçişler](gapless-playback.md) (aşama 21)
