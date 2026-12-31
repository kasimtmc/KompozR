# Kayıpsız ve DSD ses: ALAC, WavPack, Monkey's Audio, DSD (aşama 21)

Hiçbir platformun her yerde çalmadığı müzik biçimlerinin KompozR'ın kendi çözücüleri vardır; Rust ile yazılmıştır, içlerinde C kodu yoktur ve KompozR'ın çalıştığı her platformda, web de dahil, yalnızca `cargo` ile derlenir:

| Crate | Biçim | Çözülen | Çözülmeyen |
| --- | --- | --- | --- |
| `kompoz-alac` | ALAC (Apple Lossless) | 16, 20, 24 ve 32 bit; 1 ile 8 kanal (WAVE sırası); Apple'ın ALAC belirtiminin (2011) anlattığı her çerçeve; sihirli çerez yalın, bir `alac` atomunda, bir `frma` atomundan sonra, bir `chan` atomuyla | eşleme ve program yapılandırma öğeleri (CCE, PCE): hiçbir kodlayıcı yazmaz |
| `kompoz-wavpack` | WavPack 4 ve 5 (`.wv`) | 0x402 ile 0x410 akış sürümleri: her kipin kayıpsız blokları (`-f`, `-h`, `-hh`, `-x1`…`-x6`), 8 ile 32 bitlik tamsayılar, 32 bitlik kayan noktalılar, bir ya da çok kanal; hibrit dosyalar kayıplı kısımlarıyla | hibrit kipin düzeltme dosyası (`.wvc`: hibrit bir dosya kayıplı çalar, düzeltme hiç eklenmez); WavPack'in DSD blokları (WavPack 5'in `-dsd`'si); WavPack 3 ve öncesi; 2²⁰ örnekten uzun bloklar |
| `kompoz-ape` | Monkey's Audio (`.ape`) | 3.95 ile 3.99 dosya sürümleri (3950–3990: 3.99'dan bugüne her Monkey's Audio'nun yazdığı), her sıkıştırma düzeyi (fast'tan insane'e), 8, 16 ve 24 bit, tek ve iki kanal | 3.95'ten eski dosyalar; 32 bitlik dosyalar, ikiden çok kanallı dosyalar (yeni kodlayıcıların eklentileri) |
| `kompoz-dsd` | DSD (1 bit, DSF ve DSDIFF) | 44,1 kHz ve 48 kHz ailelerinin DSD64, DSD128, DSD256 ve DSD512'si, 1 ile 8 kanal, PCM'e çevrilerek | DST ile sıkıştırılmış DSDIFF (DST dosyası listelenir, çalınamaz); doğrudan DSD çıkışı (DoP, ASIO): DSD her zaman PCM olarak çalar |

