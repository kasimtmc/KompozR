//! Compose Desktop's `WindowScope.WindowDraggableArea` (androidx.compose.foundation.window): an area of a window's
//! content that moves the window when dragged — a title bar of the app's own in an undecorated window.
//!
//! ```text
//! Window(onCloseRequest = ::exitApplication, undecorated = true) {
//!     WindowDraggableArea {
//!         Box(Modifier.fillMaxWidth().height(48.dp).background(Color.DarkGray))
//!     }
//! }
//! ```
//!
//! Compose Desktop moves the AWT window by hand as the mouse goes; here the drag, once past the touch slop, hands the
//! window to the window manager (Wayland's `xdg_toplevel.move`, X11's `_NET_WM_MOVERESIZE`, Windows' `SC_DRAGMOVE`,
//! macOS' `performWindowDragWithEvent:`), as a system title bar does: it follows the pointer with the desktop's
//! snapping and edges, and Wayland, where an app can't place its window, moves it too. On Android and the web (one
//! window, not the app's to move) it is a plain area.

use crate::gestures::PointerInputScopeGestures as _;
use crate::layout::Box;
use kompoz_graphics::Offset;
use kompoz_runtime::{kompozable_block, named, remember};
use kompoz_ui::Modifier;
use kompoz_ui::input::PointerInputScope;
use kompoz_ui::layout::LayoutCoordinates;
use kompoz_ui::window::FrameWindowScope;
use std::cell::RefCell;
use std::rc::Rc;

#[named(trait WindowDraggableAreaScope)]
impl FrameWindowScope {
    /// An area that moves the window it is in when dragged (Compose Desktop's `WindowScope.WindowDraggableArea`):
    /// `content` in a Box with `modifier`, a drag (of the primary button, or a finger) past the touch slop handing
    /// the window to the window manager to move. Composable.
    ///
    /// Kotlin: `WindowDraggableArea(modifier: Modifier = Modifier, content: @Kompozable () -> Unit = {})`
    #[track_caller]
    fn WindowDraggableArea(
        &self,
        #[default(Modifier)] modifier: Modifier,
        #[default(|| {})] content: impl Fn() + 'static,
    ) {
        let window = self.window();
        kompozable_block!({
            // (Where the area is in the window, as last placed: a drag's start in the window's px.)
            let placed: Rc<RefCell<Option<LayoutCoordinates>>> = remember(|| Rc::new(RefCell::new(None)));
            let (at, seen) = (placed.clone(), placed.clone());
            let window = window.clone();
            let drag = modifier
                .on_globally_positioned(move |c: &LayoutCoordinates| *seen.borrow_mut() = Some(c.clone()))
                .pointer_input((), move |s: PointerInputScope| {
                    let (window, at) = (window.clone(), at.clone());
                    async move {
                        s.detect_drag_gestures(|_, _| {})
                            .on_drag_start(move |start: Offset| {
                                let in_window = at.borrow().as_ref().map_or(start, |c| c.local_to_window(start));
                                if let Some(request) = window.request() {
                                    request.request_move(in_window);
                                }
                            })
                            .await;
                    }
                });
            Box(modifier = drag, content = || content());
        });
    }
}
