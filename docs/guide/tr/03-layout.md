# 3. Yerleşim

Yerleşim Compose'unkidir: kısıtlar aşağı iner, ölçüler yukarı çıkar, her düğüm bir geçişte bir kez ölçülür, ölçmek yerleştirmekten ayrıdır. Konumlar ve ölçüler piksel cinsindendir; `Dp` ve `Sp` kendi türleridir, yoğunlukla dönüştürülür.

## Satırlar, sütunlar ve kutular

`Row` ve `Column` çocuklarını art arda, `Box` üst üste dizer. `Arrangement` onları ana eksen boyunca aralar, `Alignment` öbür eksende yerleştirir, `Modifier.weight` artan yeri paylaştırır.

<!-- example: kr/layout/profile.kr -->
```kotlin
package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.CircleShape
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Alignment
import dev.kompozr.ui.Modifier

@Kompozable
fun ProfileRow(name: String, role: String) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // The avatar: a fixed size, its letter in the middle.
        Box(
            modifier = Modifier.size(48.dp).background(MaterialTheme.colorScheme.primaryContainer, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Text(name.take(1))
        }
        // weight(1f): the column takes what the others leave.
        Column(modifier = Modifier.weight(1f)) {
            Text(name, style = MaterialTheme.typography.titleMedium)
            Text(role, style = MaterialTheme.typography.bodySmall)
        }
        Text("›")
    }
}
```

<!-- example: rs/layout/profile.rs -->
```rust
use kompoz::prelude::*;
use std::sync::Arc;

#[kompozable]
pub fn ProfileRow(name: String, role: String) {
    Row(
        modifier = Modifier.fill_max_width().padding(16.dp()),
        vertical_alignment = Alignment::CenterVertically,
        horizontal_arrangement = Arrangement::spaced_by(12.dp()),
        content = {
            // The avatar: a fixed size, its letter in the middle.
            let initial: String = name.chars().take(1).collect();
            Box(
                modifier = Modifier
                    .size(48.dp())
                    .background(MaterialTheme::color_scheme().primary_container, Arc::new(CircleShape)),
                content_alignment = Alignment::Center,
                content = { Text(initial.clone()) },
            );
            // weight(1.0): the column takes what the others leave.
            Column(
                modifier = Modifier.weight(1.0),
                content = {
                    Text(name.clone(), style = MaterialTheme::typography().title_medium);
                    Text(role.clone(), style = MaterialTheme::typography().body_small);
                },
            );
            Text("›");
        },
    );
}
```

Rust'ta `Modifier.weight(…)` ve `Modifier.align(…)` Kotlin'deki gibi, kapsam alıcısı olmadan yazılır.

## Tembel listeler

`LazyColumn`, `LazyRow`, tembel ızgaralar, kademeli ızgaralar ve `HorizontalPager`/`VerticalPager` yalnızca ekranda olanı oluşturur. Öğelere anahtar verin: liste değişince durumları (kaydırma yeri, hatırlanan değerler, animasyonlar) kendileriyle kalsın.

<!-- example: kr/layout/list.kr -->
```kotlin
package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

data class Contact(val id: Int, val name: String)

@Kompozable
fun ContactList(contacts: List<Contact>, onOpen: (Contact) -> Unit) {
    // Only the rows on screen are composed; the keys keep each row's state with its contact.
    LazyColumn(modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(vertical = 8.dp)) {
        item { Text("${contacts.size} contacts", modifier = Modifier.padding(16.dp)) }
        items(contacts, key = { it.id }) { contact ->
            Text(
                contact.name,
                modifier = Modifier.fillMaxWidth().clickable { onOpen(contact) }.padding(16.dp),
            )
        }
    }
}
```

Rust'ta listenin kurucusu `&mut LazyListScope` alır; Kotlin'in `items(list, key = { … })`'i `items_list(list, key = item_key(|item| …))` olur.

