//! The Wayland events' decoders (generated from the protocols' XML: `cargo xtask wayland`): what a compositor sends,
//! as libwayland hands it over, decoded into the platform's events. Any event of any interface the platform speaks,
//! its arguments as its signature says (the values anything) or not what it says at all, is an event or none, never
//! a panic.
#![no_main]

use kompoz_platform::linux::wayland::ffi::{Interface, ObjectId, RawEvent, Value};
use kompoz_platform::linux::wayland::generated::{self as g, Event};
use libfuzzer_sys::arbitrary::{Result, Unstructured};
use libfuzzer_sys::fuzz_target;

/// Every interface of the generated protocols.
static INTERFACES: &[&Interface] = &[
    &g::EXT_DATA_CONTROL_DEVICE_V1_INTERFACE,
    &g::EXT_DATA_CONTROL_MANAGER_V1_INTERFACE,
    &g::EXT_DATA_CONTROL_OFFER_V1_INTERFACE,
    &g::EXT_DATA_CONTROL_SOURCE_V1_INTERFACE,
    &g::ORG_KDE_KWIN_APPMENU_INTERFACE,
    &g::ORG_KDE_KWIN_APPMENU_MANAGER_INTERFACE,
    &g::WL_BUFFER_INTERFACE,
    &g::WL_CALLBACK_INTERFACE,
    &g::WL_COMPOSITOR_INTERFACE,
    &g::WL_DATA_DEVICE_INTERFACE,
    &g::WL_DATA_DEVICE_MANAGER_INTERFACE,
    &g::WL_DATA_OFFER_INTERFACE,
    &g::WL_DATA_SOURCE_INTERFACE,
    &g::WL_DISPLAY_INTERFACE,
    &g::WL_FIXES_INTERFACE,
    &g::WL_KEYBOARD_INTERFACE,
    &g::WL_OUTPUT_INTERFACE,
    &g::WL_POINTER_INTERFACE,
    &g::WL_REGION_INTERFACE,
    &g::WL_REGISTRY_INTERFACE,
    &g::WL_SEAT_INTERFACE,
    &g::WL_SHELL_INTERFACE,
    &g::WL_SHELL_SURFACE_INTERFACE,
    &g::WL_SHM_INTERFACE,
    &g::WL_SHM_POOL_INTERFACE,
    &g::WL_SUBCOMPOSITOR_INTERFACE,
    &g::WL_SUBSURFACE_INTERFACE,
    &g::WL_SURFACE_INTERFACE,
    &g::WL_TOUCH_INTERFACE,
    &g::WP_CURSOR_SHAPE_DEVICE_V1_INTERFACE,
    &g::WP_CURSOR_SHAPE_MANAGER_V1_INTERFACE,
    &g::WP_FRACTIONAL_SCALE_MANAGER_V1_INTERFACE,
    &g::WP_FRACTIONAL_SCALE_V1_INTERFACE,
    &g::WP_VIEWPORTER_INTERFACE,
    &g::WP_VIEWPORT_INTERFACE,
    &g::XDG_ACTIVATION_TOKEN_V1_INTERFACE,
    &g::XDG_ACTIVATION_V1_INTERFACE,
    &g::XDG_POPUP_INTERFACE,
    &g::XDG_POSITIONER_INTERFACE,
    &g::XDG_SURFACE_INTERFACE,
    &g::XDG_TOPLEVEL_ICON_MANAGER_V1_INTERFACE,
    &g::XDG_TOPLEVEL_ICON_V1_INTERFACE,
    &g::XDG_TOPLEVEL_INTERFACE,
    &g::XDG_WM_BASE_INTERFACE,
    &g::ZWLR_DATA_CONTROL_DEVICE_V1_INTERFACE,
    &g::ZWLR_DATA_CONTROL_MANAGER_V1_INTERFACE,
    &g::ZWLR_DATA_CONTROL_OFFER_V1_INTERFACE,
    &g::ZWLR_DATA_CONTROL_SOURCE_V1_INTERFACE,
    &g::ZWLR_LAYER_SHELL_V1_INTERFACE,
    &g::ZWLR_LAYER_SURFACE_V1_INTERFACE,
    &g::ZWP_IDLE_INHIBIT_MANAGER_V1_INTERFACE,
    &g::ZWP_IDLE_INHIBITOR_V1_INTERFACE,
    &g::ZWP_POINTER_GESTURE_HOLD_V1_INTERFACE,
    &g::ZWP_POINTER_GESTURE_PINCH_V1_INTERFACE,
    &g::ZWP_POINTER_GESTURES_V1_INTERFACE,
    &g::ZWP_POINTER_GESTURE_SWIPE_V1_INTERFACE,
    &g::ZWP_TABLET_MANAGER_V2_INTERFACE,
    &g::ZWP_TABLET_PAD_GROUP_V2_INTERFACE,
    &g::ZWP_TABLET_PAD_RING_V2_INTERFACE,
    &g::ZWP_TABLET_PAD_STRIP_V2_INTERFACE,
    &g::ZWP_TABLET_PAD_V2_INTERFACE,
    &g::ZWP_TABLET_SEAT_V2_INTERFACE,
    &g::ZWP_TABLET_TOOL_V2_INTERFACE,
    &g::ZWP_TABLET_V2_INTERFACE,
    &g::ZWP_TEXT_INPUT_MANAGER_V3_INTERFACE,
    &g::ZWP_TEXT_INPUT_V3_INTERFACE,
    &g::ZXDG_DECORATION_MANAGER_V1_INTERFACE,
    &g::ZXDG_EXPORTED_V2_INTERFACE,
    &g::ZXDG_EXPORTER_V2_INTERFACE,
    &g::ZXDG_IMPORTED_V2_INTERFACE,
    &g::ZXDG_IMPORTER_V2_INTERFACE,
    &g::ZXDG_OUTPUT_MANAGER_V1_INTERFACE,
    &g::ZXDG_OUTPUT_V1_INTERFACE,
    &g::ZXDG_TOPLEVEL_DECORATION_V1_INTERFACE,
];

