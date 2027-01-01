# KompozR rehberi

KompozR, Jetpack Compose'un çalışma zamanını, Material 3'ü, gezinmeyi, yaşam döngüsünü ve araçlarını getiren, çok platformlu bir Rust uygulama platformudur. Arayüzü Compose'daki gibi, Kotlin yazımıyla (derleme zamanında çevrilir) ya da Rust ile yazarsınız; uygulama Linux'ta (Wayland ve X11), Windows'ta, macOS'ta, Android'de ve webde, KompozR'ın kendi platform katmanları ve kendi GPU çizicisiyle (Vulkan, Metal, WebGPU, Direct3D 11; eski donanım için OpenGL ES 3 ve WebGL 2) çalışır.

Bu rehberdeki her örnek iki kez gösterilir: önce Kotlin yazımıyla, sonra Rust ile. İkisi de gerçek koddur: [`docs/guide/examples`](../examples) içinde dururlar, sürekli tümleştirme her birini derler ve ekransız çalıştırır; bir sayfadaki kopya derlenen dosyadan farklıysa `cargo xtask docs --check` hata verir.

English: [../en/README.md](../en/README.md).

## Bölümler

1. [Başlarken](01-getting-started.md): kurulum, yeni bir uygulama, özellikler (çekirdek ve kütüphaneler), adları almak, sürümler ve uyumluluk, iki yazım, çalıştırma.
2. [Oluşturulabilirler ve durum](02-composables-and-state.md): `remember`, durumu yukarı taşımak, kaydedilen durum, etkiler, türetilmiş durum, saklanan değerler; Rust kapanışlarının neyi nasıl yakaladığı.
3. [Yerleşim](03-layout.md): satırlar, sütunlar, kutular, ağırlıklar, tembel listeler, fareyle kaydırma, kendi yerleşiminiz, akıcı ölçekleme, pikseller ve dp.
4. [Değiştiriciler](04-modifiers.md): sıraları, kendi değiştiricileriniz, içeriğin arkasına çizim.
5. [Metin ve giriş](05-text-and-input.md): biçemli metin, heceleme örüntüleri, akıcı değişen metin, metin alanları, yazılan metnin nasıl geldiği (tuş olayları ve metin girişi oturumları).
6. [Grafik ve animasyon](06-graphics-and-animation.md): `Canvas`, resimler (çözme, renkleri ve Ultra HDR, animasyonlu GIF'ler ve WebP'ler, ekran dışında çizme, kaydetme), canlandırılan değerler, `AnimatedVisibility`.
7. [Material 3](07-material3.md): `Scaffold`, çubuklar, bildirim şeritleri, temalar, KompozR'ın kendi hareketli bileşenleri.
8. [Gezinme, yaşam döngüsü ve ViewModel](08-navigation-lifecycle-viewmodel.md): türlü rotalar, ViewModel'ler ve durum akışları.
9. [Kaynaklar](09-resources.md): `kompozResources/`, arayüzün dilinde dizgiler, çoğullar, resimler, tarihler ve saatler.
10. [Platform hizmetleri](10-platform-services.md): pencereler (arkalarında buzlu cam, kendi görünümünde bir pencere, Yurt'ta masaüstünün istediği kendi çerçeve ve masaüstünün kendi ayarları, başka bir uygulamanın penceresi üstünde diyaloglar), sistem tepsisi, bildirimler, katman pencereleri (paneller ve başlatıcılar), farenin ayarları, uygulamanın kimliği, KompozR kütüphaneleri ve kurucuları, tek örnek, Windows'ta GPU arka ucu, eski donanım için OpenGL ES 3 ve WebGL 2, pano, sistemin kendi bağlam menüsü, gece modu, sürükle-bırak, dosya pencereleri, dosyaları kopyalamak, taşımak ve yeniden adlandırmak, kimlik doğrulama istemi ve güvenli pencereler, gizli bilgi deposu, ayarlar ve veriler (DataStore), titreşim, yazıldıkça çalan ses (çıkış aygıtları ve yüksek çözünürlüklü çıkış), QR kodları ve kamera, uygulamanın bildirimleri ve uzun işler, çalışma zamanı izinleri ve tüm dosyalara erişim, depolama birimleri (bağlamak, ayırmak, çıkarmak ve kilidini açmak), bir yayını yanıtlamak, JSON, başka bir uygulamanın yerel API'si, dosyaların türleri ve simgeleri, büyük metin dosyaları, PDF sayfaları, ses etiketleri, çalan sesin spektrumu, Android'de etkinlik olmadan çalışmak, WebView, Android'de bir videonun penceresi (dış yüzeyler, resim içinde resim, parlaklık, yön, sistem çubukları), masaüstünde ve web'de resim içinde resim, video ve HDR, KompozR'ın kendisinin çözdüğü videolar ve sesler, Android'in medya motorları, boşluksuz çalma listeleri ve çapraz geçişler, tek bir dosya olarak sunulan canlı bir akış, bir ortamın ne olduğu, bir videonun kapağı, log görüntü ve LUT'lar, video düzenleme ve dışa aktarma, pencerenin içinde mpv, izlenen klasörler ve kullanıcının klasörleri, arşivler, başka bir uygulamayı açmak, başka bir uygulamanın ekranını başlatmak, "Birlikte aç", paylaşmak, çöp kutusu, masaüstünün dosya yöneticisi, bir uçbirim, duvar kâğıdı ve uyanık tutulan aygıt, son kullanılan dosyalar, dosyaların kipleri ve sahipleri, bağlantılar ve kısayollar, küçük resimler, simge temaları ve ayrıcalıklı bir yardımcı, APK'lar ve başka bir uygulamanın dosya isteği.
11. [Erişilebilirlik](11-accessibility.md): anlam ağacı, her platformda ekran okuyucular.
12. [Sınama](12-testing.md): `kompoz::test`, ekransız arayüz sınamaları.
13. [Araçlar](13-tools.md): sıcak yeniden başlatma, önizlemeler, `kompoz add` ve `kompoz remove`, düzenleyiciler, paketleme, `kompoz doctor`, `kompoz licenses`, `kompoz packages`, ölçüm ve betikler.
14. [Kotlin yazımı](14-kotlin-syntax.md): neyin desteklendiği, Rust'a nasıl karşılık geldiği, sınırları.
15. [Çizelgeler](15-charts.md): çizgiler ve sütunlar, verileri, aralıkları, eksenleri ve renkleri, kaydırma ve yakınlaştırma, işaretleyiciler ve göstergeler, canlandırma, mumlar, pastalar.
16. [HTTP](16-http.md): Ktor'un istemcisi, eklentileri, çerezler ve kimlik doğrulama, WebSocket'ler, sunucunun gönderdiği olaylar, `MockEngine` ile testler.
17. [Uygulama güncellemeleri](17-updates.md): bildirim dosyasındaki güncellemeler, yönetici ve kartı, her kurulum türü, yeniden başlatmalar, imzalı sürümler.

Ayrıca: [çekirdeğin ve kütüphanelerin kataloğu](../../catalog.tr.md), [bileşenler listesi](../../components.tr.md), [bilinen sınırlar](../../limits.tr.md), [katkı rehberi](../../../CONTRIBUTING.tr.md).
