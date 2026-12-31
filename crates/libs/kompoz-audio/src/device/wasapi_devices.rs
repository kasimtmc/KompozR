//! (stage 21) Windows' devices: the active render endpoints (`IMMDeviceEnumerator::EnumAudioEndpoints`), each one's
//! friendly name, form factor and bus (`PKEY_AudioEndpoint_FormFactor`, `PKEY_Device_EnumeratorName`: USB,
//! Bluetooth, HD Audio), its shared mix format's rate and channels; the default console endpoint marked; their
//! changes from an `IMMNotificationClient` (added, removed, a state or the default changed), read again on a thread
//! of the watch's own (an endpoint's notification mustn't wait on the enumerator). What an endpoint plays as it is —
//! exclusive mode's formats at the common rates, 16, 24 and 32 bits — is asked of it (`IsFormatSupported`) only as
//! its mixer attributes are.
//!
//! An FFI module: what COM hands out is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{
    AudioDeviceInfo, AudioDevicesChanged, AudioDevicesWatch, AudioFormat, AudioMixerAttributes, AudioOutputFeature,
    PlatformAudioDevices,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use windows::Win32::Devices::FunctionDiscovery::{PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_EXCLUSIVE, DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole, IAudioClient, IMMDevice,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
    PKEY_AudioEndpoint_FormFactor, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0, eConsole, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, STGM_READ,
};
use windows::Win32::System::Variant::{VT_LPWSTR, VT_UI4};
use windows::core::{GUID, PCWSTR};
use windows_core::implement;

/// `KSDATAFORMAT_SUBTYPE_PCM`, `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT`.
pub(super) const SUBTYPE_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
pub(super) const SUBTYPE_FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
/// `WAVE_FORMAT_EXTENSIBLE`.
const EXTENSIBLE: u16 = 0xFFFE;

/// The rates an endpoint is asked whether it plays them exclusively.
const RATES: [u32; 8] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000];

/// `f` with COM on this thread (the multithreaded apartment where it has none yet; the thread's own otherwise).
pub(super) fn with_com<R>(f: impl FnOnce() -> R) -> R {
    // SAFETY: balanced below where it initialized (S_OK, S_FALSE); a thread of another apartment keeps its own.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let r = f();
    if com.is_ok() {
        // SAFETY: balances the call above.
        unsafe { CoUninitialize() };
    }
    r
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    // SAFETY: a COM object made on a thread with COM.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// An endpoint's id (its `GetId`, the text COM gives freed).
pub(super) fn id_of(device: &IMMDevice) -> Option<String> {
    // SAFETY: the id COM allocated, read and freed once.
    unsafe {
        let p = device.GetId().ok()?;
        let id = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        id
    }
}

/// A property of the endpoint's store, read by `read`, the variant cleared.
fn property<T>(device: &IMMDevice, key: &PROPERTYKEY, read: impl FnOnce(&PROPVARIANT) -> Option<T>) -> Option<T> {
    // SAFETY: the store and the variant COM gives; the union read as its type says (in `read`); cleared once.
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        let mut v = store.GetValue(key).ok()?;
        let out = read(&v);
        let _ = PropVariantClear(&mut v);
        out
    }
}

fn text(v: &PROPVARIANT) -> Option<String> {
    // SAFETY: the union read as its type says; the string the variant's, alive until it is cleared.
    unsafe {
        let a = &v.Anonymous.Anonymous;
        (a.vt == VT_LPWSTR && !a.Anonymous.pwszVal.is_null()).then(|| a.Anonymous.pwszVal.to_string().ok())?
    }
}

fn number(v: &PROPVARIANT) -> Option<u32> {
    // SAFETY: as `text`'s.
    unsafe {
        let a = &v.Anonymous.Anonymous;
        (a.vt == VT_UI4).then_some(a.Anonymous.ulVal)
    }
}

