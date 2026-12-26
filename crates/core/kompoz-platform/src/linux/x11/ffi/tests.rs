//! The layout tests: the structs' sizes and fields' offsets as the system's headers have them on 64-bit Linux.

use super::*;
use std::mem::{offset_of, size_of};

/// (stage 20) The empty cursor (`PointerIcon::Hidden`'s) made on the display `$DISPLAY` names, where one can be
/// opened (a desktop's or CI's Xvfb; skipped elsewhere): a cursor X takes, defined on a window and freed.
#[test]
fn an_empty_cursor_is_made_on_the_display() {
    let Ok(display) = Display::open() else {
        println!("(no X display: skipped)");
        return;
    };
    let root = display.root();
    let cursor = display.empty_cursor(root);
    assert_ne!(cursor, NONE, "XCreatePixmapCursor gave none");
    display.free_cursor(cursor);
    display.flush();
}

#[test]
fn events_are_laid_out_as_xlib_has_them() {
    assert_eq!(size_of::<RawEvent>(), 192);
    assert_eq!(size_of::<XAnyEvent>(), 40);
    assert_eq!(offset_of!(XAnyEvent, send_event), 16);
    assert_eq!(offset_of!(XAnyEvent, window), 32);
    assert_eq!(size_of::<XKeyEvent>(), 96);
    assert_eq!(offset_of!(XKeyEvent, time), 56);
    assert_eq!(offset_of!(XKeyEvent, x_root), 72);
    assert_eq!(offset_of!(XKeyEvent, state), 80);
    assert_eq!(offset_of!(XKeyEvent, keycode), 84);
    assert_eq!(offset_of!(XKeyEvent, same_screen), 88);
    assert_eq!(size_of::<XFocusChangeEvent>(), 48);
    assert_eq!(offset_of!(XFocusChangeEvent, mode), 40);
    assert_eq!(offset_of!(XFocusChangeEvent, detail), 44);
    assert_eq!(size_of::<XExposeEvent>(), 64);
    assert_eq!(offset_of!(XExposeEvent, count), 56);
    assert_eq!(size_of::<XConfigureEvent>(), 88);
    assert_eq!(offset_of!(XConfigureEvent, window), 40);
    assert_eq!(offset_of!(XConfigureEvent, x), 48);
    assert_eq!(offset_of!(XConfigureEvent, width), 56);
    assert_eq!(offset_of!(XConfigureEvent, above), 72);
    assert_eq!(offset_of!(XConfigureEvent, override_redirect), 80);
    assert_eq!(size_of::<XPropertyEvent>(), 64);
    assert_eq!(offset_of!(XPropertyEvent, atom), 40);
    assert_eq!(offset_of!(XPropertyEvent, state), 56);
    assert_eq!(size_of::<XSelectionClearEvent>(), 56);
    assert_eq!(offset_of!(XSelectionClearEvent, selection), 40);
    assert_eq!(size_of::<XSelectionRequestEvent>(), 80);
    assert_eq!(offset_of!(XSelectionRequestEvent, requestor), 40);
    assert_eq!(offset_of!(XSelectionRequestEvent, property), 64);
    assert_eq!(offset_of!(XSelectionRequestEvent, time), 72);
    assert_eq!(size_of::<XSelectionEvent>(), 72);
    assert_eq!(offset_of!(XSelectionEvent, requestor), 32);
    assert_eq!(offset_of!(XSelectionEvent, property), 56);
    assert_eq!(offset_of!(XSelectionEvent, time), 64);
    assert_eq!(size_of::<XClientMessageEvent>(), 96);
    assert_eq!(offset_of!(XClientMessageEvent, message_type), 40);
    assert_eq!(offset_of!(XClientMessageEvent, format), 48);
    assert_eq!(offset_of!(XClientMessageEvent, data), 56);
    assert_eq!(size_of::<XMappingEvent>(), 56);
    assert_eq!(offset_of!(XMappingEvent, request), 40);
    assert_eq!(offset_of!(XMappingEvent, count), 48);
    assert_eq!(size_of::<XGenericEventCookie>(), 56);
    assert_eq!(offset_of!(XGenericEventCookie, extension), 32);
    assert_eq!(offset_of!(XGenericEventCookie, evtype), 36);
    assert_eq!(offset_of!(XGenericEventCookie, cookie), 40);
    assert_eq!(offset_of!(XGenericEventCookie, data), 48);
}