<!-- example: rs/layout/list.rs -->
```rust
use kompoz::foundation::lazy::item_key;
use kompoz::prelude::*;

#[derive(Clone, PartialEq, Debug)]
pub struct Contact {
    pub id: i32,
    pub name: String,
}

#[kompozable]
pub fn ContactList(contacts: Vec<Contact>, on_open: impl Fn(&Contact) + 'static) {
    // Only the rows on screen are composed; the keys keep each row's state with its contact.
    LazyColumn(
        modifier = Modifier.fill_max_size(),
        content_padding = PaddingValues::hv(0.dp(), 8.dp()),
        content = |list: &mut LazyListScope| {
            let count = contacts.len();
            list.item(content = { Text(format!("{count} contacts"), modifier = Modifier.padding(16.dp())) });
            list.items_list(
                contacts.clone(),
                key = item_key(|c: &Contact| c.id),
                item_content = |contact: &Contact| {
                    let contact = contact.clone();
                    Text(
                        contact.name.clone(),
                        modifier =
                            Modifier.fill_max_width().clickable(on_click = { on_open(&contact) }).padding(16.dp()),
                    );
                },
            );
        },
    );
}
```

## Fareyle kaydırma

Parmak, kalem, dokunmatik yüzeyin kaydırması ve tuşlar her yerde aynı kaydırır. Fare KompozR'ın seçimidir, çünkü Compose for desktop ona yalnızca tekerleği verir: `DesktopScrollType` bir şeyi tekerleğin mi (`Wheel`), birincil düğmeyle basıp sürüklemenin ve fırlatmasının mı (`Swipe`), yoksa ikisinin de mi (`WheelAndSwipe`) kaydıracağını söyler. Öntanımlı olarak yatay kaydırılanlar — `LazyRow`, `horizontalScroll`'lu bir `Row`, `HorizontalPager`, karuseller, yatay tembel ızgaralar — ikisini de alır, dikeyler yalnızca tekerleği (Compose for desktop'ınki: bir sayfada farenin sürüklemesi metin seçer, sürükle-bırakı başlatır).

- `LocalDesktopScrollConfig` bütün uygulama ya da bir parçası için bir `DesktopScrollConfig(horizontal, vertical)` sağlar;
- `Modifier.desktopScrollType(type, orientation = null)` onu bir bileşen ve içindekiler için, yerelin üstünde koyar (en yakını geçer).

Farenin sürüklemesi parmağınki gibi dokunma eşiğinden sonra başlar: kımıldamadan tıklamak bir öğeye yine tıklar, sürüklemek tıklamayı iptal eder; içerideki metin seçimi, metin alanı ve sürükle-bırak kaynağı kendi sürüklemelerini korur. Shift ile tekerlek yana kaydırır. Tekerleği alan yatay bir kaydırılan, imlecin altında dikey kayan bir şey yoksa (bir iletişim kutusu, sığan bir ekran) tekerleğin dikey dönüşüyle de kayar; kayan dikey bir sayfanın içinde de, bir pager'ın kayan sayfasının üstünde de tekerlek sayfanındır. Bir çekmecenin, alt sayfanın ya da pager'ın içeriğindeki satır, kendi yönüne giden fare sürüklemesini korur; o yöne kayamıyorsa (başındayken) çekmece açılır. Material'ın çekip yenilemesi farenin sürüklemesiyle çekilir (içindeki liste farenin sürüklemesini alır), tekerlekle asla.

<!-- example: kr/layout/mouse_scroll.kr -->
```kotlin
package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

// The whole app: vertical lists scroll by a mouse's drag too (a kiosk's touch-like feel); horizontal ones keep
// the default, the wheel and a drag.
@Kompozable
fun KioskScrolling(content: @Kompozable () -> Unit) {
    val config = DesktopScrollConfig(vertical = DesktopScrollType.WheelAndSwipe)
    CompositionLocalProvider(LocalDesktopScrollConfig provides config) {
        content()
    }
}

// One row of its own: only by a drag, the wheel left to the page around it.
@Kompozable
fun PhotoStrip(photos: List<String>) {
    LazyRow(
        modifier = Modifier.fillMaxWidth().desktopScrollType(DesktopScrollType.Swipe),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(photos) { photo ->
            Text(photo, modifier = Modifier.size(120.dp, 80.dp))
        }
    }
}
```

<!-- example: rs/layout/mouse_scroll.rs -->
```rust
use kompoz::prelude::*;

// The whole app: vertical lists scroll by a mouse's drag too (a kiosk's touch-like feel); horizontal ones keep
// the default, the wheel and a drag.
#[kompozable]
pub fn KioskScrolling(content: impl Fn() + 'static) {
    let config = DesktopScrollConfig(vertical = DesktopScrollType::WheelAndSwipe);
    KompozitionLocalProvider(&[LocalDesktopScrollConfig.provides(config)], content);
}

// One row of its own: only by a drag, the wheel left to the page around it.
#[kompozable]
pub fn PhotoStrip(photos: Vec<String>) {
    LazyRow(
        modifier = Modifier.fill_max_width().desktop_scroll_type(DesktopScrollType::Swipe),
        horizontal_arrangement = Arrangement::spaced_by(8.dp()),
        content = |row: &mut LazyListScope| {
            row.items_list(
                photos.clone(),
                item_content = |photo: &String| {
                    Text(photo.clone(), modifier = Modifier.size_wh(120.dp(), 80.dp()));
                },
            );
        },
    );
}
```

## Kendi yerleşiminiz

`Layout` bir ölçme politikası alır: çocukları kısıtlarla ölçün, sonra yerleştirin. Burada her çocuk bir üsttekinin bir basamak sağına gelir.

<!-- example: kr/layout/staircase.kr -->
```kotlin
package guide.layout

import dev.kompozr.graphics.Dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Layout
import dev.kompozr.ui.Modifier

// A layout of its own: each child one step to the right of the one above it.
@Kompozable
fun Staircase(step: Dp, modifier: Modifier = Modifier, content: @Kompozable () -> Unit) {
    Layout(content = content, modifier = modifier) { measurables, constraints ->
        // Measure each child once, as small as it likes.
        val placeables = measurables.map { it.measure(constraints.copy(minWidth = 0, minHeight = 0)) }
        val stepPx = step.roundToPx()
        val width = (placeables.maxOfOrNull { it.width } ?: 0) + stepPx * (placeables.size - 1).coerceAtLeast(0)
        val height = placeables.sumOf { it.height }
        layout(width, height) {
            var y = 0
            placeables.forEachIndexed { i, placeable ->
                placeable.placeRelative(x = i * stepPx, y = y)
                y += placeable.height
            }
        }
    }
}
```

<!-- example: rs/layout/staircase.rs -->
```rust
use kompoz::prelude::*;

// A layout of its own: each child one step to the right of the one above it.
#[kompozable]
pub fn Staircase(step: Dp, #[default(Modifier)] modifier: Modifier, content: impl Fn() + 'static) {
    Layout(
        content = content,
        modifier = modifier,
        measure_policy = measure_policy(move |scope, measurables, constraints| {
            // Measure each child once, as small as it likes.
            let loose = constraints.copy_max_dimensions();
            let placeables: Vec<Placeable> = measurables.iter().map(|m| m.measure(loose)).collect();
            let step_px = scope.round_to_px(step);
            let widest = placeables.iter().map(|p| p.width()).max().unwrap_or(0);
            let width = widest + step_px * (placeables.len() as i32 - 1).max(0);
            let height = placeables.iter().map(|p| p.height()).sum();
            scope.layout(width, height, move |s| {
                let mut y = 0;
                for (i, placeable) in placeables.iter().enumerate() {
                    s.place_relative(placeable, i as i32 * step_px, y);
                    y += placeable.height();
                }
            })
        }),
    );
}
```

## Akıcı ölçekleme

KompozR'ın kendi `dev.kompozr.scaling` paketi (Rust'ta `kompoz::scaling`, ön yüklemede) tek bir yerleşimin hem telefona
hem geniş masaüstü penceresine sıçramadan ve hiçbir şeyi kesmeden uymasını sağlar. Compose'un kendi API'leri olduğu
gibi kalır; bunlar yanlarına eklenir.

