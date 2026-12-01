//! The devices a preview is shown on (Compose's `androidx.compose.ui.tooling.preview.Devices` and the `device`
//! strings of `@Preview`): an id of a known device (`"id:pixel_5"`), or a spec of one (`"spec:width=411dp,
//! height=891dp,dpi=420,orientation=landscape"`, optionally `parent=<id>` to start from a known one). What KompozR
//! takes of a device: its screen's size in dp (in its orientation) and its density; a round screen is told
//! (`is_round`), not drawn clipped.

/// Compose's `Devices`: the device strings `@Preview(device = …)` takes.
#[allow(non_snake_case)]
pub mod Devices {
    /// The default: no device (the preview's own size, up to a phone's screen).
    pub const DEFAULT: &str = "";
    pub const NEXUS_7: &str = "id:Nexus 7";
    pub const NEXUS_7_2013: &str = "id:Nexus 7 2013";
    pub const NEXUS_5: &str = "id:Nexus 5";
    pub const NEXUS_6: &str = "id:Nexus 6";
    pub const NEXUS_9: &str = "id:Nexus 9";
    pub const NEXUS_10: &str = "name:Nexus 10";
    pub const NEXUS_5X: &str = "id:Nexus 5X";
    pub const NEXUS_6P: &str = "id:Nexus 6P";
    pub const PIXEL_C: &str = "id:pixel_c";
    pub const PIXEL: &str = "id:pixel";
    pub const PIXEL_XL: &str = "id:pixel_xl";
    pub const PIXEL_2: &str = "id:pixel_2";
    pub const PIXEL_2_XL: &str = "id:pixel_2_xl";
    pub const PIXEL_3: &str = "id:pixel_3";
    pub const PIXEL_3_XL: &str = "id:pixel_3_xl";
    pub const PIXEL_3A: &str = "id:pixel_3a";
    pub const PIXEL_3A_XL: &str = "id:pixel_3a_xl";
    pub const PIXEL_4: &str = "id:pixel_4";
    pub const PIXEL_4_XL: &str = "id:pixel_4_xl";
    pub const PIXEL_5: &str = "id:pixel_5";
    pub const PIXEL_6: &str = "id:pixel_6";
    pub const PIXEL_6_PRO: &str = "id:pixel_6_pro";
    pub const PIXEL_7: &str = "id:pixel_7";
    pub const PIXEL_7_PRO: &str = "id:pixel_7_pro";
    pub const PIXEL_FOLD: &str = "id:pixel_fold";
    pub const PIXEL_TABLET: &str = "id:pixel_tablet";
    pub const AUTOMOTIVE_1024P: &str = "id:automotive_1024p_landscape";
    pub const WEAR_OS_LARGE_ROUND: &str = "id:wearos_large_round";
    pub const WEAR_OS_SMALL_ROUND: &str = "id:wearos_small_round";
    pub const WEAR_OS_SQUARE: &str = "id:wearos_square";
    pub const WEAR_OS_RECT: &str = "id:wearos_rect";
    pub const TV_720P: &str = "id:tv_720p";
    pub const TV_1080P: &str = "id:tv_1080p";
    pub const TV_4K: &str = "id:tv_4k";
    /// The reference devices of the window size classes.
    pub const PHONE: &str = "spec:width=411dp,height=891dp";
    pub const FOLDABLE: &str = "spec:width=673dp,height=841dp";
    pub const TABLET: &str = "spec:width=1280dp,height=800dp,dpi=240";
    pub const DESKTOP: &str = "spec:width=1920dp,height=1080dp,dpi=160";
}

/// A device's screen as a preview uses it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Device {
    /// Its screen in dp, in its orientation.
    pub width_dp: f32,
    pub height_dp: f32,
    /// Its density, dots per inch (160: one px a dp).
    pub dpi: f32,
    pub is_round: bool,
}

impl Device {
    /// The density, px per dp.
    pub fn density(&self) -> f32 {
        self.dpi / 160.0
    }

    /// The device a preview of no device is shown in: a phone (Compose's spec default density, 420 dpi).
    pub const DEFAULT: Device = Device { width_dp: 411.0, height_dp: 891.0, dpi: 420.0, is_round: false };

    /// The device `text` names (one of [`Devices`], an `id:`, a `spec:`), none when it names none KompozR knows (an
    /// empty one: none either, the default's).
    pub fn parse(text: &str) -> Option<Device> {
        let text = text.trim();
        if let Some(id) = text.strip_prefix("id:").or_else(|| text.strip_prefix("name:")) {
            return known(id.trim());
        }
        let spec = text.strip_prefix("spec:")?;
        let mut device = Device { dpi: 420.0, ..Device::DEFAULT };
        let (mut width, mut height, mut landscape) = (None, None, None);
        // (`parent` first, whatever its place: the rest is over it.)
        for (key, value) in spec.split(',').filter_map(|p| p.split_once('=')) {
            if key.trim() == "parent" {
                device = known(value.trim())?;
            }
        }
        for (key, value) in spec.split(',').filter_map(|p| p.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "width" => width = Some(dimension(value)?),
                "height" => height = Some(dimension(value)?),
                "dpi" => device.dpi = value.parse().ok()?,
                "isRound" => device.is_round = value == "true",
                "orientation" => landscape = Some(value == "landscape"),
                "shape" => device.is_round = value.eq_ignore_ascii_case("round"),
                // (navigation, chinSize, cutout: the system's decorations, which KompozR doesn't draw)
                _ => {}
            }
        }
        // (px are dp at the final density)
        if let Some(w) = width {
            device.width_dp = w.dp(device.dpi);
        }
        if let Some(h) = height {
            device.height_dp = h.dp(device.dpi);
        }
        let wide = device.width_dp > device.height_dp;
        if landscape.is_some_and(|l| l != wide) {
            std::mem::swap(&mut device.width_dp, &mut device.height_dp);
        }
        Some(device)
    }
}