/// An argument of type `ty` (a signature's letter), as libwayland would give it: any value of that type.
fn typed(u: &mut Unstructured, ty: u8, nullable: bool) -> Result<Value> {
    let null = nullable && u.arbitrary::<bool>()?;
    Ok(match ty {
        b'i' => Value::Int(u.arbitrary()?),
        b'u' => Value::Uint(u.arbitrary()?),
        b'f' => Value::Fixed(u.arbitrary()?),
        b's' => Value::Str(if null { None } else { Some(u.arbitrary()?) }),
        b'o' => Value::Object(if null { None } else { Some(ObjectId::default()) }),
        b'a' => Value::Array(u.arbitrary()?),
        // (A new object or a file descriptor can't be made here: as libwayland gives them when it couldn't.)
        b'n' => Value::NewId(None),
        _ => Value::Fd(None),
    })
}

/// Any argument at all.
fn any(u: &mut Unstructured) -> Result<Value> {
    let ty = *u.choose(b"iufsoanh")?;
    typed(u, ty, true)
}

fn event(u: &mut Unstructured) -> Result<RawEvent> {
    let interface: &'static Interface = u.choose(INTERFACES)?;
    let events = interface.events();
    // (Mostly one of the interface's events; sometimes an opcode it doesn't have.)
    let opcode =
        if events.is_empty() || u.ratio(1, 16)? { u.arbitrary::<u16>()? } else { u.choose_index(events.len())? as u16 };
    let args = match events.get(opcode as usize) {
        Some(message) if !u.ratio(1, 8)? => {
            let mut args = Vec::new();
            for (ty, nullable) in message.arguments() {
                args.push(typed(u, ty, nullable)?);
            }
            args
        }
        _ => {
            let n = u.int_in_range(0..=8)?;
            (0..n).map(|_| any(u)).collect::<Result<Vec<_>>>()?
        }
    };
    Ok(RawEvent { sender: ObjectId::default(), interface, opcode, args })
}

fuzz_target!(|data: &[u8]| {
    let mut u = Unstructured::new(data);
    while !u.is_empty() {
        let Ok(raw) = event(&mut u) else { break };
        let _ = Event::decode(raw);
    }
});