<!-- example: kr/layout/article.kr -->
```kotlin
package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.graphics.sp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.scaling.*
import dev.kompozr.ui.Modifier

// A page that scales with its window: padding and title between a floor and a ceiling, actions hidden by
// priority as the window narrows, lines no wider than reads well.
@Kompozable
fun ArticlePage(body: String, onShare: () -> Unit) {
    SmoothScaling {
        Column(
            modifier = Modifier.padding(fluid(8.dp, 24.dp)),
            verticalArrangement = Arrangement.spacedBy(fluid(8.dp, 16.dp)),
        ) {
            Text("Smooth scaling", fontSize = fluid(20.sp, 32.sp))
            AdaptiveRow(overflow = Overflow.HideByPriority) {
                Button(onClick = onShare, modifier = Modifier.overflowPriority(2)) { Text("Share") }
                OutlinedButton(onClick = {}, modifier = Modifier.overflowPriority(1)) { Text("Print") }
                TextButton(onClick = {}) { Text("Export") }
            }
            Text(body, modifier = Modifier.readableWidth(maxCharacters = 60))
        }
    }
}
```

<!-- example: rs/layout/article.rs -->
```rust
use kompoz::prelude::*;

// A page that scales with its window: padding and title between a floor and a ceiling, actions hidden by
// priority as the window narrows, lines no wider than reads well.
#[kompozable]
pub fn ArticlePage(body: String, on_share: impl Fn() + Clone + 'static) {
    SmoothScaling(
        content = move || {
            Column(
                modifier = Modifier.padding(fluid(8.dp(), 24.dp())),
                vertical_arrangement = Arrangement::spaced_by(fluid(8.dp(), 16.dp())),
                content = || {
                    Text("Smooth scaling", font_size = fluid_sp(20.sp(), 32.sp()));
                    AdaptiveRow(
                        overflow = Overflow::HideByPriority,
                        content = || {
                            Button(
                                on_click = on_share.clone(),
                                modifier = Modifier.overflow_priority(2),
                                content = || {
                                    Text("Share");
                                },
                            );
                            OutlinedButton(
                                on_click = || {},
                                modifier = Modifier.overflow_priority(1),
                                content = || {
                                    Text("Print");
                                },
                            );
                            TextButton(on_click = || {}, content = || Text("Export"));
                        },
                    );
                    Text(body.clone(), modifier = Modifier.readable_width(max_characters = 60));
                },
            );
        },
    );
}
```

