//! (stage 19) The clipboard followed whether a window has the keyboard or not: the data-control protocol
//! (ext-data-control-v1, the staging one; else wlr-data-control, Sway's, Hyprland's, older KWins'), its device made
//! for the seat while the app follows the clipboard ([`PlatformCallbacks::watch_clipboard`]) and let go after. Each
//! selection it tells is a change (the app's own too, as the other platforms tell them) — but the first, which is the
//! clipboard as it was when the device was made — and what it holds is read through it ([`DataControl::entry`]):
//! what another app copied can be read while none of the app's windows has the keyboard (wl_data_device tells a
//! client the selection only as it gets the keyboard).
//!
//! (stage 20) The app's own copies go through it as well wherever the compositor has it ([`DataControl::set`]): a
//! data-control source offering the entry's types, made the selection with no serial and no window — what
//! wl_data_device can't do for a client without the keyboard (an app in the background, or with only a tray icon).
//! The source answers each paste until another selection cancels it; the device is kept while it does, followed or
//! not.
//!
//! Without the protocol (GNOME's Mutter, Weston), the platform follows the clipboard through wl_data_device alone:
//! a selection told as a window gets the keyboard counts as a change if what it offers differs from the last one
//! seen (its types, and its text, read: [`super::data_device`]), and the app's own copies are changes too.
//!
//! [`PlatformCallbacks::watch_clipboard`]: kompoz_ui::platform::PlatformCallbacks::watch_clipboard

use super::ffi::{Object, ObjectId};
use super::generated::*;
use kompoz_ui::clipboard::{ClipDataReader, ClipEntry, ClipItem, ClipMetadata};
use std::collections::HashMap;
use std::os::fd::BorrowedFd;
use std::rc::{Rc, Weak};

/// The protocol's manager the compositor has, the staging one first.
pub(crate) enum Manager {
    Ext(ExtDataControlManagerV1),
    Wlr(ZwlrDataControlManagerV1),
}

/// The seat's data-control device (its destructor sent as it is dropped).
enum Device {
    Ext(ExtDataControlDeviceV1),
    Wlr(ZwlrDataControlDeviceV1),
}

/// (stage 20) The app's own selection made through data-control (destroyed as it is dropped: the selection then
/// cleared by the compositor, if it still was ours).
enum Source {
    Ext(ExtDataControlSourceV1),
    Wlr(ZwlrDataControlSourceV1),
}

impl Source {
    fn id(&self) -> ObjectId {
        match self {
            Source::Ext(s) => s.id(),
            Source::Wlr(s) => s.id(),
        }
    }
}

/// An offer of the device's.
pub(crate) enum Offer {
    Ext(ExtDataControlOfferV1),
    Wlr(ZwlrDataControlOfferV1),
}

impl Offer {
    fn receive(&self, mime: &str, fd: BorrowedFd<'_>) {
        match self {
            Offer::Ext(o) => o.receive(mime, fd),
            Offer::Wlr(o) => o.receive(mime, fd),
        }
    }
}

/// An offer, the types it has, which one it is (an id given again later is another).
struct Known {
    offer: Offer,
    types: Vec<String>,
    serial: u64,
}

/// What the device tells, in the protocol's terms the platform passes on (both protocols' events alike).
pub(crate) enum ControlEvent {
    DataOffer(Offer),
    Offered {
        offer: ObjectId,
        mime_type: String,
    },
    Selection(Option<ObjectId>),
    Finished,
    /// (stage 20) Our source asked for `mime_type` into `fd`.
    Send {
        source: ObjectId,
        mime_type: String,
        fd: std::os::fd::OwnedFd,
    },
    /// (stage 20) Our source replaced by another selection.
    Cancelled(ObjectId),
}

