//! (stage 18) What the open-items audit couldn't decide from the notes, settled by running it as Kotlin runs it.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

// ---- a value's `::class` and Kotlin's names of classes -------------------------------------------------------------

mod class_names {
    use kompoz::prelude::*;
    kompoz! {
        class Box

        fun names(): String {
            val shape: Shape = RoundedCornerShape(4.dp)
            val any: Any = Box()
            val n: Any = 1
            val s: Any = "a"
            val f: Any = 1.5f
            return "${shape::class.simpleName} ${shape::class.qualifiedName} ${any::class.simpleName} " +
                "${any::class.qualifiedName} ${n::class.simpleName} ${n::class.qualifiedName} ${s::class.simpleName} " +
                "${s::class.qualifiedName} ${f::class.simpleName} ${Int::class.qualifiedName} ${String::class.simpleName}"
        }

        fun others(): String {
            val d: Any = 2.seconds
            val p: Any = PaddingValues(1.dp)
            return "${d::class.simpleName} ${d::class.qualifiedName} ${p::class.qualifiedName} " +
                "${Shape::class.qualifiedName} ${Modifier.Node::class.qualifiedName}"
        }
    }
}

fn class_names_are_kotlin_s() {
    assert_eq!(
        class_names::names(),
        "RoundedCornerShape plyg.kompozr.graphics.RoundedCornerShape Box Box Int kotlin.Int String kotlin.String \
         Float kotlin.Int String"
    );
    // (Kotlin's own, the JVM's, the API's in its package, one Kotlin names otherwise by its name there)
    assert_eq!(
        class_names::others(),
        "Duration kotlin.time.Duration plyg.kompozr.foundation.PaddingValues plyg.kompozr.graphics.Shape \
         plyg.kompozr.ui.Modifier.Node"
    );
}

// ---- `super@Outer.f()` -----------------------------------------------------------------------------------------------

mod labelled_super {
    use kompoz::prelude::*;
    kompoz! {
        open class Base {
            open fun name(): String = "base"
        }

        open class Other {
            open fun name(): String = "other"
        }

        class Shelf : Base() {
            override fun name(): String = "shelf"
            inner class Slot : Other() {
                override fun name(): String = "slot"
                fun all(): String = super@Shelf.name() + " " + super.name() + " " + super@Slot.name() + " " +
                    this@Shelf.name() + " " + name()
            }
        }

        fun slotAll(): String = Shelf().Slot().all()
    }
}

fn labelled_super_calls_the_outer_s_base() {
    assert_eq!(labelled_super::slot_all(), "base other other shelf slot");
}

// ---- lambdas given by name to a builder call -------------------------------------------------------------------------

mod by_name {
    use kompoz::prelude::*;
    kompoz! {
        @Kompozable
        fun Twice(before: () -> Unit, label: String = "", after: () -> Unit = {}) {
            before()
            before()
            after()
            Text(label)
        }

        @Kompozable
        fun Counted(seen: (Int) -> Unit) {
            var count = 0
            Twice(before = { count += 1 }, after = { count += 10 })
            Twice(label = "x", before = { count += 100 })
            seen(count)
        }
    }
}

fn lambdas_by_name_share_the_function_s_vars() {
    let seen = std::rc::Rc::new(std::cell::Cell::new(0));
    let s = seen.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = s.clone();
        by_name::Counted(move |n| s.set(n))
    }));
    rule.wait_for_idle();
    assert_eq!(seen.get(), 212);
}

// ---- smart casts inside a safe call's own arguments ------------------------------------------------------------------

mod safe_call_cast {
    use kompoz::prelude::*;
    kompoz! {
        class Image(val n: Int) {
            fun gainmap(): Int = n * 2
            fun encodeJpeg(quality: Int): String = "jpeg$quality"
        }

        fun f(x: Int): Int = x + 1

        fun encoded(image: Image?): String? = image?.encodeJpeg(f(image.gainmap()))
    }
}

fn a_safe_call_s_arguments_see_its_receiver_cast() {
    assert_eq!(safe_call_cast::encoded(Some(safe_call_cast::Image(3))).as_deref(), Some("jpeg7"));
    assert_eq!(safe_call_cast::encoded(None), None);
}

