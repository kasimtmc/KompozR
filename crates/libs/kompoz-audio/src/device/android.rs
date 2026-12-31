//! (stage 21) Android's devices: KompozAudioDevices (a Kotlin object of this crate's `android/` module, `:kompoz-audio`)
//! reads AudioManager's output devices and tells their changes (an AudioDeviceCallback) on the main thread; Android
//! 14's mixer attributes of a device and the app's preferred ones are its too. How the list crosses JNI is plain
//! Rust, tested on every host.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::{AudioDeviceInfo, AudioMixerAttributes};

/// KompozAudioDevices' texts per device.
pub const FIELDS: usize = 8;

/// KompozAudioDevices' list (per device [`FIELDS`] texts, each ended by a NUL), the one media plays to first.
pub fn decode(bytes: &[u8]) -> Vec<AudioDeviceInfo> {
    let text = String::from_utf8_lossy(bytes);
    let fields: Vec<&str> = text.split('\0').collect();
    let numbers = |s: &str| -> Vec<i32> { s.split(',').filter_map(|n| n.trim().parse().ok()).collect() };
    let mut devices: Vec<AudioDeviceInfo> = fields
        .as_chunks::<FIELDS>()
        .0
        .iter()
        .map(|f| {
            AudioDeviceInfo::output(f[3], f[1], f[2].parse().unwrap_or(0))
                .with_id(f[0].parse().unwrap_or(0))
                .with_sample_rates(numbers(f[4]))
                .with_channel_counts(numbers(f[5]))
                .with_encodings(numbers(f[6]))
                .with_default(f[7] == "1")
        })
        .collect();
    devices.sort_by_key(|d| !d.is_default());
    devices
}

/// Android 14's mixer attributes as KompozAudioDevices gives them (rate, encoding, channel mask, behavior each).
pub fn decode_mixers(values: &[i32]) -> Vec<AudioMixerAttributes> {
    values
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[rate, encoding, mask, behavior]| {
            let format =
                crate::AudioFormatBuilder().set_sample_rate(rate).set_encoding(encoding).set_channel_mask(mask).build();
            crate::AudioMixerAttributesBuilder(format).set_mixer_behavior(behavior).build()
        })
        .collect()
}

#[cfg(target_os = "android")]
pub(crate) use java::{apply_mixer, load, platform};