/// The kind of device an endpoint is (`AudioDeviceInfo.TYPE_*`), from its form factor (`EndpointFormFactor`) and
/// its bus (the enumerator's name).
pub(super) fn kind_of(form_factor: u32, bus: &str) -> i32 {
    use AudioDeviceInfo as D;
    let bus = bus.to_ascii_uppercase();
    if bus.starts_with("BTH") {
        // (BTHENUM: classic Bluetooth's A2DP or hands-free; BTHLEDEVICE: LE Audio)
        return match form_factor {
            5 | 6 => D::TYPE_BLUETOOTH_SCO,
            _ if bus.contains("LE") => D::TYPE_BLE_HEADSET,
            _ => D::TYPE_BLUETOOTH_A2DP,
        };
    }
    if bus == "USB" {
        return if matches!(form_factor, 3 | 5) { D::TYPE_USB_HEADSET } else { D::TYPE_USB_DEVICE };
    }
    match form_factor {
        1 => D::TYPE_BUILTIN_SPEAKER,
        2 => D::TYPE_LINE_ANALOG,
        3 => D::TYPE_WIRED_HEADPHONES,
        5 => D::TYPE_WIRED_HEADSET,
        6 => D::TYPE_BUILTIN_EARPIECE,
        7 | 8 => D::TYPE_LINE_DIGITAL,
        9 => D::TYPE_HDMI,
        _ => D::TYPE_UNKNOWN,
    }
}

/// An endpoint as a device (its mix format's rate and channels).
fn device_of(device: &IMMDevice, default: Option<&str>) -> Option<AudioDeviceInfo> {
    let id = id_of(device)?;
    let name = property(device, &PKEY_Device_FriendlyName, text).unwrap_or_default();
    let form = property(device, &PKEY_AudioEndpoint_FormFactor, number).unwrap_or(10);
    let bus = property(device, &PKEY_Device_EnumeratorName, text).unwrap_or_default();
    let mut info = AudioDeviceInfo::output(&id, &name, kind_of(form, &bus)).with_default(default == Some(id.as_str()));
    // SAFETY: a client activated for the endpoint, its mix format read and freed once.
    unsafe {
        if let Ok(client) = device.Activate::<IAudioClient>(CLSCTX_ALL, None)
            && let Ok(mix) = client.GetMixFormat()
        {
            let (rate, channels) = ((*mix).nSamplesPerSec, (*mix).nChannels);
            CoTaskMemFree(Some(mix as *const _));
            info = info.with_sample_rates(vec![rate as i32]).with_channel_counts(vec![i32::from(channels)]);
        }
    }
    Some(info)
}

/// The endpoint at `id` (none where it isn't there).
pub(super) fn endpoint(enumerator: &IMMDeviceEnumerator, id: &str) -> Option<IMMDevice> {
    let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: a NUL-terminated id living through the call.
    unsafe { enumerator.GetDevice(PCWSTR(wide.as_ptr())) }.ok()
}

/// The default render endpoint's id.
pub(super) fn default_id(enumerator: &IMMDeviceEnumerator) -> Option<String> {
    // SAFETY: a plain COM call.
    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.ok().as_ref().and_then(id_of)
}

/// An exclusive stream's format: `channels` × `rate` of `bits` in containers of `container` bits (`float`: IEEE).
pub(super) fn extensible(rate: u32, channels: u16, bits: u16, container: u16, float: bool) -> WAVEFORMATEXTENSIBLE {
    let block = container / 8 * channels;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: EXTENSIBLE,
            nChannels: channels,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * u32::from(block),
            nBlockAlign: block,
            wBitsPerSample: container,
            cbSize: (size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>()) as u16,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: bits },
        dwChannelMask: if channels == 1 { 0x4 } else { 0x3 },
        SubFormat: if float { SUBTYPE_FLOAT } else { SUBTYPE_PCM },
    }
}

