// SPDX-License-Identifier: AGPL-3.0-only
//! What the operating system allows for Beryl's chrome.
//!
//! Glass is used only on proof the compositor will draw it well (the rule
//! Synara's `windowMaterial.ts` follows): Windows 11, transparency effects on,
//! not in battery saver, not in high contrast. Otherwise Beryl falls back to
//! Solid and Settings says why in one line.

use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum GlassBlocker {
    Windows10,
    TransparencyOff,
    BatterySaver,
    HighContrast,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceEnv {
    pub system_dark: bool,
    pub os_build: u32,
    pub transparency: bool,
    pub battery_saver: bool,
    pub high_contrast: bool,
    /// The first reason glass cannot be used, or `None` when it can.
    pub glass_blocker: Option<GlassBlocker>,
}

impl AppearanceEnv {
    pub fn glass_allowed(&self) -> bool {
        self.glass_blocker.is_none()
    }
}

/// Windows 11 is build 22000 and later.
pub const WIN11_FIRST_BUILD: u32 = 22000;

pub fn blocker_for(os_build: u32, windows: bool, transparency: bool, battery_saver: bool, high_contrast: bool) -> Option<GlassBlocker> {
    if !windows {
        return Some(GlassBlocker::Unsupported);
    }
    if high_contrast {
        Some(GlassBlocker::HighContrast)
    } else if os_build < WIN11_FIRST_BUILD {
        Some(GlassBlocker::Windows10)
    } else if !transparency {
        Some(GlassBlocker::TransparencyOff)
    } else if battery_saver {
        Some(GlassBlocker::BatterySaver)
    } else {
        None
    }
}

#[cfg(windows)]
pub fn probe() -> AppearanceEnv {
    let os_build = win::os_build();
    let transparency = win::personalize_dword("EnableTransparency").unwrap_or(1) != 0;
    let system_dark = win::personalize_dword("AppsUseLightTheme").unwrap_or(1) == 0;
    let battery_saver = win::battery_saver();
    let high_contrast = win::high_contrast();
    AppearanceEnv {
        system_dark,
        os_build,
        transparency,
        battery_saver,
        high_contrast,
        glass_blocker: blocker_for(os_build, true, transparency, battery_saver, high_contrast),
    }
}

#[cfg(not(windows))]
pub fn probe() -> AppearanceEnv {
    AppearanceEnv {
        system_dark: false,
        os_build: 0,
        transparency: false,
        battery_saver: false,
        high_contrast: false,
        glass_blocker: Some(GlassBlocker::Unsupported),
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    use windows::core::{HSTRING, PCWSTR, w};

    fn dword(root: HKEY, key: PCWSTR, name: &str) -> Option<u32> {
        let mut data: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let name = HSTRING::from(name);
        // SAFETY: `data` and `size` outlive the call and `size` matches the buffer.
        let status = unsafe {
            RegGetValueW(
                root,
                key,
                &name,
                RRF_RT_REG_DWORD,
                None,
                Some(&mut data as *mut u32 as *mut c_void),
                Some(&mut size),
            )
        };
        (status == ERROR_SUCCESS).then_some(data)
    }

    pub fn personalize_dword(name: &str) -> Option<u32> {
        dword(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), name)
    }

    pub fn os_build() -> u32 {
        let mut buf = [0u16; 32];
        let mut size = std::mem::size_of_val(&buf) as u32;
        // SAFETY: `buf` and `size` outlive the call and `size` is the buffer's byte length.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
                w!("CurrentBuildNumber"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as *mut c_void),
                Some(&mut size),
            )
        };
        if status != ERROR_SUCCESS {
            return 0;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len]).trim().parse().unwrap_or(0)
    }

    pub fn battery_saver() -> bool {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is a valid out-pointer for the duration of the call.
        unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.SystemStatusFlag == 1
    }

    pub fn high_contrast() -> bool {
        let mut hc = HIGHCONTRASTW { cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
        // SAFETY: `hc` is a correctly sized HIGHCONTRASTW that outlives the call.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cbSize,
                Some(&mut hc as *mut HIGHCONTRASTW as *mut c_void),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        ok.is_ok() && hc.dwFlags.contains(HCF_HIGHCONTRASTON)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_needs_windows_11_with_transparency() {
        assert_eq!(blocker_for(22631, true, true, false, false), None);
        assert_eq!(blocker_for(19045, true, true, false, false), Some(GlassBlocker::Windows10));
        assert_eq!(blocker_for(22631, true, false, false, false), Some(GlassBlocker::TransparencyOff));
        assert_eq!(blocker_for(22631, true, true, true, false), Some(GlassBlocker::BatterySaver));
        assert_eq!(blocker_for(22631, false, true, false, false), Some(GlassBlocker::Unsupported));
    }

    #[test]
    fn high_contrast_wins_over_every_other_reason() {
        assert_eq!(blocker_for(19045, true, false, true, true), Some(GlassBlocker::HighContrast));
    }

    #[cfg(windows)]
    #[test]
    fn the_probe_reads_this_machine() {
        let env = probe();
        assert!(env.os_build > 10000, "build {}", env.os_build);
    }
}
