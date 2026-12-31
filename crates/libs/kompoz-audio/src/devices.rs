//! (stage 21) The sound output devices, as Android's `AudioManager` has them, on every platform: the outputs listed
//! ([`AudioManager::get_devices`]: each one's name, kind, address, rates, channels and encodings — an
//! [`AudioDeviceInfo`]), the one a sound plays to now ([`AudioManager::get_audio_devices_for_attributes`]), their
//! changes as they come and go and as the default one changes ([`AudioDeviceCallback`]:
//! headphones plugged in, a Bluetooth speaker connected, a USB DAC taken out), a track or a player sent to one of
//! them ([`AudioTrack::set_preferred_device`](crate::AudioTrack::set_preferred_device); the media player's
//! `setPreferredAudioDevice`, Media3's name), and how the device plays what it is given
//! ([`AudioManager::set_preferred_mixer_attributes`]: at the stream's own rate and bit depth, not resampled, and
//! bit-perfect where the platform allows it, Android 14's `AudioMixerAttributes`). What a platform has of these is
//! [`AudioManager::supports`] ([`AudioOutputFeature`]).
//!
//! ```text
//! val audio = LocalAudioManager.current
//! val outputs = audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
//! audio.registerAudioDeviceCallback(object : AudioDeviceCallback() {
//!     override fun onAudioDevicesAdded(addedDevices: Array<AudioDeviceInfo>) { … }
//! })
//! player.setPreferredAudioDevice(outputs.first { it.type == AudioDeviceInfo.TYPE_USB_DEVICE })
//! ```
//!
//! What a platform does is its [`PlatformAudioDevices`] (the process's: [`set_audio_devices_backend`]), this
//! library's own, set by its installer as the platform starts:
//!
//! | Platform | Devices, changes | A device chosen | Not resampled, bit depth, bit-perfect |
//! |---|---|---|---|
//! | Linux | PulseAudio's sinks (PipeWire's pulse server's too), the server's default sink, its subscription's events | the sink a stream connects to | PipeWire: the stream's rate asked of the graph (`node.rate`), switched to where `default.clock.allowed-rates` has it; floats to the server (PipeWire mixes in floats); no exclusive mode, no bit-perfect |
//! | Windows | the render endpoints (`IMMDeviceEnumerator`), `IMMNotificationClient`'s events | the endpoint a WASAPI stream is made on | exclusive mode (the stream's rate and bit depth, the endpoint the app's alone): bit-perfect; shared mode resamples to the endpoint's mix format |
//! | macOS | Core Audio's output devices, its property listeners (the devices, the default output) | the HAL output unit's current device | the device's nominal rate set to the stream's; hog mode (the device the app's alone) and its physical format set to the stream's bit depth: bit-perfect |
//! | Android | `AudioManager.getDevices`, its `AudioDeviceCallback` | AAudio's `setDeviceId` (ExoPlayer's `setPreferredAudioDevice`) | AAudio at the stream's rate and encoding (float, 24 and 32-bit from Android 12); Android 14's `setPreferredMixerAttributes`: the mixer at that rate, bit-perfect to USB devices |
//! | web | `enumerateDevices`' `audiooutput`s (named once the page may: a microphone allowed, or `selectAudioOutput`), `devicechange` | `AudioContext.setSinkId`, a media element's `setSinkId` (where the browser has them) | none: the browser resamples to its context |
//! | headless | none | | |

use crate::{AudioAttributes, AudioFormat};
use kompoz_runtime::{KompozitionLocal, MutableState, RememberObserver, State, kompozable, mutable_state_of};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---- A device ----

/// A sound device (Android's `android.media.AudioDeviceInfo`): an output here — the speakers, headphones, a
/// Bluetooth speaker, a USB DAC, an HDMI screen —, its name as the system shows it, its kind
/// ([`type`](Self::type): `TYPE_*`), its address (the platform's name of it: what a track or a player is sent to),
/// and what it takes: its sample rates, channel counts and encodings (empty: any, converted by the system). Two are
/// the same device when their [`id`](Self::id)s are (Android's `equals`).
#[derive(Clone, Debug)]
pub struct AudioDeviceInfo {
    id: i32,
    product_name: String,
    kind: i32,
    address: String,
    sink: bool,
    sample_rates: Vec<i32>,
    channel_counts: Vec<i32>,
    encodings: Vec<i32>,
    default: bool,
}

