# 3. Yerleşim

Yerleşim Compose'unkidir: kısıtlar aşağı iner, ölçüler yukarı çıkar, her düğüm bir geçişte bir kez ölçülür, ölçmek yerleştirmekten ayrıdır. Konumlar ve ölçüler piksel cinsindendir; `Dp` ve `Sp` kendi türleridir, yoğunlukla dönüştürülür.

## Satırlar, sütunlar ve kutular

`Row` ve `Column` çocuklarını art arda, `Box` üst üste dizer. `Arrangement` onları ana eksen boyunca aralar, `Alignment` öbür eksende yerleştirir, `Modifier.weight` artan yeri paylaştırır.

<!-- example: kt/layout/profile.kt -->
```kotlin
package guide.layout

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.CircleShape
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Alignment
import plyg.kompozr.ui.Modifier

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

<!-- example: kt/layout/list.kt -->
```kotlin
package guide.layout

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier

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

<!-- example: kt/layout/mouse_scroll.kt -->
```kotlin
package guide.layout

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier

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

<!-- example: kt/layout/staircase.kt -->
```kotlin
package guide.layout

import plyg.kompozr.graphics.Dp
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Layout
import plyg.kompozr.ui.Modifier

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

Compose'daki davranışlarıyla bunlar da vardır: `FlowRow`/`FlowColumn`, `FlexBox`, `Grid`, `BoxWithConstraints`, `SubcomposeLayout`, iç ölçüler, hizalama çizgileri, `LookaheadScope`, pencere kenar boşlukları, sağdan sola yerleşim, Android'in savurma eğrisi ve esneyen aşırı kaydırmasıyla kaydırma, iç içe kaydırma, yapışma.
