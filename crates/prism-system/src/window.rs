use prism_core::{PrismError, PrismResult};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetWindowRgn, SetWindowRgn, RGN_ERROR,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW, HIGHCONTRASTW_FLAGS};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, SetWindowPos, SystemParametersInfoW, HWND_NOTOPMOST, HWND_TOPMOST,
    SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropKind {
    None,
    Mica,
    Acrylic,
    Tabbed,
}

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut core::ffi::c_void,
    cb_data: usize,
}

/// Applies Windows 11 rounded corners via DWM when supported, falling back on Windows 10
/// to a GDI `CreateRoundRectRgn` + `SetWindowRgn` clip region.
pub fn apply_rounded_window_region(hwnd: HWND, width: u32, height: u32, radius_px: i32) {
    if hwnd.0.is_null() || width == 0 || height == 0 || radius_px <= 0 {
        return;
    }
    unsafe {
        let corner = DWMWCP_ROUND.0;
        let dwm_res = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        if dwm_res.is_err() {
            let rgn = CreateRoundRectRgn(
                0,
                0,
                width as i32 + 1,
                height as i32 + 1,
                radius_px * 2,
                radius_px * 2,
            );
            if !rgn.0.is_null() && SetWindowRgn(hwnd, rgn, true) == 0 {
                let _ = DeleteObject(rgn);
            }
        }
    }
}

/// Applies Windows 11 DWM Mica/Acrylic + rounded corners + dark titlebar,
/// falling back to Windows 10 `SetWindowCompositionAttribute` Acrylic when needed.
pub fn apply_glass_backdrop(
    hwnd: HWND,
    dark_mode: bool,
    backdrop: BackdropKind,
    tint_abgr: u32,
    rounded: bool,
) {
    unsafe {
        let dark_val: BOOL = BOOL(if dark_mode { 1 } else { 0 });
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const _ as *const _,
            std::mem::size_of::<BOOL>() as u32,
        );

        if rounded {
            let corner = DWMWCP_ROUND.0;
            let corner_res = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );
            if corner_res.is_err() {
                let tmp = CreateRectRgn(0, 0, 0, 0);
                let has_rgn = if !tmp.0.is_null() {
                    let res = GetWindowRgn(hwnd, tmp);
                    let _ = DeleteObject(tmp);
                    res != RGN_ERROR
                } else {
                    false
                };
                if !has_rgn {
                    let mut rect = RECT::default();
                    if GetWindowRect(hwnd, &mut rect).is_ok() {
                        let w = (rect.right - rect.left).max(1) as u32;
                        let h = (rect.bottom - rect.top).max(1) as u32;
                        apply_rounded_window_region(hwnd, w, h, 14);
                    }
                }
            }
        }

        // Extend frame across entire client area so D2D alpha transparency composites over DWM blur.
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        // Try Windows 11 22H2+ DWMWA_SYSTEMBACKDROP_TYPE (1=None, 2=Mica, 3=Acrylic, 4=Tabbed).
        let backdrop_val: i32 = match backdrop {
            BackdropKind::None => 1,
            BackdropKind::Mica => 2,
            BackdropKind::Acrylic => 3,
            BackdropKind::Tabbed => 4,
        };
        let dwm_res = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop_val as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        // On Windows 10 (where DWMWA_SYSTEMBACKDROP_TYPE returns E_INVALIDARG), use AccentPolicy Acrylic.
        if dwm_res.is_err() && backdrop != BackdropKind::None {
            apply_win10_acrylic(hwnd, tint_abgr);
        }
    }
}

unsafe fn apply_win10_acrylic(hwnd: HWND, tint_abgr: u32) {
    let user32_name = to_wide("user32.dll");
    let Ok(user32) = GetModuleHandleW(PCWSTR(user32_name.as_ptr())) else {
        return;
    };
    let proc = GetProcAddress(user32, windows::core::s!("SetWindowCompositionAttribute"));
    let Some(func) = proc else {
        return;
    };
    type SetWcaFn = unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;
    let set_wca: SetWcaFn = std::mem::transmute(func);

    // ACCENT_ENABLE_ACRYLICBLURBEHIND = 4, ACCENT_ENABLE_BLURBEHIND = 3
    let mut policy = AccentPolicy {
        accent_state: 4,
        accent_flags: 2,
        gradient_color: tint_abgr,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: 19, // WCA_ACCENT_POLICY
        pv_data: &mut policy as *mut _ as *mut _,
        cb_data: std::mem::size_of::<AccentPolicy>(),
    };
    let _ = set_wca(hwnd, &mut data);
}

/// Reads Windows `AppsUseLightTheme` registry key. Returns `true` if Windows is in Dark Mode.
pub fn is_system_dark_mode() -> bool {
    let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value_name = to_wide("AppsUseLightTheme");
    let mut hkey = HKEY::default();
    let opened = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if opened.is_err() {
        return true;
    }
    let mut data: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let queried = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            None,
            Some(&mut data as *mut u32 as *mut u8),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if queried.is_ok() {
        data == 0
    } else {
        true
    }
}

/// Returns `true` if Windows "Show animations" is disabled (Reduce Motion).
pub fn is_system_reduce_motion() -> bool {
    let mut anim_enabled: BOOL = BOOL(1);
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut anim_enabled as *mut _ as *mut _),
            Default::default(),
        )
    };
    ok.is_ok() && !anim_enabled.as_bool()
}

/// Returns `true` if Windows High Contrast mode is active.
pub fn is_system_high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(&mut hc as *mut _ as *mut _),
            Default::default(),
        )
    };
    ok.is_ok() && (hc.dwFlags & HCF_HIGHCONTRASTON) != HIGHCONTRASTW_FLAGS(0)
}

pub fn window_dpi_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

pub fn colorref_from_rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

pub fn set_window_always_on_top(hwnd: HWND, always_on_top: bool) {
    unsafe {
        let insert_after = if always_on_top {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        let _ = SetWindowPos(
            hwnd,
            insert_after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn _unused_marker(_: LPARAM) -> PrismResult<()> {
    Err(PrismError::Unsupported("unused".into()))
}