#[cfg(target_os = "android")]
mod java {
    use super::{decode, decode_mixers};
    use crate::{
        AudioAttributes, AudioDeviceInfo, AudioDevicesChanged, AudioDevicesWatch, AudioMixerAttributes,
        AudioOutputFeature, PlatformAudioDevices,
    };
    use kompoz_platform_sys::android::jni::{Env, Global, JNIEnv, JObject, MethodId, jvalue, native};
    use kompoz_platform_sys::android::{guard, log_error, thread_env};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    struct Java {
        class: Global,
        devices: MethodId,
        devices_for: MethodId,
        watch: MethodId,
        mixer_attributes: MethodId,
        set_mixer: MethodId,
        sdk: i32,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"); this one is the process's for good (a static, never dropped).
    unsafe impl Send for Java {}
    // SAFETY: as above; its method ids are plain identifiers.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();
    /// The watches on, by id.
    static WATCHES: Mutex<Vec<(u64, AudioDevicesChanged)>> = Mutex::new(Vec::new());
    static NEXT: AtomicU64 = AtomicU64::new(1);

    /// KompozAudioDevices found and its native registered (JNI_OnLoad); the devices set as the process's.
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/audio/KompozAudioDevices")?;
            let sdk = env.static_method(&class, c"sdk", c"()I")?;
            let java = Java {
                devices: env.static_method(&class, c"devices", c"()[B")?,
                devices_for: env.static_method(&class, c"devicesFor", c"(I)[B")?,
                watch: env.static_method(&class, c"watch", c"(Z)V")?,
                mixer_attributes: env.static_method(&class, c"mixerAttributes", c"(I)[I")?,
                set_mixer: env.static_method(&class, c"setMixer", c"(IIIIIZ)Z")?,
                sdk: env.call_static_int(class.object(), sdk, &[])?,
                class: env.new_global(class.object())?,
            };
            let natives = [native(c"nativeOnChanged", c"()V", native_on_changed as *mut c_void)];
            env.register_natives(&class, &natives).then_some(java)
        })();
        let Some(java) = found else {
            log_error(
                "kompoz: KompozAudioDevices isn't there (the app's Gradle project without :kompoz-audio): no devices",
            );
            return;
        };
        let _ = JAVA.set(java);
        crate::devices::set_platform_audio_devices(platform());
    }

    /// Android's devices, where KompozAudioDevices was found.
    pub(crate) fn platform() -> Option<Arc<dyn PlatformAudioDevices>> {
        JAVA.get().map(|_| Arc::new(AndroidDevices) as Arc<dyn PlatformAudioDevices>)
    }

    fn with_java<R>(f: impl FnOnce(&Env<'static>, &Java) -> Option<R>) -> Option<R> {
        f(&thread_env()?, JAVA.get()?)
    }

    fn sdk() -> i32 {
        JAVA.get().map_or(0, |j| j.sdk)
    }

    fn set_watching(on: bool) {
        with_java(|env, java| env.call_static_void(java.class.object(), java.watch, &[jvalue::from(on)]).then_some(()));
    }

    /// The app's preferred mixer attributes for media on the device `id` (0: where media plays now) set or cleared
    /// (Android 14); whether Android took them.
    fn set_mixer(id: i32, mixer: Option<&AudioMixerAttributes>) -> bool {
        let (rate, encoding, mask, behavior) = mixer.map_or((0, 0, 0, 0), |m| {
            let f = m.format();
            (f.sample_rate(), f.encoding(), f.channel_mask(), m.mixer_behavior())
        });
        with_java(|env, java| {
            let args = [rate, encoding, mask, behavior].map(jvalue::from);
            let args = [jvalue::from(id), args[0], args[1], args[2], args[3], jvalue::from(mixer.is_none())];
            Some(env.call_static_boolean(java.class.object(), java.set_mixer, &args))
        })
        .unwrap_or(false)
    }

    /// (as an output opens) The preferred mixer attributes of its device (0: media's route) set at the stream's
    /// `rate` and `encoding` where its preference left them to it (a rate unspecified); whether Android took them.
    pub(crate) fn apply_mixer(id: i32, rate: u32, encoding: i32, channels: usize, bit_perfect: bool) -> bool {
        if sdk() < 34 {
            return false;
        }
        let mask =
            if channels == 1 { crate::AudioFormat::CHANNEL_OUT_MONO } else { crate::AudioFormat::CHANNEL_OUT_STEREO };
        let format = crate::AudioFormatBuilder()
            .set_sample_rate(rate as i32)
            .set_encoding(encoding)
            .set_channel_mask(mask)
            .build();
        let behavior = if bit_perfect {
            AudioMixerAttributes::MIXER_BEHAVIOR_BIT_PERFECT
        } else {
            AudioMixerAttributes::MIXER_BEHAVIOR_DEFAULT
        };
        set_mixer(id, Some(&crate::AudioMixerAttributesBuilder(format).set_mixer_behavior(behavior).build()))
    }

    struct AndroidDevices;

    struct Watch(u64);

    impl AudioDevicesWatch for Watch {}

    impl Drop for Watch {
        fn drop(&mut self) {
            let last = {
                let mut w = WATCHES.lock().unwrap_or_else(|e| e.into_inner());
                w.retain(|(id, _)| *id != self.0);
                w.is_empty()
            };
            if last {
                set_watching(false);
            }
        }
    }

    impl PlatformAudioDevices for AndroidDevices {
        fn output_devices(&self) -> Vec<AudioDeviceInfo> {
            with_java(|env, java| {
                let list = env.call_static_object(java.class.object(), java.devices, &[])?;
                env.bytes(list.object())
            })
            .map(|bytes| decode(&bytes))
            .unwrap_or_default()
        }

        fn watch(&self, changed: AudioDevicesChanged) -> Option<Box<dyn AudioDevicesWatch>> {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let first = {
                let mut w = WATCHES.lock().unwrap_or_else(|e| e.into_inner());
                w.push((id, changed));
                w.len() == 1
            };
            if first {
                set_watching(true);
            }
            Some(Box::new(Watch(id)))
        }

        fn supports(&self, feature: AudioOutputFeature) -> bool {
            use AudioOutputFeature::*;
            match feature {
                DeviceList | DeviceSelection | DeviceChanges | ExclusiveMode => true,
                // (AAudio's 24 and 32-bit integers: Android 12)
                HighBitDepth => sdk() >= 31,
                // (the mixer at the stream's rate, bit-perfect to a USB device: Android 14's mixer attributes)
                NativeSampleRate | BitPerfect => sdk() >= 34,
                // (Android's output switcher is the system's, not an app's)
                OutputPicker => false,
            }
        }

        fn supported_mixer_attributes(&self, device: &AudioDeviceInfo) -> Vec<AudioMixerAttributes> {
            with_java(|env, java| {
                let list =
                    env.call_static_object(java.class.object(), java.mixer_attributes, &[jvalue::from(device.id())])?;
                Some(env.ints(list.object()))
            })
            .map(|v| decode_mixers(&v))
            .unwrap_or_default()
        }

        fn set_preferred_mixer_attributes(
            &self,
            usage: i32,
            device: &AudioDeviceInfo,
            mixer_attributes: Option<&AudioMixerAttributes>,
        ) -> bool {
            if usage != AudioAttributes::USAGE_MEDIA || sdk() < 34 {
                return false;
            }
            // (a rate left to the stream: set as an output opens, at its rate)
            match mixer_attributes {
                Some(m) if m.format().sample_rate() == 0 => true,
                m => set_mixer(device.id(), m),
            }
        }

        fn devices_for_usage(&self, usage: i32) -> Vec<AudioDeviceInfo> {
            with_java(|env, java| {
                let list = env.call_static_object(java.class.object(), java.devices_for, &[jvalue::from(usage)])?;
                env.bytes(list.object())
            })
            .map(|bytes| decode(&bytes))
            .unwrap_or_default()
        }
    }

    /// An output came or went (on the main thread).
    extern "system" fn native_on_changed(_: *mut JNIEnv, _: JObject) {
        guard("KompozAudioDevices.nativeOnChanged", (), || {
            let watches: Vec<AudioDevicesChanged> =
                WATCHES.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(_, w)| w.clone()).collect();
            for w in watches {
                w();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_crosses_jni_as_texts() {
        let bytes = "2\0Pixel speaker\x002\0\x0048000\x002\x002,4\x000\0\
                     17\0USB DAC\x0011\0card=1;device=0\x0044100,48000,96000,192000\x002\x002,21,22,4\x001\0"
            .as_bytes();
        let v = decode(bytes);
        assert_eq!(v.len(), 2);
        assert_eq!(
            (v[0].id(), v[0].product_name(), v[0].r#type(), v[0].is_default()),
            (17, "USB DAC".into(), 11, true)
        );
        assert_eq!(v[0].sample_rates(), vec![44_100, 48_000, 96_000, 192_000]);
        assert_eq!(v[0].encodings(), vec![2, 21, 22, 4]);
        assert_eq!((v[1].id(), v[1].address(), v[1].is_default()), (2, String::new(), false));
    }

    #[test]
    fn mixer_attributes_cross_as_ints() {
        let m = decode_mixers(&[96_000, 21, 12, 1, 48_000, 4, 12, 0]);
        assert_eq!(m.len(), 2);
        assert!(m[0].is_bit_perfect() && m[0].format().sample_rate() == 96_000);
        assert!(!m[1].is_bit_perfect() && m[1].format().encoding() == 4);
    }
}
