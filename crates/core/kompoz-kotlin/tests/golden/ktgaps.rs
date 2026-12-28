::kompoz::__kompoz_feature_markdown!("parse");
::kompoz::__kompoz_feature_material3!("Text");
::kompoz::__kompoz_feature_material3_adaptive!("Posture");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn outside() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!(types(OutsideObject()), {
        let p = ::kompoz::foundation::text::selection::OffsetProvider::new(move || Offset(1_f32, 2_f32));
        let pinned = ::kompoz::foundation::lazy::layout::LazyLayoutPinnedItemList::new();
        let registry = SaveableStateRegistry::new(::core::option::Option::None);
        let provider = OutsideObject();
        return ::kompoz::runtime::kt::template!(
            p.provide().y(),
            " ",
            pinned.is_empty(),
            " ",
            registry.consume_restored("k").is_none(),
            " ",
            provider.item_count()
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[doc(hidden)]
pub(crate) struct __KzOutsideObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[derive(:: core :: clone :: Clone)]
pub(crate) struct OutsideObject {
    #[doc(hidden)]
    pub __kz_this: ::std::rc::Rc<__KzOutsideObject>,
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named(type)]
pub(crate) fn OutsideObject() -> OutsideObject {
    OutsideObject::__kz_new()
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl OutsideObject {
    #[doc(hidden)]
    pub(crate) fn __kz_new() -> OutsideObject {
        ::kompoz::runtime::kt::kt_class_named::<OutsideObject>(
            ::core::option::Option::None,
            ::core::option::Option::None,
        );
        ::kompoz::runtime::kt::kt_object_class::<OutsideObject>(::core::option::Option::None);
        let __kz_this = OutsideObject { __kz_this: ::std::rc::Rc::new(__KzOutsideObject {}) };
        __kz_this.__kz_init();
        __kz_this
    }
    #[doc(hidden)]
    #[allow(unused_variables)]
    fn __kz_init(&self) {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({})
    }
    pub fn item_count(&self) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ 3 })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
#[::kompoz::runtime::named]
impl OutsideObject {
    #[track_caller]
    pub fn item(&self, index: i32, key: LazyKey) {
        let __kz_receiver = ::core::clone::Clone::clone(self);
        ::kompoz::runtime::kompozable_block!({
            __kz_member_OutsideObject_item(__kz_receiver, index = index, key = key)
        })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::PartialEq for OutsideObject {
    fn eq(&self, other: &Self) -> bool {
        ::std::rc::Rc::ptr_eq(&self.__kz_this, &other.__kz_this)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::cmp::Eq for OutsideObject {}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::hash::Hash for OutsideObject {
    fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
        ::core::ptr::hash(::std::rc::Rc::as_ptr(&self.__kz_this), state)
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtHashCode for OutsideObject {
    fn kt_hash_code(&self) -> i32 {
        ::kompoz::runtime::kt::identity_hash_code(::std::rc::Rc::as_ptr(&self.__kz_this) as *const ())
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::runtime::kt::KtToString for OutsideObject {
    fn kt_write(&self, __kz_out: &mut ::std::string::String) {
        __kz_out.push_str(&::kompoz::runtime::kt::default_to_string_of(
            "Object",
            ::kompoz::runtime::kt::KtHashCode::kt_hash_code(self),
        ))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Display for OutsideObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::core::fmt::Debug for OutsideObject {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str(&::kompoz::runtime::kt::KtToString::kt_to_string(self))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[allow(dead_code)]
impl ::kompoz::foundation::lazy::layout::LazyLayoutItemProvider for OutsideObject {
    fn item_count(&self) -> i32 {
        OutsideObject::item_count(self)
    }
    fn item(&self, index: i32, key: &LazyKey) {
        OutsideObject::item(self, index, ::core::clone::Clone::clone(key))
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable(types(OutsideObject()))]
#[doc(hidden)]
pub fn __kz_member_OutsideObject_item(__kz_this: OutsideObject, index: i32, key: LazyKey) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    BasicText(::kompoz::runtime::kt::template!("Item ", index));
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Items(provider: ::std::rc::Rc<dyn ::kompoz::foundation::lazy::layout::LazyLayoutItemProvider>) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::foundation::lazy::layout::LazyLayout(
        item_provider = {
            let __kz_f1: ::std::rc::Rc<
                dyn ::core::ops::Fn() -> ::std::rc::Rc<dyn ::kompoz::foundation::lazy::layout::LazyLayoutItemProvider>,
            > = ::std::rc::Rc::new({
                let provider = ::kompoz::runtime::__private::capture(&provider);
                move || -> ::std::rc::Rc<dyn ::kompoz::foundation::lazy::layout::LazyLayoutItemProvider> {
                    provider.clone()
                }
            });
            __kz_f1
        },
        modifier = Modifier.fill_max_size(),
        measure_policy = {
            let __kz_f2: ::std::rc::Rc<dyn ::kompoz::foundation::lazy::layout::LazyLayoutMeasurePolicy> =
                ::std::rc::Rc::new(
                    move |this: &::kompoz::foundation::lazy::layout::LazyLayoutMeasureScope,
                          constraints: Constraints| {
                        this.layout(constraints.max_width(), constraints.max_height(), move |this1| {
                            let _ = &this1;
                        })
                    },
                );
            __kz_f2
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn fields() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let mut blocks = ::kompoz::markdown::parser::parse("# Notes\n\n- one\n- two\n");
        let heading = ::kompoz::runtime::kt::KtList::get(&blocks, 0);
        let list = ::kompoz::runtime::kt::KtList::get(&blocks, 1);
        let done = ::kompoz::runtime::kt::Ref::new(0);
        let action = ::kompoz::foundation::text::context_menu_area::TextContextMenuAction::new(true, {
            let done = ::kompoz::runtime::__private::capture(&done);
            move || {
                ::kompoz::runtime::kt::post_inc(&done);
            }
        });
        ((action).execute)();
        ((action).execute)();
        return ::kompoz::runtime::kt::template!(
            ::core::clone::Clone::clone(&(heading).level),
            " ",
            ::core::clone::Clone::clone(&(heading).kind) == ::kompoz::markdown::parser::BlockKind::Heading,
            " ",
            ::core::clone::Clone::clone(&(list).tight),
            " ",
            ::kompoz::runtime::kt::KtList::size(&::core::clone::Clone::clone(&(list).children)),
            " ",
            ::core::clone::Clone::clone(&(action).enabled),
            " ",
            ::kompoz::runtime::kt::KtDelegate::get_value(&done)
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
# [:: kompoz :: runtime :: named (pub trait I32JoinExt)]
impl i32 {
    fn join(self, other: i32) -> i32 {
        #[allow(unused_imports)]
        use ::kompoz::runtime::kt::ext::*;
        ::kompoz::runtime::named_args!({ self * 10 + other })
    }
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn precedence(none: impl ::core::convert::Into<::core::option::Option<i32>>) -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let none: ::core::option::Option<i32> = ::core::convert::Into::into(none);
    ::kompoz::runtime::named_args!({
        let a = (1 + 2).join(3);
        let b = ::kompoz::runtime::kt::elvis(none, || (1 as i32).join(2));
        let c = (1 as i32).join(2) > 11;
        let d = ((-2) as i32).join(3);
        let e = (2 * 3).join(4 - 1);
        let f = ::kompoz::runtime::kt::is_in(&(1 as i32).join(2), &::kompoz::runtime::kt::set_of([12]));
        let enter = (fade_in() + slide_in_vertically(initial_offset_y = move |it| it)).together_with(fade_out());
        return ::kompoz::runtime::kt::template!(
            a,
            " ",
            b,
            " ",
            c,
            " ",
            d,
            " ",
            e,
            " ",
            f,
            " ",
            enter.target_content_z_index()
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn collections() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let mut s = ::kompoz::runtime::kt::KtSetExt::set_plus_element(&::kompoz::runtime::kt::set_of([1, 2]), 3);
        let mut s2 = ::kompoz::runtime::kt::KtSetExt::set_minus_element(&::kompoz::runtime::kt::set_of([1, 2, 3]), 2);
        let mut s3 = ::kompoz::runtime::kt::KtSetExt::set_plus(
            &::kompoz::runtime::kt::set_of([1]),
            &::kompoz::runtime::kt::list_of([1, 4]),
        );
        let mut s4 = ::kompoz::runtime::kt::KtSetExt::set_minus(
            &::kompoz::runtime::kt::set_of([1, 2, 3]),
            &::kompoz::runtime::kt::set_of([1, 3]),
        );
        let ms = ::kompoz::runtime::kt::mutable_set_of([5]);
        let s5 = ::kompoz::runtime::kt::KtSetExt::set_plus_element(&ms, 6);
        let mut acc = ::kompoz::runtime::kt::set_of([::std::string::String::from("x")]);
        acc = ::kompoz::runtime::kt::KtSetExt::set_plus_element(&acc, ::std::string::String::from("y"));
        acc = ::kompoz::runtime::kt::KtSetExt::set_minus_element(&acc, ::std::string::String::from("x"));
        let mut m = ::kompoz::runtime::kt::KtMapExt::plus(
            &::kompoz::runtime::kt::map_of([::kompoz::runtime::kt::to(1, ::std::string::String::from("a"))]),
            (::kompoz::runtime::kt::to(2, ::std::string::String::from("b"))),
        );
        let mut m2 = ::kompoz::runtime::kt::KtMapExt::plus_map(
            &m,
            &::kompoz::runtime::kt::map_of([::kompoz::runtime::kt::to(3, ::std::string::String::from("c"))]),
        );
        let mut m3 = ::kompoz::runtime::kt::KtMapExt::plus_pairs(
            &m,
            &::kompoz::runtime::kt::list_of([
                ::kompoz::runtime::kt::to(4, ::std::string::String::from("d")),
                ::kompoz::runtime::kt::to(1, ::std::string::String::from("z")),
            ]),
        );
        let mut m4 = ::kompoz::runtime::kt::KtMapExt::minus_keys(&m2, &::kompoz::runtime::kt::list_of([1, 3]));
        let mut m5 = ::kompoz::runtime::kt::KtMapExt::minus(&m2, 2);
        let sets = ::kompoz::runtime::kt::KtList::join_to_string(
            &::kompoz::runtime::kt::list_of([s.clone(), s2.clone(), s3.clone(), s4.clone(), s5.clone()]),
            " ",
            "",
            "",
            -1,
            "...",
            ::core::option::Option::Some(&|it| {
                ::kompoz::runtime::kt::KtList::join_to_string(&it, ",", "", "", -1, "...", ::core::option::Option::None)
            }),
        );
        let maps = ::kompoz::runtime::kt::KtList::join_to_string(
            &::kompoz::runtime::kt::list_of([m2.clone(), m3.clone(), m4.clone(), m5.clone()]),
            " ",
            "",
            "",
            -1,
            "...",
            ::core::option::Option::Some(&|it| {
                ::kompoz::runtime::kt::KtList::join_to_string(
                    &::kompoz::runtime::kt::KtMapExt::entries(&it),
                    ",",
                    "",
                    "",
                    -1,
                    "...",
                    ::core::option::Option::Some(&|e| {
                        ::kompoz::runtime::kt::template!(
                            ::kompoz::runtime::kt::KtMapEntry::key(&e),
                            ::kompoz::runtime::kt::KtMapEntry::value(&e)
                        )
                    }),
                )
            }),
        );
        return ::kompoz::runtime::kt::template!(
            sets,
            " ",
            ::kompoz::runtime::kt::KtList::join_to_string(&acc, ",", "", "", -1, "...", ::core::option::Option::None),
            " ",
            ::kompoz::runtime::kt::kt_is::<::kompoz::runtime::kt::KtSet<i32>, _>(&s),
            " ",
            maps
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn size_class() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let w: Material3WindowWidthSizeClass = Material3WindowWidthSizeClass::Compact;
        return ::kompoz::runtime::kt::template!(
            w == Material3WindowWidthSizeClass::Compact,
            " ",
            w == Material3WindowWidthSizeClass::Expanded
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn shapes() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let named = rounded_corner_shape_dp(top_start = 4.dp(), bottom_end = 8.dp());
        let each = rounded_corner_shape_dp(4.dp(), 0.dp(), 8.dp(), bottom_start = 0.dp());
        let percent = rounded_corner_shape_of_percent(50);
        let px = rounded_corner_shape_of_px(4_f32);
        let size = rounded_corner_shape_of_size(2.dp());
        let corner = CornerSize(12.dp());
        let cut = cut_corner_shape_percent(top_start_percent = 20);
        let absolute = absolute_rounded_corner_shape_px(top_left = 3_f32);
        return ::kompoz::runtime::kt::KtList::join_to_string(
            &::kompoz::runtime::kt::list_of([
                named == each,
                percent == CircleShape,
                px == RoundedCornerShape(corner_size_of_px(4_f32)),
                size == rounded_corner_shape_dp(2.dp(), 2.dp(), 2.dp(), bottom_start = 2.dp()),
                RoundedCornerShape(corner.clone()) == rounded_corner_shape_of_size(12.dp()),
                RoundedCornerShape(corner_size_of_percent(10)) == rounded_corner_shape_of_percent(10),
                cut == cut_corner_shape_of_corners(
                    corner_size_of_percent(20),
                    corner_size_of_percent(0),
                    corner_size_of_percent(0),
                    corner_size_of_percent(0),
                ),
                absolute == absolute_rounded_corner_shape_px(3_f32, 0_f32, 0_f32, bottom_left = 0_f32),
            ]),
            " ",
            "",
            "",
            -1,
            "...",
            ::core::option::Option::None,
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn BothWays(#[default(Arrangement::SpaceBetween)] arrangement: HorizontalOrVerticalArrangement) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    Row(
        horizontal_arrangement =
            ::core::convert::Into::<HorizontalArrangement>::into(::core::convert::Into::<HorizontalArrangement>::into(
                arrangement.clone(),
            )),
        content = || {
            Text("a");
        },
    );
    Column(
        vertical_arrangement = ::core::convert::Into::<VerticalArrangement>::into(::core::convert::Into::<
            VerticalArrangement,
        >::into(arrangement.clone())),
        content = || {
            Text("b");
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn spacing_of(arrangement: HorizontalOrVerticalArrangement) -> Dp {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({ arrangement.spacing() })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn arrangements() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let both: HorizontalOrVerticalArrangement = Arrangement::spaced_by(4.dp());
        let row: HorizontalArrangement = ::core::convert::Into::<HorizontalArrangement>::into(both.clone());
        let column: VerticalArrangement = ::core::convert::Into::<VerticalArrangement>::into(both.clone());
        let end: HorizontalArrangement = Arrangement::spaced_by_horizontal(6.dp(), Alignment::End);
        let bottom: VerticalArrangement = Arrangement::spaced_by_vertical(2.dp(), Alignment::Bottom);
        let centered = Arrangement::aligned_horizontal(Alignment::CenterHorizontally);
        let top = Arrangement::aligned_vertical(Alignment::Top);
        let absolute = AbsoluteArrangement::spaced_by_vertical(3.dp(), Alignment::Top);
        return ::kompoz::runtime::kt::template!(
            ::kompoz::runtime::kt::KtList::join_to_string(
                &::kompoz::runtime::kt::list_of([
                    row.spacing(),
                    column.spacing(),
                    end.spacing(),
                    bottom.spacing(),
                    spacing_of(Arrangement::spaced_by(5.dp())),
                    centered.spacing(),
                    top.spacing(),
                    absolute.spacing()
                ]),
                " ",
                "",
                "",
                -1,
                "...",
                ::core::option::Option::None
            ),
            ::kompoz::runtime::kt::template!(" ", end == Arrangement::spaced_by_horizontal(6.dp(), Alignment::End))
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn nested() -> ::std::string::String {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        let posture: ::kompoz::ui::media_query::Posture = ::kompoz::ui::media_query::Posture::Tabletop;
        let keyboard: ::kompoz::ui::media_query::KeyboardKind = ::kompoz::ui::media_query::KeyboardKind::Physical;
        let precision = ::kompoz::ui::media_query::PointerPrecision::Fine;
        let distance: ::kompoz::ui::media_query::ViewingDistance = ::kompoz::ui::media_query::ViewingDistance::Far;
        let adaptive: Posture = Posture();
        let text = build_annotated_string(|this: &mut AnnotatedStringBuilder| {
            this.with_style(SpanStyle(font_weight = ::core::option::Option::Some(FontWeight::Bold)), |this1| {
                this1.append(::std::string::String::from("ab"))
            });
            this.append(::std::string::String::from("c"));
        });
        let mut ranges = text.span_styles();
        return ::kompoz::runtime::kt::template!(
            ::kompoz::runtime::kt::KtList::join_to_string(
                &::kompoz::runtime::kt::list_of([
                    posture == ::kompoz::ui::media_query::Posture::Tabletop,
                    keyboard == ::kompoz::ui::media_query::KeyboardKind::Physical,
                    precision != ::kompoz::ui::media_query::PointerPrecision::Coarse,
                    distance == ::kompoz::ui::media_query::ViewingDistance::Far,
                    !adaptive.is_tabletop()
                ]),
                " ",
                "",
                "",
                -1,
                "...",
                ::core::option::Option::None
            ),
            ::kompoz::runtime::kt::template!(
                " ",
                ::kompoz::runtime::kt::KtList::size(&ranges),
                " ",
                start_of(::kompoz::runtime::kt::KtList::get(&ranges, 0)),
                " ",
                ::core::clone::Clone::clone(&(::kompoz::runtime::kt::KtList::get(&ranges, 0)).end)
            )
        );
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn start_of(range: Range<SpanStyle>) -> i32 {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::runtime::kt::exact::<i32, _>(::core::clone::Clone::clone(&(range).start))
    })
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
pub fn aliased() -> bool {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    ::kompoz::runtime::named_args!({
        ::kompoz::ui::media_query::Posture::Flat != ::kompoz::ui::media_query::Posture::Tabletop
    })
}
#[allow(unused_imports)]
use ::kompoz::foundation::lazy::layout::LazyLayoutItemProvider as _;
// error 172:12: `enabled` is a field of `TextContextMenuAction`, a Rust value copied where Kotlin shares an object: it is read, not written (make a new `TextContextMenuAction` with the value)
