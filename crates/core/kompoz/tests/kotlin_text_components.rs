//! (stage 16 C1) The text components in Kotlin's syntax, as their users write them
//! (`number_fields_as_kotlin_writes_them`, `code_and_mask_as_kotlin_writes_them`,
//! `chip_text_field_as_kotlin_writes_it`, `accordion_as_kotlin_writes_it`, `placeholder_and_shimmer_as_kotlin_writes_them`,
//! `toasts_as_kotlin_writes_them`) and kotlin.time's Durations. Their slots as Compose's fields take them (`suffix = {
//! Text("kg") }`). The same behaviour the crates' own tests check in Rust.

#![allow(non_snake_case, non_upper_case_globals)]
// (Compose's deprecated overloads are tested too: their uses warn since `#[deprecated]` reaches callers)
#![allow(deprecated)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::input::KeyModifiers;
use kompoz::ui::semantics::SemanticsProperties as Props;

kompoz! {
    // Number fields as Kotlin writes them: an Int's with an IntRange, a Double's with a step and a suffix.
    @Kompozable
    fun Quantities() {
        var quantity by remember { mutableStateOf(1) }
        var weight by remember { mutableStateOf(2.5) }
        Column {
            NumberField(value = quantity, onValueChange = { quantity = it }, valueRange = 1..99, label = { Text("Adet") })
            OutlinedNumberField(value = weight, onValueChange = { weight = it }, valueRange = 0.0..20.0, step = 0.5,
                                suffix = { Text("kg") }, label = { Text("Ağırlık") })
            Text("$quantity × $weight", modifier = Modifier.testTag("toplam"))
        }
    }

    // A code in boxes and a phone number in a mask, as Kotlin writes them.
    @Kompozable
    fun Verification() {
        var code by remember { mutableStateOf("") }
        var phone by remember { mutableStateOf("") }
        var done by remember { mutableStateOf("") }
        Column {
            OtpField(value = code, onValueChange = { code = it }, length = 4, onComplete = { done = it }, modifier = Modifier.testTag("kod"))
            TextField(value = phone, onValueChange = { phone = it }, visualTransformation = MaskVisualTransformation("(###) ### ## ##"),
                      modifier = Modifier.testTag("tel"))
            Text("tamam: $done", modifier = Modifier.testTag("bitti"))
        }
    }

    // Chips as dokar3's ChipTextField writes them: a class of one's own derived from Chip, an icon before each, chips
    // read-only and clicked.
    class TagChip(text: String, val tint: Color) : Chip(text)

    @Kompozable
    fun TagField() {
        val state = rememberChipTextFieldState<TagChip>()
        var value by remember { mutableStateOf("") }
        var clicked by remember { mutableStateOf("") }
        Column {
            ChipTextField(
                state = state,
                value = value,
                onValueChange = { value = it },
                onSubmit = { text -> TagChip(text, Color.Red) },
                label = { Text("Etiketler") },
                // (the sample reads the chip given to these lambdas — `chip.tint`, `chip.text` —: of the
                // generic composable's type parameter, told by the state given beside it (stage 16 K3))
                chipLeadingIcon = { chip -> Box(modifier = Modifier.size(8.dp).background(chip.tint)) },
                readOnlyChips = true,
                onChipClick = { chip: TagChip -> clicked = chip.text },
                modifier = Modifier.testTag("alan"),
            )
            Text("${state.chips.size} etiket, tıklanan: $clicked", modifier = Modifier.testTag("say"))
        }
    }

    // ((stage 16 K3) plain chips: `Chip` itself the state's type, as Kotlin writes it)
    @Kompozable
    fun PlainChips() {
        val state = rememberChipTextFieldState<Chip>()
        var value by remember { mutableStateOf("") }
        Column {
            ChipTextField(
                state = state,
                value = value,
                onValueChange = { value = it },
                onSubmit = { text -> Chip(text) },
                onChipClick = { chip -> value = "tık " + chip.text },
                modifier = Modifier.testTag("düz alan"),
            )
            Text("${state.chips.size} çip: " + state.chips.joinToString { it.text }, modifier = Modifier.testTag("düz"))
        }
    }

    // An accordion as Compose Unstyled's Disclosure writes it: one section open at a time.
    @Kompozable
    fun Faq() {
        val questions = listOf("Kompoz nedir?" to "C++ için bir UI kütüphanesi.", "Lisansı ne?" to "Apache 2.0.")
        var open by remember { mutableStateOf(-1) }
        Column {
            questions.forEachIndexed { i, qa ->
                Disclosure(expanded = open == i, onExpandedChange = { open = if (it) i else -1 }) {
                    DisclosureButton(modifier = Modifier.fillMaxWidth(), contentPadding = PaddingValues(16.dp)) { Text(qa.first) }
                    DisclosedContent(enter = expandVertically(), exit = shrinkVertically()) { Text(qa.second) }
                }
            }
        }
    }

    // A placeholder and a shimmer as Kotlin writes them (compose-placeholder's and compose-shimmer's).
    @Kompozable
    fun Profile(loading: Boolean) {
        val shimmer = rememberShimmer(shimmerBounds = ShimmerBounds.Window)
        Column {
            Text("Ada Lovelace", modifier = Modifier.placeholder(visible = loading, highlight = PlaceholderHighlight.shimmer()))
            Text("Matematikçi", modifier = Modifier.placeholder(visible = loading, color = Color.LightGray, shape = RoundedCornerShape(4.dp),
                                                                 highlight = PlaceholderHighlight.fade(highlightColor = Color.White)))
            Row(modifier = Modifier.shimmer(shimmer)) {
                Box(modifier = Modifier.size(48.dp).background(Color.LightGray, CircleShape))
                Box(modifier = Modifier.size(120.dp, 16.dp).background(Color.LightGray))
            }
            Box(modifier = Modifier.size(80.dp, 12.dp).shimmer().background(Color.LightGray))
        }
    }

    // Toasts as compose-sonner writes them: shown from a click, with a type, an action and a duration.
    @Kompozable
    fun SaveWithToast() {
        val toaster = rememberToasterState()
        var undone by remember { mutableStateOf(0) }
        Column {
            Button(onClick = {
                toaster.show("Kaydedildi", type = ToastType.Success, action = TextToastAction("Geri al") { undone++ }, duration = 6.seconds)
            }) { Text("Kaydet") }
            Text("geri alınan: $undone", modifier = Modifier.testTag("sayaç"))
        }
        Toaster(state = toaster, richColors = true, alignment = Alignment.TopCenter)
    }

    // kotlin.time's Durations: made by a number's units, reckoned, written as Kotlin writes them, waited for.
    @Kompozable
    fun Durations() {
        val total = 1.minutes + 30.seconds
        val half = 3.seconds / 2
        var waited by remember { mutableStateOf("") }
        LaunchedEffect(Unit) {
            delay(500.milliseconds)
            waited = "bekledi"
        }
        Column {
            Text("$total ${total.inWholeSeconds} $half ${half > 1.seconds} ${Duration.ZERO}", modifier = Modifier.testTag("süre"))
            Text(waited, modifier = Modifier.testTag("bekle"))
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

fn number_fields_as_kotlin_writes_them() {
    let rule = KompozTestRule::with_viewport(Quantities, IntSize::new(400, 800));
    assert_eq!(text_of(&rule, "toplam"), "1 × 2.5");
    let increase = rule.on_all_nodes_with_content_description("Increase");
    increase.get(0).perform_click();
    increase.get(1).perform_click();
    assert_eq!(text_of(&rule, "toplam"), "2 × 3.0");
    let decrease = rule.on_all_nodes_with_content_description("Decrease");
    decrease.get(0).perform_click(); // at 1, the range's start: − is disabled
    assert_eq!(text_of(&rule, "toplam"), "1 × 3.0");
    rule.on_all_nodes_with_content_description("Decrease").get(0).assert_is_not_enabled();
}

fn code_and_mask_as_kotlin_writes_them() {
    let rule = KompozTestRule::with_viewport(Verification, IntSize::new(400, 800));
    rule.on_node_with_tag("kod").perform_text_input("4821");
    assert_eq!(text_of(&rule, "bitti"), "tamam: 4821");
    rule.on_node_with_tag("tel").perform_text_input("5551234567");
    assert_eq!(text_of(&rule, "bitti"), "tamam: 4821");
    assert!(rule.drawn_texts().iter().any(|t| t == "(555) 123 45 67"), "{:?}", rule.drawn_texts());
}

fn chip_text_field_as_kotlin_writes_it() {
    let rule = KompozTestRule::with_viewport(TagField, IntSize::new(400, 800));
    rule.on_node_with_tag("alan").perform_text_input("kompoz");
    rule.host().key_down(Key::Enter, KeyModifiers::None);
    rule.host().key_up(Key::Enter, KeyModifiers::None);
    rule.wait_for_idle();
    rule.host().text_input("kotlin");
    rule.wait_for_idle();
    rule.host().key_down(Key::Enter, KeyModifiers::None);
    rule.host().key_up(Key::Enter, KeyModifiers::None);
    rule.wait_for_idle();
    assert_eq!(text_of(&rule, "say"), "2 etiket, tıklanan: ");
    rule.on_node_with_text("kompoz").perform_click();
    assert_eq!(text_of(&rule, "say"), "2 etiket, tıklanan: kompoz");
}

fn plain_chips_as_kotlin_writes_them() {
    let rule = KompozTestRule::with_viewport(PlainChips, IntSize::new(400, 800));
    rule.on_node_with_tag("düz alan").perform_text_input("bir");
    rule.host().key_down(Key::Enter, KeyModifiers::None);
    rule.host().key_up(Key::Enter, KeyModifiers::None);
    rule.wait_for_idle();
    assert_eq!(text_of(&rule, "düz"), "1 çip: bir");
}

fn accordion_as_kotlin_writes_it() {
    let rule = KompozTestRule::with_viewport(Faq, IntSize::new(400, 800));
    rule.on_node_with_text("Kompoz nedir?").perform_click();
    rule.wait_for_idle();
    assert!(
        rule.on_node_with_text("C++ için bir UI kütüphanesi.").exists()
            && !rule.on_node_with_text("Apache 2.0.").exists()
    );
    rule.on_node_with_text("Lisansı ne?").perform_click(); // the other one closes
    rule.wait_for_idle();
    assert!(
        !rule.on_node_with_text("C++ için bir UI kütüphanesi.").exists()
            && rule.on_node_with_text("Apache 2.0.").exists()
    );
}

fn placeholder_and_shimmer_as_kotlin_writes_them() {
    let loading = mutable_state_of(true);
    let l = loading.clone();
    let rule = KompozTestRule::with_viewport(kompozable_lambda!(move || Profile(l.get())), IntSize::new(400, 800));
    assert!(rule.on_node_with_text("Ada Lovelace").exists() && rule.on_node_with_text("Matematikçi").exists());
    rule.draw();
    loading.set(false);
    rule.advance_time_by(1000);
    rule.draw();
    assert!(rule.on_node_with_text("Ada Lovelace").exists());
}

fn toasts_as_kotlin_writes_them() {
    let rule = KompozTestRule::with_viewport(SaveWithToast, IntSize::new(400, 800));
    rule.on_node_with_text("Kaydet").perform_click();
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("Kaydedildi").exists());
    rule.on_node_with_text("Geri al").perform_click();
    assert_eq!(text_of(&rule, "sayaç"), "geri alınan: 1");
    rule.advance_time_by(5000);
    assert!(rule.on_node_with_text("Kaydedildi").exists()); // (6 s)
    rule.advance_time_by(1500);
    assert!(!rule.on_node_with_text("Kaydedildi").exists());
}

fn durations_as_kotlin_writes_them() {
    let rule = KompozTestRule::with_viewport(Durations, IntSize::new(400, 800));
    assert_eq!(text_of(&rule, "süre"), "1m 30s 90 1.5s true 0s");
    rule.advance_time_by(600);
    assert_eq!(text_of(&rule, "bekle"), "bekledi");
}

fn main() {
    common::run(&[
        ("number_fields_as_kotlin_writes_them", number_fields_as_kotlin_writes_them),
        ("code_and_mask_as_kotlin_writes_them", code_and_mask_as_kotlin_writes_them),
        ("chip_text_field_as_kotlin_writes_it", chip_text_field_as_kotlin_writes_it),
        ("plain_chips_as_kotlin_writes_them", plain_chips_as_kotlin_writes_them),
        ("accordion_as_kotlin_writes_it", accordion_as_kotlin_writes_it),
        ("placeholder_and_shimmer_as_kotlin_writes_them", placeholder_and_shimmer_as_kotlin_writes_them),
        ("toasts_as_kotlin_writes_them", toasts_as_kotlin_writes_them),
        ("durations_as_kotlin_writes_them", durations_as_kotlin_writes_them),
    ]);
}
