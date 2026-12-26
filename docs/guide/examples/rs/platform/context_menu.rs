use kompoz::prelude::*;
use std::rc::Rc;

// A file's row with the system's own context menu: a right click, a long press, the Menu key or Shift+F10 open it
// (Windows' popup menu, macOS's menu, Android's floating toolbar). Where the platform has none (Linux, the web)
// the app's own dropdown opens instead.
#[kompozable]
pub fn FileActions(name: String) {
    let mut last = remember(mutable_state_of("nothing yet".to_string()));
    let mut hidden = remember(mutable_state_of(false));
    let own_menu = remember(mutable_state_of(false));
    let open_own_menu = own_menu.clone();
    Box(
        modifier = Modifier.fill_max_width().padding(8.dp()).platform_context_menu(
            fallback = Some(Rc::new(move |_: Offset| open_own_menu.set(true)) as Rc<dyn Fn(Offset)>),
            items = |menu: &MenuScope| {
                menu.Item(text = "Open".to_string(), on_click = last = "opened".to_string());
                menu.CheckboxItem(text = "Hidden".to_string(), checked = hidden, on_checked_change = |it| hidden = it);
                menu.Menu(
                    text = "Sort".to_string(),
                    content = |sort: &MenuScope| {
                        sort.Item(text = "By name".to_string(), on_click = last = "sorted by name".to_string());
                        sort.Item(text = "By date".to_string(), on_click = last = "sorted by date".to_string());
                    },
                );
                menu.Separator();
                // (behind the overflow button of Android's floating toolbar)
                menu.Item(
                    text = "Delete".to_string(),
                    placement = MenuItemPlacement::Overflow,
                    on_click = last = "deleted".to_string(),
                );
            },
        ),
        content = {
            Text(format!("{name}: {last}"));
            DropdownMenu(
                expanded = own_menu.get(),
                on_dismiss_request = { own_menu.set(false) },
                content = {
                    DropdownMenuItem(
                        text = { Text("Open") },
                        on_click = {
                            last = "opened".to_string();
                            own_menu.set(false);
                        },
                    );
                    DropdownMenuItem(
                        text = { Text("Delete") },
                        on_click = {
                            last = "deleted".to_string();
                            own_menu.set(false);
                        },
                    );
                },
            );
        },
    );
}