impl ControlEvent {
    /// A protocol event as the device's, if it is one of data-control's.
    pub(crate) fn of(sender: ObjectId, event: Event) -> Option<ControlEvent> {
        Some(match event {
            Event::ExtDataControlDeviceV1(e) => match e {
                ExtDataControlDeviceV1Event::DataOffer { id } => ControlEvent::DataOffer(Offer::Ext(id)),
                ExtDataControlDeviceV1Event::Selection { id } => ControlEvent::Selection(id),
                ExtDataControlDeviceV1Event::Finished => ControlEvent::Finished,
                ExtDataControlDeviceV1Event::PrimarySelection { .. } => return None,
            },
            Event::ZwlrDataControlDeviceV1(e) => match e {
                ZwlrDataControlDeviceV1Event::DataOffer { id } => ControlEvent::DataOffer(Offer::Wlr(id)),
                ZwlrDataControlDeviceV1Event::Selection { id } => ControlEvent::Selection(id),
                ZwlrDataControlDeviceV1Event::Finished => ControlEvent::Finished,
                ZwlrDataControlDeviceV1Event::PrimarySelection { .. } => return None,
            },
            Event::ExtDataControlOfferV1(ExtDataControlOfferV1Event::Offer { mime_type }) => {
                ControlEvent::Offered { offer: sender, mime_type }
            }
            Event::ZwlrDataControlOfferV1(ZwlrDataControlOfferV1Event::Offer { mime_type }) => {
                ControlEvent::Offered { offer: sender, mime_type }
            }
            Event::ExtDataControlSourceV1(ExtDataControlSourceV1Event::Send { mime_type, fd })
            | Event::ZwlrDataControlSourceV1(ZwlrDataControlSourceV1Event::Send { mime_type, fd }) => {
                ControlEvent::Send { source: sender, mime_type, fd }
            }
            Event::ExtDataControlSourceV1(ExtDataControlSourceV1Event::Cancelled)
            | Event::ZwlrDataControlSourceV1(ZwlrDataControlSourceV1Event::Cancelled) => {
                ControlEvent::Cancelled(sender)
            }
            _ => return None,
        })
    }
}

/// The data-control side of the clipboard (the platform's [`Clipboard`](super::data_device::Clipboard)'s).
#[derive(Default)]
pub(crate) struct DataControl {
    pub manager: Option<Manager>,
    device: Option<Device>,
    offers: HashMap<ObjectId, Known>,
    selection: Option<ObjectId>,
    /// The device told the selection as it was made (what isn't a change).
    primed: bool,
    next_offer: u64,
    /// The app follows the clipboard through the device (else it is there only while our source is).
    following: bool,
    /// (stage 20) The app's own selection, while it is the selection.
    source: Option<Source>,
}

impl DataControl {
    /// Whether the compositor has the protocol.
    pub fn available(&self) -> bool {
        self.manager.is_some()
    }

    /// Whether the device is there (the clipboard followed through it).
    pub fn active(&self) -> bool {
        self.device.is_some()
    }

    /// The device made for `seat` (`on`), or let go with its offers (kept while our source is the selection).
    pub fn follow(&mut self, seat: Option<&WlSeat>, on: bool) {
        self.following = on;
        if !on {
            if self.source.is_none() {
                self.drop_device();
            }
            return;
        }
        self.make_device(seat);
    }

    /// The device made for `seat`, if it isn't there.
    fn make_device(&mut self, seat: Option<&WlSeat>) {
        if self.device.is_some() {
            return;
        }
        let Some(seat) = seat else { return };
        self.primed = false;
        self.device = match &self.manager {
            Some(Manager::Ext(m)) => m.get_data_device(seat).map(Device::Ext),
            Some(Manager::Wlr(m)) => m.get_data_device(seat).map(Device::Wlr),
            None => None,
        };
    }

    /// The device let go (destroyed), with its offers.
    fn drop_device(&mut self) {
        self.device = None;
        self.offers.clear();
        self.selection = None;
    }

