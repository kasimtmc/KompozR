::kompoz::__kompoz_feature_material3!("rememberCarouselState");
::kompoz::__kompoz_feature_material3!("HorizontalMultiBrowseCarousel");
::kompoz::__kompoz_feature_material3!("MaterialTheme");
::kompoz::__kompoz_feature_material3!("Text");
::kompoz::__kompoz_feature_material3!("CarouselParallaxScrollEffectState");
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Browse(count: i32) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let state = remember_carousel_state({
        let count = ::kompoz::runtime::__private::capture(&count);
        move || count
    });
    HorizontalMultiBrowseCarousel(
        state = state.clone(),
        preferred_item_width = 186.dp(),
        item_spacing = 8.dp(),
        content = |this, i| {
            let __kz_this = ::core::clone::Clone::clone(this);
            let shape = remember(|| {
                GenericShape(move |this1: &mut Path, size: Size, _: LayoutDirection| {
                    this1.add_round_rect(
                        &RoundRect(0_f32, 0_f32, size.width(), size.height(), CornerRadius(30_f32)),
                        PathDirection::CounterClockwise,
                    );
                })
            });
            Box(
                this.mask_border(
                    this.mask_clip(Modifier.fill_max_size(), ::std::sync::Arc::new(shape.clone())),
                    BorderStroke(1.dp(), Color::Red),
                    ::std::sync::Arc::new(MaterialTheme::shapes().small()),
                )
                .graphics_layer_block({
                    let __kz_this = ::kompoz::runtime::__private::capture(&__kz_this);
                    move |this1| {
                        this1.set_translation_x(
                            __kz_this.carousel_item_draw_info().mask_rect().left() + this1.to_px(8.dp()),
                        );
                    }
                }),
                content = || {
                    Text(::kompoz::runtime::kt::template!(i));
                },
            );
        },
    );
}
#[allow(non_snake_case, non_upper_case_globals, unused_parens, unused_braces, unused_mut, while_true, clippy::all)]
#[::kompoz::runtime::kompozable]
pub fn Aspects(widths: impl ::core::convert::Into<::kompoz::runtime::kt::ListView<Dp>>, grid: LazyGridState) {
    #[allow(unused_imports)]
    use ::kompoz::runtime::kt::ext::*;
    let state = remember_lazy_list_state();
    let effect_state = remember_keyed(state.clone(), || CarouselParallaxScrollEffectState(state.clone()));
    LazyRow(
        state = ::core::option::Option::Some(state.clone()),
        content = |this| {
            this.items_indexed(widths.clone(), {
                let effect_state = ::kompoz::runtime::__private::capture(&effect_state);
                move |i, width| {
                    let width = ::core::clone::Clone::clone(width);
                    Box(Modifier.width(width).carousel_parallax_scroll_effect(
                        i,
                        {
                            let __kz_f1: ::std::rc::Rc<dyn CarouselParallaxScrollEffectState> = effect_state.clone();
                            __kz_f1
                        },
                        ::std::sync::Arc::new(RectangleShape),
                        border = ::core::option::Option::Some(BorderStroke(1.dp(), Color::Red)),
                    ));
                }
            });
        },
    );
    let grid_effect = remember_keyed(grid.clone(), || GridCarouselParallaxScrollEffectState(grid.clone()));
    LazyVerticalGrid(
        columns = GridCells::Fixed(2),
        state = ::core::option::Option::Some(grid.clone()),
        content = |this| {
            this.items(widths.size(), {
                let widths = ::kompoz::runtime::__private::capture(&widths);
                let grid_effect = ::kompoz::runtime::__private::capture(&grid_effect);
                move |i| {
                    Box(Modifier.height(widths.get(i)).carousel_parallax_scroll_effect(
                        i,
                        {
                            let __kz_f2: ::std::rc::Rc<dyn CarouselParallaxScrollEffectState> = grid_effect.clone();
                            __kz_f2
                        },
                        ::std::sync::Arc::new(RectangleShape),
                    ));
                }
            });
        },
    );
}