impl PartialEq for AudioDeviceInfo {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for AudioDeviceInfo {}

/// (Kotlin's `toString()`: Android's is the object's; KompozR's says which device it is)
impl kompoz_runtime::kt::KtToString for AudioDeviceInfo {
    fn kt_write(&self, out: &mut String) {
        use std::fmt::Write;
        let _ = write!(out, "AudioDeviceInfo(id={}, productName={}, type={})", self.id, self.product_name, self.kind);
    }
}

impl std::hash::Hash for AudioDeviceInfo {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

/// The ids given to the desktops' devices, by address: the same device keeps its id for the process's life.
static IDS: Mutex<Option<HashMap<String, i32>>> = Mutex::new(None);

/// The process's id of the device at `address` (from 1, in the order they are first seen).
fn id_of(address: &str) -> i32 {
    let mut ids = lock(&IDS);
    let ids = ids.get_or_insert_with(HashMap::new);
    let next = ids.len() as i32 + 1;
    *ids.entry(address.to_string()).or_insert(next)
}

impl AudioDeviceInfo {
    pub const TYPE_UNKNOWN: i32 = 0;
    /// A phone's earpiece.
    pub const TYPE_BUILTIN_EARPIECE: i32 = 1;
    /// The device's own speakers.
    pub const TYPE_BUILTIN_SPEAKER: i32 = 2;
    /// A wired headset (headphones and a microphone).
    pub const TYPE_WIRED_HEADSET: i32 = 3;
    /// Wired headphones.
    pub const TYPE_WIRED_HEADPHONES: i32 = 4;
    /// An analog line out.
    pub const TYPE_LINE_ANALOG: i32 = 5;
    /// A digital line out (S/PDIF).
    pub const TYPE_LINE_DIGITAL: i32 = 6;
    /// A Bluetooth device for calls (SCO).
    pub const TYPE_BLUETOOTH_SCO: i32 = 7;
    /// A Bluetooth device for media (A2DP: headphones, a speaker).
    pub const TYPE_BLUETOOTH_A2DP: i32 = 8;
    /// An HDMI output (a screen's speakers).
    pub const TYPE_HDMI: i32 = 9;
    pub const TYPE_HDMI_ARC: i32 = 10;
    /// A USB audio device (a USB DAC, a USB sound card).
    pub const TYPE_USB_DEVICE: i32 = 11;
    pub const TYPE_USB_ACCESSORY: i32 = 12;
    pub const TYPE_DOCK: i32 = 13;
    pub const TYPE_FM: i32 = 14;
    pub const TYPE_BUILTIN_MIC: i32 = 15;
    pub const TYPE_TELEPHONY: i32 = 18;
    pub const TYPE_AUX_LINE: i32 = 19;
    /// A device over the network (AirPlay, a network sink).
    pub const TYPE_IP: i32 = 20;
    pub const TYPE_BUS: i32 = 21;
    /// A USB headset.
    pub const TYPE_USB_HEADSET: i32 = 22;
    pub const TYPE_HEARING_AID: i32 = 23;
    pub const TYPE_BUILTIN_SPEAKER_SAFE: i32 = 24;
    /// The system's own capture of what it plays (a monitor, a virtual device).
    pub const TYPE_REMOTE_SUBMIX: i32 = 25;
    /// A Bluetooth LE Audio headset.
    pub const TYPE_BLE_HEADSET: i32 = 26;
    /// A Bluetooth LE Audio speaker.
    pub const TYPE_BLE_SPEAKER: i32 = 27;
    pub const TYPE_HDMI_EARC: i32 = 29;
    pub const TYPE_BLE_BROADCAST: i32 = 30;
    pub const TYPE_DOCK_ANALOG: i32 = 31;

    /// An output at `address` (the platform's name of it) called `product_name`, of `type` (`TYPE_*`): what a
    /// backend lists (its id the process's for that address; Android's own: [`with_id`](Self::with_id)).
    pub fn output(address: &str, product_name: &str, r#type: i32) -> AudioDeviceInfo {
        AudioDeviceInfo {
            id: id_of(address),
            product_name: product_name.to_string(),
            kind: r#type,
            address: address.to_string(),
            sink: true,
            sample_rates: Vec::new(),
            channel_counts: Vec::new(),
            encodings: Vec::new(),
            default: false,
        }
    }

    /// It with the platform's own id (Android's `getId()`).
    pub fn with_id(mut self, id: i32) -> AudioDeviceInfo {
        self.id = id;
        self
    }

    /// It with the rates it takes (Hz).
    pub fn with_sample_rates(mut self, sample_rates: Vec<i32>) -> AudioDeviceInfo {
        self.sample_rates = sample_rates;
        self
    }

    /// It with the channel counts it takes.
    pub fn with_channel_counts(mut self, channel_counts: Vec<i32>) -> AudioDeviceInfo {
        self.channel_counts = channel_counts;
        self
    }

    /// It with the encodings it takes (`AudioFormat.ENCODING_*`).
    pub fn with_encodings(mut self, encodings: Vec<i32>) -> AudioDeviceInfo {
        self.encodings = encodings;
        self
    }

    /// It as the system's default output (or not).
    pub fn with_default(mut self, default: bool) -> AudioDeviceInfo {
        self.default = default;
        self
    }

    /// What tells it from the others while the process runs (Android's, the platform's own there; the process's
    /// elsewhere, the same for the same device).
    pub fn id(&self) -> i32 {
        self.id
    }

    /// Its name as the system shows it ("Built-in Audio Analog Stereo", "WH-1000XM4", "Speakers (USB DAC)").
    pub fn product_name(&self) -> String {
        self.product_name.clone()
    }

    /// What kind of device it is (`TYPE_*`).
    pub fn r#type(&self) -> i32 {
        self.kind
    }

    /// The platform's name of it: PulseAudio's sink name, Windows' endpoint id, Core Audio's device UID, the web's
    /// device id; Android's address (a Bluetooth device's MAC, empty for most).
    pub fn address(&self) -> String {
        self.address.clone()
    }

    /// Whether sound can be played to it (every device listed here: outputs).
    pub fn is_sink(&self) -> bool {
        self.sink
    }

    /// Whether sound can be recorded from it (none listed here).
    pub fn is_source(&self) -> bool {
        !self.sink
    }

    /// The sample rates it takes, Hz (empty: any, the system converting).
    pub fn sample_rates(&self) -> Vec<i32> {
        self.sample_rates.clone()
    }

    /// The channel counts it takes (empty: any).
    pub fn channel_counts(&self) -> Vec<i32> {
        self.channel_counts.clone()
    }

    /// The encodings it takes (`AudioFormat.ENCODING_*`; empty: any).
    pub fn encodings(&self) -> Vec<i32> {
        self.encodings.clone()
    }

    /// (KompozR's) Whether it is the system's default output now (what a sound with no device chosen plays to):
    /// the desktop's default sink or endpoint; Android's media route.
    pub fn is_default(&self) -> bool {
        self.default
    }

    /// (KompozR's) The platform's name of where to open an output on it
    /// ([`OutputConfig::device`](crate::device::OutputConfig::device)): its address, or (Android, whose addresses are
    /// mostly empty) its id.
    pub fn output_address(&self) -> String {
        if cfg!(target_os = "android") || self.address.is_empty() { self.id.to_string() } else { self.address.clone() }
    }
}

// ---- What a platform can do ----

/// What a platform's sound output can do ([`AudioManager::supports`]): what an app shows its settings by.
///
/// Kotlin: `AudioOutputFeature`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AudioOutputFeature {
    /// The outputs listed ([`AudioManager::get_devices`]).
    DeviceList,
    /// A track or a player sent to one of them ([`AudioTrack::set_preferred_device`](crate::AudioTrack::set_preferred_device)).
    DeviceSelection,
    /// Their changes told ([`AudioDeviceCallback`]): added, removed, the default changed.
    DeviceChanges,
    /// The device run at the stream's own rate (not resampled): a mixer attributes' rate
    /// ([`AudioManager::set_preferred_mixer_attributes`]).
    NativeSampleRate,
    /// 24 and 32-bit samples given to the device as they are (a mixer attributes' encoding).
    HighBitDepth,
    /// The device the app's alone while it plays (WASAPI's exclusive mode, Core Audio's hog mode, AAudio's exclusive
    /// sharing).
    ExclusiveMode,
    /// The samples played as they are, unchanged by any mixer
    /// ([`AudioMixerAttributes::MIXER_BEHAVIOR_BIT_PERFECT`]).
    BitPerfect,
    /// The platform's own output picker shown to the app's user ([`AudioManager::select_audio_output`]: the web's
    /// `selectAudioOutput`, where the browser has it).
    OutputPicker,
}

