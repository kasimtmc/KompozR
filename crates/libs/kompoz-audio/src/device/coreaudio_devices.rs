//! (stage 21) macOS's devices: Core Audio's devices with output streams (`kAudioHardwarePropertyDevices`), each
//! one's UID (its address), name, transport (built-in, USB, Bluetooth, HDMI, AirPlay: its type; the built-in one's
//! data source tells headphones from speakers), nominal rates and output channels, the default output marked; their
//! changes heard by property listeners (the device list, the default output) told on a thread of the watch's own.
//! An output stream's physical formats (`kAudioStreamPropertyAvailablePhysicalFormats`) are the device's encodings.
//!
//! An FFI module: what Core Audio hands out is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{
    AudioDeviceInfo, AudioDevicesChanged, AudioDevicesWatch, AudioFormat, AudioOutputFeature, PlatformAudioDevices,
};
use std::ffi::c_void;
use std::sync::mpsc;

#[repr(C)]
pub(super) struct PropertyAddress {
    pub(super) selector: u32,
    pub(super) scope: u32,
    pub(super) element: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct AudioStreamBasicDescription {
    pub(super) sample_rate: f64,
    pub(super) format_id: u32,
    pub(super) format_flags: u32,
    pub(super) bytes_per_packet: u32,
    pub(super) frames_per_packet: u32,
    pub(super) bytes_per_frame: u32,
    pub(super) channels_per_frame: u32,
    pub(super) bits_per_channel: u32,
    pub(super) reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ValueRange {
    min: f64,
    max: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RangedDescription {
    format: AudioStreamBasicDescription,
    rates: ValueRange,
}

type ListenerProc = unsafe extern "C" fn(u32, u32, *const PropertyAddress, *mut c_void) -> i32;

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    pub(super) fn AudioObjectGetPropertyData(
        object: u32,
        address: *const PropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
    fn AudioObjectGetPropertyDataSize(
        object: u32,
        address: *const PropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
    ) -> i32;
    pub(super) fn AudioObjectSetPropertyData(
        object: u32,
        address: *const PropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: u32,
        data: *const c_void,
    ) -> i32;
    fn AudioObjectAddPropertyListener(
        object: u32,
        address: *const PropertyAddress,
        listener: ListenerProc,
        client: *mut c_void,
    ) -> i32;
    fn AudioObjectRemovePropertyListener(
        object: u32,
        address: *const PropertyAddress,
        listener: ListenerProc,
        client: *mut c_void,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringGetLength(s: *const c_void) -> isize;
    fn CFStringGetCString(s: *const c_void, buffer: *mut u8, size: isize, encoding: u32) -> u8;
    fn CFRelease(object: *const c_void);
}

pub(super) const fn four(c: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*c)
}

/// `kAudioObjectSystemObject`; the global and output scopes.
pub(super) const SYSTEM: u32 = 1;
pub(super) const GLOBAL: u32 = four(b"glob");
pub(super) const OUTPUT: u32 = four(b"outp");
/// `kAudioFormatLinearPCM`, its float, signed-integer and packed flags.
pub(super) const LINEAR_PCM: u32 = four(b"lpcm");
pub(super) const FLAG_FLOAT: u32 = 1;
pub(super) const FLAG_SIGNED: u32 = 4;
pub(super) const FLAG_PACKED: u32 = 8;

/// The rates a device of a continuous range is said to have (those of the range).
const RATES: [u32; 10] = [22_050, 32_000, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000];

/// A property of `object` as `T` (a plain value).
pub(super) fn get<T: Copy + Default>(object: u32, selector: u32, scope: u32) -> Option<T> {
    let address = PropertyAddress { selector, scope, element: 0 };
    let mut value = T::default();
    let mut size = size_of::<T>() as u32;
    // SAFETY: `value` is `size` writable bytes; the property's are copied into it, at most that many.
    let status = unsafe {
        AudioObjectGetPropertyData(object, &address, 0, std::ptr::null(), &mut size, (&mut value as *mut T).cast())
    };
    (status == 0 && size as usize == size_of::<T>()).then_some(value)
}

/// A property of `object` as a list of `T`.
pub(super) fn get_list<T: Copy + Default>(object: u32, selector: u32, scope: u32) -> Vec<T> {
    let address = PropertyAddress { selector, scope, element: 0 };
    let mut size = 0u32;
    // SAFETY: the size asked for, then that many bytes read into a buffer of them.
    unsafe {
        if AudioObjectGetPropertyDataSize(object, &address, 0, std::ptr::null(), &mut size) != 0 || size == 0 {
            return Vec::new();
        }
        let mut out = vec![T::default(); size as usize / size_of::<T>()];
        let mut size = (out.len() * size_of::<T>()) as u32;
        if AudioObjectGetPropertyData(object, &address, 0, std::ptr::null(), &mut size, out.as_mut_ptr().cast()) != 0 {
            return Vec::new();
        }
        out.truncate(size as usize / size_of::<T>());
        out
    }
}

/// `value` set as `object`'s property; whether it took it.
pub(super) fn set<T: Copy>(object: u32, selector: u32, scope: u32, value: T) -> bool {
    let address = PropertyAddress { selector, scope, element: 0 };
    // SAFETY: `value` lives through the call that copies it.
    unsafe {
        AudioObjectSetPropertyData(
            object,
            &address,
            0,
            std::ptr::null(),
            size_of::<T>() as u32,
            (&value as *const T).cast(),
        ) == 0
    }
}

/// A CFString property of `object` as text (the string released).
fn text(object: u32, selector: u32) -> Option<String> {
    let s: usize = get(object, selector, GLOBAL)?;
    let s = s as *const c_void;
    if s.is_null() {
        return None;
    }
    // SAFETY: the string Core Audio gave (ours to release), read into a buffer of its UTF-8 bound, released once.
    unsafe {
        let len = CFStringGetLength(s).max(0) * 4 + 1;
        let mut buffer = vec![0u8; len as usize];
        let ok = CFStringGetCString(s, buffer.as_mut_ptr(), len, 0x0800_0100) != 0;
        CFRelease(s);
        if !ok {
            return None;
        }
        let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
        String::from_utf8(buffer[..end].to_vec()).ok()
    }
}

/// The devices with output streams: their ids.
fn output_ids() -> Vec<u32> {
    get_list::<u32>(SYSTEM, four(b"dev#"), GLOBAL)
        .into_iter()
        .filter(|&d| !get_list::<u32>(d, four(b"stm#"), OUTPUT).is_empty())
        .collect()
}

/// The default output device's id.
pub(super) fn default_output() -> Option<u32> {
    get::<u32>(SYSTEM, four(b"dOut"), GLOBAL).filter(|&d| d != 0)
}

/// The id of the device whose UID is `uid` (none where it isn't there).
pub(super) fn device_of_uid(uid: &str) -> Option<u32> {
    output_ids().into_iter().find(|&d| text(d, four(b"uid ")).as_deref() == Some(uid))
}

/// A device's UID.
pub(super) fn uid_of(device: u32) -> Option<String> {
    text(device, four(b"uid "))
}

/// The first output stream of a device.
pub(super) fn output_stream(device: u32) -> Option<u32> {
    get_list::<u32>(device, four(b"stm#"), OUTPUT).first().copied()
}

/// The kind of device (`AudioDeviceInfo.TYPE_*`) of a transport type (and a built-in one's data source).
pub(super) fn kind_of(transport: u32, source: u32) -> i32 {
    use AudioDeviceInfo as D;
    match &transport.to_be_bytes() {
        b"bltn" if source == four(b"hdpn") => D::TYPE_WIRED_HEADPHONES,
        b"bltn" => D::TYPE_BUILTIN_SPEAKER,
        b"usb " => D::TYPE_USB_DEVICE,
        b"blue" => D::TYPE_BLUETOOTH_A2DP,
        b"blea" => D::TYPE_BLE_HEADSET,
        b"hdmi" | b"dprt" => D::TYPE_HDMI,
        b"airp" | b"avb " => D::TYPE_IP,
        b"thun" | b"pci " | b"fwir" => D::TYPE_LINE_DIGITAL,
        _ => D::TYPE_UNKNOWN,
    }
}

/// The encoding (`AudioFormat.ENCODING_*`) of a linear PCM format, none for others.
pub(super) fn encoding_of(f: &AudioStreamBasicDescription) -> Option<i32> {
    if f.format_id != LINEAR_PCM {
        return None;
    }
    if f.format_flags & FLAG_FLOAT != 0 {
        return (f.bits_per_channel == 32).then_some(AudioFormat::ENCODING_PCM_FLOAT);
    }
    if f.format_flags & FLAG_SIGNED == 0 {
        return None;
    }
    match f.bits_per_channel {
        16 => Some(AudioFormat::ENCODING_PCM_16BIT),
        24 => Some(AudioFormat::ENCODING_PCM_24BIT_PACKED),
        32 => Some(AudioFormat::ENCODING_PCM_32BIT),
        _ => None,
    }
}

/// A device's nominal rates (a continuous range's: the common ones in it).
fn rates_of(device: u32) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    for r in get_list::<ValueRange>(device, four(b"nsr#"), GLOBAL) {
        if r.min == r.max {
            out.push(r.min as i32);
        } else {
            out.extend(RATES.iter().filter(|&&x| f64::from(x) >= r.min && f64::from(x) <= r.max).map(|&x| x as i32));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// A device's output channels (its stream configuration's buffers' channels).
fn channels_of(device: u32) -> i32 {
    // (an AudioBufferList: its count, then {channels, size, data} each, read as words)
    let words = get_list::<u32>(device, four(b"slay"), OUTPUT);
    let Some(&count) = words.first() else { return 0 };
    // (on 64-bit: the list's count padded to 8 bytes, each buffer 16 bytes: channels, size, data)
    (0..count as usize).filter_map(|i| words.get(2 + i * 4)).map(|&c| c as i32).sum()
}

/// A device as an AudioDeviceInfo.
fn info_of(device: u32, default: Option<u32>) -> Option<AudioDeviceInfo> {
    let uid = uid_of(device)?;
    let name = text(device, four(b"lnam")).unwrap_or_default();
    let transport = get::<u32>(device, four(b"tran"), GLOBAL).unwrap_or(0);
    let source = get::<u32>(device, four(b"ssrc"), OUTPUT).unwrap_or(0);
    let mut encodings: Vec<i32> = output_stream(device)
        .map(|s| get_list::<RangedDescription>(s, four(b"pft#"), GLOBAL))
        .unwrap_or_default()
        .iter()
        .filter_map(|r| encoding_of(&r.format))
        .collect();
    encodings.sort_unstable();
    encodings.dedup();
    let channels = channels_of(device);
    Some(
        AudioDeviceInfo::output(&uid, &name, kind_of(transport, source))
            .with_sample_rates(rates_of(device))
            .with_channel_counts(if channels > 0 { vec![channels] } else { Vec::new() })
            .with_encodings(encodings)
            .with_default(default == Some(device)),
    )
}

/// macOS's devices.
pub(crate) struct CoreAudioDevices;

impl PlatformAudioDevices for CoreAudioDevices {
    fn output_devices(&self) -> Vec<AudioDeviceInfo> {
        let default = default_output();
        output_ids().into_iter().filter_map(|d| info_of(d, default)).collect()
    }

    fn watch(&self, changed: AudioDevicesChanged) -> Option<Box<dyn AudioDevicesWatch>> {
        let (tx, rx) = mpsc::channel::<bool>();
        let client = Box::into_raw(Box::new(tx.clone()));
        let addresses =
            [four(b"dev#"), four(b"dOut")].map(|selector| PropertyAddress { selector, scope: GLOBAL, element: 0 });
        // SAFETY: the client (a sender) lives until both listeners are removed (the watch's drop).
        let added =
            addresses.iter().all(|a| unsafe { AudioObjectAddPropertyListener(SYSTEM, a, heard, client.cast()) } == 0);
        if !added {
            remove_listeners(client);
            return None;
        }
        let thread = std::thread::Builder::new()
            .name("kompoz-audio-devices".into())
            .spawn(move || {
                // (each change, a burst read once; `false`: the watch ends)
                while rx.recv().unwrap_or(false) {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    let mut end = false;
                    while let Ok(more) = rx.try_recv() {
                        end |= !more;
                    }
                    if end {
                        break;
                    }
                    changed();
                }
            })
            .ok();
        let Some(thread) = thread else {
            remove_listeners(client);
            return None;
        };
        Some(Box::new(CoreAudioWatch { client, end: tx, thread: Some(thread) }))
    }

    fn supports(&self, feature: AudioOutputFeature) -> bool {
        // (every feature but a picker: a device's nominal rate set to the stream's, hog mode and an integer
        // physical format)
        feature != AudioOutputFeature::OutputPicker
    }
}

/// A device list or default output change, told to the watch's thread.
unsafe extern "C" fn heard(_object: u32, _count: u32, _addresses: *const PropertyAddress, client: *mut c_void) -> i32 {
    // SAFETY: `client` is the watch's sender, alive until its listeners are removed.
    let tx = unsafe { &*(client as *const mpsc::Sender<bool>) };
    let _ = tx.send(true);
    0
}

fn remove_listeners(client: *mut mpsc::Sender<bool>) {
    for selector in [four(b"dev#"), four(b"dOut")] {
        let a = PropertyAddress { selector, scope: GLOBAL, element: 0 };
        // SAFETY: the listener as it was added (removing one that wasn't is an error, ignored).
        let _ = unsafe { AudioObjectRemovePropertyListener(SYSTEM, &a, heard, client.cast()) };
    }
    // SAFETY: the listeners are removed (Core Audio's removal waits for a call in progress): the client is ours.
    drop(unsafe { Box::from_raw(client) });
}

/// The listeners and the watch's thread, ended as it is dropped.
struct CoreAudioWatch {
    client: *mut mpsc::Sender<bool>,
    end: mpsc::Sender<bool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

// SAFETY: the client pointer is only freed by the drop (after its listeners are removed); senders are Send.
unsafe impl Send for CoreAudioWatch {}

impl AudioDevicesWatch for CoreAudioWatch {}

impl Drop for CoreAudioWatch {
    fn drop(&mut self) {
        remove_listeners(self.client);
        let _ = self.end.send(false);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_the_transport() {
        assert_eq!(kind_of(four(b"bltn"), four(b"ispk")), AudioDeviceInfo::TYPE_BUILTIN_SPEAKER);
        assert_eq!(kind_of(four(b"bltn"), four(b"hdpn")), AudioDeviceInfo::TYPE_WIRED_HEADPHONES);
        assert_eq!(kind_of(four(b"usb "), 0), AudioDeviceInfo::TYPE_USB_DEVICE);
        assert_eq!(kind_of(four(b"blue"), 0), AudioDeviceInfo::TYPE_BLUETOOTH_A2DP);
        assert_eq!(kind_of(four(b"hdmi"), 0), AudioDeviceInfo::TYPE_HDMI);
        assert_eq!(kind_of(four(b"virt"), 0), AudioDeviceInfo::TYPE_UNKNOWN);
    }

    #[test]
    fn linear_pcm_formats_are_encodings() {
        let f = |flags, bits| AudioStreamBasicDescription {
            format_id: LINEAR_PCM,
            format_flags: flags,
            bits_per_channel: bits,
            ..Default::default()
        };
        assert_eq!(encoding_of(&f(FLAG_SIGNED | FLAG_PACKED, 24)), Some(AudioFormat::ENCODING_PCM_24BIT_PACKED));
        assert_eq!(encoding_of(&f(FLAG_FLOAT | FLAG_PACKED, 32)), Some(AudioFormat::ENCODING_PCM_FLOAT));
        assert_eq!(encoding_of(&f(FLAG_SIGNED, 20)), None);
    }
}