// ---- a DrawScope's `density` -----------------------------------------------------------------------------------------

mod draw_density {
    use kompoz::prelude::*;
    kompoz! {
        @Kompozable
        fun Dense(seen: (Float, Float, Float) -> Unit) {
            Canvas(Modifier.size(10.dp)) {
                val d: Float = density
                seen(d, density * 2f, 1.dp.toPx() + fontScale)
            }
        }
    }
}

fn a_draw_scope_s_density_is_a_float() {
    let seen = std::rc::Rc::new(std::cell::Cell::new((0.0, 0.0, 0.0)));
    let s = seen.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = s.clone();
        draw_density::Dense(move |a, b, c| s.set((a, b, c)))
    }));
    rule.draw();
    let (a, b, c) = seen.get();
    assert_eq!((a, b, c), (1.0, 2.0, 2.0));
}

// ---- custom style scopes and state keys; the inherited text style flag ----------------------------------------------

mod custom_styles {
    use kompoz::prelude::*;
    kompoz! {
        val Muted = StyleStateKey(false)

        @Kompozable
        fun Keyed(muted: Boolean) {
            val interactionSource = remember { MutableInteractionSource() }
            val styleState = remember(interactionSource) { MutableStyleState(interactionSource) }
            styleState[Muted] = muted
            Box(
                Modifier
                    .clickable(interactionSource = interactionSource, indication = null, onClick = {})
                    .styleable(styleState) {
                        size(20.dp)
                        background(Color.Red)
                        state(Muted) { background(Color.Gray) }
                    }
                    .testTag("anahtar")
            )
        }

        fun inheritTextStyle(on: Boolean): Boolean {
            KompozFoundationFlags.isInheritedTextStyleEnabled = on
            return KompozFoundationFlags.isInheritedTextStyleEnabled
        }

        @Kompozable
        fun Inherited() {
            Column {
                Box(Modifier.styleable(null) { fontSize(40.sp); contentColor(Color.Red) }) {
                    BasicText("miras", modifier = Modifier.testTag("miras"))
                }
                BasicText("dışarıda", modifier = Modifier.testTag("dışarıda"))
            }
        }
    }
}

fn state_keys_set_by_a_component() {
    let muted = mutable_state_of(false);
    let m = muted.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || custom_styles::Keyed(m.get())));
    assert_eq!(rule.draw().rect_colors[0], Color::Red);
    muted.set(true);
    rule.wait_for_idle();
    assert_eq!(rule.draw().rect_colors[0], Color::Gray);
}

fn the_inherited_text_style_flag_written_from_kotlin() {
    assert!(custom_styles::inherit_text_style(true));
    let rule = KompozTestRule::new(custom_styles::Inherited);
    let height = |tag: &str| rule.on_node_with_tag(tag).get_unclipped_bounds_in_root().height();
    let (inside, outside) = (height("miras"), height("dışarıda"));
    let c = rule.draw();
    let red = c.texts.iter().position(|t| t == "miras").map(|i| c.colors[i]);
    assert!(!custom_styles::inherit_text_style(false));
    assert!(inside > outside * 1.5, "{inside} {outside}");
    assert_eq!(red, Some(Color::Red));
}

// ---- custom style scopes and state keys of classes of their own ------------------------------------------------------

mod key_classes {
    use kompoz::prelude::*;
    kompoz! {
        // (state keys of classes of their own: an object, and one counting the taps it is told of — an interaction
        // of a kind a state doesn't know itself, as Compose tells its keys only those)
        object Silent : StyleStateKey<Boolean>(false)

        class Tapped : Interaction

        class Taps : StyleStateKey<Int>(0) {
            override suspend fun processInteraction(interaction: Interaction, styleState: MutableStyleState) {
                if (interaction is Tapped) {
                    styleState[this] = styleState[this] + 1
                }
            }
        }

        val TapsKey = Taps()

        fun tap(source: MutableInteractionSource) {
            source.tryEmit(Tapped())
        }

        @Kompozable
        fun Tapping(silent: Boolean, interactionSource: MutableInteractionSource) {
            val styleState = remember(interactionSource) {
                MutableStyleState(interactionSource).also { it[TapsKey] = 0 }
            }
            styleState[Silent] = silent
            Box(
                Modifier
                    .styleable(styleState) {
                        size(20.dp)
                        background(Color.Red)
                        state(Silent) { background(Color.Gray) }
                        if (state[TapsKey] >= 2) background(Color.Blue)
                    }
            )
        }

        fun same(): Boolean = Silent == Silent && TapsKey == TapsKey && !Silent.defaultValue && TapsKey.defaultValue == 0
    }
}