// ---- The mixer's attributes ----

/// How a device plays the sound of a usage (Android 14's `android.media.AudioMixerAttributes`): the format its
/// mixer runs at — its rate and encoding: a stream at that rate isn't resampled — and its behaviour
/// ([`MIXER_BEHAVIOR_BIT_PERFECT`](Self::MIXER_BEHAVIOR_BIT_PERFECT): nothing but the app's stream, unchanged).
/// Set with [`AudioManager::set_preferred_mixer_attributes`]. KompozR's: a format of
/// [`SAMPLE_RATE_UNSPECIFIED`](AudioFormat::SAMPLE_RATE_UNSPECIFIED) asks for each stream's own rate (a player's:
/// each file's), and of [`ENCODING_INVALID`](AudioFormat::ENCODING_INVALID) each stream's own encoding.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AudioMixerAttributes {
    format: AudioFormat,
    mixer_behavior: i32,
}

impl AudioMixerAttributes {
    /// The device mixes the app's sound with the others' (at the format's rate).
    pub const MIXER_BEHAVIOR_DEFAULT: i32 = 0;
    /// The device plays the app's stream alone, as it is: no other sound, no volume, no resampling.
    pub const MIXER_BEHAVIOR_BIT_PERFECT: i32 = 1;

    /// The mixer's format.
    pub fn format(&self) -> AudioFormat {
        self.format
    }

    /// Its behaviour (`MIXER_BEHAVIOR_*`).
    pub fn mixer_behavior(&self) -> i32 {
        self.mixer_behavior
    }

    /// Whether it is bit-perfect.
    pub fn is_bit_perfect(&self) -> bool {
        self.mixer_behavior == AudioMixerAttributes::MIXER_BEHAVIOR_BIT_PERFECT
    }
}

/// Builds an [`AudioMixerAttributes`] (Android's `AudioMixerAttributes.Builder`).
///
/// Kotlin: `AudioMixerAttributes.Builder`
#[derive(Clone, Copy, Debug)]
pub struct AudioMixerAttributesBuilder {
    attributes: AudioMixerAttributes,
}

/// A builder of `format`, mixing by default (Kotlin's `AudioMixerAttributes.Builder(format)`).
///
/// Kotlin: `AudioMixerAttributes.Builder(format: AudioFormat)`
pub fn AudioMixerAttributesBuilder(format: AudioFormat) -> AudioMixerAttributesBuilder {
    AudioMixerAttributesBuilder::new(format)
}

impl AudioMixerAttributesBuilder {
    pub fn new(format: AudioFormat) -> AudioMixerAttributesBuilder {
        AudioMixerAttributesBuilder {
            attributes: AudioMixerAttributes { format, mixer_behavior: AudioMixerAttributes::MIXER_BEHAVIOR_DEFAULT },
        }
    }

    /// The behaviour (`AudioMixerAttributes.MIXER_BEHAVIOR_*`).
    pub fn set_mixer_behavior(mut self, mixer_behavior: i32) -> AudioMixerAttributesBuilder {
        self.attributes.mixer_behavior = mixer_behavior;
        self
    }

    pub fn build(self) -> AudioMixerAttributes {
        self.attributes
    }
}

// ---- The changes ----

/// What changed among the outputs at once: the devices added and removed, and the default one where it changed
/// (`Some(None)`: there is none now).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioDeviceChanges {
    pub added: Vec<AudioDeviceInfo>,
    pub removed: Vec<AudioDeviceInfo>,
    pub default_changed: Option<Option<AudioDeviceInfo>>,
}

impl AudioDeviceChanges {
    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.default_changed.is_none()
    }
}

/// What changed from `before` to `after` (two lists of the outputs).
pub fn audio_device_changes(before: &[AudioDeviceInfo], after: &[AudioDeviceInfo]) -> AudioDeviceChanges {
    let added = after.iter().filter(|d| !before.contains(d)).cloned().collect();
    let removed = before.iter().filter(|d| !after.contains(d)).cloned().collect();
    let default_of = |list: &[AudioDeviceInfo]| list.iter().find(|d| d.default).cloned();
    let (was, now) = (default_of(before), default_of(after));
    let default_changed = (was.as_ref().map(|d| d.id) != now.as_ref().map(|d| d.id)).then_some(now);
    AudioDeviceChanges { added, removed, default_changed }
}

// ---- The platform's ----

/// What a backend calls as its devices change (from any thread): the list is read again, what changed told.
pub type AudioDevicesChanged = Arc<dyn Fn() + Send + Sync>;

/// A backend's watch of its devices: dropped, it stops.
pub trait AudioDevicesWatch: Send {}

