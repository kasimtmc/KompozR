# AV1 çözücüsü

`kompoz-av1`, KompozR'ın AV1 çözücüsüdür: dav1d'nin Rust'a aktarılmış hâli olan rav1d'den aktarılmıştır. AV1'i,
platformunda kendi AV1 çözücüsü olmayan cihazlar için yazılımla çözer. Video oynatıcı, platformun bir AV1 videoyu çözemediği yerde onu kullanır ([yazılım video çözücüleri](software-video-decoders.md#video-oynatıcıda)).

- Her platformda kararlı Rust'tır. x86-64'te (nasm ile derlenen) ve Arm'da (C derleyicisiyle derlenen) dav1d'nin elle
  yazılmış assembly kodunu kullanır. Assembler yoksa ve wasm32'de Rust kodunu kullanır. Web'de iş parçacıklı çözme
  modülünde (`kompoz web build --threads`, çapraz köken yalıtımlı bir sayfa) birkaç iş parçacığında, paylaşılan belleği
  olmayan uygulamanın kendi modülünde tek iş parçacığında çözer.
- Kareleri kendi arabelleğinde düzlemli YUV olarak verir: 8, 10 ya da 12 bit; 4:2:0, 4:2:2, 4:4:4 ya da tek renk.
  Renk tanımını (PQ ve HLG dahil), HDR10 meta verisini ve olduğu gibi aktarılan HDR10+ meta verisini de verir. Kareler, GPU'nun
  onları işlemcide dönüştürmeden, olduğu gibi alabileceği biçimde düzenlenmiştir: `kompoz-media-codec-av1` kodek
  kütüphanesi bir kareyi betimler (`planar(frame)`, kompoz-video'nun `PlanarFrame`'i),
  `.into_video_frame(&StreamHints::default())` (`kompoz_video::software`) da onu renkleri ve HDR meta verisiyle
  birlikte kopyalamadan `GpuVideoFrame` yapar; çizici her düzeni çizer (tek renkliyi gri).
- dav1d ile bit bit aynı sonucu verir. Testleri bunu dav1d'nin 792 test akışında ve libaom, SVT-AV1 ile rav1e'nin
  akışlarında denetler.

## Lisans

Çözücünün kodu BSD 2-Clause lisansıyladır: © VideoLAN ve dav1d yazarları ile Internet Security Research Group.
Assembly dosyaları kendi yazarlarını anar. `x86inc.asm` x264 projesinindir, ISC lisansıyladır. Bütün metinler
KompozR'ın `NOTICE` dosyasındadır. Çözücüyü içeren bir uygulama bu bildirimleri kendi yasal bildirimlerinde tutmalıdır.

## Patentler

AV1 patentli bir biçimdir. Bilinenler (Aralık 2026):

- **Alliance for Open Media Patent License 1.0**, AOMedia üyelerinden gelir. Üyelerin AV1 için gereken patentlerini,
  kim yazmış olursa olsun AV1 belirtimine uyan her çözücü için kapsar; dolayısıyla bunu da kapsar.
  - Karşılığında iki şey ister. Lisans alan, AV1 için gereken kendi patentlerini aynı koşullarla lisanslamalıdır.
    Lisansın metni de çözücüyle birlikte gitmelidir: KompozR'ın `NOTICE` dosyasında (ve `crates/libs/kompoz-av1/PATENTS`
    dosyasında) ve uygulamanın yasal bildirimlerinde.
  - Bu patentler yüzünden bir AV1 uygulamasına dava açanın lisansı sona erer.
- **AOMedia dışındaki patent sahipleri bu lisansla bağlı değildir.** Bunların bir kısmı AV1'i Sisvel'in AV1 havuzu
  üzerinden lisanslar. Havuz, cihaz üreticilerinden (telefon, bilgisayar, televizyon, alıcı kutu) cihaz başına ücret
  alır. Koşulları yazılım ya da uygulamalar hakkında bir şey söylemez.
  - Havuzun üyelerinden Dolby, AV1 yüzünden cihaz üreticilerine, 2026'da da bir yayın platformu olan Snap'e dava
    açtı.
  - Bu patentlerin AV1 için gerekip gerekmediğine dair bir mahkeme kararı yoktur.
- KompozR bunların ötesinde bir patent lisansı vermez ve AV1 çözen bir uygulamaya karşı neler ileri sürülebileceği
  konusunda bir söz vermez. Çözücüyü içeren bir uygulama bunu, içerdiği her kodekte olduğu gibi tartmalıdır.