/// A spec's length: dp, or px.
#[derive(Clone, Copy)]
enum Dimension {
    Dp(f32),
    Px(f32),
}

impl Dimension {
    fn dp(self, dpi: f32) -> f32 {
        match self {
            Dimension::Dp(d) => d,
            Dimension::Px(p) => p * 160.0 / dpi,
        }
    }
}

fn dimension(value: &str) -> Option<Dimension> {
    if let Some(dp) = value.strip_suffix("dp") {
        dp.trim().parse().ok().map(Dimension::Dp)
    } else if let Some(px) = value.strip_suffix("px") {
        px.trim().parse().ok().map(Dimension::Px)
    } else {
        value.parse().ok().map(Dimension::Dp)
    }
}

/// The devices KompozR knows by id (Android Studio's device definitions: their screens in px and their densities).
fn known(id: &str) -> Option<Device> {
    let (w, h, dpi, round) = match id {
        "Nexus 7" => (800, 1280, 213, false),
        "Nexus 7 2013" => (1200, 1920, 320, false),
        "Nexus 5" => (1080, 1920, 445, false),
        "Nexus 6" => (1440, 2560, 560, false),
        "Nexus 9" => (2048, 1536, 320, false),
        "Nexus 10" => (2560, 1600, 320, false),
        "Nexus 5X" => (1080, 1920, 420, false),
        "Nexus 6P" => (1440, 2560, 560, false),
        "pixel_c" => (2560, 1800, 320, false),
        "pixel" | "pixel_2" => (1080, 1920, 420, false),
        "pixel_xl" | "pixel_2_xl" => (1440, 2560, 560, false),
        "pixel_3" => (1080, 2160, 440, false),
        "pixel_3_xl" => (1440, 2960, 560, false),
        "pixel_3a" => (1080, 2220, 440, false),
        "pixel_3a_xl" => (1080, 2160, 400, false),
        "pixel_4" => (1080, 2280, 440, false),
        "pixel_4_xl" => (1440, 3040, 560, false),
        "pixel_5" => (1080, 2340, 440, false),
        "pixel_6" | "pixel_7" | "pixel_8" => (1080, 2400, 420, false),
        "pixel_6_pro" | "pixel_7_pro" | "pixel_8_pro" => (1440, 3120, 560, false),
        "pixel_fold" => (2208, 1840, 420, false),
        "pixel_tablet" => (2560, 1600, 320, false),
        "automotive_1024p_landscape" => (1024, 768, 160, false),
        "wearos_large_round" => (454, 454, 320, true),
        "wearos_small_round" => (384, 384, 320, true),
        "wearos_square" => (360, 360, 320, false),
        "wearos_rect" => (402, 476, 320, false),
        "tv_720p" => (1280, 720, 213, false),
        "tv_1080p" => (1920, 1080, 320, false),
        "tv_4k" => (3840, 2160, 640, false),
        _ => return None,
    };
    let k = 160.0 / dpi as f32;
    Some(Device {
        width_dp: (w as f32 * k).round(),
        height_dp: (h as f32 * k).round(),
        dpi: dpi as f32,
        is_round: round,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_by_id_and_by_spec() {
        let pixel5 = Device::parse(Devices::PIXEL_5).unwrap();
        assert_eq!((pixel5.width_dp, pixel5.height_dp, pixel5.dpi), (393.0, 851.0, 440.0));
        let tablet = Device::parse(Devices::TABLET).unwrap();
        assert_eq!((tablet.width_dp, tablet.height_dp, tablet.density()), (1280.0, 800.0, 1.5));
        // Compose's PreviewScreenSizes' landscape phone: the sides swapped.
        let landscape =
            Device::parse("spec: width = 411dp, height = 891dp, orientation = landscape, dpi = 420").unwrap();
        assert_eq!((landscape.width_dp, landscape.height_dp), (891.0, 411.0));
        // A parent's, its orientation changed; px at its density.
        let parent = Device::parse("spec:parent=pixel_5,orientation=landscape").unwrap();
        assert_eq!((parent.width_dp, parent.height_dp), (851.0, 393.0));
        let px = Device::parse("spec:width=1080px,height=1920px,dpi=480").unwrap();
        assert_eq!((px.width_dp, px.height_dp), (360.0, 640.0));
        assert!(Device::parse(Devices::WEAR_OS_SMALL_ROUND).unwrap().is_round);
        assert_eq!(Device::parse(Devices::DEFAULT), None);
        assert_eq!(Device::parse("id:no_such_phone"), None);
    }
}