/// A platform's sound devices (this library's backends; a test's [`FakeAudioDevices`]).
pub trait PlatformAudioDevices: Send + Sync {
    /// The outputs now, the default one marked ([`AudioDeviceInfo::is_default`]).
    fn output_devices(&self) -> Vec<AudioDeviceInfo>;
    /// `changed` called whenever the outputs or the default one change, until what this returns is dropped; none
    /// where the platform tells no changes.
    fn watch(&self, changed: AudioDevicesChanged) -> Option<Box<dyn AudioDevicesWatch>>;
    /// Whether the platform can do `feature`.
    fn supports(&self, feature: AudioOutputFeature) -> bool;
    /// The mixer attributes `device` can be set to (Android's own list; elsewhere those of its rates and encodings
    /// the platform can play to it unresampled).
    fn supported_mixer_attributes(&self, device: &AudioDeviceInfo) -> Vec<AudioMixerAttributes> {
        default_mixer_attributes(self, device)
    }
    /// The platform told of the app's preference for `device` (`None`: cleared), as Android's own
    /// `setPreferredMixerAttributes`; whether it took it. KompozR's outputs follow the preference as they open.
    fn set_preferred_mixer_attributes(
        &self,
        usage: i32,
        device: &AudioDeviceInfo,
        mixer_attributes: Option<&AudioMixerAttributes>,
    ) -> bool {
        let _ = (usage, device, mixer_attributes);
        true
    }
    /// The platform's own output picker shown (the device chosen is listed as the list is read again); whether the
    /// platform has one.
    fn select_audio_output(&self) -> bool {
        false
    }
    /// The devices a sound of `usage` plays to now (Android's routing; elsewhere the default output).
    fn devices_for_usage(&self, usage: i32) -> Vec<AudioDeviceInfo> {
        let _ = usage;
        self.output_devices().into_iter().filter(|d| d.default).collect()
    }
}

/// The mixer attributes of a device's rates and encodings (each rate with each encoding the platform can give it as
/// it is; mixing, and bit-perfect where the platform has it).
fn default_mixer_attributes<P: PlatformAudioDevices + ?Sized>(
    platform: &P,
    device: &AudioDeviceInfo,
) -> Vec<AudioMixerAttributes> {
    if !platform.supports(AudioOutputFeature::NativeSampleRate) {
        return Vec::new();
    }
    let encodings: Vec<i32> = if platform.supports(AudioOutputFeature::HighBitDepth) && !device.encodings.is_empty() {
        device.encodings.clone()
    } else {
        vec![AudioFormat::ENCODING_PCM_FLOAT]
    };
    let channels = device.channel_counts.iter().copied().max().unwrap_or(2).clamp(1, 2);
    let mask = if channels == 1 { AudioFormat::CHANNEL_OUT_MONO } else { AudioFormat::CHANNEL_OUT_STEREO };
    let mut behaviors = vec![AudioMixerAttributes::MIXER_BEHAVIOR_DEFAULT];
    if platform.supports(AudioOutputFeature::BitPerfect) {
        behaviors.push(AudioMixerAttributes::MIXER_BEHAVIOR_BIT_PERFECT);
    }
    let mut out = Vec::new();
    for &rate in &device.sample_rates {
        for &encoding in &encodings {
            let format =
                crate::AudioFormatBuilder().set_sample_rate(rate).set_channel_mask(mask).set_encoding(encoding).build();
            for &b in &behaviors {
                out.push(AudioMixerAttributesBuilder(format).set_mixer_behavior(b).build());
            }
        }
    }
    out
}

/// The process's devices in place of the platform's (a test's), else the platform's.
static BACKEND: Mutex<Option<Arc<dyn PlatformAudioDevices>>> = Mutex::new(None);
static PLATFORM: Mutex<Option<Arc<dyn PlatformAudioDevices>>> = Mutex::new(None);

/// The process's devices: `backend` (a test's), none: the platform's again.
pub fn set_audio_devices_backend(backend: Option<Arc<dyn PlatformAudioDevices>>) {
    *lock(&BACKEND) = backend;
    // (the listeners' watch follows: the new backend's)
    rewatch();
}

/// The platform's own (this library's installer, as the platform starts).
pub(crate) fn set_platform_audio_devices(backend: Option<Arc<dyn PlatformAudioDevices>>) {
    *lock(&PLATFORM) = backend;
    rewatch();
}

/// The process's devices: a test's, else the platform's; none where there are none (the headless platform, a
/// platform not started).
pub fn audio_devices_backend() -> Option<Arc<dyn PlatformAudioDevices>> {
    lock(&BACKEND).clone().or_else(|| lock(&PLATFORM).clone())
}

// ---- The preferences ----

/// The app's mixer preferences: (usage, the device's output address) → attributes.
static PREFERRED: Mutex<Vec<(i32, String, AudioMixerAttributes)>> = Mutex::new(Vec::new());

/// The app's mixer attributes for a sound of `usage` on the device at `address` (an output's: its address, or the
/// default device's).
pub(crate) fn preferred_mixer_for(usage: i32, address: &str) -> Option<AudioMixerAttributes> {
    lock(&PREFERRED).iter().find(|(u, a, _)| *u == usage && a == address).map(|p| p.2)
}

/// The output address of the default device now, where the platform lists devices.
pub(crate) fn default_output_address() -> Option<String> {
    let backend = audio_devices_backend()?;
    backend.output_devices().into_iter().find(|d| d.default).map(|d| d.output_address())
}

// ---- Listening ----

type Listener = Arc<dyn Fn(&AudioDeviceChanges) + Send + Sync>;

#[derive(Default)]
struct Watching {
    listeners: Vec<(u64, Listener)>,
    platform: Option<Box<dyn AudioDevicesWatch>>,
    /// The outputs as last read (what a change is told against).
    last: Vec<AudioDeviceInfo>,
}

static WATCHING: Mutex<Option<Watching>> = Mutex::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

/// The backend told a change: the outputs read again, what changed told to each listener.
fn platform_changed() {
    let Some(backend) = audio_devices_backend() else { return };
    let now = backend.output_devices();
    let (changes, listeners) = {
        let mut w = lock(&WATCHING);
        let Some(w) = w.as_mut() else { return };
        let changes = audio_device_changes(&w.last, &now);
        w.last = now;
        (changes, w.listeners.iter().map(|(_, l)| l.clone()).collect::<Vec<_>>())
    };
    if changes.is_empty() {
        return;
    }
    for l in listeners {
        l(&changes);
    }
}

/// The listeners' watch made again on the backend now (it changed).
fn rewatch() {
    let old = {
        let mut w = lock(&WATCHING);
        match w.as_mut() {
            Some(w) if !w.listeners.is_empty() => w.platform.take(),
            _ => return,
        }
    };
    drop(old);
    start_watch();
}

