use prism_core::{PrismError, PrismResult};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, SetForegroundWindow,
    TrackPopupMenu, HICON, MF_CHECKED, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RIGHTBUTTON, WM_APP,
};

pub const WM_TRAY_CALLBACK: u32 = WM_APP + 42;

pub const TRAY_CMD_OPEN_PRISM: usize = 2001;
pub const TRAY_CMD_TOGGLE_WALLPAPER: usize = 2002;
pub const TRAY_CMD_NEXT_WALLPAPER: usize = 2003;
pub const TRAY_CMD_MEDIA_PLAY_PAUSE: usize = 2004;
pub const TRAY_CMD_MEDIA_NEXT: usize = 2005;
pub const TRAY_CMD_MEDIA_PREV: usize = 2006;
pub const TRAY_CMD_OPEN_SETTINGS: usize = 2007;
pub const TRAY_CMD_PERF_ULTRA: usize = 2008;
pub const TRAY_CMD_PERF_BALANCED: usize = 2009;
pub const TRAY_CMD_PERF_PERFORMANCE: usize = 2010;
pub const TRAY_CMD_EXIT: usize = 2099;

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub struct TrayIcon {
    hwnd: HWND,
    id: u32,
    icon: HICON,
    added: bool,
}

impl TrayIcon {
    pub fn new(hwnd: HWND, icon: HICON, tooltip: &str) -> PrismResult<Self> {
        let mut tray = Self {
            hwnd,
            id: 1,
            icon,
            added: false,
        };
        tray.add(tooltip)?;
        Ok(tray)
    }

    fn make_nid(&self, tooltip: &str) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: self.id,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_CALLBACK,
            hIcon: self.icon,
            ..Default::default()
        };
        let wide = to_wide(tooltip);
        let max_len = nid.szTip.len().saturating_sub(1);
        let n = wide.len().min(max_len);
        nid.szTip[..n].copy_from_slice(&wide[..n]);
        nid
    }

    fn add(&mut self, tooltip: &str) -> PrismResult<()> {
        let nid = self.make_nid(tooltip);
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool() {
            return Err(PrismError::WindowsApi(
                "Shell_NotifyIconW(NIM_ADD) failed".into(),
            ));
        }
        self.added = true;
        Ok(())
    }

    pub fn update_tooltip(&self, tooltip: &str) {
        if !self.added {
            return;
        }
        let nid = self.make_nid(tooltip);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn show_context_menu(
        &self,
        wallpaper_paused: bool,
        perf_mode_index: u8,
        media_summary: Option<&str>,
    ) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let append_str = |id: usize, text: &str, checked: bool| {
                let w = to_wide(text);
                let flags = MF_STRING
                    | if checked {
                        MF_CHECKED
                    } else {
                        Default::default()
                    };
                let _ = AppendMenuW(menu, flags, id, windows::core::PCWSTR(w.as_ptr()));
            };

            append_str(TRAY_CMD_OPEN_PRISM, "Open PRISM", false);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            append_str(
                TRAY_CMD_TOGGLE_WALLPAPER,
                if wallpaper_paused {
                    "Resume Wallpaper"
                } else {
                    "Pause Wallpaper"
                },
                false,
            );
            append_str(TRAY_CMD_NEXT_WALLPAPER, "Next Wallpaper", false);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);

            if let Some(summary) = media_summary {
                append_str(
                    TRAY_CMD_MEDIA_PLAY_PAUSE,
                    &format!("Media: {summary}"),
                    false,
                );
            } else {
                append_str(TRAY_CMD_MEDIA_PLAY_PAUSE, "Media: Play / Pause", false);
            }
            append_str(TRAY_CMD_MEDIA_PREV, "Media: Previous Track", false);
            append_str(TRAY_CMD_MEDIA_NEXT, "Media: Next Track", false);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);

            append_str(
                TRAY_CMD_PERF_ULTRA,
                "Mode: Ultra Saver",
                perf_mode_index == 0,
            );
            append_str(
                TRAY_CMD_PERF_BALANCED,
                "Mode: Balanced",
                perf_mode_index == 1,
            );
            append_str(
                TRAY_CMD_PERF_PERFORMANCE,
                "Mode: Performance",
                perf_mode_index == 2,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);

            append_str(TRAY_CMD_OPEN_SETTINGS, "Settings", false);
            append_str(TRAY_CMD_EXIT, "Exit PRISM", false);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.added {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: self.id,
                ..Default::default()
            };
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.added = false;
        }
        if !self.icon.0.is_null() {
            unsafe {
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}