- `SmoothScaling(policy) { … }` bir ekranı sarar. İçindekilere politikasını verir (`SmoothScalingDefaults.standard()`,
  `.phone()`, `.desktop()`, `.dense()` ya da her ayar için `SmoothScalingPolicy(minWidth = …, …)`) ve içeriğini asla
  kesmez: pencere içeriğin gerektirdiğinden küçükse içerik onun içinde kayar.
- `fluid(18.sp, 28.sp)` ve `fluid(8.dp, 24.dp)`: CSS'in `clamp()`'i gibi, pencerenin genişliğine göre politikanın
  `minWidth` ile `maxWidth` arasında, bir taban ile tavan arasında bir değer. Yazı politikanın `minTextSize`'ının altına
  inmez; kullanıcının yazı ölçeği onun üstüne uygulanır. Boşluklar `spacingScale`'i izler (`dense`'te 0,8).
- `currentSmoothWindowSizeClass()` Compose'un `WindowSizeClass`'ı, ama gecikmeli (histerezisli): bir yönde aşılan
  kırılma noktası ancak `hysteresis` (24 dp) ötesinde geri aşılır; 600 dp'nin üstünden sürüklenen pencerenin
  yerleşimi gidip gelmez. `rememberBreakpointIndex(value, breakpoints)` aynısını kendi kırılma noktalarınız için yapar.
