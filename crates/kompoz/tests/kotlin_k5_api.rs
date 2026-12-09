//! (stage 16 K5) The API's interfaces with the user's classes, run as Kotlin runs them: `is`/`as`/`as?`/`when` of a
//! user's class on an object held as an API interface (`Shape`); a plain class (an identity, `var` state)
//! implementing the thread-safe `Shape`, drawn by the API; an object's Kotlin names from whatever first touches it (a
//! bare reference, a saved state read back); `x::class.simpleName` as Kotlin's `String?` everywhere one goes;
//! `ApiType::class` of the API's classes, interfaces and enums; `withContext(Dispatchers.IO / Default / Main)`.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::draw::{ContentDrawScope, DrawModifierNode};
use std::cell::RefCell;
use std::rc::Rc;

/// Whether this is a worker thread, not the test's UI thread, its `main` (what `withContext(Dispatchers.IO)`'s block
/// asks).
fn on_worker_thread() -> bool {
    std::thread::current().name() != Some("main")
}

kompoz! {
    data class Tri(val inset: Float = 0f) : Shape {
        override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline =
            Outline.Rectangle(size.toRect())
    }

    class Blob(var grown: Int) : Shape {
        override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
            grown += 1
            return Outline.Rectangle(size.toRect())
        }
    }

    class Dot : Modifier.Node(), DrawModifierNode {
        override fun ContentDrawScope.draw() {
            drawContent()
        }
    }

    object NoIndication : IndicationNodeFactory {
        override fun create(interactionSource: InteractionSource): DelegatableNode = Dot()
        override fun hashCode(): Int = -1
        override fun equals(other: Any?) = other === this
    }

    @Serializable data object Home : NavKey

    fun kind(s: Shape): String = when (s) {
        is Tri -> "tri ${s.inset}"
        is Blob -> "blob ${s.grown}"
        else -> "other"
    }

    fun asTri(s: Shape): Tri? = s as? Tri

    fun blobOf(s: Shape): Blob = s as Blob

    fun isBlob(s: Shape?): Boolean = s is Blob

    fun casts(): String {
        val a: Shape = Tri(2f)
        val b: Shape = Blob(1)
        val five: Shape = Blob(5)
        val rect: Shape = RectangleShape
        val circle: Shape = CircleShape
        val shapes = listOf(a, b, rect, circle)
        val tri: Shape = Tri(3f)
        var inset = 0f
        if (tri is Tri) inset = tri.inset
        val notBlob = tri !is Blob
        return "${shapes.map { kind(it) }} ${asTri(Tri(1f))?.inset} ${asTri(Blob(0))} ${isBlob(null)} " +
            "${isBlob(five)} $inset $notBlob"
    }

    fun shared(): String {
        val b = Blob(0)
        val s: Shape = b
        s.createOutline(Size(1f, 1f), LayoutDirection.Ltr, Density(1f))
        val back = s as Blob
        back.grown += 10
        return "${b.grown} ${back.grown} ${back === b} ${back == b} ${kind(s)}"
    }

    @Kompozable
    fun Drawn(blob: Blob) {
        Box(Modifier.size(20.dp).clip(blob).background(Color.Red).testTag("blob"))
    }

    fun nameOf(s: Shape): String? = s::class.simpleName

    fun orDash(n: String?): String = n ?: "-"

    fun names(s: Shape): String {
        val n: String? = s::class.simpleName
        return "${orDash(n)} ${orDash(s::class.qualifiedName)} ${s::class.simpleName ?: "?"} ${nameOf(s)?.length}"
    }

    fun indication(): String {
        val i: Indication = NoIndication
        return "${i::class.simpleName} ${i::class.qualifiedName} ${NoIndication::class.qualifiedName}"
    }

    fun apiClasses(): String =
        "${Shape::class.simpleName} ${RoundedCornerShape::class.simpleName} ${LayoutDirection::class.simpleName} " +
            "${Modifier.Node::class.simpleName} ${Shape::class == RoundedCornerShape::class} " +
            "${RoundedCornerShape(4.dp)::class == RoundedCornerShape::class} ${LayoutDirection.Rtl::class == LayoutDirection::class}"

    fun shapeQualifiedName(): String? = Shape::class.qualifiedName

    suspend fun load(path: String): Int = withContext(Dispatchers.IO) {
        // (a suspending block, as Kotlin's: its delay waits on the worker)
        delay(5)
        if (onWorkerThread()) path.length * 2 else -1
    }

    suspend fun failing(): String = try {
        withContext(Dispatchers.IO) {
            delay(1)
            if (onWorkerThread()) throw IllegalStateException("bozuk") else "?"
        }
    } catch (e: IllegalStateException) {
        "caught " + e.message
    }

    suspend fun offUi(): Boolean = withContext(Dispatchers.Default) { onWorkerThread() }

    suspend fun here(n: Int): Int = withContext(Dispatchers.Main) { if (onWorkerThread()) -1 else n + 1 }

    @Kompozable
    fun Loads(log: (String) -> Unit) {
        LaunchedEffect(Unit) {
            log("start")
            val n = load("dosya")
            log("loaded $n ${onWorkerThread()}")
            log("default ${offUi()}")
            log("main ${here(n)}")
            log(failing())
        }
    }
}

