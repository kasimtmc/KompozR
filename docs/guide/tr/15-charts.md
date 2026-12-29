# 15. Çizelgeler

`kompoz-vico`, [Vico](https://github.com/patrykandpatrick/vico) 3.x'in Compose Multiplatform modülünün API'siyle çizgi, sütun ve mum çizelgeleri ile pastalar çizer. Adları ön yüklemededir; Kotlin'de `dev.kompozr.vico` paketindedir.

## Bir çizelge ve verisi

Bir çizelgenin üç parçası vardır:

- **Veri**: bir `CartesianChartModelProducer`; `runTransaction` verisini yenisiyle değiştirir. `columnSeries` ve `lineSeries` (Vico 3.2'nin `columnModel` ve `lineModel` adları da) bir katmanın serilerini, `extras` ise çizelgenin lambdalarının onların yanında okuduklarını ekler.
- **Çizelge**: üst üste çizilen katmanları ve eksenleriyle `rememberCartesianChart`. Her katman, kendi türündeki verilerden önceki katmanların almadığı ilkini alır.
- **Ev sahibi**: `CartesianChartHost` çizelgeyi yerleştirip çizer; `chartAreaHeight` ya da değiştirici başka bir şey söylemedikçe eksenleri arasında 192 dp yüksekliktedir. Veri yokken `placeholder` içeriğini gösterir.

<!-- example: kr/charts/sales.kr -->
```kotlin
package guide.charts

import dev.kompozr.foundation.fillMaxWidth
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.vico.*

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

Vico'nun `Fill` ve `Insets` adları, Compose'un `Fill`'i (çizim biçemi) ve pencere boşluklarının `Insets`'iyle aynıdır. Kotlin'de dosyanın içe aktarması belirler: `import dev.kompozr.vico.Fill` ya da `import dev.kompozr.vico.*`, `Fill`'i Vico'nunki yapar. Bu ada sahip başka bir paket de bütünüyle içe aktarılmışsa derleyici adıyla içe aktarmanızı ister. Rust'ta ön yüklemedeki adları `VicoFill` ve `VicoInsets`'tir.

## Kaydırma ve yakınlaştırma

İçeriği alanından geniş olan bir çizelge kayar: sürüklenir, fırlatılır, fareyle de. `rememberVicoScrollState` nereden başlayacağını (`initialScroll = Scroll.Absolute.End`), veri büyüdüğünde nereye gideceğini (`autoScroll`, `autoScrollCondition = AutoScrollCondition.OnModelGrowth`) ve bir fırlatmanın `xSnapStep`'in bir katında durup durmayacağını belirler; `scrollEnabled = false` bütün içeriği genişliğe sığdırır. Koddan `scrollState.scroll(…)` ve `animateScroll(…)`, çizelge yerleştirildikten sonra bir yere (`Scroll.Absolute.Start`, `End`, `x(…)`, `pixels(…)`) ya da bir uzaklık kadar (`Scroll.Relative.x(…)`, `pixels(…)`) gider.

`rememberVicoZoomState` yakınlaştırmayı belirler: `initialZoom`, iki parmağın ve fare tekerleğinin onu aralarında değiştirdiği `minZoom` ve `maxZoom`. `Zoom.Content` içeriği genişliğe sığdırır, `Zoom.fixed(f)` bir çarpandır, `Zoom.x(n)` `n` x birimi gösterir; `Zoom.min` ve `Zoom.max` ikisinden birini seçer. Öntanımlı olarak içerik en az çizelge kadar geniştir ve on katına dek büyüyebilir. `zoomState.zoom(…)` ve `animateZoom(…)` koddan yakınlaştırır.

## İşaretleyiciler, göstergeler, süslemeler

Bir `marker` (`rememberDefaultCartesianMarker`: `label`, bir `valueFormatter`, her değerin üstünde bir `indicator`, bir `guideline`) çizelgeye basılan yerde gösterilir. Ne zaman gösterileceğini `markerController` söyler: `CartesianMarkerController.rememberShowOnPress()` (öntanımlı), fare için `rememberShowOnHover()` ya da `rememberToggleOnTap()`. `persistentMarkers = { marker at 5 }` hep duran işaretleyiciler gösterir; bir `markerVisibilityListener` işaretleyicinin gösterildiğini, yer değiştirdiğini ve gizlendiğini duyar.

`legend`, ögeleri `LegendItem(icon, labelComponent, label)` olan `rememberHorizontalLegend` ya da `rememberVerticalLegend` alır. `decorations` katmanlarla birlikte çizilir: `HorizontalLine(y = { … }, line = …)` ve `HorizontalBox(y = { 10.0..20.0 }, box = …)`, bir `labelComponent`'leri varsa etiketli. `fadingEdges = rememberFadingEdges()` içeriği, ötesine kaydırıldığı kenarlarda soldurur.

<!-- example: kr/charts/visits.kr -->
```kotlin
package guide.charts

import dev.kompozr.foundation.fillMaxWidth
import dev.kompozr.graphics.CircleShape
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.vico.*

// A month of visits: wider than the screen, so the chart scrolls and zooms.
val DailyVisits = listOf(
    12, 15, 11, 18, 22, 19, 25, 24, 21, 27, 30, 28, 26, 31, 35,
    33, 29, 32, 38, 41, 37, 34, 39, 43, 40, 36, 42, 46, 44, 48,
)

@Kompozable
fun VisitsChart(modifier: Modifier = Modifier) {
    val model = remember { CartesianChartModel(ColumnCartesianLayerModel.build { series(DailyVisits) }) }
    // Shown on the last day at first; ten days in view.
    val scrollState = rememberVicoScrollState(initialScroll = Scroll.Absolute.End)
    val zoomState = rememberVicoZoomState(initialZoom = Zoom.x(10.0))
    val label = rememberTextComponent()
    val marker = rememberDefaultCartesianMarker(
        label = label,
        valueFormatter = DefaultCartesianMarker.ValueFormatter.default(decimalCount = 0, suffix = " visits"),
        guideline = rememberLineComponent(Fill(Color.Gray), 1.dp),
    )
    CartesianChartHost(
        chart = rememberCartesianChart(
            rememberColumnCartesianLayer(
                ColumnCartesianLayer.ColumnProvider.series(
                    rememberLineComponent(fill = Fill(Color(0xFF00897B)), thickness = 12.dp)
                )
            ),
            startAxis = VerticalAxis.rememberStart(),
            bottomAxis = HorizontalAxis.rememberBottom(valueFormatter = { _, x, _ -> "${x.toInt() + 1}" }),
            // Where a column is pressed, and on the best day always.
            marker = marker,
            persistentMarkers = { marker at DailyVisits.indexOf(DailyVisits.max()) },
            // The goal as a line, and what the colors are.
            decorations = listOf(
                HorizontalLine(y = { 30.0 }, line = rememberLineComponent(Fill(Color.Red), 1.dp), labelComponent = label)
            ),
            legend = rememberHorizontalLegend(
                items = { add(LegendItem(ShapeComponent(Fill(Color(0xFF00897B)), CircleShape), label, "Visits")) }
            ),
            fadingEdges = rememberFadingEdges(),
        ),
        model = model,
        modifier = modifier.fillMaxWidth(),
        scrollState = scrollState,
        zoomState = zoomState,
    )
}
```

<!-- example: rs/charts/visits.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;
use std::sync::Arc;

// A month of visits: wider than the screen, so the chart scrolls and zooms.
pub const DAILY_VISITS: [i32; 30] = [
    12, 15, 11, 18, 22, 19, 25, 24, 21, 27, 30, 28, 26, 31, 35, 33, 29, 32, 38, 41, 37, 34, 39, 43, 40, 36, 42, 46, 44,
    48,
];

#[kompozable]
pub fn VisitsChart(#[default(Modifier)] modifier: Modifier) {
    let model = remember({
        let columns = ColumnCartesianLayerModel::build(|s| s.series(DAILY_VISITS));
        CartesianChartModel::new(vec![Arc::new(columns)], ExtraStore::new())
    });
    // Shown on the last day at first; ten days in view.
    let scroll_state = remember_vico_scroll_state(initial_scroll = Rc::new(<dyn AbsoluteScroll>::End));
    let zoom_state = remember_vico_zoom_state(initial_zoom = x_zoom(10.0));
    let label = remember_text_component();
    let marker = remember_default_cartesian_marker(
        label.clone(),
        value_formatter = default_marker_value_formatter(decimal_count = 0, suffix = " visits".to_string()),
        guideline = Some(remember_line_component(fill = VicoFill(Color::Gray), thickness = 1.dp())),
    );
    let best = DAILY_VISITS.iter().enumerate().max_by_key(|(_, v)| **v).map_or(0, |(i, _)| i);
    let on_best = marker.clone();
    let icon: Rc<dyn Component> =
        Rc::new(ShapeComponent(fill = VicoFill(Color(0xFF00897Bu32)), shape = Arc::new(CircleShape)));
    let legend_label = label.clone();
    CartesianChartHostOfModel(
        remember_cartesian_chart(
            vec![remember_column_cartesian_layer(
                column_provider = series_column_provider(vec![remember_line_component(
                    fill = VicoFill(Color(0xFF00897Bu32)),
                    thickness = 12.dp(),
                )]),
            )],
            start_axis = Some(remember_start_axis()),
            bottom_axis = Some(remember_bottom_axis(
                value_formatter = Rc::new(|_: &CartesianMeasuringContext, x: f64, _: Option<AxisPositionVertical>| {
                    format!("{}", x as i32 + 1)
                }),
            )),
            // Where a column is pressed, and on the best day always.
            marker = Some(marker),
            persistent_markers =
                Some(Rc::new(move |s: &mut PersistentMarkerScope, _: &ExtraStore| s.at(&on_best, best as i32))),
            // The goal as a line, and what the colors are.
            decorations = vec![Rc::new(HorizontalLine(
                |_: &ExtraStore| 30.0,
                remember_line_component(fill = VicoFill(Color::Red), thickness = 1.dp()),
                label_component = Some(label),
            )) as Rc<dyn Decoration>],
            legend = Some(remember_horizontal_legend(move |s: &mut AdditionScope<LegendItem>, _: &ExtraStore| {
                s.add(LegendItem(icon.clone(), legend_label.clone(), "Visits".into()))
            })),
            fading_edges = Some(remember_fading_edges()),
        ),
        model,
        modifier = modifier.fill_max_width(),
        scroll_state = scroll_state,
        zoom_state = zoom_state,
    );
}
```

## Canlandırma

Verinin bir değişimi canlandırılır: sütunlar büyüyüp küçülür, çizgiler yeni değerlerine gider; ev sahibinin `animationSpec`'i boyunca (öntanımlı 500 ms; `null` yeni veriyi hemen gösterir). İlk veri de `initialAnimationSpec` boyunca canlandırılır (öntanımlı olarak `animationSpec`; `null` onu hemen gösterir). Nasıl canlandırılacağını bir katmanın `drawingModelInterpolator`'ı söyler: `CartesianLayerDrawingModelInterpolator.line(sweep = true)` çizgiyi baştan çizerek getirir.

## Mumlar

`rememberCandlestickCartesianLayer` her x için bir mum çizer: gövdesi açılış fiyatından kapanışa, fitilleri en düşüğe ve en yükseğe. Veri `candlestickSeries(x, opening, closing, low, high)`'tır (`x` olmadan sıra numaraları). `CandlestickCartesianLayer.CandleProvider.absolute(bullish, neutral, bearish)` mumu açılıştan kapanışa değişime göre, `absoluteRelative(…)` bir önceki kapanıştan değişime göre de seçer; `Candle.sharpFilledCandle(color)` ve `sharpHollowCandle(color)` Vico'nun mumlarıdır, öntanımlı olarak temanın renklerinde.

## Pastalar

Bir pastanın kendi ev sahibi ve verisi vardır: bir `PieChartModelProducer` ile `PieChartHost(rememberPieChart(…), modelProducer)`; değerleri `runTransaction { pieModel { series(…) } }` verir. `rememberPieChart` şunları alır:

- `sliceProvider`: `PieChart.Slice(fill, strokeFill, strokeThickness, offsetFromCenter, label)`'lardan `PieChart.SliceProvider.series(…)`, öntanımlı olarak temanın renkleri;
- `valueFormatter`'ın yazdığı `PieChart.SliceLabel.Inside()` ya da `Outside()` (metne bir çizgiyle) etiketler;
- dilimler arasında `spacing`, `outerSize` (`PieSize.Outer.Fill` ya da `fixed(…)`) ve `innerSize` (`PieSize.Inner.Zero` ya da `fixed(…)`: halka);
- `legend`.

`rememberPieRotationState(rotationEnabled = true)` kullanıcının onu döndürmesini sağlar; değerlerin değişimi, ilkleri de (`animateIn`) canlandırılır.

<!-- example: kr/charts/budget.kr -->
```kotlin
package guide.charts

import dev.kompozr.foundation.fillMaxWidth
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.dp
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.vico.*

val BudgetColors = listOf(Color(0xFF3949AB), Color(0xFF00897B), Color(0xFFF4511E))

@Kompozable
fun BudgetChart(modifier: Modifier = Modifier) {
    val modelProducer = remember { PieChartModelProducer() }
    LaunchedEffect(Unit) {
        modelProducer.runTransaction { pieModel { series(50, 30, 20) } }
    }
    val label = rememberTextComponent()
    PieChartHost(
        chart = rememberPieChart(
            sliceProvider = PieChart.SliceProvider.series(
                BudgetColors.map { color -> PieChart.Slice(Fill(color), label = PieChart.SliceLabel.Outside(label)) }
            ),
            spacing = 2.dp,
            // A donut: the hole 80 dp across.
            innerSize = PieSize.Inner.fixed(80.dp),
            valueFormatter = { _, value, _ -> "${value.toInt()}%" },
        ),
        modelProducer = modelProducer,
        modifier = modifier.fillMaxWidth(),
        // Dragged around, it turns.
        rotationState = rememberPieRotationState(rotationEnabled = true),
    )
}
```

<!-- example: rs/charts/budget.rs -->
```rust
use kompoz::prelude::*;
use std::rc::Rc;

#[kompozable]
pub fn BudgetChart(#[default(Modifier)] modifier: Modifier) {
    let model_producer = remember(PieChartModelProducer::new);
    let producer = model_producer.clone();
    LaunchedEffect((), async move {
        producer.run_transaction(|t| t.pie_model(|m| m.series([50, 30, 20]))).await;
    });
    let colors = [Color(0xFF3949ABu32), Color(0xFF00897Bu32), Color(0xFFF4511Eu32)];
    let label = remember_text_component();
    let slice = |color: Color| PieChartSlice {
        fill: VicoFill(color),
        label: Some(outside_slice_label(text_component = label.clone())),
        ..PieChartSlice()
    };
    let percent = |_: &PieChartMeasuringContext, value: f32, _: i32| format!("{}%", value as i32);
    PieChartHost(
        remember_pie_chart(
            slice_provider = series_slice_provider(colors.map(slice).to_vec()),
            spacing = 2.dp(),
            // A donut: the hole 80 dp across.
            inner_size = fixed_inner_pie_size(80.dp()),
            value_formatter = Rc::new(percent),
        ),
        model_producer,
        modifier = modifier.fill_max_width(),
        // Dragged around, it turns.
        rotation_state = remember_pie_rotation_state(rotation_enabled = true),
    );
}
```

Vico'dan ayrılanlar [bilinen sınırlarda](../../limits.tr.md#çizelgeler) yazılıdır.
