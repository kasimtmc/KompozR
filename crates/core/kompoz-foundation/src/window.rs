//! Compose Desktop's `WindowScope.WindowDraggableArea` (androidx.compose.foundation.window): an area of a window's
//! content that moves the window when dragged — a title bar of the app's own in an undecorated window —, and
//! (stage 20, KompozR's own) the other parts of such a title bar and frame: `Modifier.window_resize_handle` (a handle
//! resizing the window from an edge or corner) and `Modifier.window_caption_button` (a title bar's button, as Windows
//! is told it is: Windows 11's snap layouts over the app's own Maximize).
//!
//! ```text
//! Window(onCloseRequest = ::exitApplication, undecorated = true, transparent = true) {
//!     WindowDraggableArea {
//!         Row(Modifier.fillMaxWidth().height(40.dp).background(Color.DarkGray)) {
//!             Spacer(Modifier.weight(1f))
//!             Box(Modifier.size(46.dp, 40.dp).windowCaptionButton(WindowButton.Maximize).clickable { … })
//!         }
//!     }
//! }
//! ```
//!
//! Compose Desktop moves the AWT window by hand as the mouse goes; here the drag, once past the touch slop, hands the
//! window to the window manager (Wayland's `xdg_toplevel.move`, X11's `_NET_WM_MOVERESIZE`, Windows' `SC_DRAGMOVE`,
//! macOS' `performWindowDragWithEvent:`), as a system title bar does: it follows the pointer with the desktop's
//! snapping and edges, and Wayland, where an app can't place its window, moves it too. As a system title bar too
//! (KompozR's additions): a double click does what the desktop's setting says a title bar's double click does
//! (maximizing or restoring the window where it says nothing), the secondary button opens the window manager's menu
//! there (Wayland's `xdg_toplevel.show_window_menu`, X11's `_GTK_SHOW_WINDOW_MENU`, Windows' system menu; macOS has
//! none). On Android and the web (one window, not the app's to move) it is a plain area.
//!
//! (stage 20, KompozR's own) [`WindowTitleBar`]: the title bar of a window that draws its own frame (kompoz-ui's
//! `own_frame`: `Window(ownFrame = true)` on the Yurt desktop) — KompozR's above the content, or placed by the content
//! itself (in its theme, its own items in the bar); [`WindowTitleBarDefaults`]: its shade over the glass, the window's
//! edge.

// (stage 20, KompozR's own: a window's own title bar, where the window draws its own frame)
mod title_bar;
pub use title_bar::{
    OwnWindowTitleBar, WINDOW_TITLE_BAR_BUTTON, WindowTitleBar, WindowTitleBarDefaults, window_button_action,
    window_title_bar_button_colors, window_title_bar_button_tag, window_title_bar_buttons,
    window_title_bar_content_color, window_title_bar_glyph,
};

use crate::gestures::{AwaitPointerEventScopeGestures as _, PointerInputScopeGestures as _};
use crate::layout::Box;
use kompoz_graphics::Offset;
use kompoz_runtime::{kompozable_block, named, remember};
use kompoz_ui::input::{
    AwaitPointerEventScope, PointerButton, PointerEvent, PointerEventType, PointerInputScope,
    SuspendingPointerInputModifierNode,
};
use kompoz_ui::layout::{GlobalPositionAwareModifierNode, LayoutCoordinates};
use kompoz_ui::modifier::DelegatedNode;
use kompoz_ui::platform::{LocalPlatform, PlatformHandle, PointerIcon};
use kompoz_ui::window::{FrameWindowScope, ResizeEdge, WindowAction, WindowButton, WindowHitArea};
use kompoz_ui::{Modifier, ModifierNode, ModifierNodeElement, NodeCx, node_capabilities};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

