//! (stage 19, KompozR's own; Compose has none) The part of a layout the window shows, where a container lays its
//! content out larger than the window and scrolls it — kompoz-scaling's `SmoothScaling` under a window smaller than
//! its content needs (a narrow phone, the web's page, split screen). What belongs to the window rather than to the
//! content — a scaffold's bars and button, a navigation suite's bar or rail — keeps to it: laid out at most as large
//! as it, placed in it as the content scrolls, so it stays on the screen while the content scrolls under it.

use kompoz_graphics::{IntOffset, IntSize};
use kompoz_runtime::KompozitionLocal;
use std::rc::Rc;

/// The part of a layout the window shows (px, in the layout's own space, from its top start).
pub trait ShownArea {
    /// Its size: the window's room (no more than the layout's). Not a state: its container sets it before it
    /// measures what it holds.
    fn size(&self) -> IntSize;
    /// Where it starts in the layout: how far the content is scrolled. A state: a placement that reads it is done
    /// again as the content scrolls.
    fn offset(&self) -> IntOffset;
}

/// The part of the window's layout shown, where a container scrolls its content larger than the window (none
/// elsewhere: everything is shown). A layout that places what it holds elsewhere than at its own start provides the
/// area moved to it for that content ([`ShownAreaMoved`]).
#[doc(hidden)]
pub static LocalShownArea: KompozitionLocal<Option<ShownAreaRef>> = KompozitionLocal::new_static(|| None);

/// A shown area as [`LocalShownArea`] holds it: the same one (the same object) is equal.
#[derive(Clone)]
pub struct ShownAreaRef(pub Rc<dyn ShownArea>);

impl PartialEq for ShownAreaRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// Where `layout` (a layout's size, px) keeps something of `size` that belongs to the window: at `at` (its place
/// without a shown area), moved into `area` along each axis the layout overflows it (as far as the layout allows).
/// The same place where nothing overflows.
pub fn keep_in_shown_area(area: Option<&dyn ShownArea>, layout: IntSize, size: IntSize, at: IntOffset) -> IntOffset {
    let Some(area) = area else { return at };
    let shown = area.size();
    let offset = area.offset();
    let keep = |at: i32, len: i32, start: i32, room: i32, whole: i32| {
        if room >= whole {
            return at;
        }
        // (as far from the shown part's nearer end as from the whole's: at the start, at the end, centred)
        let end_gap = whole - at - len;
        let in_shown = if at == end_gap {
            (room - len) / 2
        } else if at < end_gap {
            at
        } else {
            room - len - end_gap
        };
        (start + in_shown.clamp(0, (room - len).max(0))).clamp(0, (whole - len).max(0))
    };
    IntOffset::new(
        keep(at.x, size.width, offset.x, shown.width, layout.width),
        keep(at.y, size.height, offset.y, shown.height, layout.height),
    )
}

/// The room something that belongs to the window has along each side of `layout`: the shown area's where the layout
/// overflows it, the layout's otherwise.
pub fn shown_room(area: Option<&dyn ShownArea>, layout: IntSize) -> IntSize {
    match area {
        Some(area) => {
            let shown = area.size();
            IntSize::new(shown.width.min(layout.width), shown.height.min(layout.height))
        }
        None => layout,
    }
}

/// A shown area seen from content placed at `at` in the layout under it: the same window, from that content's start.
pub struct ShownAreaMoved {
    pub parent: Rc<dyn ShownArea>,
    pub at: std::cell::Cell<IntOffset>,
}

impl ShownArea for ShownAreaMoved {
    fn size(&self) -> IntSize {
        self.parent.size()
    }
    fn offset(&self) -> IntOffset {
        let (offset, at) = (self.parent.offset(), self.at.get());
        IntOffset::new(offset.x - at.x, offset.y - at.y)
    }
}