Kapsayıcıları KompozR'ın kendi ayırıcısı (`kompoz-media-engine`) okur: AIFF ve AIFF-C (8 ile 32 bitlik PCM, `sowt`, `fl32`/`fl64`, μ-law ve A-law), CAF (PCM, μ-law, A-law, ALAC), MP4 ve Matroska (ALAC; Matroska'nın WavPack'i, bloklarının kırpılmış başlıkları tamamlanarak), WavPack'in kendi `.wv` dosyaları, Monkey's Audio'nun `.ape` dosyaları (önlerindeki ID3v2 etiketi atlanır), DSF ve DSDIFF. Her kodek kendi kodek kütüphanesidir (`media-codecs-alac`, `media-codecs-wavpack`, `media-codecs-ape`, `media-codecs-dsd`; hepsi `media-codecs`'te): bir uygulamada yalnızca eklediği olur.

## DSD'den PCM'e: süzgeç

DSD akışı, gürültüsü ses bandının üstüne itilmiş, 44,1 kHz'in 64 ile 512 katı hızda 1 bitlik bir sinyaldir. `kompoz-dsd` onu PCM'e **doğrusal evreli, çok aşamalı bir FIR seyrelticiyle** çevirir; her aşaması **120 dB** durdurma bandı zayıflatması için tasarlanmış, **Kaiser pencereli bir sinc**'tir:

- İlk aşama bitlerin kendisi üzerinde çalışır: katsayıları sekizer bit, bayt arama tablolarıyla (her katsayı grubu ve evre için bir tablo) toplanır; hızı 8'e böler. Sonraki aşamalar hızı yarıya indirir; her biri, durdurma bandı çıkışının kendi yansımalarının korunan banda katlanacağı yerden başlayan simetrik bir FIR'dır.
- İki çıkış hızı: **yüksek** (varsayılan), 176,4 kHz (44,1 kHz ailesinin DSD64'ünden DSD512'sine; 48 kHz ailesi için 192 kHz), geçirme bandı 40 kHz'e kadar düz, 68 kHz'in üstü katlanmadan önce silinmiş; **standart**, 88,2 kHz (96 kHz), 30 kHz'e kadar düz ve çıkışın Nyquist sıklığında kapalı. `kompoz_media_codec_dsd::set_pcm_rate(PcmRate::Standard)` bir uygulamanın oynatıcıları için ikincisini seçer.
- Ölçülen: geçirme bandı ±0,001 dB içinde düz, her yansıma −119 dB ya da altında, gecikme (doğrusal evre: her sıklık için aynı) 0,2 ile 0,35 ms arası. SoX'un `sdm` modülatörünün DSD64'te kodladığı bir ton −100 dB gürültüyle döner (ffmpeg'in aynı dosyayı çevirmesi gibi), DSD128'de −124 dB.
- Kazanç birdir: 1 biti +1,0'dır; bu yüzden SACD'nin 0 dB başvurusu (%50 modülasyon) PCM'de −6 dBFS'dir, tam modülasyonun payını koruyan her DSD oynatıcısındaki gibi. Hiçbir şey kırpılmaz.

## Nasıl denetlendikleri

- **ALAC**: ffmpeg'in kodlayıcısının MP4 ve CAF'a yazdığı akışların (16 ve 24 bit, tek kanaldan 7.1'e, her sıkıştırma düzeyi) ve ffmpeg'inkinin yazmadıkları için testlerin kendi kodlayıcısının yazdıklarının (20 ve 32 bit, kaçışlar, kaydırmalar, her öngörü kipi; ffmpeg bunları da çözer) ffmpeg çözümüyle (ve kaynakla) bit bit aynı.
- **WavPack**: `wavpack`'in her kipte, bit derinliğinde ve kanal sayısında yaptığı dosyalarda, kayan noktalılar dahil, `wvunpack` (WavPack 5.9) ve ffmpeg ile bit bit aynı; hibrit dosyaların kayıplı kısmı `wvunpack`'inkiyle aynı örnekler.
- **Monkey's Audio**: burada kurulu bir Monkey's Audio kodlayıcısı yoktur; testlerin kendi kodlayıcısı vardır (her aşaması çözücününkinin tersi). Yazdığı her dosyayı ffmpeg CRC denetimi açık çözer ve kaynağı geri vermesi gerekir; KompozR'ın çözücüsü sonra ffmpeg'in örneklerini verir: her düzey, 8 ile 24 bit, tek ve iki kanal, 3950 ile 3990 sürümleri.
- **DSD**: süzgecin yanıtı aşama aşama ölçülür (geçirme bandı, yansımalar, gecikme); SoX'un bir tondan yaptığı dosyalar (DSF ve DSDIFF, DSD64 ve DSD128) çevrilip tonun düzeyi, sıklığı ve yanındaki gürültü ölçülür, ffmpeg'in aynı dosyayı çevirmesiyle karşılaştırılır.
- **Oynatıcıda**: araçlarla yapılmış AIFF, AIFF-C, CAF, M4A, Matroska, WavPack, Monkey's Audio, DSF ve DSDIFF dosyaları KompozR'ın kendi motoruyla ffmpeg'in örnekleriyle çalar (kayıpsızlar bit bit), aramalar örneklerine düşer, bozuk dosyalar asla paniğe yol açmaz; her çözücünün bulanıklaştırma hedefleri haftalık çalışır.

Akışları testleri çalıştıran makinede kurulu kodlayıcılar yapar (ffmpeg, wavpack, SoX); hiçbir şey indirilmez.

## Kullanmak

```rust
// ALAC: sihirli çerez (MP4'ün alac atomu, CAF'ın kuki parçası, Matroska'nın CodecPrivate'i), sonra her seferde bir çerçeve.
let config = kompoz_alac::AlacConfig::parse(&cookie)?;
let mut alac = kompoz_alac::AlacDecoder::new(&config);
let mut out = Vec::new();
alac.decode(&frame, &mut out)?; // iç içe f32; tam tamsayılar için decode_i32

// WavPack: bir örnek aralığının blokları, ilkinden sonuncusuna, her biri başlığıyla.
let mut wavpack = kompoz_wavpack::WavPackDecoder::new();
wavpack.decode(&blocks, &mut out)?;

// Monkey's Audio: dosyanın başlığı ("MAC "'den), sonra motorun ayırıcısının verdiği gibi bir çerçeve.
let mut ape = kompoz_ape::ApeDecoder::new(&header)?;
ape.decode(&frame, &mut out)?;

// DSD: bayt bayt iç içe, en anlamlı bit önce (DSF'nin bloklarını ayırıcı böyle sıralar).
let mut dsd = kompoz_dsd::DsdToPcm::new(2_822_400, 2, kompoz_dsd::PcmRate::High)?;
let frames = dsd.convert(&bytes, &mut out); // 176,4 kHz, iç içe f32
```

## Oynatıcılarda

Her platform bu dosyaları kendisininki çalamadığında KompozR'ın kendi motoruyla çalar; ses platformun çıkışındadır (Linux'ta PulseAudio ya da PipeWire, Windows'ta WASAPI, macOS'ta Core Audio, Android'de MediaCodec motorunun çıkışı, webde bir `AudioContext`): Linux ve Windows'ta her AIFF, CAF, WavPack, Monkey's Audio ve DSD dosyası; macOS'ta WavPack, Monkey's Audio ve DSD (AIFF, CAF ve ALAC'ı AVFoundation kendisi çalar; `PREFER` ile ALAC KompozR'ındır); Android'de MediaExtractor'ın okumadığı her dosya; webde tarayıcının çalamadığı dosyalar. MP4 ya da Matroska'daki ALAC GStreamer'ın içinde de çözülür (`kompozalacdec`, `kompozwavpackdec`), Media3'ün okuduğu dosyalarda ExoPlayer'ın `KompozAudioRenderer`'ıyla da. Bu dosyaların etiketleri `kompoz-audio-tags`'indir (WavPack ve Monkey's Audio'da APEv2, DSF ve DSDIFF'te ID3v2, CAF'ın `info` parçası okunur). Bkz. [sınırlar](../../limits.tr.md#video-oynatıcı).

## Lisanslar ve patentler

Crate'ler KompozR'ındır, onun lisansıyla. ALAC Apple'ın açık biçimidir (belirtimi ve başvuru kodu 2011'de Apache Lisansı 2.0 ile yayımlandı); WavPack'in ve Monkey's Audio'nun biçimleri yazarlarınındır (David Bryant'ın; Matthew T. Ashland'ın), ikisi de açık kaynak. DSF Sony'nin, DSDIFF Philips'in yayımlanmış biçimidir. Hiçbir biçim telif ücreti taşımaz. ffmpeg, `wvunpack` ve SoX'u yalnızca testler, çıktıları karşılaştırmak için çalıştırır.

## Ayrıca bakınız

- [Yazılım ses çözücüleri](software-sound-decoders.md) (Opus, Vorbis, FLAC, MPEG sesi)
- [Yazılım video çözücüleri](software-video-decoders.md)