fn start_watch() {
    let Some(backend) = audio_devices_backend() else { return };
    let last = backend.output_devices();
    let platform = backend.watch(Arc::new(platform_changed));
    let mut w = lock(&WATCHING);
    if let Some(watching) = w.as_mut() {
        watching.last = last;
        watching.platform = platform;
    }
}

/// A listener of the outputs' changes ([`listen_audio_devices`]); dropped, it stops listening (the platform's watch
/// stops with the last).
pub struct AudioDevicesListener(u64);

impl Drop for AudioDevicesListener {
    fn drop(&mut self) {
        let platform = {
            let mut w = lock(&WATCHING);
            let Some(watching) = w.as_mut() else { return };
            watching.listeners.retain(|(id, _)| *id != self.0);
            if watching.listeners.is_empty() { w.take().and_then(|w| w.platform) } else { None }
        };
        drop(platform); // (outside the lock: a platform's watch may wait for its thread)
    }
}

impl fmt::Debug for AudioDevicesListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "AudioDevicesListener({})", self.0)
    }
}

/// `listener` told the outputs' changes, from the platform's thread, until what this returns is dropped (what
/// [`AudioManager::register_audio_device_callback`] and the composables are made of; a thread of the app's own
/// listens with it).
pub fn listen_audio_devices(listener: impl Fn(&AudioDeviceChanges) + Send + Sync + 'static) -> AudioDevicesListener {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let start = {
        let mut w = lock(&WATCHING);
        let watching = w.get_or_insert_with(Watching::default);
        watching.listeners.push((id, Arc::new(listener)));
        watching.listeners.len() == 1 && watching.platform.is_none()
    };
    if start {
        start_watch();
    }
    AudioDevicesListener(id)
}

// ---- The callback ----

/// What an [`AudioDeviceCallback`] does (Kotlin's open methods of the abstract class `AudioDeviceCallback`, a
/// subclass's overrides): each runs on the UI thread as the outputs change. The Kotlin syntax's
/// `object : AudioDeviceCallback() { override fun onAudioDevicesAdded(addedDevices: Array<AudioDeviceInfo>) { … } }`
/// is an [`AudioDeviceCallback`] of an implementation of it.
///
/// Kotlin: `abstract class AudioDeviceCallback()`
pub trait AudioDeviceCallbackImpl: kompoz_runtime::kt::KtClassOf + 'static {
    /// Outputs came (headphones plugged in, a Bluetooth speaker connected, a USB DAC); as the callback is
    /// registered, every output there is (Android's first call).
    fn on_audio_devices_added(&self, added_devices: Vec<AudioDeviceInfo>) {
        let _ = added_devices;
    }
    /// Outputs went.
    fn on_audio_devices_removed(&self, removed_devices: Vec<AudioDeviceInfo>) {
        let _ = removed_devices;
    }
    /// (KompozR's) The system's default output changed (the user chose another in the desktop's settings, or the
    /// system moved to the headphones plugged in): what a sound with no device chosen plays to now; none where
    /// there is no output.
    fn on_default_audio_device_changed(&self, device: Option<AudioDeviceInfo>) {
        let _ = device;
    }
}

/// A callback of the outputs' changes (Android's `android.media.AudioDeviceCallback`), registered with
/// [`AudioManager::register_audio_device_callback`]. A clone is the same callback (Kotlin's reference: what
/// [`unregister_audio_device_callback`](AudioManager::unregister_audio_device_callback) is given).
#[derive(Clone)]
pub struct AudioDeviceCallback(Rc<dyn AudioDeviceCallbackImpl>);

impl AudioDeviceCallback {
    /// A callback doing what `imp` does.
    pub fn new(imp: impl AudioDeviceCallbackImpl) -> AudioDeviceCallback {
        AudioDeviceCallback(Rc::new(imp))
    }

    fn same(&self, other: &AudioDeviceCallback) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    fn deliver(&self, changes: &AudioDeviceChanges) {
        if !changes.removed.is_empty() {
            self.0.on_audio_devices_removed(changes.removed.clone());
        }
        if !changes.added.is_empty() {
            self.0.on_audio_devices_added(changes.added.clone());
        }
        if let Some(device) = &changes.default_changed {
            self.0.on_default_audio_device_changed(device.clone());
        }
    }
}

impl PartialEq for AudioDeviceCallback {
    /// The same callback (Kotlin's `==` of an object that doesn't override `equals`: its identity).
    fn eq(&self, other: &Self) -> bool {
        self.same(other)
    }
}

impl fmt::Debug for AudioDeviceCallback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AudioDeviceCallback")
    }
}

/// A callback registered on this thread: its listener and the coroutine carrying the changes to it.
struct Registered {
    callback: AudioDeviceCallback,
    _listener: AudioDevicesListener,
    job: kompoz_coroutines::Job,
}

kompoz_runtime::tls::thread_local! {
    static REGISTERED: RefCell<Vec<Registered>> = const { RefCell::new(Vec::new()) };
}

// ---- The handle ----

/// The device's sound outputs ([`LocalAudioManager`]'s; Android's `AudioManager`, its devices' part): over the
/// process's backend ([`audio_devices_backend`]), or one given ([`with_backend`](Self::with_backend)).
#[derive(Clone, Default)]
pub struct AudioManager {
    backend: Option<Arc<dyn PlatformAudioDevices>>,
}

impl PartialEq for AudioManager {
    fn eq(&self, other: &Self) -> bool {
        match (&self.backend, &other.backend) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl fmt::Debug for AudioManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AudioManager")
    }
}

impl AudioManager {
    /// [`get_devices`](Self::get_devices)' flag: the inputs (none here: this library plays).
    pub const GET_DEVICES_INPUTS: i32 = 1;
    /// The outputs.
    pub const GET_DEVICES_OUTPUTS: i32 = 2;
    /// Both.
    pub const GET_DEVICES_ALL: i32 = 3;

    /// A manager of `backend`'s devices (a test's), not the process's.
    pub fn with_backend(backend: Arc<dyn PlatformAudioDevices>) -> AudioManager {
        AudioManager { backend: Some(backend) }
    }

