use kompoz::prelude::*;

// Modifiers apply in order, from the outside in.
#[kompozable]
pub fn Tag(label: String, on_click: impl Fn() + 'static) {
    Text(
        label,
        modifier = Modifier
            .test_tag("tag")
            .padding(4.dp()) // space outside: not clickable, not colored
            .clip(RoundedCornerShape(16.dp())) // the ripple and the background keep to the shape
            .background(Color(0xFFE8DEF8_i64))
            .clickable(on_click = on_click)
            .padding_hv(horizontal = 12.dp(), vertical = 6.dp()), // space inside: clickable and colored
    );
}