- `Modifier.smoothReflow()`: bir yerleşim değişikliği (satırın sütun olması, bir bölmenin belirmesi) bir öğeyi
  kaydırdığında öğe yeni yerine sıçramaz, kayarak gider (`LookaheadScope` üzerinden bir yay). Yalnızca pencerenin
  kendi boyutlanmasını izleyen kayma canlandırılmaz. Politikanın `reflow = false`'ı bunu kapatır.
- `AdaptiveRow(overflow = …)`: öğeleri asla kaybolmayan bir satır: `Overflow.Wrap` (alt satırlara), `Overflow.Menu`
  (sığmayanlar bir "daha fazla" menüsüne geçer), `Overflow.Scroll` (yana kayar) ya da `Overflow.HideByPriority` (en
  düşük `Modifier.overflowPriority(…)` önce gider).
- Pencerenin en küçük boyutu gösterilen ekrandan gelir (`windowMinSize = WindowMinSize.FromContent`, varsayılan):
  hiçbir etiketinin alt satıra kaymadığı en dar genişlik (`maxLineLength` karaktere kadarki bir yazı etikettir ve tek
  satırda kalır; daha uzunu paragraftır ve sözcük aralarından kayabilir; içinde kırılabilecek bir yer olmayan 24
  karakterden uzun bir parça — bir dosyanın adı, bir bağlantı — sözcük değildir: içinden kırılır ve yer istemez) ve
  içeriğinin istediği en kısa yükseklik — bir
  kaydırıcının (`verticalScroll`, tembel bir liste) içindeki hiçbir şey kaydığı yükseklikten pay istemez, böylece kayan
  bir ekran çevresindekinin izin verdiği kadar kısaltılabilir. Gösterilen ekranı, küçük de olsa büyük de, izler.
  Wayland, X11, Windows ve macOS'ta pencereye verilir (ondan küçük bir pencere ona büyür); Android'de ve tarayıcıda
  yoktur, orada içerik kayar.
  `LocalSmoothScaling.current?.minimumSize()` onu okur. `WindowMinSize.Fixed(DpSize(…))` bir boyut koyar,
  `WindowMinSize.Unset` dokunmaz.
