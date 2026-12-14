use prism_core::media::LockKeysState;
use prism_core::widgets::SystemTelemetry;
use prism_core::{PrismError, PrismResult};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetSystemTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
    MOD_NOREPEAT, VK_CAPITAL, VK_NUMLOCK, VK_SCROLL,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, GWL_STYLE, SM_REMOTESESSION, WS_CAPTION,
    WS_THICKFRAME,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn read_lock_keys() -> LockKeysState {
    unsafe {
        LockKeysState {
            caps_lock: (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0,
            num_lock: (GetKeyState(VK_NUMLOCK.0 as i32) & 1) != 0,
            scroll_lock: (GetKeyState(VK_SCROLL.0 as i32) & 1) != 0,
        }
    }
}

pub fn is_remote_session() -> bool {
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

pub fn read_power_status() -> (bool, bool, Option<u8>) {
    let mut sps = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut sps) }.is_err() {
        return (false, false, None);
    }
    let on_battery = sps.ACLineStatus == 0;
    let battery_saver = sps.SystemStatusFlag != 0;
    let pct = if sps.BatteryLifePercent <= 100 {
        Some(sps.BatteryLifePercent)
    } else {
        None
    };
    (on_battery, battery_saver, pct)
}

/// Detects whether a foreground non-shell application is running fullscreen (D3D or borderless).
pub fn is_fullscreen_app_active() -> bool {
    if let Ok(state) = unsafe { SHQueryUserNotificationState() } {
        if state == QUNS_RUNNING_D3D_FULL_SCREEN {
            return true;
        }
    }

    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() || !unsafe { IsWindowVisible(fg) }.as_bool() {
        return false;
    }

    let mut cls = [0u16; 64];
    let len = unsafe { GetClassNameW(fg, &mut cls) };
    if len > 0 {
        let cls_name = String::from_utf16_lossy(&cls[..len as usize]);
        if matches!(
            cls_name.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return false;
        }
    }

    let style = unsafe { GetWindowLongW(fg, GWL_STYLE) } as u32;
    if (style & WS_CAPTION.0) != 0 || (style & WS_THICKFRAME.0) != 0 {
        return false;
    }

    let mut win_rect = RECT::default();
    if unsafe { GetWindowRect(fg, &mut win_rect) }.is_err() {
        return false;
    }

    let monitor = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool() {
        return false;
    }

    win_rect.left <= mi.rcMonitor.left
        && win_rect.top <= mi.rcMonitor.top
        && win_rect.right >= mi.rcMonitor.right
        && win_rect.bottom >= mi.rcMonitor.bottom
}

pub fn foreground_process_name() -> String {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return String::new();
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(fg, Some(&mut pid));
    }
    if pid == 0 {
        return String::new();
    }
    process_name_by_pid(pid).unwrap_or_default()
}

fn process_name_by_pid(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 512];
    let mut size = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    if ok.is_err() || size == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..size as usize]);
    Path::new(&full)
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::to_string)
}

/// Enumerates running process executable names once (used only when app rules are configured).
pub fn list_running_process_names() -> Vec<String> {
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            if end > 0 {
                names.push(String::from_utf16_lossy(&entry.szExeFile[..end]));
            }
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    unsafe {
        let _ = CloseHandle(snap);
    }
    names
}

/// Tracks differential CPU usage using `GetSystemTimes`.
#[derive(Debug, Default)]
pub struct CpuSampler {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
}

impl CpuSampler {
    fn ft_to_u64(ft: FILETIME) -> u64 {
        ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
    }

    pub fn sample_percent(&mut self) -> f32 {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
            return 0.0;
        }
        let i = Self::ft_to_u64(idle);
        let k = Self::ft_to_u64(kernel);
        let u = Self::ft_to_u64(user);

        if self.prev_kernel == 0 && self.prev_user == 0 {
            self.prev_idle = i;
            self.prev_kernel = k;
            self.prev_user = u;
            return 0.0;
        }

        let di = i.saturating_sub(self.prev_idle);
        let dk = k.saturating_sub(self.prev_kernel);
        let du = u.saturating_sub(self.prev_user);
        self.prev_idle = i;
        self.prev_kernel = k;
        self.prev_user = u;

        let total = dk + du;
        if total == 0 {
            return 0.0;
        }
        let busy = total.saturating_sub(di);
        ((busy as f64 / total as f64) * 100.0) as f32
    }
}