/// The containers an exclusive stream of `encoding` is tried in, in order: (valid bits, container bits, float, the
/// encoding the render's floats are written as).
pub(super) fn exclusive_formats(encoding: i32) -> &'static [(u16, u16, bool, i32)] {
    const I16: (u16, u16, bool, i32) = (16, 16, false, AudioFormat::ENCODING_PCM_16BIT);
    const I24: (u16, u16, bool, i32) = (24, 24, false, AudioFormat::ENCODING_PCM_24BIT_PACKED);
    // (24 bits in 32: the samples shifted, written as 32-bit ones: a 24-bit sample's float is exact there too)
    const I24_32: (u16, u16, bool, i32) = (24, 32, false, AudioFormat::ENCODING_PCM_32BIT);
    const I32: (u16, u16, bool, i32) = (32, 32, false, AudioFormat::ENCODING_PCM_32BIT);
    const F32: (u16, u16, bool, i32) = (32, 32, true, AudioFormat::ENCODING_PCM_FLOAT);
    match encoding {
        AudioFormat::ENCODING_PCM_16BIT | AudioFormat::ENCODING_PCM_8BIT => &[I16, I24_32, I32],
        AudioFormat::ENCODING_PCM_24BIT_PACKED => &[I24, I24_32, I32],
        AudioFormat::ENCODING_PCM_32BIT => &[I32],
        _ => &[F32, I32, I24_32],
    }
}

/// Whether `client` plays `format` exclusively.
pub(super) fn plays_exclusively(client: &IAudioClient, format: &WAVEFORMATEXTENSIBLE) -> bool {
    // SAFETY: a format living through the call; no closest match asked for.
    unsafe {
        client.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, (format as *const WAVEFORMATEXTENSIBLE).cast(), None)
    }
    .is_ok()
}

/// Windows' devices.
pub(crate) struct WasapiDevices;

impl PlatformAudioDevices for WasapiDevices {
    fn output_devices(&self) -> Vec<AudioDeviceInfo> {
        with_com(|| {
            let Ok(enumerator) = enumerator() else { return Vec::new() };
            let default = default_id(&enumerator);
            // SAFETY: plain COM calls on the collection the enumerator gives.
            unsafe {
                let Ok(all) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return Vec::new() };
                let count = all.GetCount().unwrap_or(0);
                (0..count).filter_map(|i| all.Item(i).ok()).filter_map(|d| device_of(&d, default.as_deref())).collect()
            }
        })
    }

    fn watch(&self, changed: AudioDevicesChanged) -> Option<Box<dyn AudioDevicesWatch>> {
        let (tx, rx) = mpsc::channel::<()>();
        let (registered_tx, registered_rx) = mpsc::channel::<bool>();
        let stop = Arc::new(AtomicBool::new(false));
        let (wake, ending) = (tx.clone(), Arc::clone(&stop));
        let thread = std::thread::Builder::new()
            .name("kompoz-audio-devices".into())
            .spawn(move || {
                with_com(|| {
                    let Ok(enumerator) = enumerator() else {
                        let _ = registered_tx.send(false);
                        return;
                    };
                    let client: IMMNotificationClient = Client { tx: Mutex::new(tx) }.into();
                    // SAFETY: the client lives until unregistered below.
                    let ok = unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }.is_ok();
                    let _ = registered_tx.send(ok);
                    if !ok {
                        return;
                    }
                    // (each notification, a burst read once, until the watch is dropped)
                    while rx.recv().is_ok() && !ending.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                        while rx.try_recv().is_ok() {}
                        if ending.load(Ordering::Relaxed) {
                            break;
                        }
                        changed();
                    }
                    // SAFETY: the client registered above.
                    let _ = unsafe { enumerator.UnregisterEndpointNotificationCallback(&client) };
                })
            })
            .ok()?;
        if !registered_rx.recv().unwrap_or(false) {
            let _ = thread.join();
            return None;
        }
        Some(Box::new(WasapiWatch { stop, wake, thread: Some(thread) }))
    }

    fn supports(&self, feature: AudioOutputFeature) -> bool {
        // (every feature but a picker: exclusive mode runs an endpoint at the stream's rate and bit depth,
        // bit-perfect)
        feature != AudioOutputFeature::OutputPicker
    }

    fn supported_mixer_attributes(&self, device: &AudioDeviceInfo) -> Vec<AudioMixerAttributes> {
        // (shared mode plays at the endpoint's mix format: only exclusive mode runs it at another rate, bit-perfect)
        with_com(|| {
            let Some(endpoint) = enumerator().ok().and_then(|e| endpoint(&e, &device.address())) else {
                return Vec::new();
            };
            // SAFETY: a client activated for the endpoint, asked about formats.
            let Ok(client) = (unsafe { endpoint.Activate::<IAudioClient>(CLSCTX_ALL, None) }) else {
                return Vec::new();
            };
            let mut out = Vec::new();
            for rate in RATES {
                for encoding in [
                    AudioFormat::ENCODING_PCM_16BIT,
                    AudioFormat::ENCODING_PCM_24BIT_PACKED,
                    AudioFormat::ENCODING_PCM_32BIT,
                ] {
                    let plays = exclusive_formats(encoding).iter().any(|&(bits, container, float, _)| {
                        plays_exclusively(&client, &extensible(rate, 2, bits, container, float))
                    });
                    if plays {
                        let format = crate::AudioFormatBuilder()
                            .set_sample_rate(rate as i32)
                            .set_channel_mask(AudioFormat::CHANNEL_OUT_STEREO)
                            .set_encoding(encoding)
                            .build();
                        out.push(
                            crate::AudioMixerAttributesBuilder(format)
                                .set_mixer_behavior(AudioMixerAttributes::MIXER_BEHAVIOR_BIT_PERFECT)
                                .build(),
                        );
                    }
                }
            }
            out
        })
    }
}

