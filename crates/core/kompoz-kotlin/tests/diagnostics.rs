//! The generator's own diagnostics: each at its Kotlin line:column (the text's base position counted in), one
//! declaration's errors leaving the others translated.

use kompoz_kotlin::{OneSpan, Options, Pos, translate};

/// The diagnostics of `text` (starting at `line`:1), as `line:column: message`, and the Rust it gave.
fn diagnose_at(text: &str, line: u32) -> (Vec<String>, String) {
    let t = translate(text, Pos::start(line, 1), &OneSpan::default(), &Options::default());
    let d = t.diagnostics.iter().map(|d| format!("{}: {}", d.loc.start, d.message)).collect();
    (d, t.tokens.to_string())
}

fn diagnose(text: &str) -> Vec<String> {
    diagnose_at(text, 1).0
}

#[test]
fn stage_15_constructs_at_their_positions() {
    let text = "\
annotation class A
@JvmInline value class B(val x: Int)
fun f(x: Int): Int {
    suspend fun g() = 1
}
sealed class C(val code: Int) : IllegalStateException(\"kod\")
fun h() = listOf(1).map(::println)
value class D(var x: Int)
";
    assert_eq!(
        diagnose(text),
        [
            "7:5: write `h`'s return type: its expression's type isn't one KompozR can tell (`fun h(…): Type = …`)"
                .to_string(),
            "8:1: a value class has one property: its constructor's only parameter, a `val`".to_string(),
        ]
    );
}

#[test]
fn positions_count_from_the_base_and_in_characters() {
    // (the text starts at line 40 of its file; `ğ` and `ü` are one column each)
    let (d, _) = diagnose_at("fun ğü(x: Int) {\n    val y = 1\n    y = 2\n}", 40);
    assert_eq!(d, ["42:5: `y` is a `val`: it can't be assigned"]);
}

#[test]
fn errors_leave_the_other_declarations_translated() {
    let (d, rust) = diagnose_at("fun bad() = undefinedThing(1)\nfun good(): Int = 2\n", 1);
    assert_eq!(
        d,
        ["1:5: write `bad`'s return type: its expression's type isn't one KompozR can tell (`fun bad(…): Type = …`)"]
    );
    assert!(rust.contains("fn good"), "{rust}");
    assert!(!rust.contains("fn bad"), "{rust}");
}

#[test]
fn calls_named_wrongly_or_out_of_place() {
    let text = "\
@Kompozable
fun Labeled(label: String, value: Int = 7) {}
@Kompozable
fun Uses() {
    Labeled(label = \"a\", colour = 3)
    Labeled()
}
fun later() {
    delay(10)
}
";
    assert_eq!(
        diagnose(text),
        [
            "5:5: `Labeled`: no parameter `colour`",
            "6:5: `Labeled` needs `label`",
            "9:5: `delay` suspends: call it from a coroutine (`LaunchedEffect`, `launch`, a `suspend fun`)",
        ]
    );
}

#[test]
fn jumps_and_receivers_where_there_are_none() {
    let text = "\
fun f(xs: List<Int>) {
    xs.forEach { if (it > 1) return }
    break
    for (x in xs) { continue@outer }
    println(this)
}
";
    assert_eq!(
        diagnose(text),
        [
            "3:5: `break` is only allowed inside a loop (Kotlin's rule)".to_string(),
            "4:21: no loop labeled `outer` around it".to_string(),
            "5:13: `this` here has nothing to be (no extension function or receiver lambda around it)".to_string(),
        ]
    );
}

#[test]
fn what_kotlin_refuses_at_its_positions() {
    // ((stage 16) each an error saying it is Kotlin's rule, the declaration it is in left out)
    let text = "\
val (a, b) = Pair(1, 2)
fun f(xs: List<Int>, m: MutableMap<String, Int>) {
    val (c, d)
    typealias Name = String
    xs.forEach { continue }
    val s = super
    xs.size() = 3
    m[\"k\"]++
}
";
    assert_eq!(
        diagnose(text),
        [
            "1:1: a destructuring declaration is only allowed for local variables (Kotlin's rule)",
            "3:5: a destructuring declaration needs its value (Kotlin's rule): `val (a, b) = value`",
            "4:5: a type alias can't be local (Kotlin's rule): declare it at the top level",
            "5:18: `continue` is only allowed inside a loop (Kotlin's rule): no loop around this lambda",
            "6:13: `super` is not an expression (Kotlin's rule): it is only written before a member, `super.name` or \
             `super.f()` (`super<Base>.f()`)",
            "7:5: this can't be assigned (Kotlin's rule): a variable, a property or an element (`a[i]`) can",
            "8:5: `++`/`--` can't change a map's value: `m[k]` may be null (`m[k] = (m[k] ?: 0) + 1`) (Kotlin's rule)",
        ]
    );
}

#[test]
fn jumps_out_of_lambdas_kotlin_doesnt_inline() {
    // ((stage 14 FINAL) out of an inline function's lambda a jump is translated; out of one its callee keeps, or a
    // coroutine's, it is an error as Kotlin's)
    let text = "\
@Kompozable
fun B(n: Int) {
    Button(onClick = { if (n > 1) return }) { Text(\"a\") }
    val scope = rememberCoroutineScope()
    for (i in 0 until n) { scope.launch { if (i > 1) break } }
    n.let { if (it > 1) return }
}
";
    assert_eq!(
        diagnose(text),
        [
            "3:35: `return` isn't allowed here: it would leave a lambda its callee keeps or runs in a coroutine of its own \
             (Kotlin jumps out of an inline function's lambda only)",
            "5:54: `break` isn't allowed here: it would leave a lambda its callee keeps or runs in a coroutine of its own \
             (Kotlin jumps out of an inline function's lambda only)",
        ]
    );
}

#[test]
fn top_level_vals_have_their_values_types_or_written_ones() {
    assert_eq!(
        diagnose(
            "val answer = 42\nvar count: Int = 0\nval ok: Int = 1\nval vague = unknownThing()\nval twice = answer * 2"
        ),
        ["4:5: write `vague`'s type: KompozR can't tell its value's type (`val vague: Type = …`)".to_string(),]
    );
}

#[test]
fn try_around_composable_calls_and_overloads_no_call_fits() {
    // ((stage 14 WPB) Kotlin's compiler refuses a `try` around a composable's call: a composition can't be left half
    // written; an overloaded function's call that fits none of them says so)
    let text = "\
@Kompozable
fun Safe() {
    try { Text(\"a\") } catch (e: Exception) { }
}
fun pick(n: Int) = n
fun pick(s: String) = s
fun uses() = pick(true)
";
    assert_eq!(
        diagnose(text),
        [
            "3:5: Try catch is not supported around composable function invocations.",
            "7:14: no `pick` takes 1 argument(s) like these",
        ]
    );
}

#[test]
fn what_local_functions_and_exception_classes_cant_be() {
    // ((stage 14 WPB) a generic local function is a nested item: it can't use the locals around it; (FINAL-T) a
    // sealed exception class is translated)
    let text = "\
fun f(base: Int): Int {
    fun <T> g(x: T): Int = base
    return 1
}
sealed class Problem(val code: Int) : IllegalStateException(\"x\")
";
    let d = diagnose(text);
    assert!(d[0].starts_with("2:13: a generic local function can't use the locals around it (`base`)"), "{d:?}");
    assert_eq!(d.len(), 1, "{d:?}");
}

#[test]
fn what_local_classes_cant_be() {
    // ((stage 14 WPD) Kotlin's rules: no local interfaces, enum classes or object declarations; no visibility)
    let text = "\
fun f(): Int {
    interface Shown
    enum class Side { L, R }
    object Once
    private class Hidden
    class Kept(val n: Int)
    return Kept(1).n
}
";
    assert_eq!(
        diagnose(text),
        [
            "2:15: an interface can't be local (Kotlin's rule)",
            "3:16: an enum class can't be local (Kotlin's rule)",
            "4:5: an object declaration can't be local (Kotlin's rule): an object expression can",
            "5:5: a local class has no visibility (Kotlin's rule)",
        ]
    );
}

#[test]
fn names_rust_cant_have() {
    let (d, _) = diagnose_at("fun `two words`() {}\nfun `self`() {}", 1);
    assert_eq!(d, ["1:5: `two words` can't be a name in Rust", "2:5: `self` can't be a name in Rust"]);
}

#[test]
fn a_method_of_several_types_on_a_value_of_a_type_kompozr_cant_tell_asks_for_the_type() {
    // (`animateTo` is Animatable's, AnchoredDraggableState's, AnimationState's, DeferredTransitionState's and
    // SeekableTransitionState's: which one Kotlin calls its type tells, never a guess by the arguments)
    let text = "\
@Kompozable
fun Animated() {
    val x = madeElsewhere()
    LaunchedEffect(Unit) {
        x.animateTo(1f)
        madeElsewhere().animateTo(1f)
        listOf(madeElsewhere()).forEach { it.animateTo(1f) }
        listOf(madeElsewhere()).forEach { a -> a.snapTo(1f) }
        madeElsewhere().forEach { }
    }
}
";
    let owners = "(`AnchoredDraggableState`, `Animatable`, `AnimationState`, `DeferredTransitionState` and \
                  `SeekableTransitionState` have one)";
    // (WP5: pull to refresh — PullToRefreshState's `snapTo(targetValue: Float)` too; (WP7: search/tooltips)
    // SearchBarState's `snapTo(fraction: Float)` too)
    let snap_owners = "(`AnchoredDraggableState`, `Animatable`, `PullToRefreshState`, `SearchBarState` and \
                       `SeekableTransitionState` have one)";
    assert_eq!(
        diagnose(text),
        [
            format!(
                "5:9: write `x`'s type: KompozR can't tell which `animateTo` it calls {owners} (`val x: Type = …`)"
            ),
            format!(
                "6:9: write the type of the value `animateTo` is called on: KompozR can't tell which `animateTo` it \
                 calls {owners} (a `val x: Type = …` of it, then `x.animateTo(…)`)"
            ),
            format!(
                "7:43: name the lambda's parameter and write its type: KompozR can't tell which `animateTo` it calls \
                 {owners} (`{{ x: Type -> x.animateTo(…) }}`)"
            ),
            format!(
                "8:48: write `a`'s type: KompozR can't tell which `snapTo` it calls {snap_owners} (`{{ a: Type -> … }}`)"
            ),
            // (a list's, a map's — Kotlin's standard types, the kt shims' —, DraggableAnchors' or the adaptive pane
            // scaffolds' orders' and motion data's)
            "9:9: write the type of the value `forEach` is called on: KompozR can't tell which `forEach` it calls \
             (Kotlin's standard types, `DraggableAnchors`, `PaneScaffoldHorizontalOrder` and \
             `PaneScaffoldMotionDataProviderExt` have one) (a `val x: Type = …` of it, then \
             `x.forEach(…)`)"
                .to_string(),
        ]
    );
}

#[test]
fn a_method_on_a_value_of_a_type_kompozr_tells_resolves_by_it() {
    // (its type written, given by `remember { … }`'s block — its own locals too —, a delegate's, a parameter's, a
    // lambda's declared function type, a receiver lambda's (`with`, `run`), a call's result: no error; a method only
    // one type has, on a value of a type it can't tell, is that type's)
    let text = "\
@Kompozable
fun Animated(seekable: SeekableTransitionState<Int>, deferred: DeferredTransitionState<Int>) {
    val written: Animatable<Float, AnimationVector1D> = madeElsewhere()
    val remembered = remember { Animatable(0f) }
    val built = remember { val a = Animatable(0f); a }
    var delegated by remember { mutableStateOf(Animatable(0f)) }
    val unknown = madeElsewhere()
    LaunchedEffect(Unit) {
        written.animateTo(1f)
        remembered.animateTo(1f)
        built.animateTo(1f)
        delegated.animateTo(1f)
        seekable.animateTo(2)
        deferred.animateTo(3)
        with(remembered) { animateTo(2f) }
        remembered.run { animateTo(3f) }
        remember { Animatable(0f) }.animateTo(4f)
        unknown.updateBounds(upperBound = 1f)
        val stop: suspend (Animatable<Float, AnimationVector1D>) -> Unit = { it.stop() }
    }
}
";
    assert_eq!(diagnose(text), Vec::<String>::new());
}

#[test]
fn a_val_declared_without_a_value_is_given_it_by_the_initializers_only() {
    // ((stage 17 K7) Kotlin's VAL_REASSIGNMENT outside the class's `init` blocks and constructors)
    let text = "\
class Deferred(val k: Int) {
    val doubled: Int
    init {
        doubled = k * 2
    }
    fun change() {
        doubled = 3
        this.doubled = 4
    }
}
";
    assert_eq!(
        diagnose(text),
        [
            "7:9: `doubled` is a `val`: it is given its value in its class's initializers only (Kotlin's rule)",
            "8:9: `doubled` is a `val`: it is given its value in its class's initializers only (Kotlin's rule)",
        ]
    );
}

#[test]
fn a_reference_to_a_property_or_a_function_of_one_name_needs_a_type_saying_which() {
    // ((stage 17 K11) as Kotlin's overload resolution ambiguity: both fit `(Tag) -> String`, nothing says which
    // without a type; `KProperty1`, `KFunction1` or a function type only one fits picks)
    let text = "\
class Tag(val text: String) {
    fun text(): String = text
}
val motto = \"m\"
fun motto(): String = motto
fun f(): String {
    val a: (Tag) -> String = Tag::text
    val b = Tag::text
    val c = ::motto
    val d: KProperty1<Tag, String> = Tag::text
    val e: KFunction0<String> = ::motto
    val g: (Tag, Int) -> String = Tag::text
    return a(Tag(\"x\")) + b(Tag(\"x\")) + c() + d(Tag(\"x\")) + e() + g(Tag(\"x\"), 1)
}
";
    let which = "give it a type that says which — `KProperty0`/`KProperty1<…>` for the property, \
                 `KFunction0`/`KFunction1<…>` (or a function type only it fits) for the function";
    let ambiguous = |at: &str, shown: &str, n: &str| {
        format!(
            "{at}: `{shown}`: overload resolution ambiguity: the property `{n}` and the function `{n}()` both fit \
             (Kotlin's error); {which}"
        )
    };
    let d = diagnose(text);
    assert_eq!(
        d,
        [
            ambiguous("7:30", "Tag::text", "text"),
            ambiguous("8:13", "Tag::text", "text"),
            ambiguous("9:13", "::motto", "motto"),
            format!(
                "12:35: `Tag::text`: neither the property nor a function of the name fits the function type it is \
                 given; {which}"
            ),
        ],
        "{d:#?}"
    );
}

#[test]
fn redundant_null_operators_on_smart_cast_values_warn_as_kotlin_does() {
    // (stage 20) `!!` and `?:` on a value known not to be null — smart-cast after `x != null` or `x == null` with a
    // jump, a lambda's non-null parameter —: Kotlin's warnings, the value itself in the Rust
    let text = "\
fun f(x: String?, y: String?): Int {
    if (x != null) {
        return x!!.length + (x ?: \"\").length
    }
    if (y == null) return 0
    return y!!.length
}
fun g(x: String?): Int = x?.let { it!!.length } ?: 0
fun h(x: String?): Int = x!!.length
fun k(a: String?, b: String?): String = a ?: b ?: \"-\"
";
    let (d, rust) = diagnose_at(text, 1);
    assert_eq!(
        d,
        [
            "3:16: unnecessary non-null assertion (!!) on a non-null receiver of type `String`",
            "3:30: elvis operator (?:) always returns the left operand of a non-nullable value of type `String`",
            "6:12: unnecessary non-null assertion (!!) on a non-null receiver of type `String`",
            "8:35: unnecessary non-null assertion (!!) on a non-null receiver of type `String`",
        ],
        "{d:#?}"
    );
    // (only `h`'s, on a nullable value, asserts)
    assert_eq!(rust.matches("not_null").count(), 1, "{rust}");
    // (a chain of elvis operators, the middle operand nullable: each its own, the last value the default)
    assert!(rust.contains("\"-\""), "{rust}");
}

#[test]
fn coroutine_builders_suspend_in_any_lambda() {
    // (stage 20, Konrul's) a `launch { }`/`async { }` inside another lambda — an effect's callback, a click — is a
    // coroutine: its calls to suspending functions are no error; nested either way with the other builders
    // (`withContext`, `coroutineScope`, `LaunchedEffect`, `produceState`, a flow's `collect`, a `suspend` lambda
    // parameter); a lambda kept in a coroutine is none
    let text = "\
@Kompozable
fun Watch(app: ApplicationScope) {
    val scope = rememberCoroutineScope()
    val clip = LocalClipboard.current
    ClipboardChangedEffect {
        scope.launch {
            val entry = clip.getClipEntry()
        }
        scope.async { clip.getClipEntry() }
    }
    Button(onClick = {
        scope.launch {
            withContext(Dispatchers.Default) { delay(1) }
            coroutineScope {
                launch { delay(2) }
                async { delay(3) }
            }
            listOf(1, 2).forEach { delay(4) }
            snapshotFlow { 1 }.collect { delay(5) }
        }
    }) { Text(\"a\") }
    LaunchedEffect(Unit) {
        listOf(1).forEach { launch { delay(6) } }
        val f = { scope.launch { delay(7) } }
        f()
    }
    val p = produceState(0) {
        listOf(1).forEach { scope.launch { delay(8) } }
        value = 1
    }
    Text(\"${p.value}\")
}
fun runIt(block: suspend () -> Unit) {}
fun useIt(scope: CoroutineScope) {
    runIt { delay(9) }
    val g = { runIt { delay(10) } }
    g()
    scope.launch {
        val h = { delay(11) }
    }
}
";
    let (d, rust) = diagnose_at(text, 1);
    assert_eq!(
        d,
        ["39:19: `delay` suspends: call it from a coroutine (`LaunchedEffect`, `launch`, a `suspend fun`)"],
        "{d:#?}\n{rust}"
    );
}

#[test]
fn launch_on_a_value_that_is_no_coroutine_scope() {
    // (stage 20, Konrul's) `launch` on a value of a type that has none (an `ApplicationScope`): that error, its lambda
    // still a coroutine (no error of each suspending call in it)
    let text = "\
@Kompozable
fun Watch(scope: ApplicationScope) {
    val clip = LocalClipboard.current
    ClipboardChangedEffect {
        scope.launch {
            val entry = clip.getClipEntry()
        }
    }
}
";
    let (d, rust) = diagnose_at(text, 1);
    assert_eq!(
        d,
        ["5:9: `launch` isn't `ApplicationScope`'s: launch a coroutine on a `CoroutineScope` \
             (`rememberCoroutineScope()`, `LaunchedEffect`'s)"],
        "{d:#?}\n{rust}"
    );
}

/// (stage 20) A statement whose value nothing uses, as Kotlin reports it: a function's name without its call an error
/// (Kotlin's FUNCTION_CALL_EXPECTED; as any value too, `val f = listOf`), a class's name without a companion object an
/// error (NO_COMPANION_OBJECT), a value — a local, a property, an object, a member, a literal, an operator's result —
/// a warning (UNUSED_EXPRESSION), a lambda a warning (UNUSED_LAMBDA_EXPRESSION). A lambda's last statement is its
/// value, a branch's too; a loop's and a function body's aren't.
#[test]
fn unused_expressions_as_kotlin_reports_them() {
    let text = "\
class Note(val title: String)
object Store
@Kompozable
fun Screen(count: Int) {
    LazyColumn
    Text
    Column {
        Text
        Text(\"a\")
    }
    count
    Store
    Note
    Color.Red
    count + 1
    \"text\"
    { Text(\"b\") }
    val f = listOf
    val g = remember { count }
    for (i in 0..count) {
        i
    }
    Box {
        count
    }
    if (count > 0) {
        count
    }
    count > 0 && remember { true }
}
fun helper(): Int {
    helper
    return 1
}
";
    let (mut d, rust) = diagnose_at(text, 1);
    // (in the text's order: the warnings are found before the body is written)
    d.sort_by_key(|m| m.split(':').take(2).map(|n| n.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>());
    assert_eq!(
        d,
        [
            "5:5: function invocation `LazyColumn(...)` expected",
            "6:5: function invocation `Text(...)` expected",
            "8:9: function invocation `Text(...)` expected",
            "11:5: the expression is unused",
            "12:5: the expression is unused",
            "13:5: classifier `Note` does not have a companion object, and thus must be initialized here",
            "14:5: the expression is unused",
            "15:5: the expression is unused",
            "16:5: the expression is unused",
            "17:5: the lambda expression is unused: for a block, use `run { ... }`",
            "18:13: function invocation `listOf(...)` expected",
            "21:9: the expression is unused",
            "32:5: function invocation `helper(...)` expected",
        ],
        "{d:#?}\n{rust}"
    );
}

#[test]
fn stage_20_gaps_translate_without_diagnostics() {
    // (nested constructors give the local their type: `append` of the builder, not "can't tell which `append`";
    // ui.graphics.shadow's Shadow by its radius; a const local with a policy; Int.sign; an API variant's field;
    // a retained observer; a painter's hooks)
    let text = "\
val LocalLevel = compositionLocalOf(structuralEqualityPolicy()) { 3 }
class Tracked : RetainObserver {
    override fun onRetained() {}
    override fun onEnteredComposition() {}
    override fun onExitedComposition() {}
    override fun onRetired() {}
    override fun onUnused() {}
}
@Kompozable
fun Forms() {
    val tracked = retain { Tracked() }
    val b = AnnotatedString.Builder()
    b.append(\"x\")
    val s = Shadow(radius = 4.dp)
    val g = (-3).sign
    val v = ColorMatrix().values[1].toInt()
    val half = remember {
        object : Painter() {
            override val intrinsicSize: Size get() = Size(20f, 10f)
            override fun DrawScope.onDraw() { drawRect(Color.Blue) }
            override fun applyAlpha(alpha: Float): Boolean = false
        }
    }
}
fun edit(command: EditCommand): String = when (command) {
    is EditCommand.CommitText -> command.text
    else -> \"\"
}
";
    let (d, rust) = diagnose_at(text, 1);
    assert!(d.is_empty(), "{d:#?}");
    let rust = rust.replace(' ', "");
    assert!(rust.contains("pubstaticLocalLevel:"), "a static, not a thread-local: {rust}");
    assert!(rust.contains("retain_observer(||"), "{rust}");
    assert!(rust.contains("AnnotatedStringBuilder::new()"), "{rust}");
    assert!(rust.contains("ShapeShadow(4.dp())"), "{rust}");
    assert!(rust.contains("fnapply_alpha(&self,alpha:f32)->bool"), "{rust}");
    assert!(rust.contains("EditCommand::CommitText{text,..}=>"), "{rust}");
}

/// (stage 20) `WallpaperColors` written bare is Android's `android.app.WallpaperColors`, graphics'
/// `material_color::wallpaper::WallpaperColors`, as on Android: the wallpaper-color-scheme library's Linux watch is
/// `WallpaperColorScheme`, so no import has to say which (it was a `by-import` name while the library's was
/// `WallpaperColors` too).
#[test]
fn wallpaper_colors_bare_is_androids() {
    let text = "\
fun seed(colors: WallpaperColors): Color = colors.primaryColor
fun hints(): Int = WallpaperColors.HINT_SUPPORTS_DARK_TEXT
";
    let (d, rust) = diagnose_at(text, 1);
    assert!(d.is_empty(), "{d:#?}");
    let rust = rust.replace(' ', "");
    assert!(rust.contains("material_color::wallpaper::WallpaperColors"), "{rust}");
    assert!(!rust.contains("wallpaper_color_scheme"), "{rust}");
}