#[named(trait WindowDraggableAreaScope)]
impl FrameWindowScope {
    /// An area that moves the window it is in when dragged (Compose Desktop's `WindowScope.WindowDraggableArea`):
    /// `content` in a Box with `modifier`, a drag (of the primary button, or a finger) past the touch slop handing
    /// the window to the window manager to move; (KompozR's) a double click doing what the desktop says a title bar's
    /// double click does (maximizing or restoring the window where it says nothing:
    /// [`WindowAction::CaptionDoubleClick`]), the secondary button's press opening the window manager's menu there
    /// ([`WindowAction::Menu`]). What `content` takes itself (a tab's click, a button's) stays its own. Composable.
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
            // (Where the area is in the window, as last placed: a drag's start and the menu's place in the window's
            // px.)
            let placed: Rc<RefCell<Option<LayoutCoordinates>>> = remember(|| Rc::new(RefCell::new(None)));
            let platform = LocalPlatform.current();
            let seen = placed.clone();
            let window = window.clone();
            let act: AreaActions = Rc::new(move |action: WindowAction, at: Offset| {
                let at = placed.borrow().as_ref().map_or(at, |c| c.local_to_window(at));
                match (action, window.request()) {
                    // (A `Window`'s move through its request, as before: the core hands it to the window manager.)
                    (WindowAction::Move, Some(request)) => request.request_move(at),
                    _ => platform.get().window_action(action, at),
                }
            });
            let gestures = draggable_area_gestures(
                modifier.on_globally_positioned(move |c: &LayoutCoordinates| *seen.borrow_mut() = Some(c.clone())),
                act,
            );
            Box(modifier = gestures, content = || content());
        });
    }
}

/// What a draggable area asks of its window: the action, where (px local to the area).
type AreaActions = Rc<dyn Fn(WindowAction, Offset)>;

/// A draggable area's gestures, as a system title bar's: a drag moves the window (from where it passed the slop), a
/// double click (the primary button's, or a finger's) is the title bar's double click, the secondary button's press
/// opens the window manager's menu there. Positions local to the area.
fn draggable_area_gestures(modifier: Modifier, act: AreaActions) -> Modifier {
    let (drag, tap, menu) = (act.clone(), act.clone(), act);
    modifier
        .pointer_input(0, move |s: PointerInputScope| {
            let act = drag.clone();
            async move {
                s.detect_drag_gestures(|_, _| {}).on_drag_start(move |at| act(WindowAction::Move, at)).await;
            }
        })
        .pointer_input(1, move |s: PointerInputScope| {
            let act = tap.clone();
            async move {
                s.detect_tap_gestures().on_double_tap(move |at| act(WindowAction::CaptionDoubleClick, at)).await;
            }
        })
        .on_pointer_event(PointerEventType::Press, move |_: &AwaitPointerEventScope, e: &PointerEvent| {
            if e.button == Some(PointerButton::Secondary)
                && let Some(change) = e.changes.first()
            {
                menu(WindowAction::Menu, change.position);
            }
        })
}

/// (stage 20, KompozR's own) The parts of an undecorated window's own frame and title bar, and what each is to the
/// window system.
#[named(trait WindowChromeModifiers)]
impl Modifier {
    /// A handle that resizes the window from `edge` (KompozR's own): the pointer over it shows the resize cursor for
    /// that edge or corner, the primary button's press (or a finger's) on it hands the window to the window manager
    /// to resize from there (Wayland's `xdg_toplevel.resize`, X11's `_NET_WM_MOVERESIZE`, Windows' own sizing — told
    /// it is that edge, `HTLEFT`…, with its snapping —, macOS: followed by the platform). For where an undecorated
    /// window's own band (8 dp inside its edges while it is resizable) isn't where the app wants it: a grip in a
    /// corner, a frame drawn inset.
    ///
    /// Kotlin: `windowResizeHandle(edge: ResizeEdge)`
    fn window_resize_handle(self, edge: ResizeEdge) -> Modifier {
        self.pointer_hover_icon(PointerIcon::Resize(edge))
            .then_element(WindowChromeElement { area: WindowHitArea::Resize(edge) })
    }

