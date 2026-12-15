//! (stage 19, KompozR's own) What a content needs at least: its intrinsic sizes asked for a window's minimum
//! (kompoz-scaling's `SmoothScaling`), where Compose's rules would panic or overstate it. Inside
//! [`with_content_needs`]:
//!
//! - a SubcomposeLayout (lazy lists, `BoxWithConstraints`, Scaffold) answers with its composed children's sizes, as a
//!   box would, instead of panicking (Compose's `NoIntrinsicsMessage`): what it has composed now is what it shows;
//! - a scroller needs nothing along the axis it scrolls ([`content_needs_scroll_axis`]): it can be as short as you
//!   like, its content scrolls.
//!
//! Outside it every layout answers as Compose's does.

use std::cell::Cell;

kompoz_runtime::tls::thread_local! {
    static ASKING: Cell<u32> = const { Cell::new(0) };
}

/// `f` run with intrinsic sizes asked as a content's needs (see the module): what a window's minimum size is worked
/// out from.
#[doc(hidden)]
pub fn with_content_needs<R>(f: impl FnOnce() -> R) -> R {
    struct Leave;
    impl Drop for Leave {
        fn drop(&mut self) {
            ASKING.with(|a| a.set(a.get() - 1));
        }
    }
    ASKING.with(|a| a.set(a.get() + 1));
    let _leave = Leave;
    f()
}

/// Whether intrinsic sizes are being asked as a content's needs ([`with_content_needs`]).
#[doc(hidden)]
pub fn asking_content_needs() -> bool {
    ASKING.with(|a| a.get() > 0)
}

/// A scroller's min intrinsic size along the axis it scrolls while a content's needs are asked: none (else what its
/// content needs, `child`).
#[doc(hidden)]
pub fn content_needs_scroll_axis(child: impl FnOnce() -> i32) -> i32 {
    if asking_content_needs() { 0 } else { child() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_and_left_on_unwind() {
        assert!(!asking_content_needs());
        with_content_needs(|| {
            assert!(asking_content_needs());
            with_content_needs(|| assert!(asking_content_needs()));
            assert!(asking_content_needs());
            assert_eq!(content_needs_scroll_axis(|| 5), 0);
        });
        assert!(!asking_content_needs());
        assert_eq!(content_needs_scroll_axis(|| 5), 5);
    }
}
