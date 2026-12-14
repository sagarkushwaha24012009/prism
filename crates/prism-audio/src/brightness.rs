use prism_core::media::BrightnessState;
use prism_core::{PrismError, PrismResult};

/// Queries display brightness where supported (e.g., laptop panels / DDC-CI via dxva2).
/// Falls back cleanly to `supported: false` on desktop displays without brightness control.
pub fn get_display_brightness(display_name: &str) -> BrightnessState {
    // Load dxva2 dynamically to avoid hard import issues on minimal Windows configurations.
    #[cfg(target_os = "windows")]
    {
        if let Ok(pct) = query_dxva2_brightness() {
            return BrightnessState {
                level_percent: pct,
                supported: true,
                display_name: display_name.to_string(),
            };
        }
    }
    BrightnessState {
        level_percent: 100,
        supported: false,
        display_name: display_name.to_string(),
    }
}

pub fn set_display_brightness(percent: u8, display_name: &str) -> PrismResult<BrightnessState> {
    let clamped = percent.min(100);
    #[cfg(target_os = "windows")]
    {
        if set_dxva2_brightness(clamped).is_ok() {
            return Ok(BrightnessState {
                level_percent: clamped,
                supported: true,
                display_name: display_name.to_string(),
            });
        }
    }
    Err(PrismError::Unsupported(
        "Display brightness adjustment not supported by this monitor".into(),
    ))
}

#[repr(C)]
struct PhysicalMonitor {
    handle: isize,
    description: [u16; 128],
}

fn query_dxva2_brightness() -> Result<u8, ()> {
    unsafe {
        use windows::Win32::Foundation::{BOOL, POINT};
        use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};

        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let dll = LoadLibraryA(windows::core::s!("dxva2.dll")).map_err(|_| ())?;
        let get_cnt = GetProcAddress(
            dll,
            windows::core::s!("GetNumberOfPhysicalMonitorsFromHMONITOR"),
        )
        .ok_or(())?;
        let get_mons =
            GetProcAddress(dll, windows::core::s!("GetPhysicalMonitorsFromHMONITOR")).ok_or(())?;
        let get_br = GetProcAddress(dll, windows::core::s!("GetMonitorBrightness")).ok_or(())?;
        let destroy_mons =
            GetProcAddress(dll, windows::core::s!("DestroyPhysicalMonitors")).ok_or(())?;

        type GetCntFn =
            unsafe extern "system" fn(windows::Win32::Graphics::Gdi::HMONITOR, *mut u32) -> BOOL;
        type GetMonsFn = unsafe extern "system" fn(
            windows::Win32::Graphics::Gdi::HMONITOR,
            u32,
            *mut PhysicalMonitor,
        ) -> BOOL;
        type GetBrFn = unsafe extern "system" fn(isize, *mut u32, *mut u32, *mut u32) -> BOOL;
        type DestroyFn = unsafe extern "system" fn(u32, *const PhysicalMonitor) -> BOOL;

        let f_cnt: GetCntFn = std::mem::transmute(get_cnt);
        let f_mons: GetMonsFn = std::mem::transmute(get_mons);
        let f_br: GetBrFn = std::mem::transmute(get_br);
        let f_destroy: DestroyFn = std::mem::transmute(destroy_mons);

        let mut count = 0u32;
        if !f_cnt(hmon, &mut count).as_bool() || count == 0 {
            return Err(());
        }
        let mut mons: Vec<PhysicalMonitor> = (0..count)
            .map(|_| PhysicalMonitor {
                handle: 0,
                description: [0u16; 128],
            })
            .collect();
        if !f_mons(hmon, count, mons.as_mut_ptr()).as_bool() {
            return Err(());
        }
        let mut min_b = 0u32;
        let mut cur_b = 0u32;
        let mut max_b = 0u32;
        let ok = f_br(mons[0].handle, &mut min_b, &mut cur_b, &mut max_b).as_bool();
        let _ = f_destroy(count, mons.as_ptr());
        if !ok || max_b <= min_b {
            return Err(());
        }
        let pct =
            ((cur_b.saturating_sub(min_b) as f32 / (max_b - min_b) as f32) * 100.0).round() as u8;
        Ok(pct.min(100))
    }
}

fn set_dxva2_brightness(percent: u8) -> Result<(), ()> {
    unsafe {
        use windows::Win32::Foundation::{BOOL, POINT};
        use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};

        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let dll = LoadLibraryA(windows::core::s!("dxva2.dll")).map_err(|_| ())?;
        let get_cnt = GetProcAddress(
            dll,
            windows::core::s!("GetNumberOfPhysicalMonitorsFromHMONITOR"),
        )
        .ok_or(())?;
        let get_mons =
            GetProcAddress(dll, windows::core::s!("GetPhysicalMonitorsFromHMONITOR")).ok_or(())?;
        let get_br = GetProcAddress(dll, windows::core::s!("GetMonitorBrightness")).ok_or(())?;
        let set_br = GetProcAddress(dll, windows::core::s!("SetMonitorBrightness")).ok_or(())?;
        let destroy_mons =
            GetProcAddress(dll, windows::core::s!("DestroyPhysicalMonitors")).ok_or(())?;

        type GetCntFn =
            unsafe extern "system" fn(windows::Win32::Graphics::Gdi::HMONITOR, *mut u32) -> BOOL;
        type GetMonsFn = unsafe extern "system" fn(
            windows::Win32::Graphics::Gdi::HMONITOR,
            u32,
            *mut PhysicalMonitor,
        ) -> BOOL;
        type GetBrFn = unsafe extern "system" fn(isize, *mut u32, *mut u32, *mut u32) -> BOOL;
        type SetBrFn = unsafe extern "system" fn(isize, u32) -> BOOL;
        type DestroyFn = unsafe extern "system" fn(u32, *const PhysicalMonitor) -> BOOL;

        let f_cnt: GetCntFn = std::mem::transmute(get_cnt);
        let f_mons: GetMonsFn = std::mem::transmute(get_mons);
        let f_get: GetBrFn = std::mem::transmute(get_br);
        let f_set: SetBrFn = std::mem::transmute(set_br);
        let f_destroy: DestroyFn = std::mem::transmute(destroy_mons);

        let mut count = 0u32;
        if !f_cnt(hmon, &mut count).as_bool() || count == 0 {
            return Err(());
        }
        let mut mons: Vec<PhysicalMonitor> = (0..count)
            .map(|_| PhysicalMonitor {
                handle: 0,
                description: [0u16; 128],
            })
            .collect();
        if !f_mons(hmon, count, mons.as_mut_ptr()).as_bool() {
            return Err(());
        }
        let mut min_b = 0u32;
        let mut cur_b = 0u32;
        let mut max_b = 0u32;
        let ok = if f_get(mons[0].handle, &mut min_b, &mut cur_b, &mut max_b).as_bool()
            && max_b > min_b
        {
            let target = min_b + ((max_b - min_b) as f32 * (percent as f32 / 100.0)).round() as u32;
            f_set(mons[0].handle, target).as_bool()
        } else {
            false
        };
        let _ = f_destroy(count, mons.as_ptr());
        if ok {
            Ok(())
        } else {
            Err(())
        }
    }
}
