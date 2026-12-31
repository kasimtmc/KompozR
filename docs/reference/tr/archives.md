# Arşivler: kompoz-archive

KompozR'ın arşivleri, bir dosya yöneticisinin kullandığı gibi: bir arşiv açılır ve bir klasör gibi listelenir, bir
dosyası okunur, bir girdisi, bir seçimi ya da tamamı açılır; dosyalardan ve klasörlerden arşivler yapılır. Bunlar
ilerlemeyle, iptalle ve programın hatalara ve alınmış adlara verdiği yanıtlarla olur. Her biçim KompozR'ın kendi kodu
ya da saf Rust bir paket: sistemden hiçbir şey bağlanmaz, aynı API her platformda vardır. Rehberin "Arşivler" bölümü
kullanımını gösterir. English: [archives.md](../en/archives.md).

## Özellikler: her biçim ayrı

`kompoz-archive` yalnızca bir programın adını verdiği biçimleri derler: bir uygulamanın güncelleyicisi Linux'ta
`tar` ve `gz`, Windows'ta ve macOS'ta `zip` okur, başka hiçbir şey derlemez. Şemsiye pakette kütüphane `archive`'dir,
her biçim kendi özelliğidir:

| `kompoz` | `kompoz-archive` | Kattığı | Bağımlılıkları |
|---|---|---|---|
| `archive` | (yok) | `Archive`, `create`, `ops` türleri, `Format::is_available` — biçimsiz | yok |
| `archive-zip` | `zip` | zip: saklanmış ve sıkıştırılmış girdiler, zip64, Unix kipleri, bağlar | miniz_oxide |
| `archive-tar` | `tar` | tar: ustar, GNU uzun adları ve bağları, pax | yok |
| `archive-gz` | `gz` | gzip (RFC 1952), `tar` ile `.tar.gz` | miniz_oxide |
| `archive-xz` | `xz` | xz, `tar` ile `.tar.xz` | lzma-rust2, kompoz-crypto |
| `archive-zst` | `zst` | Zstandard (RFC 8878), `tar` ile `.tar.zst` | yok |
| `archive-write` | `write` | yazıcılar: `create`, her biçimin kodlayıcısı | (`xz` ile lzma-rust2'nin kodlayıcısı) |

`Format::is_available()` bu derlemenin bir biçimi okuyup okumadığını, `Format::can_create()` yazıp yazmadığını söyler;
özelliği kapalı bir biçim `Error::Unsupported` ile geri çevrilir, hiçbir zaman eksik bir işlev olmaz.

## Açmak ve listelemek

`Archive::open(path)` dosyanın ilk baytlarını okur ve bir zip'i, bir tar'ı, gzip, xz ya da Zstandard ile sıkıştırılmış
bir tar'ı ya da tek bir `.gz`, `.xz` ya da `.zst` dosyasını (dosyanın kökü adında tek girdi) açar.
`Archive::open_with(path, limits, observer)` [sınırlar](#sınırlar-ve-güvenlik) ve bir gözlemci alır: sıkıştırılmış bir
tar listelenmek için baştan sona çözülür, ilerlemesi arşiv dosyasından okunan baytlardır ve gözlemci onu iptal
edebilir.

- `entries()`: arşivin sırasıyla her girdi, ardından yollarının gerektirdiği ama arşivin listelemediği klasörler
  (kip `0o755`, zaman 0).
- `list(folder)`: bir klasörün içindekiler, ada göre (`""` arşivin tepesi); `entry(path)`: bir girdi, klasörünki de.
- `size_of(path)`: bir dosyanın ya da bir klasörün altındaki her şeyin açılınca tuttuğu bayt (`""`: tamamı).
- `read_file(path)`, `copy_file(path, out)`: bir dosyanın baytları.
- Her `Entry`'nin `path`'i (göreli, `/` ile ayrılmış, denetlenmiş), `kind`'ı (`File`, `Directory`,
  `Symlink(target)`, `HardLink(target)`, bir aygıt ya da FIFO için `Special`: listelenir, hiç açılmaz), `mode`'u
  (Unix izin bitleri), `size`'ı ve `mtime`'ı (1970'ten beri saniye, UTC) vardır.
- Bir zip girdisinin `mtime`'ı, varsa ek alanlarının UTC zamanıdır (NTFS'inki, Info-ZIP'in genişletilmiş zaman
  damgası `UT`, onun eski Unix alanı `UX`); yoksa MS-DOS zamanıdır: APPNOTE'taki gibi dilimi yazılmamış bir yerel
  zaman (Python'un `zipfile`'ı ve Windows'taki zip'lerin çoğu yalnızca bunu yazar), bu makinenin o tarihteki yerel
  saatiyle, yaz saati de hesaba katılarak okunur (Linux'ta, Android'de ve macOS'te C kütüphanesinin dilimi, `TZ` ya
  da sistemin; Windows'ta sistemin kendi dilimi, yıllık kurallarıyla; web'de UTC). Saatlerin iki kez gösterdiği bir
  zaman (geri alındıklarında) önceki andır; atladıkları bir zaman boşluğun uzunluğu kadar sonraya kayar (03:00'ten
  04:00'e bir boşlukta 03:30, 04:30 olur): `java.time`'ın çözdüğü gibi.

Bir zip dosyasından okunur (konumlu okumalarla: birkaç gigabaytlık bir dosya belleğe alınmaz), merkez dizini
listelenir; bir tar başından bir akış olarak okunur.

## Açmak (çıkarmak)

`archive.extract(selection, into, &options, observer)` `selection`'daki girdileri (her biri altındakilerle; boş bir
seçim: tamamı) `into` klasörüne açar; klasör yoksa yapılır.

- Seçilen bir girdi, bir dosya yöneticisinin sürükleyip çıkardığı gibi kendi adıyla gider: seçilen `a/b/c`,
  `into/c`'dir ve altındakiler `into/c/…`. `ExtractOptions { full_paths: true, .. }` bütün yolu korur
  (`into/a/b/c`). Boş bir seçim her yolu olduğu gibi tutar.
- Alınmış bir ad sorulur (`Observer::conflict`): `Replace` oradakini önce kaldırır, `Skip` girdiyi ve altındakileri
  bırakır, `KeepBoth` onu ilk boş adla yanına koyar ("report (2).pdf", "photos (2)", "backup (2).tar.gz"), `Merge`
  (klasörler) oradaki klasörün içine açar, içinde alınmış her ad sırası gelince sorulur. `Decision::for_all` yanıtı
  türünün (dosyalar, klasörler) sonraki her çakışması için tutar. Bu çıkarmanın kendi yaptığı bir klasöre sormadan
  birleştirilir.
- Bir dosya yanındaki gizli bir parça adıyla yazılır (`.<ad>.<part_suffix>`, `ExtractOptions::part_suffix`,
  varsayılan `part`: Raf `raf-part` verir) ve yalnızca bütün olunca, önce kipi ve zamanı konarak adına çevrilir; bu
  arada alınmış bir adın üzerine yazılmaz (dosya boş bir ad alır). İptal edilirse ya da başarısız olursa parça dosyası
  kaldırılır.
- Bağlar en son yapılır (bir bağın içinden hiçbir şey yazılmaz), klasörlerin kipleri en son, en derindekinden
  başlayarak konur (yazma izni olmayan bir klasör onu yitirmeden önce doldurulur).
- Okunamayan ya da yazılamayan bir girdi sorulur (`Observer::error`): `Retry` yeniden dener, `Skip` onu bırakır
  (`Report::skipped`'de sayılır), `Abort` `Failure::Failed { path, error }` ile durur.
- `Report::placed` seçilen her girdinin nereye gittiğini listeler (yanına konduysa boş adını).

Okuyucuların eski `ZipReader::extract` ve `TarReader::extract`'ı (güncelleyicininkiler) bütün arşivi aynı motorla yeni
ya da boş bir klasöre açar: her denetim hiçbir şey yazılmadan önce yapılır, her sorun bir hatadır.

## Arşiv yapmak

`create(sources, target, format, &options, observer)` `sources`'tan (dosyalar, klasörler, bağlar) `target`'ı yapar;
her biri tuttuğu her şeyle kendi adı altında, bir klasörün girdileri ad sırasıyla.

- zip: her dosya sıkıştırılır (boşsa saklanır), Unix kipi dış özniteliklerde, zamanı Info-ZIP'in genişletilmiş
  zaman damgasında (UTC; `unzip`, bsdtar ve 7-Zip ikisini de geri koyar) ve MS-DOS alanlarında bu makinenin yerel
  saatiyle (Info-ZIP'in ve 7-Zip'in yolu: `UT`'yi bilmeyen bir okuyucu, Python'un `zipfile`'ı ya da Windows Gezgini,
  dosyaların yerel saatini gösterir), bir bağ bağ olarak saklanır, adlar UTF-8'dir;
  bir girdi ya da arşiv 4 GiB'ı ya da 65535 girdiyi geçince zip64'ün kayıtları yazılır.
- tar: POSIX ustar üstbilgileri; yolu, bağı, boyutu, zamanı ya da kimlikleri ustar'ın alanlarına sığmayan bir
  girdinin önünde bir pax genişletilmiş üstbilgisi; uid ve gid korunur (Unix), kullanıcı ve grup adları yazılmaz.
  `.tar.gz`, `.tar.xz`, `.tar.zst`: o tar biçimin kodlayıcısından geçer.
- `Format::Gz`, `Format::Xz`, `Format::Zst`: tek bir dosyanın tek sıkıştırılmış dosyası.
- Kaynaklar arasındaki bir aygıt, FIFO ya da soket bırakılır (atlanmış sayılır).
- Arşiv gizli parça adıyla yazılır ve bütün olunca adına çevrilir; `target` bu arada alındıysa ilk boş adı alır.
  `Report::placed` onun yoludur.
- `CreateOptions::level`: deflate'in ve gzip'in 0 ile 9 arası (varsayılan 6), xz'nin ön ayarı 0 ile 9 (6),
  Zstandard'ın 1 ile 9 (3).

`kompoz_archive::write` kompoz aracının yeniden üretilebilir paket yazıcılarını tutar (`write::zip`, `write::tar`,
`write::gzip`: sabit sıra, tek zaman, `SOURCE_DATE_EPOCH`). Bunların bir zip'i o zamanı `UT`'de ve MS-DOS
alanlarında makinenin yerel saatiyle değil UTC takvim zamanıyla tutar: her makinede aynı baytlar.

## Gözlemci

`ops` modülünün türleri Raf'ınkilerdir (`raf-ops`): `Progress` (yapılan ve toplam öğeler ve baytlar, eldeki girdi),
`Conflict`, `Answer` (`Replace`, `Skip`, `KeepBoth`, `Merge`), `Decision`, `ErrorAnswer` (`Retry`, `Skip`, `Abort`),
`Observer` (`progress`, `conflict`, `error`, `cancelled`; her birinin varsayılanı var: ilerleme yok, ikisini de tut,
dur, hiç iptal yok), `Failure` (`Cancelled`, `Failed`), `Report`, `free_name` ve `part_name`. `Silent` her varsayılanın
gözlemcisidir. İşlem gözlemciyi kendi iş parçacığında çağırır: bir program onu bir işçi iş parçacığında çalıştırır ve
söylenenleri arayüzüne taşır.

## Sınırlar ve güvenlik

- Arşiv açılırken her yol denetlenir: göreli, `..` yok, kök ya da sürücü yok, ters bölü yok (Windows'ta bir ayırıcı);
  `.` ve boş parçalar atılır. Böyle bir yolu olan bir arşiv açılmaz (`Error::UnsafePath`).
- Bir bağın hedefi açıldığı klasörün içinde kalmalıdır — bağın düştüğü yerde denetlenir; arşivin içinde kalan ama
  seçimin klasöründen çıkan bir bağ tek başına açılınca geri çevrilir. Arşivin bir bağının ya da dosyasının altına,
  ya da orada zaten olan bir bağın içinden hiçbir şey açılmaz.
- `Limits` (varsayılan açılınca 64 GiB, bir milyon girdi, 128 MiB'lık bir pencere ya da sözlük): girdileri daha
  fazlasını söyleyen bir arşiv, daha fazlasına çözülen sıkıştırılmış bir tar, daha büyük bir pencere isteyen bir
  Zstandard çerçevesi ya da xz bloğu, bellek alınmadan geri çevrilir (`Error::TooLarge`). Girdileri verilerini
  paylaşan bir zip (üst üste binen zip bombası) açılırken geri çevrilir; her girdinin verisi bildirilen boyutuna ve
  CRC-32'sine tutulur.

## Zstandard: KompozR'ın kendisi

Çözücü zstd'nin yazdığı her çerçeveyi okur, bir sözlükle yapılanlar dışında (geri çevrilir, `Error::Unsupported`):
sıkıştırılmış, ham ve RLE bloklar; Huffman ile kodlanmış düz baytlar (bir ya da dört akış, ağacının ağırlıkları doğrudan
ya da FSE ile, yinelenen ağaçlar); FSE ile kodlanmış diziler (önceden tanımlı, RLE, kendi ve yinelenen tablolar);
yinelenen uzaklıklar; atlanabilir çerçeveler; çerçevede varsa içerik boyutu ve XXH64 sağlaması denetlenir. Kodlayıcı
128 KiB'lık bloklardan tek bir çerçeve yazar: eşleşmeler 512 KiB'lık (düzey 1) ile 4 MiB'lık (düzey 6-9) bir
pencerede karma zincirleriyle bulunur, düzey 3'ten başlayarak tembelce; yinelenen uzaklıklar kullanılır, düz baytlar
Huffman ile (kod uzunlukları en çok 11 bit), diziler en az tutan tabloyla (önceden tanımlı, tek simge ya da kendi) FSE
ile kodlanır; kodlama kazandırmıyorsa bir blok ham ya da RLE bırakılır; sağlama her zaman yazılır.

Boyutları, başvuru zstd 1.6.0'ın yanında (bayt; sürüm derlemesi; `zstd_ratios` sınaması):

| Girdi | Düzey 1 / `zstd -1` | Düzey 3 / `zstd -3` | Düzey 9 / `zstd -9` | `zstd -19` |
|---|---|---|---|---|
| sözcükler ve sayılar, 150 000 | 41 247 / 39 717 | 39 167 / 37 562 | 33 314 / 35 552 | 30 493 |
| metin, gürültü ve sıfırlar, 170 000 | 44 387 / 44 071 | 42 937 / 41 986 | 38 588 / 40 526 | 35 593 |
| 1,4 MB, ilk 700 KB'ı yinelenmiş | 392 608 / 371 697 | 189 309 / 179 716 | 155 265 / 170 416 | 140 208 |
| gürültü, 300 000 | 300 023 / 300 019 | 300 023 / 300 019 | 300 023 / 300 019 | 300 019 |

Düzey 1 ve 3'te başvurunun yaklaşık %6 yakınındadır; 9'da `zstd -9`'dan küçüktür ve `zstd -19`'un yaklaşık %10
yakınındadır, saniyede yaklaşık 4 MB hızla (düzey 3: yaklaşık 70 MB/s). En iyi ayrıştırıcısı (zstd'nin
`btopt`/`btultra`'sı, düzey 16 ve üstü), uzak eşleşmesi ve sözlükleri yoktur.

## xz

`.xz` kabı KompozR'ın kendisidir (akışlar, bloklar, dizin ve son bilgi denetlenir, akış dolgusu, CRC-32, CRC-64 ve
SHA-256 denetimleri — SHA-256 kompoz-crypto'nunki); LZMA2 ve delta süzgeci saf Rust lzma-rust2 paketinindir, BCJ
süzgeçleri de (x86, PowerPC, IA-64, ARM, ARM-Thumb, SPARC, ARM64, RISC-V). Kendi kabı sözlük sınırını tutar:
`Limits::max_window`'dan fazlasını isteyen bir blok, sözlüğü ayrılmadan geri çevrilir. Kodlayıcı tek bloklu tek bir
akış yazar, CRC-64.

## Sınandı

Sistemin zstd 1.6.0'ının ve xz 5.8.5'inin yaptığı başvuru dosyalarına karşı (`tests/fixtures/make-compressed.py`: her
düzey ve strateji, sağlamasız, uzun bir pencere, birkaç çerçeve ve akış, atlanabilir bir çerçeve, xz'nin denetimleri,
blok boyutları ve süzgeçleri), GNU tar'ın, bsdtar'ın, 7-Zip'in ve Python'un yaptığı arşivlerle; yazılan, bu paket ve
kuruluysa sistemin `unzip`, `7z t`, GNU tar, bsdtar, `zstd -d` ve `xz -d`/`xz -t`'si tarafından geri okunur. `zstd` ve
`xz` bulandırma hedefleri (`cargo xtask fuzz run --group archive`) her baytı sınırları içinde çözer, küçük parçalarla
okunan bir akışı bütünüyle karşılaştırır ve çözülenden kodlayıcının yaptığını yeniden çözer.