    fn backend(&self) -> Option<Arc<dyn PlatformAudioDevices>> {
        self.backend.clone().or_else(audio_devices_backend)
    }

    /// The devices of `flags` ([`GET_DEVICES_OUTPUTS`](Self::GET_DEVICES_OUTPUTS)…): the outputs (inputs aren't
    /// listed), the default one first. Empty where the platform lists none
    /// ([`supports`](Self::supports)`(DeviceList)`).
    pub fn get_devices(&self, flags: i32) -> Vec<AudioDeviceInfo> {
        if flags & AudioManager::GET_DEVICES_OUTPUTS == 0 {
            return Vec::new();
        }
        let mut devices = self.backend().map(|b| b.output_devices()).unwrap_or_default();
        devices.sort_by_key(|d| !d.default);
        devices
    }

    /// The devices a sound of `attributes` plays to now (Android 13's): the default output on the desktops,
    /// Android's route of its usage.
    pub fn get_audio_devices_for_attributes(&self, attributes: AudioAttributes) -> Vec<AudioDeviceInfo> {
        self.backend().map(|b| b.devices_for_usage(attributes.usage())).unwrap_or_default()
    }

    /// (KompozR's) Whether the platform can do `feature` (what an app shows a device picker or a "bit-perfect"
    /// switch by).
    pub fn supports(&self, feature: AudioOutputFeature) -> bool {
        self.backend().is_some_and(|b| b.supports(feature))
    }

    /// (KompozR's) The platform's own output picker shown to the app's user (the web's `selectAudioOutput`, in a
    /// gesture's handler: a click's), the device chosen then listed — with its name — as the list changes; whether
    /// the platform has one ([`AudioOutputFeature::OutputPicker`]).
    pub fn select_audio_output(&self) -> bool {
        self.backend().is_some_and(|b| b.supports(AudioOutputFeature::OutputPicker) && b.select_audio_output())
    }

    /// `callback` told the outputs' changes on the UI thread (the one this is called on, a host's: Android's main
    /// looper, its `Handler` left out) until it is unregistered; first, as Android does, every output there is
    /// ([`on_audio_devices_added`](AudioDeviceCallbackImpl::on_audio_devices_added)). Registering it again does
    /// nothing. Off a host's thread nothing is told (the log says so: [`listen_audio_devices`] listens there).
    pub fn register_audio_device_callback(&self, callback: AudioDeviceCallback) {
        if REGISTERED.with(|r| r.borrow().iter().any(|reg| reg.callback.same(&callback))) {
            return;
        }
        let Some(dispatcher) = kompoz_coroutines::Dispatcher::try_main() else {
            kompoz_platform_sys::system::log(
                "kompoz: audio: registerAudioDeviceCallback off the UI thread: nothing will be told",
            );
            return;
        };
        let channel = kompoz_coroutines::Channel::<AudioDeviceChanges>::unlimited();
        let to = channel.clone();
        let listener = listen_audio_devices(move |changes| {
            let _ = to.try_send(changes.clone());
        });
        let first =
            AudioDeviceChanges { added: self.get_devices(AudioManager::GET_DEVICES_OUTPUTS), ..Default::default() };
        let c = callback.clone();
        let job = kompoz_coroutines::CoroutineScope::new(&dispatcher).launch(async move {
            if !first.is_empty() {
                c.deliver(&first);
            }
            while let Some(changes) = channel.receive().await {
                c.deliver(&changes);
            }
        });
        REGISTERED.with(|r| r.borrow_mut().push(Registered { callback, _listener: listener, job }));
    }

    /// `callback` told nothing more.
    pub fn unregister_audio_device_callback(&self, callback: AudioDeviceCallback) {
        let gone: Vec<Registered> = REGISTERED.with(|r| {
            let mut r = r.borrow_mut();
            let (gone, kept) = r.drain(..).partition(|reg| reg.callback.same(&callback));
            *r = kept;
            gone
        });
        for reg in gone {
            reg.job.cancel();
        }
    }

    /// The mixer attributes `device` can be set to ([`set_preferred_mixer_attributes`](Self::set_preferred_mixer_attributes)):
    /// its rates with the encodings the platform gives it as they are, mixing and (where the platform has it)
    /// bit-perfect; empty where it can't run at another rate (Android before 14; Windows' shared mode is the
    /// endpoint's own: there, only bit-perfect's exclusive mode).
    pub fn get_supported_mixer_attributes(&self, device: AudioDeviceInfo) -> Vec<AudioMixerAttributes> {
        self.backend().map(|b| b.supported_mixer_attributes(&device)).unwrap_or_default()
    }

    /// How `device` is to play the sound of `attributes` (only `USAGE_MEDIA`'s, as Android): its mixer at
    /// `mixer_attributes`' rate and encoding (not resampled), bit-perfect where they say so. Every output of that
    /// usage opened on that device after this follows it (a player's sound as its next item opens); whether it was
    /// taken (false for another usage, a platform that can't: [`supports`](Self::supports)).
    pub fn set_preferred_mixer_attributes(
        &self,
        attributes: AudioAttributes,
        device: AudioDeviceInfo,
        mixer_attributes: AudioMixerAttributes,
    ) -> bool {
        if attributes.usage() != AudioAttributes::USAGE_MEDIA {
            return false;
        }
        let Some(backend) = self.backend() else { return false };
        let feature = if mixer_attributes.is_bit_perfect() {
            AudioOutputFeature::BitPerfect
        } else {
            AudioOutputFeature::NativeSampleRate
        };
        if !backend.supports(feature)
            && !(feature == AudioOutputFeature::NativeSampleRate && backend.supports(AudioOutputFeature::BitPerfect))
        {
            return false;
        }
        if !backend.set_preferred_mixer_attributes(attributes.usage(), &device, Some(&mixer_attributes)) {
            return false;
        }
        let address = device.output_address();
        let mut p = lock(&PREFERRED);
        p.retain(|(u, a, _)| !(*u == attributes.usage() && *a == address));
        p.push((attributes.usage(), address, mixer_attributes));
        true
    }

