::kompoz::__kompoz_feature_scaling!("SmoothScaling");
::kompoz::__kompoz_feature_material3!("Text");
::kompoz::__kompoz_feature_scaling!("fluid");
::kompoz::__kompoz_feature_scaling!("currentSmoothWindowSizeClass");
::kompoz::__kompoz_feature_scaling!("AdaptiveRow");
::kompoz::__kompoz_feature_material3!("Button");
::kompoz::__kompoz_feature_material3!("TextButton");
::kompoz::__kompoz_feature_scaling!("SmoothScalingPolicy");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn C(on_save: impl ::core::ops::Fn() + 'static) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    SmoothScaling(
        policy = SmoothScalingDefaults::desktop(),
        content = || {
            Text("Title", font_size = fluid_sp(18.sp(), 28.sp()));
            Spacer(Modifier.height(fluid(8.dp(), 24.dp())));
            let wide = current_smooth_window_size_class().is_width_at_least_breakpoint(600);
            AdaptiveRow(
                overflow = if wide { Overflow::Wrap } else { Overflow::Menu },
                content = || {
                    Button(
                        on_click = on_save.clone(),
                        modifier = Modifier.overflow_priority(1).smooth_reflow(),
                        content = || {
                            Text("Save");
                        },
                    );
                    TextButton(
                        on_click = || {},
                        modifier = Modifier.minimum_target_size(),
                        content = || {
                            Text("Share");
                        },
                    );
                },
            );
            Text("Body", modifier = Modifier.readable_width(max_characters = 60));
        },
    );
    let policy = SmoothScalingPolicy(
        min_width = 320.dp(),
        window_min_size = WindowMinSize::Fixed(DpSize(400.dp(), 300.dp())),
        input = TargetInput::Touch,
    );
}