    /// (stage 20) The selection set to a source of ours offering `types` (none: cleared), through the device made
    /// for `seat` if it isn't there: no serial, no window, no keyboard needed. False where it can't be (no protocol,
    /// no seat): the caller goes through wl_data_device.
    pub fn set(&mut self, seat: Option<&WlSeat>, types: Option<&[String]>) -> bool {
        self.make_device(seat);
        let made = match (&self.manager, &self.device, types) {
            (_, Some(Device::Ext(d)), None) => {
                d.set_selection(None);
                None
            }
            (_, Some(Device::Wlr(d)), None) => {
                d.set_selection(None);
                None
            }
            (Some(Manager::Ext(m)), Some(Device::Ext(d)), Some(types)) => {
                let Some(source) = m.create_data_source() else { return false };
                types.iter().for_each(|t| source.offer(t)); // (all before it is the selection: the protocol's rule)
                d.set_selection(Some(&source));
                Some(Source::Ext(source))
            }
            (Some(Manager::Wlr(m)), Some(Device::Wlr(d)), Some(types)) => {
                let Some(source) = m.create_data_source() else { return false };
                types.iter().for_each(|t| source.offer(t));
                d.set_selection(Some(&source));
                Some(Source::Wlr(source))
            }
            _ => return false,
        };
        self.source = made; // (the one before destroyed: no longer the selection)
        if self.source.is_none() && !self.following {
            self.drop_device();
        }
        true
    }

    /// (stage 20) Whether `id` is our source (the selection the app set through the device).
    pub fn is_source(&self, id: ObjectId) -> bool {
        self.source.as_ref().is_some_and(|s| s.id() == id)
    }

    /// One of the device's events: whether the clipboard changed (a selection after the first).
    pub fn on_event(&mut self, event: ControlEvent) -> bool {
        match event {
            ControlEvent::DataOffer(offer) => {
                self.next_offer += 1;
                let id = match &offer {
                    Offer::Ext(o) => o.id(),
                    Offer::Wlr(o) => o.id(),
                };
                self.offers.insert(id, Known { offer, types: Vec::new(), serial: self.next_offer });
                false
            }
            ControlEvent::Offered { offer, mime_type } => {
                if let Some(k) = self.offers.get_mut(&offer) {
                    k.types.push(mime_type);
                }
                false
            }
            ControlEvent::Selection(id) => {
                if let Some(old) = self.selection.filter(|&old| Some(old) != id) {
                    self.offers.remove(&old); // (destroyed)
                }
                self.selection = id;
                // (offers made and never the selection: the primary selection's, gone)
                self.offers.retain(|k, _| Some(*k) == id);
                std::mem::replace(&mut self.primed, true)
            }
            ControlEvent::Finished => {
                self.drop_device();
                false
            }
            // (Our source's: the platform's, `Clipboard::on_control_source`.)
            ControlEvent::Send { .. } => false,
            ControlEvent::Cancelled(id) => {
                if self.is_source(id) {
                    self.source = None; // (destroyed)
                    if !self.following {
                        self.drop_device();
                    }
                }
                false
            }
        }
    }

    /// What the clipboard holds as the device last told it, read through `shared`'s connection as asked for.
    pub fn entry(&self, shared: &Weak<super::Shared>) -> Option<ClipEntry> {
        let id = self.selection?;
        let known = self.offers.get(&id)?;
        if known.types.is_empty() {
            return None;
        }
        let reader = Rc::new(ControlReader { shared: shared.clone(), id, serial: known.serial });
        let item = ClipItem::from_reader(known.types.clone(), reader);
        Some(ClipEntry::with_metadata(vec![item], ClipMetadata::of_offered(&known.types)))
    }
}

/// Reads one of the selection's types while it is the selection.
struct ControlReader {
    shared: Weak<super::Shared>,
    id: ObjectId,
    serial: u64,
}

impl ClipDataReader for ControlReader {
    fn read(&self, mime_type: &str) -> Option<Vec<u8>> {
        let shared = self.shared.upgrade()?;
        let clipboard = shared.clipboard.borrow();
        let known = clipboard.control.offers.get(&self.id).filter(|k| k.serial == self.serial)?;
        if !known.types.iter().any(|t| t == mime_type) {
            return None;
        }
        super::data_device::receive_with(&shared.connection, |fd| known.offer.receive(mime_type, fd))
    }
}