    /// The mixer attributes set for `attributes` on `device`, if any.
    pub fn get_preferred_mixer_attributes(
        &self,
        attributes: AudioAttributes,
        device: AudioDeviceInfo,
    ) -> Option<AudioMixerAttributes> {
        preferred_mixer_for(attributes.usage(), &device.output_address())
    }

    /// The mixer attributes set for `attributes` on `device` cleared (the device mixes as the system does); whether
    /// there were any.
    pub fn clear_preferred_mixer_attributes(&self, attributes: AudioAttributes, device: AudioDeviceInfo) -> bool {
        let address = device.output_address();
        let had = {
            let mut p = lock(&PREFERRED);
            let before = p.len();
            p.retain(|(u, a, _)| !(*u == attributes.usage() && *a == address));
            p.len() != before
        };
        if had && let Some(backend) = self.backend() {
            backend.set_preferred_mixer_attributes(attributes.usage(), &device, None);
        }
        had
    }
}

/// The device's sound outputs.
pub static LocalAudioManager: KompozitionLocal<AudioManager> = KompozitionLocal::new_static(AudioManager::default);

/// Drops the listener as the composable leaves.
struct ComposedListener {
    listener: RefCell<Option<AudioDevicesListener>>,
}

impl RememberObserver for ComposedListener {
    fn on_forgotten(&self) {
        self.listener.borrow_mut().take();
    }
    fn on_abandoned(&self) {
        self.on_forgotten();
    }
}

/// The outputs as a state ([`AudioManager::get_devices`]' list, the default first), read again as they change,
/// while the caller is composed: what a device picker shows.
#[kompozable]
pub fn remember_audio_output_devices() -> State<Vec<AudioDeviceInfo>> {
    let manager = LocalAudioManager.current();
    let m = manager.clone();
    let devices: MutableState<Vec<AudioDeviceInfo>> =
        kompoz_runtime::remember(move || mutable_state_of(m.get_devices(AudioManager::GET_DEVICES_OUTPUTS)));
    let channel = kompoz_runtime::remember(kompoz_coroutines::Channel::<()>::unlimited);
    let to = channel.clone();
    kompoz_runtime::remember_observer(move || {
        let listener = listen_audio_devices(move |_| {
            let _ = to.try_send(());
        });
        ComposedListener { listener: RefCell::new(Some(listener)) }
    });
    let d = devices.clone();
    kompoz_coroutines::LaunchedEffect((), async move {
        while channel.receive().await.is_some() {
            d.set(manager.get_devices(AudioManager::GET_DEVICES_OUTPUTS));
        }
    });
    devices.into()
}

// ---- A test's devices ----

/// Outputs a test sets ([`set`](FakeAudioDevices::set)), each change told to the watch, with the features it says
/// ([`with_features`](FakeAudioDevices::with_features)); the mixer preferences it was told kept
/// ([`preferences`](FakeAudioDevices::preferences)).
#[derive(Default)]
pub struct FakeAudioDevices {
    devices: Mutex<Vec<AudioDeviceInfo>>,
    features: Mutex<Vec<AudioOutputFeature>>,
    watchers: Arc<Mutex<Vec<(u64, AudioDevicesChanged)>>>,
    preferences: Mutex<Vec<(i32, i32, Option<AudioMixerAttributes>)>>,
}

struct FakeWatch(u64, Arc<Mutex<Vec<(u64, AudioDevicesChanged)>>>);

impl AudioDevicesWatch for FakeWatch {}

impl Drop for FakeWatch {
    fn drop(&mut self) {
        lock(&self.1).retain(|(id, _)| *id != self.0);
    }
}

impl FakeAudioDevices {
    /// `devices` listed, every feature but the device list's, selection's and changes' off.
    pub fn new(devices: Vec<AudioDeviceInfo>) -> FakeAudioDevices {
        FakeAudioDevices {
            devices: Mutex::new(devices),
            features: Mutex::new(vec![
                AudioOutputFeature::DeviceList,
                AudioOutputFeature::DeviceSelection,
                AudioOutputFeature::DeviceChanges,
            ]),
            ..FakeAudioDevices::default()
        }
    }

    /// It with `features` (in place of the three it has).
    pub fn with_features(self, features: &[AudioOutputFeature]) -> FakeAudioDevices {
        *lock(&self.features) = features.to_vec();
        self
    }

    /// The outputs now, the watches told.
    pub fn set(&self, devices: Vec<AudioDeviceInfo>) {
        *lock(&self.devices) = devices;
        let watchers: Vec<AudioDevicesChanged> = lock(&self.watchers).iter().map(|(_, w)| w.clone()).collect();
        for w in watchers {
            w();
        }
    }

    /// How many watch it now.
    pub fn watching(&self) -> usize {
        lock(&self.watchers).len()
    }

    /// The preferences it was told, in order: (usage, the device's id, the attributes; none: cleared).
    pub fn preferences(&self) -> Vec<(i32, i32, Option<AudioMixerAttributes>)> {
        lock(&self.preferences).clone()
    }
}

static FAKE_WATCH: AtomicU64 = AtomicU64::new(1);

impl PlatformAudioDevices for FakeAudioDevices {
    fn output_devices(&self) -> Vec<AudioDeviceInfo> {
        lock(&self.devices).clone()
    }

    fn watch(&self, changed: AudioDevicesChanged) -> Option<Box<dyn AudioDevicesWatch>> {
        let id = FAKE_WATCH.fetch_add(1, Ordering::Relaxed);
        lock(&self.watchers).push((id, changed));
        Some(Box::new(FakeWatch(id, Arc::clone(&self.watchers))))
    }

    fn supports(&self, feature: AudioOutputFeature) -> bool {
        lock(&self.features).contains(&feature)
    }

