# 12. Sınama

`kompoz::test` (`kompoz` paketinin `test` özelliğinin arkasındaki `kompoz-test` paketi) Compose'un `androidx.compose.ui.test`'idir: arayüzünüzü ekransız oluşturan, anlam ağacında düğümleri bulan, onlar üzerinde işlem yapan ve onları denetleyen bir kural. Ne pencere ne GPU gerekir; sınamalar `cargo test`'in çalıştığı her yerde çalışır.

```toml
[dev-dependencies]
kompoz = { git = "https://github.com/kasimtmc/KompozR", tag = "v0.7.0", features = ["test"] }
```

(Uygulamanın `[dependencies]`'indekiyle aynı kaynak: KompozR'ın deposu, sürümünün etiketinde, ya da bir kopyaya giden yol.)

Arayüz de sınaması da iki yazımdan biriyle yazılabilir. Kotlin'inkiyle sınama Compose'unkidir — `createKompozRule()`, `setContent { … }`, `onNodeWithText(…)` —; üretilen Rust `createKompozRule()`'u yoluyla çağırır (`kompoz::test::create_kompoz_rule`, ön yüklemenin dışında), bu yüzden dosyayı okuyan Rust modülünün onu `use` etmesi gerekmez (14. bölüm):

<!-- example: kr/testing/likes.kr -->
```kotlin
package guide.testing

import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.test.*

@Kompozable
fun Likes() {
    var likes by remember { mutableStateOf(0) }
    Button(onClick = { likes++ }) { Text("Likes: $likes") }
}

// A headless test, as Compose writes one: compose, find nodes by what they show, act on them, check what changed.
fun likesAreCounted() {
    val rule = createKompozRule()
    rule.setContent { Likes() }
    rule.onNodeWithText("Likes: 0").assertExists()
    rule.onNodeWithText("Likes: 0").performClick()
    rule.onNodeWithText("Likes: 1").assertExists()
}
```

<!-- example: rs/testing/likes.rs -->
```rust
use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

#[kompozable]
pub fn Likes() {
    let mut likes = remember(mutable_state_of(0));
    Button(on_click = likes += 1, content = { Text(format!("Likes: {likes}")) });
}

// A headless test: compose, find nodes by what they show, act on them, check what changed.
pub fn likes_are_counted() {
    let rule = KompozTestRule::new(Likes);
    rule.on_node_with_text("Likes: 0").assert_exists();
    rule.on_node_with_text("Likes: 0").perform_click();
    rule.on_node_with_text("Likes: 1").assert_exists();
    // (what was drawn, without a GPU: the texts, colors and shapes of the frame)
    assert!(rule.draw().texts.contains(&"Likes: 1".to_string()));
}
```

Kuralın verdikleri:

- **Bulucular**: `on_node_with_text`, `on_node_with_tag` (`Modifier.testTag`), `on_node_with_content_description`, eşleyicilerle `on_node(matcher)` (`has_text`, `is_toggleable`, `is_heading`, `has_click_action`…), `on_all_nodes_…`.
- **Eylemler**: `perform_click`, `perform_text_input`, `perform_scroll_to`, `perform_touch_input`, `perform_mouse_input`, `perform_key_input`, anlam eylemleri. Farenin tıklamaları ve tekerlek dönüşleri kendi kapsamında basılı tutulan değiştirici tuşları alır (`key_down(Key::CtrlLeft)`, `with_key_down(Key::ShiftLeft, |m| m.scroll(…))`: bir Ctrl+tıklama, bir Shift+tekerlek), tuş kapsamı da `=`, `+`, `-` ve öteki noktalama tuşlarını adlandırır (Ctrl+= ve Ctrl+- yakınlaştırma).
- **Doğrulamalar**: `assert_exists`, `assert_is_displayed`, `assert_text_equals`, `assert_is_on`/`assert_is_off`, `assert_is_enabled`, sınırlar (`get_unclipped_bounds_in_root`).
- **Saat**: her bulucu arayüz boşa çıkana dek bekler, bu sırada kare saati kendiliğinden ilerler. Bir animasyonu yarı yolda denetlemek için bunu kapatın (`main_clock().set_auto_advance(false)`) ve saati elle ilerletin (`main_clock().advance_time_by(150)`).
- **Çizilenler**: `rule.draw()` kareyi GPU'suz kaydeder: metinleri, renkleri, şekilleri, resimleri.
- **Platform**: `rule.host()` sistemin koyu temasını, yazı ölçeğini, dilini, panoyu, dosya pencerelerini ve sınamanızın verdiği öbür platform geri çağrılarını ayarlar.

