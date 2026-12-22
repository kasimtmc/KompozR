::kompoz::__kompoz_feature_material3!("rememberSliderState");
::kompoz::__kompoz_feature_material3!("rememberRangeSliderState");
::kompoz::__kompoz_feature_material3!("RangeSlider");
::kompoz::__kompoz_feature_material3!("Slider");
::kompoz::__kompoz_feature_material3!("Text");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Sliders(bold: bool) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let price = remember(|| ::kompoz::runtime::mutable_state_of!(::core::ops::RangeInclusive::new(200_f32, 800_f32)));
    let whole: ::core::ops::RangeInclusive<f32> = ::core::ops::RangeInclusive::new(0_f32, 1000_f32);
    let picked = ::kompoz::runtime::kt::delegate_of::<::core::option::Option<i32>, _>(remember(|| {
        ::kompoz::runtime::mutable_state_of!(::core::convert::identity::<::core::option::Option<i32>>(
            ::core::option::Option::None
        ))
    }));
    let stars =
        remember_slider_state(value = 3_f32, steps = 3, track_range = ::core::ops::RangeInclusive::new(1_f32, 5_f32));
    let hours = remember_range_slider_state(
        start_value = 9_f32,
        end_value = 17_f32,
        track_range = ::core::ops::RangeInclusive::new(0_f32, 24_f32),
    );
    stars.set_should_auto_snap(false);
    Column(|| {
        RangeSlider(
            value = ::kompoz::runtime::kt::KtDelegate::get_value(&price),
            on_value_change = |it| {
                ::kompoz::runtime::kt::KtMutableDelegate::set_value(&price, it.clone());
            },
            value_range = whole.clone(),
            steps = 19,
        );
        StateSlider(
            state = stars.clone(),
            on_value_change = |v| {
                ::kompoz::runtime::kt::KtMutableDelegate::set_value(
                    &picked,
                    ::core::option::Option::Some(::kompoz::runtime::kt::KtFloat::round_to_int(v)),
                );
            },
            track = ::core::option::Option::Some({
                let __kz_f5: ::std::rc::Rc<dyn ::core::ops::Fn(SliderState)> = ::std::rc::Rc::new({
                    let bold = ::kompoz::runtime::__private::capture(&bold);
                    move |s: SliderState| {
                        SliderDefaults.Track(
                            s.clone(),
                            draw_stop_indicator = ::core::option::Option::Some(if bold {
                                ::core::option::Option::Some({
                                    let __kz_f4: ::std::rc::Rc<
                                        dyn ::core::ops::Fn(&mut ::kompoz::ui::draw::DrawScope, Offset),
                                    > = ::std::rc::Rc::new(
                                        move |this: &mut ::kompoz::ui::draw::DrawScope, it: Offset| {
                                            {
                                                let __kz_a1 = Color::Red;
                                                let __kz_a2 = this.to_px(3.dp());
                                                let __kz_a3 = it;
                                                this.draw_circle(__kz_a1, radius = __kz_a2, center = __kz_a3)
                                            };
                                        },
                                    );
                                    __kz_f4
                                })
                            } else {
                                ::core::option::Option::None
                            }),
                        );
                    }
                });
                __kz_f5
            }),
        );
        StateRangeSlider(
            state = hours.clone(),
            on_value_change = |it| {
                hours.set_start_value(::kompoz::runtime::kt::KtClosedRange::start(&it));
                hours.set_end_value(::kompoz::runtime::kt::KtClosedRange::end_inclusive(&it));
            },
            track = ::core::option::Option::Some({
                let __kz_f6: ::std::rc::Rc<dyn ::core::ops::Fn(RangeSliderState)> =
                    ::std::rc::Rc::new(move |it: RangeSliderState| {
                        SliderDefaults.RangeTrack(it.clone());
                    });
                __kz_f6
            }),
        );
        let inside = ::kompoz::runtime::kt::is_in(&500_f32, &::kompoz::runtime::kt::KtDelegate::get_value(&price))
            && !::kompoz::runtime::kt::KtClosedRange::is_empty(&whole);
        Text(::kompoz::runtime::kt::template!(
            ::kompoz::runtime::kt::KtFloat::round_to_int(::kompoz::runtime::kt::KtClosedRange::start(
                &::kompoz::runtime::kt::KtDelegate::get_value(&price)
            )),
            "–",
            ::kompoz::runtime::kt::KtFloat::round_to_int(::kompoz::runtime::kt::KtClosedRange::end_inclusive(
                &::kompoz::runtime::kt::KtDelegate::get_value(&price)
            )),
            " ",
            ::kompoz::runtime::kt::elvis(::kompoz::runtime::kt::KtDelegate::get_value(&picked), || 0),
            " ",
            inside
        ));
    });
}
