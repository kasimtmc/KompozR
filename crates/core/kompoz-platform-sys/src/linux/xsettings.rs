//! (stage 21) The X11 desktop's XSETTINGS (the XSETTINGS specification: what gsd-xsettings, xfsettingsd, KDE's
//! xsettingsd, LXQt's and MATE's settings daemons publish as their manager window's `_XSETTINGS_SETTINGS`), as the X11
//! platform last read them: where a KompozR library reads a setting of the desktop's that the core doesn't follow
//! itself (kompoz-icon-theme: `Net/IconThemeName`). The platform stores the property each time it reads it
//! ([`set_property`]: as it starts, as the manager changes it, as another manager comes); none on Wayland, with no
//! manager, or before the X11 platform started.
//!
//! ```text
//! let theme = xsettings::string("Net/IconThemeName");   // Some("elementary") on XFCE
//! ```

use std::sync::{Arc, RwLock};

/// A setting's value, as XSETTINGS has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XSetting {
    Integer(i32),
    String(String),
    /// Red, green, blue and alpha, 16 bits each.
    Color([u16; 4]),
}

static PROPERTY: RwLock<Option<Arc<[u8]>>> = RwLock::new(None);

/// The manager's `_XSETTINGS_SETTINGS` property as the X11 platform read it now (none: no manager).
pub fn set_property(bytes: Option<&[u8]>) {
    *PROPERTY.write().unwrap_or_else(|e| e.into_inner()) = bytes.map(Arc::from);
}

/// The property as the X11 platform last read it (none: none read).
pub fn property() -> Option<Arc<[u8]>> {
    PROPERTY.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The settings of an `_XSETTINGS_SETTINGS` property (its byte order, a serial, the settings — each its type, name,
/// last change's serial and value, padded to 4 bytes), in its order; none where it isn't that.
pub fn parse(bytes: &[u8]) -> Option<Vec<(String, XSetting)>> {
    let big = match *bytes.first()? {
        0 => false, // LSBFirst
        1 => true,  // MSBFirst
        _ => return None,
    };
    let u16_at = |at: usize| -> Option<u16> {
        let b: [u8; 2] = bytes.get(at..at + 2)?.try_into().ok()?;
        Some(if big { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) })
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) })
    };
    let pad = |n: usize| (n + 3) & !3;
    let count = u32_at(8)?;
    let mut settings = Vec::new();
    let mut at = 12;
    for _ in 0..count {
        let kind = *bytes.get(at)?;
        let name_len = usize::from(u16_at(at + 2)?);
        let name = String::from_utf8_lossy(bytes.get(at + 4..at + 4 + name_len)?).into_owned();
        at += 4 + pad(name_len) + 4; // (the name, then the setting's last change's serial)
        let value = match kind {
            0 => {
                let v = u32_at(at)? as i32;
                at += 4;
                XSetting::Integer(v)
            }
            1 => {
                let len = u32_at(at)? as usize;
                let text = bytes.get(at + 4..at + 4 + len)?;
                at += 4 + pad(len);
                XSetting::String(String::from_utf8_lossy(text).into_owned())
            }
            2 => {
                let c = [u16_at(at)?, u16_at(at + 2)?, u16_at(at + 4)?, u16_at(at + 6)?];
                at += 8;
                XSetting::Color(c)
            }
            _ => return None,
        };
        settings.push((name, value));
    }
    Some(settings)
}

/// The text setting `name` of the property the X11 platform last read (none: none read, no such setting, not a text).
pub fn string(name: &str) -> Option<String> {
    let bytes = property()?;
    parse(&bytes)?.into_iter().find(|(n, _)| n == name).and_then(|(_, v)| match v {
        XSetting::String(s) => Some(s),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A property of `settings`, in `big`-endian order or little.
    fn property_of(big: bool, settings: &[(&str, &XSetting)]) -> Vec<u8> {
        let u16b = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
        let u32b = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
        let padded = |out: &mut Vec<u8>, b: &[u8]| {
            out.extend_from_slice(b);
            out.resize((out.len() + 3) & !3, 0);
        };
        let mut out = vec![big as u8, 0, 0, 0];
        out.extend(u32b(7)); // (the serial)
        out.extend(u32b(settings.len() as u32));
        for (name, value) in settings {
            let kind = match value {
                XSetting::Integer(_) => 0,
                XSetting::String(_) => 1,
                XSetting::Color(_) => 2,
            };
            out.extend([kind, 0]);
            out.extend(u16b(name.len() as u16));
            padded(&mut out, name.as_bytes());
            out.extend(u32b(3)); // (its last change's serial)
            match value {
                XSetting::Integer(v) => out.extend(u32b(*v as u32)),
                XSetting::String(s) => {
                    out.extend(u32b(s.len() as u32));
                    padded(&mut out, s.as_bytes());
                }
                XSetting::Color(c) => c.iter().for_each(|v| out.extend(u16b(*v))),
            }
        }
        out
    }

    #[test]
    fn settings_of_every_kind_in_either_byte_order() {
        let theme = XSetting::String("elementary-xfce".into());
        let time = XSetting::Integer(400);
        let color = XSetting::Color([1, 2, 3, 0xFFFF]);
        let named = [("Net/IconThemeName", &theme), ("Net/DoubleClickTime", &time), ("Gtk/Color", &color)];
        for big in [false, true] {
            let bytes = property_of(big, &named);
            let parsed = parse(&bytes).expect("a property");
            assert_eq!(parsed.len(), 3);
            assert_eq!(parsed[0], ("Net/IconThemeName".into(), theme.clone()));
            assert_eq!(parsed[1], ("Net/DoubleClickTime".into(), time.clone()));
            assert_eq!(parsed[2], ("Gtk/Color".into(), color.clone()));
            assert_eq!(parse(&bytes[..bytes.len() - 2]), None, "cut short");
        }
        assert_eq!(parse(&[2, 0, 0, 0]), None);
        assert_eq!(parse(&[]), None);
    }

    #[test]
    fn a_text_setting_of_the_property_read() {
        let theme = XSetting::String("Papirus".into());
        let time = XSetting::Integer(400);
        set_property(Some(&property_of(false, &[("Net/DoubleClickTime", &time), ("Net/IconThemeName", &theme)])));
        assert_eq!(string("Net/IconThemeName").as_deref(), Some("Papirus"));
        assert_eq!(string("Net/DoubleClickTime"), None, "not a text");
        assert_eq!(string("Net/ThemeName"), None);
        set_property(None);
        assert_eq!(string("Net/IconThemeName"), None);
    }
}
