use kompoz::prelude::*;

// The whole app: vertical lists scroll by a mouse's drag too (a kiosk's touch-like feel); horizontal ones keep
// the default, the wheel and a drag.
#[kompozable]
pub fn KioskScrolling(content: impl Fn() + 'static) {
    let config = DesktopScrollConfig(vertical = DesktopScrollType::WheelAndSwipe);
    KompozitionLocalProvider(&[LocalDesktopScrollConfig.provides(config)], content);
}

// One row of its own: only by a drag, the wheel left to the page around it.
#[kompozable]
pub fn PhotoStrip(photos: Vec<String>) {
    LazyRow(
        modifier = Modifier.fill_max_width().desktop_scroll_type(DesktopScrollType::Swipe),
        horizontal_arrangement = Arrangement::spaced_by(8.dp()),
        content = |row: &mut LazyListScope| {
            row.items_list(
                photos.clone(),
                item_content = |photo: &String| {
                    Text(photo.clone(), modifier = Modifier.size_wh(120.dp(), 80.dp()));
                },
            );
        },
    );
}