#[test]
fn xlib_structs_are_laid_out_as_xlib_has_them() {
    assert_eq!(size_of::<XSetWindowAttributes>(), 112);
    assert_eq!(offset_of!(XSetWindowAttributes, background_pixel), 8);
    assert_eq!(offset_of!(XSetWindowAttributes, bit_gravity), 32);
    assert_eq!(offset_of!(XSetWindowAttributes, backing_store), 40);
    assert_eq!(offset_of!(XSetWindowAttributes, backing_planes), 48);
    assert_eq!(offset_of!(XSetWindowAttributes, save_under), 64);
    assert_eq!(offset_of!(XSetWindowAttributes, event_mask), 72);
    assert_eq!(offset_of!(XSetWindowAttributes, override_redirect), 88);
    assert_eq!(offset_of!(XSetWindowAttributes, cursor), 104);
    assert_eq!(size_of::<XClassHint>(), 16);
    assert_eq!(size_of::<XWindowAttributes>(), 136);
    assert_eq!(offset_of!(XWindowAttributes, map_state), 92);
    assert_eq!(offset_of!(XWindowAttributes, override_redirect), 120);
    assert_eq!(offset_of!(XWindowAttributes, screen), 128);
    assert_eq!(size_of::<XVisualInfo>(), 64);
    assert_eq!((offset_of!(XVisualInfo, depth), offset_of!(XVisualInfo, class)), (20, 24));
    assert_eq!(size_of::<XImage>(), 136);
    assert_eq!(offset_of!(XImage, data), 16);
    assert_eq!(offset_of!(XImage, bytes_per_line), 44);
    assert_eq!(offset_of!(XImage, bits_per_pixel), 48);
    assert_eq!(offset_of!(XImage, red_mask), 56);
    assert_eq!(offset_of!(XImage, obdata), 80);
    assert_eq!(offset_of!(XImage, f), 88);
    assert_eq!(size_of::<XRectangle>(), 8);
    assert_eq!(size_of::<XimStyles>(), 16);
    assert_eq!(offset_of!(XimStyles, supported_styles), 8);
    assert_eq!(size_of::<XimCallback>(), 16);
    assert_eq!(offset_of!(XimCallback, callback), 8);
    assert_eq!((size_of::<XicCallback>(), offset_of!(XicCallback, callback)), (16, 8));
    assert_eq!(size_of::<XimText>(), 32);
    assert_eq!((offset_of!(XimText, feedback), offset_of!(XimText, encoding_is_wchar)), (8, 16));
    assert_eq!(offset_of!(XimText, string), 24);
    assert_eq!((size_of::<XimPreeditDraw>(), offset_of!(XimPreeditDraw, text)), (24, 16));
    assert_eq!((size_of::<XimPreeditCaret>(), offset_of!(XimPreeditCaret, style)), (12, 8));
    assert_eq!((size_of::<XPoint>(), std::mem::align_of::<XPoint>()), (4, 2));
}