Oluşturma tek iş parçacığında çalışır; bu yüzden bir sınama dosyası sınamalarını art arda çalıştırır: `Cargo.toml`'da ona `harness = false` verin ve onları `kompoz::test::run_tests(&[("ad", sınama), …])`'e veren bir `main` yazın (ya da o `main` için `kompoz::test::tests!(ad, …);` yazın), bu rehberin örneklerinin yaptığı gibi (`docs/guide/examples/src/lib.rs`). Bu, iş parçacığını arayüz iş parçacığı yapar ve komut satırının adını verdiği sınamaları çalıştırır (`cargo test --test screens -- counter`; ad verilmezse hepsini), her birini bir süre sınırıyla: beş dakika sonra hâlâ çalışan bir sınama (`KOMPOZ_TEST_DEADLINE=<saniye>` başka bir sınır koyar; `kompoz::test::runner::Runner::deadline_of` yavaş bir sınamaya kendi sınırını verir) programı 124 çıkış koduyla bitirir; hangi sınama olduğunu, adını verdiği son adımı (`kompoz::test::runner::step("dosya açılıyor")`) ve Linux, Android ile macOS'ta her iş parçacığının nerede durduğunu söyler. Takılan bir sınama, sürekli tümleştirme işine tanınan saatlere değil kendi süre sınırına mal olur. Arayüz iş parçacığı birdir: `set_ui_thread()`'i ilk çağıran (bir uygulamanın ana iş parçacığı, uygulama başlarken; bir `KompozHost` da yapıldığı iş parçacığını arayüz iş parçacığı yapar). Bunu deneyen başka bir iş parçacığı, orada yapılan bir `KompozHost` geri çevrilir: KompozR iki iş parçacığını da adıyla anarak uyarır, hata ayıklama derlemelerinde de paniğe kapılır — Rust'ın varsayılan sınama düzeneği, sınamaları yan yana iş parçacıklarında çalıştırırken her birinde bir `KompozHost` ile bunu yapardı. O düzenekte her sınamanın gövdesini `kompoz_test::on_the_ui_thread(|| …)`'e verin: kendine ait, arayüz iş parçacığı yapılmış tek bir iş parçacığı onları art arda çalıştırır.

Bütün programlar için `KOMPOZ_HEADLESS=1` bir uygulamayı ekransız çalıştırır, `KOMPOZ_SCRIPT` onu yönetir (`wait 30; click 70 70; shot after.png; quit`; farenin bir komutu önce değiştirici tuşları alır, `click ctrl 70 70`, `wheel shift 70 70 0 -3`, `key ctrl+=` de bir kısayola basar): görüntüler gerçek çiziciyle çizilir (sürekli tümleştirmede lavapipe) ve onaylanmış resimlerle karşılaştırılır. Bir görüntü pencerenin kendi pikselleridir, ilk karesinden başlayarak ekrandaki gibi; saydam bir pencereninki saydamlığını korur (bir PNG'ninki gibi düz), bu yüzden ekranda camının ardından görünen (masaüstü, bir bulanıklık) onda yoktur. Bir betik panoyu başka bir uygulamanın dolduracağı gibi de doldurur; böylece bir uygulamanın başka yerde yapılmış bir kopyayla ne yaptığı sistemin panosuna dokunmadan sınanır: `clipfiles "/tmp/a b.png" /tmp/c.txt` (dosya yöneticisinde kopyalanmış dosyalar: `file://` adreslerinin `text/uri-list`'i; içinde boşluk olan yol çift tırnak içinde), `cliptext bir metin` (satırın kalanı), `cliphtml <b>kalın</b> yazı` (`text/html`, metni de `text/plain` olarak) ve `clipclear` (panoda hiçbir şey yok); uygulama panoyu izliyorsa değişiklik ona bildirilir (`ClipboardChangedEffect`). Bu dört komut yalnızca ekransız platformundur: pencereli çalışmada her biri günlükte bir hatadır (`'clipfiles' is the headless platform's only`) ve sistemin panosu olduğu gibi kalır.

