//! (stage 16 C2) Zoomable content, rating bars, steppers, breadcrumbs and color pickers in Kotlin's syntax, as their
//! users write them: the C++ Kompoz's kompozable tests (kompozable_tests.cpp: `zoomable_as_kotlin_writes_it`,
//! `rating_bar_as_kotlin_writes_it`, `kotstep_as_kotlin_writes_it`, `breadcrumb_bar_as_kotlin_writes_it`,
//! `color_picker_as_kotlin_writes_it`). The same behaviour the crates' own tests check in Rust.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::input::PointerType;
use kompoz::ui::semantics::SemanticsProperties as Props;

kompoz! {
    // A photo viewer as telephoto's Modifier.zoomable is written: its state with a zoom spec, the content's location,
    // a click, a double click's listener, zoomTo and resetZoom from buttons.
    @Kompozable
    fun PhotoViewer() {
        val zoomableState = rememberZoomableState(zoomSpec = ZoomSpec(maxZoomFactor = 3f))
        val scope = rememberCoroutineScope()
        var taps by remember { mutableStateOf(0) }
        zoomableState.setContentLocation(ZoomableContentLocation.scaledInsideAndCenterAligned(Size(300f, 200f)))
        Column {
            Box(
                modifier = Modifier
                    .size(300.dp)
                    .zoomable(
                        state = zoomableState,
                        gestures = EnabledZoomGestures(zoom = true, pan = true),
                        onClick = { offset -> taps++ },
                        onDoubleClick = DoubleClickToZoomListener.cycle(maxZoomFactor = 2f),
                    )
                    .testTag("foto")
            )
            Text(if ((zoomableState.zoomFraction ?: 0f) > 0.5f) "yakın" else "uzak")
            Button(onClick = { scope.launch { zoomableState.zoomTo(zoomFactor = 3f) } }) { Text("büyüt") }
            Button(onClick = { scope.launch { zoomableState.resetZoom() } }) { Text("sıfırla") }
            Text("dokunma: $taps", modifier = Modifier.testTag("dokunma"))
        }
    }

    // Rating bars as compose-ratingbar's are written: a value and both callbacks (the last one as the block), a
    // style; an indicator in Fill's colors.
    @Kompozable
    fun RateIt() {
        var rating by remember { mutableStateOf(0f) }
        var saved by remember { mutableStateOf(0f) }
        Column {
            RatingBar(
                value = rating,
                modifier = Modifier.testTag("yıldızlar"),
                stepSize = StepSize.HALF,
                style = RatingBarStyle.Stroke(width = 2f, strokeColor = Color.Gray),
                onValueChange = { rating = it },
            ) { saved = it }
            RatingBar(value = 3.5f, isIndicator = true, size = 16.dp, spaceBetween = 2.dp,
                      style = RatingBarStyle.Fill(activeColor = Color(0xFFFFA000)), onValueChange = {}, onRatingChanged = {})
            Text("kaydedilen: ${(saved * 10).toInt()}", modifier = Modifier.testTag("kaydedilen"))
        }
    }

    // A stepper as KotStep 3's is written: currentStep as a lambda, a horizontal style, steps by title, icon and none,
    // labels, a click that moves it on; its styles by name.
    @Kompozable
    fun Checkout() {
        var currentStep by remember { mutableStateOf(0f) }
        KotStep(
            currentStep = { currentStep },
            style = KotStepStyle(
                stepLayoutStyle = StepLayoutStyle.Horizontal,
                stepStyle = StepStyles.default(onCurrent = StepStyle(stepColor = Color.Red, stepSize = 28.dp)),
                lineStyle = LineStyles.default(onTodo = LineStyle(lineType = LineType.Dashed(dashLength = 4.dp, gapLength = 4.dp))),
            ),
        ) {
            step(title = "1", trailingLabel = { Text("Sepet") }, onClick = { currentStep = 0f })
            step(icon = Icons.Default.Home, trailingLabel = { Text("Adres") }, onClick = { currentStep = 1f })
            step(trailingLabel = { Text("Ödeme") }, onClick = { currentStep = 2f }, isCollapsible = true)
        }
    }

    // A breadcrumb bar as compose-fluent-ui's gallery writes one: items by count, the folded ones as overflow items
    // (isOverflow), the last one without a chevron; large items with the inactive ones and a large overflow tag in its
    // flyout container.
    @Kompozable
    fun Breadcrumbs(narrow: Boolean) {
        val items = remember { listOf("Home", "Documents", "Design", "Northwind", "Images", "Folder1", "Folder2", "Folder3") }
        var opened by remember { mutableStateOf("") }
        Column {
            BreadcrumbBar(modifier = Modifier.width(if (narrow) 260.dp else 1200.dp)) {
                items(items.size) {
                    val item = items[it]
                    if (isOverflow) {
                        OverflowBreadcrumbBarItem(onClick = { opened = item }) { Text(item) }
                    } else {
                        BreadcrumbBarItem(onClick = { opened = item }, content = { Text(item) }, chevronVisible = it < items.lastIndex)
                    }
                }
            }
            BreadcrumbBar(
                modifier = Modifier.width(300.dp),
                overflowAction = {
                    OverflowFlyoutContainer {
                        BreadcrumbBarDefaults.LargeOverflowTag { isFlyoutVisible = true }
                    }
                },
            ) {
                items(3) { index ->
                    LargeBreadcrumbBarItem(onClick = {}, content = { Text("Büyük $index") }, chevronVisible = index < 2, inactive = index != 2,
                                           colorScheme = BreadcrumbBarDefaults.largeBreadcrumbItemColors(default = Color.Red))
                }
            }
            Text("açılan: $opened", modifier = Modifier.testTag("açılan"))
        }
    }

    // A color picker as colorpicker-compose's README writes one: a controller, the HSV wheel with its envelope's hex
    // code, alpha and brightness sliders, an alpha tile.
    @Kompozable
    fun PickColor() {
        val controller = rememberColorPickerController()
        var hex by remember { mutableStateOf("") }
        Column {
            HsvColorPicker(
                modifier = Modifier.size(200.dp).padding(10.dp),
                controller = controller,
                onColorChanged = { colorEnvelope: ColorEnvelope -> hex = colorEnvelope.hexCode },
            )
            AlphaSlider(modifier = Modifier.width(200.dp).height(35.dp), controller = controller, tileOddColor = Color.White, tileEvenColor = Color.Black)
            BrightnessSlider(modifier = Modifier.width(200.dp).height(35.dp), controller = controller, wheelColor = Color.Gray)
            AlphaTile(modifier = Modifier.size(80.dp).clip(RoundedCornerShape(6.dp)), controller = controller)
            Text(hex, modifier = Modifier.testTag("hex"))
        }
    }
}

