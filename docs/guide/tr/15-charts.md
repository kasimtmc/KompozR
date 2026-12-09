# 15. Çizelgeler

`kompoz-vico`, [Vico](https://github.com/patrykandpatrick/vico) 3.x'in Compose Multiplatform modülünün API'siyle çizgi ve sütun çizelgeleri çizer. Adları prelude'dadır; Kotlin'de `plyg.kompozr.vico` paketindedir.

## Bir çizelge ve verisi

Bir çizelgenin üç parçası vardır:

- **Veri**: bir `CartesianChartModelProducer`; `runTransaction` verisini yenisiyle değiştirir. `columnSeries` ve `lineSeries` (Vico 3.2'nin `columnModel` ve `lineModel` adları da) bir katmanın serilerini, `extras` ise çizelgenin lambdalarının onların yanında okuduklarını ekler.
- **Çizelge**: üst üste çizilen katmanları ve eksenleriyle `rememberCartesianChart`. Her katman, kendi türündeki verilerden önceki katmanların almadığı ilkini alır.
- **Ev sahibi**: `CartesianChartHost` çizelgeyi yerleştirip çizer; `chartAreaHeight` ya da değiştirici başka bir şey söylemedikçe eksenleri arasında 200 dp yüksekliktedir. Veri yokken `placeholder` içeriğini gösterir.

<!-- example: kt/charts/sales.kt -->
```kotlin
package guide.charts

import plyg.kompozr.foundation.fillMaxWidth
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.dp
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier
import plyg.kompozr.vico.*

// What the bottom axis calls the x-values, kept beside the data.
val MonthNames = ExtraStore.Key<List<String>>()

@Kompozable
fun SalesChart(modifier: Modifier = Modifier) {
    val modelProducer = remember { CartesianChartModelProducer() }
    LaunchedEffect(Unit) {
        modelProducer.runTransaction {
            columnSeries {
                series(5, 6, 4, 8)
                series(3, 2, 4, 5)
            }
            lineSeries { series(6, 7.5, 7, null) }
            extras { it[MonthNames] = listOf("Jan", "Feb", "Mar", "Apr") }
        }
    }
    CartesianChartHost(
        chart = rememberCartesianChart(
            // The columns of one month on one another.
            rememberColumnCartesianLayer(
                ColumnCartesianLayer.ColumnProvider.series(
                    rememberLineComponent(fill = Fill(Color(0xFF6750A4)), thickness = 16.dp),
                    rememberLineComponent(fill = Fill(Color(0xFFB69DF8)), thickness = 16.dp),
                ),
                stackKeyProvider = ColumnCartesianLayer.StackKeyProvider.Stacked,
            ),
            // The plan over them; April has none yet, so the line ends in March.
            rememberLineCartesianLayer(
                LineCartesianLayer.LineProvider.series(
                    LineCartesianLayer.rememberLine(
                        fill = LineCartesianLayer.LineFill.single(Fill(Color(0xFFEF6C00))),
                        interpolator = LineCartesianLayer.Interpolator.cubic(),
                    )
                )
            ),
            startAxis = VerticalAxis.rememberStart(valueFormatter = CartesianValueFormatter.decimal(suffix = "k")),
            bottomAxis = HorizontalAxis.rememberBottom(
                valueFormatter = { context, x, _ -> context.extraStore[MonthNames][x.toInt()] }
            ),
        ),
        modelProducer = modelProducer,
        modifier = modifier.fillMaxWidth(),
    )
}
```

<!-- example: rs/charts/sales.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;
use std::sync::LazyLock;

// What the bottom axis calls the x-values, kept beside the data.
static MONTH_NAMES: LazyLock<ExtraStoreKey<Vec<String>>> = LazyLock::new(ExtraStoreKey::new);

#[kompozable]
pub fn SalesChart(#[default(Modifier)] modifier: Modifier) {
    let model_producer = remember(CartesianChartModelProducer::new);
    let producer = model_producer.clone();
    LaunchedEffect((), async move {
        producer
            .run_transaction(|t| {
                t.column_series(|s| {
                    s.series([5, 6, 4, 8]);
                    s.series([3, 2, 4, 5]);
                });
                t.line_series(|s| s.series([Some(6.0), Some(7.5), Some(7.0), None]));
                t.extras(|e| e.set(*MONTH_NAMES, ["Jan", "Feb", "Mar", "Apr"].map(String::from).to_vec()));
            })
            .await;
    });
    let month = |context: &CartesianMeasuringContext, x: f64, _: Option<AxisPositionVertical>| {
        context.extra_store().get(*MONTH_NAMES)[x as usize].clone()
    };
    CartesianChartHost(
        remember_cartesian_chart(
            vec![
                // The columns of one month on one another.
                remember_column_cartesian_layer(
                    column_provider = series_column_provider(vec![
                        remember_line_component(fill = VicoFill(Color(0xFF6750A4u32)), thickness = 16.dp()),
                        remember_line_component(fill = VicoFill(Color(0xFFB69DF8u32)), thickness = 16.dp()),
                    ]),
                    stack_key_provider = Rc::new(StackedStackKeyProvider),
                ),
                // The plan over them; April has none yet, so the line ends in March.
                remember_line_cartesian_layer(
                    line_provider = series_line_provider(vec![remember_line(
                        fill = single_line_fill(Color(0xFFEF6C00u32)),
                        interpolator = cubic_interpolator(),
                    )]),
                ),
            ],
            start_axis = Some(remember_start_axis(value_formatter = decimal_value_formatter(suffix = "k".to_string()))),
            bottom_axis = Some(remember_bottom_axis(value_formatter = Rc::new(month))),
        ),
        model_producer,
        modifier = modifier.fill_max_width(),
    );
}
```

`null` (Rust'ta `None` ya da NaN) bir boşluktur: çizgi orada kesilir, sütun çizilmez. `series(x = …, y = …)` değerleri kendi x değerlerinize koyar; bunların en çok dört ondalık basamağı olabilir. Değişmeyen veri için üretici gerekmez: ev sahibine onun yerine bir `CartesianChartModel` verin.

Vico'nun bir türün içine koyduğu adlar Rust'ta kendi başına bir işlev ya da türdür: `VerticalAxis.ItemPlacer.step(…)` `step_item_placer(…)`, `LineCartesianLayer.LineFill.single(…)` `single_line_fill(…)`, `LineCartesianLayer.Point` `LineCartesianLayerPoint` olur.

## Çizgiler

`LineCartesianLayer.rememberLine` şunları alır:

- `fill` ve `areaFill`: tek dolgu (`single`), bir y değerinin üstünde ve altında birer dolgu (`double`) ya da y'ye göre karışan renkler (`colorScale { Color.Blue at 0; Color.Red at 30 }`). Alan, çizgi ile `splitY` arasındadır; `splitY` varsayılan olarak 0'dır.
- `stroke`: `Continuous` (kesintisiz) ya da `Dashed` (kesikli).
- `interpolator`: `Sharp` (düz), `cubic()` ya da `catmullRom()`.
- `pointProvider`; konumu, biçimleyicisi ve dönüşüyle `dataLabel`.

## Sütunlar

`rememberColumnCartesianLayer` serilerin sütunlarını yan yana çizer. `StackKeyProvider.Stacked` aynı x'tekileri üst üste koyar, eksi değerler 0'dan aşağı iner; kendi `StackKeyProvider`'ınız aynı anahtarı verdiği serileri üst üste koyar (`series(…, key = "2025")`). Uygulamanın kendi `ColumnProvider`'ı sütunu değerine göre seçebilir.

## Aralıklar

Bir katman verisini 0'dan, veri 0'ın altına iniyorsa oradan başlayarak gösterir; `CartesianLayerRangeProvider.fixed(minY = …, maxY = …)` uçları belirler, uygulamanın kendi sağlayıcısı da hesaplayabilir. İki katman, her birine bir `verticalAxisPosition` verilmedikçe tek ölçeği paylaşır; verilince baş eksende birinin, son eksende öbürünün değerleri olur. Böyle bir katmanın `colorScale`'i de aynı konumu alır.

## Eksenler

`VerticalAxis.rememberStart` ve `rememberEnd`, `HorizontalAxis.rememberTop` ve `rememberBottom` şunları alır:

- parçaları: `line`, `tick`, `guideline`, `label`; istenmeyen için `null`;
- `valueFormatter`: `CartesianValueFormatter.decimal(…)`, `yPercent(…)` ya da bir lambda;
- `itemPlacer`: etiketlerin yeri. Dikey eksenlerde `step` ve `count`, yataylarda `aligned`, `segmented` (çizgiler değerlerin arasında) ve `extremes` vardır;
- `size`: `BaseAxis.Size.Auto(min, max)`, `Fixed` ya da `Text` (o metin kadar geniş);
- eksenin yanında ya da ucunda `titleComponent` ve `title`; `labelRotationDegrees`.

Baş ve son, yerleşim yönünü izler: sağdan solayken bütün çizelge aynalanır.

## Renkler

`ProvideVicoTheme` başkalarını vermedikçe bir çizelgenin renkleri Vico'nun açık ya da koyu renkleridir. `ProvideVicoTheme(rememberM3VicoTheme()) { … }` renkleri Material temasından alır.

Vico'nun `Fill` ve `Insets` adları, Compose'un `Fill`'i (çizim biçemi) ve pencere boşluklarının `Insets`'iyle aynıdır. Kotlin'de dosyanın içe aktarması belirler: `import plyg.kompozr.vico.Fill` ya da `import plyg.kompozr.vico.*`, `Fill`'i Vico'nunki yapar. Bu ada sahip başka bir paket de bütünüyle içe aktarılmışsa derleyici adıyla içe aktarmanızı ister. Rust'ta prelude'daki adları `VicoFill` ve `VicoInsets`'tir.

Çizelgenin içeriği genişliğine sığdırılır: ne kadar değer olursa olsun hepsi gösterilir, sığmayacak etiketler atlanır. Vico'da olup KompozR'da henüz olmayanlar (kaydırma ve yakınlaştırma, işaretleyiciler, göstergeler, canlandırılan değişimler, mum ve pasta çizelgeleri) [bilinen sınırlarda](../../limits.tr.md#çizelgeler) yazılıdır.