    /// A button of the app's own title bar in an undecorated window (KompozR's own): its clicks the app's as any
    /// other's, Windows told it is the title bar's `button` (`HTMINBUTTON`, `HTMAXBUTTON`, `HTCLOSE`) — over
    /// Maximize Windows 11's snap layouts as the pointer rests on it —, the button still hovered, pressed and clicked
    /// as the app's pointer input has it. Nothing else on the other platforms.
    ///
    /// Kotlin: `windowCaptionButton(button: WindowButton)`
    fn window_caption_button(self, button: WindowButton) -> Modifier {
        self.then_element(WindowChromeElement { area: WindowHitArea::Button(button) })
    }
}

#[derive(PartialEq)]
struct WindowChromeElement {
    area: WindowHitArea,
}

impl ModifierNodeElement for WindowChromeElement {
    type Node = WindowChromeNode;
    fn create(&self) -> WindowChromeNode {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        WindowChromeNode {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            area: Rc::new(Cell::new(self.area)),
            platform: Rc::new(RefCell::new(None)),
            input: None,
        }
    }
    fn update(&self, node: &mut WindowChromeNode) {
        node.area.set(self.area);
    }
    fn name(&self) -> &'static str {
        match self.area {
            WindowHitArea::Resize(_) => "windowResizeHandle",
            WindowHitArea::Button(_) => "windowCaptionButton",
        }
    }
}

type InputBlock = Pin<Box<dyn Future<Output = ()>>>;

/// The node of `Modifier.window_resize_handle` and `Modifier.window_caption_button`: where it is in the window told
/// to the platform after each layout pass that moved it (none once detached); a handle's press resizing the window
/// (a pointer input block, its delegate).
pub struct WindowChromeNode {
    id: u64,
    area: Rc<Cell<WindowHitArea>>,
    platform: Rc<RefCell<Option<PlatformHandle>>>,
    input: Option<DelegatedNode<SuspendingPointerInputModifierNode>>,
}

impl ModifierNode for WindowChromeNode {
    node_capabilities!(global_position_aware);

    fn on_attach(&mut self, cx: &NodeCx) {
        *self.platform.borrow_mut() = Some(cx.current_value_of(&LocalPlatform));
        if self.input.is_none() {
            let (area, platform) = (self.area.clone(), self.platform.clone());
            let block = move |scope: PointerInputScope| -> InputBlock {
                let (area, platform) = (area.clone(), platform.clone());
                Box::pin(async move {
                    scope
                        .await_each_gesture(move |s: AwaitPointerEventScope| {
                            let (area, platform) = (area.clone(), platform.clone());
                            async move {
                                let down = s.await_first_down().await;
                                let WindowHitArea::Resize(edge) = area.get() else { return };
                                // (the primary button's, or a finger's)
                                if s.current_event().button.is_some_and(|b| b != PointerButton::Primary) {
                                    return;
                                }
                                down.consume();
                                let callbacks = platform.borrow().as_ref().map(PlatformHandle::get);
                                if let Some(p) = callbacks {
                                    p.window_action(WindowAction::Resize(edge), Offset::Zero);
                                }
                            }
                        })
                        .await
                })
            };
            self.input = Some(cx.delegate(SuspendingPointerInputModifierNode::new(block)));
        }
    }

    fn on_detach(&mut self, _: &NodeCx) {
        if let Some(p) = self.platform.borrow_mut().take() {
            p.get().set_window_hit_area(self.id, None);
        }
    }
}

impl GlobalPositionAwareModifierNode for WindowChromeNode {
    fn on_globally_positioned(&mut self, coordinates: &LayoutCoordinates) {
        let bounds = coordinates.bounds_in_root();
        if let Some(p) = self.platform.borrow().as_ref() {
            p.get().set_window_hit_area(self.id, Some((self.area.get(), bounds)));
        }
    }
}
