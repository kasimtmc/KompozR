# 6. Grafik ve animasyon

## Çizim

`Canvas` (ve `Modifier.drawBehind`, `drawWithContent`, `drawWithCache`) bir `DrawScope` verir: çizgiler, dikdörtgenler, daireler, yaylar, yollar, resimler, metin, renk geçişleri; öğenin boyutunda, piksel cinsinden. KompozR'ın GPU çizicisi bunları Vulkan, Metal ya da WebGPU ile; kenarları yumuşatılmış yollar, bulanık gölgeler, katmanlar ve karıştırma kiplerine kadar çizer.

<!-- example: kt/graphics_animation/gauge.kt -->
```kotlin
package guide.graphics

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp

// A Canvas draws with DrawScope's functions, in pixels of its size.
@Composable
fun Gauge(fraction: Float) {
    Canvas(modifier = Modifier.size(96.dp)) {
        val width = 8.dp.toPx()
        drawCircle(Color.LightGray, radius = size.minDimension / 2 - width / 2, style = Stroke(width))
        drawArc(
            Color(0xFF6750A4),
            startAngle = -90f,
            sweepAngle = 360f * fraction,
            useCenter = false,
            topLeft = Offset(width / 2, width / 2),
            size = Size(size.width - width, size.height - width),
            style = Stroke(width, cap = StrokeCap.Round),
        )
    }
}
```

Rust'ta `DrawScope`'un yöntemleri Kotlin'in adlı bağımsız değişkenlerini `named_args!` ile alır (çizim kapanışı bir `#[kompozable]` gövdesi değildir); bir `Stroke`, `.into()` ile `style` olur.

<!-- example: rs/graphics_animation/gauge.rs -->
```rust
use kompoz::prelude::*;
use kompoz::ui::draw::DrawScope;

// A Canvas draws with DrawScope's methods, in pixels of its size.
#[kompozable]
pub fn Gauge(fraction: f32) {
    Canvas(
        Modifier.size(96.dp()),
        on_draw = move |scope: &mut DrawScope| {
            let width = scope.to_px(8.dp());
            let size = scope.size();
            named_args!(scope.draw_circle(
                Color::LightGray,
                radius = size.min_dimension() / 2.0 - width / 2.0,
                style = Stroke(width).into(),
            ));
            named_args!(scope.draw_arc(
                Color(0xFF6750A4_i64),
                -90.0,
                360.0 * fraction,
                false,
                top_left = Offset::new(width / 2.0, width / 2.0),
                size = Size::new(size.width - width, size.height - width),
                style = Stroke(width, cap = StrokeCap::Round).into(),
            ));
        },
    );
}
```

`graphicsLayer` (saydamlık, ölçek, döndürme, kırpma, gölgeler, çizim efektleri), `Path` ve işlemleri, `ImageVector` ve Android'in vektör çizimleri, `ImageBitmap` (PNG, JPEG, WebP) ve renk uzayları Compose'daki gibi vardır.

## Animasyon

`animate*AsState`, hedefi her değiştiğinde bir değeri hedefine doğru canlandırır; `AnimatedVisibility` içeriği canlandırarak gösterip gizler.

<!-- example: kt/graphics_animation/expand.kt -->
```kotlin
package guide.graphics

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

@Composable
fun ExpandingCard() {
    var open by remember { mutableStateOf(false) }
    // A value animated to its target whenever the target changes.
    val color by animateColorAsState(if (open) Color(0xFFD0BCFF) else Color(0xFFE7E0EC), tween(300))
    val padding by animateDpAsState(if (open) 24.dp else 12.dp)
    Column(
        modifier = Modifier.testTag("card").background(color).clickable { open = !open }.padding(padding),
    ) {
        Text("Details")
        // Content that comes in and goes out with a transition (fade and expand by default).
        AnimatedVisibility(visible = open) {
            Text("Shown when open")
        }
    }
}
```

Animasyon özelliği paylaşılır; bu yüzden Rust'ta `Arc` olarak verilir (`Arc::new(tween(300))`):

<!-- example: rs/graphics_animation/expand.rs -->
```rust
use kompoz::prelude::*;
use std::sync::Arc;

#[kompozable]
pub fn ExpandingCard() {
    let open = remember(|| mutable_state_of(false));
    // A value animated to its target whenever the target changes.
    let color = animate_color_as_state(
        if open.get() { Color(0xFFD0BCFF_i64) } else { Color(0xFFE7E0EC_i64) },
        Arc::new(tween(300)),
    );
    let padding = animate_dp_as_state(if open.get() { 24.dp() } else { 12.dp() });
    Column(
        modifier = Modifier
            .test_tag("card")
            .background(color.get())
            .clickable(on_click = || open.set(!open.get()))
            .padding(padding.get()),
        content = move || {
            Text("Details");
            // Content that comes in and goes out with a transition (fade and expand by default).
            AnimatedVisibility(open.get(), content = |_| Text("Shown when open"));
        },
    );
}
```

Compose'un animasyonunun hepsi vardır: `Animatable`, `updateTransition` ve `rememberInfiniteTransition`, yaylar, tween'ler, anahtar kareler ve sönümlenme, `AnimatedContent`, `Crossfade`, `animateContentSize`, ortak öğeler (`SharedTransitionLayout`), canlandırılmış vektör çizimleri. Animasyonlar kare saatinde çalışır; bu yüzden sınamalar onları kare kare ilerletir (12. bölüm).