Her komut kendi biçimine uyar: sözcüğü eksik ya da fazla olan, ya da bir sözcüğü olması gerektiği gibi olmayan (sayı gereken yerde bir sayı, komutun bildiği bir ad) bir satır, komutu ve biçimini söyleyen bir hata olarak günlüğe yazılır ve atlanır (`kompoz: script: 'wheel 70 70 0 -10 5': expected wheel [modifiers] x y notches, or wheel [modifiers] x y dx dy`); bilinmeyen bir komut, var olan komutları sayar. Biçimler: `wait [kare]`, `realtime`, `sleep ms`, `[değiştiriciler] x y` ile `click`, `rclick`, `mclick`, `down`, `up`, `move`, `mdown`, `mmove` ve `mup`, `id x y` ile `fdown`, `fmove` ve `fup`, `[değiştiriciler] x1 y1 x2 y2` ile `drag` ve `mdrag`, `swipe x1 y1 x2 y2 [kare]`, `wheel [değiştiriciler] x y çentik` (yukarı artı) ya da `wheel [değiştiriciler] x y dx dy` (önce yana, sağa artı, sonra yukarı: `wheel 70 70 0 -10` tekerleği on çentik aşağı, `wheel 70 70 3 0` üç çentik sağa çevirir), `zoom x y [oran]`, `dropfile x y yol`, `droptext x y metin`, `window focuslost|focusgained|minimized|restored|close|minimize`, `type metin`, `key ad`, `resize genişlik yükseklik`, `shot yol.png` (içinde boşluk olan yol çift tırnak içinde), yukarıdaki dört pano komutu ve `quit`.

`down`, `move` ve `up` bir parmağındır; `mdown`, `mmove` ve `mup` ise farenin birincil düğmesine basılması (fare önce oraya gelir), farenin kayması ve düğmenin bırakılmasıdır, her biri ayrı bir komut: böylece betik bir fare sürüklemesinin ortasında kare bekler ve görüntü alır. `mdown 40 20; wait 1; mmove 60 60; wait 1; mmove 200 215; wait 2; shot over.png; mup 200 215`, sürüklemenin altındaki bırakma hedefinin vurgusunu gösterir; `mdrag` (bütün sürükleme tek adımda) bunu hiçbir görüntüye göstermez. Her biri değiştirici tuşları da alır (`mdown ctrl 40 20`), yalnızca o komut için basılı tutulur.

Bir betik çalışırken zaman sanaldır (kare başına 16,7 ms), animasyonlar her çalıştırmada aynı çıkar; `realtime`'dan sonra gerçektir ve her komutun girdisi çalıştığı andadır, pencereli bir uygulamada da (pencereler betiğin kendilerine verdiklerini onunla birlikte gerçek zamanda alır). Böylece `realtime; click 70 70; sleep 100; click 70 70`, `onDoubleClick`'i olan bir `combinedClickable` üzerinde bir çift tıklamadır; tek tıklama ise çift dokunmanın süresi geçince bildirilir: betik bakmadan önce onu bekler (`sleep 500` ya da `wait` kareleri).

