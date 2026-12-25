//! Live Windows accent color reader (registry first, DWM fallback).

use crate::commands::color_icons::PresetColor;

pub const fn abgr_to_rgb(value: u32) -> u32 {
    let r = value & 0xff;
    let g = (value >> 8) & 0xff;
    let b = (value >> 16) & 0xff;
    (r << 16) | (g << 8) | b
}

pub const fn argb_to_rgb(value: u32) -> u32 {
    value & 0x00ff_ffff
}

pub fn rgb_to_hex(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0x00ff_ffff)
}

pub fn rgb_to_hsl(rgb: u32) -> (f32, f32, f32) {
    let r = ((rgb >> 16) & 0xff) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xff) as f32 / 255.0;
    let b = (rgb & 0xff) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let delta = max - min;
    if delta <= f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let s = delta / (1.0 - (2.0 * l - 1.0).abs());
    let h = if (max - r).abs() <= f32::EPSILON {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max - g).abs() <= f32::EPSILON {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    (h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

pub fn accent_preset(rgb: u32) -> PresetColor {
    let clean = rgb & 0x00ff_ffff;
    let (hue, saturation, lightness) = rgb_to_hsl(clean);
    PresetColor {
        name: "Windows Accent".to_owned(),
        hex: rgb_to_hex(clean),
        hue,
        saturation,
        lightness,
    }
}

#[cfg(target_os = "windows")]
fn read_hkcu_dword(subkey: &str, value_name: &str) -> Option<u32> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };
    use windows::core::HSTRING;

    let subkey_w = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey_w, None, KEY_READ, &mut hkey) }
        != ERROR_SUCCESS
    {
        return None;
    }
    let name_w = HSTRING::from(value_name);
    let mut value_type = REG_VALUE_TYPE::default();
    let mut buf = [0u8; 4];
    let mut len = 4u32;
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            &name_w,
            None,
            Some(&mut value_type),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if status == ERROR_SUCCESS && value_type == REG_DWORD && len == 4 {
        Some(u32::from_le_bytes(buf))
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
pub fn read_system_accent_rgb() -> Option<u32> {
    use windows::Win32::Graphics::Dwm::DwmGetColorizationColor;
    use windows::core::BOOL;

    if let Some(abgr) = read_hkcu_dword(r"Software\Microsoft\Windows\DWM", "AccentColor") {
        return Some(abgr_to_rgb(abgr));
    }
    if let Some(abgr) = read_hkcu_dword(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent",
        "AccentColorMenu",
    ) {
        return Some(abgr_to_rgb(abgr));
    }
    let mut colorization = 0u32;
    let mut opaque = BOOL(0);
    unsafe {
        DwmGetColorizationColor(&mut colorization, &mut opaque)
            .ok()
            .map(|()| argb_to_rgb(colorization))
    }
}

#[cfg(not(target_os = "windows"))]
pub fn read_system_accent_rgb() -> Option<u32> {
    None
}

pub fn read_system_accent() -> Option<PresetColor> {
    read_system_accent_rgb().map(accent_preset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abgr_to_rgb_argb_to_rgb_and_accent_preset_convert_windows_accent_colors() {
        assert_eq!(abgr_to_rgb(0xFFBC_7C22), 0x227C_BC);
        assert_eq!(argb_to_rgb(0xC422_7CBC), 0x227C_BC);
        assert_eq!(rgb_to_hex(0x227C_BC), "#227CBC");

        let accent = accent_preset(0x227C_BC);
        assert_eq!(accent.name, "Windows Accent");
        assert_eq!(accent.hex, "#227CBC");
        assert!((accent.hue - 205.0).abs() < 1.0, "hue={}", accent.hue);
        assert!(
            (accent.saturation - 0.69).abs() < 0.02,
            "sat={}",
            accent.saturation
        );
        assert!(
            (accent.lightness - 0.44).abs() < 0.02,
            "light={}",
            accent.lightness
        );

        let gray = accent_preset(0x8080_80);
        assert_eq!(gray.saturation, 0.0);
        assert_eq!(gray.hue, 0.0);
        assert!((gray.lightness - 0.502).abs() < 0.01);
    }
}
