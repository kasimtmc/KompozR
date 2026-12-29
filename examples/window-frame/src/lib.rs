//! KompozR's Window Frame example: a window that draws its own frame and title bar where the desktop asks apps for
//! one — the Yurt desktop's sessions (`XDG_CURRENT_DESKTOP` naming `Yurt`), or wherever `KOMPOZ_OWN_FRAME=1` forces
//! it (`KOMPOZ_OWN_FRAME=0` forces it off) —, with the system's frame everywhere else. One line asks for it,
//! `Window(own_frame = true)`; KompozR's bar is above the content, or, with the switch on (or `FRAME_TABBED=1`), the
//! content places its own (`WindowTitleBar`) in its theme, its tabs in the bar. Written in Rust
//! ([`FrameWindow`]) and in Kotlin's syntax (`src/frame.kr`, read by `kompoz_file!`); the same window.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use std::rc::Rc;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("src/frame.kr");
}

pub use kotlin::ApplicationScopeKotlinFrameWindowExt;

/// The window: its own frame where the desktop wants one, KompozR's bar above the content, or (with `tabbed_at_first`,
/// then the switch) the content's own bar with its tabs, in the app's theme and on its glass.
#[kompozable]
pub fn FrameWindow(app: ApplicationScope, tabbed_at_first: bool) {
    let tabbed = remember(|| mutable_state_of(tabbed_at_first));
    Window(
        on_close_request = move || app.exit_application(),
        title = "Window frame".to_string(),
        state = remember_window_state(size = DpSize(720.dp(), 480.dp())),
        transparent = true,
        backdrop = WindowBackdrop::Blur,
        own_frame = true,
        content = move |_: &FrameWindowScope| {
            let scheme = if is_system_in_dark_theme() { dark_color_scheme() } else { light_color_scheme() };
            let tabbed = tabbed.clone();
            MaterialTheme(
                color_scheme = scheme,
                content = move || FrameContent(scheme.surface, scheme.on_surface, tabbed.clone()),
            );
        },
    );
}

/// The window's content on its glass: the content's own title bar while `tabbed` (its tabs in the bar; above
/// the content where the window has no frame of its own), what the frame is now, the switch.
#[kompozable]
fn FrameContent(surface: Color, on_surface: Color, tabbed: MutableState<bool>) {
    let blurred = LocalWindowBackdrop.current().is_blurred();
    let frame = LocalWindowFrame.current();
    let tabs = remember(|| mutable_state_of(vec!["Home".to_string(), "Pictures".to_string()]));
    let selected = remember(|| mutable_state_of(0usize));
    let tab_row: Rc<dyn Fn()> = {
        let (tabs, selected) = (tabs.clone(), selected.clone());
        Rc::new(move || {
            let (tabs, selected) = (tabs.clone(), selected.clone());
            kompozable_block!({
                let (tabs, selected) = (tabs.clone(), selected.clone());
                Row(
                    modifier = Modifier.padding_sides(start = 12.dp()),
                    horizontal_arrangement = Arrangement::spaced_by(6.dp()),
                    vertical_alignment = Alignment::CenterVertically,
                    content = move || {
                        for (i, name) in tabs.get().into_iter().enumerate() {
                            let selected = selected.clone();
                            let on = selected.clone();
                            FilterChip(
                                selected = selected.get() == i,
                                on_click = move || on.set(i),
                                label = move || Text(name.clone()),
                            );
                        }
                        let tabs = tabs.clone();
                        TextButton(
                            on_click = move || {
                                let mut all = tabs.get();
                                all.push(format!("Tab {}", all.len() + 1));
                                tabs.set(all);
                            },
                            content = || Text("+"),
                        );
                    },
                );
            });
        })
    };
    let ground = surface.copy(alpha = if blurred { 0.75 } else { 0.95 });
    KompozitionLocalProvider(&[LocalContentColor.provides(on_surface)], move || {
        let (frame, tabbed, tab_row) = (frame.clone(), tabbed.clone(), tab_row.clone());
        let (tabs, selected) = (tabs.clone(), selected.clone());
        Column(
            modifier = Modifier.fill_max_size().background(ground),
            content = move || {
                if tabbed.get() {
                    WindowTitleBar(content_color = LocalContentColor.current(), content = Some(tab_row.clone()));
                    if !frame.is_title_bar_shown() {
                        tab_row();
                    }
                }
                let (frame, tabbed) = (frame.clone(), tabbed.clone());
                let (tabs, selected) = (tabs.clone(), selected.clone());
                Column(
                    modifier = Modifier.padding(24.dp()),
                    vertical_arrangement = Arrangement::spaced_by(12.dp()),
                    content = move || {
                        let own =
                            if frame.is_active() { "the window draws its own frame" } else { "the system's frame" };
                        Text(format!("Rust: {own}"), style = MaterialTheme::typography().title_medium.clone());
                        let bar = if frame.is_title_bar_shown() {
                            format!("{:?}", frame.title_bar_height())
                        } else {
                            "none".to_string()
                        };
                        let whose = if frame.is_title_bar_placed_by_content() { ", the content's own" } else { "" };
                        Text(format!("Title bar: {bar}{whose}"));
                        let switch = tabbed.clone();
                        Row(
                            vertical_alignment = Alignment::CenterVertically,
                            content = move || {
                                let set = switch.clone();
                                Switch(
                                    checked = switch.get(),
                                    on_checked_change = Some(Rc::new(move |on: bool| set.set(on)) as Rc<dyn Fn(bool)>),
                                );
                                Text("Tabs in the title bar", modifier = Modifier.padding_sides(start = 12.dp()));
                            },
                        );
                        if tabbed.get() {
                            Text(format!("Tab: {}", tabs.get().get(selected.get()).cloned().unwrap_or_default()));
                        }
                    },
                );
            },
        );
    });
}