pub fn sample_system_telemetry(
    cpu_sampler: &mut CpuSampler,
    gpu_name: &str,
    fps: f32,
    decoder_mode: &str,
) -> SystemTelemetry {
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let _ = unsafe { GlobalMemoryStatusEx(&mut mem) };
    let total_mb = mem.ullTotalPhys / (1024 * 1024);
    let avail_mb = mem.ullAvailPhys / (1024 * 1024);
    let used_mb = total_mb.saturating_sub(avail_mb);

    let mut pmc = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let runtime_mb = unsafe {
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb).is_ok() {
            pmc.WorkingSetSize as f32 / (1024.0 * 1024.0)
        } else {
            0.0
        }
    };

    let (on_battery, battery_saver, battery_percent) = read_power_status();

    SystemTelemetry {
        cpu_percent: cpu_sampler.sample_percent(),
        memory_used_mb: used_mb,
        memory_total_mb: total_mb,
        gpu_name: gpu_name.to_string(),
        gpu_percent: None,
        battery_percent,
        on_battery,
        battery_saver,
        runtime_memory_mb: runtime_mb,
        wallpaper_fps: fps,
        decoder_mode: decoder_mode.to_string(),
    }
}

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "PRISMRuntime";

/// Configures per-user logon startup without requiring administrator privileges.
pub fn set_start_with_windows(enabled: bool, runtime_exe: &Path) -> PrismResult<()> {
    let subkey = to_wide(RUN_SUBKEY);
    let name = to_wide(RUN_VALUE);
    let mut hkey = HKEY::default();
    let res = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        )
    };
    if res.is_err() {
        return Err(PrismError::WindowsApi("Failed opening HKCU Run key".into()));
    }

    let op_res = if enabled {
        let cmd = format!("\"{}\" --autostart", runtime_exe.display());
        let wide_cmd = to_wide(&cmd);
        let bytes = unsafe {
            std::slice::from_raw_parts(wide_cmd.as_ptr() as *const u8, wide_cmd.len() * 2)
        };
        unsafe { RegSetValueExW(hkey, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(bytes)) }
    } else {
        unsafe { RegDeleteValueW(hkey, PCWSTR(name.as_ptr())) }
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if enabled && op_res.is_err() {
        return Err(PrismError::WindowsApi(
            "Failed writing Run registry value".into(),
        ));
    }
    Ok(())
}

pub fn is_start_with_windows_enabled() -> bool {
    let subkey = to_wide(RUN_SUBKEY);
    let name = to_wide(RUN_VALUE);
    let mut hkey = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    }
    .is_err()
    {
        return false;
    }
    let mut size = 0u32;
    let exists = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(name.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        )
    }
    .is_ok();
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    exists
}

pub const HOTKEY_PLAY_PAUSE_WALLPAPER: i32 = 1001;
pub const HOTKEY_MUTE_WALLPAPER: i32 = 1002;
pub const HOTKEY_PREV_WALLPAPER: i32 = 1003;
pub const HOTKEY_NEXT_WALLPAPER: i32 = 1004;
pub const HOTKEY_SHOW_MEDIA_FLYOUT: i32 = 1005;

pub fn register_default_hotkeys(hwnd: HWND) {
    let mods = HOT_KEY_MODIFIERS((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT).0);
    unsafe {
        let _ = RegisterHotKey(hwnd, HOTKEY_PLAY_PAUSE_WALLPAPER, mods, b'P' as u32);
        let _ = RegisterHotKey(hwnd, HOTKEY_MUTE_WALLPAPER, mods, b'M' as u32);
        let _ = RegisterHotKey(hwnd, HOTKEY_PREV_WALLPAPER, mods, 0x25); // VK_LEFT
        let _ = RegisterHotKey(hwnd, HOTKEY_NEXT_WALLPAPER, mods, 0x27); // VK_RIGHT
        let _ = RegisterHotKey(hwnd, HOTKEY_SHOW_MEDIA_FLYOUT, mods, b'F' as u32);
    }
}

pub fn unregister_default_hotkeys(hwnd: HWND) {
    for id in [
        HOTKEY_PLAY_PAUSE_WALLPAPER,
        HOTKEY_MUTE_WALLPAPER,
        HOTKEY_PREV_WALLPAPER,
        HOTKEY_NEXT_WALLPAPER,
        HOTKEY_SHOW_MEDIA_FLYOUT,
    ] {
        unsafe {
            let _ = UnregisterHotKey(hwnd, id);
        }
    }
}