fn state_keys_of_their_own_classes() {
    assert!(key_classes::same());
    let silent = mutable_state_of(false);
    let source = MutableInteractionSource::new();
    let (s, src) = (silent.clone(), source.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || key_classes::Tapping(s.get(), src.clone())));
    assert_eq!(rule.draw().rect_colors[0], Color::Red);
    silent.set(true);
    rule.wait_for_idle();
    assert_eq!(rule.draw().rect_colors[0], Color::Gray);
    silent.set(false);
    rule.wait_for_idle();
    // (two taps told to the key: its own processing counts them)
    key_classes::tap(source.clone());
    rule.wait_for_idle();
    assert_eq!(rule.draw().rect_colors[0], Color::Red);
    key_classes::tap(source.clone());
    rule.wait_for_idle();
    assert_eq!(rule.draw().rect_colors[0], Color::Blue);
}

// ---- `lookaheadScopeCoordinates` of a placement scope ----------------------------------------------------------------

mod lookahead_coordinates {
    use kompoz::prelude::*;
    kompoz! {
        // (as Compose's LookaheadLayoutCoordinatesSample reads them: the scope's coordinates while placing, from the
        // approach's own scope and through `with(lookaheadScope)`)
        @Kompozable
        fun Placed(seen: (IntOffset, IntOffset, IntOffset) -> Unit) {
            LookaheadScope {
                val lookaheadScope = this
                Box(Modifier.fillMaxSize()) {
                    Box(
                        Modifier.padding(start = 30.dp, top = 10.dp).size(20.dp).approachLayout(
                            isMeasurementApproachInProgress = { false },
                            isPlacementApproachInProgress = { lookaheadCoordinates ->
                                val target =
                                    lookaheadScopeCoordinates.localLookaheadPositionOf(lookaheadCoordinates).round()
                                target.x < 0
                            },
                            approachMeasure = { measurable, constraints ->
                                val placeable = measurable.measure(constraints)
                                layout(placeable.width, placeable.height) {
                                    val coordinates = coordinates
                                    if (coordinates != null) {
                                        val target =
                                            with(lookaheadScope) {
                                                lookaheadScopeCoordinates.localLookaheadPositionOf(coordinates).round()
                                            }
                                        val placementOffset =
                                            with(lookaheadScope) {
                                                lookaheadScopeCoordinates.localPositionOf(coordinates, Offset.Zero).round()
                                            }
                                        val own = lookaheadScopeCoordinates.localPositionOf(coordinates, Offset.Zero).round()
                                        seen(target, placementOffset, own)
                                    }
                                    placeable.place(0, 0)
                                }
                            },
                        )
                    )
                }
            }
        }
    }
}

fn lookahead_scope_coordinates_as_a_property() {
    let seen = std::rc::Rc::new(std::cell::Cell::new(None));
    let s = seen.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = s.clone();
        lookahead_coordinates::Placed(move |a, b, c| s.set(Some((a, b, c))))
    }));
    rule.wait_for_idle();
    let d = rule.density().density;
    let (target, placed, own) = seen.get().expect("placed");
    let expected = IntOffset::new((30.0 * d).round() as i32, (10.0 * d).round() as i32);
    assert_eq!((target, placed, own), (expected, expected, expected));
}

// ---- objects of SharedContentConfig and OverlayClip ------------------------------------------------------------------

