use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: isize,
    h_instance: isize,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: usize,
    lp_template_name: *const u16,
    pv_reserved: *mut core::ffi::c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

/// Opens the native Windows file picker for images, GIFs, and video wallpapers.
pub fn pick_wallpaper_files(owner: HWND) -> Vec<PathBuf> {
    let mut filter: Vec<u16> = "Wallpaper Media (*.mp4;*.mkv;*.webm;*.mov;*.avi;*.wmv;*.gif;*.png;*.jpg;*.webp;*.bmp)\0*.mp4;*.m4v;*.mov;*.mkv;*.webm;*.avi;*.wmv;*.gif;*.png;*.jpg;*.jpeg;*.bmp;*.webp\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let mut buf = vec![0u16; 16384];
    let title = to_wide("Import Wallpapers into PRISM");

    unsafe {
        let Ok(dll) = LoadLibraryA(windows::core::s!("comdlg32.dll")) else {
            return Vec::new();
        };
        let Some(proc) = GetProcAddress(dll, windows::core::s!("GetOpenFileNameW")) else {
            return Vec::new();
        };
        type GetOpenFn = unsafe extern "system" fn(*mut OpenFileNameW) -> i32;
        let get_open: GetOpenFn = std::mem::transmute(proc);

        let mut ofn = OpenFileNameW {
            l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner: owner.0 as isize,
            h_instance: 0,
            lpstr_filter: filter.as_mut_ptr(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: buf.as_mut_ptr(),
            n_max_file: buf.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title.as_ptr(),
            // OFN_EXPLORER | OFN_ALLOWMULTISELECT | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
            flags: 0x0008_0000 | 0x0000_0200 | 0x0000_1000 | 0x0000_0800 | 0x0000_0008,
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: std::ptr::null(),
            l_cust_data: 0,
            lpfn_hook: 0,
            lp_template_name: std::ptr::null(),
            pv_reserved: std::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };

        if get_open(&mut ofn) == 0 {
            return Vec::new();
        }
    }

    // Parse single-file or null-separated multi-select buffer.
    let mut parts = Vec::new();
    let mut start = 0usize;
    while start < buf.len() {
        let len = buf[start..].iter().position(|&c| c == 0).unwrap_or(0);
        if len == 0 {
            break;
        }
        parts.push(String::from_utf16_lossy(&buf[start..start + len]));
        start += len + 1;
    }

    if parts.len() <= 1 {
        parts.into_iter().map(PathBuf::from).collect()
    } else {
        let dir = PathBuf::from(&parts[0]);
        parts[1..].iter().map(|name| dir.join(name)).collect()
    }
}

#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: isize,
    pidl_root: *const core::ffi::c_void,
    psz_display_name: *mut u16,
    lpsz_title: *const u16,
    ul_flags: u32,
    lpfn: usize,
    l_param: isize,
    i_image: i32,
}

/// Opens the native Windows folder picker (`SHBrowseForFolderW`).
pub fn pick_wallpaper_folder(owner: HWND) -> Option<PathBuf> {
    let title = to_wide("Select Wallpaper Folder to Import");
    let mut display = [0u16; 260];
    let mut path_buf = [0u16; 1024];

    unsafe {
        let Ok(shell32) = LoadLibraryA(windows::core::s!("shell32.dll")) else {
            return None;
        };
        let browse_proc = GetProcAddress(shell32, windows::core::s!("SHBrowseForFolderW"))?;
        let path_proc = GetProcAddress(shell32, windows::core::s!("SHGetPathFromIDListW"))?;
        type BrowseFn = unsafe extern "system" fn(*mut BrowseInfoW) -> *mut core::ffi::c_void;
        type GetPathFn = unsafe extern "system" fn(*const core::ffi::c_void, *mut u16) -> i32;

        let f_browse: BrowseFn = std::mem::transmute(browse_proc);
        let f_path: GetPathFn = std::mem::transmute(path_proc);

        let mut bi = BrowseInfoW {
            hwnd_owner: owner.0 as isize,
            pidl_root: std::ptr::null(),
            psz_display_name: display.as_mut_ptr(),
            lpsz_title: title.as_ptr(),
            ul_flags: 0x0041, // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
            lpfn: 0,
            l_param: 0,
            i_image: 0,
        };
        let pidl = f_browse(&mut bi);
        if pidl.is_null() {
            return None;
        }
        let ok = f_path(pidl, path_buf.as_mut_ptr());
        windows::Win32::System::Com::CoTaskMemFree(Some(pidl));
        if ok == 0 {
            return None;
        }
        let len = path_buf.iter().position(|&c| c == 0).unwrap_or(0);
        if len == 0 {
            None
        } else {
            Some(PathBuf::from(String::from_utf16_lossy(&path_buf[..len])))
        }
    }
}

pub fn open_folder_in_explorer(dir: &Path) {
    let op = to_wide("open");
    let target = to_wide(&dir.to_string_lossy());
    unsafe {
        let _ = ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(target.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}