- `Modifier.minimumTargetSize()`: parmak altında en az 48 dp, fare altında 24 dp (son görülen işaretçi ya da
  politikanın `input`'u belirler). `Modifier.readableWidth(maxCharacters = 75)`: o kadar karakterden geniş olmaz.
- Değişirken başka bir satıra geçen bir metin (uzayan bir durum yazısı) altındakileri sıçratır; `SmoothText { … }` onun
  yerine kaymasını sağlar (5. bölüm, "Akıcı değişen metin").
- Pencere elle boyutlandırılırken kareler yetişir: Wayland'de her boyutun karesi gösterilmeden çizilir, X11'de pencere
  yöneticisi onu bekler (`_NET_WM_SYNC_REQUEST`), macOS'ta canlı boyutlandırma sırasında bir kare çizilir ve eskisi
  gerilmez, Windows'ta boyutlandırma döngüsünün içinde her boyut için bir kare çizilir.

Bir uygulamanın kabuğu da aynı biçimde ölçeklenir: `smoothNavigationSuiteType()` bir `NavigationSuiteScaffold`'a
biçimini verir, bir biçimden ötekine geçiş süzülür.

<!-- example: kr/layout/smooth_shell.kr -->
```kotlin
package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material.icons.core.Add
import dev.kompozr.material.icons.core.Email
import dev.kompozr.material.icons.core.Icons
import dev.kompozr.material.icons.core.Settings
import dev.kompozr.material.icons.core.Star
import dev.kompozr.material3.*
import dev.kompozr.material3.adaptive.navigation.suite.*
import dev.kompozr.runtime.*
import dev.kompozr.scaling.*
import dev.kompozr.ui.Modifier

// An app's shell that scales smoothly: a bar on a narrow window, a rail on a wider one where the screen fits beside
// it, the change gliding; the window can't be made smaller than the screen needs (its labels on one line, its cards
// whole, the button not over them).
@Kompozable
fun SmoothShell(onAdd: () -> Unit) {
    var tab by remember { mutableStateOf(0) }
    val tabs = listOf("Inbox" to Icons.Filled.Email, "Starred" to Icons.Filled.Star, "Settings" to Icons.Filled.Settings)
    SmoothScaling {
        // (the items take the same type: the suite's bar items or rail items)
        val type = smoothNavigationSuiteType()
        NavigationSuiteScaffold(
            navigationSuiteType = type,
            navigationItems = {
                tabs.forEachIndexed { i, (label, icon) ->
                    NavigationSuiteItem(selected = tab == i, onClick = { tab = i },
                                        icon = { Icon(icon, contentDescription = null) }, label = { Text(label) },
                                        navigationSuiteType = type)
                }
            },
        ) {
            Scaffold(floatingActionButton = { FloatingActionButton(onClick = onAdd) { Icon(Icons.Filled.Add, contentDescription = "Add") } }) { padding ->
                Column(
                    modifier = Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(padding).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Text("Three messages, one of them starred and two unread", style = MaterialTheme.typography.titleMedium)
                    for (n in 1..3) {
                        Card(modifier = Modifier.fillMaxWidth().height(120.dp)) { Text("Message $n", modifier = Modifier.padding(16.dp)) }
                    }
                }
            }
        }
    }
}
```

<!-- example: rs/layout/smooth_shell.rs -->
```rust
use kompoz::Icons;
use kompoz::prelude::*;
use std::rc::Rc;

// An app's shell that scales smoothly: a bar on a narrow window, a rail on a wider one where the screen fits beside
// it, the change gliding; the window can't be made smaller than the screen needs (its labels on one line, its cards
// whole, the button not over them).
#[kompozable]
pub fn SmoothShell(on_add: impl Fn() + Clone + 'static) {
    let mut tab = remember(mutable_state_of(0));
    SmoothScaling(
        content = {
            // (the items take the same type: the suite's bar items or rail items)
            let kind = smooth_navigation_suite_type();
            NavigationSuiteScaffold(
                navigation_suite_type = kind,
                navigation_items = {
                    let tabs = [
                        ("Inbox", Icons::Filled::Email()),
                        ("Starred", Icons::Filled::Star()),
                        ("Settings", Icons::Filled::Settings()),
                    ];
                    for (i, (label, icon)) in tabs.into_iter().enumerate() {
                        NavigationSuiteItem(
                            selected = tab == i,
                            on_click = {
                                tab = i;
                            },
                            icon = { VectorIcon(icon.clone(), None) },
                            label = Some(Rc::new(move || Text(label)) as Rc<dyn Fn()>),
                            navigation_suite_type = kind,
                        );
                    }
                },
                content = {
                    Scaffold(
                        floating_action_button = {
                            FloatingActionButton(
                                on_click = on_add.clone(),
                                content = { VectorIcon(Icons::Filled::Add(), Some("Add".to_string())) },
                            );
                        },
                        content = |padding: PaddingValues| {
                            Column(
                                modifier = Modifier
                                    .fill_max_size()
                                    .vertical_scroll(&remember_scroll_state())
                                    .padding_values(padding)
                                    .padding(16.dp()),
                                vertical_arrangement = Arrangement::spaced_by(16.dp()),
                                content = {
                                    Text(
                                        "Three messages, one of them starred and two unread",
                                        style = MaterialTheme::typography().title_medium,
                                    );
                                    for n in 1..=3 {
                                        Card(
                                            modifier = Modifier.fill_max_width().height(120.dp()),
                                            content =
                                                { Text(format!("Message {n}"), modifier = Modifier.padding(16.dp())) },
                                        );
                                    }
                                },
                            );
                        },
                    );
                },
            );
        },
    );
}
```

- `smoothNavigationSuiteType()`: dar (compact) genişlikte kısa bir çubuk (yükseklik dar ya da cihaz yarı katlıyken
  etiketleri simgelerin yanında), orta genişlikte daraltılmış geniş bir ray, 840 dp'den sonra genişletilmişi — boyut
  sınıflarının gecikmesiyle (histerezis) ve ray ancak ekran etiketleri bütün olarak yanına sığdığında (yoksa çubuk
  kalır). Pencerenin en küçük boyutu çubuğa göre bulunur: raylı geniş bir pencere de çubuğun izin verdiği kadar
  daraltılabilir.
- `SmoothScaling`'in içinde biçim değiştiren bir `NavigationSuiteScaffold` eski biçimin yerini yenisininkine yumuşakça
  geçirir (içeriğin genişliği ya da yüksekliği onu izler), yeni çubuk ya da ray kendi kenarından kayarak gelir;
  Material'ın uzamsal yayıyla. Animasyon süre ölçeğine (azaltılmış hareket: 0) uyulur. Pencerenin boyut sınıfı yalnızca
  gecikme payı aşılınca değişir: bir eşiğin üstünden sürükleme her piksel için değil, bir kez geçiş başlatır.
- En küçük boyut nasıl bulunur: en küçük iç ölçülerden (genişlik etiketler açıkken), yalnızca pencere onun altına
  küçülünce ya da içerik değişince yeniden; bir kaydırıcının ya da tembel bir listenin içindeki, kaydığı eksen boyunca
  bir şey istemez (karşısında yine ister: dikey bir kaydırıcıdaki geniş bir satır genişliğini). Bir
  `NavigationSuiteScaffold`, hangi biçimi gösterirse göstersin, en dar biçimine göre yanıt verir (içeriğinin
  gereksinimi ve çubuğun yeri); yanındaki — bir `ModalNavigationDrawer`'ın yaprağı — bununla karşılaştırılır.
- Pencerenin duruşu (`currentWindowAdaptiveInfo().windowPosture`) Android'de katlanabilir bir aygıtın katlarından gelir
  (`collectFoldingFeaturesAsState()`, aygıtın WindowManager eklentilerinden, Compose'unki gibi): pencereyi boydan boya
  geçen bir kat yarı açıkken masa üstü duruşu; her kat ya da menteşe sınırları ve pencereyi ayırıp ayırmadığı, örtüp
  örtmediğiyle `hingeList`'te. Başka yerlerde ve katı olmayan bir aygıtta varsayılan duruştur.

## Pikseller ve dp

Yazdığınız ölçüler dp (yoğunluktan bağımsız piksel) ve sp (kullanıcının yazı boyutunu izleyen dp) cinsindendir; ekranda olan ise pikseldir. Bir `Density`, bir dp'nin kaç piksel olduğunu (`density`) ve sp'nin ne kadar büyük olduğunu (`fontScale`) söyler. Pencereninki platformdan gelir (ölçek çarpanı: %200'lük bir ekranda 2, Android'in ekran yoğunluğu) ve `LocalDensity.current`'tır.

- `with(density) { … }` dönüştürür: `8.dp.toPx()` (bir `Float`), `8.dp.roundToPx()` (yerleşimin istediği gibi tam bir `Int`), `px.toDp()`, `16.sp.toPx()`, `dpSize.toSize()`. Rust'ta bunlar `Density`'nin yöntemleridir: `density.to_px(8.dp())`, `density.round_to_px(…)`, `density.to_dp(px)`.
- Çizim pikseldir: `Canvas` ve `drawBehind` bir `DrawScope` verir; o da bir `Density` olduğundan `4.dp.toPx()` orada `with` olmadan çalışır (Rust'ta `scope.to_px(4.dp())`); `size`'ı pikseldir.
- Yerleşim pikseldir: bir `Layout`'un ya da `layout { }`'un `Constraints`'i, `measure`, `placeRelative` ve verdikleri boyutlar tam piksellerdir; `MeasureScope` da bir `Density`'dir (yukarıdaki merdivende `step.roundToPx()`).
- İşaretçi girişi pikseldir: `pointerInput`'un konumları (`offset`, `change.position`), `size`'ı. Kapsamı üzerinde doğrudan `toDp()` çağırabileceğiniz bir `Density` değildir: `LocalDensity.current`'ı ondan önce alın (aşağıdaki gibi), ya da Rust'ta kapsamın `density()`'sini.
- Uzunluk alan değiştiriciler (`size`, `padding`, `offset`, `border`) dp alır; `Modifier.offset { IntOffset(x, y) }`, lambda biçimi, piksel alır (her karede değişen değerler için).

<!-- example: kr/layout/density.kr -->
```kotlin
package guide.layout

import kotlin.math.roundToInt
import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.Dp
import dev.kompozr.graphics.Offset
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.LocalDensity
import dev.kompozr.ui.Modifier
import dev.kompozr.ui.pointerInput

// Sizes are written in dp; pointer positions, drawing and layout are in pixels. The density converts.
@Kompozable
fun TapRuler() {
    val density = LocalDensity.current
    var tapped by remember { mutableStateOf("Tap the ruler") }
    Column {
        Text("24 dp = ${with(density) { 24.dp.roundToPx() }} px")
        Canvas(
            modifier = Modifier
                .size(240.dp, 48.dp)
                .pointerInput(Unit) {
                    detectTapGestures(onTap = { offset ->
                        // A tap's position is in pixels: toDp gives it in dp.
                        val x: Dp = with(density) { offset.x.toDp() }
                        tapped = "Tapped at ${x.value.roundToInt()} dp"
                    })
                },
        ) {
            // DrawScope is a Density: toPx gives the ticks' dp in this screen's pixels.
            val step = 24.dp.toPx()
            var x = 0f
            while (x <= size.width) {
                drawLine(Color.Gray, Offset(x, 0f), Offset(x, 12.dp.toPx()))
                x += step
            }
        }
        Text(tapped)
    }
}
```

<!-- example: rs/layout/density.rs -->
```rust
use kompoz::prelude::*;
use kompoz::ui::draw::DrawScope;

// Sizes are written in dp; pointer positions, drawing and layout are in pixels. The density converts.
#[kompozable]
pub fn TapRuler() {
    let density = LocalDensity.current();
    let tapped = remember(mutable_state_of(String::from("Tap the ruler")));
    let shown = tapped.clone();
    let on_tap = move |s: PointerInputScope| {
        let shown = shown.clone();
        async move {
            s.detect_tap_gestures()
                .on_tap(move |offset: Offset| {
                    // A tap's position is in pixels: to_dp gives it in dp.
                    let x = density.to_dp(offset.x);
                    shown.set(format!("Tapped at {} dp", x.value() as i32));
                })
                .await
        }
    };
    Column(
        content = {
            Text(format!("24 dp = {} px", density.round_to_px(24.dp())));
            Canvas(
                Modifier.size_wh(240.dp(), 48.dp()).pointer_input((), on_tap),
                on_draw = |scope: &mut DrawScope| {
                    // DrawScope is a Density: to_px gives the ticks' dp in this screen's pixels.
                    let step = scope.to_px(24.dp());
                    let (width, tick) = (scope.size().width, scope.to_px(12.dp()));
                    let mut x = 0.0;
                    while x <= width {
                        scope.draw_line(Color::Gray, Offset::new(x, 0.0), Offset::new(x, tick));
                        x += step;
                    }
                },
            );
            Text(tapped.get());
        },
    );
}
```

Nerede önemli: bir işaretçinin konumuyla karşılaştırdığınız ya da seçtiğiniz bir boyutta çizdiğiniz şey, gösterildiği yerin yoğunluğuyla bir kez dönüştürülmelidir; bir test istediği yoğunluğu verebilir (`LocalDensity provides Density(2f)`), bu örneğin testinin yaptığı gibi.

Compose'daki davranışlarıyla bunlar da vardır: `FlowRow`/`FlowColumn`, `FlexBox`, `Grid`, `BoxWithConstraints`, `SubcomposeLayout`, iç ölçüler, hizalama çizgileri, `LookaheadScope`, pencere kenar boşlukları, sağdan sola yerleşim, Android'in savurma eğrisi ve esneyen aşırı kaydırmasıyla kaydırma, iç içe kaydırma, yapışma.