fn text_of(rule: &KompozTestRule, tag: &str) -> String {
    rule.on_node_with_tag(tag)
        .fetch_semantics_node()
        .config()
        .get(Props::Text)
        .map_or(String::new(), |t| t.iter().map(|a| a.text().to_string()).collect::<Vec<_>>().join(""))
}

fn tap(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Touch);
    rule.advance_frame();
    rule.host().pointer_up(p, -1, 0);
    rule.wait_for_idle();
}

fn zoomable_as_kotlin_writes_it() {
    let rule = KompozTestRule::with_viewport(PhotoViewer, IntSize::new(400, 800));
    assert!(rule.on_node_with_text("uzak").exists());
    rule.on_node_with_text("büyüt").perform_click();
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("yakın").exists());
    rule.on_node_with_text("sıfırla").perform_click();
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("uzak").exists());
    rule.on_node_with_tag("foto").perform_click();
    rule.advance_time_by(400);
    assert_eq!(text_of(&rule, "dokunma"), "dokunma: 1");
}

fn rating_bar_as_kotlin_writes_it() {
    let rule = KompozTestRule::with_viewport(RateIt, IntSize::new(400, 800));
    assert_eq!(rule.on_all_nodes_with_tag("RatingStar").fetch_semantics_nodes().len(), 10);
    rule.on_node_with_tag("yıldızlar").perform_click(); // (its middle: the third star's first half)
    assert_eq!(text_of(&rule, "kaydedilen"), "kaydedilen: 25");
}

fn kotstep_as_kotlin_writes_it() {
    let rule = KompozTestRule::with_viewport(Checkout, IntSize::new(400, 800));
    // (the indicator is in its clickable step, which merges what is in it: the unmerged tree)
    let state_of = |i: i32| {
        rule.on_node_with_tag_unmerged(&format!("kotstep_indicator_{i}"))
            .fetch_semantics_node()
            .config()
            .get(Props::StateDescription)
            .unwrap_or_default()
    };
    assert_eq!(state_of(0), "Current step");
    assert_eq!(state_of(1), "Not completed");
    rule.on_node_with_tag("kotstep_step_2").perform_click();
    rule.advance_time_by(400);
    assert_eq!(state_of(0), "Completed");
    assert_eq!(state_of(2), "Current step");
    assert!(!rule.on_node_with_text("Ödeme").exists());
    let width = rule.on_node_with_tag_unmerged("kotstep_indicator_2").get_bounds_in_root().width();
    assert!((width - 28.0).abs() < 0.5, "{width}");
}

fn breadcrumb_bar_as_kotlin_writes_it() {
    let narrow = mutable_state_of(false);
    let n = narrow.clone();
    let rule = KompozTestRule::with_viewport(kompozable_lambda!(move || Breadcrumbs(n.get())), IntSize::new(1200, 800));
    assert!(rule.on_node_with_text("Home").exists() && rule.on_node_with_text("Büyük 2").exists());
    narrow.set(true);
    rule.wait_for_idle();
    assert!(!rule.on_node_with_text("Home").exists() && rule.on_node_with_text("Folder3").exists());
    rule.on_all_nodes_with_content_description("More options").get(0).perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("Home").perform_click();
    assert_eq!(text_of(&rule, "açılan"), "açılan: Home");
}

fn color_picker_as_kotlin_writes_it() {
    let rule = KompozTestRule::with_viewport(PickColor, IntSize::new(400, 800));
    tap(&rule, Offset::new(180.0, 100.0)); // (90 dp right of the wheel's middle, its 10 dp padding in)
    let hex = text_of(&rule, "hex");
    assert!(hex.len() == 8 && hex.starts_with("ffff") && hex != "ffffffff", "{hex}");
}

fn main() {
    common::run(&[
        ("zoomable_as_kotlin_writes_it", zoomable_as_kotlin_writes_it),
        ("rating_bar_as_kotlin_writes_it", rating_bar_as_kotlin_writes_it),
        ("kotstep_as_kotlin_writes_it", kotstep_as_kotlin_writes_it),
        ("breadcrumb_bar_as_kotlin_writes_it", breadcrumb_bar_as_kotlin_writes_it),
        ("color_picker_as_kotlin_writes_it", color_picker_as_kotlin_writes_it),
    ]);
}
