use std::ffi::c_void;
use std::mem::size_of;

use core_types::{AppError, AppResult, CornerStyle, PlatformCapabilities, ResolvedTheme};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

use crate::capabilities_for_windows_build;

#[repr(C)]
struct RtlOsVersionInfoW {
    dw_os_version_info_size: u32,
    dw_major_version: u32,
    dw_minor_version: u32,
    dw_build_number: u32,
    dw_platform_id: u32,
    sz_csd_version: [u16; 128],
}

type RtlGetVersionFn = unsafe extern "system" fn(*mut RtlOsVersionInfoW) -> i32;

/// Queries the real Windows build number via `ntdll!RtlGetVersion` (unaffected by
/// application compatibility shims).
fn query_windows_build() -> Option<u32> {
    // SAFETY: `ntdll.dll` is always loaded in every Windows user-mode process, and
    // `RtlGetVersion` expects a zero-initialized `RTL_OSVERSIONINFOW` with its size set.
    unsafe {
        let module = GetModuleHandleA(c"ntdll.dll".as_ptr().cast::<u8>());
        if module.is_null() {
            return None;
        }
        let proc = GetProcAddress(module, c"RtlGetVersion".as_ptr().cast::<u8>())?;
        let rtl_get_version: RtlGetVersionFn = std::mem::transmute(proc);

        let mut info = RtlOsVersionInfoW {
            dw_os_version_info_size: size_of::<RtlOsVersionInfoW>() as u32,
            dw_major_version: 0,
            dw_minor_version: 0,
            dw_build_number: 0,
            dw_platform_id: 0,
            sz_csd_version: [0; 128],
        };

        if rtl_get_version(&mut info) == 0 {
            Some(info.dw_build_number)
        } else {
            None
        }
    }
}

pub(crate) fn detect_capabilities() -> PlatformCapabilities {
    match query_windows_build() {
        Some(build) => capabilities_for_windows_build(build),
        None => PlatformCapabilities {
            os_name: "windows".to_owned(),
            os_build: None,
            supports_rounded_corners: false,
        },
    }
}

pub(crate) fn apply_dwm_attributes(
    raw_hwnd: isize,
    capabilities: &PlatformCapabilities,
    resolved_theme: Option<ResolvedTheme>,
    corner_style: CornerStyle,
) -> AppResult<()> {
    let hwnd = raw_hwnd as HWND;
    if hwnd.is_null() {
        return Err(AppError::Window {
            message: "Received null HWND while applying DWM attributes".to_owned(),
        });
    }

    // Sync Windows 11 outer window corner preference with Rounded / Sharp UI style.
    if capabilities.supports_rounded_corners {
        let corner_pref = match corner_style {
            CornerStyle::Rounded => DWMWCP_ROUND,
            CornerStyle::Sharp => DWMWCP_DONOTROUND,
        };
        // SAFETY: `hwnd` is a valid non-null window handle and `corner_pref` lives for the call.
        let hr = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const corner_pref).cast::<c_void>(),
                size_of::<u32>() as u32,
            )
        };
        if hr < 0 {
            return Err(AppError::Window {
                message: format!("Failed to set Windows 11 corner preference (HRESULT 0x{hr:08X})"),
            });
        }
    }

    // Keep DWM backdrop polarity in sync with explicit Dark/Light theme selection.
    if let Some(theme) = resolved_theme {
        let use_dark: i32 = i32::from(matches!(theme, ResolvedTheme::Dark));
        // SAFETY: `hwnd` is valid and `use_dark` is a 4-byte BOOL value.
        let hr = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&raw const use_dark).cast::<c_void>(),
                size_of::<i32>() as u32,
            )
        };
        if hr < 0 {
            return Err(AppError::Window {
                message: format!(
                    "Failed to set immersive dark mode attribute (HRESULT 0x{hr:08X})"
                ),
            });
        }
    }

    Ok(())
}
