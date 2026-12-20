// Carousels: an item lambda `{ i -> }` on its CarouselItemScope receiver (its member extensions `Modifier.maskClip`
// on the modifier, `carouselItemDrawInfo` a property of the receiver, `8.dp.toPx()` in a graphics layer — a Density),
// a plain function's receiver lambda typed (`GenericShape { size, _ -> }`: Path), Path's defaulted direction, and
// material3 1.6's parallax scroll effect: `Modifier.carouselParallaxScrollEffect` (its border named) of a
// `CarouselParallaxScrollEffectState` of a lazy list, and of a lazy grid (the other overload, by its argument's type).

@Kompozable
fun Browse(count: Int) {
    val state = rememberCarouselState { count }
    HorizontalMultiBrowseCarousel(state = state, preferredItemWidth = 186.dp, itemSpacing = 8.dp) { i ->
        val shape = remember {
            GenericShape { size, _ ->
                addRoundRect(RoundRect(0f, 0f, size.width, size.height, CornerRadius(30f)))
            }
        }
        Box(
            Modifier.fillMaxSize()
                .maskClip(shape)
                .maskBorder(BorderStroke(1.dp, Color.Red), MaterialTheme.shapes.small)
                .graphicsLayer { translationX = carouselItemDrawInfo.maskRect.left + 8.dp.toPx() }
        ) {
            Text("$i")
        }
    }
}

@Kompozable
fun Aspects(widths: List<Dp>, grid: LazyGridState) {
    val state = rememberLazyListState()
    val effectState = remember(state) { CarouselParallaxScrollEffectState(state) }
    LazyRow(state = state) {
        itemsIndexed(widths) { i, width ->
            Box(Modifier.width(width).carouselParallaxScrollEffect(i, effectState, RectangleShape, border = BorderStroke(1.dp, Color.Red)))
        }
    }
    val gridEffect = remember(grid) { CarouselParallaxScrollEffectState(grid) }
    LazyVerticalGrid(columns = GridCells.Fixed(2), state = grid) {
        items(widths.size) { i -> Box(Modifier.height(widths[i]).carouselParallaxScrollEffect(i, gridEffect, RectangleShape)) }
    }
}