mod shared_objects {
    use kompoz::prelude::*;
    kompoz! {
        // (Compose's SharedContentConfigSample's config)
        val Alternative = object : SharedTransitionScope.SharedContentConfig {
            override fun SharedTransitionScope.SharedContentState
                .alternativeTargetBoundsInTransitionScopeAfterRemoval(
                targetBoundsBeforeRemoval: Rect,
                sharedTransitionLayoutSize: Size,
            ): Rect? {
                if (targetBoundsBeforeRemoval.bottom >= sharedTransitionLayoutSize.height) {
                    return Rect(
                        Offset(targetBoundsBeforeRemoval.left, sharedTransitionLayoutSize.height + 300f),
                        targetBoundsBeforeRemoval.size,
                    )
                }
                if (targetBoundsBeforeRemoval.top < 0) {
                    return Rect(
                        Offset(targetBoundsBeforeRemoval.left, -300 - targetBoundsBeforeRemoval.height),
                        targetBoundsBeforeRemoval.size,
                    )
                }
                return targetBoundsBeforeRemoval
            }
        }

        // (an overlay clip of its own: the bounds' left half)
        val HalfClip = object : OverlayClip {
            override fun getClipPath(
                sharedContentState: SharedTransitionScope.SharedContentState,
                bounds: Rect,
                layoutDirection: LayoutDirection,
                density: Density,
            ): Path? = Path().apply { addRect(Rect(bounds.left, bounds.top, bounds.center.x, bounds.bottom)) }
        }

        @Kompozable
        fun Alternatives(seen: (Rect?, Rect?, Path?) -> Unit) {
            SharedTransitionLayout {
                val state = rememberSharedContentState("k", Alternative)
                val below = with(Alternative) {
                    state.alternativeTargetBoundsInTransitionScopeAfterRemoval(Rect(0f, 900f, 10f, 1010f), Size(100f, 1000f))
                }
                val within = with(Alternative) {
                    state.alternativeTargetBoundsInTransitionScopeAfterRemoval(Rect(1f, 2f, 3f, 4f), Size(100f, 1000f))
                }
                seen(below, within, HalfClip.getClipPath(state, Rect(0f, 0f, 10f, 10f), LayoutDirection.Ltr, Density(1f)))
            }
        }

        // (Compose's DynamicallyEnableSharedElementsSample: a config enabling the shared element from A to B only)
        @Kompozable
        fun Screens(targetState: String, enabledSeen: (Boolean) -> Unit) {
            val listOfEnabledStatePairs = remember { mutableStateListOf("A" to "B") }
            SharedTransitionLayout {
                Box(Modifier.fillMaxSize()) {
                    val animatedContentTransition = updateTransition(targetState)
                    val config = remember {
                        object : SharedTransitionScope.SharedContentConfig {
                            override val SharedContentState.isEnabled: Boolean
                                get() {
                                    val on = listOfEnabledStatePairs.contains(
                                        animatedContentTransition.currentState to animatedContentTransition.targetState
                                    )
                                    enabledSeen(on)
                                    return on
                                }
                        }
                    }
                    animatedContentTransition.AnimatedContent(
                        transitionSpec = { fadeIn() togetherWith fadeOut() using null }
                    ) {
                        val size = if (it == "A") 20.dp else 40.dp
                        Box(
                            Modifier.sharedElement(
                                rememberSharedContentState("square", config),
                                this@AnimatedContent,
                                clipInOverlayDuringTransition = HalfClip,
                            ).size(size).background(Color.Red)
                        )
                    }
                }
            }
        }
    }
}

fn shared_content_configs_and_overlay_clips_of_kotlin_objects() {
    use kompoz::graphics::Rect;
    let seen = std::rc::Rc::new(std::cell::RefCell::new(None));
    let s = seen.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = s.clone();
        shared_objects::Alternatives(move |a, b, p| *s.borrow_mut() = Some((a, b, p.map(|p| p.get_bounds()))))
    }));
    rule.wait_for_idle();
    let (below, within, clip) = (*seen.borrow()).expect("composed");
    assert_eq!(below, Some(Rect::new(0.0, 1300.0, 10.0, 1410.0)));
    assert_eq!(within, Some(Rect::new(1.0, 2.0, 3.0, 4.0)));
    assert_eq!(clip, Some(Rect::new(0.0, 0.0, 5.0, 10.0)));
    let enabled = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let target = mutable_state_of("A".to_string());
    let (t, e) = (target.clone(), enabled.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let e = e.clone();
        shared_objects::Screens(t.get(), move |on| e.borrow_mut().push(on))
    }));
    rule.wait_for_idle();
    target.set("B".to_string());
    rule.wait_for_idle();
    assert!(enabled.borrow().contains(&true), "{:?}", enabled.borrow());
}

