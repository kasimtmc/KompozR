use kompoz::prelude::*;

#[kompozable]
pub fn Badge(count: i32) {
    Text(if count > 99 { "99+".to_string() } else { format!("{count}") });
}

// Previews: drawn by the editor's preview pane on save, or opened with `cargo xtask preview`.
#[preview(name = "Few", show_background = true)]
#[kompozable]
pub fn BadgePreview() {
    MaterialTheme(content = || Badge(3));
}

#[preview(name = "Many", width_dp = 120, locale = "tr")]
#[kompozable]
pub fn ManyBadgePreview() {
    MaterialTheme(content = || Badge(120));
}

// One preview for each value a provider gives: "CountsPreview (count 0)", "CountsPreview (count 1)", …
#[derive(Default)]
pub struct CountProvider;

impl PreviewParameterProvider<i32> for CountProvider {
    fn values(&self) -> Vec<i32> {
        vec![0, 7, 120]
    }
}

#[preview]
#[kompozable]
pub fn CountsPreview(#[preview_parameter(CountProvider)] count: i32) {
    MaterialTheme(content = move || Badge(count));
}