    fn set_preferred_mixer_attributes(
        &self,
        usage: i32,
        device: &AudioDeviceInfo,
        mixer_attributes: Option<&AudioMixerAttributes>,
    ) -> bool {
        lock(&self.preferences).push((usage, device.id, mixer_attributes.copied()));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speakers() -> AudioDeviceInfo {
        AudioDeviceInfo::output("test.speakers", "Speakers", AudioDeviceInfo::TYPE_BUILTIN_SPEAKER)
            .with_sample_rates(vec![44_100, 48_000])
            .with_encodings(vec![AudioFormat::ENCODING_PCM_16BIT, AudioFormat::ENCODING_PCM_24BIT_PACKED])
    }

    fn dac() -> AudioDeviceInfo {
        AudioDeviceInfo::output("test.dac", "USB DAC", AudioDeviceInfo::TYPE_USB_DEVICE)
            .with_sample_rates(vec![44_100, 96_000])
    }

    #[test]
    fn a_device_keeps_its_id_and_is_equal_by_it() {
        let a = speakers();
        let b = speakers().with_default(true);
        assert_eq!(a.id(), b.id());
        assert_eq!(a, b);
        assert_ne!(a.id(), dac().id());
        assert!(a.is_sink() && !a.is_source());
        assert_eq!(a.r#type(), AudioDeviceInfo::TYPE_BUILTIN_SPEAKER);
        assert_eq!(a.output_address(), "test.speakers");
        assert_eq!(
            AudioDeviceInfo::output("", "x", 0).output_address(),
            AudioDeviceInfo::output("", "x", 0).id().to_string()
        );
    }

    #[test]
    fn changes_are_what_came_what_went_and_the_default() {
        let before = vec![speakers().with_default(true)];
        let after = vec![speakers(), dac().with_default(true)];
        let c = audio_device_changes(&before, &after);
        assert_eq!(c.added, vec![dac()]);
        assert!(c.removed.is_empty());
        assert_eq!(c.default_changed.flatten().map(|d| d.id()), Some(dac().id()));
        let c = audio_device_changes(&after, &before);
        assert_eq!(c.removed, vec![dac()]);
        assert_eq!(c.default_changed.flatten().map(|d| d.id()), Some(speakers().id()));
        assert!(audio_device_changes(&before, &before).is_empty());
        let c = audio_device_changes(&before, &[]);
        assert_eq!(c.default_changed, Some(None));
    }

    #[test]
    fn a_listener_hears_the_changes_until_dropped() {
        let fake = Arc::new(FakeAudioDevices::new(vec![speakers().with_default(true)]));
        set_audio_devices_backend(Some(fake.clone()));
        let heard = Arc::new(Mutex::new(Vec::new()));
        let h = heard.clone();
        let listener = listen_audio_devices(move |c| lock(&h).push(c.clone()));
        assert_eq!(fake.watching(), 1);
        fake.set(vec![speakers(), dac().with_default(true)]);
        fake.set(vec![speakers(), dac().with_default(true)]);
        assert_eq!(lock(&heard).len(), 1);
        assert_eq!(lock(&heard)[0].added, vec![dac()]);
        drop(listener);
        assert_eq!(fake.watching(), 0);
        fake.set(vec![]);
        assert_eq!(lock(&heard).len(), 1);
        let manager = AudioManager::default();
        assert!(manager.supports(AudioOutputFeature::DeviceSelection));
        assert!(!manager.supports(AudioOutputFeature::BitPerfect));
        set_audio_devices_backend(None);
    }

    #[test]
    fn the_default_is_listed_first_and_routes_the_media() {
        let fake = Arc::new(FakeAudioDevices::new(vec![speakers(), dac().with_default(true)]));
        let m = AudioManager::with_backend(fake.clone());
        let list = m.get_devices(AudioManager::GET_DEVICES_OUTPUTS);
        assert_eq!(list, vec![dac(), speakers()]);
        assert!(m.get_devices(AudioManager::GET_DEVICES_INPUTS).is_empty());
        assert_eq!(m.get_audio_devices_for_attributes(AudioAttributes::default()), vec![dac()]);
    }

    #[test]
    fn mixer_attributes_are_kept_for_media_where_the_platform_can() {
        let fake = Arc::new(FakeAudioDevices::new(vec![speakers()]));
        let m = AudioManager::with_backend(fake.clone());
        let media = crate::AudioAttributesBuilder().set_usage(AudioAttributes::USAGE_MEDIA).build();
        let format = crate::AudioFormatBuilder()
            .set_sample_rate(96_000)
            .set_encoding(AudioFormat::ENCODING_PCM_24BIT_PACKED)
            .build();
        let bit_perfect = AudioMixerAttributesBuilder(format)
            .set_mixer_behavior(AudioMixerAttributes::MIXER_BEHAVIOR_BIT_PERFECT)
            .build();
        // (a platform without it: not taken)
        assert!(!m.set_preferred_mixer_attributes(media, dac(), bit_perfect));
        assert!(m.get_supported_mixer_attributes(speakers()).is_empty());
        let fake = Arc::new(FakeAudioDevices::new(vec![speakers()]).with_features(&[
            AudioOutputFeature::NativeSampleRate,
            AudioOutputFeature::HighBitDepth,
            AudioOutputFeature::BitPerfect,
        ]));
        let m = AudioManager::with_backend(fake.clone());
        assert!(!m.set_preferred_mixer_attributes(AudioAttributes::default(), dac(), bit_perfect));
        assert!(m.set_preferred_mixer_attributes(media, dac(), bit_perfect));
        assert_eq!(m.get_preferred_mixer_attributes(media, dac()), Some(bit_perfect));
        assert_eq!(preferred_mixer_for(AudioAttributes::USAGE_MEDIA, "test.dac"), Some(bit_perfect));
        assert!(m.clear_preferred_mixer_attributes(media, dac()));
        assert!(!m.clear_preferred_mixer_attributes(media, dac()));
        assert_eq!(m.get_preferred_mixer_attributes(media, dac()), None);
        assert_eq!(fake.preferences(), vec![(1, dac().id(), Some(bit_perfect)), (1, dac().id(), None)]);
        // (each rate with each encoding, mixing and bit-perfect)
        let supported = m.get_supported_mixer_attributes(speakers());
        assert_eq!(supported.len(), 2 * 2 * 2);
        assert!(supported.iter().any(|a| a.format().sample_rate() == 48_000
            && a.format().encoding() == AudioFormat::ENCODING_PCM_24BIT_PACKED
            && a.is_bit_perfect()));
    }
}