Zaman sanalken KompozR'ın başka iş parçacıklarında yaptıkları da beklenir: betik her kareden önce süren arka plan işini (`background_work_in_flight`: okunan bir resim, bulunan bir yazı tipi, açılan bir medya ve ilk resminin çözülmesi, bir atlamanın resmi) gerçek zamanda bekler, bu sırada sanal zamanı ilerlemez; bir testin `wait_for_idle`'ı da onu böyle bekler. Böylece o işin getirdiği, yüklü bir makine ne kadar sürerse sürsün her çalıştırmada aynı karede oradadır ve bir video oynatıcının görüntüsü resmini ve süresini gösterir. Kendi iş parçacığınız da bir `BackgroundWork`'ü sürdükçe aynı sayılır (`BackgroundWork::begin()`, bırakılınca biter); kendiliğinden biten işler için. Betik bir seferde en çok on saniye bekler; sonra devam eder, bunu günlüğe yazar ve süren iş tümüyle bitince yine bekler. `realtime`'dan sonra hiçbir şey beklenmez.

Bir betiğin `key` komutu adları, harfleri ve değiştirici öneklerini büyük ya da küçük harfle alır: `key F11`, `key Ctrl+S`, `key Escape`, `key f11`, `key ctrl+s`, `key escape` ile aynıdır (büyük bir harf kendi tuşudur; Shift adıyla yazılır, `key shift+a`); bilmediği bir ad, var olan adları sayan bir hata olarak günlüğe yazılır (`unknown key 'F25' (the keys: enter, backspace, …)`). Bir tuşun ne yaptığı ekranda olduğu gibi uygulamanındır: F11'i penceresini tam ekran yapan (`LocalWindowFullscreen.current.toggle()`) bir uygulama bunu ekransız da yapar; ekransız pencere o zaman ekranını kaplar (`KOMPOZ_HEADLESS_SCREEN=GxY`, varsayılanı 1920x1080), büyütülünce de öyle, yeniden serbest kalınca kendi boyutuna döner: içerik ikisini de okur (`isFullscreen`, penceresinin boyutu), bir `shot` da gösterir.

Tek örnek (10. bölüm) ekransız olarak uygulamayı aynı grup adıyla iki kez başlatarak sınanır: `KOMPOZ_HEADLESS=1 KOMPOZ_HEADLESS_SINGLE_INSTANCE=handover`. Sonraki başlatma komut satırını ve dizinini ilkine verir ve hiçbir şey oluşturmadan 0 ile biter; ilki onu `SecondInstanceHandler`'ıyla duyar. Değişken yoksa her ekransız çalıştırma kendinindir; varken de bir çalıştırma kullanıcının çalışan uygulamasına hiç ulaşmaz (sahiplendiği ad `<uygulama kimliği>.headless.<grup>`'tur); yan yana çalışan testler bu yüzden her biri kendi grubunu verir.

Medyalar testlerde de oynar: hiçbir platform motorunun oynatmadığı yerde (ekransız çalışma, bir testin kuralı — onun iş parçacığında ya da KompozR'ın bir eşyordamında) bir video ya da ses testin saatiyle oynar (`kompoz_media_engine::clocked`): süresi, resim boyutu ve izleri KompozR'ca okunur, konumu saatle ilerler (bir oynatıcı gibi duraklar, atlar, başka bir hızda oynar, biter), kareleri, uygulama onun kodek kütüphanesini bağladıysa KompozR'ın kendi çözümüdür (VP8 ve VP9 `media-codecs-vpx` ile, AV1 `media-codecs-av1` ile, Theora `media-codecs-theora` ile), yoksa biçiminde koyu bir resimdir. Bir test saati ilerletir ve denetimleri sınar; `ClockedEngine::with_media` arkasında dosya olmayan bir adresi tanımlar. Hiçbir şey indirilmez: ona verilmemiş bir adres çevrimdışı bir cihazdaki gibi `NetworkError` ile açılamaz (ExoPlayer'ın bağlantı hatası); böylece bir oynatıcının hata durumunu sınayan bir test sunucu istemez.
