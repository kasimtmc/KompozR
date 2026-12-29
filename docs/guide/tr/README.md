# KompozR rehberi

KompozR, Jetpack Compose'un çalışma zamanını, Material 3'ü, gezinmeyi, yaşam döngüsünü ve araçlarını getiren, çok platformlu bir Rust uygulama platformudur. Arayüzü Compose'daki gibi, Kotlin yazımıyla (derleme zamanında çevrilir) ya da Rust ile yazarsınız; uygulama Linux'ta (Wayland ve X11), Windows'ta, macOS'ta, Android'de ve webde, KompozR'ın kendi platform katmanları ve kendi GPU çizicisiyle (Vulkan, Metal, WebGPU, Direct3D 11) çalışır.

Bu rehberdeki her örnek iki kez gösterilir: önce Kotlin yazımıyla, sonra Rust ile. İkisi de gerçek koddur: [`docs/guide/examples`](../examples) içinde dururlar, sürekli tümleştirme her birini derler ve ekransız çalıştırır; bir sayfadaki kopya derlenen dosyadan farklıysa `cargo xtask docs --check` hata verir.

English: [../en/README.md](../en/README.md).

## Bölümler

1. [Başlarken](01-getting-started.md): kurulum, yeni bir uygulama, özellikler (çekirdek ve kütüphaneler), adları almak, iki yazım, çalıştırma.
2. [Oluşturulabilirler ve durum](02-composables-and-state.md): `remember`, durumu yukarı taşımak, kaydedilen durum, etkiler, türetilmiş durum; Rust kapanışlarının neyi nasıl yakaladığı.
3. [Yerleşim](03-layout.md): satırlar, sütunlar, kutular, ağırlıklar, tembel listeler, kendi yerleşiminiz, pikseller ve dp.
4. [Değiştiriciler](04-modifiers.md): sıraları, kendi değiştiricileriniz, içeriğin arkasına çizim.
5. [Metin ve giriş](05-text-and-input.md): biçemli metin, metin alanları, yazılan metnin nasıl geldiği (tuş olayları ve metin girişi oturumları).
6. [Grafik ve animasyon](06-graphics-and-animation.md): `Canvas`, resimler (çözme, renkleri ve Ultra HDR, animasyonlu GIF'ler ve WebP'ler, ekran dışında çizme, kaydetme), canlandırılan değerler, `AnimatedVisibility`.
7. [Material 3](07-material3.md): `Scaffold`, çubuklar, bildirim şeritleri, temalar.
8. [Gezinme, yaşam döngüsü ve ViewModel](08-navigation-lifecycle-viewmodel.md): türlü rotalar, ViewModel'ler ve durum akışları.
9. [Kaynaklar](09-resources.md): `kompozResources/`, arayüzün dilinde dizgiler, çoğullar, resimler.
10. [Platform hizmetleri](10-platform-services.md): pencereler, sistem tepsisi, bildirimler, pano, sürükle-bırak, dosya pencereleri, kimlik doğrulama istemi ve güvenli pencereler, gizli bilgi deposu, titreşim, QR kodları ve kamera, çalışma zamanı izinleri ve tüm dosyalara erişim, depolama birimleri, Android'de etkinlik olmadan çalışmak, WebView, uygulamanın kimliği, Android'de bir videonun penceresi (dış yüzeyler, resim içinde resim, parlaklık, yön, sistem çubukları), video ve HDR, Android'in medya motorları, bir ortamın ne olduğu, log görüntü ve LUT'lar, pencerenin içinde mpv.
11. [Erişilebilirlik](11-accessibility.md): anlam ağacı, her platformda ekran okuyucular.
12. [Sınama](12-testing.md): `kompoz::test`, ekransız arayüz sınamaları.
13. [Araçlar](13-tools.md): sıcak yeniden başlatma, önizlemeler, düzenleyiciler, paketleme, ölçüm ve betikler.
14. [Kotlin yazımı](14-kotlin-syntax.md): neyin desteklendiği, Rust'a nasıl karşılık geldiği, sınırları.
15. [Çizelgeler](15-charts.md): çizgiler ve sütunlar, verileri, eksenleri ve renkleri.
16. [HTTP](16-http.md): Ktor'un istemcisi, eklentileri, çerezler ve kimlik doğrulama, WebSocket'ler, sunucunun gönderdiği olaylar, `MockEngine` ile testler.
17. [Uygulama güncellemeleri](17-updates.md): bildirim dosyasındaki güncellemeler, yönetici ve kartı, her kurulum türü, yeniden başlatmalar, imzalı sürümler.

Ayrıca: [çekirdeğin ve kütüphanelerin kataloğu](../../catalog.tr.md), [bileşenler listesi](../../components.tr.md), [bilinen sınırlar](../../limits.tr.md), [katkı rehberi](../../../CONTRIBUTING.tr.md).
