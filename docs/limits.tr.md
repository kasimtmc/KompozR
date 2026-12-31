# KompozR'ın bilinen sınırları

KompozR'ın henüz yapmadıkları, bilerek sonraya bırakılanlar ve gerçek donanımda elle değil yalnızca sürekli
tümleştirmede, wine altında ya da öykünücüde denenenler. Burada yazmayan her şeyin Compose'daki gibi çalışması
beklenir; burada yazmayan bir fark, bildirilmeye değer bir hatadır.

## Dağıtım ve imzalama

- crates.io'da yayımlanmadı: KompozR'ı git deposundan (ya da sürümün kaynak arşivinden) kullanın.
- Hiçbir yerde kod imzalama kimliği kullanılmıyor: macOS uygulamaları geçici (ad hoc) imzalı (Gatekeeper onları
  tanınmayan bir geliştiricinin sayar), Android APK'ları, uygulamanın kendi anahtar deposu verilmedikçe
  (`kompoz package android --release --keystore`), hata ayıklama anahtarıyla imzalı, Windows programları imzasız.
  (aşama 20) Bir sürümün imzaladığı yalnızca `SHA256SUMS`'tır, KompozR'ın sürüm anahtarıyla (signify'ın Ed25519'u,
  `SHA256SUMS.sig`); güncelleyici onu denetler, hiçbir paketin kendi imzası ondan gelmez.
- Düzenleyici eklentileri henüz VS Code Marketplace'te ya da JetBrains Marketplace'te yok; `editors/` altından
  derlenir.
- Flatpak, uygulamanın programından yerelde oluşturulur; Flathub'a bir şey yayımlanmadı.
- (aşama 20) Önceden derlenmiş paketler (GStreamer, WPE WebKit, libmpv, lavapipe ve Vulkan yükleyicisi, Android
  köprüleri) kompoz aracının GitHub'daki `packages-1` sürümünün dosyalarıdır; her biri kurulurken SHA-256'sıyla
  denetlenir, imzalı değildir. Nelerin olduğu ve olmadığı: "Paketleme ve yayın".

## Linux

- Giriş yöntemleri (text-input-v3, XIM) gerçek bir fcitx5 ya da IBus ile elle denenmedi.
- Gerçek bir pencerede elle denenmeyenler: kaydırma çubuklarının üstünde durma ve onları sürükleme, menülerde klavyeyle
  dolaşma, ölçekleri farklı ekranlar arasında sürükleme simgeleri, X11'de dokunarak sürükleme.
- (aşama 20) Faresi ana makineninkinin aktarılmışı olan bir sanal makinede (QEMU'nun GTK penceresi `virtio-tablet` ya
  da `usb-tablet` ile; bir uzak masaüstü de öyle) ana makinedeki dokunmatik yüzeyin dokunarak tıklamayla çift
  dokunuşu bir tıklamadır, üçüncü dokunuş çift tıklama olur: ana makinenin libinput'u ilk dokunuşun bırakılışını
  bekletir ve ikinci basılışı hemen arkasından gönderir, konuk sistem de onlara vardıkları anın zamanını verir;
  ikinci basılış Compose'un 40 ms'lik çift dokunma alt süresinin altında kalır (dokunuşların kendi zamanları konuğun
  bileşikçisine varmadan kaybolur). Farenin çift tıklaması, dokunmatik yüzeyin basılarak tıklanması ve konuğa
  doğrudan verilen bir dokunmatik yüzey (QEMU'nun `virtio-input-host-pci`'ı) çift tıklamadır.

## Linux (Wayland)

- Bir `Window`'un konumu ve `alwaysOnTop` uygulanmaz: Wayland'de bir istemcinin bunları belirlemesine yarayan bir
  protokol yok.
- Bildirim alanı panelleri (`Window(popup = …)`), birleştiricide varsa wlr-layer-shell kullanır (KDE Plasma, Sway,
  Hyprland); başka yerlerde (GNOME) süssüz sıradan pencerelerdir.
- (aşama 21) Katman pencereleri (`Window(layer = WindowLayer(…))`, aynı wlr-layer-shell), birleştiricide layer-shell
  yoksa (GNOME) kendi boyutunda süssüz sıradan bir pencere olarak açılır: yer ayıramaz, öne alınmış kalamaz, bir
  kenara yapışamaz. Çıktıyı birleştirici seçer; pencere bir çıktı isteyemez. KDE Plasma'nın kwin'inde (görüntü
  testleri) ve iç içe çalışan cosmic-comp 1.12'de (bir `Top` paneli ve süssüz saydam sıradan bir pencere, 2026-12-28)
  çalıştı; oradaki bulanıklığa ve gerçek bir DRM oturumuna, layer-shell'li başka birleştiricilere (sway, Hyprland)
  bakılmadı. Yer ayıran bir katmanın münhasır alanı (exclusive zone) kalınlığıdır: kenar boşluğunu birleştirici ekler,
  öbür pencereler kalınlık + kenar boşluğu kadar uzak durur. `shadow`'u olan kenarlıksız saydam bir katmanın yüzeyi o
  kadar büyüktür (gölgesinin payı, bağlı olduğu kenarlarda kenar boşluğuna kırpılır): birleştiriciye kenar boşluğu bu
  pay kadar eksik, münhasır alan bu pay kadar fazla verilir, böylece ayrılan yer aynı kalır; yeter ki birleştirici kenar
  boşluğunu münhasır alana eklesin (wlroots, Smithay ve KWin ekler; eklemeyen bir birleştiricide öbür pencereler
  yalnızca kalınlık ve pay kadar uzak durur). Gölge ve payı tıklama almaz. Çıktısı giden bir katman (birleştiricinin
  `closed`'ı) birleştiricinin seçtiği çıktıda, içeriği korunarak yeniden açılır: iki sanal çıktısı sırayla kapatılan
  bir kwin'de denendi; KWin bütün çıktıları kapatmaz, bu yüzden hiç çıktı kalmadığında birinin geri gelmesini bekleme
  yalnızca birim testleriyle sınandı.
- (aşama 21) Bir katman penceresinin `LayerKeyboard::OnDemand`'i wlr-layer-shell'in 4. sürümünü ister: klavyenin ya
  hepsini ya hiçbirini bilen daha eski bir birleştiricide hiç klavye almaz (açılırken klavyenin hepsini alıp kapanana
  dek öbür pencerelerden almak yerine), yani böyle bir katmana yazı yazılamaz; orada tuşları alması gereken bir katman
  `Exclusive` olmalıdır.
- (aşama 21) `LayerKeyboard::Exclusive` klavyeyi katman kapanana dek yalnızca `Top` ve `Overlay` katmanlarında tutar
  (protokolün kuralı); `Bottom` ve `Background`'da birleştirici odağı öbür pencerelerdeki gibi taşıyabilir.
- Bir `MenuBar` masaüstünün genel menüsüne yalnızca KDE Plasma'da (onun appmenu protokolüyle) gider, başka
  masaüstlerinde gitmez.
- Giriş yöntemleri zengin içerik (resim, dosya) gönderemez: text-input-v3 yalnızca metin taşır.
- PRIMARY seçimi (orta tıkla yapıştırma) desteklenmez; Compose for Desktop'ta da yoktur.
- (aşama 20) ext-data-control ya da wlr-data-control yoksa (GNOME'un Mutter'ı, Weston) uygulama yalnızca kendi
  penceresinde klavye varken kopyalayabilir: wl_data_device'ın seçimini yalnızca odaktaki istemci belirleyebilir.
  Bunlardan biri varsa (KDE Plasma, wlroots birleştiricileri) arka planda ve hiçbir pencere açık değilken de kopyalar.
- (aşama 20) Çerçevesiz bir pencerenin gölgesi (`Window(shadow = …)`) ve yuvarlak köşeleri, KDE Plasma'nın kwin'inin
  gösterdiğinden geri okundu (görüntü testlerinde kendine ait bir kwin ile); GNOME'un Mutter'ına, Sway'e ve Weston'a
  bakılmadı. Girdi bölgesi gölgenin yerinin ve yuvarlak köşelerin gerektirdiği gibi ayarlanır; bunların üstünden
  arkadaki pencereye bir tıklama test birleştiricisinde betiklenemez (uygulamanın kendi betiği uygulamanın içine
  tıklar) ve elle denenmedi.

## Linux (X11)

- X11'de çizim tabletleri kalem olarak okunmaz (basınç ya da silgi yok); Wayland'in tablet-v2'si okunur.
- Pano, `MULTIPLE` ve `TIMESTAMP` hedeflerini yanıtlamaz.
- X giriş yöntemi açılırken sürecin yerel ayarı bir anlığına değiştirilir (SDL'nin yaptığı gibi); o sırada başka
  bir iş parçacığı yerel ayarı okursa bu güvenli değildir.
- (aşama 20) Çerçevesiz bir pencerenin X11'deki gölgesi ve yuvarlak köşeleri bir birleştirme yöneticisi (onun 32 bitlik
  görseli) ve girdisi için X Shape uzantısı ister; `_GTK_FRAME_EXTENTS`'i (pencerenin gölge yeri olmadan geometrisi)
  KWin, Mutter ve GTK'yi bilen pencere yöneticileri izler, ötekiler gölgenin yerini de pencereyle birlikte yerleştirir
  ve yaslar. Yalnızca XWayland altında sınandı, Xorg'da elle denenmedi.
- (aşama 20) Xorg altında bir dokunmatik yüzeyin dokunarak tıklamayla çift dokunuşu bir tıklama olabilir: Xorg'un
  libinput sürücüsü olaylara gönderdiği anın zamanını verir, libinput'un beklettiği ilk dokunuşun bırakılışı sonraki
  basılışın zamanını alır, Compose'un 40 ms'lik çift dokunma alt süresinin altında kalır. Wayland'de bileşikçinin
  zamanları dokunuşların kendi zamanlarıdır ve bu bir çift tıklamadır.
- (aşama 21) Bir kenardaki (`Top`, `Bottom`, `Start`, `End`, `Left`, `Right`) katman penceresi (`Window(layer = …)`)
  yer ayırsın ayırmasın bir dock penceresidir (ayırdığı yerde `_NET_WM_STRUT_PARTIAL` ile); köşedeki, `Center` ya da
  `Fill` olan süssüz bir yardımcı (utility) penceredir. RandR'ın birincil monitöründedir, çalışma alanına
  (`_NET_WORKAREA`) değil bütün monitöre göre yerleşir: aynı kenardaki masaüstü panelinin üstüne biner, aynı kenarda
  yer ayıran iki katman üst üste dizilmez. X11'de yalnızca iki düzey vardır: `Top` ve `Overlay` ikisi de
  `_NET_WM_STATE_ABOVE`, `Background` ve `Bottom` ikisi de `_NET_WM_STATE_BELOW`'dur. Klavye: `Exclusive` açılırken
  etkinleştirilir (`_NET_ACTIVE_WINDOW`), `OnDemand` eşlenirken odak almaz (`_NET_WM_USER_TIME` 0), `None` hiç almaz
  (WM_HINTS'te giriş kapalı); yine de bir pencere yöneticisi bir dock'a odağı vermeyebilir ve kullanıcı başka bir
  pencereye tıklayarak odağı `Exclusive` bir katmandan alabilir. İki monitörün arasındaki bir kenarda (soldakinin sağ
  kenarı, alttakinin üst kenarı) yer ayıran bir katman hiç yer ayırmaz: EWMH'nin strut'ları ekranın kenarından sayılır,
  orada `_NET_WM_STRUT_PARTIAL` komşu monitörün de bütün genişliğini ya da yüksekliğini alırdı. Kenar boşluğu ve boyutu
  dp'dir, `Xft.dpi` değişince piksel olarak yeniden yerleştirilir (görüntü testlerinde). Pencere yöneticisinin
  strut'ı, düzeyleri ve odağı nasıl ele aldığına yalnızca XWayland altında bakıldı, Xorg'da elle bakılmadı.

## Windows

Windows GitHub'ın `windows-latest` çalıştırıcılarında, wine altında ve (18. aşamada) gerçek bir bilgisayarda çalıştı
(Windows 11, Ryzen 5 7600, Radeon RX 6600 ve Ryzen'in Radeon tümleşik GPU'su): medyası (Media Foundation'ın ve
KompozR'ın çözücüleri, HDR10, HLG, Dolby Vision, yerel video katmanı, ses, Bluetooth kulaklık), platform paketinin
testleri ve gösteri uygulaması elle bakılarak; (20. aşamada) aynı bilgisayarda yeniden (Windows 11 25H2) gösteri
uygulaması Microsoft'un Japonca giriş yöntemiyle, Ekran Okuyucusu (Narrator) ve NVDA ile. Aşağıdakiler elle denenmedi.

- Kalemler (basınç eğrisi, silgi, yan düğme, havada tutma), dokunmatik ekranlar ve hassas dokunmatik yüzeyler
  (kıstırma, kaydırma, savurma): sürekli tümleştirme yalnızca bir dokunuş ve bir kalem basışı gönderir.
- Giriş yöntemleri: (aşama 20) gerçek TSF metin hizmetleri o bilgisayarda, gösteri uygulamasının metin alanında
  denendi: Microsoft'un Japonca giriş yöntemi (birleştirme alanın içinde altı çizili, aday penceresi imlecin yanında,
  metnin onaylanması), Çince (Basitleştirilmiş, Pinyin) ve Korece giriş yöntemleri. Yeniden dönüştürme, dokunmatik
  klavye, el yazısı paneli, sesle yazma ve IMM32 giriş yöntemleri denenmedi.
- Explorer, Outlook, tarayıcılar ve Word ile sürükle-bırak ve sürükleme resimleri elle denenmedi.
- UI Automation: (aşama 20) Ekran Okuyucusu (Narrator) ve NVDA gösteri uygulamasını o bilgisayarda okudu (Sekme
  tuşuyla düğmeler, alanlar ve onay kutuları; Ekran Okuyucusu'nun fareyle okuma ayarı açıkken farenin altındaki her
  öğe). Accessibility Insights ile denenmedi; sağdan sola yatay listelerin kaydırma yüzdeleri aynalanmaz.
- Ayarlar'dan tema, vurgu rengi ve duvar kâğıdı değiştirme, slayt gösterisi ve ekran başına duvar kâğıtları
  denenmedi; yüksek karşıtlık yalnızca birim testleriyle sınandı.
- Pencere çerçevesi (yerleşim düzenleri açılır penceresi, Mica, koyu başlık çubukları, saydam pencereler)
  yalnızca sürekli tümleştirme testleriyle sınandı; `KOMPOZ_DECORATIONS=kompoz` ile Windows 10'un ince üst
  kenarlığı çizilmez. (aşama 20) Çerçevesiz bir pencerenin boyutlandırma şeridi, başlık çubuğu düğmelerinin Windows'a
  bildirilmesi (`Modifier.windowCaptionButton`: uygulamanın Büyüt düğmesinin üstünde yaslama düzenleri), gölge yerinin
  işaretçiyi geçirmesi ve opak çerçevesiz bir pencerenin yuvarlak köşeleri (Windows 11'in kendi yarıçapı:
  `cornerRadius` orada yalnızca onları açar) birim testleriyle ve sürekli tümleştirmenin gerçek Windows'unda sınandı,
  elle denenmedi. Katmanlı bir pencere (wine) piksellerinin alfasıyla isabeti kendisi sınar: orada boyutlandırma şeridi
  yalnızca pencerenin çizdiği yerdedir.
- Saydam bir pencere DirectComposition üzerinden gösterilir (çizicinin bağdaştırıcısı dokularını paylaşıyorsa hiçbir
  kare geri okunmaz; paylaşmıyorsa, sürekli tümleştirmenin lavapipe'ındaki gibi, geri okunup yüklenir);
  DirectComposition'ın olmadığı yerde (wine) katmanlı bir penceredir ve değişen her karede karenin tamamı geri okunur.
  Çizmediği yerlerdeki tıklamalar, katmanlı pencerede olduğu gibi arkasındaki pencereye gider; çizilmiş sayılan yer
  piksel geri okunmadan karenin çizimlerinden anlaşılır: şekiller, çizgiler ve kırpmalar geometrileriyle (yuvarlak
  köşeli bir kartın köşesinin dışındaki tıklama arkaya geçer), ama yazılar, resimler ve efektli ya da esnetilmiş bir
  katmandaki çizimler kutularıyla; bu yüzden bir resmin ya da bir yazının harfleri arasındaki saydam bir piksel,
  katmanlı pencerede almayacağı tıklamayı alır. Gerçek farenin tıklamasının onun içinden başka bir programın
  penceresine geçişi yalnızca sürekli tümleştirmenin gerçek Windows'unda sınanır.
- Gerçek bildirim alanındaki simgeler, bildirim balonları ve bildirim merkezi, Explorer'ın yeniden başlaması,
  odak yardımı, ekran başına DPI değişimleri ve çok ekranlı çalışma alanları elle denenmedi.
- Yanında gönderilen lavapipe'ın yetkili bir süreçte doğrudan yüklenmesi yalnızca sürekli tümleştirmede çalıştı.
- (aşama 21) Bir katman penceresi (`Window(layer = …)`) `WS_EX_TOOLWINDOW` bir penceredir; yer ayırdığı yerde bir
  AppBar'dır (`ABM_NEW`, `ABM_SETPOS`, `ABM_ACTIVATE`, `ABM_WINDOWPOSCHANGED`, `ABM_REMOVE`, `WM_DESTROY`'da da),
  birincil monitördedir. `Background` ve `Bottom` ikisi de
  `HWND_BOTTOM`'dadır (Windows'ta masaüstü simgeleriyle pencereler arasında bir katman yoktur), `Overlay` yalnızca en
  üstte (topmost) olur: görev çubuğununkinin üstünde bir düzey yoktur. Yer ayıran (AppBar olan) bir `Top` katmanı kendi
  monitöründe tam ekran bir uygulama açıkken onun hemen arkasına geçer (`ABN_FULLSCREENAPP`, o zaman öndeki pencere;
  sıradan pencerelerin yine üstündedir), sonra yine en üstte olur; kabuk uygulamanın kapandığını hiç bildirmezse bir
  yedek yolu yoktur: katman yeniden açılana dek en üstte olmaz; yer ayırmayan birine kabuk bunu bildirmez, o tam ekran
  uygulamaların (çerçevesiz bir video, bir oyun) üstünde kalır, `Overlay` gibi. `Exclusive` klavyeyi katman açılırken
  alır; kullanıcı başka bir pencereye tıklayarak onu alabilir. Kapanırken öndeki pencere olan (foreground) bir katman
  bu yeri, yok edilmeden önce aldığı pencereye verir (`Exclusive` açılırken, tıklanınca ya da dokunulunca, öne
  getirilince aldığı), o pencere hâlâ varsa (aynı iş parçacığının aynı tanıtıcısı) ve görünüyorsa; yoksa altındaki,
  Windows'un kendisinin seçeceği en yakın pencereye (araç penceresi değil, görev çubuğu ya da en üstteki başka bir
  katman gibi; boyutsuz değil); hiçbir zaman bir `LayerKeyboard::None` katmanına değil. Sisteme bırakıldığında Windows
  11'de başlatıcı kapanınca öndeki pencere None paneli oldu (gerçek bir PC'de görüldü); wine altında kapananın
  altındaki pencere, yani panel, etkinleşir. Bir None katmanına tıklama `MA_NOACTIVATE` ile yanıtlanır, `to_front` onu
  yalnızca öne alır, etkinleştirmez. Pencere testi wine altında çalıştı; geri verilenin başka bir uygulamanın
  penceresi olduğu durum gerçek bir PC'de elle denenecektir (`examples/layer-panel`). AppBar'ın davranışı birim
  testleriyle ve wine altında bir çalıştırmayla (açılır, görülecek appbar yoktur) sınandı, gerçek bir PC'de sınanmadı:
  süreç öldürülünce (ABM_REMOVE çalışmaz) panelin çalışma alanı, aynı kenardaki görev çubuğu, çözünürlük ve ölçek
  değişimleri `examples/layer-panel`'in README'sinde elle denemek için yazılıdır.
- (aşama 21) Bir katman penceresinin köşeleri (`cornerRadius`) Windows'ta DWM'nindir
  (`DWMWA_WINDOW_CORNER_PREFERENCE`): pencere ekranın kenarına değerken (kenar boşluğu olmayan, bir kenardaki panel)
  DWM köşeleri kare çizer, değmeyince (kenar boşluğuyla ya da `Center`) yuvarlak. Gölgesi ve ayırdığı alan KompozR'ındır,
  bundan etkilenmez.

## macOS

macOS yalnızca GitHub'ın sanal Mac'lerinde (Apple'ın sanallaştırılmış Metal aygıtı) çalıştı, gerçek bir Mac'te
hiç çalışmadı.

- VoiceOver yalnızca sürekli tümleştirmenin sanal Mac'inde çalıştı. Her çalıştırmada bir sınama penceresi,
  VoiceOver'ın okuduğu gibi başka bir süreçten Erişilebilirlik arayüzüyle okunur (roller, etiketler, değerler,
  çerçeveler, üst öğeler, eylemler, odak, Sekme tuşu, bildirimler) ve VoiceOver imleci pencerede gezdirilir
  (söyledikleri, bir düğmeye ve bir anahtara uyguladığı eylem). Rotor, hızlı gezinme, izleme dörtgeni komutları,
  kabartma yazı, VoiceOver ile listeler, ızgaralar, iletişim kutuları ve kaydırma, Accessibility Inspector ve gerçek
  bir Mac denenmedi.
- Giriş yöntemleri: basılı tutunca açılan aksan menüsü, imleçten uzakta Japonca yeniden dönüştürme ve dikte
  düzeltmeleri denenmedi.
- Durum öğeleri ve bildirimler elle (gerçek tıklamalar, koyu menü çubuğu, izin sorusu, bildirim balonları) ve
  birden çok ekranda pencere konumları denenmedi.
- Sürekli tümleştirmede bazı pencere durumu adımları (simge durumuna küçültme, tam ekran, etkinleştirme) sanal
  Mac'te atlanabilir; o adımlar o zaman bir şey kanıtlamaz.
- Kalemin eğimi okunur ama iletilmez (işaretçi olayları Compose'daki gibi yalnızca basıncı taşır).
- (aşama 20) Çerçevesiz bir pencerenin gölgesi macOS'un kendisinindir, pencerenin çizdiğinden çıkarılır:
  `Window(shadow = …)` onu açar ya da kapatır; yarıçapı, rengi, kayması ve yayılması izlenmez. Boyutlandırma şeridi ve
  başlık çubuğunda çift tıklama (Sistem Ayarları'nın `AppleActionOnDoubleClick`'i) yalnızca sürekli tümleştirmenin
  sanal Mac'inde sınandı; macOS'ta sağ tıklama için pencere menüsü yoktur.
- (aşama 20) Çift tıklama süresi (`NSEvent.doubleClickInterval`) ölçüler güncellenirken okunur: AppKit onun
  değiştiğini bildirmez, Sistem Ayarları'ndaki bir değişiklik açık bir pencereye sonraki ölçü değişikliğiyle ulaşır.
- (aşama 21) Bir katman penceresi (`Window(layer = …)`) bir pencere düzeyinde durur (`Background` masaüstü resminin
  hemen üstünde, simgelerinin altında, `Bottom` sıradan pencerelerin hemen altında, `Top` yardımcı panellerin düzeyinde,
  uygulama pencerelerinin önünde ama Dock'un ve menü çubuğunun arkasında, `Overlay` Dock'un ve menü çubuğunun üstünde),
  her çalışma alanında, birincil ekranın görünür alanındadır (menü çubuğunun altı, Dock'un yanı; `Fill` o alandır).
  `reserve_space` hiçbir şey ayırmaz: macOS'ta bir pencerenin öbür uygulamaları kenarından uzak tutması için bir API
  yoktur, bu yüzden büyütülmüş pencereler panelin alanını örtebilir (`Top` düzeyindeki panel onların üstünde kalır ama
  onlar küçültülmez). `Background` ya da `Bottom` bir katman uygulama pencerelerinin altındadır ve onların altında
  kalabilir; `LayerKeyboard::None` olan bir pencere hiç anahtar pencere olmaz; `Exclusive` olan açılırken anahtar
  penceredir, ama kullanıcı başka bir pencereye tıklayarak bunu alabilir. Ekranlar değişince (çözünürlük, Dock boyutu)
  katman yeniden yerleştirilir, ama kendini gizleyip gösteren bir Dock geç izlenebilir. Başka bir uygulamanın tam ekran
  çalışma alanında gösterilmez (`FullScreenAuxiliary` yok); `Overlay` tam ekran bir uygulamanın üstünde görünmeyebilir.
  Gerçek bir Mac'te hiç çalıştırılmadı.

## Android

Android elle yalnızca bir telefonda (Xiaomi 14 Ultra) ve sürekli tümleştirmede API 34 öykünücüsünde denendi.

- Bir aygıtta denenmeyenler: gerçek bir otomatik doldurma hizmeti, canlı çeviri, içerik yakalama, uzun ekran
  görüntüsü arayüzü, ADPF, kare hızı oylarının kategorileri, başka uygulamalardan ve başka uygulamalara
  sürüklemeler. (Aşama 20, 2026-12-25: gösteri uygulamasının telefonun gerçek duvar kâğıdından aldığı renkler
  (`kompoz-wallpaper-color-scheme`) ve videosunun resim içinde resim penceresi (`kompoz-pip`) telefonda denendi.)
- Kalemle el yazısı ve kalem hareketleri (API 34 ve sonrası) hiçbir aygıtta denenmedi: telefonda kalem yok,
  öykünücü de kalem taklit edemiyor.
- (aşama 20) Vulkan sürücüsü olmayan ya da sürücüsü bozuk sürücüler listesinde olan bir aygıt, uygulama `gles`
  kütüphanesini (kompoz-gpu-gles) eklediyse OpenGL ES 3 ile çizer; eklemediyse desteklenmez. OpenGL ES arka ucu
  bir telefonda çalıştı (Xiaomi 14 Ultra, Adreno 750, `KOMPOZ_GPU=gles`): çizer ve SurfaceView'in penceresi
  değiştikçe (döndürülünce, arka plana gidip gelince) EGL yüzeyi yeniden yapılır; öykünücüde ve Vulkan'ı olmayan
  bir aygıtta denenmedi.
- Her açılır pencerenin ve iletişim kutusunun kendi `WindowInfo`'su vardır (Compose'un kendi pencereleri gibi), ama
  pencere odağı KompozR'ınkidir: etkinliğin penceresi odaktayken en üstteki odaklanabilir olanı odaktadır; sistemin
  çizdiği bir iletişim kutusunun (başka bir uygulamanınki, giriş yönteminin seçicisi) üstünde görünen bir açılır
  pencere ayırt edilmez.
- Aynı süreçte yeniden yapılan bir etkinlik uygulamanın kompozisyonunu ve tüm durumunu korur; uygulamanın Java ya da
  Kotlin kodunun etkinliğin kendi nesnelerinde tuttuğu (`KompozActivity` alt sınıfının alanları) etkinliğindir, yeniden
  yapılır. Sistemin öldürdüğü bir süreç sıfırdan başlar (`rememberSaveable`'ın kaydedilen durumu dışında).
- (aşama 20) Erişilebilirlik ağacı ve içerik yakalama, üstlerine çizilen kardeşlerinin altında kalan düğümleri
  Compose'un Android'deki gibi dışarıda bırakır (her düğüm, dokunma sınırlarının hiçbir şeyin örtmediği kısmıyla
  bildirilir); masaüstleri ve web, Compose Desktop'taki gibi onları tutar. Süreç içinde (konağın ağacı
  Android'in okuduğu gibi) ve bir telefonda sınandı (Xiaomi 14 Ultra: bir yüzeyin altındaki düğme
  `uiautomator dump`'ta yok; TalkBack, gösteri uygulamasının gezinme çekmecesi açıkken yalnızca çekmecenin
  öğelerini okudu, altındaki sayfayı okumadı).
- Sıcak yeniden başlatma (`kompoz dev android`) bir telefonda (Xiaomi 14 Ultra) çalıştı: uygulamanın kendi
  kaynaklarının ya da platformun bir değişikliği derlenir, yüklenir ya da durumu korunarak yeniden başlatılır;
  Gradle ile de Gradle'sız da (20. aşama); öykünücüde denenmedi.
- Katlanabilir bir aygıtın katları aygıtın WindowManager eklentilerinden (`androidx.window.extensions`, yansımayla
  erişilir: KompozR androidx.window bağımlılığı eklemez) gelir; bunlar olmayan bir aygıtta (çoğu telefon, öykünücünün
  varsayılan kalıpları) kat yoktur, duruş varsayılandır. Süreç içinde denendi (konağa bildirilen katlar, onlardan
  çıkan duruş); henüz katlanabilir bir aygıtta ya da katlanabilir öykünücüde denenmedi.
- Hassas işaretçi boyutlandırması, Android TV'nin eksen kaydırması, sistemin animasyonları kapalıyken esneyen kaydırma
  taşması ve uygulamanın kenardan kenara biçemleri süreç içinde denendi; aygıtta Android'in bildirdiğine (klavyeleri
  ve fareleri, `FEATURE_LEANBACK`, `ANIMATOR_DURATION_SCALE`, pencerenin çubukları) dayanırlar, henüz birinde
  denenmedi.
- Dinamik renkler her sürümde Android 12'nin eşlemesini alır: Android 14'ün kendi şema renkleri
  (`system_primary_light` ve ötekiler, Compose'un `dynamicLightColorScheme34`'ü) okunmaz.

## Web

- (aşama 20) WebGPU'su olmayan tarayıcılar (26'dan önceki Safari, Linux'ta WebKit, onu kapatmış bir tarayıcı),
  uygulama `gles` kütüphanesini (kompoz-gpu-gles) eklediyse WebGL 2 ile çizer; eklemediyse desteklenmez.
- Yalnızca başsız Chrome'da (SwiftShader'ın WebGPU'su) ve Firefox'ta sınandı; sürekli tümleştirmede gerçek GPU
  yok. Gerçek bir NVIDIA GPU'lu başsız Chrome yerel denemelerde aygıtını yitirdi.
- (aşama 20) Giriş yöntemi (gizli metin alanı), pano ve `sessionStorage`'daki kayıtlı durum başsız Chrome'da ve
  Firefox'ta `cargo xtask web test` ile uçtan uca sürülür: bir giriş yönteminin birleştirmesi tarayıcının kendi
  yolundan (Chrome'da DevTools'un `Input.imeSetComposition`'ı, Firefox'ta WebDriver BiDi üstünden TextInputProcessor)
  — birleştirilen metin büyür, imleci içinde kayar, onaylanır, iptal edilir —, her adımda alanın metni, imleci ve
  birleştirilen aralığı denetlenir; Ctrl+A, Ctrl+C ve Ctrl+V ile metin araç çubuğunun Kopyala ve Yapıştır'ı
  tarayıcının panosuyla (sayfanın başka bir parçasının kopyaladığı yapıştırılarak); durum yeniden yüklemeden sonra
  geri gelir, yeni bir sekmede gelmez. Sürülmeyenler: gerçek bir giriş yönteminin kendi arayüzü (CJK giriş yönteminin
  aday penceresi, telefon klavyesinin önerileri: bir telefonun Chrome'unda elle denendi), başka bir uygulamanın
  kopyaladığı (başsız tarayıcıların panosu kendilerinindir) ve bırakmalar (yalnızca birim testleri).
- Uygulamanın bir sürüklemesi sayfadan yalnızca tarayıcının `dragstart`'ıyla başladıysa (basılı tutulup
  kaydırılınca) çıkabilir; tuvalden sonradan çıkan bir sürükleme çıkamaz.
- Dosya seçiciler gerçek bir tarayıcıda açılmadı (başsız tarayıcılar onları gösteremez).
- Sıcak yeniden başlatma (`kompoz dev web`) gerçek bir tarayıcıda, bir Android telefondaki Chrome'da çalıştı
  (uygulamadaki bir değişiklik derlendi, sayfa yeniden yüklendi, kaydedilen durumu korundu); bir masaüstünün
  tarayıcısında elle çalıştırılmadı.
- Kalemin eğimi iletilmez.
- (aşama 20) Dokunarak seçme: gerçek bir telefonda (Android 16'da Chrome) seçim ve tutamakları, metin araç çubuğu
  (Kopyala, Kes, Tümünü seç ve Chrome'un pano izni verildikten sonra Yapıştır; yazıları tarayıcının dilinde),
  bunlar ve uzun basışlar boyunca klavyenin açık kalması ve klavyenin önerileriyle Türkçe yazma denendi; başka bir
  telefonda ya da tarayıcıda denenmedi. Araç çubuğu ve klavye başsız Chrome'da da (CDP'nin dokunma olaylarıyla:
  Kopyala, Kes, Yapıştır — uygulamanın kopyaladığı ve başka bir uygulamanınki —, panoya yazılıp panodan okunarak)
  ve `cargo xtask web test`'in betiğiyle sınanır. Araç çubuğu tarayıcının menüsü değil, sayfanın kendi öğesidir
  (Paylaş, Çevir ya da sistemin öbür öğeleri yok); pano boş
  olsa bile bir alanda Yapıştır sunulur (sayfa sormadan bilemez) ve ilk Yapıştır tarayıcının iznini sorar (Chrome) ya
  da yapıştırma düğmesini gösterir (Safari, Firefox); düz http ile sunulan bir sayfada (localhost değilse) tarayıcının
  Clipboard API'si yoktur, Yapıştır yalnızca uygulamanın kopyaladığını yapıştırır. Web'de otomatik doldurma hiç
  sunulmaz.

## GPU ve çizim

- Arka uçlar: Vulkan, Metal, WebGPU, (Windows'ta) Direct3D 11 ve (aşama 20, `gles` kütüphanesiyle: Linux, Android,
  web) OpenGL ES 3.0 / WebGL 2; masaüstü OpenGL, OpenGL ES 2 ya da Direct3D 12 yok. Direct3D 11 özellik düzeyi 11_0
  ister: 10_x donanımda WARP çizer.
- (aşama 20) Eski ve sınırlı donanımın arka ucu OpenGL ES 3 / WebGL 2 (kompoz-gpu-gles), ötekilerin çizdiğini aynı
  gölgelendiricilerle (GLSL ES 3.00'leri) çizer, ama eksiği vardır: HDR çıktı yok (EGL'in pencereleri de WebGL'in
  tuvali de SDR gösterilir); kopyasız video yok (dmabuf, `AHardwareBuffer` ya da paylaşılan doku içe alınmaz: çözülen
  kareler yüklenir, web'in `<video>` kareleri `texSubImage2D` ile kopyalanır); GPU zamanlaması yok; boru hatları
  yalnızca çizim iş parçacığında yapılır (başka birinde ısıtılan yok) ve uygulama çalışırken kaynaktan derlenir
  (boru hattı önbelleği yok: bir boru hattının ilk kullanımı her çalıştırmada uzun sürer); `R16`/`Rg16` dokular
  yalnızca `EXT_texture_norm16` ile (video düzlemleri yarım kayan noktalıya düşer), kayan noktalı hedefler yalnızca
  sürücü onlara çizebiliyorsa (`EXT_color_buffer_float` ya da `_half_float`, OpenGL ES 3.2); pencere bir dokuya
  çizilir ve her karenin sonunda pencerenin arabelleğine kopyalanır (arabelleğin yaşı tutulmaz: her kare baştan
  çizilir); WebGL GPU'yu bekleyemez (kareleri tarayıcı ayarlar). Linux'un kendiliğinden sırası onu GPU'da Vulkan'dan
  sonra ve işlemcide Vulkan'dan (lavapipe) önce alır, orada yalnızca bir GPU'da: işlemcide çizen bir sürücü
  (llvmpipe, softpipe, SwiftShader) lavapipe için atlanır, ancak ondan sonra (hiç Vulkan sürücüsü olmayan bir sistem)
  ya da uygulama veya `KOMPOZ_GPU=gles` OpenGL ES'i seçtiğinde alınır; Android'inki Vulkan'dan, web'inki WebGPU'dan
  sonra; ekransız platformunki (testler, ekran görüntüleri) Vulkan'ı önde tutar. Bir pencerenin kareleri, pencere
  arkasındakini gösterdiği sürece (saydam bir pencere, altında yerel bir video katmanı) alfalarını korur (Wayland'de
  EGL'in arabellekleri ARGB, X11'de pencerenin yapılandırması kendi görselininki); WebGL tuvalinin her zaman bir alfa
  kanalı vardır (bir bağlamınki yerel bir katman geldiğinde değişemez), içinden bir şey görünmediği sürece her karenin
  sonunda opak yapılır. GPU testleri Linux'ta (Mesa'nın Intel sürücüsü ve llvmpipe, NVIDIA'nınki) ve web'de başsız
  Chrome'da, Firefox'ta (Xvfb'de, llvmpipe: Linux'ta başsız Firefox WebGL bağlamı yapamıyor) ve WebKit'te
  çalıştı; sürekli tümleştirme, Sayaç'ı ve yerel video katmanını llvmpipe üzerinde Wayland (Weston) ve X11 (Xvfb)
  pencerelerinde çalıştırır; gerçek pencereler bir dizüstünün Intel tümleşik GPU'sunda ve NVIDIA RTX 4060'ında KDE
  Plasma'nın Wayland oturumunda ve Xwayland'inde çalıştı (Sayaç tıklandı ve yeniden boyutlandı, yerel video katmanı,
  saydam bir pencere); Android'de bir telefonda (Adreno 750) elle denendi. Bir pencerenin GPU'su pencere sisteminindir
  (ekranın; `__NV_PRIME_RENDER_OFFLOAD=1` ya da `DRI_PRIME=1` ile PRIME'ın yük aktarım GPU'su), meğer ki
  `KOMPOZ_GPU_DEVICE` ya da Discrete önceliği başkasını istesin (`EGL_EXT_explicit_device`; o GPU ekran için
  çizemiyorsa, iç içe bir birleştiricinin altındaki gibi, yine pencere sisteminin GPU'su); penceresiz bir aygıt EGL'in
  aygıtları arasından Vulkan'ın GPU'larını seçtiği gibi seçer.
- Direct3D 11'in gölgelendiricileri uygulama çalışırken Windows'un kendi `d3dcompiler_47.dll`'i ile derlenir (DXBC
  getirilmez: derleyicisi yalnızca Windows'ta çalışır): bir boru hattının uygulamanın ilk çalışmasındaki ilk
  kullanımı daha uzun sürer; bayt kodu sonra uygulamanın önbellek dizininde, KompozR ya da derleyici
  güncellenene dek tutulur (`KOMPOZ_GPU_TRACE=1` önbellekte bulunanları, bulunmayanları ve derlemenin süresini
  günlüğe yazar). Sürekli tümleştirmede ölçüldü (WARP, Sayaç, hata ayıklama derlemesi, 2026-12-26): ilk açılış
  220-280 ms, sonrakiler 97-111 ms sürer; fark, derlenen 7 giriş noktasıdır (pencere ve yazı tipleriyle yan yana,
  kendi iş parçacıklarında ~245 ms derleme). `d3dcompiler_47.dll` işlemcide derler, yani gerçek bir GPU'nun ilk açılışı da
  aşağı yukarı bu kadar öder. Bunun için önceden derlenmiş DXBC getirilmez: onu yalnızca Windows'un fxc'si yapar,
  yani her gölgelendirici değişikliğinde bayt kodunu yeniden yapmak için bir Windows makinesi gerekirdi
  (KompozR'ın gölgelendiricileri her makinede yapılır), sabitlerin çeşitlerini de çizici çizerken seçer; bedel ise
  makine ve KompozR sürümü başına bir kez ödenir. Eniyilenmeden derlenir (sürücü
  kendi kodunu yaparken eniyiler): `d3dcompiler_47.dll` eniyilediğinde dalları AMD'nin sürücüsünde yanlış çizdi. Takas zinciri FLIP_DISCARD'dır: her kare tutulan kareyi bütünüyle ona kopyalar
  (Vulkan'ınki bir görüntünün hâlâ tuttuğunu yeniden kullanır). Kaldırılan bir aygıt (TDR) yeniden yapılır ve her şey
  yeniden çizilir; Vulkan kaybedilen bir aygıttan henüz dönmez. Üç düzlemli paylaşılan video dokuları (I420) alınmaz
  (Windows'un çözücüleri NV12 ve P010 verir).
- Metal yalnızca sürekli tümleştirmenin sanal Mac'lerinde çalıştı; Apple işlemcili ya da AMD/Intel GPU'lu bir
  Mac'te hiç çalışmadı.
- Windows, sürekli tümleştirmede lavapipe (yazılımla Vulkan) üzerinde, wine altında ve gerçek bir GPU sürücüsünde
  (AMD'ninki: Radeon RX 6600 ve Ryzen'in tümleşik GPU'su) çalıştı; NVIDIA'nın ve Intel'in Windows sürücüleri denenmedi.
  Direct3D 11 wine altında (wined3d), sürekli tümleştirmede WARP'ta ve o bilgisayarda (RX 6600, tümleşik GPU'su ve
  WARP) çalıştı; HDR çıkışı, aygıt kaybından dönüş ve birden çok ekran yalnızca test planının elle yapılan
  adımlarının dediği kadar denendi. Ekran tümleşik GPU'dayken RX 6600'de Direct3D 11 ile çizilen bir pencere
  (`KOMPOZ_GPU_DEVICE` öteki GPU'yu adlandırarak) orada sürücüde takıldı, süreci yeniden başlatmaya dek
  sonlandırılamadı; nedeni henüz anlaşılmadı. Otomatik seçim ekranın GPU'sunda çizer; 10 s'de bitirmeyen bir GPU
  artık kaybedilmiş sayılır (planın sonraki seçimi çizer).
- (aşama 20) İlk karenin 40–58 ms'lik takılmaları ölçüldü, nedenleri giderildi: sistemin yazı tiplerinin taranması
  (artık uygulama başlarken kendi iş parçacığında) ve ilk başlatmada karenin içinde yapılan boru hatları (artık
  önce yerleşik bir listeden, sonra uygulamanın kendi listesinden önceden hazırlanır). Kalan: sürücünün önbelleği
  olmayan bir başlatma, ilk karesinin gerek duyduğu boru hatlarını sürücü derlerken bekler (bir dizüstünün Intel
  GPU'sunda, Sayaç'ta 47–72 ms); listede olmayıp sonradan ilk kez gereken bir boru hattı da kendi karesinde yapılır
  (orada, sürücünün önbelleği yokken, her biri yaklaşık 45–55 ms). Glifler, ipuçlayıcı ve yolların bölünmesi o ilk
  karenin toplam 5–8 ms'sini aldı. Yalnızca Linux'ta (dizüstü Intel ve NVIDIA GPU'larında) ölçüldü.
- (aşama 20) Bir kütüphanenin kendi gölgelendiricileri (çizicinin eklenti yolu, kompoz-video'nunkiler gibi)
  KompozR'ın `cargo xtask shaders` komutuyla derlenir; bu, KompozR'ın deposunun bir kopyasını ve gölgelendirici
  araçlarını (Slang, SPIRV-Cross, spirv-val, glslang) ister; `kompoz` aracının bunun için bir komutu yoktur.
  Derlenmiş dosyalar depoya işlenir; kütüphaneyi derlemek için bu araçların hiçbiri gerekmez.
- Bir karodan (4096 px; aygıtın dokuları daha küçükse daha az) büyük bir bitmap'e karolar hâlinde çizilir, karolar
  hâlinde tutulur ve çizilir. Tuttuğu, hepsini tutan tek bir dokunun tuttuğuyla bit bit aynıdır (bir bitmap'in
  çiziminin her pikseli bitmap'te bulunduğu yerden hesaplanır, resimlerin dokuları kaynakta bulundukları yerden
  okunur); yalnızca ağlar (`drawVertices`) ve perspektifteki şekiller, değerlerini GPU her karonun hedefi boyunca ara
  değerle bulduğundan, birkaç pikselde 255'in bir adımı kadar ayrılabilir. Karolarından başka bir bitmap'e çizilen bir
  bitmap tek bir dokudan çizilmiş gibi, bit bit aynı örneklenir; mipmap'lerle (FilterQuality.Medium) boyunun
  1/16'sına kadarki düzeylerden (daha küçük bir çizim o düzeyi örnekler). Ekrana karolarından çizilen biri, tek bir
  dokusundan 255'in bir adımı içindedir (GPU'nun süzmesi her dokuda ayrı yuvarlar: SwiftShader'da piksellerin altıda
  birine kadarında). Bir arka plan efekti (altındakinin bulanıklaştırılması) bir karonun parçasından en çok 16 px
  öteye okur; bir resim gölgelendiricisi, bir maske ya da bir ağ böyle bir bitmap'i bir karoya küçültülmüş olarak
  örnekler.
- Daha küçük istenen bir resim çözülürken küçültülür, hiçbir zaman bütünüyle tutulmaz: PNG (geçmeli olan da), WebP
  (kayıplı, kayıpsız, alfalı, animasyonlu olanın ilk karesi), JPEG, GIF (geçmeli olan da, animasyonlu olanın ilk
  karesi) ve BMP satır satır (JPEG, iş parçacıklarının her biriyle blok satırı blok satırı); pikselleri, bütün resmin
  ortalamasıyla bitine kadar aynıdır (1/8'e çözülen 3000 x 2000'lik biri 24 MB yerine en çok 0,4 ile 2,2 MB tutar).
  Bir istek ya da yükleyicisi öyle derse (`allowJpegDctScaling(true)`) JPEG önce ters DCT'leriyle en çok 1/8'ine
  küçültülür. Aşamalı bir JPEG'in gereken katsayıları yine tutulur (DCT ile 1/2'de 37 MP için yaklaşık 70 MB; DCT'siz
  hepsi), bileşenleri ayrı taramalarda gelen birinin de örnekleri. Animasyonlu bir WebP'nin
  ya da GIF'in tuvali oynarken bütünüyle tutulur (kareleri gösterilirken küçültülür). HEIC ve AVIF'i sistemin çözücüsü
  küçük çözer (Windows'un kendi küçültmesi, macOS'un küçük resimleri, Android'in `inSampleSize`'ı), ama HEVC ve AV1
  çözücüleri içeride bütün kareyi çözer, o arada onu tutarlar (4000 x 3000'lik bir HEIC: Windows'ta, istenen boyut ne
  olursa olsun en çok 158 MiB): istenenden küçük olmayan bir HEIC ya da AVIF küçük resmi onun yerine çözülür. Izgara
  bir HEIC karo karo çözülmez. Web'de http(s) adreslerini tarayıcı bütünüyle çözer, sonra küçük çizer. Gösterilecek
  resimler varsayılan olarak her yönde en çok 4096 px'e (Coil'in `maxBitmapSize`'ı), ikinin kuvvetleriyle çözülür;
  istek kesinse (Coil'in `Precision.EXACT`'i) sonra tam istenen boyuta örneklenir (küçültürken alan ortalaması,
  büyütürken çift doğrusal); `ImageRequestSize::original()` ya da `maxBitmapSize(Size.ORIGINAL)` tam boyutu verir: her
  yönde 32768 px'e ve 2^28 piksele kadar.
- KompozR PNG, JPEG, WebP, GIF ve BMP'yi her platformda, dosyadan, adresten ve bayttan aynı biçimde çözer. HEIC ve
  AVIF'i, çözebiliyorsa sistem çözer: Android'de BitmapFactory (HEIC Android 9'dan, AVIF Android 12'den beri),
  Windows'ta Microsoft'un HEIF ve AV1 uzantıları kuruluysa WIC (renkleri sRGB'ye çevrilmez), macOS'ta ImageIO, web'de
  tarayıcı (AVIF; HEIC Safari'de); Linux'ta yüklenmezler (KompozR'ın HEVC çözücüsü yok; AV1 durağan resimlerini
  kompoz-av1 henüz çözmüyor). Bu, bir Coil isteğinin ya da
  platformun yüklediği resimler içindir; `decode_image`'da (`decodeToImageBitmap`, kaynaklar) yalnız KompozR'ın
  çözücüleri vardır.
- Animasyonlu resimler: GIF ve WebP oynatılır; animasyonlu bir PNG, AVIF ya da HEIC ilk resmini gösterir. Tuvali 2^24
  pikselden (4096 x 4096) büyük olan da öyle. GIF'in renk profili okunmaz. Web'de kareler sayfanın iş parçacığında,
  kareleri arasında çözülür: büyük bir animasyonlu WebP birkaç kare düşürtebilir. Bir gölgelendiriciye verilen ya da
  bitmap'inden çizilen resim, ilk karesidir.
- Bellek önbelleği yerel bir dosyanın değiştiğini, resmi yeniden gösterilirken görür, gösterilip dururken değil;
  yalnız zamanından ve boyutundan anlar, `content://` olanınkini de sağlayıcısında böyle bir sütun varsa. Uygulamanın
  varlıklarına ve http(s) adreslerine bakılmaz.
- SVG resimleri (kaynakların `.svg`'leri): `feImage`, `feDiffuseLighting`, `feSpecularLighting`,
  `feConvolveMatrix` ve `feDisplacementMap` süzgeç adımları atlanır (süzgeç onlarsız sürer); bir süzgeç bölgesinin
  pikselleri üzerinde CPU'da yapılır, çizildiği yer için GPU'dan bir kez geri okunarak. Işınsal bir geçişin odak
  noktası alınmaz. Yazı bir parça bir satırda soldan sağa dizilir; `textLength`, `lengthAdjust`, `baseline-shift` ve
  süslemeler yoktur. Bir `foreignObject`'in XHTML'i yazısı olarak çizilir, bir blok bir paragraf, CSS'siz. Bir
  işaretçinin özellikleri kendisininkidir, atalarınınkiler devralınmaz. Kaynakların dışındaki bir resim dosyası (bir
  http(s) adresi) okunmaz.
- Aritmetik kodlamalı, 12 bit örnekli, kayıpsız ya da hiyerarşik JPEG'leri KompozR'ın çözücüsü çözmez.
- Renk profilleri: bir JPEG'in, PNG'nin ya da WebP'nin ICC profili, bir matris ve eğrilerse ya da grinin eğrisiyse
  okunur; yalnız tablolardan oluşan (yazıcıların, kimi tarayıcıların), CMYK ya da bozuk bir profil dikkate alınmaz,
  resim sRGB sayılır. BMP'nin profili okunmaz. sRGB dışındaki renkler, HDR çıkışındaki ya da geniş gamuttaki
  (`Modifier.windowColorMode`) bir pencerede gösterilir; öteki pencereler Compose'unkiler gibi sRGB'dir. Böyle bir resim, resim gölgelendiricisi ya da bir ağın dokusu olarak ya da CPU'da yapılan bir
  süzgecin altında da sRGB'dir; okunan pikselleri ve `compress`'in yazdığı da öyledir. Web'de http(s) adreslerinin
  resimleri tarayıcıdan sRGB olarak gelir. PQ ya da HLG PNG'ler (cICP) çözülürken sRGB'ye ton eşlenir.
- Geniş gamuttaki pencereler (`Modifier.windowColorMode(ActivityInfo.COLOR_MODE_WIDE_COLOR_GAMUT)`): Android 8+'ta,
  macOS'ta ve web'de, ekran gösterebiliyorsa 8 bitlik Display P3; HDR içerik varken HDR çıkışı önce gelir. Kendiliğinden
  hiç açılmaz: telefon fotoğraflarının çoğu Display P3'tür, her geçiş de ekranın kipini değiştirir. Kareler ve ekran dışı
  katmanlar o sırada yarım kayan noktalıdır, her karede pencerenin tümü kodlanır. SDR video sRGB'de kalır, HDR'siz bir
  ekranda HDR video ona ton eşlenir. macOS'ta her pencere renk uzayını (sRGB, Display P3 ya da HDR'ınki)
  sisteme bildirir, arayüzün renkleri hepsinde aynıdır. Windows'ta (SDR masaüstü uygulamalar için sRGB'dir) ve Linux'ta
  (bir birleştiricinin bir sRGB rengi Display P3 yüzeyde aynı gösterdiği doğrulanmadı) yoktur: orada sRGB. Yalnızca bir
  Android telefonda (Xiaomi 14 Ultra) elle denendi.
- Ultra HDR: kazanç haritaları JPEG'lerden okunur (Adobe'nin XMP `hdrgm` 1.0'ı, ISO 21496-1), HEIF ya da AVIF'ten
  okunmaz; istendiğinde JPEG'lere yazılır (`JpegOptions.withGainmap`; `compress`, Android'inki gibi bitmap'in kendi
  haritasını yazmaz); kendi resmi HDR olan bir dosya olduğu gibi gösterilir. Bir istek izin verdiğinde (`allowHdr`)
  ve pencere HDR çıkışına geçebildiğinde (platformlar ve 2 sn, aşağıdaki HDR videonunkiler) HDR gösterilir; fırça,
  resim gölgelendiricisi ya da maske olarak ve bir bitmap'e çizildiğinde SDR resmidir. Android'de HDR çıkışı HDR10'dur,
  SDR beyazı ekran parlaklığı ne olursa olsun 203 cd/m² olarak gönderilir: pencerenin kalanı o sırada, HDR videonun
  yanında olduğu gibi, daha parlak ya da daha koyu görünebilir. `KOMPOZ_HDR=extended` (Android 14+) bunu SDR beyazına
  göre gönderir; henüz bir aygıtta sınanmadı. Web'de, isteği HDR'ye izin veriyorsa, ekran HDR ise ve dosyada kazanç
  haritası varsa, bir http(s) JPEG'ini tarayıcı değil KompozR çözer.
- JPEG temel kipte yazılır (aşamalı taramalar, en iyilenmiş Huffman tabloları yok); bir EXIF bloğu, bir
  JPEG kesiminin tuttuğu 64 KB'a kadar bütünüyle konur (daha büyüğü kesilmez, reddedilir).

## Metin ve metin girişi

- Compose 1.12'nin yeni metin bağlam menüsü her platformda varsayılan olarak kapalıdır (Compose for desktop'ın
  varsayılanı; Compose'un Android varsayılanı açıktır). (aşama 20) Android'de varsayılan araç çubuğu, menünün etkin
  her öğesini, uygulamanın kendi öğelerini de gösteren yüzen araç çubuğudur ("Platformun kendi bağlam menüleri"ne
  bakın); web'de yalnızca standart öğeleri (kes, kopyala, yapıştır, tümünü seç, otomatik doldur) gösteren sayfanın
  metin araç çubuğudur: uygulamanın kendi öğeleri orada açılır menüde ya da `LocalTextContextMenuToolbarProvider`
  olarak verdiği kendi araç çubuğunda görünür. Bir öğenin baştaki simgesi (bir kompozable) Android'in araç çubuğu için
  onun yazı renginde çizilir ve Android'in simge gösterdiği yerde görünür: taşma panelinde öğenin yazısının yanında,
  sırasında değil (Android orada yalnızca kendi akıllı eyleminin simgesini gösterir). Android'de başka uygulamaların
  metin eylemleri (`ACTION_PROCESS_TEXT`: Çevir, bir sözlüğünki) Compose 1.8'den beri olduğu gibi, akıllı seçim
  açıkken metnin kendi öğelerinin ardından menülerinde yer alır; öteki platformlarda yoktur.
- Akıllı seçim her platformda KompozR'ın kendisinindir: URL'leri, e-posta adreslerini ve telefon numaralarını bulur,
  Android'in TextClassifier varlıklarını (adresler, tarihler, uçuş numaraları) bulmaz ve menüde bir varlığın
  eylemlerini (ara, haritada aç) sunmaz.
- Unicode'un varsayılan olarak metin gösterdiği karakterler Android'de, Compose'daki gibi, sistemin kendi yazı tipi
  sırasını izler: ↕ ve ↔ metin, ☀, ☎, ♥ ve ❤ emoji olur (U+FE0E ve U+FE0F seçer). Windows, macOS ve Linux'ta bir metin
  yazı tipinde bulundukları sürece metindirler; Windows ve macOS'ta bu, Compose Multiplatform'la karşılaştırılmadı.
- Kalemin eğimi ve dönüşü ile dokunuşun temas boyutu hiçbir platformda iletilmez (Compose yalnızca basıncı taşır).
- `hyphenation-patterns` kütüphanesinde Macarca, Ermenice ve Letonca örüntüler yoktur (lisansları yalnızca GPL, LGPL
  ya da MPL'dir), Rumence de yoktur (lisans belirtilmemiş), Fince olarak da yalnızca hyph-utf8'in "okul" Fincesi
  (`fi-x-school`) vardır; platformda da yoksa (Windows, web, `hyphen-*` sözlükleri kurulu olmayan Linux) bu diller
  yalnızca uygulamanın verdiği örüntülerle hecelenir. Rusça ve İsveççesi Android'inkiler değil hyph-utf8'inkilerdir
  (Android'inkiler LGPL ve MPL), bu yüzden birkaç sözcük Android'dekinden farklı bölünür.

## Çalışma zamanı

- Bilerek: hiçbir platform, Compose'un Android etkinliğinin bir yapılandırma değişikliği için yaptığı gibi köke bir
  `RetainedValuesStore` kurmaz. KompozR'ın etkinliği yapılandırma değişikliklerinde korunur (`configChanges`), süreç
  yaşarken yeniden yapılan bir etkinlik de aynı oluşturmayı geri alır; bu yüzden oluşturmadan ayrılıp arada
  saklanacak bir şey yoktur, kökteki `LocalRetainedValuesStore` unutkan depodur. Navigation 3'ün girdileri
  `rememberRetainedValuesStoreNavEntryDecorator()` ile birer depo alır; Navigation 2'nin `NavHost`'u, Compose'daki
  gibi, hiç kurmaz.

## Gezinme

- Bilerek: Navigation 2'nin yalnızca Android'e özgü arayüzü (XML çizgeleri, Safe Args, `ActivityNavigator`,
  `NavDeepLinkBuilder`) aktarılmadı; işe yarar fikirleri alındı. KompozR'ın gezinmesi her platformda koddur (türlü
  rotalar, Navigation 3) ve tek bir etkinlikle çalışır: XML çizgeleri ve onları okuyan yoktur, Safe Args'ın
  `NavDirections`'ı yoktur (türlü bir rota odur), aralarında gezinilecek etkinlikler yoktur. `NavDeepLinkBuilder`'ın
  fikri `NavController.deepLinkTo(route)`'dur (bir hedefin derin bağlantısı, bağımsız değişkenleriyle doldurulmuş),
  yanında `androidIntentUri` (bir bildirimin `PendingIntent`'inin yapıldığı niyet) ve `webAddress` vardır; yığında
  tek hedef varken `navigateUp()`, Compose'un Android denetleyicisinin etkinliğini yeniden başlattığı gibi, üst
  çizgenin yığınına gider.
- `notifications` kütüphanesinin bir bildirimi bağlantı taşımaz: tıklanması uygulamayı açar ve uygulamanın
  `NotificationActionHandler`'ına bildirilir; gezinmeyi o yapar. Derin bağlantıyı kendi başına açan bir bildirim
  uygulamanın kendi Android kodunun işidir: `PendingIntent`'i `androidIntentUri`'nin niyetinden (`Intent.parseUri`)
  yapılır. Uygulamanın etkinliğinin, bağlantılarının şeması için bir niyet süzgeci olmalıdır (vitrininkinde `kompoz`
  vardır; `kompoz new --android`'in yaptığında, uygulama kendininkini ekleyene kadar yoktur).

## Rust yazımı

- Kotlin'in lambda biçimleri (`content = { … }`, `on_click = n += 1`, `it`, `remember(mutable_state_of(0))`),
  Rust'ın dilbilgisinin izin vermediği yerde yoktur: `{ v -> … }` (rustc oradaki `->`'yu hiçbir makro çalışmadan
  reddeder: `|v| …` ya da `it`), bir çağrının ardından bir blok, `Row { … }` (bir yapı değişmezi: `Row(content = { …
  })`), iki ya da daha çok parametre alan bir lambda için süslü ayraçlar (`|a, b| …`).
- Makro bir parametrenin lambda aldığını işlevin adından bilir: KompozR'ın API'sinden ve paketin kendi
  `#[kompozable]` ve `#[named]` işlevlerinden (bu deponun dışındaki bir paket için yalnızca KompozR'ınkiler). Aynı adlı
  işlevler ya da yöntemler farklı lambdalar aldığında hiçbiri bu biçimleri almaz; bir yöntemin alıcısının türü
  bağlandığı yerde yazılmışsa (`|list: &mut LazyListScope|`) o türünki alır. Kapanış her yerde çalışır. `r#name(…)` ve
  `#[kompozable(plain(name))]` bir çağrıyı yazıldığı gibi bırakır.
- Durum değişkenleri (`let mut x = remember(mutable_state_of(0))`) gövdenin kodunda ve `format!` benzeri makrolarda
  (`format!`, `println!`, `write!`, `panic!`, `assert!`…) durum üzerinden okunup yazılır; başka bir makronun bağımsız
  değişkenleri adı olduğu gibi, `MutableState` olarak görür. Değeri bir yöntemle yerinde değiştirmek, std'nin
  değiştiren yöntemleri (`push`, `insert`, `clear`…) için bir hatadır; değerin başka bir `&mut self` yöntemi bir
  kopyayı değiştirir: `state!(x).update(|v| v.change())` yazın.

## Kotlin yazımı

- `kompoz! { }` içindeki metni önce Rust'ın sözcük çözümleyicisi okur; onun kabul etmediği şeyler orada
  yazılamaz: ters tırnaklı adlar, `\$`, `\b` ve dört basamaklı `\u` kaçışları, ters eğik çizgili ham dizgiler,
  tırnaktan hemen önceki bir ad. `kompoz_file!` ile bir `.kr` dosyası kullanın (orada bu sınırlar yok) ya da
  `${'$'}`, `\u{8}`, `\u{41}` yazın.
- Bir `.kr` dosyasında rustc'nin kendi hataları ve uyarıları (tür uyuşmazlığı, kullanımdan kalkan bir ad) Kotlin
  satırını ve sütununu gösterir, ama rustc'nin yazdığı yol dosyanın kendisi değil hedef klasöründeki kopyasıdır
  (`target/<profil>/kompoz-kr/<paket>/<yol>`: aynı metin, aynı konumlarda): kararlı Rust'ın bir makrosu yalnızca
  derleyicinin Rust olarak okuduğu bir dosyanın içini gösterebilir. Bir düzenleyicide (rust-analyzer'ın makro
  sunucusunda kopyanın tutulacağı bir hedef klasörü yoktur) `kompoz_file!` çağrısını gösterirler; kompoz-lsp onları
  dosyanın kendisinde gösterir.
- Kotlin'in `package` bildirimi çevrilmez; bir `import` ise denetlenir ama gerekli değildir: adlar, içe aktarılsın
  aktarılmasın, Rust modülünün `use`'larından (ön yüklemeden) ve KompozR'ın API dizininden gelir. Bir içe aktarım
  KompozR'ın paketlerine (`dev.kompozr.…`, pakete ya da altındaki modüle göre; Compose'un `androidx.*` paketleri
  hatadır) ve üçüncü tarafların kütüphanelerinin kendi paketlerine (`kotlin.txt`'lerinin `kotlin-package`'ı) göre
  denetlenir ve (aşama 20) birkaç pakette bulunan bir adın hangisi olduğunu belirler: o olmadan böyle bir ad ön
  yüklemeninkidir, hiçbiri varsayılan değilse içe aktarımları sayan bir hatadır.
- (aşama 20) `kompoz` aracı üçüncü tarafların kütüphanelerinin API dizinini (`kompoz-index/kotlin.txt`) henüz
  kaynaklarından yazmaz (KompozR'ın kendi dizinlerini `cargo xtask kotlin-index` yazar): kütüphanenin yazarı
  kayıtları elle yazar ve `kompoz index check` ile denetler ([kütüphaneler başvurusu](reference/tr/libraries.md)).
  Dizini olmayan bir kütüphanenin arayüzü Rust yazımından çağrılır, bir Kotlin dosyası ona kendi paketinin Rust'ı
  üstünden ulaşır.
- KompozR'da yeri olmadığı için bilerek hata verilenler: bağlam parametreleri (`context(…)`), kesin boş olmayan
  türler (`T & Any`), tür bağımsız değişkenli bir türe çağrılabilir başvurular, ek açıklamalar dışında koleksiyon
  değişmezleri.
- Kotlin'in kendisinin reddettikleri (yerel uzantı özellikleri, değersiz ayrıştırma, yerel tür takma adları, döngü
  dışında `break`, tek başına `super`, …) bunun Kotlin'in kuralı olduğunu söyleyen bir hata verir.
- Bilerek yapılan farklar:
  - Veri sınıfı bir Rust değeridir: `==` Kotlin'deki gibi çalışır, iki veri sınıfı değerinin `===`'i hatadır.
  - Değer sınıfı, tek özellikli bir veri sınıfıdır; `copy` ve `componentN` onda da vardır.
  - Bildirim yerinde varyansta bir arayüzün ya da sıradan bir sınıfın nesnesi bir bağdaştırıcı üzerinden görülür:
    Kotlin'de doğru olan `bağdaştırıcı === nesne` burada yanlıştır.
  - Daha geniş öğeli bir koleksiyonun beklendiği yere verilen daha dar öğeli bir koleksiyon (`List<Animal>` olarak
    `List<Dog>`) aynı öğelerden yeni bir koleksiyondur (`===` yanlış; değiştirilebilir olan verildiği anda okunur).
    Bir `StateFlow<Dog>` bir `StateFlow<Animal>` değildir (eşlenmiş görünümü her iş parçacığından okunurdu): bir
    `Flow<Animal>` ise öyledir.
  - Adı Rust'ın başlangıç kitaplığındaki bir ad olan (`Sized`, `Clone`, `Result`, `Ok`, …) en üst düzey bir tür
    Rust'ta `Kt…` olur (`KtSized`).
  - Salt okunur bir eşlemin girdileri çiftlerdir (metinleri `k=v` değil `(k, v)`).
  - `withContext(Dispatchers.IO) { … }` başka bir iş parçacığında çalışır: yakaladıkları `Send` olmalıdır
    (kullanıcının sınıflarının nesneleri olamaz) ve içindeki bir `delay` kendi işçisini bekletir.
  - Kural dışı durumlar ve yerel olmayan atlamalar yığını çözer: programın `panic = "unwind"` ile derlenmesi
    gerekir (Rust'ın varsayılanı).
  - Java'nın tarih sınıfları ICU4X üzerinde çalışır: saat dilimlerinin kısa adları CLDR'ninkidir, `Y` yıl olarak
    okunur, `SimpleDateFormat()` yoktur.
  - (20. aşama) Bir iskeletin en iyi kalıbı (`getBestDateTimePattern`, `DateUtils.formatDateTime`), alanları için
    ICU4X'in tek bir uzunluktaki kalıbıdır; uzunluğa ayın genişliği karar verir (sayıyla kısa, kısaltmayla orta, tam
    adıyla uzun): genişlikleri karışık ya da ICU4X'in alan kümelerinde yeri olmayan alanlı (çeyrek, yılın haftası)
    bir iskelet ICU'nun kendi en iyi kalıbından ayrılabilir (Almanca `yMMMd`, `d. MMM y` değil `dd.MM.y`'dir;
    ikincisi kalıp olarak yazılır). Göreli zamanların verisi ICU'nunkidir (CLDR 48), sistemden okunmaz, platforma
    üretilerek gömülüdür.
  - Android dışında Android'in arayüzleri: `Build.VERSION.SDK_INT` 36'dır, aygıtın adları `Build.UNKNOWN`'dur,
    uygulama tek bir etkinliktir.
  - Android kaynak kimlikleri bir `Res`'in kendi kimlikleridir.
  - (aşama 20) Rust'ın tamsayı türleri Kotlin'de kendi türlerini korur (`u32` `UInt`'tir, `u64` `ULong`, …), ama
    arayüzün `usize` ve `isize` değerleri, Compose'un sıra numaraları ve sayıları gibi, `Int`'tir: `Int`'in aralığı
    dışındaki bir değer okunduğu yerde `ArithmeticException` fırlatır, bir `usize`'a verilen eksi bir `Int` de öyle
    (hiçbir değer kırpılmaz). `i128` ve `u128`'in Kotlin türü yoktur: böyle bir değer Rust'ın türünü korur ve
    aritmetikte `Int` ve `Long` ile karışmaz.
  - Bir üye özelliğin `saved { }` anahtarı, sınıfın yalın adı ile özelliğin adıdır.
  - (aşama 20) Arayüzün bir yapısının açık bir alanı Kotlin'in özelliği olarak, değerinin bir kopyası olarak okunur;
    ona yalnızca bir bloğa ödünç verilen nesnenin alanı olduğu yerde yazılır (`install(HttpRequestRetry) { }` içinde
    `maxRetries = 3`, bir isteğin bloğunda `url.encodedPath = …`), başka yerde yazılmaz (`action.enabled = false`,
    değerle yeni bir tane yapmayı söyleyen bir hatadır): yapı bir Rust değeridir, Kotlin ise tek bir nesneyi
    paylaşırdı.
  - (aşama 20) Birkaç kütüphanede aynı adda bir tür olduğunda (kompoz-http'nin `Cookie`'si ve web görünümününki), bir
    değerin üyeleri, adın dosyada anlattığı türünkilerdir — adıyla içe aktarılması, kütüphanenin paketinin bir joker
    içe aktarması (`import io.ktor.http.*`), yoksa ön yüklemenin seçimi —: içe aktarmaları onu anmayan bir dosyada
    öbür türün bir değeri (bir API işlevinin verdiği) adın ön yüklemedeki türünün üyelerine sahiptir. Onu içe aktarın.
  - (aşama 20) Compose'un iki `Shadow` sınıfı KompozR'ın `Shadow`'u (metninki, piksel olarak) ve `ShapeShadow`'udur
    (`ui.graphics.shadow`'unki, dp olarak; `dropShadow`, `innerShadow` ve bir stilin gölgelerinin aldığı).
    `Shadow(radius = …)` ve `Shadow(radius = …, brush = …)` ikincisini, başka her `Shadow(…)` birincisini yapar;
    `Shadow` diye yazılan bir tür metninkidir, bu yüzden ikincisinin bir değişkeni `ShapeShadow` diye yazılır ya da
    türü çıkarıma bırakılır.
  - Üst düzeydeki bir `var`, sabit olmayan üst düzey bir `val` ve bir `object`'in durumu her iş parçacığının
    kendisinindir: başka bir iş parçacığındaki kod (`withContext(Dispatchers.IO)` içinde) orada yeniden yapılmış bir
    kopyasını görür.
  - (aşama 20) Kotlin yazımında Ktor'un istemcisi: `parametersOf(…)` yazılmaz (Ktor'un aşırı yüklemeleri bir ad ile
    değerlerini ya da bir ad ile bir değer listesinden oluşan çiftleri alır; kompoz-http'nin `parameters_of`'u her
    biri tek değerli çiftler alır): `parameters { append(…) }` yazılır. Bir lambdanın yakaladığı `var` bir `Rc` ile
    paylaşılır, bu yüzden her iş parçacığında çalışan `loadTokens` ve öbür kimlik bilgisi yükleyicileri onu
    yakalayamaz (saklananı okurlar: bir depo, bir gizli bilgi).

## WebView

- macOS (WKWebView) ve web (`<iframe>`) sayfayı pencerenin üstüne konmuş yerel bir görünüm olarak gösterir:
  görünen dikdörtgenlerine kırpılır (üstüne çizilen uygulama içeriği ondan oyulur), ama döndürülemez,
  ölçeklenemez, soldurulamaz, yuvarlak ya da başka bir biçime kırpılamaz.
- Linux (WPE WebKit), Android ve Windows (WebView2) sayfayı uygulamanın içeriğine çizer; bu yüzden kırpılabilir,
  dönüştürülebilir ve üstüne çizilebilir.
- Linux'ta WPE WebKit gerekir (2.50 ya da sonrası, WPE Platform API'siyle; çalışırken yüklenir): sisteminki, ya da
  (aşama 20) kompoz aracının önceden derlenmiş `wpewebkit` paketi (x86_64, aarch64 ve ARMv7; medyasının gerek
  duyduğu beş GStreamer paketiyle birlikte). `kompoz add webview` onu onay aldıktan sonra indirir, `kompoz dev`
  uygulamayı onunla çalıştırır, `kompoz package linux` onu .tar.gz'ye, AppImage'a ve Flatpak'a koyar (sıkıştırılmış
  olarak yaklaşık 70 MB). Windows'ta WebView2 çalışma zamanı gerekir. Motor yoksa WebView sayfaların burada
  gösterilemeyeceğini söyler.
- Web'de başka kökenden bir sayfa betik çalıştıramaz (`evaluateJavaScript`, JS köprüsü), konsolunu bildiremez,
  çerezlerini paylaşamaz, gezinmeleri araya girilerek değiştirilemez, gezindikçe adresini, geçmişini ve başlığını
  bildiremez (tarayıcı yasaklar); kendi başına gittiği yer sekmenin geçmişinde bir kayıt olur ve WebView onu geri
  alamaz. İstek yakalayıcıya yalnızca aynı kökenden bir sayfanın kendi gezinmeleri sorulur: sayfanın hiçbir isteği
  (bir resim, bir betik, bir fetch) sorulmaz; compose-webview-multiplatform da web'de hiçbirini yakalamaz. Bir adres
  ek başlıklarla yüklenemez; kaydedilen durum sayfanın `history.state` değerini tutmaz, bir formun yanıtına (geri
  dönerken ve geri yüklenirken) adresiyle gidilir.
- Windows'ta kaydedilen durum yalnızca sayfadır (adresi ya da HTML'i ve taban adresi, bir de kaydırması): WebView2'nin
  verecek bir oturumu yoktur, bu yüzden geri ve ileri geçmişi kaybolur.
- Windows'ta sayfanın klavyesi ve giriş yöntemleri WebView2'nin kendisinindir.
- Windows ve macOS WebView'ları yalnızca sürekli tümleştirmede çalıştı (wine'da WebView2 yok); Android'de imlecin
  üstte gezinmesi ve imleç biçimi yalnızca öykünücüde denendi.

## Video oynatıcı

- Linux'un motoru GStreamer'dır (`playbin3` ile 1.22 ya da sonrası; yaygın biçimler için gst-plugins-base ve -good,
  H.264 ve ötekiler için gst-libav ya da -bad), çalışırken yüklenir: yoksa bir ortam açmak bunu söyleyen bir hatayla
  biter. (aşama 20) Bu, sistemin GStreamer'ıdır ya da kompoz aracının önceden derlenmiş paketleridir
  (`gstreamer-core`, `-base` ve `-good`; `kompoz add media` onları onay aldıktan sonra indirir; x86_64, aarch64 ve
  ARMv7): `kompoz dev` uygulamayı onlarla çalıştırır, `kompoz package linux` onları .tar.gz'ye, AppImage'a ve
  Flatpak'a koyar. Paketlerle çalışan bir uygulama yalnızca onların eklentilerini görür, sisteminkileri (başka bir
  derlemenin) hiç görmez; paketler de GStreamer'ın yalnızca LGPL parçalarıdır: H.264, H.265, AAC ve AC-3'ü
  `gstreamer-libav` çözer (FFmpeg onun eklentisine bağlanmıştır), MPEG-TS ile donanım çözücüleri `gstreamer-bad`'dedir
  — VA-API'ninkiler x86_64, aarch64 ve ARMv7'de; NVIDIA'nın NVDEC'i (`nvcodec`; sürücünün CUDA ve NVDEC
  kitaplıklarını çalışırken yükler) x86_64 ve aarch64'te; V4L2'nin durumsuz çözücüleri (`v4l2codecs`: Rockchip'in,
  Allwinner'ın, NXP i.MX 8'in video birimleri ve Raspberry Pi 5'in HEVC'si) aarch64 ve ARMv7'de — ve bu ikisi yalnızca WebView'ın
  paketiyle ya da adıyla kurulunca (`kompoz packages install`) gelir — pakete de ancak uygulamanın bir kütüphanesi
  onlara gerek duyuyorsa konur; bu yüzden yalnızca `media` kullanan bir uygulama, paketlerle, eklediği KompozR
  kodek kütüphanelerinin çözdüklerini (`media-codecs`: AV1, VP9, VP8, Theora, Opus, Vorbis, FLAC, MP3) oynatır,
  H.264 ya da AAC oynatmaz. Paketlerde
  waylandsink de bir X video çıkışı da yoktur (yerel katmandaki video onlarla içerik olarak çizilir), bu üçünden
  başka donanım çözücüsü yoktur (V4L2'nin durumlu çözücüleri — gst-plugins-good'un `v4l2`'si, Raspberry Pi 4'ün
  H.264'ü — yok, Intel'in `qsv`'si yok), gst-plugins-ugly yoktur, bir dışa aktarımın aradığı yazılım H.264, HEVC ve AAC kodlayıcılarının (x264, OpenH264,
  x265, fdk-aac, FFmpeg'inki) hiçbiri yoktur. Android'inki KompozR'ın kendi MediaCodec motorudur (`media`
  kütüphanesininki: AndroidX yok, Media3 yok),
  ya da uygulama `media-exoplayer` kütüphanesini eklediğinde (kompoz-media-exoplayer, `:kompoz-media-exoplayer` Gradle
  modülü) Media3'ün ExoPlayer'ı (1.11): aşağıda "Android'in iki motoru". Windows'unki Media Foundation'ın ortam motorudur (kare sunucusu kipinde; Windows N'de Media Feature Pack,
  Windows Server'da Media Foundation özelliği gerekir), macOS'unki AVFoundation'ın `AVQueuePlayer`'ı, web'inki her
  oturum için bir HTML `<video>`.
- Kareler GPU'ya çözücünün verdiği gibi gider (aşama 17 V7): YCbCr (4:2:0, 8-16 bit) çizici tarafından akışın
  matrisi, aralığı, renk örneği konumu ve aktarımıyla RGB'ye çevrilir. (aşama 18) Çizici KompozR'ın kendi yazılım
  çözücülerinin (`kompoz-av1`, `kompoz-vpx`, `kompoz-theora`; platformun bir videoyu çözemediği yerde her motorun: aşağıda) verdiği
  her düzeni de çizer: 4:2:0, 4:2:2, 4:4:0 ya da 4:4:4 üç düzlem, 8, 10 ya da 12 bit; düzlemlerde kodlanmış RGB
  (VP9'un sRGB'si, AV1'in birim matrisi); yalnız parlaklık (AV1'in tek renklisi, gri gösterilir). Kareleri
  kopyalanmadan verilir (kompoz-video'nun `software`'ı) ve düzlemler olarak yüklenir; sınamalar her düzeni
  FFmpeg'in kendi çevirmesiyle karşılaştırır. Alt örneklenmiş renk, GPU'nun doku süzgecinde değil (çoğu GPU'da 8
  bit, Apple'ınkilerde 16 bitin altında duyarlıkla çalışır) çizicinin gölgelendiricisinde 32 bitlik kayan noktayla
  ara değerlenir: her GPU'da aynı, tam bir çevirmeden yalnız kayan nokta hesabı kadar uzak. H.273'ün her matrisi dediği gibi çevrilir: BT.601, BT.709, BT.2020, FCC'ninki, SMPTE 240M, YCgCo, ST
  2085'in Y'D'zD'x'i, ana değerlerden türetilenler, birim; BT.2020'nin sabit parlaklığı aktarımdan geçerek (G doğrusal
  ışıktan), ICtCp (PQ'nunki ve HLG'ninki, HLG'de BT.2100'ün sahne ışığı), YCgCo-R (kayıpsız, tam). Sınamalar her birini
  zimg'in çevirmesiyle karşılaştırır (zimg'in başka türlü aldığı ya da hiç bilmediği HLG ICtCp'si ve YCgCo-R için
  H.273'ün ve BT.2100'ün denklemleriyle), 4:4:4, 4:2:2 ve 4:2:0'da.
  H.273'ün her ana değerler kümesi ve aktarımı da dediği gibi gösterilir: BT.470 M'nin, filmin, XYZ'nin (ST 428'in ve
  ST 2085'in X'Y'Z'si), DCI-P3'ün ve EBU 3213'ün ana değerleri, beyaz noktaları Bradford'unkiyle D65'e getirilerek
  (zimg gibi); 2,2 ve 2,8 gamaları, SMPTE 240M'ninki, iki logaritmik eğri, xvYCC'ninki ve BT.1361'inki (0..1'in
  ötesindeki genişletilmiş gamlarıyla), sRGB'nin ve ST 428'in aktarımları, her biri SDR bir ekranda anlattığı ışıkla,
  sRGB'nin eğrisinde (pencereninki: sRGB'ninki olduğu gibi gösterilir; ekranda BT.1886'nınki olan SMPTE 240M'ninki,
  xvYCC'ninki ve BT.1361'inki BT.709'un R'G'B''si gibi, olduğu gibi), sabit parlaklık kendi OETF'inden geçerek; sınamalar her
  birini zimg'in doğrusal ışığıyla karşılaştırır. Yalnız belirtilmemiş (2) ya da ayrılmış olan tahmin edilir:
  resmin yüksekliğine göre BT.601 ya da BT.709. Linux: çizicinin GPU'su çözücününkiyse VA-API
  çözücünün dmabuf'ları yerinde alınır (yoksa ve yazılım çözücülerde düzlemler bellekte, yüklenir: tek kopya, işlemcide
  çevirme yok). (aşama 20) NVIDIA'nın kendi çözücüleri (GStreamer'ın `nvh264dec`, `nvh265dec`, `nvav1dec`,
  `nvvp9dec`… öğeleri: NVDEC'inkiler), çizici o NVIDIA GPU'sunda Vulkan'la çiziyorsa kareleri CUDA'nın belleğinde
  verir: CUDA belleğini Vulkan'a olduğu gibi veremediğinden her kareyi GPU'nun içinde, çizicinin yapıp ona dışa
  aktardığı görüntülere kopyalar (video belleğinde tek kopya; işlemciden ya da veri yolundan geçen bayt yok; NV12,
  P010, P012, 4:4:4 ve 8 bitte G'B'R'; CUDA'nın sürücü arayüzü ile GStreamer'ın CUDA kitaplığı yalnızca o zaman, çalışma
  anında yüklenir). Başka bir GPU çiziyorsa (bir dizüstünün tümleşik GPU'su: kendiliğinden seçilen), OpenGL ES'te,
  CUDA yoksa ya da `KOMPOZ_NO_CUDA=1` ile kareler eskisi gibi bellekte gelir (çözücü GPU'dan dışarı kopyalar, çizici
  yeniden yükler). Burada ölçülen (bir Intel GPU'nun yanında bir RTX 4060 dizüstü GPU'su; her kareyi çizen bir
  sürüm derlemesi): 1080p60 H.264 bir çekirdeğin yaklaşık %37'sinden %19'una, 4K30 10 bitlik HEVC yaklaşık %76'dan
  %34'e iner (saniyede 187 MB ve 746 MB artık veri yolundan iki yönde de kopyalanmaz). Çizici, GStreamer'ın seçtiği
  VA-API çözücülerinin GPU'sunda çiziyorsa (yukarıdaki dmabuf yolu) bu çözücüler artık NVIDIA'nınkilerin üstünde
  sıralanır (GStreamer ikisine aynı sırayı verir, NVIDIA'nınkiler adları yüzünden önce gelirdi): tümleşik GPU'sunda
  çizen bir dizüstü videoyu orada çözer, kareler yerinde alınır, NVIDIA GPU'su uykuda kalır (burada 1080p60 bir
  çekirdeğin yaklaşık %66'sından %38'ine, 4K30 10 bit kare düşürerek %148'den %69'a); VA-API sürücüsünün çözemediği
  bir biçim yine NVIDIA'nınkilere gider. mpv oynatıcısının (kompoz-mpv) bunlara gereksinimi yok: mpv, çizicinin
  GPU'sunda çizdiği OpenGL'e NVDEC ile kendisi çözer (burada denendi: `hwdec-current` `nvdec`, dmabuf'lara çizim).
  macOS: piksel tamponlarının IOSurface'ları
  yerinde örneklenir. Windows: motorun Direct3D 11 dokuları ikisi aynı bağdaştırıcıdaysa Vulkan'la paylaşılır (yoksa
  belleğe okunur: sürekli tümleştirmedeki lavapipe gibi yazılım Vulkan'da). Küçük resimler bellekte RGBA'dır. Paylaşılan
  doku, dmabuf ve CUDA yolları GPU olan yerde sınanır (dmabuf bu makinenin Intel GPU'sunda, CUDA onun NVIDIA GPU'sunda —
  bir RTX 4060 dizüstü GPU'su, 620 sürücüsü —, başka yerde atlanır; Direct3D 11 içe alımı sürekli tümleştirmede GPU
  olmadığından orada çalışmaz).
- (aşama 18) AV1, VP9, VP8 ve Theora'yı, platformun video için, profili ya da bit derinliği için çözücüsü olmadığı
  yerde (`ExtensionRendererMode.ON`, varsayılan), çözebildiği her videoda (`PREFER`) ya da hiçbir zaman (`OFF`)
  KompozR'ın kendisi çözer (`kompoz-av1`, `kompoz-vpx`, `kompoz-theora`); (aşama 20) her aileyi yalnızca uygulama
  onun kodek kütüphanesini eklediğinde (`media-codecs-av1`, `-vpx`, `-theora`; `media-codecs` hepsi): yalnız
  `media`'da hiçbiri yoktur, kütüphanesi eklenmeyen bir kodek yalnızca platformun çözdüğü yerde oynar. İşlemcide
  çözerler (platformda varsa birden
  çok iş parçacığında; web'de yalnızca çapraz köken yalıtımlı bir sayfada): 1080p AV1 ve VP9 masaüstünde gerçek
  zamanda kalır, 4K AV1 telefonlarda ağırdır. Platform kabı okuyabiliyorsa onun motorunun içinde çalışırlar, ses ve
  saat onundur: sürecin GStreamer öğeleri (`kompozav1dec`, `kompozvp9dec`, `kompozvp8dec`, `kompoztheoradec`; her
  çözücünün üstünde sıralanır, oturumunun kipi kullanmıyorsa her biri açılmayı reddeder; kareleri çözüldüğü gibi
  verilir, her birinin yanında çizicinin okuduğu, KompozR'a ait bir arabellek üst verisi vardır — karenin kendi
  renkleri, düzeni ve dinamik HDR üst verisi: YCgCo, ICtCp, ST 2085, türetilmiş matrisler, film ana renkleri, BT.1361
  eğrisi ve H.273'ün GStreamer'ın adını bilmediği öteki değerleri, 4:4:0, 12 bit gri —; yalnızca ardındaki öğe ne bu
  üst veriyi ne de video üst verisini okuyorsa GStreamer'ın adını bildiği bir biçime dönüştürülür), bir Media3 eklenti
  oluşturucusu, MediaCodec motorunun kendi yolu, süreçte kayıtlı bir Media Foundation çözücüsü (bir motor istediği
  sürece kayıtlıdır, ama her oynatıcının kipi karar verir: bir oturumun ortam kaynaklarını onun ortam motoru uzantısı
  yapar ve ortam türlerini oturumla etiketler; çözücü, oturumunun kipi onu kullanmayan bir türü reddeder — topoloji o
  zaman sıradaki çözücüyü alır; her kare oturumuna çözüldüğü gibi verilir ve olduğu gibi gösterilir, her renk, düzen
  ve derinlik dinamik HDR üst verisiyle birlikte; yerel bir DirectComposition katmanında da öyle (orada KompozR'ın
  çizicisi onu GPU'da motorun aygıtıyla paylaşılan bir dokuya çizer, sonra katmanın takas zincirine kopyalanır: HDR
  monitörde scRGB; motorun kendi dönüşümü yalnızca motorun bağdaştırıcısında Vulkan aygıtı olmadığında), KompozR'ın
  ayırıcısının okuduğu bir dosyanın küçük resmini de KompozR'ın çözücüsü çözer (yoksa Windows'un çözücüsünün çözdüğü
  gibi karesi, KompozR'ın dönüşümüyle — kaynak okuyucunun RGB32 dönüşümü yalnızca okunmayan bir biçimde —; Media
  Foundation'ın aldığı kopya — NV12, P010, P016, YUY2, Y210, Y216, AYUV, Y416 ya da RGB — topolojinin
  öteki tüketicilerinin gördüğüdür), videosu kapatılmış AVFoundation (ses AVPlayer'ın), web'de ses için `<video>`
  (görüntü için WebCodecs ya da modülün çözücüleri). Platform kabı okuyamıyorsa — macOS'ta WebM, Matroska, Ogg ve IVF,
  Windows'ta IVF (ve Web Media Extensions'sız bir Ogg), web'de IVF ve tarayıcının oynatamadığı bir Ogg — onu
  KompozR'ın kendi motoru oynatır, sesini de KompozR çözer (sonraki madde). Android: yerel bir SurfaceView'da
  KompozR'ın çözdüğü bir video, görünümün penceresinde KompozR'a ait bir katmanda gösterilir (`ASurfaceControl`, iki
  motorda da): Android'in veri uzaylarının renklerini adlandırabildiği yerde (BT.709, BT.601, BT.2020, BT.470 M, film;
  BT.709, sRGB, gama, doğrusal, PQ ve HLG eğrileri) 8 ve 10 bit 4:2:0 çözüldüğü gibi, yanında HDR10'un durağan üst
  verisiyle; öteki renkler ve düzenler ile renk dönüşümünün ya da video efektlerinin görünüşünün uygulandığı her kare,
  KompozR'ın çizicisi tarafından GPU'da arabelleğe RGB olarak çizilir (katmanların donanım arabelleklerini içe alan
  bir Vulkan aygıtı; yalnızca o yoksa işlemcinin modeli, milyon piksel başına kare başına milisaniyeler);
  arabellekler, birleştiricinin kuyruğunun gerektirdiği kadar büyüyen bir havuzdan gelir (en çok altı), her biri
  bırakma çiti sinyal verince yeniden kullanılır. Her karenin dinamik HDR üst verisinin (HDR10+, Dolby Vision'ın 1.
  düzeyi) NDK'da birleştiriciye kendi yolu yoktur, bu yüzden: SDR ekranda KompozR bu kareleri kendisi ton eşler, her
  sahneyi kendi tepesine göre; Android 14'ten itibaren HDR ekranda onları genişletilmiş aralıkta ekranın o anki payına
  ton eşler (`setExtendedRangeBrightness`, içeriğinkini isteyerek; sonraki kareler sistemin verdiğine uyar); Android
  14'ten önce sahnenin tepesi ve ortalaması her karenin MaxCLL ve MaxFALL değeri olarak, çözüldüğü gibi gider
  (birleştiricinin ya da ekranın bunları her karede yeniden okuması aygıta kalmıştır); Android 15'e HDR içeriğin
  istediği pay söylenir (`setDesiredHdrHeadroom`). Ekranın payı pencerenin son okuduğu `Display.getHdrSdrRatio`'dur;
  ExoPlayer HTTP üzerinden Theora'yı MediaCodec motoruna yalnızca `.ogv` adından tanıyıp verir; MediaCodec motorunun
  anahtar kare atlamaları önceki ya da aynı andaki anahtar kareye iner (aygıtınki: en yakınına). Web: KompozR'ın
  çözücüleri (ve onlar için WebCodecs) tek bir çözme işçisinde çalışır. Çapraz köken yalıtımlı bir sayfada
  (`Cross-Origin-Opener-Policy: same-origin` ve `Cross-Origin-Embedder-Policy: require-corp` başlıklarıyla sunulan,
  uygulaması `decoder-threads.wasm`'ı ekleyen `--threads` ile derlenmiş) işçi iş parçacıklı çözme modülünü (paylaşılan
  bellek) yükler; AV1 ile VP9 en çok 8 iş parçacığında çözülür: çözücülerden önce başlatılan Worker'lar, makinenin
  çekirdekleri kadar artı bir, çözücüler aldıkça daha fazlası, en çok 48. Böyle bir sayfada başka kökenden gelen her
  kaynağın buna izin vermesi gerekir (CORS ya da `Cross-Origin-Resource-Policy`); uygulamanın kendi modülü paylaşılan
  belleksiz kalır (sayfanın iş parçacığında bir bekleme modülü durdururdu). Başka yerlerde işçi, uygulamanın modülünün
  ikinci bir örneğidir, her çözücü tek iş parçacıklıdır; bu yüzden modülün çözücüleri sürüm derlemesinde yaklaşık
  720p'nin üstünde kare atlar (sayfa akıcı kalır: yarım saniye geciken kareler sonraki anahtar kareye dek atlanır);
  işçi yoksa (modülü bir işçide örnekleyemeyen bir tarayıcı) eskisi gibi sayfanın iş parçacığında, bütün dosyadan
  çalışırlar. İşçi eşzamanlı aralık istekleriyle okur (aralık desteklemeyen bir sunucu bir kez bütün okunur; CORS'u
  reddeden okunamaz). Bir yayının sürümü KompozR'ın yoluna yalnızca ilk parçasının kodeki öyle diyorsa gider (ilkinden
  başka kodekteki sürümlere geçilmez); sesi içine katılmış bir taşıma akışı, tarayıcı onu oynatıyorsa tarayıcıda kalır
  (yoksa görüntüsü sessiz oynar); ayrı ses sürümü olmayan ve yalnızca KompozR'ın görüntüsü olan bir yayın kendi
  saatiyle oynar. Sesli `PREFER`, `<video>`'yu bir `<audio>` ile değiştirir (bir yayında değil: ses arabelleği öğenin
  MediaSource'unundur). macOS'ta AV1 ya da VP9 içeren uyarlanabilir akışlar AVFoundation'da kalır. KompozR'ın yolunda
  her kare dinamik HDR üst verisini her motorda taşır: AV1'in T.35 üst veri OBU'ları (HDR10+ ve Dolby Vision profil
  10'un RPU'su — onun 1. düzeyi) zaman biriminin gösterdiği kareye verilir; VP9'un HDR10+'sı her karenin yanındaki
  WebM/Matroska BlockAdditional kimlik 4'ten alınır, aktarımı ne olursa olsun her kare kendisininkini alır: KompozR'ın
  ayırıcısı, Media3'ün Matroska çıkarıcısı (ek verisi, örnekle birlikte KompozR'ın çözücüsüne verilir) ve —
  GStreamer'ın ile Media Foundation'ın ayırıcılarının onu düşürdüğü yerde — yanlarında KompozR'ın dosyanın kabı dizini
  okur (yerel dosyalar; kümeleri oynatma oraya vardıkça yürünür; HTTP üzerinden bu iki motorun karelerinde yoktur);
  Dolby Vision profil 10 AV1 tabanını oynatır (10.1 HDR10, 10.4 HLG olarak), 10.0 bir çözücü hatasıyla reddedilir.
- (aşama 21) ALAC, WavPack, Monkey's Audio ve DSD'yi KompozR kendisi çözer (`kompoz-alac`, `kompoz-wavpack`,
  `kompoz-ape`, `kompoz-dsd`; kodek kütüphaneleri `media-codecs-alac`, `-wavpack`, `-ape`, `-dsd`); AIFF ve AIFF-C,
  CAF, WavPack'in, Monkey's Audio'nun, DSF ve DSDIFF dosyalarını KompozR'ın ayırıcısı okur ve platformunkinin
  çalamadığı her yerde KompozR'ın kendi motoru çalar (Linux ve Windows: hepsi; macOS: WavPack, Monkey's Audio ve DSD;
  Android: MediaExtractor'ın okumadıkları; web: tarayıcının çalamadıkları); yerel bir dosya ilk baytlarından, bir URL
  uzantısından tanınır. Çözülmeyen: ALAC'ın CCE ve PCE öğeleri; WavPack'in düzeltme dosyaları (`.wvc`: hibrit bir
  dosya kayıplı çalar), DSD blokları, WavPack 3 ve öncesi, 2²⁰ örnekten uzun bloklar; 3.95'ten eski Monkey's Audio,
  32 bitlik ve çok kanallı dosyaları; DST ile sıkıştırılmış DSDIFF (listelenir, çalınamaz). DSD yalnızca PCM olarak
  çalar (176,4 ya da 192 kHz; `set_pcm_rate(PcmRate::Standard)` ile 88,2 ya da 96 kHz), hiçbir zaman DoP ya da ASIO
  üzerinden DSD olarak değil; SACD'nin 0 dB'si −6 dBFS'dir (hiçbir şey kırpılmaz); dönüşümün 0,2–0,35 ms gecikmesi
  zaman çizelgesinden düşülmez. CAF'ın ALAC hazırlık çerçeveleri atılmaz, bir CAF'ın düzenleme sayısı atlanır.
  Matroska'daki WavPack ve ALAC'ı KompozR yalnızca Linux'un GStreamer'ı dosyayı okuduğunda (`kompozalacdec` ve
  `kompozwavpackdec` öğeleri) ya da kendi motorunda çalar; Media Foundation ve AVFoundation Matroska açmaz. Linux'ta
  KompozR'ın kendi motoru bu dosyaları GStreamer'ın çıkışıyla değil, kompoz-audio üzerinden PulseAudio'da (ya da
  PipeWire'ın pulse sunucusunda) çalar: bir oynatıcının `KOMPOZ_MEDIA_AUDIO_SINK`'i onlara uygulanmaz.
- (aşama 18) Opus, Vorbis, FLAC, MPEG sesi ve PCM, platformun çözemediği yerde KompozR'ın kendi çözücüleriyle
  (`kompoz-opus`, `kompoz-vorbis`, `kompoz-flac`, `kompoz-mp3`; aşama 20: Opus, Vorbis, FLAC ve MPEG sesi yalnızca
  kodek kütüphaneleriyle, `media-codecs-opus`, `-vorbis`, `-flac`, `-mp3`) çözülür; kural videolardaki eklenti
  oluşturucu kipiyle aynıdır. AAC, AC-3, E-AC-3, DTS ve TrueHD hiçbir zaman (platforma bırakılır: platformda çözücü yoksa oynatılamaz).
  KompozR'ın kendi motoru onları Core Audio'nun varsayılan çıkışında (macOS), WASAPI'nin varsayılan uç noktadaki
  paylaşılan akışında (Windows), bir `AudioContext`'te (web) çalar; başsızda hiçbir yerde (çözülür, duyulmaz); ikiden
  çok kanal ikiye karıştırılır. Platformların kendi motorları da onları kullanır: GStreamer, KompozR'ın çözücü
  öğeleri olarak (`kompozopusdec`, `kompozvorbisdec`, `kompozflacdec`, `kompozmpadec`; sıraları kipe göre), Media
  Foundation, KompozR'ın ses çözücü dönüştürücüsü olarak (süreçte kaydedilir, her oynatıcının kipi karar verir),
  ExoPlayer, bir Media3 eklenti oluşturucusu olarak (`KompozAudioRenderer`, oynatıcının `ExtensionRendererMode`'una
  göre yerleşir), Android'in MediaCodec motoru doğrudan. AVFoundation'a çözücü verilemez: açtığı bir dosyanın sesini
  AudioToolbox çözemiyorsa (Vorbis her zaman; Mac'te çözücüsü yoksa Opus, FLAC, MPEG sesi; `PREFER` ile hepsi) dosyanın
  tamamını, o motor hepsini çalabildiğinde — resim yoksa, oynatıcı yalnızca sesliyse ya da resmi KompozR çözüyorsa —
  ve yalnızca yerel bir dosyaysa KompozR'ın kendi motoru çalar; böyle bir sesle H.264 ya da HEVC resim (bir MP4
  içinde Vorbis) AVPlayer'da kalır, sessizdir, sesi oynatılamaz olarak listelenir (AVPlayer'ın resmi başka bir saati
  izleyemez). Tarayıcının `<video>` öğesi yalnızca kendi çözdüğü sesleri çalar; çalamadığı yalnızca sesli bir dosyayı
  (Safari'de bir Ogg) KompozR'ın kendi motoru çalar; ses, KompozR'ın resimleri gibi, dosyayı aralıklarla okuyan çözme
  işçisinde çözülür (sayfa bir işçi başlatamıyorsa yalnızca uygulamanın tuttuğu bir dosya çalınır). Web'de ses, duyulandan önce sıraya konur — sekme görünürken
  saniyenin üçte biri, gizliyken bir buçuk saniye — ve tarayıcının, gizli sekmenin döngüsü gibi yavaşlatmadığı bir
  işçinin zamanlayıcısıyla beslenir (işçileri de kısan ya da sekmeyi donduran bir tarayıcıda yine tükenebilir);
  `AudioContext`, kendiliğinden oynatmadaki gibi sayfadaki ilk kullanıcı hareketini bekler. macOS ve Windows
  varsayılan çıkışı her akış için bir kez açar (varsayılan çıkış değişirse macOS'ta Core Audio izler; Windows'ta akış,
  aygıtı gidene dek onda kalır, sonra yeni varsayılan açılır, sesin bir anı yiter); gecikme, sistemin söylediği aygıt
  gecikmesidir (Bluetooth'unki kısa söylenebilir). Blokları zamansız olan bir Matroska dosyasındaki ses
  (`DefaultDuration` olmadan bağlanmış) ve içindekiler tablosu olmayan değişken bit hızlı bir MP3'te atlama, zamanının
  örneğine değil yakınına iner. Opus çözücüsü libopus 1.6'ya (son aralık, RFC 8251'in `opus_compare` ölçüsü),
  Vorbis'inki libvorbis'e, MP3'ünkü (Katman I, II, III; MPEG-1, 2 ve 2.5) mpg123'e karşı denetlenir: sınamaları
  çalıştıran makinedekilerden başka kodlayıcıların yaptığı akışlar, yalnızca aynı biçimleri paylaştıkları kadarıyla
  sınanmıştır.
- HDR (PQ, HLG): SDR ekranda SDR beyazına ton eşlenir (BT.2390 EETF, BT.2020 BT.709'a); ekran HDR
  ise HDR gösterilir (`LocalHdrCapabilities`: macOS'ta EDR payı, Windows'ta monitörde HDR açık; Linux'ta
  `KOMPOZ_HDR=1` ile; orada HDR'ı birleştirici yönetir ve uygulamalara bir şey söylemez): HDR video gösterilirken
  pencere HDR renk uzayına geçer (Vulkan HDR10 ya da scRGB takas zinciri ve içeriğin üst verisi, Metal EDR), 2 sn sonra
  geri döner; `KOMPOZ_HDR=0` SDR'de tutar. SDR beyazı BT.2408'in 203 cd/m²'si sayılır (Windows'un "SDR içerik
  parlaklığı" okunmaz). Elde HDR ekran yoktu: HDR takas zincirleri gerçek bir ekranda sınanmadı; kodlamalar ve ton
  eşleme lavapipe'te piksel piksel sınandı. Windows: Windows'un çözücülerinin her karesi verdiği gibi gelir (HDR'ın P010
  ya da P016, SDR'ın NV12 Direct3D 11 dokuları; ortam motorundaki bir KompozR video etkisi onları alır, çiziciyle
  paylaşır ya da çizici başka bir bağdaştırıcıdaysa belleğe okur; paketli 4:2:2 ve 4:4:4, yalnız parlaklık ve RGB
  belleğe okunup düzlemlere ayrılır; bir Radeon'da sınandı), görünen bölümüyle, akışın kendi başlıklarının söylediği
  renklerle — motorun kendi dönüşümü HDR'ı Windows'un gösterdiği ekrana ton eşler, SDR'da dolguyu, tek sayılı boyutları,
  renk örneklerinin yerini ve G, B, R düzlemlerini yanlış alır; o yüzden yalnızca etkinin okumadığı bir biçimde
  gösterilir (hiç görülmedi) —; Windows'un çözücülerinin kendilerinin yitirdiği yitik kalır: VP9'un 4:2:2, 4:4:0 ve
  4:4:4'ü 4:2:0, 12 biti 10 ya da 8 bit, AV1'in 12 biti 8 bit verilir (yalnızca `OFF`'ta: `ON` bunları KompozR'ın
  çözücülerine çözdürür), Web Media Extensions'ın Theora çözücüsü 4:2:2 ve 4:4:4'ü 4:2:0 verir (yalnızca `OFF`'ta: bir
  Ogg'un Theora'sı `PREFER`'da, `ON`'da da bu düzenlerde KompozR'ındır; 4:2:0'ı libtheora'nınki gibi çözülür);
  Windows'un AV1 çözücüsü 4:2:2 bir akışa ara sıra hiç kare vermez (`OFF`: ortam motoru da göstermez — motorun bir
  karesi olup çözücünün kopyası olmadığında, hiç resim yerine 300 ms sonra motorunki gösterilir); HEVC sistemin
  eklentisini ister (sürekli tümleştirme sunucusunda yok: HDR sınaması orada onu atlar; VP9 ve AV1, aşama 18'den beri
  onlar olmadan KompozR'ın çözücüleriyle oynar). Android: ExoPlayer bir ImageReader'a (PRIVATE, GPU'da örneklenen)
  çözer, AHardwareBuffer'larını Vulkan yerinde alır, çözücünün dış biçimi bir YCbCr çevirimiyle örneklenir (Xiaomi 14
  Ultra'da HDR10+ ve Dolby Vision'ın kendi çözücüsüyle birlikte sınandı; öykünücünün sürücüsü kendi çözücülerinin renk
  düzlemlerini yanlış yerleşimle okur: orada kareler bellekten geçer); alamayan aygıt kalıcı olarak GLES ile RGBA
  kopyalarına döner; HDR video gösterilirken pencerenin renk kipi HDR olur (Android 8+, HDR ekran). Web: tarayıcının
  verdiği (`copyExternalImageToTexture`), aktarımını WebCodecs söyler; ekran HDR ise (`(dynamic-range: high)`) ve
  tarayıcıda varsa HDR video tuvali WebGPU'nun genişletilmiş ton eşlemesiyle yarım kayan noktalı yapar (başsız
  tarayıcıda `KOMPOZ_HDR=1` ile sınandı), yoksa SDR (reddeden tarayıcıya bir daha sorulmaz).
- Video yüzeyi varsayılan olarak kareleri içerik olarak çizer (`VideoSurfaceType::Texture`, media3'ün `TextureView`
  yolu: kırpılır, etkilerin altında). `VideoSurfaceType::NativeLayer` (media3'ün `SurfaceView` yolu) videoyu
  sistemin birleştirdiği kendi katmanında gösterir (dikdörtgen dışında KompozR kırpması, resimde dönüşüm, saydamlık ya
  da etki yok; (aşama 18) `content_scale` neyse öyle ölçeklenir, içerik olarak çizilen kareler gibi — katman resim kadar
  büyüktür, ortalanır, taştığı yerde yüzeyin kutusu keser (Crop, FillWidth, FillHeight), delik yalnızca resmin olduğu
  yerdedir; Wayland'de alt yüzeyi penceresi kesmez, bu yüzden alt yüzey görünen kısımdır ve waylandsink'in önündeki bir
  videocrop gerisini keser, bu bir kırpma üst verisidir ve hedef onu görünüm alanından (viewport) gösterir —
  duraklatılmışken gösterilen karenin üst verisi yeniden ayarlanır, üst verisi yoksa kare yeniden çözülür; döndürülmüş
  saklanan bir video dik gösterilir, katman döndürülmüş resmin biçimindedir — GStreamer 1.24'ten beri waylandsink onu
  kendisi döndürür (`rotate-method`: tamponun dönüşümü, kopya yok; 1.24'ten önce önündeki bir videoflip, bir kopya), X
  hedeflerinin önünde bir videoflip, Windows'ta Media Foundation saklandığı gibi verdiğinde çizici (katmanların Vulkan
  çizicisi gerekir: yoksa saklandığı gibi görünür), AVFoundation, tarayıcı ve Android'in çözücüsü kendileri — yalnızca
  Linux'ta denendi (waylandsink'in dönüşümü ve kesmesi iç içe bir KWin'de); macOS, Windows, web ve Android denenmedi):
  Android'de ExoPlayer pencerenin arkasındaki bir `AndroidExternalSurface`'a; Wayland'de GStreamer'ın waylandsink'i
  pencereninkinin altındaki bir alt yüzeye (katman varken pencere alfasıyla birleştirilir; birleştirici dmabuf almıyorsa
  paylaşılan belleğe çevrilir); web'de `<video>` öğesi tuvalin altındaki bir kutuya; macOS'ta görünümün Metal katmanının
  altındaki bir AVPlayerLayer'a (görünümün kendi katmanı düz bir katmandır, Metal katmanı onun alt katmanı; altında bir
  katman varken önceden çarpılmış alfasıyla birleştirilir); Windows'ta Media Foundation'ın sunduğu (bir birleştirme
  takas zinciri), arayüzün görselinin altındaki bir DirectComposition görseline — bir pencerede yerel katman varken
  pencere DirectComposition üzerinden gösterilir, çizicinin kareleri önceden çarpılmış alfalı bir birleştirme takas
  zincirine gider (aynı bağdaştırıcıda paylaşılan Direct3D 11 dokuları; bağdaştırıcılar farklıysa, sürekli
  tümleştirmenin lavapipe'ındaki gibi, geri okunup yüklenir: daha yavaş), hiç kalmayınca yeniden Vulkan takas zincirine
  (öbür pencereler ve katmansız bir pencere eskisi gibi sunar; saydam bir pencere en baştan DirectComposition
  üzerinden gösterilir, yerel katmanları normal bir pencereninki gibi altındadır; DirectComposition'ın olmadığı yerdeki
  katmanlı bir pencerede yoktur: kareleri içerik olarak çizilir). Bunlarda oluşturulabilir işlev saydam bir deliktir ve uygulamanın resmin üstüne çizdiği her şey —
  yarı saydam denetimler, kenarı yumuşatılmış altyazılar, gölgeler — onunla karışır. X11 (bir X video çıkışının çizdiği
  çocuk pencere) katmanı pencerenin içeriğinin üstüne koyar, uygulamanın üstüne çizdiği yerden kesilir: opak denetimler
  ve altyazılar görünür, ama resmin üstündeki yarı saydam ya da kenarı yumuşatılmış bir kısım orada resmi değil
  uygulamanın karesini gösterir (X11, uygulamanın kendi birleştiricisi olmadan çocuk pencereleri karıştırmaz).
  Platformda yoksa kareler içerik olarak çizilir. Birleştiricinin resminin görüntüleriyle sınanır, uygulamanın
  çubukların üstündeki yarı saydam şeridi onlarla karışmış bulunur (Weston'ın screenshooter'ı, Chrome'un DevTools'u,
  macOS'un screencapture'ı, Windows'un ekran kopyası, yerelde KDE; X11'in Xvfb'sinde yalnızca çubuklar ve denetimler).
- (20. aşama) Tek bir aşamalı dosya olarak sunulan canlı bir akışı (uzunluk yok ya da bayt aralığı sunulmuyor: parçalar
  hâlinde gönderilen parçalı bir MP4) ortamı kendisi okuyan motorlar — KompozR'ın MediaCodec motoru ve yazılım motoru —
  geldikçe okur: süresi yoktur ve içinde atlanamaz (`is_seekable` false, Media3'ün `isCurrentMediaItemSeekable`'ı);
  bir atlama onu olduğu yerde bırakır, yeniden oynatılması ya da döngüsü sunucusundan başından yeniden ister (bir
  uygulama URL'sini sunucusunun aldığı başlangıçla yeniden açarak atlar). KompozR'ın kendi ayrıştırıcısı böyle yalnızca
  bir MP4 (parçalı, ya da başlığı başta olan) okur — geldikçe okunan Matroska, WebM ve Ogg reddedilir (okuyucuları
  dosyanın sonuna bakar) ve platform motorlarına kalır —; geldikçe okunan bir ortamın küçük resmi olmaz
  (`load_video_thumbnail` vermez) ve ayrıca kare okunmaz (`FrameDecoder`), geç başlayan bir okuyucu (tutulan ilk
  2 MiB'ın ötesinde 8 MiB'tan fazlası geçtikten sonra seçilen bir ses izi) bir şey bulamaz ve artık çalmaz, yazılım
  motoru da baytları beklenirken arabelleğe almayı bildirmez (MediaCodec motoru bildirir). Bağlantısı çekirdek HTTP
  katmanının soket süresi boyunca (her platformda 20 sn) hiç bayt gelmezse başarısız olur; hiçbir şey onu yeniden
  bağlamaz.
- (21. aşama) Boşluksuz çalma listeleri ve çapraz geçişler. Bir çalma listesinin ses öğelerinin örneği örneğine
  birleştirilmesi (her öğenin kodlayıcı gecikmesi ve dolgusu atılarak) KompozR'ın kendi motorunun (ayırıcılarının
  okuduğu her biçim: LAME'in ve Xing'in başlığı, bir MP4'ün düzenleme listesi, Ogg'un pre-skip'i ve son granülü,
  FLAC ve WAV oldukları gibi), Android'in MediaCodec motorunun (MediaExtractor'ın bildirdiği gecikme ve dolgu —
  `encoder-delay`, `encoder-padding`: LAME/Xing, iTunSMPB, düzenleme listesi —, yoksa KompozR'ın ayırıcısının okuduğu
  son; MediaExtractor ile okunan bir Ogg dosyası son sayfasının dolgusunu korur; yalnızca yerel öğeler: bir http(s)
  öğesi sona gelinirken kendi oturumunda açılır ve bir anlık boşlukla yerine geçer; aygıtta değil, ana makinedeki
  birim sınamalarıyla denendi) ve Linux'ta GStreamer'ınkidir (playbin3'ü sonraki öğeyi kuyruğa alır: kayıpsız
  biçimler tam birleşir; Vorbis ve AAC bir örnek yakınlığında; MP3 LAME gecikmesini ve dolgusunu korur, çünkü
  mpegaudioparse onları okumaz — KompozR'ın kendi motoru atar). Resmi olan öğeler hiç birleştirilmez (her biri eskisi
  gibi açılır). Çapraz geçiş (`MediaPlaybackState.crossfade`) eğrisi boyunca örnek örnek yalnızca KompozR'ın kendi
  motorunda karıştırılır; başka yerlerde oynatıcı kendine ait iki oturumu üst üste bindirir, ses düzeyleri 20 ms'de
  bir adım adım değişir (örneği örneğine bir bindirme değil: sonraki öğe, oturumu hazır olunca, bindirmenin
  başlangıcından bir an sonra başlar) ve bindirmeden kısa bir öğe kendi uzunluğu boyunca geçer. Bindirme en çok 12
  sn'dir (`MAX_CROSSFADE_MS`); sırasında yapılan bir sarma onu hemen bitirir.
- Windows: ortam motoru bir seferde tek kaynak oynatır, bu yüzden bir çalma listesinin sonraki öğesi sonda yerine
  geçer (önceden açılır ama boşluksuz değildir; macOS'un kuyruk oynatıcısı boşluksuz sürer); başka bir hızda perde
  motorundur (`preservesPitch` görmezden gelinir); ortamın kendi altyazılarını KompozR kabın içinden okur (Media
  Foundation'ın kaynakları hiçbirini listelemez): Matroska'nın SubRip'i, SSA'sı ve WebVTT'si, MP4'ün zamanlı metni ve
  WebVTT'si; ipuçları bir altyazı izi seçilince okunur (bir HTTP kaynağı aralıklarla yeniden okunur), ses izlerinin
  adları ve varsayılanı da oradan; HTTP başlıkları uygulamanın yerel bir vekilinden geçer (Media Foundation bir
  uygulamanınkileri göndermez); zamanlı üst veri bildirilmez (motor vermez). macOS: başlıklar AVFoundation'ın kendi
  istekleriyle gider (`AVURLAssetHTTPHeaderFieldsKey`); bir HLS akışının video izleri onun türleridir (biri seçilince
  uyarlama onun boyutu ve bit hızıyla sınırlanır, AVPlayer'ın izin verdiği gibi); AVFoundation oynatıcılarının
  durumlarını ana iş parçacığında değiştirir, bu yüzden kendi programı olan biri (AppKit döngüsü ya da başsız döngüsü
  bunu çalıştıran bir KompozR uygulaması değil) ana çalışma döngüsünü çalıştırır
  (`kompoz_platform::macos::run_main_loop`).
- Windows'un motoru sürekli tümleştirmenin Windows makinesinde sınanır (wine'ın Media Foundation'ı eksiktir: sürekli
  tümleştirme işine bakın); macOS'unki yalnızca sürekli tümleştirmenin macOS makinesinde.
- Web'in motoru her oturum için bir HTML `<video>`'dur: tarayıcının çözdüğünü oynatır (Chrome ve Firefox: VP8, VP9,
  AV1, Vorbis, Opus ile WebM ve Matroska; sistemde varsa H.264 ve AAC ile MP4), kareleri WebGPU içeriğine GPU'da
  kopyalanır (kopyası `<video>` almayan Firefox'ta bir 2D tuval üzerinden). Başka bir kökenin ortamı yalnızca
  sunucusu CORS'a izin veriyorsa çizilir; izin yoksa sesi çalar, görüntüsü gösterilmez (tarayıcı sayfanın onu
  okumasını yasaklar). Öğe uygulamanın başlıklarını göndermez: `MediaItem.headers` olan bir ortam önce bütünüyle
  onlarla indirilir (sunucunun izin vermesi gereken bir CORS isteği), sonra bir blob URL'sinden oynatılır, yani
  akış olarak gelmez; tarayıcının kendi başlıkları (Cookie, Referer, User-Agent, Range) ayarlanamaz. Ses ve video
  izleri yalnızca tarayıcının gösterdiği yerde listelenir (Safari; Chrome ve Firefox'ta bir bayrağın ardında):
  ötekilerde yalnızca metin izleri. Anahtar kareye arama (`SeekMode.CLOSEST_SYNC`) tarayıcının `fastSeek`'i olan
  yerde (Firefox, Safari); Chrome tam arar. HLS, DASH ve Smooth Streaming: "Uyarlanabilir akışlar ve
  çevrimdışı indirmeler"e bakın. FileKit'in seçtiği ya da bırakılan bir dosya baytlarının blob kopyasından oynatılır (ikisi de bellekte).
  `Res.getUri` orada paketlenmiş bir dosyanın `blob:` URL'sini verir.
- Bir videonun bir karesinin resim olarak alınması (`loadVideoThumbnail`) ortamı oynatacak motorca çözülür, yani o
  motorun sınırları onda da vardır: GStreamer olmayan Linux'ta hiçbiri (kompoz aracının paketlerinden de
  `gstreamer-libav` olmadan H.264 karesi yok), platformun motorunun da KompozR'ın kod çözücülerinin de bilmediği bir
  biçimde hiçbiri. Zamana en yakın anahtar kare (`SeekMode.CLOSEST_SYNC`) öncekinden sonraki en çok 1000 kodlanmış
  karede aranır (KompozR'ın ayrıştırıcısında 2000; daha uzun bir resim grubu öncesindeki anahtar kareyi verir; Linux'ta KompozR'ın ayrıştırıcısının okumadığı ya da HTTP üzerinden gelen bir ortamda kapsayıcının dizinine göre yerleşen GStreamer'ın anahtar birim aramasıyla); web'de
  bir öğeninki (KompozR'ın kod çözücülerininki değil) tarayıcının `fastSeek`'i olan yerde (Firefox, Safari),
  ötekilerde (Chrome) tam kare; Android'in `MediaMetadataRetriever`'ı (ExoPlayer'ın yedeği) kendisi seçer. Bütünüyle
  çözülür ve işlemcide küçültülür (bir kutu süzgeci); askıya alınır (bir eş yordamınki), onun engelleyen bir çağrısı
  yoktur.
- Kendiliğinden oynatma: bir tarayıcı kullanıcının ilk hareketinden önce sesli oynatmayı başlatmayı reddedebilir;
  oynatıcı o zaman kendini duraklatılmış bildirir (`isPlaying` false), sistem duraklattığında olduğu gibi.
- Android aygıtın çözücülerinin oynattığını oynatır (MP4, WebM ve Matroska, Ogg, MP3, FLAC, WAV, …; HLS, DASH ve
  Smooth Streaming Gradle modülleriyle). Motorları sürekli tümleştirmede API 34 öykünücüsünde çalışır (`cargo xtask
  android media-check [--engine exoplayer|mediacodec]`) ve bir telefonda (Xiaomi 14 Ultra) elle denendi.
- Android'in iki motoru vardır (aşama 17 V8), `AndroidEngine` ile seçilir (`EngineConfig.android_engine`,
  `create_media_playback_state(android_engine = …)` ya da uygulama genelinde `set_default_android_engine`): ExoPlayer
  (aşama 20: `media-exoplayer` kütüphanesi, kompoz-media-exoplayer, `:kompoz-media-exoplayer` modülü ve onun AndroidX
  Media3 kitaplıkları; `media-streaming` onu getirir) ve KompozR'ın kendi MediaCodec motoru (`media` kütüphanesininki:
  NDK'nin MediaExtractor'ı, MediaCodec'i ve AAudio'su, Java yanı Google ya da AndroidX kitaplığı taşımayan
  `:kompoz-media`). `Auto` (varsayılan), uygulamada `media-exoplayer` varsa (motoru bağlanırken kaydolur ve modülü
  bulunur) ExoPlayer, yoksa MediaCodec'tir; o olmadan ExoPlayer istemek neyin ekleneceğini söyleyen bir hatayla biter.
  Yalnızca ExoPlayer'ın yaptıkları: HLS, DASH ve Smooth Streaming (MediaCodec motorunda açılınca bir kaynak hatası
  ExoPlayer'ın olduklarını söyler), çevrimdışı indirmeler (o olmadan reddedilir, günlük bunu söyler), disk önbelleği
  (`CacheConfig`), TTML altyazıları, zamanlı üst veri (ID3/EMSG); (21. aşama) boşluksuz çalma listeleri iki motorda da
  vardır (MediaCodec'te: yukarıdaki gibi yerel ses öğeleri). MediaCodec motoru aygıtın MediaExtractor'ının
  okuduğunu (MP4/MOV, Matroska/WebM, MPEG-TS, Ogg, MP3, FLAC, WAV, AAC, AMR, 3GP) ve çözücülerinin çözdüğünü oynatır:
  dosyalardan ve `file:` URI'lerinden, `fd:N`'den (başka bir uygulamanın verdiği bir tanımlayıcı: "birlikte aç"),
  `content://` URI'lerinden (sağlayıcıları açar), APK'nın varlıklarından ve http(s) URL'lerinden (çekirdek HTTP
  katmanıyla — `HttpEngine` ya da `HttpURLConnection` — aralık aralık, her istekte oturumun başlıklarıyla okunur; (20.
  aşama) sunucusu uzunluk söylemeyen ya da aralık sunmayan biri — tek bir aşamalı dosya olarak sunulan canlı bir akış —
  hiçbir aralık istemeyen ilk bağlantısında geldikçe okunur: süresi yoktur, içinde atlanamaz, başından yeniden
  oynatılır; aşağıda canlı akışın satırına bkz.); akış içi altyazıları MediaExtractor'ın metin izleridir (MP4'ün zamanlı
  metni, Matroska'nın SubRip, ASS ve WebVTT'si, aygıtın çıkarıcısı listelediğinde). MediaExtractor'ın listelemediği ses
  izlerini — Matroska'da AC-3, E-AC-3 ve DTS; MPEG-TS'te DTS ve biri dışındaki bütün ses izleri — KompozR dosyadan
  kendisi okur ve aygıtta çözücüsü varsa çalar (ortamın uzunluğu biliniyorsa); MediaExtractor'ın AAC dediği MP4 içindeki
  DTS, DTS olarak adlandırılır ve çözülür. DTS-HD'yi düz bir DTS çözücüsü çekirdeğinden çalar. MediaExtractor'ın
  okumadığı yerde listelenip çalınmayanlar: MPEG-TS'in LATM içindeki AAC'si, TrueHD, LPCM, AC-4 ve Opus'u ile zlib'le
  sıkıştırılmış Matroska sesi. İkiden çok kanallı ses AAudio'ya hoparlörleri adlandırılarak verilir (Android 12L+),
  yoksa KompozR onu iki kanala karıştırır. Hızı, perdeyi KompozR'ın kendi zaman germesiyle (WSOLA, 0,25× – 4×) korur ya
  da yeniden örnekleyerek kaydırır; döngüsü sonda başa sarar (ExoPlayer'ın boşluksuz sarması değil, bir anlık boşluk);
  ses odağı ve "gürültülü oluyor" (kulaklık çıkarıldı) onu ExoPlayer'ınkiler gibi duraklatır (geri gelen odak
  sürdürmez). Sesinin saati AAudio'nun sunum zamanıdır; çıkışı hiç çalmayan bir aygıt (ses aygıtı yok) bir saniye sonra
  anlaşılır ve resim tekdüze saatle sürer. Kareler, çizici içe aktarabiliyorsa çözücünün AHardwareBuffer'larıdır (kendi
  özel biçiminde bir ImageReader, her biri çiti beklendikten sonra), yoksa bellekteki görüntüleri (YUV 4:2:0; 10 bit
  için Android 12+ ile P010) düzlemler olarak yüklenir; yerel katman, çözücünün çıkışının SurfaceView'ın penceresine
  çevrilmesidir (`AMediaCodec_setOutputSurface`, yeniden başlatmadan).
- Aygıtta çözücüsü olmayan bir ses izini (çoğu telefonda DTS) iki Android motoru da `MediaTrack.playable` false olarak
  listeler; onu seçmek bir şey yapmaz ve başka sesi olmayan bir video hatasız, sessiz oynar. Yalnızca o sesten oluşan bir
  ortam (görüntüsüz ya da yalnızca sesi için açılmış) ikisinde de `CodecError` ile açılamaz ("format not supported: …",
  biçimleri adlandırır). `MediaTrack.sample_mime_type` kodlamanın motorun söylediği adıdır: webde bir ortam öğesinin
  izleri kendininkini söylemez (uyarlanabilir bir akışınkiler söyler). ExoPlayer yalnızca 188
  baytlık paketli MPEG-TS açar (`.m2ts` açmaz) ve bir taşıma akışının 0x82 türünü, ffmpeg'in yazdığı gibi, DTS sayması
  söylenir: orada SCTE-27 altyazıları olan eski bir ABD kablo yayını kaydı onda başlamayabilir.
- Akışın etiketlerinin ötesinde renk (aşama 17 V8, V9'dan beri her motorda), her platformun karelerinde (çizicinin LUT
  aşaması ve CPU modeli aynı; tarayıcının RGB olarak kopyaladığı web kareleri de kopyadan sonra aynı LUT geçişinden
  geçer, yalnızca SDR olanlar — bir HDR öğenin kopyası dönüştürülmez): kamera log görüntüsü (Sony S-Log3, Panasonic
  V-Log, Canon Log 3, ARRI LogC3, Apple Log, Fujifilm F-Log) varsayılan olarak log gösterilir (kod değerleri olduğu
  gibi: soluk, asla HDR gibi ton eşlenmez) ve `MediaPlaybackState::set_color_transform` ile izlenebilir kılınır
  (`ColorTransform::ToDisplay`: eğrinin yayımlanmış tersi → doğrusal → gamı film benzeri bir eğriyle BT.709'unkine, ya
  da HDR görünümü için dağınık beyazı 203 cd/m²'de BT.2020 PQ'ya), bir `.cube` LUT'u (`Lut3d::parse_cube`, 3B ya da 1B,
  her boyut ve tanım aralığı; giriş ya da gösterim aşamasında) ya da ikisi tek bir 33³ tabloda birleştirilir. Kabın
  söyledikleri her motorda aynı biçimde okunur (kompoz-video'nun `container`'ı): log eğrisi bir MP4/MOV'un
  `udta`/`meta`/`uuid`/`XMP_` kutularındaki ya da bir Matroska dosyasının etiketleri ve bilgisindeki kamera üst veri
  metinlerinden (Sony'nin XAVC XML'i, Apple'ınki, telefonlarınki), yalnızca kamera onu adlandırıyorsa — DJI, Nikon,
  Xiaomi, Samsung ve yayımlanmamış öteki eğriler bilinmeyen log olarak bildirilir (olduğu gibi gösterilir; üreticinin
  LUT'uyla izlenebilir); macOS ayrıca AVFoundation'ın piksel arabelleklerine koyduğu Apple Log etiketini alır. Kap,
  masaüstü motorlarında yerel dosyalardan (yollar, `file:` URI'leri); Android'de iki motor için de NDK motorunun
  kaynaklarından (dosyalar, `content://`, `fd:`, varlıklar, http(s)); web'de dosyanın aralık istekleriyle getirilen ilk
  ve son MiB'ından (seçilmiş ya da saklanan bir dosyada baytlarından) okunur — bir masaüstü oynatıcının http(s) ortamı
  okunmaz (logu anlaşılmaz, Dolby Vision'ı platforma kalır). HDR10+ (ST 2094-40) her kareye ulaşır
  (`GpuVideoFrame.dynamic_hdr`), sahnenin tepesi ton eşlemede MaxCLL'in yerini alır (Bézier eğrisi ve yüzdelikler
  kullanılmaz); bir Dolby Vision RPU'sunun 1. düzeyi de öyle (sahnesinin en parlak ışığı: profil 8'inki 62 türündeki
  HEVC NAL birimlerinde, profil 10'unki AV1 T.35 iletilerinde; örneklerden HDR10+ gibi okunur): Android'in MediaCodec
  motoru onu çözücüsüne verdiği örneklerden okur (HEVC/H.264 SEI, AV1 üst veri OBU'ları); çözücüleri onu resimleriyle
  vermeyen ExoPlayer, GStreamer, Media Foundation ve AVFoundation için dosyanın kendi örneklerinden her karenin ortam
  zamanında okunur (MP4/MOV örnek tabloları, Matroska blokları ve VP9'un BlockAdditional'ı; ExoPlayer'ın kareleri ortam
  zamanlarıyla kare üst veri dinleyicisi üzerinden eşleşir; Windows'un kareleri de ton eşlemelerini sahnenin
  tepesine göre yapar) — masaüstünde yerel dosyalar, Android'de NDK motorunun okuduğu her kaynak. Web'de HDR10+ yoktur:
  tarayıcılar ne bir karenin dinamik üst verisini (WebCodecs'in `VideoFrame.colorSpace`'i yalnızca ana renkleri,
  aktarımı, matrisi ve aralığı tutar) ne de bir öğenin ortamının örneklerini verir, HDR'ı kendileri ton eşler. Dolby
  Vision her motorda aynı biçimde kararlaştırılır (`DolbyVisionConfig::decide`): platformun Dolby Vision çözücüsü varsa
  onunla (Android'in `video/dolby-vision`'ı, Dolby'nin uzantısıyla Windows, her profili çözen AVFoundation,
  `canPlayType`'a göre tarayıcının `dvh1`/`dvav`/`dav1`'i; çıkışının renkleri onun söylediği gibi), yoksa kendi başına
  bir resim olan temel katmanıyla (profil 8.1 ve 7 HDR10, 8.4 HLG, 8.2 ve 9 SDR, 10 AV1 tabanıyla; Android'in
  motorlarında ve Dolby Vision çözücüsü olmayan GStreamer'da bu renklerle; Media Foundation ve tarayıcı temel katmanın
  renklerini kendileri dönüştürür), iyileştirme katmanı, RPU'nun yeniden biçimlendirmesi ve öteki düzeyleri yok sayılır;
  Dolby Vision çözücüsü olmadan profil 5 (IPT, uyumlu taban yok) bunu söyleyen bir çözücü hatasıyla reddedilir, asla
  yanlış renklerle gösterilmez (ExoPlayer başlamadan önce; web'in öğesi başı getirilince).
- Ses efektleri (`loudnessGainDb`, `equalizer`, `outputLevelDb`) her yerel motorda KompozR'ın kendi işlemesidir
  (Nucleus'unki: Q 1.41'lik tepe süzgeçleri, bir kazanç, onlardan sonraki RMS düzeyi) ve her motorun çözülmüş sesi
  verdiği yerde çalışır: GStreamer'ın ses süzgeci, motora eklenen bir Media Foundation dönüştürücüsü, öğenin ses
  karışımındaki bir `MTAudioProcessingTap`, bir ExoPlayer ses işleyicisi. macOS: AVFoundation ses karışımını yalnızca
  dosyalara uygular, bu yüzden orada bir HLS akışı efekt de düzey de almaz. Web: öğenin sesi bir WebAudio çizgesinden
  geçer (tepe `BiquadFilterNode`'ları, bir kazanç, bir çözümleyici); çizge düz olmayan bir efekt ya da atlama ilk
  istendiğinde kurulur; sunucusu CORS'a izin vermeyen başka kökenli bir ortam çizge almaz (WebAudio onu susturur:
  sesini korur, efektsiz, düzeysiz, atlamasız); çizgenin `AudioContext`'i oynatmayla başlar ve tarayıcı bunu
  kullanıcının ilk dokunuşundan önce reddedebilir (o zaman ses yoktur, kendiliğinden oynatmadaki gibi). Android'in
  `Equalizer`/`LoudnessEnhancer`'ı kullanılmaz: aygıtın bantları ve her ölçümden sonraki yerleri platformları
  birbirinden ayırırdı.
- `skipSilence`: ExoPlayer sessizlikleri kendisi atlar (Android: Media3'ün yaptığı gibi beşte birine kısaltır).
  Başka yerlerde KompozR çözülmüş sesi izler (bir blok yaklaşık -30 dBFS'nin altındaysa sessizdir, ExoPlayer'ın
  eşiği) ve 450 ms ya da daha uzun bir sessizliğin üstünden oynatma oraya varınca atlar, iki ucundan 100 ms
  bırakarak — daha kısa duraklar olduğu gibi çalar ve her atlama bir konum değiştirmedir (bir videonun resmi orada
  bir an durabilir). Sessizliğin sonunun ne kadar önceden bilindiği motorun ara belleğine bağlıdır (Linux: bunun için
  2 sn ses tutulur; Windows: motorun önceden çözdüğü kadar), bu yüzden uzun bir sessizlik birden çok atlamada
  geçilebilir. Önceden hiçbir şeyin görülmediği yerde — webin öğesi, macOS'un dinleyicisi (AVFoundation sesi ona tam
  çalınırken verir) — bir sessizlik, içine 100 ms girildikten ilk sese kadar 4 kat hızlı çalınır (4 katın üstünde
  oynatıcılar sesi kapatır) ve ilk ses hoparlöre biraz hızlı ulaşabilir; Windows da efektinin konumdan ötesini
  görmediği yerde aynısını yapar. 3 sn sessizlikli 8 sn Linux, Android ve webde yaklaşık 5,8 sn'de, macOS'ta 6,2
  sn'de çalar.
- `probeMedia` MP4/QuickTime, Matroska/WebM, MPEG-TS (188 ve 192 baytlık paketler), AVI, MPEG program akışı, FLV ve
  ASF/WMV dosyalarını her platformda kendisi okur, başlıklarını bir okuma bütçesi içinde; yereldeki Ogg, FLAC, MP3,
  WAV ve IVF dosyalarını da KompozR'ın kendi ayırıcısıyla. Bir AVI'nin süresi ana başlığındaki kare sayısıdır
  (OpenDML dosyasında, varsa genişletilmiş sayı), bir program akışınınki ilk ve son zaman damgaları arasıdır, bir
  FLV'ninki `onMetaData`'sındakidir (yoksa son etiketinin zamanı), bir ASF'ninki dosya özelliklerindeki oynatma süresi
  eksi ön yüklemesidir. Bir MPEG-TS dosyasının izleri PMT'sindekilerdir (tanımlayıcısı olmayan özel bir
  akış listelenmez); bulamadığı resim boyutu ya da süre platforma sorulur. Ne
  süresi ne dizini olan parçalı bir MP4 yalnızca dosyadan ölçülür (HTTP üzerinden `durationMs`'i null'dır), bir Matroska
  izinin `bitrate`'i yalnızca onu yazanın istatistik etiketlerinden bilinir, HDR10+ ilk üç resimde aranır. Öteki ortamları
  platform söyler: Android'de NDK'nin MediaExtractor'ı (HDR10+ olmadan); masaüstünde ve web'de, uyarlanabilir akışlar için
  her yerde, motorun duraklatılmış, sessiz bir oturumu (bir iş parçacığında aynı anda bir tane, 15 saniye sonra bırakılır); o, çözücülerin MIME
  türlerini ve `codecs`'i, Dolby Vision'ı söylemez, kanalları ve örnekleme hızını yalnızca çalacak ses izi için söyler ve
  yalnızca motorun açabildiği ortamları bilir. Bayt aralığı vermeyen bir sunucu 4 MiB'a kadar okunur. Web'de başka kökenli, CORS'suz bir ortamı
  tarayıcının öğesi söyler: boyutunu ve süresini.
- Windows: sürekli tümleştirmenin makinesinde ses aygıtı yoktur ve yalnızca sesten oluşan bir ortam orada çalınamaz
  (motor "ses aygıtı yok" der): oynatmada efektler ve sessizlikler Windows'ta çalışmadı; efektin kendisi (motora verilen
  dönüştürücü) Media Foundation'ın sürdüğü gibi sınanır, wine altında da.
- Resim içinde resim etkinliğindir, Android'de: bkz. "Android'in dış yüzeyleri ve bir videonun penceresi".
- Linux'ta duraklatılmışken seçilen bir ses ya da altyazı izi oynatma sürünce değişir (GStreamer'ın `playbin3`'ü
  duraklatılmış bir akışı değiştiremez).
- Tam ekran uygulamanın penceresini kaplar (üstünde bir iletişim kutusu), ekranı değil.
- Başsız çalışmada (`KOMPOZ_HEADLESS=1`, kompoz-test) orada hiçbir platform motorunun oynatmadığı medyalar dağıtıcının
  saatiyle oynar (`kompoz_media_engine::clocked`): süreleri, resim boyutları ve izleri KompozR'ın başlık okuyucusundan,
  konum testin saatiyle ilerler, kareleri KompozR'ın çözdüğü yerde (VP8, VP9, AV1, Theora) kendileridir, yoksa
  resmin biçiminde koyu bir karedir. Orada ses duyulmaz; H.264, HEVC ve AAC çözülmez. Orada ağ da yoktur: bir http(s)
  adresi, `ClockedEngine::with_media` onu tanımlamadıkça, çevrimdışı bir cihazdaki gibi açılamaz (ExoPlayer'ın
  `ERROR_CODE_IO_NETWORK_CONNECTION_FAILED`'ı: `NetworkError`).

## Video düzenleme ve dışa aktarma

- Ortam dönüştürücü (`kompoz-media-transformer`, Media3'ün Transformer'ı) Android'de (MediaCodec'in çözücüleri ve
  kodlayıcıları, MediaMuxer), Linux'ta (GStreamer), Windows'ta (Media Foundation: bir `IMFSourceReader`'ın kareleri,
  Windows'un H.264, HEVC ve AAC kodlayıcıları, bir `IMFSinkWriter`'ın yazdığı MP4) ve macOS'ta (AVFoundation: bir
  `AVAssetReader`'ın kareleri, VideoToolbox'ın H.264 ve HEVC'si, AudioToolbox'ın AAC'si, bir `AVAssetWriter`'ın
  yazdığı MP4; yol `.mov` ile bitiyorsa QuickTime dosyası) dışa aktarır; bir pencerede de ekransız platformda da
  (bir uygulamanın arayüz testleri de dışa aktarır). Web dinleyicinin `on_error`'ına
  (`ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED`) orada henüz desteklenmediğini söyler; bir oynatıcının
  `set_video_effects`'i her yerde çalışır. Aygıtın neler yapabildiğini `Transformer::is_supported()`,
  `supported_output_mime_types()` ve `is_hdr_output_supported()` söyler (KompozR'ındır: Media3'te böyle bir sorgu
  yok); resimler için bir GPU aygıtı gerekir (yazılımla çalışan biri, lavapipe ya da llvmpipe, yeter).
- (aşama 20) Linux'ta çözücüler ve kodlayıcılar GStreamer'ın eklentileridir, dışa aktarma çalışırken bulunur (bir
  pencerede de ekransız platformda da): H.264
  için çalışan bir VA-API, NVIDIA, Quick Sync ya da V4L2 kodlayıcısı, yoksa x264 (gst-plugins-ugly) ya da OpenH264;
  HEVC için de öyle, yoksa x265; AAC için fdk-aac, gst-libav'ın `avenc_aac`'ı, VisualOn'unki ya da FAAC; Opus için
  `opusenc`; dosyayı `mp4mux` (ya da `qtmux`) yazar. İstenen biçimin kodlayıcısı olmayan bir aygıt kendi türünün
  ötekine geçer (HEVC ile H.264, AAC ile Opus: `on_fallback_applied`); ikisi de yoksa, ya da bir ortamın çözücüsü
  eksikse, hata GStreamer'da eksik olanın adını verir. Bir donanım kodlayıcısı kullanılmadan önce çıktının
  boyutunda bir deneme resmiyle sınanır (her boyut için bir kez, birkaç yüz milisaniye). Bazı VA-API sürücüleri HEVC
  Main 10 başlıklarını ffprobe'un Main olarak okuduğu biçimde yazar. Kompoz aracının önceden derlenmiş GStreamer
  paketlerinde Opus'unki dışında yazılım kodlayıcısı yoktur ("Video oynatıcı"): onlarla çalışan bir uygulama H.264
  ya da HEVC'yi ancak, paketlerde varsa, bir donanım kodlayıcısının eklentisiyle dışa aktarır.
- (aşama 20) Windows'ta HEVC için HEVC Video Uzantıları ya da bir ekran kartının kodlayıcısı gerekir (yoksa
  dönüştürücü H.264 yazar ve bunu `on_fallback_applied` ile söyler); HDR (HEVC Main 10) için P010 alan bir kodlayıcı
  (bir ekran kartınınki) gerekir, yoksa video SDR'a ton eşlenir. Media Foundation'ın AAC kodlayıcısı yalnızca 44,1
  ve 48 kHz alır: başka hızdaki ses 48 kHz'e yeniden örneklenir. Windows ve macOS Opus yazmaz (Opus istenen bir
  çıktı AAC'ye geçer). Media Foundation özelliği kurulu olmayan bir Windows Server'da kodlayıcı yoktur:
  `Transformer::is_supported()` orada false döner.
- (aşama 20) Windows'ta ve macOS'ta çözülen kareler bellekte gelir (dışa aktarmanın çizicisi orada çözücü
  arabelleklerini içe almaz): her kare için bir kopya. `ExportResult`'taki kodlayıcı adları platformunkilerdir
  (Windows'ta MFT'lerin görünen adları; macOS'ta VideoToolbox'ın o kodek için ilk kodlayıcısı, AudioToolbox'ın
  AAC'si).
- Öğeleri video ve ses dosyalarıdır; resim öğeleri (Media3'ün `setImageDurationMs`'i) desteklenmez,
  `set_transmux_audio` / `set_transmux_video` yok sayılır: her şey yeniden çözülür ve kodlanır.
  `set_flatten_for_slow_motion` saklanır ama bir şey yapmaz.
- (aşama 20) Akış olarak gönderilen parçalı MP4 (`InAppFragmentedMp4Muxer`; `start_to_stream`) parçalarının dizinini
  taşımaz (`sidx` yok, `mfra` yok; Android'in ve Linux'un yazdığı dosya bir `mfra` ile biter): bir oynatıcı onda ancak
  hepsine sahip olunca atlar (ExoPlayer onun bir akışını atlanamaz olarak
  oynatır); bir akışta atlamak için uygulama o konumdan başka bir dışa aktarma başlatır (bir kırpmanın başlangıcı
  ondan önceki anahtar karede başlar). Media3'ün öteki `Muxer.Factory`'leri (`DefaultMuxer`, bir uygulamanın kendi
  `Muxer`'ı) alınmaz: KompozR'ın birleştiricileri platformunkilerdir. Linux'un parçalı çıktısı ses kodlayıcısının
  hazırlık örnekleri için düzenleme listesi yazmaz (`mp4mux` dosyası da yazmaz): ses izi videodan bir iki AAC
  çerçevesi uzun olabilir. macOS'ta parçalı bir dışa aktarma macOS 11 ister (AVAssetWriter'ın kesimleri) ve
  yalnızca AAC yazar (Apple'ın HLS profili); 11'den önce bunu söyleyerek başarısız olur. Windows'ta parçalar, her
  anahtar karede bir tane, Media Foundation'ın parçalı MP4 hedefinindir; hedefin bir kutuyu düzeltmek için geri
  döndüğü yerde akış (onu zaten almış olan) ilk baytları tutar. Web henüz bir şey dışa aktarmaz (başvuruya bakın:
  WebCodecs'in kodlayıcıları ve KompozR'ın birleştiricisi yapabilirdi).
- Bir öğenin renk efektleri (`RgbMatrix`, `HslAdjustment`, `SingleColorLut`) tek bir tabloya pişirilir: zamanla
  değişemezler (matrisi zamana bağlı bir `RgbMatrix` 0 anındaki haliyle alınır) ve bindirme listenin neresinde olursa
  olsun yalnızca kareyi boyarlar, bindirmeleri asla (Media3 bir renk efektinden önce çizilen bindirmeyi boyar).
- (20. aşama) Boşluksuz ve geçişsiz tek bir video dizisi kaynağının karelerini korur: çıktının kare hızı ilk
  öğesininkidir (en çok 60; `set_frame_rate` onu yeniden örneklemez), sonraki, daha yüksek hızlı bir öğenin kareleri
  ona göre atılır. Birkaç video dizisi, bir boşluk ya da bir geçiş kompozisyonun saatiyle çizilir (`set_frame_rate`,
  yoksa ilk videonun hızı, en çok 60): her katman her tıkta o ana dek gelmiş son karesini gösterir (kareler
  yinelenir ya da atılır, hiçbir zaman aralarında harmanlanmaz). Birleştirilmiş görüntünün boyutu birleştirici
  ayarlarınındır (Media3'ün varsayılanı: ilk video girdisinin efektlerinden sonraki boyutu, çift sayıya yuvarlanır);
  başka boyutta bir öğe ortalanarak katmanına sığdırılır.
- (20. aşama) `VideoCompositorSettings`'teki `input_id` ve `TrackLayout`'un izleri yalnız video dizilerini sayar
  (Media3'te dizinin bütün diziler arasındaki sırasıdır): bir müzik dizisi ondan sonraki izleri kaydırmaz. Media3'ün
  `DefaultVideoCompositor`'ı ikincil bir girdinin, birincilinkine zamanca en yakın karesini seçer; KompozR her
  katmanın tıktaki ya da ondan önceki karesini gösterir. Bir katmanın 1'den küçük saydamlığı tek bir grup olarak
  çizilir (öğesinin bindirmeleri de onunla soluklaşır).
- (20. aşama) Geçişler KompozR'ındır (Media3'ün Transformer'ında yok): çapraz geçiş, siyaha geçiş, sola ve sağa
  kaydırma, 0,2 ile 2 s arası, öğe başına (`set_transition_in` / `set_transition_out`); silme, yakınlaştırma ya da
  kendi gölgelendiricisiyle bir geçiş yok.
- (20. aşama) Rengi ya da geometrisi olan bir kompozisyon efekti birleştirilmiş görüntüyü ikinci kez çizer (görüntü
  GPU'dan geri okunur ve efektlerden geçirilerek çizilir: kare başına bir kopya daha); yalnız bindirmeler aynı
  geçişte çizilir.
- Çıktının sesi ilk ses öğesinin örnekleme hızında (8 ile 48 kHz arası), tek ya da çift kanallı AAC'dir (aygıtta
  AAC kodlayıcısı yoksa ya da `set_audio_mime_type` isterse Opus; daha çok kanal aşağı karıştırılır). Kompozisyonun kendi ses işlemcilerine akışın sonu söylenmez: örnekleri geride tutan
  biri (bir gecikme, bir zaman uzatma) son örneklerini yitirir.
- HDR: HLG, 1000 cd/m²'lik bir ekranın OOTF'siyle yapılır; Dolby Vision, temel katmanının HDR'ı (HDR10 ya da HLG)
  olarak dışa aktarılır, asla Dolby Vision olarak değil. HEVC Main 10 kodlayıcısı olmayan bir aygıt SDR alır
  (`on_fallback_applied` ile söylenir).
- Önizleme (`VideoPlayerState::set_video_effects`) bindirmeleri ortamın konumuna göre zamanlar (bir kompozisyonun
  kırpması ve hızı oynatıcınınki değildir) ve `VideoSurfaceType::NativeLayer`'ın sistemin kendi yüzeyinde çizilmez.
- (aşama 20) `CompositionPlayer` her resmi GPU'da çizip geri okur (`VideoPlayerSurface`'in göstermesi için resim
  başına bir RGBA kopyası, en çok `set_max_height` yüksekliğinde: varsayılan 720); yalnız 1 hızında oynatır
  (durumun `playback_speed`'i onu değiştirmez), vekil dosyalar olmadan (dışa aktarmadaki gibi her öğenin kendi ortamı
  çözülür), her zaman SDR olarak ve platformun dışa aktarma arka ucundan (Android, Linux, Windows, macOS; başka
  yerde açılınca platformun dışa aktarması olmadığını söyler). Açılamayan bir ortam, dışa aktarmanın onda başarısız
  olduğu yerde önizlemenin dışında bırakılır. Bir ortam oynatıcısında olup bir kompozisyonda olmayanlar (URI'ler,
  çalma listeleri, izler, altyazılar) onda hiçbir şey yapmaz.

## Android'in dış yüzeyleri ve bir videonun penceresi

- `AndroidExternalSurface`, `AndroidEmbeddedExternalSurface` ve pencerenin parlaklığı, yönü ve sistem çubukları
  Android'indir. Her platformda derlenirler (bir uygulamanın kodu tektir), ama başka yerlerde yüzeyler yerleşir ve
  hiçbir şey göstermez (`onSurface` hiç çağrılmaz), `screenBrightness`, `screenOrientation` ve `hideSystemBars` bir şey
  yapmaz. Masaüstünün tam ekranı `WindowState.placement`'tır (`WindowPlacement.Fullscreen`), web'inki tarayıcının
  kendisininki; masaüstlerinde pencere parlaklığı ya da yönü yoktur.
- (aşama 20 U2) Resim içinde resim, her platformda, `pip` kütüphanesini (kompoz-pip) gerektirir; o yoksa
  `enterPictureInPictureMode` false döndürür ve `maxNumPictureInPictureActions` 0'dır. Duvar kâğıdının kendi renkleri
  (`wallpaperLightColorScheme` …) `wallpaper-color-scheme` kütüphanesini (kompoz-wallpaper-color-scheme)
  gerektirir; o yoksa vurgu renginin şemalarıdır (`dynamicLightColorScheme` …), vurgu rengi de yoksa Material'ın temel şemasıdır. (Sistemin kendi renkleri, Android 12'ninkiler ve vurgu rengi, çekirdeğindir.)
  Kütüphaneyle duvar kâğıdı Android'de, Linux'ta ve Windows'ta okunur; macOS'ta, web'de ve başsız çalışmalarda duvar
  kâğıdının renkleri yoktur (orada da vurgu renginin şemaları).
  Linux'ta kütüphane duvar kâğıdını yalnızca tanıdığı masaüstlerinde bulur (`XDG_CURRENT_DESKTOP`'a göre): KDE
  Plasma, GNOME ve onun ayarlarını kullanan masaüstleri (Unity, Budgie, Pantheon), Cinnamon, MATE, Xfce ve Yurt
  (hiçbir resim çözülmez: Kilim'in `$XDG_CONFIG_HOME/yurt/kilim-palet.toml` dosyasına nereden geldiğiyle birlikte
  yazdığı palet; Kilim bir palet yazmamışken ya da dosya biçime uymuyorken palet yoktur); başka yerlerde (Sway,
  Hyprland, COSMIC, LXQt …) duvar kâğıdının renkleri yoktur. KDE Plasma'nın slayt gösterisi duvar kâğıdı okunmaz.
  `is_dark_theme_system_setting` ve `is_wallpaper_color_system_setting` yalnızca Yurt'ta doğrudur: KompozR'ın tanıdığı
  başka hiçbir masaüstü ikisinden birini her uygulama için tek bir ayar olarak tutmaz (Android'in, Windows'un ve
  macOS'un sistem koyu teması var, ama uygulamaları kendi tema ayarlarını tutar).
- (aşama 19) Masaüstlerinde ve web'de resim içinde resim (etkinliğin penceresi, kılavuzun 10. bölümü):
  - Wayland bir pencereyi ötekilerin üstüne koyamaz, yerini de belirleyemez. wlr-layer-shell varsa (KDE Plasma, Sway,
    Hyprland) pencere bir kaplama katman yüzeyi olarak yeniden açılır (GPU yüzeyi yeniden yapılır: bir karelik
    duraklama), KompozR onu kendi çıkışı içinde taşır ve boyutlar, başka bir çıkışa değil; yoksa (GNOME)
    birleştiricinin yerleştirdiği, ötekiler öne alındıkça altlarında kalan küçük, çerçevesiz bir penceredir.
    Gelmekte olan `xx_pip_v1` protokolü (KWin 6.8'de `KWIN_WAYLAND_SUPPORT_XX_PIP_V1` arkasında) kullanılmıyor: XML'i
    KompozR'ın taşıdığı protokoller arasında değil.
  - X11'in pencere yöneticileri farklıdır: en-boy oranı bir boyut ipucudur; KWin, Mutter ve Xfwm korur, her döşemeli
    yönetici korumaz; döşemeli bir yönetici pencereyi yine de döşeyebilir. Her masaüstünde olması istenir (yapışkan
    durum ve 0xFFFFFFFF masaüstü), ama KWin'in tek masaüstlü sanal sınama oturumu onu 0. masaüstünde tuttu.
  - Web'inki Chromium'un Document Picture-in-Picture'ıdır (116+): bir kullanıcı hareketinden (bir tıklama) ya da bir
    video oynarken ve sekme gizlenince ortam oturumundan girilir; bir ret önce girilmiş, sonra çıkılmış olarak
    okunur. Firefox'ta ve Safari'de yok (`maxNumPictureInPictureActions` 0). Videonun kendisininki (`enterPip`)
    Chromium'da ve Safari'de `<video>`'nunkidir; Firefox hiçbir sayfanın açmasına izin vermez, bu yüzden orada bir
    KompozR uygulamasının resim içinde resmi yoktur.
  - macOS'ta AVKit'in resim içinde resmi, video içerik olarak çizilirken pencerenin içeriğinin altındaki gizli bir
    oynatıcı katmanından oynar; bir Mac'te elle çalışmadı (sürekli tümleştirme derler), Windows'un penceresi de gerçek
    bir masaüstünde çalışmadı (wine biçemleri, boyutları ve boyutlandırmayı sınar).
  - Denetimler KompozR'ın uygulamanın üstüne çizdikleridir: sistem denetimleri yok (bir masaüstünün resim içinde
    resminin verecek denetimi yok); ilk üçünden sonraki eylemler gösterilmez.
- `AndroidExternalSurface`, oluşturulabilir işlevin sınırlarına yerleştirilmiş bir `SurfaceView`'dur (görünen kısmına
  kırpılır, hiçbir yeri görünmeyince pencerenin dışına alınır): Compose'daki gibi bir dikdörtgendir, oluşturulabilir
  işlevin saydamlığıyla, dönüşümüyle ya da biçimiyle çizilmez. İçeriğin arkasındayken (`Behind`, `MediaOverlay`)
  oluşturulabilir işlev, katmanında altına çizilende saydam bir delik bırakır; ekran dışında çizilen bir
  `graphicsLayer`'ın içinde (1'den küçük bir saydamlık, bir karışım kipi, ekran dışı bir birleştirme stratejisi) delik
  yalnızca o katmana ulaşır, orada görüntü yerine katmanın altındaki görünür (Android'in deliği pencereye ulaşır). Yeri
  oluşturulabilir işlevinkini bir kare kadar içinde izler (görünümün hareketleri sistemin, KompozR'ın kareleri
  Vulkan'ındır).
- KompozView (uygulamanın kendi yüzeyi) yalnızca arkasında bir yüzey varken yarı saydam yapılır ve Vulkan
  takas zinciri alfasıyla sunar; böyle bir yüzeyi olmayan uygulama opak yüzeyini korur. Her değişiklik KompozView'un
  yüzeyini (biçimini) yeniden yapar; ardından gelen ilk kare gecikebilir. Android 16'dan önce
  (`SurfaceView.setCompositionOrder`), bir `MediaOverlay` yüzeyi varken KompozView pencerenin üstüne konur; bir
  `OnTop` yüzeyin ona göre sırası o zaman sistemindir.
- `AndroidEmbeddedExternalSurface`'ın kareleri GLES ile bir RGBA görüntüsüne çizilir, kopyalanır ve yüklenir (ortam
  oynatıcısının Android kareleri gibi): ötekinden pahalıdır; arayüzün efektlerine katılması gereken bir görüntü için.
- Resim içinde resim: uygulamanın bildirim dosyası buna izin vermelidir (etkinliğinde
  `android:supportsPictureInPicture="true"`: vitrininkinde var, `kompoz new`'un şablonu nereye yazılacağını
  söyler); Android'in 1:2.39 ile 2.39:1 aralığı dışındaki bir en-boy oranı aralığa getirilir; bir eylemin simgesi
  kodlanmış bir görüntü ya da paketi ve adıyla anılan bir drawable'dır (sistemin `android` ortam simgeleri), vektör
  değil; Android 12'den önce kendiliğinden girme KompozActivity'nin `onUserLeaveHint`'idir. Başlık, alt başlık,
  kapatma eylemi ve genişletilmiş en-boy oranı Android 13, kendiliğinden girme ve kesintisiz boyutlanma Android 12
  ister.
- Bunlar API 34 öykünücüsünde çalıştı (`cargo xtask android window-check`), bir telefonda değil; Android 16'nın
  birleştirme sırası hiçbir yerde çalışmadı.

## Uyarlanabilir akışlar ve çevrimdışı indirmeler

- HLS, MPEG-DASH ve Smooth Streaming (Nucleus'un media-hls, -dash, -smoothstreaming'i: `kompoz-media-hls`, `-dash`,
  `-smoothstreaming`) her platformda oynar: Linux'ta GStreamer'ın ayırıcılarıyla (hlsdemux2, dashdemux2, mssdemux2:
  gst-plugins-good ve -bad'de; H.264 akışlar gst-libav ister), Windows'ta Media Foundation'ın ortam motoruyla,
  Android'de Media3'ün modülleriyle (`:kompoz-media-hls`, `:kompoz-media-dash` ve `:kompoz-media-smoothstreaming`
  Gradle modülleri: birini içermeyen bir uygulama projesi o biçimi oynatamaz ve bunu söyler), macOS'ta HLS
  AVFoundation'la, DASH ve Smooth Streaming KompozR'ın köprüsüyle (yerel bir vekilden HLS olarak sunulur), web'de
  KompozR'ın Media Source Extensions üstündeki kendi oynatıcısıyla (olmadığı yerde öğe oynatabildiğini kendisi oynatır:
  Safari'nin HLS'i).
- Türler her yerde video izleridir; biri seçilince uyarlama onunla sınırlanır. Linux ayırıcının bit hızı aralığını
  ona sabitler (bir HLS türü varsa `AVERAGE-BANDWIDTH`'iyle: hlsdemux2 onu karşılaştırır); Windows kaynağı, bildirimi
  (yerel vekille) yalnızca o türle sunularak yeniden açar ve oynadığı yere döner — geçişte kısa bir duraklama;
  Android ve web hemen geçer (konumun ötesinde başka türden tamponlanmış olan atılır); macOS AVPlayer'ın en yüksek bit
  hızını sınırlar.
- Bir akışın altyazıları: WebVTT (HLS'in sunumları, DASH'in dosyaları) Linux'ta, Android'de, macOS'ta ve web'de
  görünür; Windows'un motoru HLS'in altyazı sunumlarını listelemez. TTML (DASH'in ve Smooth Streaming'in `stpp`'si)
  yalnızca Android'de görünür.
- Zamanlı üst veri: bir DASH bildiriminin olayları her yerde; bant içi olaylar ve zamanlı ID3 (`emsg`, bir taşıma
  akışının ID3'ü) Android'de ve web'de.
- Web'in oynatıcısı: taşıma akışları parçalı MP4'e yeniden paketlenir (H.264, AAC, MP3; H.265 değil, o zaman bir
  çözücü hatasıyla düşer); `AES-128` bölütlerinin şifresi çözülür, `SAMPLE-AES` ve hiçbir DRM (PlayReady, Widevine,
  FairPlay, DASH'in şifreli uyarlama kümeleri) KompozR'ın kendi koduyla hiçbir yerde oynatılmaz. Ölçtüğü veri hızına
  uyar (kayan bir ortalamanın %80'i), 30 sn ilerisini tutar ve canlı bir bildirimi onun dediği sıklıkta yeniden okur.
- İndirmeler (`MediaDownloads`): canlı bir akış saklanamaz. Masaüstü: uygulamanın veri dizininde (yerine
  `KOMPOZ_MEDIA_DOWNLOADS_DIR`), bir dosya 4 MiB'lık aralıklarla, bir akış kaynak kaynak, her türü ve sunumuyla
  (neyin saklanacağı seçilmez) alınır; saklanmış bir akış motora yerel bir vekilden sunulur. Web: Cache Storage, bir
  seferde bir kaynak (duraklatılan bir dosya baştan başlar), tarayıcının kotası içinde. Android: Media3'ün
  `DownloadManager`'ı; önbelleği URL'ye göredir: bölütlerinin URL'leri ortak iki indirme onları paylaşır.

## Ortam oturumu, ortam denetimleri ve ses oynatıcı

- Sistemin ortam denetimleri (kompoz-media-session, kompoz-media-control) Nucleus'unkiler gibi uygulama başına
  birdir: en son `MediaSessionBinding` (ya da `MediaSessionEffect`) kendi oynatıcısını gösterir. Masaüstünde ve webde
  herhangi bir bağın bırakılması uygulamanın denetimlerinin kaydını siler (aynı anda gösterilen iki oynatıcı sırayla
  görünür); Android'de ondan önceki bağ yeniden gösterilir, sonuncusundan sonra da oturum 3 sn daha uygulamanın
  kalır (bir listeden kaydırılıp çıkan ve geri gelen bir oynatıcı onu yeniden kurmaz, olanı kullanır).
- Linux: oturum veri yolunda bir MPRIS oynatıcısı (KompozR'ın kendi D-Bus istemcisi); testlerin kendi veri yolunda
  ve vitrinin ortam denetiminde sanal bir kwin üstünde denendi, KDE'nin ve GNOME'un ortam uygulamacıklarının kendisine
  bakılmadı. `DesktopEntry` değeri uygulamanın kimliğidir (KompozR paketlerinin kurduğu masaüstü dosyası), hızı
  yalnızca 1'dir (ortam merkezinin ayarladığı `Rate` Nucleus'taki gibi kabul edilip görmezden gelinir).
- Windows: KompozR'ın kendi gizli bir penceresinin System Media Transport Controls'ü; yalnızca sürekli
  tümleştirmenin Windows çalıştırıcısında denendi (wine'da SMTC yok: orada denetimler kapalıdır). Ortam açılır
  penceresi uygulamayı Başlat menüsü kısayolundan adlandırır (klasik bir kurucunun kısayoluna uygulamanın
  AppUserModelID'si yazılır); ileri ve geri sarma 10 sn atlar; SMTC'de uygulamaya ait ses düzeyi yoktur.
- macOS: Now Playing ve uzak komut merkezi; yalnızca sürekli tümleştirmenin macOS çalıştırıcısında denendi
  (`tests/now_playing.rs`); uygulamanın adı ve simgesi paketininkidir (paket dışında çalışan bir program kendi
  çalıştırılabilir dosyası olarak görünür); uygulamaya ait ses düzeyi yoktur.
- Android (21. aşama): Media3 olmadan oturum, `:kompoz-media-session`'ın (`media-control` kütüphanesinin modülü,
  AndroidX'siz) çerçevenin kendi `android.media.session.MediaSession`'ıdır: kilit ekranının ve hızlı ayarların
  denetimleri, oturum sistemin en sonuncusuyken kulaklıkların ve Bluetooth'un tuşları, KompozR'ın okuduğu kapak
  resmi (bir URL'ninki çekirdek HTTP katmanıyla indirilir), çalarken `mediaPlayback` türünde bir ön plan hizmetinin
  gösterdiği, duraklatılınca düz bir bildirim olarak kalan bir `Notification.MediaStyle` bildirimi (küçük simgesi
  uygulamanın simgesi; önceki, oynat ya da duraklat, sonraki). Yapmadıkları: uygulamanın süreci yokken bir çalma tuşu
  (oynatmayı sürdürme yok), gezilebilir kitaplık (`is_media_library_available` false: Android Auto, Wear OS),
  Android ön plan hizmetini arka planda reddettiğinde ön plan (Android 12 ve sonrası: bildirim onsuz gösterilir,
  arka planda oynatmayı sistem durdurabilir). Aygıtta değil, yalnızca derlenerek ve kurallarının ana makinedeki
  sınamalarıyla denendi. Media3'ün oturumu (`media-session-media3`, ya da `media-control` ile `media-exoplayer`)
  aşağıdaki gibidir.
- Media3 ile Android: Nucleus'taki gibi `:kompoz-media-session-media3`'ün (kompoz-media-session-media3'ün modülü, 21.
  aşama; 20. aşama: `:kompoz-media-session`; iki motorun oynatmasını da gösterir, hizmetin kendi oynatmayı sürdürmesi
  kendine ait bir ExoPlayer ile çalar) bir `MediaLibraryService`'inde Media3'ün oturumu (media3-session 1.11.1, oynatıcının sürümü): Media3'ün kendi ortam
  bildirimi (küçük simgesi Media3'ünkü, kanalının adı Media3'ün metinlerinden) ve oturum ilk çaldığında başlatılan ön plan hizmeti; hizmetin arka plandan başlatılmasını Android
  reddedebilir (oturumun denetimleri bildirimsiz de çalışır). Uygulamanın süreci yokken bir kulaklığın ya da
  arabanın çalma tuşu, Media3'ün `MediaButtonReceiver`'ı (modülün bildirgesinde) üzerinden çalmayı sürdürür:
  hizmetin kendi oynatıcısı en son çalınan kitaplık öğesini, klasörüyle ondan başlayarak çalar (hiçbir kitaplık
  öğesi çalınmadıysa hiçbir şey: uygulamanın kendi açtığı bir oynatıcı sürdürülmez). Bir denetleyicinin çalma
  listesinde yaptığı değişiklikler (öğe ekleme, taşıma, silme) alınmaz: çalma listesi uygulamanındır. Yalnızca API
  34 öykünücüsünde denendi (`cargo xtask android media-check`, çalma tuşuna `adb shell input keyevent` ile
  basılarak).
- Ortam kitaplığı (`MediaLibraryEffect`, `MediaLibraryBinding`: `LibraryItem`'lardan bir ağaç) yalnızca Android'de,
  Media3'ün oturumuyla gezilir (21. aşama: `is_media_library_available`) — Android Auto, Android Automotive, Wear OS ve sistemin çalmayı sürdürmesi, aynı hizmet üzerinden
  (dışa açık, çerçevenin ve Media3'ün tarayıcı eylemleriyle); masaüstünde ve webde bir uygulamanın ortamını gezen bir
  sistem tarayıcısı yoktur (orada hiçbir yerde gösterilmez). Uygulama başına bir kitaplık, en son bağınki. Android
  Auto bir uygulamayı ancak bildirgesi böyle dediğinde listeler; uygulamanın kendi bildirgesinde bir satır (kitaplığı
  olmayan bir uygulama arabada görünmemeli):
  `<meta-data android:name="com.google.android.gms.car.application"`
  `android:resource="@xml/kompoz_automotive_app_desc" />`
  (vitrinde var). Ağaç uygulamanın dosyalarında saklanır: uygulama çalışmazken bağlanan bir tarayıcı (süreci hizmet
  için başlatılmış) onu gezer ve hizmetin kendi ExoPlayer'ıyla çalar; uygulamanın `MediaLibraryEffect`'i bileşimden
  çıktığında da öyle olur. Uygulama kitaplığını gösterirken bir tarayıcıdan çalınan öğe uygulamanın `onPlay`'ine
  gider (klasörünün çalınabilir öğeleri, ondan başlayarak: Android Auto'nun yolu) ve tarayıcının çalarken gördüğü,
  oturumda gösterilen (`MediaSessionEffect`) uygulamanın oynatıcısıdır. Arama (Android Auto'nun arama kutusu ve
  sesli komutu) çalınabilir öğeleri, sorgunun her sözcüğü başlıklarında, sanatçılarında ya da albümlerinde geçenler
  olarak bulur. Kapak resimleri diğer uygulamalara `:kompoz-media-session-media3`'ün salt okunur sağlayıcısının `content:`
  adresleri olarak verilir (yalnızca uygulamanın kapak yaptığı adresler; bir URL'nin resmi uygulamanın önbelleğine bir
  kez, bir ortamın URL'si gibi çekirdek HTTP katmanından indirilir). Öğeler HTTP başlığı almaz (uygulamanın `onPlay`'i
  ekleyebilir; hizmetin kendi oynatıcısı onlarsız çalar). Vitrinin ortam denetiminde hizmete bağlanan çerçevenin ve
  Media3'ün tarayıcılarıyla API 34 öykünücüsünde denetlendi; bir arabada ya da Desktop Head Unit'te değil.
- Web: `navigator.mediaSession` (tarayıcının gösterdiği tarayıcıya ve işletim sistemine bağlıdır); `cargo xtask web
  media-check` ile başsız Chrome ve Firefox'ta denetlendi.
- iOS KompozR'ın platformlarından biri değil: Nucleus'un iOS oturumunun karşılığı yok.
- Ses oynatıcı ve oturumlar, KompozR'ın her durumu gibi arayüz iş parçacığında yaşar (Nucleus'un `AudioPlayer`'ı
  her iş parçacığından çağrılabilir).
- `MediaControlService` olaylarını türleriyle (`MediaControlEvent`) iletir, Nucleus'un yerel köprülerinin JNI'dan
  geçirdiği JSON olarak değil.

## mpv

- libmpv KompozR'ın paketlerinin bir parçası değildir, çalışırken yüklenir: sisteminki (Linux'un `mpv`/`libmpv`
  paketi; Windows'ta uygulamanın yanında ya da `PATH`'te `libmpv-2.dll`; macOS'ta Homebrew'un `mpv`'si), uygulamanın
  `KOMPOZ_MPV_LIBRARY` ile adlandırdığı kendi kopyası, ya da (aşama 20) kompoz aracının önceden derlenmiş `libmpv`
  paketi; `kompoz add mpv` onu onay aldıktan sonra indirir: Linux (x86_64, aarch64: GPL parçaları olmadan derlenmiş
  mpv) ve Windows (x86_64, ARM64: mpv'nin kendi LGPL derlemesi); ARMv7 Linux ve macOS için yoktur. Yalnızca libmpv 2
  (istemci API'si 2.x) yüklenir.
- Android'de ve web'de mpv yoktur: oradaki `MpvPlayerState` kullanılamaz (`error`'ı nedenini söyler), `MpvPlayer` bunu
  kendi yerinde gösterir. Onlarda KompozR'ın kendi medya motoru oynatır.
- Windows ve macOS: burada yalnızca derlendi ve sahte mpv ile denendi (onlarda gerçek bir libmpv'ye karşı henüz
  çalıştırılmadı). Resmi mpv'nin yazılım çizicisi (işlemcinin) çizer, büyük videolarda yavaştır; mpv'nin Direct3D 11
  çizim API'si ve bir OpenGL/Metal yolu kullanılmaz, `MpvSurfaceType.NativeLayer` orada `Texture`'dır (mpv o
  platformların katmanlarına çizemez).
- Linux, `Texture`: kareler KompozR'ın çizicisine, mpv'nin EGL aygıtı çizicinin GPU'su olduğunda ve çizici sürücünün
  biçimini ve değiştiricisini içe aldığında (her boyut için denetlenir) dmabuf olarak gider; yoksa her kare belleğe geri
  okunup yüklenir (her yönde bir kopya). mpv resmi gösterildiği boyutta çizer, bir kenarı en çok 8192 piksel.
- Linux, `NativeLayer`: X11'de katmanın penceresinde mpv'nin kendi `gpu` çıkışıdır: KompozR'ın kırpmaları, dönüşümleri
  ve saydamlığı ona ulaşmaz, uygulamanın üzerine çizdiği onu keser (X11'in şekli), kareleri KompozR değil mpv
  zamanlar. Wayland'de alt yüzey KompozR'ın hiçbir şeyiyle eşzamanlanmaz (desync): bir boyut değişiminde bir an eski
  boyutta bir kare görünebilir. Katman yapılamadığında ya da Wayland'de EGL başarısız olduğunda `Texture`'a döner.
- Bir durumun videosunu bir anda bir `MpvPlayer` gösterir (mpv'nin bir video çıkışı vardır); bu arada oluşturulan
  ikincisi hiçbir şey göstermez.
- Durumun özellikleri mpv'nin iş parçacığından arayüz iş parçacığının olay pompasıyla gelir: bir kompozisyon onları
  mpv'den bir kare kadar sonra görür. `property(name)` bir özelliği durum yaşadıkça izler (hiçbir kompozisyon artık
  okumadığında mpv'nin gözlemcileri kaldırılmaz).
- Donanım çözme açıkken (varsayılan, `hwdec=auto-safe`) mpv'nin çizim API'si oynatıcının bağlamı yapılırken
  donanım çözücülerinin birlikte çalışma katmanlarını yükler: uyuyan bir GPU'da (bir dizüstünün NVIDIA'sı, CUDA'nınki)
  bu ilk resimden önce saniyeler sürebilir (mpv bu arada oynamayı sürdürür). `hwdec=no` hiçbirini yüklemez (onunla
  `gpu-hwdec-interop=no`); sonradan çalışırken açılan `hwdec` o zaman belleğe çözer (`*-copy`).

## Çizelgeler

`kompoz-vico`'da Vico 3.x'in çizgi, sütun ve mum çizelgeleri ile pastaları; kaydırma, yakınlaştırma, işaretleyiciler,
göstergeler, süslemeler, solan kenarlar ve verinin canlandırılan değişimi vardır. Vico'dan ayrılanlar:

- Bir serideki `null` ya da NaN bir boşluktur; Vico'da bu yoktur.
- Bir serinin anahtarı herhangi bir nesne değil, bir metin, bir tam sayı ya da Unit'tir.
- Yatay eksenin çizgisi iki dikey eksenin çizgisinin de üstüne uzanır; `End` konumundaki başlığın yeri sağdan solayken
  de eksenin sonundadır.
- `BaseAxis.Size` eksenin yanında etiketlerin genişliğini de sınırlar.
- `runTransaction` modelleri çağrıldığı yerde kurar (Vico `Dispatchers.Default`'a geçer): içinde hiçbir şey beklemez.
- Yerine kilitlenen bir işaretleyici (`CartesianMarkerController.Lock.Position`) çizelge çizilirken o yerden yeniden
  bulunur; Vico ise etkileşimi yeniden oynatır: hedefler aynıdır, dinleyiciye bir sonraki karede söylenir.
- Rust'ta Vico'nun `Interaction`'ı `CartesianMarkerInteraction`'dır (Compose'un `Interaction`'ı, bir etkileşim
  kaynağının basılması, başkadır); `marker at x`, `scope.at(&marker, x)`'tir; Vico'nun bir eşlik nesnesinde
  tuttuğu, kendi başına bir işlevdir (`Zoom.fixed()`, `fixed_zoom()`; `PieSize.Inner.fixed(…)`,
  `fixed_inner_pie_size(…)`).
- Çizelgenin ve pastanın kendi erişilebilirlik açıklaması yoktur: `Modifier.semantics` ile verin. İşaretleyiciye ve
  pastanın dönüşüne klavyeden ulaşılmaz.
- Sürükleme, fırlatma, iki parmakla ve fare tekerleğiyle yakınlaştırma, fareyle üzerinde durma ve pastanın dönüşü
  yalnızca başsız testlerde, verilen imleç olaylarıyla denendi; bir pencerede ya da aygıtta elle denenmedi.

## Dosyaların türleri, büyük metin dosyaları ve PDF sayfaları

- `kompoz-mime`'ın tablosu Android'inkidir (MimeTypeMap'in, 330 kadar uzantı), birkaç yaygın uzantı eklenmiştir;
  baytlara göre tahmini ilk 16 KiB'ı okur ve yalnızca yaygın biçimleri tanır (libmagic veritabanı yok): tanımadığı bir
  biçim, baytları metinse metindir, değilse `application/octet-stream`. Bir ZIP'in türü (APK, JAR, OpenDocument,
  Office, EPUB) ilk girdilerinin adlarından anlaşılır.
  Linux'ta `shared-mime-info` özelliği bunun yerine masaüstünün kendi veritabanını okur (XDG veri dizinlerinin
  paylaşılan MIME bilgisi), GIO gibi; uygulama ilk sorduğunda bir kez okunur: uygulama çalışırken kurulan ya da
  güncellenen bir veritabanı bir sonraki açılışta görülür. Veritabanının XML ad alanları (bir XML dosyasının kök
  ögesine göre türü) ve ağaç sihirli sayıları (takılı bir diskin klasörlerine göre türü) okunmaz, açıklamaları ve
  simge adları da. Öteki platformlarda yalnız tablo vardır: Windows'un kayıt defterine, macOS'un Uniform Type
  Identifier'larına ve Android'in kendi `MimeTypeMap`'ine sorulmaz; böylece bir tür her birinde aynıdır.
- `kompoz-file-icons`'ın türleri KompozR'ın kendi gruplamasıdır (Compose'da ya da Android'de karşılığı yok); simgeleri
  Material'ın genişletilmiş setinindir, bir temanın simgeleri uygulamaya o temanın özelliğiyle derlenir.
- `kompoz-textviewer` satır satır, basit kurallarla renklendirir (anahtar sözcükler, dizgeler, yorumlar, sayılar, ek
  açıklamalar), bir ayrıştırıcıyla değil: bir dilin her yapısı tanınmaz (Rust'ın ömürleri, Kotlin'in dizge
  şablonlarındaki kod, bir here-doc), kesilen uzun bir satırın üstünden süren bir dizge ya da yorum kesimden yeniden
  anlaşılır. Metin UTF-8 olarak okunur (BOM atlanır; UTF-16 dosyalar çözülmez). Uzun satırlar (4 KiB'tan uzun) kendi
  satırlarına kesilir, satırın numarasıyla numaralanır. Seçim, oluşturulmuş satırlarındır: bir ekrandan fazla satırı
  kopyalamak `state.text(from, to)` ile olur. Sekmeler sekme durakları olarak değil, 4 boşluk genişliğinde gösterilir.
  Arama düz metindir (düzenli ifade yok), bir satırın içindedir (kesilmiş uzun bir satırın satırlarına yayılan
  eşleşme bulunmaz), en çok bir milyon eşleşme.
- `kompoz-pdf`: masaüstlerinin burada kendi PDF motoru yok: kuruluysa PDFium ya da Poppler'ın GLib API'si çalışma
  anında yüklenir (ikisi de KompozR'ın parçası değildir, kompoz aracı da henüz birini getirmez ya da paketlemez),
  yoksa belgeler açılamaz (`PdfError.Unsupported`). macOS'in kendi PDFKit'i ve Windows'un `Windows.Data.Pdf`'i
  kullanılmaz. PDFium burada yalnızca API'siyle denetlendi (geliştirme makinelerinde PDFium yok); Poppler Linux'ta.
  Web'de motor yok (pdf.js uygulamanın kendi betiği olmalıydı, çevrim dışı da yok). Sayfalar bit eşlemlere bütün
  olarak çizilir (döşeme yok, metin katmanı yok, bağlantı, form ya da seçim yok); parola orada Android 15 ister.
  Çizilmekte olan bir sayfa iptal edilemez: sonucu atılır.
- Android'in `KompozPdf`'i (`:kompoz-pdf`) ve PDF bileşenleri yalnızca başsız testlerde, bir testin motoruyla çalıştı;
  henüz bir cihazda ya da öykünücüde değil.

## Ses etiketleri

- `kompoz-audio-tags` şunları okumaz ve yazmaz: Ogg FLAC (reddedilir), birkaç akışı iç içe geçmiş bir Ogg dosyası
  (okunur, yazılmaz), RF64 (4 GiB'tan büyük WAV'lar), Matroska/WebM, WMA/ASF, Lyrics3 ve bir MP3'ün sonuna eklenmiş
  bir ID3v2 etiketi (oldukları gibi kalırlar), MP4 bölümleri. (aşama 21) Bir CAF dosyasının `info` parçası okunur,
  yazılmaz (kaydetme desteklenmediğini söyler); bir DSDIFF dosyasının `DIIN` başlığı ve sanatçısı okunur, yazılmaz
  (yazılan onun `ID3 ` parçasıdır); `ID3 ` parçası DST dizininden önce gelen bir DSDIFF dosyası yazılmaz (dizinin
  yerleri kayardı); WavPack'in ve Monkey's Audio'nun APEv2 etiketinde dolgu yoktur, bu yüzden bir yol üzerinden
  uzunluğu değişen bir kaydetme yeni bir dosya yazar. Parçalı
  (fragmented) bir MP4 yalnızca `moov`'u boyutunu koruyor ya da küçülüyorsa yazılır.
- Bir MP3'ün ID3v2 etiketi kendi sürümünde yazılır (yenisi: 2.4), eşzamansızlaştırmasız, genişletilmiş başlıksız (CRC'si
  yanlış olurdu) ve altbilgisiz; bunlara sahip bir etiket onları yitirir. ID3v1 ve APEv2 dosyada varsa güncellenir,
  hiç eklenmez; yalnızca ilk ID3v2 etiketi okunur ve yazılır (sonrakiler olduğu gibi kalır). ID3v2.2 ve 2.3'te metin
  sığıyorsa ISO-8859-1, değilse UTF-16 yazılır. Şifreli çerçeveler korunur, okunmaz. Bu kütüphanenin bilmediği türde
  bir çerçeve yalnızca metin olarak ayarlanabilir (`TXXX:…`, `COMM:…`, `USLT:…`, bir `T…` ya da `W…` çerçevesi) ya da
  kaldırılabilir.
- Sesin özellikleri (`sampleRate`, `bitsPerSample`, `bitrate`, `channels`, `durationMs`) yalnızca başlıklardan okunur,
  hiçbir şey çözülmez ya da sayılmaz: ADTS içindeki AAC'ın uzunluğu ve bit hızı yoktur (çerçevelerinin sayılması
  gerekirdi); Xing ya da VBRI başlığı olmayan değişken bit hızlı bir MP3 ilk çerçevesinin bit hızını ve ondan
  hesaplanan bir uzunluğu söyler; SBR'sini yalnızca örtük olarak bildiren (`AudioSpecificConfig`'inde değil) HE-AAC,
  çekirdeğinin hızını, duyulan hızın yarısını söyler; birkaç akışı iç içe geçmiş bir Ogg dosyası bit hızına her akışın
  sayfalarını katar.
- Bir MP4'ün kapakları ön kapak olarak okunur ve bir resmin açıklamasını yitirir (`covr`'da ikisi de yok); APEv2 bir
  resmin açıklamasını dosya adının yerinde tutar. ID3v2.2'nin resimleri PNG ya da JPEG olarak yazılır (üç harfli resim
  biçimleri; başka bir tür JPEG diye yazılır).
- Bir parçanın ya da diskin numarasız toplamı ID3v2'nin `TRCK`/`TPOS`'unda ya da APEv2'nin `Track`/`Disc`'inde
  söylenemez (`numara[/toplam]`; `0/12` çoğu okuyucu için 0 numarasıdır): kendi başına bir `TXXX` ya da `TRACKTOTAL` /
  `DISCTOTAL` öğesi olarak yazılır; yalnızca `TRCK`/`TPOS`'u okuyan oynatıcılar onu görmez. ID3v1 ve bir WAV
  INFO'sunun `ITRK`'si toplam tutmaz (onu yanlarındaki ID3 etiketi ya da parçası tutar; bir WAV INFO'sunun `IPRT`'si
  onu yalnızca bir numaranın yanında tutar). 0 numarası her biçimde yok diye okunur ve hiç yazılmaz.
- Bir tanımlayıcı üzerinden kaydetmek (`saveFd`, `save_to`) bölünmez olamaz: bir FLAC'ın, bir MP3'ün ya da bir Ogg
  dosyasının sesi taşınırken gelen bir kesinti, kaydetme yeniden yapılana dek sesin bir kesimini iki kez bırakır
  (kılavuz her biçimin ne yaptığını söyler). Bir tanımlayıcı üzerinden kaydedilen bir MP4 eski `moov`'unu bir `free`
  atomu olarak, yenisini sesin ardında tutar; dosya artık "hızlı başlangıçlı" değildir; bir yol üzerinden kaydetme onu
  yeniden sıkı yazar. Bir yolun kaydetmesi başka katı bağları olan bir dosyanın yerine yeni bir dosya koyar: öbür
  bağlar eski dosyayı tutar. Windows başka yerde açık bir dosyanın yerine yalnızca onu açanlar izin veriyorsa yenisini
  koyar (`save` o zaman başarısız olur, dosyaya dokunulmaz).
- Uzunluk (`durationMs`) dosyanın başlıklarının söylediğidir: Xing/Info ya da VBRI başlığı olmayan değişken bit hızlı
  bir MP3 ilk çerçevesinin bit hızıyla ölçülür.
- Yazılan dosyalar burada ffprobe/FFmpeg, `flac -t` ve `metaflac` ile denetlendi; henüz foobar2000, Mp3tag, iTunes ya da
  bir cihazda Android'in `MediaMetadataRetriever`'ı ile değil.

## Arşivler (kompoz-archive)

- Okunmayanlar: şifrelenmiş ya da saklanmış veya deflate dışında sıkıştırılmış zip girdileri (Deflate64, bzip2, LZMA,
  zip içinde Zstandard), bölünmüş ya da yayılmış zip'ler, GNU tar'ın seyrek dosyaları (her biri `Error::Unsupported`
  ile geri çevrilir); bir sözlükle yapılmış Zstandard çerçeveleri; `.lzma` (xz'den önceki yalın LZMA), `.bz2`, `.7z` ve
  `.rar` dosyaları.
- Yazılmayanlar: şifrelenmiş zip'ler, bir zip'in NTFS zamanları ya da Windows öznitelikleri (bir klasörünki dışında),
  tar'ın kullanıcı ve grup adları, genişletilmiş öznitelikler ve ACL'ler; bir sabit bağ dosyasının ikinci bir kopyası
  olarak yazılır. xz kodlayıcısı tek iş parçacığında tek blok yazar; Zstandard kodlayıcısının en iyi ayrıştırıcısı
  (zstd'nin 16 ve üstü düzeyleri), uzak eşleşmesi ya da sözlükleri yoktur ve tek iş parçacıklıdır (zstd'ninkinin
  yanında oranı: [arşivler başvurusu](reference/tr/archives.md)).
- Açmak bir dosyanın değişme zamanını ve kipini, bir klasörün kipini koyar, hiçbir zaman sahibini; bir klasörün zamanı
  açmanın bıraktığı gibi kalır. Windows'ta kipler konmaz ve sembolik bir bağ yalnızca kullanıcının bağ yapabildiği
  yerde yapılır (Geliştirici Modu ya da bir yönetici): başka yerde girdinin hatası sorulur (yeniden dene, atla, dur).
- Sıkıştırılmış bir tar bir akış olarak okunur: listelemek onu baştan sona çözer ve her `extract` onu yeniden başından
  okur (bir zip'in girdileri bulundukları yerde okunur).
- Gözlemci işlemin kendi iş parçacığında çağrılır ve hiçbir şey eşzamansız değildir: bir program işlemi bir işçi iş
  parçacığında çalıştırır.
- Kotlin sözdiziminde arşivin numaralandırmalarının (`Format`, `Answer`, `ErrorAnswer`) metni yalnızca bir dizgi
  şablonunda vardır (`"$format"`), bir listeninkinde değil (`formats.joinToString()`): kompoz-archive, öbür
  kütüphanelerin numaralandırmalarına Kotlin metnini veren çalışma zamanının altında derlenir.
- Yalnızca MS-DOS zamanı olan bir zip girdisi (Python'un `zipfile`'ı, Windows'taki zip'lerin çoğu) dilim taşımaz:
  okuyan makinenin yerel saatiyle okunur, bu yüzden başka bir dilimde yapılmış bir zip iki dilimin farkı kadar kaymış
  okunur (`unzip`, 7-Zip ve Windows Gezgini de böyle okur); saatler geri alınınca tekrarlanan saatin önceki anı
  alınır. Platformun burada dilimi olmadığı web'de UTC olarak okunur. kompoz aracının yeniden üretilebilir paket
  zip'leri (`write::zip`) MS-DOS alanlarında UTC takvim zamanını (her makinede aynı baytlar), `UT`'de anı tutar;
  `UT`'yi bilmeyen bir okuyucu orada UTC'yi gösterir.
- Zip64, bsdtar'ın ve Python'un arşivlerinden okunur ve gerektiği yerde yazılır; 4 GiB'ı geçen bir arşiv sınamalarda
  yapılmadı ya da okunmadı (boyutları küçük kalır). Sınamaların yapıldığı makinede Info-ZIP'in `zip`'i yoktu; onun
  yolu, makinede olan bsdtar'ın ve 7-Zip'inkidir.

## Çalan sesin spektrumu

- mpv'nin istemci API'si örnek vermez: bir `MpvPlayer`'ın spektrumu yoktur (`lavfi` süzgeçleri ölçebilirdi, ama aynı
  sayıları aynı saatte değil).
- Web'de öğenin sesi WebAudio grafiği üzerinden çözümlenir; grafik bir spektrum ilk istediğinde yapılır (ses bundan
  sonra, ses etkilerindeki gibi onun üzerinden çalar): CORS olmadan sunulan başka kökenli bir medyanın spektrumu
  yoktur. Çözümleyicinin zaman damgası yoktur: grafiğin şu an işlediğini tutar; bu, duyulanın bağlamın çıkış
  gecikmesi kadar önündedir (birkaç on ms; Bluetooth'ta daha çok).
- AVFoundation ses karışımını dosyalara uygular, HLS akışlarına değil: macOS'te bir HLS akışının spektrumu yoktur.
  Muslukları, bir spektrum oynatıcıyı ilk gözlemlediğinde konur (öğenin ses karışımı o çalarken ayarlanır).
- Media Foundation'ın sesini KompozR'ın efektinden geçiremediği bir medyanın, ya da Android'in ses boşaltmasının ve
  doğrudan geçişinin (sıkıştırılmış sesin çıkışa olduğu gibi gönderilmesi), ses etkileri olmadığı gibi spektrumu da
  yoktur.
- Başka bir hızda, sesi musluklarından sonra geren motorlar (KompozR'ın kendisi, MediaCodec, ExoPlayer, Media
  Foundation) medyanın sesini kendi perdesinde çözümler; GStreamer'ın ve AVFoundation'ın muslukları germeden
  sonradır (duyulan). Saatli test motoru ses çalmaz.
- `beat` bir başlangıçtır (son saniyenin ortalamasının ve yayılımının üstünde spektral akı), bir tempo değil: BPM
  yok, vuruş ızgarası yok.
- Burada KompozR'ın kendi motorunda (başsız, saati ve bir test aygıtının gecikmesiyle) ve GStreamer'da denendi; Media
  Foundation'ın ve AVFoundation'ın muslukları yalnızca CI'da çalışır; MediaCodec'inki ve ExoPlayer'ınki (alıcısının
  saati) derlenir ve clippy'den geçer ama henüz bir aygıtta çalışmadı.

## Dosya pencereleri

- Windows (`IFileDialog`) ve macOS (`NSOpenPanel`/`NSSavePanel`) pencereleri yalnızca sürekli tümleştirmede
  çalıştı.
- Android'in Depolama Erişim Çerçevesi (SAF) seçicileri yalnızca öykünücüde çalıştı.
- Web seçicileri gerçek bir tarayıcıda açılmadı.

## Kimlik doğrulama istemi ve güvenli pencereler

- İstem yalnızca bir Android telefonda (parmak iziyle, Xiaomi 14 Ultra) elle denendi: Windows Hello'nunki ve
  macOS'unki derlenir, yanıtları birim sınamalarından geçer; polkit'inki sınamanın kendi polkit'ine karşı sınanır.
- Webde yoktur: WebAuthn bir kullanıcıyı, onu kaydetmiş bir sunucuya kanıtlar; tek başına bir uygulama için istemi
  yoktur. Başsız çalışmada da yoktur.
- Windows Hello ve polkit tek başına biyometri ya da tek başına PIN veya parola, macOS ise tek başına parola
  isteyemez: `availability` bunlar için `NotAvailable` der.
- Linux'ta istem, uygulamanın polkit eyleminin kurulu olmasını (`[package.metadata.kompoz] authentication`) ve
  masaüstlerinin çalıştırdığı bir polkit aracısını ister. AppImage ve Flatpak böyle bir eylem kuramaz, bu yüzden
  istemleri yoktur. Metni isteğin değil eylemindir; parmak izinin kabul edilip edilmeyeceği sistemin PAM ayarına
  bağlıdır.
- Android'de `android.permission.USE_BIOMETRIC` iznini kütüphanenin modülü bildirir, uygulamanın bildirim dosyasına
  katılır; onu birleşik bildirim dosyasından çıkaran bir uygulamaya `availability` ve `authenticate`
  `MissingPermission` yanıtını verir.
- Kayıtlı biyometrisi olmayan Android 10, sistemin kilit ekranı doğrulamasını yalnızca başlık ve metinlerle gösterir.
  Windows, iptal edilen bir Hello istemini kullanıcı kapatana kadar açık bırakabilir.
- `Modifier.secureWindow()` Linux'ta ve webde etkisizdir: ne Wayland, ne X11, ne de tarayıcılar bir pencerenin kendini
  görüntü yakalamanın dışında tutmasına izin verir. Windows 10 2004'ten önce pencere siyah yakalanır. macOS'ta
  ScreenCaptureKit'le yazılmış yakalama araçları pencereyi yine de görebilir (macOS 15 ve sonrası). Sistemin kendi
  pencerelerinde çizdikleri (dosya pencereleri, Android WebView'ının açılır listeleri) kapsanmaz.
- Android 10 ve 11'de pencerenin yüzeyi, güvenli olurken ve güvenliliği biterken yeniden yapılır; bu bir kare
  boyunca görülebilir.

## DataStore

- Burada Linux'ta sınandı (geçici bir klasördeki dosyalar, tercihler kodlayıcısı androidx DataStore 1.2.1'in yazdığı
  baytlara karşı, veriyi toplayan bir birleştirme); Windows, macOS ve web klasörleri için burada derlenir ve clippy ile
  denetlenir, sürekli tümleştirmede çalışır; Android'in klasörü ve androidx DataStore'un yazdığı bir dosya sürekli
  tümleştirmenin öykünücüsünde denetlenir (`cargo xtask android datastore-check`).
- Tek süreç: DataStore'un `MultiProcessDataStoreFactory`'si (süreçler arasında paylaşılan bir kilit dosyası ve sürüm)
  aktarılmadı; bir depo başka bir sürecin kendi dosyasına yazdıklarını görmez, tek dosyaya yazan iki süreç birbirinin
  değişikliklerini kaybeder. Bir masaüstü uygulaması kendini tek örnekli yapar (`App::single_instance`).
- `scope` parametresi yoktur: bir depo tutamaçları yaşadıkça yaşar (Rust'ın sahipliği); sonuncusu bırakılınca dosyası
  başka bir depoya açılır. `preferencesDataStore` ve `dataStore` kendilerininkini program boyunca tutar.
- Değeri başka türden olan bir anahtarın `Preferences.get`'i null verir (Kotlin'in denetimsiz dönüşümü değer
  kullanılırken fırlatır).
- Göçler işçideki engelleyen çağrılardır (`shouldMigrate`, `migrate`, `cleanUp` askıya alınmaz);
  `SharedPreferencesMigration` yoktur (KompozR uygulamalarının SharedPreferences'ı yoktur).
- Web: bir depo sayfanın `localStorage` değeridir (base64), yazmaları arayüz iş parçacığında eşzamanlıdır (web'de bunun
  için işçi yoktur); bütün köken için birkaç megabayt; depolaması olmayan korumalı bir çerçeve `IOException` ile
  başarısız olur.
- Bir yazma sırasında çökme eski dosyayı bırakır (yeniden adlandırma atomiktir); yeniden adlandırmadan sonra klasörün
  eşitlenmesi Linux, macOS ve Android'de yapılır (Windows'ta klasör eşitleme yoktur: `MoveFileEx`'in yeniden
  adlandırması verdiğidir).

## Gizli bilgi deposu

- Burada sınamanın kendi Secret Service'ine (tamamlanan, kapatılan, iptal edilen istemlerle) ve masaüstünün GNOME
  Keyring'ine karşı sınandı; anahtar zinciri ve Kimlik Bilgisi Yöneticisi arka uçlarının sınamaları sürekli
  tümleştirmede çalışır; Android'in Keystore dosyaları en çok öykünücüde ve bir telefonda elle denendi.
- Webde yoktur (`Unavailable`): bir sayfanın, kendi betiklerinin okuyamadığı bir deposu yoktur. Dışarı verilemeyen bir
  WebCrypto anahtarıyla IndexedDB seçilmedi: o anahtarı kökenin her betiği yine kullanabilir, yalnızca daha güvenli
  görünürdü.
- Linux: gizli bilgiler oturum veri yolundan Secret Service'in `plain` oturumuyla geçer (libsecret'in şifreli oturumu
  Diffie-Hellman ve AES ister, KompozR bu şifrelemeyi taşımaz); veri yolu kullanıcının kendisinindir. İstem
  uygulamanın hiçbir penceresine bağlı değildir. Secret portalı (`org.freedesktop.portal.Secret`) kullanılmaz: bir
  Flatpak'ın `--talk-name=org.freedesktop.secrets` izni olmalıdır, yoksa `Unavailable` alır (aşama 20:
  `kompoz package linux`'un Flatpak'ı, uygulamada `secrets` kütüphanesi varsa bu izni ister; başka yolla yapılan
  bir Flatpak kendisi istemelidir). Varsayılan koleksiyon yoksa yapılan koleksiyonun adı "Login"dir.
- macOS: öğeler oturum anahtar zincirinindir (veri koruma anahtar zinciri yetkili, imzalı bir program ister). Erişim
  listeleri onları yapan programdır; bu yüzden başka bir derleme (başka imzalı ya da imzasız) için sistem sorar;
  reddedilen istem `UserCanceled` yanıtını verir.
- Windows: bir gizli bilgi en çok 2560 bayttır (`TooLarge`); kimlik bilgileri yalnızca bu bilgisayarda saklanır
  (`CRED_PERSIST_LOCAL_MACHINE`) ve kullanıcının her programı onları okuyabilir.
- Android: gizli bilgiler `noBackupFilesDir` içindeki dosyalardır, bilerek yedeklerin dışındadır (Keystore'un anahtarı
  yedeklenmez). Anahtarın artık açamadığı bir dosya `Platform` yanıtını verir. Anahtar kullanıcı doğrulaması istemez ve
  StrongBox'ta istenmez.
- Bir hizmet adında `/` olamaz (Windows'un kimlik bilgileri `service/key` diye adlandırılır). Kotlin bir hatanın
  `SecretStoreError` değerini değil metnini okur (`exceptionOrNull()`).
- Başsız çalışmada (sınamalar) sistem deposu yoktur: sınama bir `MemorySecretBackend` koyar.

## Titreşim

Yalnızca bir Android telefonda hissedildi (motoru hazır ilkelleri değil dalga biçimlerini çalan Xiaomi 14 Ultra): başka
yerlerde desenlerin her platformun biçimine çevrilmesi sınanıyor, nasıl hissedildiği değil.

- Süren bir titreşimin keskinliğini yalnızca zarf etkileri olan Android 16 donanımı denetler; başka yerlerde keskinlik
  yalnız vuruşları değiştirir (hangi hazır vuruş, ne uzunlukta bir darbe). O donanımda da aralıksız titreşen bir
  yineleme ve oynatıcısı çalarken değiştirilen bir titreşim keskinliğe uymaz.
- Android: `android.permission.VIBRATE` iznini kütüphanenin modülü bildirir, uygulamanın bildirim dosyasına katılır;
  onu birleşik bildirim dosyasından çıkaran bir uygulamada hiçbir şey çalmaz (günlük ve
  `capabilities().isPermissionMissing` bunu söyler).
- Android bunları dokunma geri bildirimi olarak çalar: ayar kapalıyken ya da pil tasarrufunda hiçbir şey hissedilmez,
  `start()` da bunu her zaman bilemez. Değişen güç, desenin kalanını baştan başlatır; en çok 50 ms'de bir.
- Güç denetimi olmayan motorlar ve web yalnızca açıp kapar: güç, motorun açık kaldığı sürenin payıdır.
- Web'de Vibration API yalnızca Android'deki Chromium'da var; Safari ve Firefox'ta yok. Motoru olmayan bir tablet
  telefondan ayırt edilemez.
- macOS yalnızca hazır etkileri verir: izleme dörtgeninin kendi gücüyle, parmak Force Touch'lı bir izleme dörtgeninin
  üstündeyken; böyle bir dörtgenin olup olmadığı sorulamaz.
- Linux: feedbackd aracılığıyla (Phosh ya da Plasma Mobile telefonlar); gerçeğiyle hiç çalıştırılmadı. Masaüstünde yok.
- Windows: yok. `VibrationDevice` telefonlar içindir; bilgisayarların titreşimli dokunmatik yüzeylerine ulaşmaz.

## Ses çıkışı (AudioTrack)

PulseAudio'nun boş çıkışında ve sürekli tümleştirme makinelerinin çıkışlarında duyuldu (Windows ve macOS makinelerinde
çıkış olmayabilir: sınama bunu söyler ve geçer); 2026-12-25'te gerçek aygıtlarda da denendi: bir telefon (aygıt
sınaması ve AAudio'dan temiz duyulan bir ton), bir Linux dizüstünün hoparlörü (PipeWire'ın pulse sunucusundan temiz
duyulan bir ton) ve bir Windows 11 bilgisayar (aynı ton, WASAPI'den). (aşama 20) Bir Android öykünücüsünde, sürekli
tümleştirmenin öykünücü işinde (`cargo xtask android audio-check`): aygıt sınaması AAudio'da (geri çağrısı kareleri
aygıtın hızında çeker), öykünücünün ses kartı makinede bir WAV dosyasına kaydedilir ve sınamanın 440 Hz'lik tonu onda
bulunur — yerelde API 36 öykünücüsünde denendi; sürekli tümleştirmenin (API 34) öykünücü işi onu çalıştırır.

- Yalnızca `MODE_STREAM` vardır: `MODE_STATIC` (bir kez yüklenen bütün bir ses), `ByteBuffer` ile yazma, işaretler,
  dönemsel konumlar, döngü noktaları ve `setPlaybackRate` yoktur. Doğrusal PCM dışındaki kodlamalar (AC-3, Opus, …)
  geri çevrilir.
- İkiden çok kanal ikiye karıştırılır; macOS her zaman iki kanal açar (tek kanal ikisinde de çalar).
- Linux'ta PulseAudio'nun kütüphanesi gerekir (`libpulse.so.0`; PipeWire'ın pulse sunucusu yeter): yoksa `build()`
  `NoOutput` ile başarısız olur. `KOMPOZ_AUDIO_SINK` varsayılandan başka bir çıkışı adlandırır.
- Akışın adı ve rolü PulseAudio'ya, PipeWire'a ve Windows'un oturumuna ulaşır; macOS ikisini de göstermez, Android'de
  ve web'de ad yoktur. AAudio kullanım ve içerik türünü alır; Windows onları kendi az sayıdaki akış türüne eşler.
- `getPlaybackHeadPosition` çıkışa verilen kareleri sayar, `getTimestamp` platformun bildirdiği çıkış gecikmesini
  çıkarır: bunun duyulana ne kadar yakın olduğu aygıta bağlıdır.
- Web'de `WRITE_BLOCKING` bekleyemez (sayfanın tek iş parçacığı vardır): `WRITE_NON_BLOCKING` gibi sığanı alır.
  Tarayıcı bir `AudioContext`'i ancak kullanıcı sayfaya dokunduktan sonra başlatabilir.
- Ses düzeyi (`setVolume`) örneklere uygulanır; sistemin akış ses düzeyi kullanıcınındır.
- (aşama 21) Çıkış aygıtları: özel bir PipeWire'da (boş sink'ler, sınamanın kendi sunucusu: listelendi, eklenen,
  kaldırılan ve varsayılan yapılan bir sink duyuldu, bir iz seçilen sink'e taşındı, grafik 96 kHz'lik bir akışın
  hızına geçti), Windows'un listesi Wine altında (uç noktaları aynı özel sunucu üzerinden) ve `FakeAudioDevices` ile
  sınandı; macOS'un, Android'in ve web'in aygıt kodu derlendi, henüz gerçek bir aygıtta çalıştırılmadı; gerçek bir USB
  DAC'ta henüz yüksek çözünürlüklü ya da bit-perfect çıkış duyulmadı.
- Her özellik nerede (`AudioManager.supports`): liste, aygıt seçimi ve değişiklikler bir ses sunucusunun ya da
  tarayıcının sunduğu her yerde (Linux'ta libpulse ve bir sunucu, web'de `mediaDevices` gerekir); aygıt hızının akışın
  hızını izlemesi PipeWire'da (`default.clock.allowed-rates` içinde), Windows'ta (özel kip), macOS'ta (nominal hız) ve
  Android 14'te (karıştırıcı özellikleri); bit-perfect yalnızca Windows'ta (özel kip), macOS'ta (hog kipi ve tamsayı
  fiziksel biçim) ve Android 14'te bit-perfect bir karıştırıcı özelliği listeleyen bir aygıta (USB). PulseAudio ve
  PipeWire'ın pulse sunucusu her zaman kayan noktalı karıştırır: Linux'ta özel ya da bit-perfect akış yoktur
  (PipeWire'ın kendi özel düğümlerine libpulse üzerinden ulaşılmaz).
- Bit-perfect, ses düzeyi 1'de ve hiçbir etki olmadan akışın kendi örnekleri demektir: 16 ya da 24 bitlik bir
  dosyanın örnekleri KompozR'ın kayan noktalı işlemesinden tam geçer; 32 bitlik tamsayı dosyalar en alt 8 bitlerini
  yitirir. Bir izin ses düzeyi, bir oynatıcının ekolayzırı, ses yüksekliği ya da 1'den başka hızı örnekleri değiştirir.
- Windows: özel bir akış uç noktayı tutar (başka bir uygulamanın sesi bekler; uç noktayı başka bir uygulama tutuyorsa
  akış paylaşımlı olana döner); Media Foundation'ın oynatıcısı aygıt seçemez (`isAudioDeviceRouted` false: sesi
  varsayılanda kalır; Media Foundation'ın çalmadıklarını çalan KompozR'ın kendi motoru seçebilir).
- macOS: ayarlanan nominal hız iz çalarken aygıtı her uygulama için değiştirir (iz kapanınca geri verilir); hog kipi
  bu arada başka uygulamaların sesini aygıttan uzak tutar.
- Android: varsayılan medya yoludur (`getAudioDevicesForAttributes`, Android 13; öncesinde Android'in yönlendirme
  sırası tahmin edilir: Bluetooth, USB, kablolu, HDMI, hoparlör); karıştırıcı özellikleri Android 14 ister (öncesinde
  `supports` false), akışa bırakılan bir hız her iz açılırken ayarlanır. Uygulamanın Gradle projesi `:kompoz-audio`'yu
  içerir (`cargo xtask new --android`'in yazdığı).
- Web: bir AudioContext'te `setSinkId` Chromium'undur (Chrome, Edge 110 ve sonrası), bir medya öğesinde Chromium'un ve
  Firefox'un (116 ve sonrası); Safari'de ikisi de yoktur (ses varsayılanda kalır). Aygıt adları sayfa onları görebilene
  dek boştur (bir mikrofon izni ya da Firefox'un seçicisi `selectAudioOutput`: `OutputPicker`). Aygıtın türü adından
  tahmin edilir. Yüksek çözünürlüklü, özel ya da bit-perfect çıkış yoktur.
- Aygıt türleri Android'inkilerdir; bir masaüstü daha az tür adlandırır (sistemin mikrofonu olduğunu söylemediği bir
  USB kulaklık `TYPE_USB_DEVICE`'tır, bir DisplayPort çıkışı `TYPE_HDMI`'dır). Giriş aygıtları listelenmez
  (`GET_DEVICES_INPUTS` hiçbir şey vermez).

## QR kodları ve kamera

Kodlayıcı ve çözücü ISO 18004'ün örneğiyle, her sürüm ve düzeyle ve çizilmiş resimlerle (döndürülmüş, perspektif
altında, aynalanmış, koyu üstünde açık, ortasında bir logo olan) sınanıyor; kamera katmanı ve `QrScanner`'ın izin akışı
testlerin kendi kamerasıyla. Hiçbir platformun kamera kodu bu sürümden önce gerçek bir kamerayla çalıştırılmadı (ilki
Android telefon).

- Çözücü QR kodlarını okur, Micro QR kodlarını okumaz; rMQR, yapılandırılmış eklemenin parçaları (her biri tek başına
  okunur) ve FNC1'in GS1 anlamı (metin olarak okunur) yoktur. Kanji bölümleri çözülmez, bayt olarak verilir (Shift
  JIS).
- Bir kod karede modül başına yaklaşık 3 piksel ister (sınanan en azı; sürüm 10 bir kod: 200 piksel kadar
  genişlik); bulanıklık ve parlama yerel eşiklerin izin verdiği kadar okunur, ML Kit'in yaptığı bulanıklık gidermesi
  yoktur.
- `QrScanner` arayüz iş parçacığının dışında bir seferde bir kare okur: arada gelen kareler gösterilir, okunmaz. Bir
  karedeki ilk kodu bildirir (`decodeQrCodes` hepsini verir).
- Kameralar: uygulama başına bir seferde bir tane; fener, yakınlaştırma, odak ya da pozlama denetimi yoktur; karelerin
  boyutu kameranın 1280 × 720'ye en yakın olanıdır.
- Android: `android.permission.CAMERA` iznini kütüphanenin modülü bildirir, uygulamanın bildirim dosyasına katılır
  (bir kamera başlamadan önce çalışırken sorulur); iznin gerekçesi, ilk "hayır"dan sonra QR tarayıcısının kendi
  metnidir (Android'in `shouldShowRequestPermissionRationale`'ı).
- macOS: Info.plist'inde `NSCameraUsageDescription` olmayan bir uygulama paketi kamera alamaz (sormak uygulamayı
  kapatırdı); uçbirimden çalıştırılan bir programa izni uçbirim verir.
- Linux: YUYV ya da Motion JPEG veren V4L2 aygıtları (her UVC web kamerası); PipeWire kamera portalı kullanılmaz, bu
  yüzden bir Flatpak `--device=all` ister (aşama 20: `kompoz package linux`'un Flatpak'ı, uygulamada `camera`
  kütüphanesi varsa bunu ister: yalnızca kamerayı değil, her aygıtı). İzin aygıt dosyasınındır: sorulmaz;
  `DeniedPermanently` kullanıcının `video` grubunda (ya da oturum yerinin ACL'sinde) olmadığı anlamına gelir.
- Windows: Media Foundation kaynakları; reddeden gizlilik ayarı `DeniedPermanently` olarak görünür, sayfası QR
  tarayıcısının düğmesiyle açılır.
- Web ve ekransız çalışma: kamera yok (`LocalCamera.current.isAvailable()` yanlıştır; QR tarayıcısı bunu söyler).

## Panoyu izlemek ve tek örnek

- Pano değişiklikleri her platformun bildirme yoluna bağlıdır, ama her platform bildirmez:
  - ext-data-control ya da wlr-data-control'ü olmayan Wayland birleştiricileri (GNOME'un Mutter'ı) yalnız odaktaki
    istemciye bildirir: `watchSupport()` `WhileFocused` döner; uygulamanın klavye odağı yokken yapılan bir değişiklik,
    odak geri gelince tek bir değişiklik olarak görünür (metin aynıysa hiç görünmez).
  - X11 yalnız CLIPBOARD'u izler, PRIMARY'yi izlemez: KompozR'ın birincil seçim için bir API'si yok.
  - macOS bildirmez: dinleyen varken panonun değişiklik sayacı yarım saniyede bir okunur.
  - Android 10 ve sonrası yalnız öndeki uygulamaya (ya da giriş yöntemine) bildirir: `watchSupport()` `WhileFocused`
    döner; bu arada başka bir uygulamada kopyalanan bir içerik, uygulamanın penceresi odağı geri alınca tek bir
    değişiklik olarak görünür (panodaki içeriğin tanımının zaman damgasından bulunur, Android 8 ve sonrası, içerik
    okunmadan; bu arada boşaltıldıysa hiç görünmez).
  - Web'de olay yok; panoyu bir hareket olmadan okumak kullanıcıya sorar: `Unsupported`.
- (aşama 21) Kesilen dosyalar (`withCut(true)`): Linux GNOME'un ve KDE'nin işaretlerini yazar ve okur, Windows
  Gezgin'in `Preferred DropEffect`'ini; macOS'ta ve Android'de bir sistem işareti yoktur, bu yüzden kesilen dosyalar
  uygulamadan kopyalanmış olarak çıkar (onları taşımak uygulamanın kendi işidir). İşaretler testlerde denetlendi
  (sunulan ve geri okunan girdiler); Windows'unki henüz Gezgin'le denenmedi.
- Pano değişiklikleri testlerde X11'de, Wayland'de (data-control ile ve onsuz) ve başsız çalıştı; Windows'unki ve
  macOS'unki sürekli tümleştirme için derlenir ama henüz bir masaüstünde denenmedi, Android'inki henüz bir telefonda
  denenmedi.
- `watchSupport()` içerik oluşturulurken okunur: platformun geri çağrıları sonradan değişirse onu izlemez.
- Tek örneğin sonraki bir başlatması testlerde Linux'ta (oturum veri yolu, yoksa soyut bir soket) duyuldu; Windows'un
  adlı borusu ile macOS'un soketi, yeniden açılması ve açılan URL'leri yalnız sürekli tümleştirme için derlenir;
  Android'in yeni niyetleri (intent) henüz bir telefonda denenmedi.
- macOS'ta yeniden açılan (Dock simgesi, Finder) ya da URL'lerle açılan bir uygulama, tek örnek istese de istemese de
  hep sonraki bir başlatma olarak bildirilir: sistem bir paketin tek örneğini tutar. Bir uçbirimden birden çok kez
  çalıştırılan bir program yeniden açılan bir paket değildir: yalnız isterse tek örnektir.
- Windows'ta muteks ve boru oturumundur: başka bir kullanıcı, ya da aynı kullanıcı başka bir oturumda, kendi örneğini
  çalıştırır. Sonraki başlatma ilkinin onu işleyip işlemediğini bilemez: boru komut satırını alınca biter.
- X11'de sonraki başlatmanın başlatma kimliği pencereye konur ve `_TIME`'ı isteğin zamanıdır; uygulamalardan gelen
  `_NET_ACTIVE_WINDOW`'u yok sayan pencere yöneticileri pencereyi öne getirmez.
- Web'de yoktur (her sekme kendi uygulamasıdır). Başsız her çalıştırma kendinindir, `KOMPOZ_HEADLESS_SINGLE_INSTANCE` bir
  grup adı vermedikçe: o zaman o grubun başsız çalıştırmaları birbirini bulur (sahiplendikleri ad
  `<uygulama kimliği>.headless.<grup>`'tur, her sistemin kendi yoluyla), ekranda çalışan uygulamayı da başka bir
  grubun çalıştırmalarını da hiç bulmaz. Uygulamanın çizicisi pencere olmasa da başlar; bu yüzden devrin testi bir GPU
  aygıtı ister: sürekli tümleştirme onu Windows'ta ve macOS'ta çalıştırır; Linux'un test işinde aygıt yoktur (orada
  atlanır), test bir Linux masaüstünde çalıştı.

## Bildirimler ve uzun işler

- Hiçbiri henüz gerçek bir Android telefonda, Windows bilgisayarda ya da Mac'te elle denenmedi: Android'inki bir
  öykünücüde denetlendi, Windows'unki GNU hedefinde, macOS'unki çapraz hedefinde derleniyor; Linux'unki KDE Plasma 6'ya
  ve testlerdeki sahte bir sunucuya karşı.
- Linux: `value` ipucunu ilerleme çubuğu olarak çizdiği bilinen yalnızca dunst ve SwayNC'dir; başka yerlerde (KDE
  Plasma, GNOME, mako) yüzde metnin altına yazılır. KDE'nin iş ilerlemesi (JobView) kullanılmaz. Eylemleri olmayan
  bir sunucu (`notify-osd`, kimi küçük sunucular) düğme göstermez. Flatpak'te portalın bildirimleri her masaüstünde
  yeniden uyarmadan güncellenemez ve ilerlemeleri yoktur. Uygulamanın simgesi, bildirimler başlarken `XDG_DATA_HOME` ve
  `XDG_DATA_DIRS`'in bir simge teması klasöründe kimliğiyle aranır (yoksa kurulmamış bir paketin programının yanında);
  uygulama çalışırken kurulursa bir sonraki açılışta görülür. `desktop-entry`'yi ve `image-data`'yı yok sayan bir
  sunucu (kimi küçük sunucular) yalnızca uygulamanın adını ve türünün simgesini gösterir. Bir bildirimin kendi resmi
  (`largeIcon`) veri yolundan sıkıştırılmadan, her yönde en çok 256 piksel olarak geçer.
- Windows: uygulama kapandıktan sonra tıklanan bir bildirim balonu onu yeniden başlatmaz (bunun için uygulamaya kayıtlı
  bir COM etkinleştiricisi gerekir); uygulama çalışırken düğmeler ve tıklamalar ona ulaşır. Paketlenmemiş bir uygulama
  AppUserModelID'sini ilk bildirimde kullanıcının `Software\Classes\AppUserModelId` anahtarına kaydeder (Windows App
  SDK'nın yaptığı gibi); orada kalır. Bir bildirim balonunun düğmeleri değişince yerinde değil, yeniden (açılır pencere
  olmadan) gösterilir. Paketlenmemiş bir uygulamanın oradaki simgesi (`IconUri`'si) uygulamanın simgesidir (kendi
  simgesi, yoksa penceresininki, o da yoksa tepsi simgesininki), önbellek klasöründe bir PNG: bunların hiçbiri olmayan
  bir uygulamanınki Windows'un kendisininkidir. Bildirimlerinin kendi resimleri (`appLogoOverride`) aynı klasörde, her
  resim için bir PNG dosyasıdır ve orada kalır.
- macOS: ilerleme çubuğu yok (Bildirim Merkezi'nde yoktur): yüzde metnin altına yazılır. Bir uygulama paketi dışında
  çalışan bir program bildirimleri `osascript` ile gösterir (Script Editor'ünkü olarak): düğme yok, tıklama geri
  gelmez, güncelleme, kaldırma ve kendi resmi (`largeIcon`) yok, simgesi Script Editor'ünküdür. Bir düğmenin tıklanması
  uygulamayı öne getirmez.
- Android: çerçevenin `Notification.Builder`'ı (AndroidX yok); gruplama, büyük resimler, satır içi yanıtlar, kişiler
  ve mesajlaşma biçemleri sunulmaz. Bir `DataSync` işinin Android 15'te günde altı saati vardır; `ShortService`'in üç
  dakika kadar; sonra işler iptal edilir. Uygulamanın süreci öldürülürse işleri biter (süreçteki iş parçacıklarıdır,
  WorkManager'ın işi değil: hiçbiri sürdürülmez). Küçük simge uygulamanın `dev.kompozr.notification_icon`
  meta-data'sıdır, yoksa bir zil: başlatıcı simgesi alınmaz (durum çubuğu yalnızca saydamlığını çizer, tam renkli bir
  simge beyaz bir kare olurdu).
- Web: düğme yok (bir sayfanın bildirimlerinin yoktur; yalnızca bir service worker'ınkilerin vardır), ilerleme çubuğu
  yok (yüzde metinde; her güncelleme, bildirimin etiketiyle sessizce yeniden gösterilmesidir, en çok saniyede bir),
  kanal yok; Android için Chrome'da hiç yok (yalnızca bir service worker'ınkileri gösterir). Windows'taki Chrome ve Edge bir
  güncellemeyi ekrana çıkarmadan bildirim merkezine koyar: ekrana çıkan bildirim ilk hâlinde kalır, ilerlemeyi bildirim
  merkezi gösterir (web'de ilerleme ekrana çıkan bildirimlerle gösterilmez; bu bilerek böyle). `startForegroundJob`'un uzun bir işi sayfanın iş
  parçacığında çalışır: orada `sleep` hemen döner ve iş tek bir turda sonuna kadar çalışır; bu yüzden bildirimi
  ilerlemesini değil, yalnızca işin bittiği yeri gösterir (bir kez ekrana çıkar, dört saniye sonra kaldırılır).
  İlerlemesi görünecek bir iş `launchForegroundJob`'undur (bir eşyordam: gecikmeleri gerçek zamanlayıcılardır).
  Gizli bir sayfa kare çizmez; eşyordamlarını bir işçinin zamanlayıcısı zamanında uyandırır. Sayfanın Notification
  API'ye verdiği ve gizli bir sayfanın turları başsız denetlenir (`cargo xtask web notifications-check`); Windows'taki
  Edge'in sonra gösterdiği (bildirim merkezinde ilerleyen yüzde, ekrana çıkan bildirimin ilk hâli) elle denetlendi,
  burada değil. Uygulamanın simgesi sayfanın `<link rel="icon">`'udur; yalnızca sitenin kendi simgesini gösteren bir
  tarayıcı (Safari) onu da bir bildirimin kendi resmini de yok sayar.
- Başsız çalışmada ve testlerde: bildirimler gösterilmez, yazılır (her başsız platform başlarken izinli bir
  `RecordingNotifications`); okumak isteyen test kendininkini verir (`set_notifications_backend`).

## Fareyle kaydırma

- `DesktopScrollType` tek eksenli kaydırılanlara ulaşır (`Modifier.scrollable` ve onun üstüne kurulu olanlar: tembel
  listeler ve ızgaralar, `horizontalScroll`/`verticalScroll`, pager'lar, karuseller). `Modifier.scrollable2D`
  Compose for desktop'taki gibi yalnızca tekerleği alır; fare onu `Modifier.draggable2D` ya da kendi
  `pointerInput`'u ile sürükler.
- Tekerleğin dikey dönüşü yatay bir kaydırılanı yalnızca imlecin altında (çevresinde ya da içinde: bir pager'ın
  sayfaları) kayabilen dikey bir kaydırılan yoksa kaydırır: kayan dikey bir sayfada satırlar Shift ile tekerleği,
  yatay tekerleği, dokunmatik yüzeyi ya da sürüklemeyi alır.
- Hiçbir kaydırılanın alamadığı bir tekerlek dönüşü iç içe kaydırma zincirine yumuşak değil, bir anda gider
  (Compose'un tekerleği yalnızca o yöne kayabilen bir kaydırılana gider): kaybolan bir uygulama çubuğu, onsuz sığan
  bir sayfanın üstünde bir çentiklik sıçramayla geri gelir.
- Farenin sürüklediği bir kaydırılanın çevresindeki sürüklenebilir (çekmece, alt sayfa, kaydırıp kapatma, pager),
  kaydırılan dokunma eşiğini beklerken ve farenin gittiği yöne kayabilirken, fare kendi ekseninde o kadar ilerleyene
  dek bekler; çok daha küçük fare eşiği ancak ondan sonra sayılır. Kaydırılan o yöne kayamıyorsa (başındaki bir
  satır başına doğru sürüklenirse) sürüklenebilir sürüklemeyi Compose'daki gibi ilk pikselde alır.
- Metin alanının kendi kaydırması (tek satırlı alanın yana kayması) Compose'unki gibi yalnızca tekerleği alır:
  farenin sürüklemesi metin seçer.
- Linux ve Windows'ta Shift ile tekerlek, farenin dönüşünde yatay bir pay yoksa dikey dönüşü yana çevirir (aşağı
  dönüş sağa gider); macOS ve tarayıcılar bunu kendileri çevirir.

## Çalışma zamanı izinleri ve depolama birimleri

- Hiçbiri henüz gerçek bir telefonda, Windows bilgisayarda ya da Mac'te elle denenmedi: Android'inki öykünücüde
  çalışır, Windows'unki GNU hedefinde, macOS'unki çapraz hedefinde derlenir; Linux'unki bu makinenin bağlama
  tablosundan okunur.
- `MANAGE_EXTERNAL_STORAGE` (tüm dosyalara erişim) Google Play'de yalnızca asıl işi onu gerektiren uygulamalara
  (dosya yöneticileri, yedekleme ve geri yükleme, virüs koruması, belge yöneticileri…) Play Console'da bildirilerek
  verilir; başka uygulamalar reddedilir. Vitrin onu API'yi göstermek için bildirir.
- Android: bir iznin "kalıcı olarak reddedildi" durumu KompozR'ın sistemin söylediğinden çıkardığıdır (hayır denen bir
  istekten sonra gerekçe yok); kullanıcının ayarlarda sıfırladığı bir izin, ancak uygulama sürdürülünce sorulmamış
  okunur. Android 10'da tüm dosyalar sayfası yok: `requestAllFilesAccess` orada depolama izinlerini sorar.
- Masaüstleri ve web: yalnızca kameranın ve bildirimlerin izinleri platformundur (kamera ve bildirim yöneticisi
  üzerinden sorulur: macOS'un AVFoundation'ı ve UNUserNotificationCenter'ı, web'in `getUserMedia`'sı ve Notification
  API'si; kamera ya da bildirim sunucusu yoksa `Unavailable`); öteki her izin (mikrofon, konum, kişiler…) verilmiş
  okunur, sistem (soruyorsa) kullanıldıkça sorar. macOS'un Tam Disk Erişimi TCC veritabanı açılmaya çalışılarak okunur
  (korumalı alandaki bir uygulamaya hayır denir). `openAppSettings` platformda böyle bir sayfa varsa kameranın gizlilik
  ayarlarını açar, yoksa bir şey yapmaz.
- Depolama birimleri: Linux bağlamaları bir kullanıcının hangilerini gördüğüne dair GIO'nun kurallarıyla, UDisks2
  üzerinden de onun bildiği bağlı olmayan sürücüleri ve şifreli birimleri listeler; UDisks2 yoksa (bir kapsayıcı,
  asgari bir sistem) yalnızca bağlamalar listelenir ve hiçbir şey bağlanmaz, ayrılmaz, çıkarılmaz, kilidi açılmaz.
  Linux'ta bir ağ paylaşımı ayrılmaz (UDisks2 yalnızca blok aygıtlarını bağlar). Meşgul bir birimin süreçleri,
  `/proc`'un uygulamaya okuttuğu, kullanıcının süreçleridir (başka bir kullanıcınınkiler adlandırılmaz). Windows harfi
  olan sürücüleri listeler (bir klasöre bağlı birimler listelenmez); bir ağ sürücüsünün boyutları paylaşımınkidir;
  her birimi kendisi bağlar (bağlama yok, BitLocker kilidi açma yok), yalnızca çıkarılabilir sürücüleri ayırır ve
  çıkarır (bir USB sabit diskin ayrılan birimi bir sonraki kullanımda yeniden bağlanır) ve bir sürücüyü meşgul tutan
  süreci, çıkarmanın vetosunun adlandırdığı program dışında söylemez (pid'i söylenmez). macOS: gizli birimler dışarıda
  kalır; şifreli bir APFS biriminin kilidi açılmaz; bağlı olmayan diskler DiskArbitration'dan listelenir ama gelip
  gitmeleri yalnızca NSWorkspace'in bağlamaları söylediği kadar söylenir. Web'de birim yok (`isAvailable` yanlış);
  Android kendi birimlerini kendisi bağlar (orada hiçbir işlem desteklenmez). Windows ve macOS işlemleri burada
  hedefleri için derlenir ama henüz gerçek bir bilgisayarda ya da Mac'te denenmedi.
- Masaüstünde açılır pencereler ve iletişim kutuları penceresinin katmanlarıdır (kendi pencereleri değil): onların
  `LocalWindowInfo`'su pencereninkidir.

## Yayın alıcıları

- Yalnızca uygulama çalışırken çalışma zamanında kaydedilen alıcılar (`registerReceiver`,
  `ContextCompat.registerReceiver`): manifestte bildirilen alıcı, uygulamayı başlatan yayın ve `goAsync()` yok (yanıt,
  `onReceive`'in dönerken bıraktığıdır). Yayın göndermek (`sendBroadcast`, `sendOrderedBroadcast`) yok.
- `onReceive` UI iş parçacığında çalışır: `registerReceiver`'a verilen bir `Handler` ana döngünün olmalıdır
  (`Handler(Looper.getMainLooper())`, var olan tek `Looper`); UI iş parçacığı dışında kaydedilen bir alıcı kaydedilmez.
- Bir sonucun ve bir intent'in ekleri KompozR'ın `Bundle`'ıdır (kaydedilen durumun değerleri): bir tam sayı sığıyorsa
  `Int`, sığmıyorsa `Long` olarak, bir kayan noktalı sayı `Double` olarak (Android'in verdiği bir `Float` ondalık
  değeriyle gelir), bir `Char` `String` olarak geçer; türleri karışık bir liste ve `Bundle` dışındaki bir `Parcelable`
  (bir `Uri` metni olarak gelir) taşınmaz. Bir intent'in `data`'sı metnidir (`dataString`); (aşama 21) türü ve
  bileşeni de okunur (kompoz-intent'in `Intent`'i), klip verisi ve seçicisi okunmaz.
- Masaüstlerinde ve web'de yayın yoktur: kayıt bir şey yapmaz, hiçbir alıcı çağrılmaz. Android'de yalnızca öykünücüde
  denendi (CI'ın yayın denetimi: `am broadcast`'ten sıralı bir yayın, öncelikleri, izinleri ve sonucun ekleri,
  uygulama duraklayınca alıcının gitmesi); henüz gerçek bir telefonda Konrul ile denenmedi.

## HTTP (çekirdek HTTP katmanı)

- (20. aşama) Her platformun istekleri kendi istemcisinden geçer — libcurl (Linux), WinHTTP (Windows), `NSURLSession`
  (macOS), Cronet'in `HttpEngine`'i (Android 14 ya da sistem uzantıları S'nin 7. sürümünden olan daha eski bir Android)
  veya `HttpURLConnection` (öteki Android'ler) — ve üstünde KompozR'ın kendi kuralları: yönlendirmeleri her istemcide bu
  kurallar izler (en çok 20; istek düz HTTP'ye izin vermedikçe yalnızca HTTPS, yönlendirmeler de; köken değişince
  `Authorization`, `Proxy-Authorization` ve `Cookie` bırakılır; bir 303 ile bir POST'un 301'i ya da 302'si GET ile
  izlenir). Görüntü yükleyicisi ve ortam modülleri düz HTTP'ye izin verir (bir görüntünün ya da ortamın URL'si
  uygulamanındır, Coil ve Media3 de öyle alır); Android'de düz HTTP ayrıca uygulamanın açık metin iznini ister, o yoksa
  istek güvensiz diye başarısız olur.
- Hiçbir istemci çerez tutmaz (çerezler kompoz-http'nindir). Android'de `HttpURLConnection`, uygulamanın bütün süreç
  için kurduğu bir çerez işleyicisini (`CookieHandler.setDefault`) kullanır: bu uygulamanın seçimidir ve o zaman
  geçerlidir.
- İstek kendisi bir kodlama istemediyse gövde çözülür (gzip ve deflate; `HttpEngine`'de Brotli de); uzunluğu o zaman
  bilinmez. `NSURLSession` ve `HttpEngine` istek ne isterse istesin bildiklerini çözer. WinHTTP Windows 8.1'den
  itibaren çözer, Windows 10 1607'den itibaren HTTP/2 konuşur.
- `HttpURLConnection`'da PATCH ve uygulamanın kendi yöntemleri (`PROPFIND`…) yoktur: böyle bir istek hiçbir şey
  gönderilmeden başarısız olur (`platformHttpFeatures()` hangi istemcinin olduğunu söyler); HTTP/2 de yoktur.
- `HttpEngine`'in bir isteğe ait süre sınırları yoktur: onları KompozR tutar (bağlanma süresi içinde yanıt yoksa,
  soket süresi içinde hiçbir şey gelmezse); yükleme ilerlemesi ona verilen baytları sayar.
- macOS: bir yanıtın başlıkları `NSURLSession`'ın sözlüğüdür (yinelenen bir başlık bir kez gelir, değerleri virgülle
  birleşir; `Set-Cookie`'lar yeniden çerezlerine ayrılır), sürümü ne konuşulmuş olursa olsun HTTP/1.1 diye
  söylenir, bağlanma süresi de o süre içinde yanıt ve yükleme ilerlemesi olmaması diye ölçülür (oturumun yalnızca bağlantıya ait bir süre sınırı yoktur). Durum
  satırının açıklaması verilmez (Ktor'un Darwin motorunda olduğu gibi kodun standart açıklaması geçer); soket süresi
  içinde hiçbir şey yanıtlamayan bir sunucu, bağlanılmış olsun olmasın, o süreyle başarısız olur. Bir sunucu
  gövdenin türünü kesin söylemediğinde (`Content-Type` yoksa ya da sistemin kokladığı bir türse) `NSURLSession`, bir
  tarayıcının yaptığı gibi türü anlamak için başlığı ve ilk 512 baytı tutar: yavaş bir akışın ilk baytları geç gelir.
  Oturum bir gövdenin ne kadarını gönderdiğini yalnızca arada bir söyler: yükleme ilerlemesi yanıtın başlığı gelince
  gövdenin tamamında biter (tamamı verilmişse ve durum 400'ün altındaysa; bir reddin ilerlemesi oturumun kendi
  sayısıdır).
- Uygulamadan akıtılan bir gövde yeniden gönderilemez: böyle bir isteğin 307 ya da 308 yönlendirmesi başarısız olur.
- Linux'ta (libcurl) ve Wine altında (WinHTTP) denendi; Windows CI'da; macOS yalnızca derlendi (sınamalarını CI
  çalıştırır); Android'in iki istemcisi henüz bir telefonda denenmedi.

## WebSocket'ler (çekirdeğin `ws_connect`'i)

- (20. aşama) Her platformun WebSocket'i kendi istemcisinindir: sistemin libcurl'ünde varsa libcurl'ün WebSocket API'si
  (7.86'dan itibaren, onunla derlenmişse), yoksa libcurl'ün ham bağlantısı üstünde KompozR'ın kendi çerçevelemesi
  (vekil sunucusunun tüneli ve TLS'si onun); WinHTTP'nin WebSocket'i (Windows); `NSURLSessionWebSocketTask` (macOS);
  Android'de sistemin `SSLSocket`'i üstünde KompozR'ın kendi çerçevelemesi (`ProxySelector`'ın verdiği vekil: bir HTTP
  vekilinin `CONNECT` tüneli ya da SOCKS; uygulamanın ağ güvenliği yapılandırmasının güveni; bir `ws://` yalnızca o
  yapılandırma açık metne izin veriyorsa).
- İstek `ws://`'ye izin vermedikçe yalnızca `wss://`. Hiçbir yönlendirme izlenmez. Uzantı önerilmez (`permessage-deflate`
  yok), ama macOS'ta `NSURLSessionWebSocketTask` kendininkini önerir ve sunucu kabul ederse onu kendisi yürütür;
  sunucunun seçtiği alt protokol isteğin önerdiklerinden biri olmalıdır.
- Bir ileti bütün olarak alınır (parçaları birleşir; hiçbiri isteğin sınırından büyük olamaz) ve bütün olarak, tek
  çerçeve halinde gönderilir.
- Ping'ler: bir ping aralığı verilmişse KompozR onları gönderir, pong yanıtı pong süresi içinde gelmezse (verilmemişse
  15 sn) bağlantıyı düşürür. WinHTTP o aralıkta kendi canlı tutma ping'lerini gönderir (en az 15 sn), pong süresi
  yoktur.
- Windows: WinHTTP sunucunun çerçevelerini kendisi denetler (bir metnin UTF-8'i de); onları bozan bir sunucu bağlantıyı
  `WsError::Protocol` ile düşürür, hâlâ gidebiliyorsa kapatma çerçevesi bir protokol hatasınınkidir (1002).
- macOS: 101'in başlıkları `NSURLSession`'ın sözlüğüdür (bir HTTP yanıtınınki gibi); protokolü bozan bir sunucu,
  bağlantı koptu diye söylenir (oturum neyi bozduğunu söylemez). Uygulamanın kapatması, bağlantıyı kapatma çerçevesi
  giderken bitirir (`cancelWithCloseCode:reason:` görevi bitirir), sunucunun yanıtı geldiğinde değil.
- Wine'ın WinHTTP'si (Windows'unki değil): bir iletinin parçaları arasındaki bir ping ya da yüklü bir ping bağlantıyı
  düşürür, pong'ları boştur, yükseltmenin yanıtı da çağıran iş parçacığında beklenir (bu sırada iptal yok; süre sınırı
  soketin kendisininki); sınamalar Wine altında bunların çevresinden dolaşır.
- Linux'ta (libcurl'ün WebSocket API'si ve ham bağlantı) ve Wine altında (WinHTTP) denendi; Windows CI'da; macOS
  yalnızca derlendi (sınamalarını CI çalıştırır); Android yalnızca derlendi, henüz bir telefonda denenmedi.

## HTTP istemcisi (kompoz-http)

- (aşama 20) Ktor'un istemci API'si: istekleri yerelde çekirdek HTTP katmanından (yukarıda), web'de `fetch`'ten
  geçer; o katmanın sınırları onun da sınırlarıdır (Android'de `HttpEngine` olmadan PATCH ve uygulamanın kendi
  yöntemi yoktur: Ktor'un `UnsupportedOperationException`'ı). İstemci `allowInsecureHttp` demedikçe yalnızca HTTPS
  (Ktor'da böyle bir anahtar yoktur: motorları http'ye izin verir).
- Ktor'un motorları (CIO, OkHttp, Darwin, Java) yoktur: platformunki, web'inki ve `MockEngine`; uygulamanın kendi
  motoru `HttpClientEngine`'i uygular. HTTP/2 sunucu itmesi, `HttpCache`, `Resources` (türlü URL'ler) ve
  `onDownload`/`onUpload` dışında `BodyProgress` yoktur.
- Web: bir yükleme gövdenin tamamıdır (`fetch` her tarayıcıda yüklemeyi akıtmaz): `onUpload` bir kez, sonda
  söylenir. CORS ve çerezler tarayıcınındır: `HttpCookies` bir yanıtın `Set-Cookie`'sini okuyamaz (tarayıcı onu
  gizler) ve deposundakini yalnızca tarayıcının bir betiğin o başlığı koymasına izin verdiği yerde gönderir; bir istek
  tarayıcının kendi çerezlerini `credentials` ile taşır (istemci `include` demedikçe `same-origin`).
- Çerezlerin (RFC 6265) genel sonek listesi yoktur, Ktor'un depolarında da yoktur: tek etiketli bir `Domain` (`com`)
  isteğin sunucusu değilse reddedilir, ama bir kayıt kuruluşunun birden çok etiketli soneki (`co.uk`) öyle bilinmez.
  Bir çerezin `SameSite`'ı saklanır, uygulanmaz (bir istemci siteler arası istek yapmaz). `PersistentCookiesStorage`
  şemsiye crate'in `datastore`'unu ister (kompoz-http'nin `persistent-cookies` özelliği); oturum çerezleri bellekte
  kalır.
- Web'de WebSocket'ler: alt protokoller dışında istek başlığı yoktur (tarayıcının `WebSocket`'i almaz), ping'ler
  tarayıcınındır (görünmez, `pingIntervalMillis` kullanılmaz), yalnızca 1000 ve 3000–4999 kapanış kodları, geri
  basınç yoktur (tarayıcı gönderileni biriktirir). macOS'unki dışında hiçbir istemci `permessage-deflate` önermez (çekirdeğin
  sınırı).
- Sunucunun gönderdiği olaylar: `HttpTimeout`'tan akışa yalnızca bağlanma süresi uygulanır (bir istek ya da soket
  süresi sessiz bir akışı bitirirdi); `maxReconnectionAttempts` art arda yeniden bağlanmaları sayar, sayı alınan her
  olayda yeniden başlar.
- `MockEngine`'e karşı ve Linux'ta platformun motoru testlerin 127.0.0.1'deki kendi sunucusuna karşı denendi
  (libcurl'ün WebSocket API'si ve ham bağlantısı da); öbür platformların motorları çekirdek katmanınındır (yukarıda),
  testleri CI'ınki; web'in motoru ve Android'inki henüz bir tarayıcıda ya da bir telefonda denenmedi.

## Uygulama güncellemeleri (kompoz-updater)

- (aşama 20) Bir uygulama kendini yalnızca GitHub sürümlerinden günceller (başka sunucu, GitHub belirteci yok: bir
  adres için saatte 60 denetim; son ETag'e gelen 304 sayılmaz). Çalışırken denetler, arka planda asla; bir mağazanın
  kopyası (Google Play, F-Droid, bir MSIX) mağazasınındır: mağaza sürümü `updater` özelliği olmadan derlenir (Google
  Play `REQUEST_INSTALL_PACKAGES`'ı kısıtlar, F-Droid kendi kendini güncellemeyi yasaklar).
- Her seferinde dosyanın tamamı indirilir: AppImage için henüz zsync farkı yok (`.zsync`'i AppImageUpdate ve
  benzerleri için sürümdedir), iptalden sonra kaldığı yerden süren indirme yok. Bir sürüm yalnızca derlendiği anahtara
  güvenir: yeni bir anahtar, eskisiyle imzalanmış bir sürümle gelir.
- Sürümde, kurulumun türü ve mimarisi için dosya paketleyicinin adlarıyla bulunmalıdır: KompozR'ın kendi yayın iş
  akışı `.pkg.tar.zst` eklemez (koşucusunda makepkg yok), bu yüzden böyle bir sürümün pacman kopyası sürüm sayfasını
  alır.
- Linux: deb, rpm, pacman ve kullanıcının yazamadığı bir önekteki tar pkexec'ten geçer (polkit'in kendi genel istemi;
  kimlik doğrulama aracısı yoksa sürüm sayfası). Bir paketten (uzak deposu olmadan) kurulmuş Flatpak yazılım
  merkezine devredilir: kart bunu söyler ve durum uygulama kapanana dek orada kalır. Uzak deposu olan bir Flatpak
  portal üzerinden güncellenir ve `Spawn` ile yeniden başlar.
- Windows: eski sürümün yeni sürümde olmayan bir dosyası klasörde kalır; yükseltme isteyen bir klasör, değiştirme
  için UAC'ye bir kez sorar. macOS: yeri değiştirilmiş (indirilmiş bir disk görüntüsünden ya da karantinadan çalışan)
  bir uygulama ve kullanıcının yazamadığı bir klasördeki uygulama sürüm sayfasını alır; yeni paket, çalışan gibi
  imzalanmış olmalıdır (aynı ekip ya da ikisi de ad hoc).
- Yeniden başlatmalar uygulamanındır (`restart()`): masaüstünde bir kurulumdan sonra o zamana dek çalışan kopya
  eskisidir; olağan bir çıkış da olur. Web'de güncelleyici yoktur (`isSupported` false, kart bir şey göstermez).
- Kartın metinleri yalnızca İngilizce ve Türkçedir (öbür diller İngilizceye düşer).
- Linux'ta (kurulumların komut satırları sahte `pkexec`/paket yöneticileriyle, AppImage ve tar değişimleri, bir test
  veri yolunda Flatpak portalı) denendi; Windows ve macOS kurulumlarının testleri CI'da; henüz elle denenmedi: bir
  telefonda APK güncellemesi, gerçek bir polkit istemi, bir Windows PC'de UAC, bir test uzak deposundan Flatpak,
  baştan sona imzalı bir sürüm.

## JSON

- kotlinx.serialization.json'ın öğe API'si ve bir Rust uygulamasının kendi türleri için türlü serileştirmesi
  (`#[derive(Serializable)]`, `Json.encodeToString(value)`, `Json.decodeFromString<T>(text)`:
  [türlü JSON başvurusu](reference/tr/json-serialization.md)). Olmayanlar: `SerializersModule` (bağlamsal
  serileştiriciler, açık çok biçimlilik: çok biçimlilik mühürlü bir enum'dur, varsayılanı `#[default_deserializer]`),
  `JsonTransformingSerializer`, `JsonContentPolymorphicSerializer`, JSON'dan başka biçimler, demetler. `Json { … }`
  içinde `prettyPrint`, `prettyPrintIndent`, `allowSpecialFloatingPointValues`,
  `encodeDefaults`, `explicitNulls`, `ignoreUnknownKeys`, `classDiscriminator`, `coerceInputValues`,
  `useAlternativeNames` ve `decodeEnumsCaseInsensitive` var; `isLenient`, `allowComments`, `allowTrailingComma`,
  `allowStructuredMapKeys`, `useArrayPolymorphism`, `classDiscriminatorMode` ve adlandırma stratejileri (yerine bir
  türün `#[serial_names]`'i) yok; `JsonUnquotedLiteral` ve akışların `decodeFromStream` / `encodeToStream`'i de yok.
- Kotlin sözdiziminin `@Serializable` sınıfları türlü JSON'undur (kılavuzun 14. bölümü), ama şunlardan biri olanlar
  değil: gövdesinde destek alanı olan bir özellik (kotlinx onu yazar; `@Transient` olanı sorun değil), durum tutan bir
  taban sınıf (`sealed class Msg(val id: Int)`, bir `init` bloğu), tür parametreleri (`Page<T>`), kendi
  serileştiricisi olan (`@Serializable(with = …)`) ya da `@Contextual` bir özellik; açık ya da soyut bir sınıf da değil
  (açık çok biçimlilik bir `SerializersModule` ister, kompoz-json'da yok: `Json { serializersModule = … }` içinde bir
  modül, alt sınıfların serileştiricileri seri adlarıyla ve Rust türleriyle, ve bir Kotlin arayüzünün ya da açık
  sınıfının paylaşılan nesnesinin sınıfını orada arayan bir `Serializable`), kendisi de sealed olan bir sealed sınıf
  durumu da değil. `X.serializer()` savedstate'in `Saver`'ıdır: `Json.encodeToString(X.serializer(), x)` ve
  `ListSerializer(…)` türlü yol değildir (somutlaştırılmış `Json.encodeToString(x)` öyledir). Varsayılan bir değer
  yapıcının öteki parametreleri olmadan okunur (`val b: Int = a * 2` derlenmez).
- Bir Rust türünün kayan noktalı sayısı serde_json'ın yazdığı gibi yazılır (`1e+16`, `0.1`), bir Kotlin sözdizimi
  sınıfınınki (`#[kotlin_floats]`) ve bir `Double`'dan yapılan öğeninki Kotlin'in yazdığı gibi (`1.0E16`); olduğu gibi
  kodlanan bir sayı listesi (`Json.encodeToString(listOf(1e16))`) serde_json'ın metnidir. Bir `NaN` reddedilir
  (serde_json `null` yazar).
- Okuma her zaman katı RFC 8259'dur. Bir belge 512 düzey iç içe dizi ve nesne içerebilir; daha derini reddedilir (bir
  `SerializationException`), kotlinx ise yığın bitene kadar sürer. Bir nesnede iki kez geçen bir anahtar ilk yerini
  ve son değerini korur, kotlinx'in eşlemi gibi.
- Çıplak bir `null` ile `put(anahtar, null)` Rust'ta belirsizdir: `JsonNull` yazın (`put(anahtar, JsonNull)`) ya da
  türlü bir null (`null as String?`).
- Bir hatanın iletisi kotlinx'in biçimindedir (`Unexpected JSON token at offset …: … at path: …`), satır ve sütun
  eklenmiştir; sözcükleri her zaman kotlinx'inkiyle birebir aynı değildir.

## Başka bir uygulamanın içerik sağlayıcısı (ContentResolver)

- Yalnızca `ContentResolver.call` (URI ile ve yetkiyle): bir sağlayıcının `query`, `insert`, `update`, `delete`,
  `openInputStream` / `openOutputStream`, `getType`, gözlemcileri (`registerContentObserver`) ve
  `acquireContentProviderClient` yok (bir `content://` URI'sinin baytlarını resim ve varlık yükleyicileri Android'in
  kendi yoluyla okur). Uygulamanın kendi içerik sağlayıcısını bildirmek de yok.
- Çağrının `extras`'ında ve yanıtında geçen, yayınların taşıdığı gibi KompozR'ın `Bundle`'ıdır: bir tam sayı `Int` ya
  da `Long`, bir kayan noktalı sayı `Double` olarak geçer; türleri karışık bir liste taşınmaz, bir yanıtta `Bundle`
  dışındaki bir `Parcelable` (bir `Uri`, bir `PendingIntent`, bir dosya tanımlayıcısı) metni olarak gelir ve bir
  `Binder` dışarıda kalır.
- Çağrı, yapıldığı iş parçacığını sağlayıcı yanıtlayana kadar bekletir; KompozR onu uygulama için UI iş parçacığının
  dışına taşımaz, süre sınırı da koymaz (Android'in binder çağrısı da koymaz). Sağlayıcının `SecurityException` ya da
  `IllegalArgumentException` dışındaki bir istisnası sınıfının kısa adı ve iletisiyle gelir (bir Kotlin
  `catch (e: Exception)` onu yakalar), kendi sınıfı olarak gelmez.
- Masaüstlerinde ve web'de içerik sağlayıcı yoktur: çağrı `UnsupportedOperationException` fırlatır. Oralarda yerel bir
  API bir Unix soketi ya da adlandırılmış bir borudur, Rust'ın standart kütüphanesiyle ulaşılır; KompozR'ın bunlar
  için kendi satır protokolü istemcisi de, `java.net` soketleri için bir Kotlin sözdizimi de yoktur. Testin sahtesiyle
  ve JNI'dan geçen baytların JVM birim testiyle denendi; henüz gerçek bir telefonda Konrul ile denenmedi.

## Akıcı ölçekleme

- Canlı boyutlandırma yalnızca Linux'ta ölçüldü: iç içe bir KWin'de (Wayland ve Xwayland'i, 16 ms arayla 230
  boyutlandırma) her kare pencerenin aldığı boyuttaydı (hiçbiri gerilmedi ya da kesilmedi), istendikten 12–14 ms sonra
  (ortanca). Windows ve macOS derleniyor (çapraz hedefleriyle) ama henüz elle sürüklenmedi; GNOME'un Mutter'ı ve
  `_NET_WM_SYNC_REQUEST`'e uymayan diğer X11 pencere yöneticileri, önceki gibi, eski kareyi bir sonrakine kadar gösterir.
- Pencerenin en küçük boyutu gösterilen ekrandan bulunur: genişliği etiketler tek satırdayken en küçük doğal genişlik,
  yüksekliği en küçük doğal yükseklik; bir kaydırıcının içindeki hiçbir şey (dikey ya da yana, tembel ya da değil, iç
  içe ya da değil) kaydırıcının kaydığı eksenden pay istemez — kayan bir ekran, çevresindekinin izin verdiği kadar
  kısaltılabilir, içeriği kayar (o eksenin karşısında içeriği yine gerekeni ister: dikey bir kaydırıcıdaki geniş bir
  satır genişliğini). Altındaki bir `NavigationSuiteScaffold`, hangi biçimi gösterirse göstersin, gezinmesinin en dar
  biçimine göre yanıt verir (içeriğinin gereksinimi ve çubuğun yeri), böylece en küçük boyut o biçiminkidir. Yükseklik
  pencerenin o anki genişliğinde gerekendir (daha dar bir pencere daha fazlasını isteyebilir, bu da genişlik
  küçüldükçe verilir: pencerenin en küçük yüksekliği sürüklenirken genişliğini izler). En küçük boyut gösterilen ekran
  için bulunur: uygulamanın başka bir ekranı gösterildiğinde, küçük de olsa büyük de, kendininkini bulur.
- En küçük boyut içeriğin bir değişimini o durulduğunda, pencerenin boyutu ne olursa olsun izler (bir ekranın en küçük
  boyutuna büyümüş bir pencere, pencere yöneticisince ya da elle, başka bir ekran daha azını isteyince yine
  küçültülebilir): sorduğu bir düğümün yeniden ölçülmek istemesi (bir animasyon, kayan bir tembel liste, gösterilen
  başka bir ekran) onu 200 ms (kare zamanıyla) sonra yeniden buldurur, saniyede en çok beş kez, asla her karede değil;
  küçültülen bir pencere ise hemen. İçeriğin doğal boyutları o zaman sorulur, her düğümünki bir kez (maliyeti ekranın
  düğüm sayısıyla artar; sürüm derlemesinde henüz ölçülmedi).
- En küçük boyut için içeriğe sorulan doğal boyutlar hiçbir şeyi değiştirmez: bir yerleşimin onlar için ölçerken
  yazdığı (bir sekme satırının konumları, bir kaydırıcının genişliği) hiç uygulanmayan bir anlık görüntüde atılır.
  Ölçümünde başka yan etkileri olan bir yerleşim (başlatılan bir eşyordam, kendi önbelleği) onları gerçek ölçüme
  bırakmalıdır (`MeasureScope.isIntrinsic`); Material 3'ün sekme satırları, kaydırıcıları ve metin alanları böyle
  yapar. Sözcüklerin alt satıra geçebildiği yerde (yerleşimin en küçük boyutu, ondan küçük bir pencerenin kaydırdığı) varsayılan
  bir en küçük boyut (`defaultMinSize`: bir metin alanının 280 dp'si) hiç sayılmaz, çünkü üst yerleşime boyun eğer;
  pencerenin en küçük genişliği onu tutar.
- En küçük boyut, bir içeriğin neye ihtiyacı olduğunu söyledikleri yerde Compose'un doğal boyutlarıdır, fazla
  söyledikleri yerde KompozR'ınkiler: bir sütun çocuklarının genişliğini istedikleri bütün yükseklikle sorar (bir akış
  satırının öğeleri alt satıra geçer), bir resim (bir bitmap, Coil'in resimleri) ölçeklendiği için kendine yer istemez
  (bir simge boyutunu korur), bir metin alanı metni için yer istemez (onu kaydırır), bir yazının sözcükten uzun bir
  parçası (içinde satır kırılabilecek bir yer olmayan 24 karakterden uzunu: bir dosyanın adı, bir bağlantı) istemez
  (Compose'unki gibi sığmadığı yerde içinden kırılır; böyle bir parça taşıyan yazı da bütün tutulan bir etiket
  sayılmaz), bir Vico çizelgesi de istemez
  (genişliğine sığar), bir düğme grubu taşma göstergesininkini, bir çip metin alanı en geniş çipininkini, gerekli bir
  boyut (`requiredWidth`) içeriğininkini ister (yerleşiminde olduğu gibi daha dar bir üst yerleşimden taşar) ve bir "en
  az" sınırı (`widthIn(min = …)`) sözcüklerin alt satıra geçebildiği yerde hiçbir şey istemez. Bir uygulamanın doğal
  boyutlarına ihtiyacından fazlasıyla yanıt veren kendi yerleşimi (sınırsız bir genişliğin hepsini alan biri, kendine
  özgü bir akış) en küçük boyutu büyütür: ondan küçük bir pencere o boyutta yerleşir ve yana kayar.
  Dar bir telefonun sahip olduğundan gerçekten fazlasını isteyen (onay işaretiyle dört bölümlü düğme) de öyle yapar.
- Pencereye ait olan, içerik altında yana ya da aşağı kayarken pencerede kalır: bir `Scaffold`'un çubukları, düğmesi
  ve bildirim çubuğu (snackbar) ile bir `NavigationSuiteScaffold`'un çubuğu ya da rayı ve ana eylemi en çok pencere
  kadar büyük yerleşir ve pencerenin gösterilen kısmına konur (`LocalShownArea`). Böyle yalnızca pencereden büyük
  yerleşimler kayar, kaydırılan içeriğin başladığı yerde başlıyormuş gibi (bir `SmoothScaling` altındaki, başlangıcında
  duran bir iskele); bir uygulamanın başka yerdeki kendi çubukları içerikle birlikte kayar.
- Yeni en küçük boyutunun altındaki yüzen bir pencere ona büyütülür (Wayland, X11, Windows, macOS). Android'de bir
  uygulamanın koyabileceği en küçük pencere boyutu yoktur (oradaki pencere, bölünmüş ekran ve serbest pencere de,
  sistemindir): pencere küçükken içerik kayar. Tarayıcıda da yoktur: tuval sayfayı doldurur, içerik kayar.
- Gezinmenin biçim değişimi yalnızca bir `SmoothScaling`'in içindeki `NavigationSuiteScaffold`'da süzülür; Material 3'ün
  bir uygulamanın kendi `if`'iyle değiştirilen `NavigationBar`, `NavigationRail` ve çekmeceleri bir anda değişir
  (içeriklerinin süzülmesi için değişimi `Modifier.smoothReflow()` ile sarın). `smoothNavigationSuiteType` gezinme
  takımının kendi boyutlarını bilir (64 dp'lik çubuk, 96 dp'lik daraltılmış ve 220 dp'lik genişletilmiş ray);
  etiketleri genişletilmiş bir rayı daha geniş yapabilir.
- `smoothReflow` bir yerleşimin kendi kaymasını pencerenin boyutlanmasından son 50 ms'nin kap boyutlarıyla ayırır:
  ani bir boyutlanmayı 50 ms içinde izleyen bir yerleşim değişikliği boyutlanmanın parçası sayılır, canlandırılmaz.
- `AdaptiveRow`'da ağırlık (`Modifier.weight`) yoktur; `Overflow.Menu` gizlenen öğeleri menünün içinde yeniden oluşturur,
  bu yüzden kendi tuttukları durum (yukarı taşınmamış olan) orada sıfırdan başlar. Menü Material 3'ün `DropdownMenu`,
  `IconButton` ve `MoreVert` simgesini, `LocalStrings`'in "More options" yazısıyla kullanır.

## Masaüstü hizmetleri: izlenen klasörler, kullanıcının klasörleri, gösterilen dosyalar, tam ekran

- İzlenen klasörler: Linux ve Android'de inotify, Windows'ta `ReadDirectoryChangesW`, macOS'ta FSEvents; webde yok
  (`FolderWatchError.Unsupported`). inotify'ın izleme sayısı kullanıcı başınadır (`fs.inotify.max_user_watches`):
  bunu aşan büyük bir ağacın alt klasörlerle izlenmesi `Overflowed` bildirir ve izleyebildiğini izler. İzlenen
  klasörün sınırını aşan bir ad değiştirme silme ya da oluşturma olarak gelir. FSEvents her zaman bütün ağacı izler
  (alt klasörsüz bir izleme gerisini dışarıda bırakır) ve bir yola iki toplu bildirim arasında olanları birleştirir:
  hızla yapılıp silinen bir dosya tek bir olay olarak ya da hiç gelmeyebilir. Ağ paylaşımında Windows hiçbir şey
  bildirmeyebilir. Windows ve macOS izleyicileri yalnızca wine'da ve sürekli tümleştirmede çalıştı.
- Kullanıcının klasörleri: Linux `user-dirs.dirs`'ü kendisi okur (`xdg-user-dirs-update` yazar: adlar kullanıcının
  dilinde); Android'dekiler paylaşılan depolamanın ortak klasörleridir, uygulama onları depolama izinleriyle ya da
  medya deposuyla okur (masaüstü, şablonlar ve ortak klasör yok); macOS'ta şablonlar klasörü yok; webde hiçbiri yok.
- Klasöründe göster: Linux dosya yöneticisine D-Bus'tan sorar (`org.freedesktop.FileManager1`; Dolphin, Nautilus,
  Nemo, Thunar, Caja, PCManFM-Qt'de var), yoksa üst klasörü açar (`xdg-open`); Android ve web bunu yapamaz
  (`ShellError.Unsupported`). Explorer ve Finder elle denenmedi.
- `openUriForResult` bağlantıyı bir şeyin açıp açmadığını söyler: Linux'ta `xdg-open`'ın yanıtı (bir portalın
  seçicisi kendi işidir), webde yalnızca tarayıcının sekmeyi açmaya izin verip vermediği (sayfanın yüklenip
  yüklenmediği değil). Android yereldeki bir dosyayı KompozR'ın `KompozFileProvider`'ıyla açar (açan uygulamaya izin
  verilen bir `content://` adresi).
- (aşama 20) `openApp(packageName)` başka bir uygulamayı paket adıyla yalnızca Android'de açar; masaüstleri ve web
  `OpenAppResult.Unsupported` yanıtını verir (oralarda uygulamaların onları başlatacak paket adları yoktur). Android
  11+'da yalnızca uygulamanın `[package.metadata.kompoz.android.queries]` içinde adlandırdığı paketleri bulur
  (ötekiler `NotFound`), Android'in arka plandan etkinlik başlatma sınırları da geçerlidir (uygulama öndeyken
  çağırın). Telefonda `cargo xtask android open-app-check` ile denetlenir.
- İçerikten tam ekran: masaüstü penceresi ve web (Fullscreen API: tarayıcının istediği gibi bir basıştan; sayfa
  Esc ile kendisi çıkar); Android'de sistem çubukları gizlenir (kaydırınca bir anlığına gelir). Telefon ve Windows
  elle denenmedi. Başsız tam ekran ya da büyütülmüş bir pencere başsız ekranı kaplar (`KOMPOZ_HEADLESS_SCREEN`,
  varsayılanı 1920x1080; panelleri yoktur) ve yeniden serbest kalınca kendi boyutuna döner; orada bunu kendiliğinden
  yapan bir tuş yoktur (F11 masaüstündeki gibi uygulamanındır: bir betiğin `key F11`'i uygulamanın işleyişine ulaşır).

## Niyetler (kompoz-intent)

- (aşama 21) Başka bir uygulamanın etkinliği yalnızca Android'de başlatılır ve çözümlenir: masaüstlerinde ve web'de
  uygulamalar niyetle bilinmez, bu yüzden `startActivity` `StartActivityResult.Unsupported`, `resolveActivity`
  `IntentResolution.None`, `queryIntentActivities` boş bir liste yanıtlar (`isStartActivityAvailable()` orada
  yanlıştır).
- Bir etkinlik sonuç beklenmeden başlatılır: `startActivityForResult` ve Activity Result API'sinin sözleşmeleri
  yoktur; `Intent.createChooser` (birkaç uygulama bir niyeti alıp hiçbiri varsayılan olmadığında sistemin seçicisi
  kendiliğinden gelir), `ClipData`, bir seçici, ek verilerde `Bundle` dışındaki bir `Parcelable` (bir `Uri` metni
  olarak gider) ve onunla bir hizmet başlatmak ya da yayın göndermek de yoktur.
- Her başlatma kendi görevindedir (`openApp` ile `openUri`'nin başlattıkları gibi `FLAG_ACTIVITY_NEW_TASK` eklenir);
  Android'in arka plandan etkinlik başlatma sınırları geçerlidir (uygulama öndeyken başlatın). Verisi olan bir
  `file:` URI'si, okuma izniyle KompozR'ın dosya sağlayıcısının bir `content:` URI'si olarak gider; ek verilerdeki
  dosya URI'leri değiştirilmez.
- Android 11'den bu yana `resolveActivity` ve `queryIntentActivities` yalnızca uygulamanın
  `[package.metadata.kompoz.android.queries]` tablosunun adlandırdığı uygulamaları görür (`intents`, `packages`,
  `providers`; asla `QUERY_ALL_PACKAGES` değil). Sorulan bir niyetin `<data>`'sı tek bir şema, ana makine ve türdür:
  bir niyet süzgecinin yolları ve bağlantı noktaları onun anahtarları değildir.
- Android'in JVM testlerinde (JNI kayıtları) ve bir testin uygulamalarıyla başsız denendi; henüz bir telefonda ya da
  öykünücüde denenmedi (kendine ait bir cihaz denetimi henüz yok).

## Birlikte aç (kompoz-open-with)

- Varsayılan yapmak: bunu yalnızca Linux yazar (kullanıcının `mimeapps.list`'i, GLib'in `set_as_default_for_type`'ı
  gibi). Windows varsayılanlarını korur (UserChoice özeti: bir uygulama yalnızca Ayarlar sayfasını açabilir), Android
  hiçbir uygulamanın başkasınınkini ayarlamasına izin vermez; ikisi de `SetDefault`'u yok sayar. macOS sisteme sorar
  (`setDefaultApplicationAtURL`, macOS 12+), sistem kendi onayını gösterebilir.
- Simgeler: Linux `.desktop` dosyasında ne varsa onu verir, bir simge temasındaki adı (`AppIcon.Named`) ya da bir resim
  dosyası; adı simge temasında aramak uygulamanındır (tema araması planın ayrı bir maddesidir). Windows, macOS ve
  Android piksel verir (Windows kabuğun büyük simgesi, macOS 128 px, Android 192 px).
- Sistemin seçicisinin üst penceresi yoktur: portala üst pencere verilmeden sorulur, Windows'un `SHOpenWithDialog`'u
  sahipsiz açılır, macOS'un açma paneli uygulama kipinde çalışır; uygulamanın penceresine bir sayfa olarak bağlanmaz.
- macOS'un kendi "birlikte aç" penceresi yoktur: seçicisi Uygulamalar klasöründe açılan bir paneldir, seçilen uygulama
  dosyayı açar. Android'in seçicisi (`Intent.createChooser`) gösterildiği anda yanıtlar: kullanıcının bir uygulama
  seçip seçmediği bildirilmez (`chooseAppFor` başarı verir).
- Linux'ta korumalı alanda (Flatpak, Snap): masaüstünün uygulamaları görünmez; `AppsFor`, `OpenWith` ve `SetDefault`
  yoktur, tek şey portalın OpenURI seçicisidir (`ask`, dosya bir tanımlayıcı olarak geçirilir); 3 ya da sonraki
  sürümden bir portal ister.
- Linux bir uygulamayı `Exec` satırından kendisi başlatır (alan kodları, `TryExec`, `Path`, `Terminal` bulunan ilk
  uçbirimle: `xdg-terminal-exec`, `$TERMINAL`, Konsole, GNOME Terminal, Ptyxis, Xfce'ninki, xterm) ya da D-Bus
  üzerinden (`DBusActivatable`); başlangıç bildirimi ya da etkinleştirme belirteci geçirilmez, bu yüzden bir Wayland
  bileşimcisi uygulamanın penceresini öne getirmeyebilir.
- Android: birden çok dosya `ClipData` ile açılır (`ACTION_SEND_MULTIPLE` kullanılmaz: "açmak" `ACTION_VIEW` kalır);
  yalnızca bir dosya alan uygulamalar ilkini alır. Bir uygulama yalnızca manifestinin sorgularının izin verdiği
  uygulamaları görür (kütüphane her türü görüntülemeyi bildirir). Telefonda çalıştırılmadı; Kotlin tarafını yalnızca
  CI derledi.
- Windows, macOS ve Android burada derlendi (çapraz clippy), elle çalıştırılmadı; Linux arka ucu testlerin kendi
  masaüstünde çalıştı (geçici bir klasörün XDG klasörleri, testin kendi D-Bus'ı, testin kendi portalı).
- Web'de bunların hiçbiri yoktur (`isOpenWithAvailable` her özellik için false).

## Paylaşmak (kompoz-share)

- Linux'un masaüstlerinde ortak bir paylaşım sayfası yoktur (KDE'nin Purpose'u ile GNOME'unkiler farklıdır, XDG
  portalında da yoktur); bu yüzden orada `isShareAvailable()` false'tur. Web'de (`navigator.share` bağlanmadı) ve
  ekransız platformda da yoktur.
- Sayfanın yanıtı gösterildiğidir: kullanıcının hangi uygulamayı ya da aygıtı seçtiği, ya da sayfayı kapatıp kapatmadığı
  bildirilmez (Android'in seçicisi uygulamaya bir şey söylemez, Windows'a ve macOS'a sorulmaz).
- Klasörler paylaşılmaz (`ShareError.NotFound`); bir dosya hedefin okuduğu bir kopya olarak gönderilir, asla taşınmaz.
  Android her dosyayı KompozR'ın kendi dosya sağlayıcısının (`${applicationId}.kompozr.files`, kompoz-platform'unki)
  bir URI'si olarak okuma izniyle verir; bir `content://` belgesi olduğu gibi geçer, böylece hedefin aldığı izin o
  belgenin kendi sağlayıcısınınkidir. `ACTION_SEND_MULTIPLE` dosyaların ortak türünü taşır (bir PNG ile bir JPEG için
  `image/*`, ilgisizler için `*/*`).
- Windows: sayfa pencereye aittir (`IDataTransferManagerInterop`, Windows 10 ve sonrası); uygulamanın penceresi yoksa
  etkin pencereninkidir. Dosyalar kendi iş parçacığında bulunan `StorageFile`'lar olarak verilir (en çok 20 sn).
- macOS: seçici, imleç uygulamanın görünümünün üstündeyse imlecin olduğu yerde, yoksa ortasında gösterilir;
  NSSharingServicePicker macOS 13'ten beri SwiftUI'nin ShareLink'i yararına eskimiş sayılır, ama hâlâ çalışır ve
  AppKit'in yoludur.
- Burada yalnızca Rust ile Kotlin arasındaki iletim (JUnit) ve testlerin kendi sayfası çalıştı; Android'in seçicisi,
  Windows'un sayfası ve macOS'un seçicisi derlendi (çapraz clippy, Gradle), elle çalıştırılmadı.

## Dosyaların işlemleri (kompoz-filekit)

- Android'in sağlayıcıları farklıdır: `copyDocument`, `moveDocument` ve `renameDocument`, belge desteklediğini
  söylediğinde (`FLAG_SUPPORTS_COPY`, `_MOVE`, `_RENAME`) ve ikisi aynı sağlayıcıdaysa kullanılır; başka yerde baytlar
  akışla aktarılır ve asıl dosya silinir. Bir sağlayıcının kendi kopyası ya da taşıması ilerleme bildirmez (yalnızca
  bitişini).
- Bir sağlayıcının yeniden adlandırması belgeye istenenden başka bir ad verebilir (uzantıları koruyan bir sağlayıcı):
  geri verilen dosya sağlayıcının söylediğidir.
- Medya tarayıcısına yalnızca yollar bildirilir (`MediaScannerConnection.scanFile`); bir sağlayıcının belgesini duyurmak
  o sağlayıcının işidir. `FileKit.scanFiles` tarayıcıyı en çok 60 sn bekler.
- Gerçek sağlayıcılar ve medya tarayıcısı yalnızca bir aygıtta çalışır; burada testlerin kendi sağlayıcısı ve tarayıcısı
  çalıştı.

## Çöp kutusu (kompoz-trash)

- Linux, Raf'ın dosya yöneticisi gibi freedesktop.org Çöp Kutusu belirtimi 1.0'ı izler: evin diskindeki bir dosya ev
  çöp kutusuna, başka bir diskteki o diskinkine gider (`.Trash` yapışkan bir klasörse ve bağlantı değilse
  `$topdir/.Trash/$uid`, yoksa 0700 kipiyle yapılan `$topdir/.Trash-$uid`); ikisinin de yapılamadığı bir diskin çöp
  kutusu yoktur (`TrashError.NoTrash`), bu arada ayrılmış disklerin çöp kutuları da listelenmez. Korumalı alandaki bir
  uygulama (Flatpak, Snap) Çöp Kutusu portalından geçirilmez: bir Flatpak'in içinde ev çöp kutusu korumalı alanın
  kendisininkidir (`$XDG_DATA_HOME/Trash`, `~/.var/app/<kimlik>/data/Trash`), masaüstü onu göstermez.
- Linux klasörlerin boyutlarını `directorysizes`'ta tutar (bir klasör çöpe atıldığında ve çöp kutusu listelendiğinde
  yazılır); başka bir uygulamanın bu önbellek olmadan çöpe attığı bir klasörün boyutu ilk listelenişinde sayılır.
- Windows: Geri Dönüşüm Kutusu'na sığmayan (ya da kutusu olmayan bir diskteki) bir dosya için kabuk temelli silinsin
  mi diye sorar; "hayır" `TrashError.NoTrash` verir, "evet" siler. Kutunun öğeleri `$I` dosyalarından okunur (özgün yol,
  silinme zamanı, boyut); kabuğun göstermediği bir diskin kutusu listelenmez.
- macOS'ta uygulamalar için "geri koy" yoktur: `Restore` yoktur (`restoreFromTrashTo` bir öğeyi uygulamanın söylediği
  yere taşır), bir öğenin `originalPath`'i bilinmez. Yalnızca evdeki `~/.Trash` listelenir (öteki birimlerin
  `.Trashes`'ı değil) ve onu okumak macOS 10.15 ve sonrasında Tam Disk Erişimi ister (yoksa `trashedItems` sistemin
  sözleriyle başarısız olur).
- Android'de yalnızca medya için bir çöp kutusu vardır (MediaStore, Android 11 ve sonrası; öncesinde yoktur): fotoğraf,
  video ya da ses olmayan bir dosyanın çöp kutusu yoktur (`TrashError.NoTrash`). Her taşıma, geri koyma ve silme
  kullanıcıya sistemin penceresinde sorar (hayır derse `Cancelled`); bir öğe yalnızca kendi yerine geri döner
  (`RestoreTo` yoktur), silinme zamanı sistemin son kullanma zamanından 30 gün eksiğidir.
- Windows, macOS ve Android burada derlendi (çapraz clippy), çalıştırılmadı; Android tarafının Kotlin'ini yalnızca CI
  derledi. Linux arka ucu testlerde geçici evlerde ve kendi topdir çöp kutusuyla ikinci bir diskte (derleme
  klasörününkü) çalıştı, masaüstünün kendi çöp kutusunda hiç çalışmadı.
- Web'de yoktur (`isTrashAvailable` her özellik için false).

## Masaüstünün dosya yöneticisi, uçbirim, duvar kâğıdı, uyanık tutma (kompoz-file-manager-service, kompoz-terminal, kompoz-wallpaper, kompoz-wake-lock)

- Dosya yöneticisi hizmeti: yalnızca Linux (`org.freedesktop.FileManager1` freedesktop masaüstlerinindir; Windows'un
  Gezgin'inin, macOS'un Finder'ının ve Android'in Dosyalar'ının başka bir uygulamanın sunabileceği bir adı yoktur).
  Adı ilk alan uygulama sunar; `replaceExisting` onu yalnızca izin veren bir yöneticiden alır (KDE'nin Dolphin'i ve
  GNOME'un Nautilus'u çalışırken onu tutar). Bir Flatpak adı dışa açamaz (uygulama kimliğinin dışında), bu yüzden
  korumalı alandaki bir uygulama onu çalışırken sunar (kompoz aracının Flatpak'i `--own-name=org.freedesktop.FileManager1`
  ister), onun için başlatılmaz; bir AppImage'ın hizmet dosyası yoktur (veri yolunun başlatacağı sabit bir yol yok).
  Veri yolunun hizmet dosyası uygulamanın paketlerinden gelir (manifest standardında `linux.dbus_services`:
  `kompoz package linux` onu .deb'e, .rpm'e, AUR paketine ve .tar.gz'ye yazar). `ShowItems` çağıranın başlatma
  kimliğini `activationToken` olarak verir; pencereyi onunla öne getirmek uygulamanındır.
- Uçbirim: Linux yalnızca masaüstlerinin seçimlerini tuttuğu yerlere bakar (xdg-terminal-exec, `$TERMINAL`, KDE'nin
  `kdeglobals`'ı, GNOME'un, Cinnamon'ın ve MATE'in `gsettings` ile GSettings'i, COSMIC'in `system_actions`'ı, Xfce'nin
  `helpers.rc`'si, `x-terminal-emulator`), ayarı bir şey söylemiyorsa her masaüstünün kendi uçbirimi; bunların hiçbiri
  olmayan başka bir masaüstü uçbirim bulamaz. Klasör uçbirimin çalışma dizinidir, bilinen uçbirimler için de (Konsole,
  GNOME Terminal, Ptyxis, Console, Xfce'ninki, MATE'inki, Tilix, Terminator, LXTerminal, foot, Alacritty, kitty,
  QTerminal, WezTerm) kendi seçeneği; sunucu olan başka bir uçbirim (pencerelerini çalışan bir süreçte açan) kendi
  klasöründe açılabilir. Korumalı alanda (Flatpak) ana sistemin uçbirimleri görünmez: hiçbiri bulunmaz.
  Windows Terminal `wt.exe` takma adıyla; macOS'ta yalnızca Terminal.app (kullanıcının yeğlediği başka bir uçbirim
  uygulamasına sorulmaz).
- Duvar kâğıdı: tek başına kilit ekranı yalnızca KDE Plasma'da, Windows'ta ve Android'de; GNOME'un, Cinnamon'ın,
  MATE'in, COSMIC'in ve macOS'un kendine ait bir kilit ekranı resmi yoktur (`Both` masaüstününkini ayarlar).
  Plasma'nın masaüstü `plasmashell`'in betikleriyle (her masaüstünün resim eklentisi ayarlanır), kilit ekranı
  `kwriteconfig6`/`kwriteconfig5` ile (`kscreenlockerrc`). Windows'un kilit ekranı: destekleniyorsa
  `UserProfilePersonalizationSettings`, yoksa `LockScreen.SetImageFileAsync`; paketlenmemiş bir uygulama
  reddedilebilir (Windows'un hatası aktarılır) ve Grup İlkesi onu kilitleyebilir. macOS her ekranın masaüstünü ayarlar
  (her biri kendi ölçekleme seçeneklerini korur); o anki dışındaki bir Space kendi resmini korur. Portal (korumalı
  alandaki uygulamalar ve yukarıda adı geçmeyen masaüstleri) kendi önizlemesini gösterip sorabilir; reddedilirse
  `Cancelled`. Android: `SET_WALLPAPER` (olağan izin, kurulumda verilir); bunu yasaklayan bir aygıt ya da iş profili
  `isWallpaperTargetSupported` false'tur.
- Uyanık tutma: Linux uykuyu logind ile engeller (`Inhibit("sleep", …, "block")`; tutulan kilit logind'in dosya
  tanımlayıcısıdır), korumalı alandaki bir uygulama portalın `Inhibit`'i ile (askıya alma); ekranı açık tutmaz,
  boşta kilitlenmeyi de durdurmaz. Windows, bir iş parçacığının olan ve onunla biten `SetThreadExecutionState` yerine
  bir güç isteği kullanır (`PowerSetRequest(PowerRequestSystemRequired)`, nedenini `powercfg /requests` gösterir);
  macOS bir IOKit iddiası (`PreventUserIdleSystemSleep`). Android'in `PARTIAL_WAKE_LOCK`'u `WAKE_LOCK` ister (olağan,
  kurulumda verilir); Doze yine de uygulamanın ağını durdurur, uzun süren bir iş ön plan hizmetinde olmalıdır.
- Windows, macOS ve Android burada derlendi (çapraz clippy), çalıştırılmadı; Android modüllerinin Kotlin tarafını
  yalnızca CI derledi. Linux arka uçları testlerin kendi sahtelerine karşı çalıştı: testin bir D-Bus'ı (logind,
  portal, Plasma'nın kabuğu, dosya yöneticisini çağıran biri, uygulamayı hizmet dosyasıyla başlatan veri yolu),
  testin klasörlerinde `kwriteconfig6` ve `gsettings` (keyfile arka ucu), testin uçbirimleri; asla masaüstünün
  kendisi.
- Webde hiçbiri yoktur (her kullanılabilirlik sorgusu false).

## Son kullanılan dosyalar (kompoz-recent-files)

- Linux: liste `recently-used.xbel`'dir (GNOME'un, KDE'nin, Xfce'nin ve dosya iletişim kutularının okuduğu, GTK'nınki),
  GLib'in yazdığı gibi yazılır (yer imlerinin zamanları mikrosaniye, uygulamaların exec satırları GLib'in tırnakladığı
  gibi), dosyanın özel kilidi altında, bütün olarak yerine taşınır; öbür uygulamaların girdileri, verileri ve
  açıklamaları değiştirilmedikleri yerde bayt bayt korunur. Ayrıştırılamayan ya da 32 MiB'tan büyük bir listenin
  üstüne yazılmaz (`Failed`). En çok 1000 dosya tutulur (en uzun süredir kullanılmayanlar gider); kilidi 30 sn'den uzun tutan
  bir yazar değişikliği başarısız kılar. GTK'nın kendi yazarları kilidi almaz, bu yüzden tam bizimkiyle aynı anda
  onlardan birinin yaptığı bir değişiklik kaybolabilir (onunki ya da bizimki).
- Windows: `SHAddToRecentDocs` neyi tutacağına kendisi karar verir (hiçbir uygulamanın kayıtlı olmadığı türden bir
  dosya atlama listelerinin dışında kalabilir); liste Recent klasörünün `.lnk` kısayollarından okunur, bu yüzden bir
  dosyanın MIME türü adından tahmin edilir, zamanları kısayolunkilerdir, grupları ve uygulamaları yoktur. Bir dosya
  kısayolları silinerek çıkarılır; `clearRecentFiles` bütün listeyi (her uygulamanınkini) temizler, Windows'un burada
  uygulama başına bir listesi yoktur. Atlama listelerinin kendi kategorileri (`ICustomDestinationList`) yazılmaz.
- macOS: liste uygulamanın kendisinindir (`NSDocumentController`'ın "Son Kullanılanı Aç"ı ve Dock menüsü, kullanıcının
  ayarının tuttuğu kadar dosya): öbür uygulamalar ve Finder'ın Son Kullanılanlar'ı onu görmez, ve tek bir dosya
  çıkarılamaz (`isRecentFilesAvailable(Remove)` false'tur), yalnızca hepsi. Zamanlar tutulmaz; MIME türleri
  dosyalardan tahmin edilir.
- Android'in bir sistem listesi yoktur: liste uygulamanın kendisinindir, özel dosyalarında Linux'unki gibi bir XBEL
  dosyası.
- Web'de ve ekransız platformda yoktur.
- Linux'un listesi, kilitlemesi ve başka süreçlerle paylaşılması (aynı anda birkaç yazar) burada testlerin kendi
  listelerinde sınandı, GLib'in `GBookmarkFile`'ına karşı denetlendi; Windows'unki wine altında (yalnızca Recent
  klasörü, Gezgin'in atlama listeleri değil); macOS'unki ve Android'inki derlendi (çapraz clippy), çalıştırılmadı.

## Dosyaların kipleri ve sahipleri (kompoz-file-permissions)

- Windows'ta Unix kipi yoktur: `setMode` ve bir ağacın kip değişikliği salt okunur özniteliğini ayarlar (sahibin yazma
  bitine göre), `permissionsOf` `0o444`/`0o666` verir (bir klasör için `0o111` eklenir); ACL'ler okunmaz ve
  değiştirilmez. Sahip güvenlik tanımlayıcısınınkidir; yalnızca hesap adıyla değiştirilir (`Account.Id`
  `Unsupported`'tır), ve yalnızca geri yükleme ya da sahipliği alma ayrıcalığı olan bir süreçle (yükseltilmiş bir
  yöneticininki); `isPermissionsAvailable(ChangeOwner)` bu sürecin buna sahip olup olmadığını söyler. Windows'ta
  değiştirilecek bir dosya grubu yoktur (`ChangeGroup` false'tur).
- Linux ve macOS: bir dosya başka bir kullanıcıya yalnızca root tarafından verilir; bir gruba, sahibi o gruptaysa
  sahibi tarafından. Adlar sistemin hesap veritabanından aranır (`getpwnam_r` ve benzerleri: NSS, LDAP de) ve süreç
  boyunca tutulur.
- Android: kipler uygulamanın kendi depolamasında ayarlanır (paylaşılan depolamanın FUSE'u onları yok sayar); sahipler
  değiştirilemez.
- Bir ağacın değişikliği bağlantıları izlemez ve kiplerini değiştirmez (Linux'ta yoktur), yalnızca sahiplerini
  (`lchown`); sabit bağlantılar her yol için bir kez değiştirilir. İlerleme, ağacın listesi bilindiğinde girdileri
  sayar; okunamayan bir klasörün kendisi değiştirilir, içindekiler
  görülmez (sayılmaz da).
- Linux'unkiler burada testlerin kendi klasörlerinde sınandı (root'un sahip adları okundu, değiştirilmedi);
  Windows'unkiler wine altında; macOS'unkiler ve Android'inkiler yalnızca derlendi.

## Bağlantılar ve kısayollar (kompoz-file-links)

- Windows simgesel bağlantıları bir yönetici için ya da Geliştirici Modu açıkken yapar (Windows 10 1703 ve sonrası);
  onlarsız `NeedsDeveloperMode`. Yapıp yapamayacağı Geliştirici Modu'nun ayarına ve sürecin ayrıcalığına sorulur,
  sonra geçici klasörde bir kez denenir. Bir bağlantının hedefi verildiği gibi yazılır (göreli bir hedef göreli kalır).
- Junction'lar: yalnızca Windows, yerel bir sürücüdeki bir klasöre, mutlak bir yolla (ağ paylaşımları yok, dosyalar
  yok).
- Kısayollar: `IShellLinkW` ile Windows'un `.lnk` dosyaları; bir hedefin yolu verildiği gibi tutulur (okunurken ortam
  değişkenleri açılmaz). Bir `.lnk` dosyası başka yerde sıradan bir dosyadır: `linkKind` yalnızca adına bakarak
  `Shortcut` der, okumak `Unsupported`'tır. Freedesktop `.desktop` başlatıcıları ve macOS takma adları yapılmaz ya da
  okunmaz.
- Android'in paylaşılan depolaması simgesel bağlantıları tutmaz (FUSE'u onları reddeder); uygulamanın kendi depolaması
  tutar.
- Linux'unkiler burada geçici klasörlerde sınandı; Windows'un bağlantıları, junction'ları ve kısayolları wine altında;
  macOS'unkiler ve Android'inkiler yalnızca derlendi.

## Küçük resimler, simge temaları, ayrıcalıklı yardımcılar, kısayollar, APK'lar, içerik istekleri (kompoz-thumbnails, kompoz-icon-theme, kompoz-privileged, kompoz-shortcuts, kompoz-installer, kompoz-apk, kompoz-content-picker)

- Küçük resimler: yalnızca Linux (freedesktop.org'un önbelleği; Windows'un thumbcache'i ve macOS'un QuickLook
  önbelleği sistemindir ve onlara hiçbir uygulama yazmaz). Bir küçük resim, `Thumb::MTime` (saniye) ve `Thumb::Size`
  değerleri dosyanınkiyle aynı oldukça geçerlidir; `Thumb::Size` taşımayan biri, standardın izin verdiği gibi yalnızca
  zamanına bakılarak alınır. Yalnızca `file://` URI'leri: uzak bir bağlama noktasındaki (gvfs, kio) bir dosya, başka
  bir uygulamanın onun için kullandığı URI ile değil yerel yoluyla aranır. Çıkarılabilir bir diskin paylaşılan küçük
  resimleri (`.sh_thumbnails`) okunur, hiç yazılmaz. Resimler 8 bitlik RGBA PNG olarak (paletsiz, taramasız) kendi
  dosyalarına yazılıp yeniden adlandırılır; aynı küçük resmi aynı anda yazan başka bir uygulama ya bütünüyle kazanır
  ya bütünüyle kaybeder. Küçük resimleri uygulama yapar: KompozR bir küçük resim yapıcısı çalıştırmaz (masaüstünün
  `.thumbnailer` programlarından hiçbirini, bir D-Bus küçük resim hizmetini).
- Simge temaları: adı verilen simgeler yalnızca Linux'ta; tema KDE'nin `kdeglobals`'ından, XSETTINGS'ten (X11),
  masaüstü portalının GNOME ayarından ve GTK'nın `settings.ini`'sinden okunur; bu yüzden temayı başka yerde tutan bir
  masaüstü `hicolor` alır. Değişiklikler izlenerek değil `reloadIconThemes()` ile (ya da bir temanın klasörü
  değişince) görülür. SVG ve XPM simgeler dosya olarak verilir: onları çizmek uygulamanındır (kompoz-ui SVG çizer).
  Windows'un dosya türü simgeleri sistemin resim listesinindir (16, 32, 48 ya da 256 piksel, en yakını); macOS'unkiler
  istenen boyutta çizilir. Linux'ta bir dosyanın kendi simgesi (bir `.exe`'ninki, bir `.desktop` dosyasınınki)
  okunmaz: türününki verilir.
- Ayrıcalıklı yardımcılar: yalnızca polkit ve pkexec olan Linux'ta, bir kum havuzunun dışında. pkexec sistemin
  klasörlerinde (`/usr/bin`, `/bin`, `/usr/local/bin`, `/usr/sbin`) aranır, hiç kullanıcının `PATH`'inde aranmaz.
  Yardımcı temiz bir ortam alır (pkexec'in: `DISPLAY` yok, kullanıcının `HOME`'u yok) ve root olarak çalışır:
  argümanlarıyla yaptığını güvenli kılmak uygulamanındır. 126 (izin yok ya da pencere kapatıldı) ve 127 (kimlik
  doğrulama aracısı yok) çıkış kodları pkexec'inki olarak okunur; bu yüzden bir yardımcı onlarla çıkmamalıdır. polkit
  ilkesini ve yardımcıyı uygulamanın paketleri kurar (`kompoz package linux`: .deb'in ve .rpm'in
  `/usr/libexec/<kimlik>/` klasörü, AUR paketinin `/usr/lib/<kimlik>/` klasörü, .tar.gz'nin `libexec/<kimlik>/`
  klasörü ve `/usr/local` için yapılan, kullanıcısının `/usr/share/polkit-1/actions` içine kopyaladığı ilkesi);
  Flatpak'te ve AppImage'da yoktur (polkit bir AppImage'ın içinden ilke okumaz). Etkileşimli bir denetim kullanıcıyı
  en çok 30 dakika bekler. Testlerin kendi pkexec'ine ve polkit'ine karşı denendi (testin bir betiği ve bir D-Bus'ı),
  hiç sistemin polkit'ine karşı değil; hiçbir masaüstünün aracısı gösterilmedi, hiçbir paketin yardımcısı sistemin
  pkexec'iyle çalıştırılmadı (dosyaları paketlerde denetlenir).
- Bir Flatpak'te son dosyalar, küçük resimler ve ev çöp kutusu korumalı alanın kendisinindir: kütüphaneler
  `$XDG_DATA_HOME` ve `$XDG_CACHE_HOME` değerlerini okur, bir Flatpak onları `~/.var/app/<kimlik>` içine yöneltir; bu
  yüzden masaüstünün listesi, önbelleği ve çöp kutusu görülmez ve değişmez (kompoz aracının Flatpak'inin hiçbir izni
  bunu değiştirmez); KDE'nin simge teması (`kdeglobals`) da korumalı alanın kendi yapılandırmasından okunur (GNOME'unki
  ayarlar portalından gelir).
- Kısayollar: başlatıcının sabitlemeyi desteklediği Android'de (`isRequestPinShortcutSupported`); başlatıcı kendi
  onayını gösterir ve çağrı kullanıcı ekleyince değil, sorulunca döner. Kaldırılan bir kısayol devre dışı bırakılır,
  ana ekrandan alınmaz (Android bunu yalnızca kullanıcıya bırakır). Simgesi verilen PNG'dir (bütünüyle çözülür: küçük
  tutun) ya da uygulamanın kendi simgesi. Linux, XDG Masaüstü klasörüne `<uygulama kimliği>.<id>.desktop` yazar: KDE
  Plasma'nın ve Xfce'nin masaüstleri onu gösterir; GNOME bir Masaüstü klasörünün başlatıcılarını yalnızca bir masaüstü
  simgeleri eklentisiyle gösterir ve o önce kullanıcıdan ona güvenmesini isteyebilir. Windows, Masaüstüne
  `<etiket>.lnk` yazar, kimliği `%APPDATA%\<uygulama kimliği>\kompoz-shortcuts.txt` içinde tutulur; simgesi verilen
  bir `.ico`'dur, yoksa programınki. Bağlantı uygulamaya komut satırının son argümanı (Linux, Windows) ya da bir VIEW
  intent'inin verisi (Android) olarak geçer: onu uygulamanın kendi derin bağlantı işleyişi açar. macOS'ta ve web'de
  yoktur.
- Paket yükleyici: Android 10 ve sonrası (platformun en düşüğü). Kullanıcının onayı olmadan bir kurulum
  (`requireUserAction = false`) yalnızca kayıtlı yükleyicinin kendi uygulamasını güncellemesinde, Android 12 ve
  sonrasında çalışır; başka yerde sistem yine sorar. `REQUEST_INSTALL_PACKAGES` kütüphaneyle gelir: Google Play onu
  asıl amacı bunu gerektiren uygulamalarla sınırlar. Bölünmüş APK'lar ve paketler (`.apks`, `.xapk`) kurulmaz: oturum
  başına bir APK.
- APK dosyaları: PackageManager'ın `getPackageArchiveInfo`'sunun okuduğu kadarı (APK doğrulanmaz: imzası yalnızca
  kurulurken denetlenir). Etiket ve simge APK'nın kendi kaynaklarıdır, aygıtın dilinde.
- İçerik istekleri: yalnızca Android. Seçici kendi sürecinde (`:kompozr_picker`) açılır; bu yüzden durumu uygulamanın
  ana penceresininki değildir (bir DataStore ya da dosyalar paylaşılır; bellek paylaşılmaz). Geri verilen dosyalar
  KompozR'ın dosya sağlayıcısıyla paylaşılır (uygulamanın kendi dosyaları ve okuyabildikleri); uygulamanın kendi belge
  sağlayıcısı (sistemin Dosyalar'ındaki `OPEN_DOCUMENT` için) yapılmaz. Yalnızca `GET_CONTENT` isteyen bir uygulama
  yine ikisini de yanıtlar.
- Android, Windows ve macOS burada derlendi (çapraz clippy) ve Windows masaüstü bağlantıları Wine altında
  çalıştırıldı; Android modüllerinin Kotlin tarafı burada çevrimdışı Gradle ile derlendi, bir aygıtta çalıştırılmadı
  (sabitleme, kurulum, gerçek bir APK'nın okunması ve başka bir uygulamanın isteği CI'ın ya da bir aygıtın işidir).

## Pencere arka planları

`Window(backdrop = …)` KompozR'ın kendisinindir (Compose for Desktop'ta yoktur). `transparent` bir pencere ister;
opak bir pencerenin arka planı bırakılır (bir kez günlüğe yazılır). `LocalWindowBackdrop.current.isBlurred` sistemin
şu an bulanıklaştırıp bulanıklaştırmadığını söyler. (stage 20) Çerçeveli bir pencerenin bulanıklığı içeriğini (istemci
alanını) kaplar, çevresindeki çerçeve sistemindir; çerçevesiz bir pencereninki pencerenin kendi şekli, `cornerRadius`'u
(`WindowFrameStyle`'ınki ya da parametre), gölgesi için ayrılan yer hiçbir zaman değil; büyütülmüş ya da tam ekranken
köşeleri düzdür.

- Wayland: bileşikleyici bulanıklık yeteneğiyle sunuyorsa ext-background-effect-v1 (`set_blur_region`; KWin 6.5 ve
  sonrası), yoksa KDE'nin `org_kde_kwin_blur`'ı (eski KWin); bölge, gölgenin yerinin içinde (pencere geometrisi)
  pencerenin yuvarlak dikdörtgeninin satır satır dikdörtgenleridir (köşeler tam mantıksal piksellerle basamaklanır);
  çerçeveli bir pencereninki (xdg-decoration üzerinden KWin'in sunucu taraflı süslemeleri) bütün yüzeyidir, KWin'in
  çerçevesi onun dışındadır. İkisi de iç içe bir KWin'de gerçek ekran testleriyle denetlenir (protokol trafiğinde
  bölgelerin satırları, ekran görüntülerinde çerçeveli pencerenin yarı saydam içeriği ve bileşikleyicinin çerçevesi). Malzemeyi bileşikleyici seçmez: her malzeme
  bileşikleyicinin tek bulanıklığıdır, gücü kullanıcınındır (KWin'in bulanıklık efektinin ayarları). GNOME'un
  Mutter'ı, Weston ve wlroots bileşikleyicileri (bu yazıldığında) iki protokolü de sunmaz: pencere yalnızca saydam
  kalır. KWin 6.8'de elle denendi (ext-background-effect); KDE'nin kendi protokolü yalnızca onu artık sunmayan
  KWin'in sanal oturumuyla.
- X11: istemci penceresinde KWin'in `_KDE_NET_WM_BLUR_BEHIND_REGION`'ı (gölgenin yerinin içinde yuvarlak bölgesi
  dikdörtgenlerle; çerçeveli bir pencerenin bütün istemci alanı, çerçeve pencere yöneticisinindir); KWin'in bulanıklık
  efekti yüklüyken okunur (efekt özelliği kök pencerede duyurur; KompozR onun gelip gidişini izler). Öteki pencere
  yöneticileri ve bileşikleyiciler (picom'un kendi kuralları dışında) onu yok sayar. KWin'in Xwayland'inde elle
  denendi; çerçevesiz ve çerçeveli bir pencerenin bölgesi (ikincisinin çevresinde `_NET_FRAME_EXTENTS`) X11 ekran
  testleriyle denetlenir.
- Windows 11 22H2 ve sonrası: saydam bir pencerenin DirectComposition içeriğinin arkasında DWM'nin sistem arka planı
  (`DWMWA_SYSTEMBACKDROP_TYPE`: Mica, Acrylic, Mica Alt; `Blur` ve macOS'un malzemeleri en yakınına eşlenir), DWM'nin
  çerçevesi istemci alanına genişletilmiş olarak (onunla ince bir kenarlık ve DWM'nin gölgesi gelir). Çerçeveli bir
  pencere arka planla açıldığında standart başlık çubuğunu, düğmelerini ve boyutlandırma kenarlıklarını korur (malzeme
  başlık çubuğunun altında da sürer, köşeler DWM'nin varsayılanıdır; çerçevesi açılırken seçilir: arka planı sonradan
  verilen bir pencere, her saydam pencere gibi KompozR'ın başlık çubuğunu korur, malzeme onun altında); onda Windows'un
  kendi menü çubuğu gösterilmez (menüleri uygulama çizer); çerçevesiz bir pencerenin köşeleri DWM'nindir (`cornerRadius`'a göre
  yuvarlak, küçük ya da kare: 2 dp'nin altı kare, 6 dp'nin altı küçük), tam yarıçap değil; arka planla açılan bir
  pencerenin DWM'nin gölgesi olur, KompozR `shadow` için yer ayırmaz. Acrylic yalnızca pencere etkinken görünür (DWM etkin olmayanı düz doldurur); saydamlık efektleri kapalıyken ya
  da yüksek karşıtlıkta DWM onu yine düz doldurur (`isBlurred` yanlış). Cam pencerenindir: işaretçi, saydam bir
  pencerenin boş yerlerinden geçtiği gibi ondan geçmez. Windows 10, wine ve katmanlı bir pencere (DirectComposition'ın
  olmadığı yerde): yalnızca saydam. Yalnızca CI'nın Windows'unda (ve özniteliği reddeden wine'da) denendi.
- macOS: uygulamanın görünümünün altında bir NSVisualEffectView (pencerenin arkasıyla karışan, hep etkin tutulan);
  malzemesi arka planınkidir (`Blur` `underWindowBackground`, `Acrylic` `hudWindow`, `Mica` `windowBackground`,
  `MicaAlt` `underPageBackground`), çerçevesiz bir pencerenin köşeleri katmanıyla (`cornerRadius`'uyla) yuvarlanır;
  başlıklı bir pencerenin görünümü içeriğini AppKit'in başlık çubuğunun altında doldurur. Saydamlığı azalt açıkken
  AppKit düz bir renk çizer (`isBlurred` yanlış). Yalnızca CI'nın macOS'unda denendi (çerçevesiz ve başlıklı bir
  pencere). `WindowFrameStyle(resizeBand = false)` KompozR'ın şeridini kaldırır, ama AppKit boyutlandırılabilir bir
  pencereyi kenarlarından yine boyutlandırır.
- Web ve Android: hiçbir şey (pencere, sayfa ya da etkinlik olduğu gibi kalır).

## Pencerenin kendi çerçevesi (Yurt)

`Window(ownFrame = true)`, `WindowTitleBar` ve `LocalWindowFrame` KompozR'ın kendisinindir (Compose for Desktop'ta
yok; en yakını Jewel'in `DecoratedWindow`'u). Çerçeve yalnızca `XDG_CURRENT_DESKTOP` `Yurt` adını taşıdığında ya da
`KOMPOZ_OWN_FRAME=1` onu zorladığında çizilir (`0` kapatır); başka yerde hiçbir şey değişmez. Henüz gerçek bir
compositor'da denenmedi: birim ve başsız testler kararı, şeridin yerleşimini, düğmelerini ve hareketlerini, içeriğin
onun altına yerleştiğini doğrular; `XDG_CURRENT_DESKTOP=Yurt` ile iç içe bir cosmic-comp'ta (ve KDE'nin değişmediği)
elle denenmesi gerekiyor.

- Şeridin kendi zemini yoktur: pencerenin camıdır (arka planı), üstünde çok hafif bir gölge vardır
  (`WindowTitleBarDefaults.LightTint`, siyahın %4'ü; içerik rengi açıksa `DarkTint`, %10'u), içerik onun altından
  başlar. Renkleri, uygulama hiçbir şey yapmadan uygulamanın temasınındır: pencerenin en dıştaki `MaterialTheme`'i
  çerçeveye `onSurface` ve `surface` renklerini bildirir (kompoz-ui'nin `WindowFrameTheme`'i; uygulamanın kendi
  teması da onu çağırabilir), pencerenin ilk karesinden başlayarak; bunları bildiren bir tema yoksa (Material 3
  teması yoksa) şerit sistem temasının renklerini alır (açık ya da koyu, sistemin paleti). Pencerenin kenarındaki
  ince açık çizgiyi compositor değil KompozR çizer, pencerenin şeklinin içine (tek aygıt pikseli kalınlığında). Bir
  betiğin `shot`'u pencerenin kendi piksellerini tutar: şerit orada saydamdır (yalnızca gölgesi, koyu temada siyahın
  %10'u); camın arkasında compositor'ın gösterdiği (bulanıklık, masaüstü) compositor'ındır; bir görüntüleyici onu
  kendi zemininin üstünde gösterir (beyaz üstünde açık gri).
- `singleWindowApplication`'ın `ownFrame` parametresi yok: `application { }` içindeki bir `Window`'un var.
- Çerçeve window-frame kütüphanesinindir (`kompoz`'un `window-frame` özelliği): o olmadan uygulama hiç çizmez, `Window(ownFrame = true)` öbür parametrelerinin dediği çerçeveyi korur (masaüstü çerçeve istediğinde standart hata bunu bir kez söyler).
- Wayland: Küçült ve Büyüt'ü compositor yalnızca `xdg_toplevel.wm_capabilities` gönderdiğinde gizler (xdg-shell 5.
  sürümden sonra), pencere ise onları çıkardığında (`minimizable`, `maximizable`); pencere menüsü compositor'ın `show_window_menu`'südür (onu yok sayan yerde hiçbir şey). Çift
  tıklama masaüstünün başlık çubuğuna çift tıklama ayarının dediğini yapar (KDE'nin, GNOME'un ayarı; hiçbir şey
  demiyorsa büyütür ya da eski boyuna döndürür). cosmic-comp etkin pencerenin çevresine odak çerçevesini çizmeyi
  sürdürür.
- X11: Küçült ve Büyüt pencere onları çıkarmadıkça görünür (`_NET_WM_ALLOWED_ACTIONS` okunmaz); pencere menüsü
  `_GTK_SHOW_WINDOW_MENU`'dür, pencere yöneticisi onu almıyorsa hiçbir şey; gölge ve yuvarlak köşeler (her çerçevesiz
  pencerede olduğu gibi) bir birleştirici (compositing manager) ister. Elle denenmedi.
- Windows (yalnızca zorlanınca): var olan çerçevesiz pencere parçaları — DWM'in köşeleri (yuvarlak ya da küçük
  yuvarlak, tam 12 dp değil), arka planla açılan pencerede DWM'in gölgesi, Windows'a başlığın düğmeleri olarak
  bildirilen düğmeler (Büyüt'ün üstünde Windows 11'in yerleşim düzenleri), ikincil düğmede sistem menüsü. Elle
  denenmedi.
- macOS (yalnızca zorlanınca): pencere menüsü yok (macOS'ta yok); gölge macOS'un kendisinin; trafik ışıkları yok
  (pencere çerçevesiz). Elle denenmedi.
- Web ve Android: uygulamanın kendi pencereleri yok; seçeneğin orada yapacağı bir şey yok.

## Bir portalın pencereleri: yabancı ebeveyn, yalnızca Kapat, açık pencere yokken

`ForeignParent`, `Window(foreignParent)`, `Window(minimizable, maximizable)` KompozR'ın kendi adlarıdır (Compose for
Desktop'ta yoktur: pencereleri AWT'nindir, AWT'de de başka bir sürecin penceresi ebeveyn olamaz). Gerçek bir
compositor üzerinde denendi: Wayland iç içe bir KWin'de (diyalog görünmeden önce içe alınıp ebeveyne bağlandı,
compositor onu tuttu; içe alıcı yokken ve tanımadığı bir tutamaçla ebeveynsiz açıldı; KompozR'ın başlık çubuğunda
yalnızca Kapat, çift tıklaması hiçbir şeyi büyütmedi), X11 onun Xwayland'inde (`WM_TRANSIENT_FOR`, Motif ipuçları);
Windows ve macOS derlenir, testleri CI'da çalışır, elle denenmedi.

- Yabancı ebeveyn yalnızca bir portalın `parent_window`'undan okunur: `wayland:<handle>` ve `x11:<onaltılık kimlik>`
  (`ForeignParent.parse`; başka her şey ve 0 olan bir X11 kimliği ebeveyn değildir). Alınamadığı yerde pencere
  ebeveynsiz açılır, standart hata nedenini bir kez söyler (KompozR'ın günlüğünün düzeyleri yoktur): başka bir
  pencere sisteminin tutamacı (Wayland'de `x11:`, X11'de `wayland:`), `zxdg_importer_v2`'si olmayan bir compositor
  (xdg-foreign-unstable-v2; v1 kullanılmaz), compositor'ın tanımadığı ya da penceresi gitmiş bir tutamaç (onun
  `destroyed` olayı: pencere açık kalır, ebeveynsiz). Bir X11 kimliği denetlenmez: pencere yöneticisi hiçbir
  pencereyi adlandırmayanı yok sayar.
- Ebeveyn pencereyi kendi çocuğu yapar (onun üstünde durur, compositor onu üstüne yerleştirir), kipli değildir:
  ebeveyn kullanılabilir kalır (xdg-dialog-v1'in `set_modal`'ı, X11'in `_NET_WM_STATE_MODAL`'ı verilmez); X11'de
  pencerenin türü `_NET_WM_WINDOW_TYPE_NORMAL` kalır.
- Windows, macOS, Android ve web: `foreignParent` hiçbir şey yapmaz (masaüstü portalları Linux'undur; başka bir
  sürecin penceresini ebeveyn yapmak orada yapılmaz).
- Wayland: düğmeler yalnızca KompozR'ın çizdiği başlık çubuklarından kalkar (kendi çerçevesi, compositor'ın
  çizmediği yerde kendi başlık çubuğu); compositor'ın çizdiği bir çerçeve (KDE'nin sunucu tarafı süslemeleri) kendi
  Küçült ve Büyüt'ünü tutar, xdg-shell onları çıkaramaz. Kullanıcının uygulamaya ulaşan bir küçültmesi ya da
  büyütmesi (başlık çubuğuna çift tıklama, onun düğmeleri) hiçbir şey yapmaz; compositor'ın kendisininkini (kısayolları,
  çerçevesinin düğmeleri) uygulama geri çeviremez.
- X11: Motif ipuçları Küçült ile Büyüt'ü işlev ve süsleme ipuçlarından çıkarır (Mutter, xfwm4 ve Openbox ikisine de
  uyar); KWin onların yalnızca taşıma, boyutlandırma ve kapatma işlevlerini okur, ikisini de kendi çerçevesinde ve
  `_NET_WM_ALLOWED_ACTIONS`'ta tutar.
- macOS: Küçült gider (pencere simge durumuna küçültülemez), yakınlaştırma düğmesi devre dışı kalır, kullanıcının
  yakınlaştırması geri çevrilir (`windowShouldZoom:toFrame:`); uygulamanın kendi `WindowState.placement`'ı onu yine
  yakınlaştırır.
- `application { }` hiçbir pencere açık değilken ve hiçbir efektin eşyordamı çalışmıyorken biter (Compose
  Desktop'un etkin kompozisyonu: `LaunchedEffect`'inkiler ve `rememberCoroutineScope`'un kapsamından başlatılanlar,
  çalıştıkları sürece). Compose içinde hiçbir şey çalışmayan bir `rememberCoroutineScope`'u da sayar (işi,
  kompozisyon onu tuttukça etkindir); KompozR saymaz: böyle bir kapsam hiçbir şeyi çalışır tutmaz.
  `singleWindowApplication` ve `App::run` eskisi gibi pencereleriyle biter.

## Platformun kendi bağlam menüleri

`Modifier.platformContextMenu`, `PlatformContextMenu` ve `PlatformContextMenuRepresentation` KompozR'ın kendisinindir
(Compose'da yok).

- Linux'ta ve web'de gösterilecek platforma ait bir menü yoktur: `show` hayır der ve değiştirici `fallback`'ini çağırır
  (bir masaüstü portalı ya da bir araç takımının menüsü masaüstününkini değil kendi görünüşünü çizerdi; orada dürüst
  olan uygulamanın kendi menüsüdür). Başsız platform onları yalnızca `KOMPOZ_HEADLESS_CONTEXT_MENUS` öyle derse
  gösterir.
- İç içe menüler: en içteki açılır. Bir basışın uzun basışında hangi işleyicinin davranacağı KompozR'ın kendi
  kuralıdır (`PointerInputChange.claimLongPress`/`claimLongPressForMenu`, Compose'da yok); basış inerken, basış
  tüketilmeden alınır (tüketmek bir üst öğenin tıklamasını da alırdı): bir menü onda yalnızca içindeki hiçbir menü ya
  da uzun basış işleyicisi onu almadıysa açılır (bir uzun tıklama, `detectTapGestures`'ın `onLongPress`'i, uzun
  basıştan sonraki bir sürükleme, bir metnin seçimi); bu işleyiciler onu yalnızca içlerindeki bir menüye bırakır,
  yoksa Compose'daki gibi birlikte davranırlar. Bir ipucunun uzun basışı (Material'ın) yalnızca ipucunu gösterir,
  hiçbirini almaz: bir ipucunun çapasının çevresindeki menü onunla birlikte açılır.
- Windows: pencerenin bir açılır menüsü (`TrackPopupMenuEx`), Windows'un menüleri gibi kipli (gösterilirken uygulama
  bir zamanlayıcıyla adım atmayı sürdürür); koyu teması uygulamanın temasını (gece modu uygulanmış) uxtheme'in
  belgelenmemiş `SetPreferredAppMode`/`FlushMenuThemes` işlevleriyle izler (Windows 10 1903'ten itibaren; öncekiler
  açık). Radyo
  öğeleri Windows'un noktasını gösterir, simgeler pencerenin DPI'sının küçük simge boyutunda bit eşlemlerdir. CI'ın
  Windows testi gösterip kapatır; elle denenmedi.
- macOS: görünümde açılan bir `NSMenu` (`popUpMenuPositioningItem:atLocation:inView:`), kipli (uygulama menünün izleme
  kipinde bir zamanlayıcıyla adım atar). CI'ın macOS ekran testi denetler (gösterilir, uygulama adım atar, uygulama
  kapatır); bir öğenin seçilmesi yalnızca elle.
- Android: yüzen araç çubuğu (yüzen bir `ActionMode`, Android 6'dan itibaren). Alt menüsü yoktur: araç çubuğu bir alt
  menünün öğelerini onun yerinde, ötekilerin arasında listeler; işaret göstermez (bir onay kutusu ya da radyo öğesi
  orada düz bir öğedir) ve devre dışı öğeleri dışarıda bırakır. Simgeler yalnızca taşma panelindeki yazıların yanında
  görünür, araç çubuğunun sırası yazıları gösterir (Android simgeleri yalnızca metin yardımı grubu için gösterir,
  simgesi olan öğeler o gruba konur; sıra yalnızca kendi akıllı eyleminin simgesini gösterir). Yeri, Android'in
  yerleştirdiği gibi çapanın üstüdür (yer yoksa altı). Menü olarak ekranın başka bir yerine dokunulduğunda (o dokunuş
  dışarıda bırakılır) ya da geri tuşuna basıldığında kapanır; metin seçiminin araç çubuğu kalır. Yalnızca derleme
  denetimleriyle denendi; liderin cihaz adımları bir telefonda denetler.
- Başka uygulamaların metin eylemleri (`PlatformContextMenu.processTextActions`, Android 6'dan itibaren: uygulamanın
  başlatabildiği `ACTION_PROCESS_TEXT` etkinlikleri, Compose'un listelediği gibi), `KompozFoundationFlags.isSmartSelectionEnabled`
  açıkken (Compose'un bayrağı, menü kurulurken okunur) bir seçim kabının ve bir metin alanının öğelerinin ardından
  gelir; parola alanında gelmez (Android'in metin görünümlerindeki gibi). Salt okunur bir metnin eylemi Compose'un
  başlattığı gibi başlatılır; düzenlenebilir bir metninki KompozR'ın saydam bir etkinliğinden sonucu için başlatılır,
  geri verdiği metin Android'in metin görünümlerinin yaptığı gibi seçimin yerine konur (Compose onu bırakır), geri
  alma geçmişinde tek bir adım olarak. Compose `EXTRA_PROCESS_TEXT_READONLY`'yi metnin düzenlenebilir oluşu olarak
  gönderir; KompozR onu Android'in metin görünümleri gibi gönderir (salt okunur metin için doğru). Öteki platformlar
  hiçbirini sunmaz (macOS'un Hizmetler menüsü eklenmez). Yalnızca derleme denetimleriyle ve sahte bir platformla
  denendi; liderin cihaz adımları bir telefonda denetler.
- Kısayolların yazıları Windows'un ve macOS'un menülerinde görünür (orada tuş eşdeğerleri olarak), Android'in araç
  çubuğunda görünmez; anımsatıcı harfler yalnızca Windows'un menüsünde.

## Uygulamanın gece modu

`set_default_night_mode` ve `NightMode` KompozR'ın kendisinindir (Compose'da yok; örnekleri AndroidX AppCompat'ın
`setDefaultNightMode`'u, onun `MODE_NIGHT_AUTO_BATTERY`'si ve kullanımdan kalkmış `MODE_NIGHT_AUTO_TIME`'ı olmadan).

- Uygulamanın `MaterialTheme`'inden ayarlanmaz: bir temanın renkleri "sistem koyu olduğu için koyu" ile "uygulama
  seçtiği için koyu"yu ayıramaz. Uygulama onu kendi ayarından ayarlar.
- Gece modu UI iş parçacığınındır (onun her ana makinesinin); başka bir iş parçacığında ayarlanırsa yalnızca o iş
  parçacığının olur.
- Android 12 ve sonrası: `UiModeManager.setApplicationNightMode`; sistem onu uygulama için açılışlar arasında saklar —
  onu ayarlamayı bırakan bir uygulama `NightMode::FollowSystem` ayarlayana dek son modunda kalır. Yapılandırma
  değişikliği etkinliğe `onConfigurationChanged` olarak yalnızca bildirimindeki `configChanges`'te `uiMode` varsa
  ulaşır (KompozR'ın örneklerindeki gibi); yoksa etkinlik yeniden yapılır (her böyle değişiklikteki gibi uygulama
  korunur). Android 10 ve 11: etkinliğin kendi yapılandırması (AppCompat'ın yolu); KompozR'ın öteki etkinlikleri (izin
  isteği, başka bir uygulamanın metin eylemi) ve başka süreçlerin çizdikleri (sistemin seçicileri, paylaşım sayfası,
  klavye, bildirimler) orada sisteme uyar. Kayan araç çubukları temalarını etkinliğin `android:isLightTheme`'inden
  alır; KompozR onu bildirimdeki temanın üstünde uygulamanınki yapar. Yalnızca derleme denetimi; liderin cihaz adımları
  bir telefonda denetler.
- Windows: açılır menülerin koyu modu uxtheme'in belgelenmemiş tercih edilen uygulama modudur (Windows 10 1903'ten
  itibaren) ve sürecindir: Windows'un açık bir sistemde tek bir menüyü ya da tek bir pencerenin menülerini koyu yapmak
  için belgelenmiş bir yolu yok (`AllowDarkModeForWindow` yalnızca bir pencerenin sistemin koyu moduna uymasına izin
  verir). Menü çubuğunun şeridi Windows'un çizdiği gibi kalır (açık: koyusu çubuğun uygulamaca çizilmesini ister).
  Sistemin dosya pencereleri ve ileti kutuları sisteme uyar. Burada derleme denetimi; Windows testleri CI'da çalışır.
- macOS: uygulamanın görünümü pencerelerini, menülerini, uyarılarını ve panellerini kapsar; başka süreçlerin çizdikleri
  (bildirimler, korumalı alandaki bir uygulamanın açma ve kaydetme panelleri) onun kapsamında değil. Burada derleme
  denetimi; macOS testleri CI'da çalışır.
- Linux: platformun kendi menüsü yok (uygulama kendininkini `is_system_in_dark_theme` ile çizer). X11'de pencerenin
  çerçevesi, pencere yöneticisi `_GTK_THEME_VARIANT`'ı okuyorsa uyar (Mutter, xfwm4; KWin onun yerine kendi renk
  düzeni dosyasını okur, o ayarlanmaz). Wayland'da sunucu tarafı bir çerçevenin (KWin'in, xdg-decoration ile)
  protokolde pencere başına teması yok: masaüstününki kalır (GNOME'da sunucu tarafı çerçeve yok: KompozR'ın kendi
  başlık çubuğu uyar). Portalın pencereleri (dosya seçici) ve tepsinin menüleri (kabuğun çizdiği) masaüstüne uyar.
- Web: sayfanın `color-scheme`'i tarayıcının çizdiklerini değiştirir (kaydırma çubukları, form denetimleri); sayfanın
  kendi CSS medya sorguları (`prefers-color-scheme`) yine sistemin temasını söyler.

## Araçlar ve düzenleyiciler

- JetBrains: eklenti derlenir ve `verifyPlugin` (RustRover, CLion) ile denetlenir, ama `runIde` hiç
  çalıştırılmadı; bildirimleri ve önizleme paneli çalışan bir IDE'de görülmedi. (aşama 20) Her Cargo çalışma
  alanı için bir sunucusu ve bir LightEdit dosyası için sunucuyu dosyanın kendi dizininden araması yalnızca birim
  testleriyle ve doğrulayıcıyla sınandı, çalışan bir IDE'de henüz denenmedi. Diskten yeniden başlatmadan
  kurulunca (RustRover 2026.3) `.kr` renklendirmesi geldi ama kompoz-lsp zaten açık dosyalar için başlamadı (yeniden
  başlatınca hepsi çalıştı); eklenti artık yüklenirken onlar için sunucuyu başlatıyor, kaldırılmadan önce de
  sunucularını durduruyor: RustRover 2026.3'te yine böyle kurulunca (2026-12-25) açık `.kr` dosyası tam
  renklendirmesini, tamamlamasını ve hatalarını yeniden başlatmadan aldı, sunucu kendiliğinden bulundu (yol
  ayarlanmadan). Kaldırma yalnızca birim testleriyle sınandı.
- VS Code: eklenti birim testleriyle sınanır; renklendirmesi, tamamlaması (paylaşılan adlar paketleriyle,
  eklenen içe aktarmalar) ve hızlı düzeltmeleri çalışan bir VS Code'da kullanıldı (2026-12-25); bildirimleri orada
  görülmedi.
- Kate: `kompoz-lsp --kate`'in `.kr` dosyalarını vurgulaması ve sunucunun tamamlaması çalışan bir Kate'te kullanıldı
  (2026-12-25). (aşama 20) Tamamlamanın yazdığı çağrılar, "add parentheses" seçeneği açıkken Kate'e kod parçacığı
  olarak gider, Kate de onları durakları olmadan ekler: bu Kate 26.08'in dil istemcisinden okundu, orada henüz
  denenmedi.
- VS Code: (aşama 20) pencereye tek bir `kompoz-lsp` hizmet eder, onu başlatan dosya için bulunur: aynı pencerede
  açılan ikinci bir Cargo çalışma alanının dosyalarına (klasörün içine yerleşmiş bir kopya) da o hizmet eder.
- kompoz-lsp: (aşama 20) tamamlama, yazılana en iyi uyan 150 öğeyi verir ve daha çok yazıldıkça düzenleyicinin
  yeniden sormasını ister (`isIncomplete`). Ön yüklemenin, kendi adında bir işlevi ya da kurucusu olmayan türlerini
  sunmaz: `MutableState`, `State`, `SnapshotStateList`, `SnapshotStateMap` (elle yazıldıklarında çalışırlar, içe
  aktarım da gerekmez).
- kompoz-lsp: (aşama 20) üzerine gelince çıkan bilgi ve tamamlama, bir öğenin belgesini Rust belgesinden kurala göre
  çevrilmiş olarak gösterir: bir parametre yalnızca belge ona kendine ait bir cümle ayırdığında ayrıca listelenir
  (KompozR'ınkilerden 466 parametre), ötekiler açıklamanın metninde anlatılır; Rust'la yazılmış örnekler gösterilmez
  (yerine her birleşenin, crate'inin `samples/` klasöründeki bir `.kr` dosyasında yazılmış örneği gösterilir:
  çözülmüş bir çağrının kendi aşırı yüklemesininkiler, adın birkaç aşırı yüklemesi varsa her biri kendi aşırı
  yüklemesiyle işaretli; örnek, dosyasının içe aktarmalarıyla değil öğenin paketinin joker içe aktarmasıyla
  çevrilerek bulunur — çağrısı böyle çözülemeyen bir örnek her aşırı yükleme için gösterilir); Kotlin'in gösterdiği, Rust varsayılanının çevirisinden başka bir varsayılan öğenin
  `Kotlin:` belge satırından gelir (882 parametre, aralarında foundation'ın tembel listeleri, ızgaraları ve sayfa
  çeviricileri), ötekiler Rust varsayılanlarının çevirisidir. Bir çağrının tamamlanmasından sonra açılan imza yardımı
  VS Code'da, Parameter Info olarak da RustRover ve CLion'da çalışır (yalnızca birim testleri ve doğrulayıcıyla
  denendi, çalışan bir IDE'de henüz denenmedi); Kate'e komut gitmez (o, imza yardımını tamamlama listesinin içinde
  kendisi gösterir), bir komutu çalıştırdığını söylemeyen hiçbir istemciye de gitmez.
- (aşama 20) Test çalıştırıcısı (`kompoz::test::run_tests`, `tests!`), bir test süre sınırını aşınca bütün programı
  bitirir: ondan sonraki testler çalışmaz. Her iş parçacığının nerede durduğunu yalnızca Linux, Android ve macOS'ta
  söyler (Windows'ta yalnızca testi ve son adımını); web için derlenmiş bir test programının süre sınırı yoktur
  (gözetleyecek bir iş parçacığı yok).
- Sıcak yeniden başlatma ve önizlemeler: Windows ve macOS'taki dosya izleyiciler derlenir ama o sistemlerde
  çalıştırılmadı.
- `kompoz` aracı crates.io'da yayımlanana dek Git deposundan kurulur; yeni bir uygulama da KompozR'ı, KompozR orada
  yayımlanana dek Git'ten bir sürüm etiketinde alır (`kompoz new --framework` başka bir kaynak adlandırır).

## Paketleme ve yayın

- Windows ve macOS paketleri yalnızca sürekli tümleştirmede (yayın iş akışında) oluşturulup denetlenir; Linux ve
  web paketleri yerelde de denetlendi, (aşama 20) Android'inkiler de: gösteri uygulamasının Gradle'sız derlenen
  APK'sı bir telefona kuruldu (Xiaomi 14 Ultra; kaynakları denetlendi, medya sayfası oynatıldı).
- (aşama 20) Gradle'sız Android, kendi Kotlin ya da Java kodu olmayan uygulamalar içindir (etkinlikleri içi boş
  olarak KompozActivity'yi genişletir): başka her uygulama Gradle ile derlenir. Önceden derlenmiş köprüler
  uygulamanın bağlandığı KompozR'ınkiler olmalıdır; yayımlananlar (`kompozr-android-bridges`) ise bir sürümünküdür
  (0.6.0'ınki): başka bir KompozR kullanan bir uygulama (bir yoldan, o sürümden sonraki bir Git sürümünden) Gradle
  ile, ya da o KompozR'ın deposundan yapılan köprülerle derlenir (`cargo xtask android bridges`; Gradle ve JDK
  ister).
- (aşama 20) Önceden derlenmiş paketlerden var olanlar: Linux için, x86_64, aarch64 ve ARMv7'de, beş pakette
  GStreamer 1.28 ve WPE WebKit 2.54; Linux için x86_64 ve aarch64'te, Windows için x86_64 ve ARM64'te libmpv 0.42;
  Windows için x86_64'te Mesa'nın lavapipe'ı ve Vulkan yükleyicisi; Android köprüleri. macOS için hiçbiri yoktur
  (motorları sistemindir; libmpv Homebrew'unkidir), ARMv7 Linux için libmpv, ARM'daki Windows için lavapipe yoktur.
  Linux paketleri Debian 12'de derlenir (glibc 2.36 ya da sonrası) ve GLib'i, GPU'nun ve ekranın kitaplıklarını, ses
  sunucularınınkileri, yazı tiplerini ve C++ çalışma zamanını sisteme bırakır. .tar.gz'ye, AppImage'a ve Flatpak'a
  ancak paket yapılırken aracın saklama yerinde kuruluysalar konurlar (değilse paketleme bunu söyler, uygulama
  sisteminkini kullanır); .deb, .rpm ve AUR paketi onları her zaman sistemden ister. GStreamer paketlerinin
  dışarıda bıraktıkları: "Video oynatıcı".
- .deb, .rpm ve AUR paketleri dpkg-deb, rpmbuild ve makepkg'nin olduğu yerde yapılır (sürekli tümleştirme .deb ile
  .rpm'yi yapar; AUR paketi yalnızca Arch'ta yapılır, PKGBUILD'i her yerde yazılır) ve apt, dnf ya da pacman ile
  kurularak değil, açılıp programı çalıştırılarak denetlenir. Bağımlılıkları Debian'ın, RPM'in kitaplık adlarıyla ve
  Arch'ın adlarıyladır: başka dağıtımların paket adları farklıdır. AUR'un PKGBUILD'i yanındaki .tar.gz'yi adlandırır:
  yayımlamadan önce onu `source`'un söylediği yere (bir sürümün adresine) koyun.
- libmpv ile oynatan bir uygulama onu AppImage'ında ve Flatpak'ında taşır: (aşama 20) kuruluysa aracın önceden
  derlenmiş `libmpv` paketini (.tar.gz'de de), değilse sistemin libmpv'sini, masaüstünde olmayan gereksinimleriyle
  birlikte (yüz megabayt ya da daha fazla); sisteminkinin, derlemesinin yoluyla adlandırdığı bir kitaplığı (Arch'ın
  mujs'u) taşınamaz, sistemin olmalıdır. libmpv'li AppImage yalnızca sürekli tümleştirmede yapıldı (appimagetool
  geliştirme makinesinde çalıştırılmadı). (aşama 20) `mpv = { codecs_left_out = […] }` yalnızca AppImage'da ve
  Flatpak'ta, aracın o kodekler olmadan derlenmiş libmpv'siyle izlenir (`libmpv-no-hevc-vvc`: paketi olmayan bir
  küme reddedilir); .deb, .rpm ve AUR paketi yine sistemin libmpv'sine bağlanır, onun kodekleri de dağıtımınkilerdir.
- (aşama 20) Bir AppImage'ın güncelleme bilgisi (`appimage_update`) ve `.zsync`'i AppImage yapılırken yazılır ve
  denetlenir (`.upd_info` bölümü, `.zsync`'in adı ve uzunluğu, `--check` ile SHA-1'i), ama bir sürümden ötekine bir
  güncelleme henüz AppImageUpdate ile çalıştırılmadı (onları taşıyan ilk sürüm 0.6.0'dır). Güncelleyici
  kütüphanesi olmayan bir uygulama güncellemelerini kendisi aramaz ve uygulamaz, bunu AppImageUpdate ya da AppImage
  başlatıcısı yapar. Onunla (kompoz-updater) uygulama AppImage'ını GitHub sürümlerinden kendisi günceller, bütün
  dosyayı indirerek (henüz zsync farkı yok: "Uygulama güncellemeleri").
- .deb, WPE WebKit'i `libwpewebkit-2.0-1` adıyla önerir (ad Debian'ın paket dizininde denetlendi, 2026-12-26: bu
  paketin `libWPEWebKit-2.0.so.1`'i WPE Platform API'sini içerir, -dev paketinde `wpe-platform-2.0` var). Yeterince
  yeni olanı (2.54) yalnızca Debian forky ve sid'de var; trixie'ninki 2.48'dir (WPE Platform API'si yok: WebView
  bunu çalışırken söyler), bookworm'da hiç yok. Bir Debian makinesine kurulup denenmedi.
- `scripts/install.ps1` gözden geçirildi ama çalıştırılmadı (geliştirme makinesinde PowerShell yok).
- İmzalama ve yayımlama için "Dağıtım ve imzalama" bölümüne bakın.
