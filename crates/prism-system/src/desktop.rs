use prism_core::{log_info, log_warn, PrismError, PrismResult};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetParent, GetWindowRect,
    SendMessageTimeoutW, SetParent, SetWindowPos, ShowWindow, SystemParametersInfoW, HWND_BOTTOM,
    SMTO_NORMAL, SPIF_SENDCHANGE, SPI_SETDESKWALLPAPER, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Manages attachment of a borderless wallpaper host window behind desktop icons (`Progman`/`WorkerW`).
#[derive(Debug, Clone)]
pub struct DesktopHost {
    progman: HWND,
    worker_w: HWND,
}

impl DesktopHost {
    /// Discovers or spawns the desktop `WorkerW` layer behind `SHELLDLL_DefView`.
    pub fn discover() -> PrismResult<Self> {
        let progman_cls = to_wide("Progman");
        let progman = unsafe { FindWindowW(PCWSTR(progman_cls.as_ptr()), None) }
            .map_err(|e| PrismError::WindowsApi(format!("FindWindowW(Progman) failed: {e}")))?;

        // Ask Explorer to create the WorkerW behind desktop icons (0x052C).
        let mut result: usize = 0;
        unsafe {
            let _ = SendMessageTimeoutW(
                progman,
                0x052C,
                WPARAM(0x0000_000D),
                LPARAM(0x0000_0001),
                SMTO_NORMAL,
                1000,
                Some(&mut result),
            );
            let _ = SendMessageTimeoutW(
                progman,
                0x052C,
                WPARAM(0),
                LPARAM(0),
                SMTO_NORMAL,
                1000,
                Some(&mut result),
            );
        }

        let worker_w = find_worker_w(progman);
        if worker_w.0.is_null() {
            log_warn!("WorkerW not found; falling back to Progman parenting");
        } else {
            log_info!("Discovered desktop WorkerW host {:?}", worker_w);
        }

        Ok(Self { progman, worker_w })
    }

    pub fn host_hwnd(&self) -> HWND {
        if !self.worker_w.0.is_null() {
            self.worker_w
        } else {
            self.progman
        }
    }

    /// Parents `child` to the desktop host and places it cleanly at the bottom of Z-order.
    pub fn attach(&self, child: HWND, rect: RECT) -> PrismResult<()> {
        let target = self.host_hwnd();
        unsafe {
            let _ = SetParent(child, target);
            let _ = SetWindowPos(
                child,
                HWND_BOTTOM,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(child, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }

    /// Re-verifies parent/Z-order after Explorer restarts, unlock, or `EVENT_OBJECT_REORDER`.
    pub fn ensure_attached(&mut self, child: HWND, rect: RECT) -> PrismResult<()> {
        let current_parent = unsafe { GetParent(child) }.unwrap_or(HWND(std::ptr::null_mut()));
        let expected = self.host_hwnd();
        let mut cur_rect = RECT::default();
        let _ = unsafe { GetWindowRect(child, &mut cur_rect) };

        if current_parent != expected || self.worker_w.0.is_null() {
            *self = Self::discover()?;
            return self.attach(child, rect);
        }

        unsafe {
            let _ = SetWindowPos(
                child,
                HWND_BOTTOM,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            );
        }
        Ok(())
    }

    /// Triggers Explorer to repaint the static Windows wallpaper after stopping live playback.
    pub fn restore_static_wallpaper() {
        unsafe {
            let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, None, SPIF_SENDCHANGE);
        }
    }
}

struct EnumWorkerState {
    worker_w: HWND,
    defview_cls: Vec<u16>,
    worker_cls: Vec<u16>,
}

fn find_worker_w(progman: HWND) -> HWND {
    let defview_cls = to_wide("SHELLDLL_DefView");
    let worker_cls = to_wide("WorkerW");

    // Windows 11 24H2+ `raised-progman` may place WorkerW directly as a child of Progman.
    if let Ok(child_worker) =
        unsafe { FindWindowExW(progman, None, PCWSTR(worker_cls.as_ptr()), None) }
    {
        if !child_worker.0.is_null() {
            return child_worker;
        }
    }

    let mut state = EnumWorkerState {
        worker_w: HWND(std::ptr::null_mut()),
        defview_cls,
        worker_cls,
    };

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam.0 as *mut EnumWorkerState);
        let defview = FindWindowExW(hwnd, None, PCWSTR(state.defview_cls.as_ptr()), None);
        if let Ok(dv) = defview {
            if !dv.0.is_null() {
                // The WorkerW sibling immediately after the window hosting SHELLDLL_DefView is behind icons.
                if let Ok(next_worker) = FindWindowExW(
                    HWND(std::ptr::null_mut()),
                    hwnd,
                    PCWSTR(state.worker_cls.as_ptr()),
                    None,
                ) {
                    if !next_worker.0.is_null() {
                        state.worker_w = next_worker;
                        return BOOL(0);
                    }
                }
            }
        }
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut state as *mut _ as isize));
    }

    if !state.worker_w.0.is_null() {
        let mut cls = [0u16; 64];
        let len = unsafe { GetClassNameW(state.worker_w, &mut cls) };
        if len > 0 {
            return state.worker_w;
        }
    }
    HWND(std::ptr::null_mut())
}