mod custom_scope {
    use kompoz::prelude::*;
    kompoz! {
        // (Compose's StyleStateKeySample, its module-scope declarations as the sample gives them)
        interface MediaPlayerStyleScope : StyleScope

        fun interface MediaPlayerStyle : CustomStyle<MediaPlayerStyleScope> {
            companion object : MediaPlayerStyle {
                override fun MediaPlayerStyleScope.applyStyle() {}
            }
        }

        fun MediaPlayerStyle.toStyle(): Style = Style {
            val scope = object : StyleScope by this, MediaPlayerStyleScope {}
            with(scope) { applyStyle() }
        }

        val playingStateKey = StyleStateKey(false)

        fun MediaPlayerStyleScope.playerPlaying(block: () -> Unit) {
            state(playingStateKey, block)
        }

        @Kompozable
        fun MediaPlayer(
            url: String,
            modifier: Modifier = Modifier,
            style: MediaPlayerStyle = MediaPlayerStyle,
            playing: Boolean = true,
        ) {
            val styleState = rememberUpdatedStyleState(null) { state -> state[playingStateKey] = playing }
            Box(modifier = modifier.styleable(styleState, style.toStyle())) {
                // Implementation of the media player
            }
        }

        @Kompozable
        fun StyleStateKeySample(playing: Boolean) {
            MediaPlayer(
                url = "https://example.com/media/video",
                modifier = Modifier.size(20.dp),
                playing = playing,
                style = {
                    borderWidth(2.dp)
                    borderColor(Color.Gray)
                    // This only sets the border color to green when the media player is playing
                    playerPlaying { borderColor(Color.Green) }
                },
            )
        }

        @Kompozable
        fun Plain() {
            MediaPlayer(url = "", modifier = Modifier.size(20.dp).border(2.dp, Color.Blue))
        }

        // (an extension of the style scope itself, called in a style)
        fun StyleScope.red() {
            background(Color.Red)
        }

        @Kompozable
        fun Red() {
            Box(Modifier.size(20.dp).styleable(null, Style { red() }))
        }
    }
}

fn custom_style_scopes_as_compose_s_sample() {
    let playing = mutable_state_of(false);
    let p = playing.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || custom_scope::StyleStateKeySample(p.get())));
    assert_eq!(rule.draw().stroke_colors, vec![Color::Gray]);
    playing.set(true);
    rule.wait_for_idle();
    assert_eq!(rule.draw().stroke_colors, vec![Color::Green]);
    // (the companion object, the style by default: nothing of its own)
    let rule = KompozTestRule::new(custom_scope::Plain);
    assert_eq!(rule.draw().stroke_colors, vec![Color::Blue]);
    let rule = KompozTestRule::new(custom_scope::Red);
    assert!(rule.draw().rect_colors.contains(&Color::Red));
}

fn main() {
    common::run(&[
        ("class_names_are_kotlin_s", class_names_are_kotlin_s),
        ("labelled_super_calls_the_outer_s_base", labelled_super_calls_the_outer_s_base),
        ("lambdas_by_name_share_the_function_s_vars", lambdas_by_name_share_the_function_s_vars),
        ("a_safe_call_s_arguments_see_its_receiver_cast", a_safe_call_s_arguments_see_its_receiver_cast),
        ("a_draw_scope_s_density_is_a_float", a_draw_scope_s_density_is_a_float),
        ("state_keys_set_by_a_component", state_keys_set_by_a_component),
        ("the_inherited_text_style_flag_written_from_kotlin", the_inherited_text_style_flag_written_from_kotlin),
        ("state_keys_of_their_own_classes", state_keys_of_their_own_classes),
        ("lookahead_scope_coordinates_as_a_property", lookahead_scope_coordinates_as_a_property),
        (
            "shared_content_configs_and_overlay_clips_of_kotlin_objects",
            shared_content_configs_and_overlay_clips_of_kotlin_objects,
        ),
        ("custom_style_scopes_as_compose_s_sample", custom_style_scopes_as_compose_s_sample),
    ]);
}