#[test]
fn xinput_structs_are_laid_out_as_libxi_has_them() {
    assert_eq!(size_of::<XiEventMask>(), 16);
    assert_eq!(offset_of!(XiEventMask, mask), 8);
    assert_eq!((size_of::<XiModifierState>(), std::mem::align_of::<XiModifierState>()), (16, 4));
    assert_eq!(size_of::<XiButtonState>(), 16);
    assert_eq!(size_of::<XiValuatorState>(), 24);
    assert_eq!(offset_of!(XiValuatorState, values), 16);
    assert_eq!(size_of::<XiDeviceEvent>(), 200);
    assert_eq!(offset_of!(XiDeviceEvent, extension), 32);
    assert_eq!(offset_of!(XiDeviceEvent, time), 40);
    assert_eq!(offset_of!(XiDeviceEvent, sourceid), 52);
    assert_eq!(offset_of!(XiDeviceEvent, detail), 56);
    assert_eq!(offset_of!(XiDeviceEvent, child), 80);
    assert_eq!(offset_of!(XiDeviceEvent, event_x), 104);
    assert_eq!(offset_of!(XiDeviceEvent, flags), 120);
    assert_eq!(offset_of!(XiDeviceEvent, buttons), 128);
    assert_eq!(offset_of!(XiDeviceEvent, valuators), 144);
    assert_eq!(offset_of!(XiDeviceEvent, mods), 168);
    assert_eq!(offset_of!(XiDeviceEvent, group), 184);
    assert_eq!(size_of::<XiEnterEvent>(), 184);
    assert_eq!(offset_of!(XiEnterEvent, event_x), 104);
    assert_eq!(offset_of!(XiEnterEvent, mode), 120);
    assert_eq!(offset_of!(XiEnterEvent, same_screen), 128);
    assert_eq!(offset_of!(XiEnterEvent, buttons), 136);
    assert_eq!(offset_of!(XiEnterEvent, mods), 152);
    assert_eq!(offset_of!(XiEnterEvent, group), 168);
    assert_eq!(size_of::<XiGesturePinchEvent>(), 208);
    assert_eq!(offset_of!(XiGesturePinchEvent, delta_x), 120);
    assert_eq!(offset_of!(XiGesturePinchEvent, scale), 152);
    assert_eq!(offset_of!(XiGesturePinchEvent, delta_angle), 160);
    assert_eq!(offset_of!(XiGesturePinchEvent, flags), 168);
    assert_eq!(offset_of!(XiGesturePinchEvent, mods), 172);
    assert_eq!(offset_of!(XiGesturePinchEvent, group), 188);
    assert_eq!(size_of::<XiDeviceInfo>(), 40);
    assert_eq!(offset_of!(XiDeviceInfo, name), 8);
    assert_eq!(offset_of!(XiDeviceInfo, use_), 16);
    assert_eq!(offset_of!(XiDeviceInfo, num_classes), 28);
    assert_eq!(offset_of!(XiDeviceInfo, classes), 32);
    assert_eq!(size_of::<XiAnyClassInfo>(), 8);
    assert_eq!(size_of::<XiScrollClassInfo>(), 32);
    assert_eq!(offset_of!(XiScrollClassInfo, scroll_type), 12);
    assert_eq!(offset_of!(XiScrollClassInfo, increment), 16);
    assert_eq!(offset_of!(XiScrollClassInfo, flags), 24);
    assert_eq!(size_of::<XiTouchClassInfo>(), 16);
    assert_eq!(offset_of!(XiTouchClassInfo, mode), 8);
}

#[test]
fn xfixes_selection_notify_is_laid_out_as_libxfixes_has_it() {
    assert_eq!(size_of::<XFixesSelectionNotifyEvent>(), 80);
    assert_eq!(offset_of!(XFixesSelectionNotifyEvent, subtype), 40);
    assert_eq!(offset_of!(XFixesSelectionNotifyEvent, owner), 48);
    assert_eq!(offset_of!(XFixesSelectionNotifyEvent, selection), 56);
    assert_eq!(offset_of!(XFixesSelectionNotifyEvent, selection_timestamp), 72);
}