fn casts_of_api_interface_objects() {
    assert_eq!(casts(), "[tri 2.0, blob 1, other, other] 1.0 null false true 3.0 true");
    let thrown = common::thrown(|| blob_of(std::sync::Arc::new(Tri())));
    assert!(thrown.as_deref().is_some_and(|t| t.contains("ClassCastException")), "{thrown:?}");
}

fn plain_classes_are_thread_safe_shapes() {
    // (one object: its `var` written through the interface, the cast giving it back)
    assert_eq!(shared(), "11 11 true true blob 11");
    // (drawn by the API: the outline asked of the object itself, on the UI thread)
    let blob = Blob(0);
    let b = blob.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || Drawn(b.clone())));
    rule.wait_for_idle();
    rule.on_node_with_tag("blob").assert_exists();
    assert!(blob.grown() > 0, "{}", blob.grown());
    // (another thread may hold it, not touch it: Kotlin's object is the UI thread's here)
    let shape: std::sync::Arc<dyn Shape> = std::sync::Arc::new(Blob(0));
    let back = std::thread::spawn(move || {
        let touched = common::thrown(std::panic::AssertUnwindSafe(|| kind(shape.clone())));
        (shape, touched)
    })
    .join()
    .expect("the thread ends");
    assert!(back.1.as_deref().is_some_and(|t| t.contains("IllegalStateException")), "{:?}", back.1);
    assert_eq!(kind(back.0), "blob 0");
}

fn objects_say_their_names_from_their_first_reference() {
    // (each on a thread of its own: the object's first touch there is the bare reference, the saved state read back)
    let first = std::thread::spawn(indication).join().expect("the thread ends");
    assert_eq!(first, "NoIndication NoIndication NoIndication");
    let restored = std::thread::spawn(|| {
        let home = <Home as kompoz::runtime::Saveable>::restore(&kompoz::runtime::SavedValue::map::<&str>([]))
            .expect("read back");
        KClass::of_value(&home).qualified_name()
    })
    .join()
    .expect("the thread ends");
    assert_eq!(restored, Some("Home"));
}

fn class_names_are_nullable_strings() {
    assert_eq!(name_of(std::sync::Arc::new(Tri())), Some("Tri".to_string()));
    assert_eq!(names(std::sync::Arc::new(Blob(0))), "Blob Blob Blob 4");
    assert_eq!(or_dash(None::<String>), "-");
}

fn api_types_have_classes() {
    assert_eq!(api_classes(), "Shape RoundedCornerShape LayoutDirection Node false true true");
    // ((stage 18) in its crate's package, as the Kotlin syntax imports it)
    assert_eq!(shape_qualified_name().as_deref(), Some("plyg.kompozr.graphics.Shape"));
}

fn with_context_runs_the_block_on_its_dispatcher() {
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    let l = log.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let l = l.clone();
        Loads(move |s: String| l.borrow_mut().push(s));
    }));
    rule.wait_for_idle();
    // (the block on a worker, the coroutine resumed on the UI thread with its value)
    assert_eq!(*log.borrow(), ["start", "loaded 10 false", "default true", "main 11", "caught bozuk"]);
}

fn main() {
    common::run(&[
        ("casts_of_api_interface_objects", casts_of_api_interface_objects),
        ("plain_classes_are_thread_safe_shapes", plain_classes_are_thread_safe_shapes),
        ("objects_say_their_names_from_their_first_reference", objects_say_their_names_from_their_first_reference),
        ("class_names_are_nullable_strings", class_names_are_nullable_strings),
        ("api_types_have_classes", api_types_have_classes),
        ("with_context_runs_the_block_on_its_dispatcher", with_context_runs_the_block_on_its_dispatcher),
    ]);
}
