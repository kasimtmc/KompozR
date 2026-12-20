use kompoz::prelude::*;

// A game's or a terminal's keys, no text field: the focused element gets each key event, with the character the
// key types (0 for none: arrows, Shift, a dead key).
#[kompozable]
pub fn KeyPad() {
    let typed = remember(mutable_state_of(String::new()));
    let focus = remember(FocusRequester::new());
    let on_key = {
        let typed = typed.clone();
        move |e: &KeyEvent| {
            if e.r#type != KeyEventType::KeyDown {
                return false;
            }
            if e.key == Key::Backspace {
                typed.update(|t| {
                    t.pop();
                });
                return true;
            }
            match char::from_u32(e.utf16_code_point as u32) {
                Some(c) if e.utf16_code_point > 0 && !e.is_ctrl_pressed() => {
                    typed.update(|t| t.push(c));
                    true
                }
                _ => false,
            }
        }
    };
    Box(
        modifier = Modifier.size_wh(240.dp(), 80.dp()).focus_requester(&focus).on_key_event(on_key).focusable(),
        content = { Text(format!("Typed: {}", typed.get())) },
    );
    // Key events go to the focused element: this one asks for the focus.
    LaunchedEffect((), {
        focus.request_focus();
    });
}