#[test]
fn xrandr_structs_are_laid_out_as_libxrandr_has_them() {
    assert_eq!(size_of::<XrrModeInfo>(), 80);
    assert_eq!(offset_of!(XrrModeInfo, dot_clock), 16);
    assert_eq!(offset_of!(XrrModeInfo, h_total), 32);
    assert_eq!(offset_of!(XrrModeInfo, v_total), 48);
    assert_eq!(offset_of!(XrrModeInfo, name), 56);
    assert_eq!(offset_of!(XrrModeInfo, mode_flags), 72);
    assert_eq!(size_of::<XrrScreenResources>(), 64);
    assert_eq!(offset_of!(XrrScreenResources, ncrtc), 16);
    assert_eq!(offset_of!(XrrScreenResources, crtcs), 24);
    assert_eq!(offset_of!(XrrScreenResources, nmode), 48);
    assert_eq!(offset_of!(XrrScreenResources, modes), 56);
    assert_eq!(size_of::<XrrCrtcInfo>(), 64);
    assert_eq!(offset_of!(XrrCrtcInfo, x), 8);
    assert_eq!(offset_of!(XrrCrtcInfo, width), 16);
    assert_eq!(offset_of!(XrrCrtcInfo, mode), 24);
    assert_eq!(offset_of!(XrrCrtcInfo, rotation), 32);
    assert_eq!(offset_of!(XrrCrtcInfo, noutput), 36);
    assert_eq!(offset_of!(XrrCrtcInfo, rotations), 48);
    assert_eq!(offset_of!(XrrCrtcInfo, possible), 56);
}

#[test]
fn xi_masks_cover_xinput_2_4() {
    assert_eq!(XI_MASK_LEN, 5);
    assert!((XI_GESTURE_PINCH_END as usize >> 3) < XI_MASK_LEN);
}

#[test]
fn preedit_callbacks_apply_what_xlib_gives_them() {
    let signals = Box::<ImSignals>::default();
    let client: XPointer = (&*signals as *const ImSignals).cast_mut().cast();
    let ic: Xic = std::ptr::null_mut();
    let none: XPointer = std::ptr::null_mut();
    let take = || signals.preedit.borrow_mut().take_change();
    let draw = |caret, first, length, text: *mut XimText| {
        let mut d = XimPreeditDraw { caret, chg_first: first, chg_length: length, text };
        // SAFETY: a draw as Xlib gives one, with the signals the callbacks are registered with.
        unsafe { preedit_draw(ic, client, (&mut d as *mut XimPreeditDraw).cast()) };
    };
    // SAFETY: as Xlib calls it.
    assert_eq!(unsafe { preedit_start(ic, client, none) }, -1, "no limit");
    // Multibyte (the locale's UTF-8), its first two characters reversed (being converted): that part marked.
    let utf8 = c"çay";
    let mut feedback: [c_ulong; 3] = [1, 1, 2];
    let mut text = XimText {
        length: 3,
        feedback: feedback.as_mut_ptr(),
        encoding_is_wchar: 0,
        string: utf8.as_ptr().cast_mut().cast(),
    };
    draw(3, 0, 0, &mut text);
    assert_eq!(take(), Some(("çay".into(), (0, 3))));
    // Wide characters in place of all of it, nothing marked; the caret after the first.
    let mut wide: [i32; 3] = ['ç' as i32, 'ğ' as i32, 'ı' as i32];
    let mut text =
        XimText { length: 3, feedback: std::ptr::null_mut(), encoding_is_wchar: 1, string: wide.as_mut_ptr().cast() };
    draw(1, 0, 3, &mut text);
    assert_eq!(take(), Some(("çğı".into(), (2, 2))));
    // Only the feedback (no string): the last one highlighted.
    let mut feedback: [c_ulong; 1] = [4];
    let mut text = XimText { length: 1, feedback: feedback.as_mut_ptr(), encoding_is_wchar: 0, string: none.cast() };
    draw(1, 2, 1, &mut text);
    assert_eq!(take(), Some(("çğı".into(), (4, 6))));
    // No text: deleted.
    draw(0, 0, 1, std::ptr::null_mut());
    assert_eq!(take(), Some(("ğı".into(), (2, 4))));
    // The caret moved to the end: its position told back.
    let mut caret = XimPreeditCaret { position: 0, direction: 9, style: 0 };
    // SAFETY: as Xlib calls it.
    unsafe { preedit_caret(ic, client, (&mut caret as *mut XimPreeditCaret).cast()) };
    assert_eq!(caret.position, 2);
    // Done: nothing composed.
    // SAFETY: as Xlib calls it.
    unsafe { preedit_done(ic, client, none) };
    assert_eq!(take(), Some((String::new(), (0, 0))));
}
