# Sıcak yeniden başlatma: `kompoz dev`

[`kompoz` aracının](https://github.com/kasimtmc/kompoz-tool) bir komutu olan `kompoz dev`, uygulamanın kaynaklarını izler ve her kaydedişte uygulamayı yeniden derleyip yeni derlemeyi eskisinin yerine başlatır. Uygulamanın kaydettiği durum yeniden başlatmadan sonra da yerindedir, penceresi de olduğu yerde kalır; böylece değişikliğinizi kaldığınız yerde görürsünüz.

```bash
kompoz dev                                 # uygulamanın klasöründe, bu bilgisayarda (varsayılan: masaüstü)
kompoz dev web                             # tarayıcıda: http://127.0.0.1:8765/
kompoz dev android                         # bir cihazda ya da öykünücüde (adb)
kompoz dev -p counter                      # bulunduğunuz çalışma alanının bir paketi (KompozR'ın kopyasında: örnekleri)
kompoz dev --manifest-path ../my-app/Cargo.toml
```

## Ne korunur

Yeniden başlatma, çalışan sürece kodun sıcak yüklenmesi değildir: Rust'ta çalışan bir programın işlevlerini değiştirmenin kararlı bir yolu yok. Eski sürecin durumuyla açılan yeni bir süreçtir; Android'in, süreci öldürülen bir uygulamayı geri getirdiği gibi. Bu yüzden yeniden başlatmadan sağ çıkan, süreç ölümünden sağ çıkandır:

- `remember_saveable` (Kotlin: `rememberSaveable`) değerleri ve `#[derive(Saveable)]` türler;
- bir ViewModel'in `SavedStateHandle`'ı;
- gezinme yığını (`NavHost`, Navigation 3'ün `rememberNavBackStack`'i);
- `remember_window_state()` (Kotlin: `rememberWindowState()`) ve masaüstünde her pencerenin başlığına göre yeri ve boyutu.

Düz `remember` durumu, süreç ölümünde olduğu gibi baştan başlar. Yeniden başlatmada kaybolan bir şey, Android uygulamayı arka planda durdurduğunda da kaybolurdu: onu kaydedilebilir yapın.

## Seçenekler

| Seçenek | |
| --- | --- |
| `-p <paket>` | Uygulamanın paketi, aracın içinde çalıştığı çalışma alanından biri. |
| `--manifest-path <Cargo.toml>` | Bildirim dosyasıyla uygulama: herhangi bir yerde, kendi çalışma alanında derlenen bir uygulama. Bu da `-p` de yoksa bulunulan klasörün Cargo.toml'u. |
| `--bin <ad>` | Birden çok programı varsa hangisi. |
| `--release` | Yayın derlemesi. |
| `--headless` | Masaüstü: uygulama ekransız platformda (`KOMPOZ_HEADLESS=1`), betikler ve sürekli tümleştirme için. |
| `--port <n>` | Web: sunucunun portu (8765). |
| `--threads` | Web: sayfa kökenler arası yalıtılmış sunulur, iş parçacıklı çözme modülü her derlemede yanında derlenir ([yazılım video çözücüleri](software-video-decoders.md#video-oynatıcıda)). |
| `--serial <cihaz>` | Android: hangi cihaz (`adb -s`). |
| `--gradle`, `--no-gradle` | Android: Gradle ile ya da onsuz (KompozR'ın önceden derlenmiş Android köprülerinden) derler; ikisi de yoksa araç her kurulumda kendisi seçer (aşağıda). |
| `--bridges <klasör>` | Android: Gradle'sız derlemenin kullanacağı önceden derlenmiş Android köprüleri. |
| `--polling` | Sistemin dosya olayları yerine dosyalara saniyede iki kez bakılır. |
| `-- <bağımsız değişkenler>…` | Masaüstü: uygulamanın kendi bağımsız değişkenleri (örneğin bir derin bağlantı). |

## Nasıl çalışır

**İzleme.** Uygulamanın çalışma alanındaki paketlerin dizinleri (KompozR'ın kendi paketleri için KompozR'ınki, başka bir yerde yapılmış bir uygulama için kendi çalışma alanı) sistemin kendi dosya olaylarıyla izlenir: Linux'ta inotify, Windows'ta `ReadDirectoryChangesW`, macOS'ta FSEvents; başka bir yerde ya da sistem reddettiğinde (inotify izlemeleri tükendiğinde) dosyalara saniyede iki kez bakılır. Derleme çıktısı ve araç dizinleri (`target`, `build`, `out`, `dist`, `node_modules`, `.git` ve öbür gizli dizinler) ile düzenleyicilerin geçici dosyaları (`~` yedekleri, `.swp`, `#…#`) dışarıda kalır. Bir değişiklik dalgası (bir düzenleyicinin kaydı, bir `git checkout`) 300 ms sessizlik bekler, sonra tek bir derleme yapılır. Rust kaynakları, Kotlin yazımının `.kr` dosyaları, bildirim dosyaları ve kaynaklar hepsi sayılır: `kompoz_file!` ile okunan bir `.kr` dosyası, onu okuyan paketin kaynağıdır.

**Başarısız bir derleme** cargo'nun hatalarını terminalde gösterir; uygulama olduğu gibi çalışmayı sürdürür. Hatayı düzeltip yeniden kaydedin.

**Masaüstü.** Uygulama üç değişkenle başlatılır:

- `KOMPOZ_STATE_FILE`: kaydedilen durum uygulama biterken buraya yazılır, başlarken okunur (bir betiğin ya da sınamanın da kullanabildiği dosya).
- `KOMPOZ_WINDOW_FILE`: her pencerenin yeri (platform bir uygulamanın pencerelerini yerleştirmesine izin veriyorsa: pencereleri bileşikçinin yerleştirdiği Wayland'de değil), boyutu ve yerleşimi, başlığına göre; uygulama biterken yazılır, o başlıkta bir pencere açılırken kullanılır.
- `KOMPOZ_DEV_CONTROL=stdin`: araç, uygulamadan standart girdisine yazdığı bir `quit` satırıyla bitmesini ister. Uygulama, kullanıcısı kapattığında olduğu gibi biter; durumu ve pencereleri yazılır. Girdisi kapanırsa (araç durdurulduysa) uygulama da biter.

İki dosya da `target/kompoz-dev/<paket>/` içindedir ve `dev` başlarken boşaltılır: bir oturum temiz başlar, yeniden başlatmaları durumu korur. Windows'ta programın bir kopyası çalışır; böylece bir sonraki derleme programı değiştirebilir. Uygulama 10 saniye içinde bitmezse öldürülür ve durumu kaydedilmez.

Uygulamayı kendiniz kapatırsanız `dev` bekler: bir sonraki değişiklik onu yeniden başlatır. Ctrl+C `dev`'i ve uygulamayı bitirir.

**Web.** Uygulama web için derlenir (`kompoz web build` gibi) ve sunulur. Sunulan sayfa sunucuya bir sonraki derlemeyi sorar ve olunca yeniden yüklenir; web platformu uygulamanın durumunu, her yeniden yüklemede olduğu gibi, sekmenin `sessionStorage`'ında tutar. Başarısız bir derleme sayfayı olduğu gibi bırakır ve bunu konsoluna yazar.

**Android.** Uygulama kendi Gradle projesinindir, `kompoz new --android`'in bildirim dosyasının yanına yaptığı `android/` klasörü, ya da böyle bir klasörü olmayan uygulama için aracın aynı şablondan onun hedef dizininde yaptığı proje (`target/kompoz/android/<paket>/`): uygulama kimliği `[package.metadata.kompoz]` kimliği, etkinliği o kimliğin `MainActivity`'sidir. Önce cihazın ABI'si için derlenip kurulur: uygulamanın boş etkinliğinden başka kendi Kotlin'i yoksa ve KompozR'ın hazır Android köprüleri onun KompozR'ına uyuyorsa Gradle'sız ve JDK'sız (`kompoz package android`'in derlediği gibi), yoksa Gradle ile; araç nedenini söyler. `--gradle` ve `--no-gradle` seçer, `--bridges <dizin>` köprülerin yerini verir. Yol her kurulumda yeniden seçilir. Ondan sonra Rust'taki (ya da Kotlin yazımının bir `.kr` dosyasındaki) bir değişiklik, Gradle derlemesinin yaptığı gibi yalnızca kitaplığı cargo-ndk ile yeniden derler, uygulamanın kendi dosyalarına iter (`run-as`: yani bir hata ayıklama derlemesi) ve uygulamayı bir süreç ölümünden geçirerek geri getirir: HOME (Android etkinliğin durumunu kaydeder), `am kill`, `am start`. `KompozActivity` hata ayıklanabilir bir uygulamada itilen kitaplığı APK'dakinden önce yükler; bir yayın derlemesi ona hiç bakmaz. Uygulamanın Android projesinin kendi dosyalarındaki (Kotlin'i, bildirim dosyası, kaynakları) bir değişiklik APK'yı aynı yoldan yeniden derleyip kurar; kurulum uygulamayı bitirir, durumu o zaman baştan başlar.

## Kendi uygulamanızda

Eklenecek bir şey yok: `App::run`, `application` ve `single_window_application` bu değişkenleri okur. Aynı değişkenler `kompoz dev` olmadan da çalışır: kaydedilen durumunu çalıştırmalar arasında korumak için uygulamanızı `KOMPOZ_STATE_FILE=state.bin` ile çalıştırın.