/// The watch's thread, ended (its client unregistered) as it is dropped.
struct WasapiWatch {
    stop: Arc<AtomicBool>,
    wake: mpsc::Sender<()>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl AudioDevicesWatch for WasapiWatch {}

impl Drop for WasapiWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.wake.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The endpoints' notifications, each told to the watch's thread.
#[implement(IMMNotificationClient)]
struct Client {
    tx: Mutex<mpsc::Sender<()>>,
}

impl Client {
    fn tell(&self) {
        let _ = self.tx.lock().unwrap_or_else(|e| e.into_inner()).send(());
    }
}

impl IMMNotificationClient_Impl for Client_Impl {
    fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> windows::core::Result<()> {
        self.tell();
        Ok(())
    }
    fn OnDeviceAdded(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        self.tell();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        self.tell();
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _id: &PCWSTR) -> windows::core::Result<()> {
        if flow == eRender && role == eConsole {
            self.tell();
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _id: &PCWSTR, _key: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_the_form_factor_and_the_bus() {
        assert_eq!(kind_of(1, "HDAUDIO"), AudioDeviceInfo::TYPE_BUILTIN_SPEAKER);
        assert_eq!(kind_of(3, "HDAUDIO"), AudioDeviceInfo::TYPE_WIRED_HEADPHONES);
        assert_eq!(kind_of(9, "HDAUDIO"), AudioDeviceInfo::TYPE_HDMI);
        assert_eq!(kind_of(1, "USB"), AudioDeviceInfo::TYPE_USB_DEVICE);
        assert_eq!(kind_of(5, "USB"), AudioDeviceInfo::TYPE_USB_HEADSET);
        assert_eq!(kind_of(3, "BTHENUM"), AudioDeviceInfo::TYPE_BLUETOOTH_A2DP);
        assert_eq!(kind_of(5, "BTHENUM"), AudioDeviceInfo::TYPE_BLUETOOTH_SCO);
        assert_eq!(kind_of(10, "SWD"), AudioDeviceInfo::TYPE_UNKNOWN);
    }
}
