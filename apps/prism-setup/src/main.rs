#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use prism_core::theme::GlassPalette;
use prism_core::{PrismError, PrismResult};
use prism_renderer::d2d::{hit_test, rect_f, D2dFactoryBundle, D2dWindowSurface, TextAlign};
use prism_system::icon::create_prism_hicon;
use prism_system::process::set_start_with_windows;
use prism_system::window::{
    apply_glass_backdrop, apply_rounded_window_region, is_system_dark_mode, BackdropKind,
};
use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryA};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHChangeNotify, ShellLink, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, PostQuitMessage, RegisterClassW, SendMessageW, SetWindowLongPtrW,
    ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HTCAPTION, HTCLIENT,
    ICON_BIG, ICON_SMALL, MSG, SW_SHOWNORMAL, WM_DESTROY, WM_LBUTTONDOWN, WM_MOUSEMOVE,
    WM_NCHITTEST, WM_PAINT, WM_SETICON, WM_SIZE, WNDCLASSW, WS_MINIMIZEBOX, WS_POPUP,
    WS_THICKFRAME,
};

// Embedded release payload (built from release binaries + default configs + samples + notices).
static PAYLOAD_PRISM_EXE: &[u8] = include_bytes!("../../../target/release/PRISM.exe");
static PAYLOAD_RUNTIME_EXE: &[u8] = include_bytes!("../../../target/release/PRISM_Runtime.exe");
static PAYLOAD_MEDIA_EXE: &[u8] = include_bytes!("../../../target/release/PRISM_Media.exe");
static PAYLOAD_ICO: &[u8] = include_bytes!("../../../assets/prism.ico");
static PAYLOAD_LICENSE: &[u8] = include_bytes!("../../../LICENSE");
static PAYLOAD_NOTICES: &[u8] = include_bytes!("../../../THIRD_PARTY_NOTICES.md");
static PAYLOAD_CFG_SETTINGS: &[u8] = include_bytes!("../../../config/settings.json");
static PAYLOAD_CFG_WALLPAPERS: &[u8] = include_bytes!("../../../config/wallpapers.json");
static PAYLOAD_CFG_PLAYLISTS: &[u8] = include_bytes!("../../../config/playlists.json");
static PAYLOAD_CFG_WIDGETS: &[u8] = include_bytes!("../../../config/widgets.json");
static PAYLOAD_CFG_AUTOMATION: &[u8] = include_bytes!("../../../config/automation.json");
static PAYLOAD_SAMPLE_AURORA: &[u8] = include_bytes!("../../../assets/samples/Crystal_Aurora.png");
static PAYLOAD_SAMPLE_HORIZON: &[u8] = include_bytes!("../../../assets/samples/Prism_Horizon.png");

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn default_install_dir() -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    local.join("Programs").join("PRISM")
}

fn user_data_dir() -> PathBuf {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    local.join("PRISM")
}

#[derive(Clone, Copy)]
struct InstallOptions {
    start_menu_shortcut: bool,
    desktop_shortcut: bool,
    start_with_windows: bool,
    launch_after_install: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            start_menu_shortcut: true,
            desktop_shortcut: false,
            start_with_windows: false,
            launch_after_install: true,
        }
    }
}

fn main() {
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--verify-payload") {
        let total = PAYLOAD_PRISM_EXE.len()
            + PAYLOAD_RUNTIME_EXE.len()
            + PAYLOAD_MEDIA_EXE.len()
            + PAYLOAD_ICO.len()
            + PAYLOAD_SAMPLE_AURORA.len()
            + PAYLOAD_SAMPLE_HORIZON.len();
        println!(
            "{{\"ok\":true,\"prism_bytes\":{},\"runtime_bytes\":{},\"media_bytes\":{},\"total_embedded_bytes\":{}}}",
            PAYLOAD_PRISM_EXE.len(),
            PAYLOAD_RUNTIME_EXE.len(),
            PAYLOAD_MEDIA_EXE.len(),
            total
        );
        return;
    }

    let custom_dir = args
        .iter()
        .position(|a| a == "--dir")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);

    if args.iter().any(|a| a == "--uninstall") {
        let purge = args.iter().any(|a| a == "--purge-config");
        let target = custom_dir.unwrap_or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf))
                .unwrap_or_else(default_install_dir)
        });
        let _ = perform_uninstall(&target, purge);
        return;
    }

    if args.iter().any(|a| a == "--silent") {
        let target = custom_dir.unwrap_or_else(default_install_dir);
        let opts = InstallOptions {
            launch_after_install: false,
            ..Default::default()
        };
        if let Err(e) = perform_install(&target, opts) {
            eprintln!("Install failed: {e}");
            std::process::exit(1);
        }
        return;
    }

    let _ = run_wizard(custom_dir.unwrap_or_else(default_install_dir));
}

fn stop_running_prism_processes() {
    for name in ["PRISM.exe", "PRISM.Runtime.exe", "PRISM.Media.exe"] {
        let _ = Command::new("taskkill").args(["/F", "/IM", name]).output();
    }
    std::thread::sleep(std::time::Duration::from_millis(250));
}

fn perform_install(install_dir: &Path, opts: InstallOptions) -> PrismResult<()> {
    stop_running_prism_processes();

    fs::create_dir_all(install_dir)?;
    fs::create_dir_all(install_dir.join("config"))?;
    fs::create_dir_all(install_dir.join("samples"))?;
    fs::create_dir_all(user_data_dir())?;

    fs::write(install_dir.join("PRISM.exe"), PAYLOAD_PRISM_EXE)?;
    fs::write(install_dir.join("PRISM.Runtime.exe"), PAYLOAD_RUNTIME_EXE)?;
    fs::write(install_dir.join("PRISM.Media.exe"), PAYLOAD_MEDIA_EXE)?;
    fs::write(install_dir.join("prism.ico"), PAYLOAD_ICO)?;
    fs::write(install_dir.join("LICENSE"), PAYLOAD_LICENSE)?;
    fs::write(install_dir.join("THIRD_PARTY_NOTICES.md"), PAYLOAD_NOTICES)?;

    fs::write(
        install_dir.join("config").join("settings.json"),
        PAYLOAD_CFG_SETTINGS,
    )?;
    fs::write(
        install_dir.join("config").join("wallpapers.json"),
        PAYLOAD_CFG_WALLPAPERS,
    )?;
    fs::write(
        install_dir.join("config").join("playlists.json"),
        PAYLOAD_CFG_PLAYLISTS,
    )?;
    fs::write(
        install_dir.join("config").join("widgets.json"),
        PAYLOAD_CFG_WIDGETS,
    )?;
    fs::write(
        install_dir.join("config").join("automation.json"),
        PAYLOAD_CFG_AUTOMATION,
    )?;

    fs::write(
        install_dir.join("samples").join("Crystal_Aurora.png"),
        PAYLOAD_SAMPLE_AURORA,
    )?;
    fs::write(
        install_dir.join("samples").join("Prism_Horizon.png"),
        PAYLOAD_SAMPLE_HORIZON,
    )?;

    // Copy self as Uninstall.exe inside install_dir so Apps & Features uninstall works natively.
    let uninstaller_exe = install_dir.join("Uninstall.exe");
    if let Ok(self_exe) = std::env::current_exe() {
        if self_exe != uninstaller_exe {
            let _ = fs::copy(&self_exe, &uninstaller_exe);
        }
    }

    let prism_exe = install_dir.join("PRISM.exe");
    let runtime_exe = install_dir.join("PRISM.Runtime.exe");
    let ico_path = install_dir.join("prism.ico");

    if opts.start_menu_shortcut {
        if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
            let lnk = appdata.join(r"Microsoft\Windows\Start Menu\Programs\PRISM.lnk");
            let _ = create_shortcut(
                &lnk,
                &prism_exe,
                install_dir,
                &ico_path,
                "PRISM Crystal Glass Desktop",
            );
        }
    }

    if opts.desktop_shortcut {
        if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            let lnk = profile.join("Desktop").join("PRISM.lnk");
            let _ = create_shortcut(
                &lnk,
                &prism_exe,
                install_dir,
                &ico_path,
                "PRISM Crystal Glass Desktop",
            );
        }
    }

    let _ = set_start_with_windows(opts.start_with_windows, &runtime_exe);
    register_uninstall_entry(install_dir, &uninstaller_exe, &ico_path);
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }

    if opts.launch_after_install {
        let _ = Command::new(&prism_exe).spawn();
    }

    Ok(())
}

fn perform_uninstall(install_dir: &Path, purge_config: bool) -> PrismResult<()> {
    stop_running_prism_processes();

    if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
        let _ = fs::remove_file(appdata.join(r"Microsoft\Windows\Start Menu\Programs\PRISM.lnk"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        let _ = fs::remove_file(profile.join("Desktop").join("PRISM.lnk"));
    }

    // Remove startup Run entry
    let run_key = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let run_val = to_wide("PRISMRuntime");
    let mut hk = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(run_key.as_ptr()),
            0,
            KEY_WRITE,
            &mut hk,
        )
    }
    .is_ok()
    {
        unsafe {
            let _ = RegDeleteValueW(hk, PCWSTR(run_val.as_ptr()));
            let _ = RegCloseKey(hk);
        }
    }

    // Remove Apps & Features Uninstall entry
    let uninst_key = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PRISMDesktop");
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(uninst_key.as_ptr()));
    }

    if purge_config {
        let _ = fs::remove_dir_all(user_data_dir());
    }

    for f in [
        "PRISM.exe",
        "PRISM.Runtime.exe",
        "PRISM.Media.exe",
        "prism.ico",
        "LICENSE",
        "THIRD_PARTY_NOTICES.md",
    ] {
        let _ = fs::remove_file(install_dir.join(f));
    }
    let _ = fs::remove_dir_all(install_dir.join("config"));
    let _ = fs::remove_dir_all(install_dir.join("samples"));

    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    Ok(())
}

fn create_shortcut(
    lnk_path: &Path,
    target: &Path,
    working_dir: &Path,
    icon: &Path,
    desc: &str,
) -> PrismResult<()> {
    if let Some(parent) = lnk_path.parent() {
        fs::create_dir_all(parent)?;
    }
    unsafe {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| PrismError::WindowsApi(format!("ShellLink CoCreateInstance: {e}")))?;
        let wt = to_wide(&target.to_string_lossy());
        let wd = to_wide(&working_dir.to_string_lossy());
        let wi = to_wide(&icon.to_string_lossy());
        let wdesc = to_wide(desc);
        let _ = sl.SetPath(PCWSTR(wt.as_ptr()));
        let _ = sl.SetWorkingDirectory(PCWSTR(wd.as_ptr()));
        let _ = sl.SetIconLocation(PCWSTR(wi.as_ptr()), 0);
        let _ = sl.SetDescription(PCWSTR(wdesc.as_ptr()));
        let pf: IPersistFile = sl
            .cast()
            .map_err(|e| PrismError::WindowsApi(format!("IPersistFile cast: {e}")))?;
        let wl = to_wide(&lnk_path.to_string_lossy());
        pf.Save(PCWSTR(wl.as_ptr()), true)
            .map_err(|e| PrismError::WindowsApi(format!("Shortcut save: {e}")))?;
    }
    Ok(())
}

fn register_uninstall_entry(install_dir: &Path, uninstaller_exe: &Path, icon_path: &Path) {
    let subkey = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PRISMDesktop");
    let mut hk = HKEY::default();
    let res = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hk,
            None,
        )
    };
    if res.is_err() {
        return;
    }

    let write_sz = |name: &str, val: &str| {
        let wn = to_wide(name);
        let wv = to_wide(val);
        let bytes = unsafe { std::slice::from_raw_parts(wv.as_ptr() as *const u8, wv.len() * 2) };
        unsafe {
            let _ = RegSetValueExW(hk, PCWSTR(wn.as_ptr()), 0, REG_SZ, Some(bytes));
        }
    };
    let write_dword = |name: &str, val: u32| {
        let wn = to_wide(name);
        let bytes = val.to_le_bytes();
        unsafe {
            let _ = RegSetValueExW(hk, PCWSTR(wn.as_ptr()), 0, REG_DWORD, Some(&bytes));
        }
    };

    write_sz("DisplayName", "PRISM Crystal Glass Desktop");
    write_sz("DisplayVersion", "1.0.0");
    write_sz("Publisher", "PRISM Contributors");
    write_sz("InstallLocation", &install_dir.to_string_lossy());
    write_sz("DisplayIcon", &icon_path.to_string_lossy());
    write_sz(
        "UninstallString",
        &format!("\"{}\" --uninstall", uninstaller_exe.display()),
    );
    write_dword("NoModify", 1);
    write_dword("NoRepair", 1);

    unsafe {
        let _ = RegCloseKey(hk);
    }
}

#[derive(Clone)]
enum SetupAction {
    Close,
    BrowseDir,
    ToggleStartMenu,
    ToggleDesktop,
    ToggleStartup,
    ToggleLaunch,
    InstallNow,
    UninstallNow,
}

struct SetupHit {
    rect: D2D_RECT_F,
    action: SetupAction,
}

struct WizardState {
    install_dir: PathBuf,
    opts: InstallOptions,
    status: String,
    installed_ok: bool,
    cursor_x: f32,
    cursor_y: f32,
    hits: Vec<SetupHit>,
    surface: D2dWindowSurface,
    fmt_h1: IDWriteTextFormat,
    fmt_path: IDWriteTextFormat,
    fmt_body: IDWriteTextFormat,
    fmt_btn: IDWriteTextFormat,
}

fn run_wizard(initial_dir: PathBuf) -> PrismResult<()> {
    let w = 640u32;
    let h = 440u32;

    let cls = to_wide("PRISM_SetupWizardWnd");
    let title = to_wide("PRISM 1.0.0 Setup");
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wizard_wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX,
            180,
            140,
            w as i32,
            h as i32,
            None,
            None,
            hinst,
            None,
        )
    }
    .map_err(|e| PrismError::WindowsApi(format!("CreateWindowExW setup: {e}")))?;

    if let Ok(ic) = create_prism_hicon(48) {
        unsafe {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_BIG as usize),
                LPARAM(ic.0 as isize),
            );
        }
    }
    if let Ok(ic) = create_prism_hicon(16) {
        unsafe {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_SMALL as usize),
                LPARAM(ic.0 as isize),
            );
        }
    }

    let mut cr = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut cr);
    }
    let cw = (cr.right - cr.left).max(1) as u32;
    let ch = (cr.bottom - cr.top).max(1) as u32;
    let factories = D2dFactoryBundle::new()?;
    let surface = D2dWindowSurface::new(&factories, hwnd, cw, ch)?;

    let dark = is_system_dark_mode();
    apply_glass_backdrop(
        hwnd,
        dark,
        BackdropKind::Acrylic,
        if dark { 0xB8101820 } else { 0xB8EDF3F8 },
        true,
    );
    apply_rounded_window_region(hwnd, cw, ch, 16);

    let state = Box::new(WizardState {
        install_dir: initial_dir,
        opts: InstallOptions::default(),
        status: "Ready to install PRISM Crystal Glass Desktop (per-user, no admin required)."
            .into(),
        installed_ok: false,
        cursor_x: -1.0,
        cursor_y: -1.0,
        hits: Vec::new(),
        surface,
        fmt_h1: factories.create_single_line_text_format(
            20.0,
            true,
            false,
            TextAlign::Leading,
            true,
        )?,
        fmt_path: factories.create_single_line_text_format(
            13.0,
            false,
            true,
            TextAlign::Leading,
            true,
        )?,
        fmt_body: factories.create_single_line_text_format(
            12.5,
            false,
            false,
            TextAlign::Leading,
            true,
        )?,
        fmt_btn: factories.create_single_line_text_format(
            13.0,
            false,
            true,
            TextAlign::Center,
            true,
        )?,
    });

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
    }

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WizardState;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        if !ptr.is_null() {
            let _ = Box::from_raw(ptr);
        }
    }
    Ok(())
}

fn render_wizard(st: &mut WizardState) {
    let pal = GlassPalette::resolve(
        &prism_core::settings::AppSettings::default(),
        is_system_dark_mode(),
    );
    let w = st.surface.width as f32;
    let h = st.surface.height as f32;
    let cx = st.cursor_x;
    let cy = st.cursor_y;
    let mut hits = Vec::new();

    st.surface.begin_draw(pal.background.with_alpha(0.68));
    st.surface
        .draw_glass_card(rect_f(10.0, 10.0, w - 20.0, h - 20.0), 16.0, &pal, false);

    st.surface.draw_text(
        "PRISM  |  Setup Wizard v1.0.0",
        rect_f(28.0, 22.0, 380.0, 28.0),
        &st.fmt_h1,
        pal.primary_text,
    );
    st.surface.draw_text(
        "Your Desktop. Reimagined in Crystal.",
        rect_f(28.0, 52.0, 380.0, 20.0),
        &st.fmt_body,
        pal.accent,
    );

    let close_r = rect_f(w - 58.0, 22.0, 32.0, 28.0);
    st.surface.fill_rounded_rect(
        close_r,
        8.0,
        if hit_test(close_r, cx, cy) {
            pal.danger.with_alpha(0.55)
        } else {
            pal.glass_overlay
        },
    );
    st.surface.draw_icon_close(close_r, pal.primary_text);
    hits.push(SetupHit {
        rect: close_r,
        action: SetupAction::Close,
    });

    // Install folder card
    let dir_card = rect_f(28.0, 90.0, w - 56.0, 74.0);
    st.surface.draw_glass_card(dir_card, 12.0, &pal, false);
    st.surface.draw_text(
        "INSTALL DIRECTORY",
        rect_f(42.0, 98.0, 240.0, 18.0),
        &st.fmt_body,
        pal.accent,
    );
    st.surface.draw_text(
        &st.install_dir.to_string_lossy(),
        rect_f(42.0, 122.0, w - 188.0, 26.0),
        &st.fmt_path,
        pal.primary_text,
    );
    let browse_r = rect_f(w - 134.0, 118.0, 92.0, 32.0);
    st.surface
        .fill_rounded_rect(browse_r, 8.0, pal.glass_overlay);
    st.surface
        .stroke_rounded_rect(browse_r, 8.0, 1.0, pal.border);
    st.surface
        .draw_text("Browse", browse_r, &st.fmt_btn, pal.primary_text);
    hits.push(SetupHit {
        rect: browse_r,
        action: SetupAction::BrowseDir,
    });

    // Options
    let opts = [
        (
            "Create Start Menu shortcut",
            st.opts.start_menu_shortcut,
            SetupAction::ToggleStartMenu,
        ),
        (
            "Create Desktop shortcut",
            st.opts.desktop_shortcut,
            SetupAction::ToggleDesktop,
        ),
        (
            "Start PRISM Runtime with Windows",
            st.opts.start_with_windows,
            SetupAction::ToggleStartup,
        ),
        (
            "Launch PRISM after installation",
            st.opts.launch_after_install,
            SetupAction::ToggleLaunch,
        ),
    ];
    for (i, (lbl, on, act)) in opts.into_iter().enumerate() {
        let y = 182.0 + i as f32 * 36.0;
        let row = rect_f(28.0, y, w - 56.0, 30.0);
        st.surface.fill_rounded_rect(
            row,
            8.0,
            if on {
                pal.accent.with_alpha(0.18)
            } else {
                pal.glass_overlay
            },
        );
        st.surface
            .stroke_rounded_rect(row, 8.0, 1.0, if on { pal.accent } else { pal.border });
        st.surface.draw_text(
            &format!("[{}]  {}", if on { "x" } else { " " }, lbl),
            rect_f(42.0, y, w - 84.0, 30.0),
            &st.fmt_body,
            pal.primary_text,
        );
        hits.push(SetupHit {
            rect: row,
            action: act,
        });
    }

    // Status message
    st.surface.draw_text(
        &st.status,
        rect_f(28.0, h - 104.0, w - 56.0, 24.0),
        &st.fmt_body,
        if st.installed_ok {
            pal.success
        } else {
            pal.secondary_text
        },
    );

    // Action buttons
    let inst_r = rect_f(w - 190.0, h - 66.0, 162.0, 38.0);
    st.surface
        .fill_rounded_rect(inst_r, 10.0, pal.accent.with_alpha(0.35));
    st.surface
        .stroke_rounded_rect(inst_r, 10.0, 1.0, pal.accent);
    st.surface.draw_text(
        if st.installed_ok {
            "Reinstall / Close"
        } else {
            "Install PRISM"
        },
        inst_r,
        &st.fmt_btn,
        pal.primary_text,
    );
    hits.push(SetupHit {
        rect: inst_r,
        action: if st.installed_ok {
            SetupAction::Close
        } else {
            SetupAction::InstallNow
        },
    });

    let uninst_r = rect_f(28.0, h - 66.0, 140.0, 38.0);
    st.surface
        .fill_rounded_rect(uninst_r, 10.0, pal.glass_overlay);
    st.surface
        .stroke_rounded_rect(uninst_r, 10.0, 1.0, pal.border);
    st.surface
        .draw_text("Uninstall", uninst_r, &st.fmt_btn, pal.primary_text);
    hits.push(SetupHit {
        rect: uninst_r,
        action: SetupAction::UninstallNow,
    });

    let _ = st.surface.end_draw();
    st.hits = hits;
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

fn browse_folder(hwnd: HWND) -> Option<PathBuf> {
    let title = to_wide("Select PRISM Installation Folder");
    let mut disp = [0u16; 260];
    let mut path_buf = [0u16; 1024];
    unsafe {
        let shell32 = LoadLibraryA(windows::core::s!("shell32.dll")).ok()?;
        let p_browse = GetProcAddress(shell32, windows::core::s!("SHBrowseForFolderW"))?;
        let p_path = GetProcAddress(shell32, windows::core::s!("SHGetPathFromIDListW"))?;
        type FBrowse = unsafe extern "system" fn(*mut BrowseInfoW) -> *mut core::ffi::c_void;
        type FPath = unsafe extern "system" fn(*const core::ffi::c_void, *mut u16) -> i32;
        let f_browse: FBrowse = std::mem::transmute(p_browse);
        let f_path: FPath = std::mem::transmute(p_path);

        let mut bi = BrowseInfoW {
            hwnd_owner: hwnd.0 as isize,
            pidl_root: std::ptr::null(),
            psz_display_name: disp.as_mut_ptr(),
            lpsz_title: title.as_ptr(),
            ul_flags: 0x0041,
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
            Some(PathBuf::from(String::from_utf16_lossy(&path_buf[..len])).join("PRISM"))
        }
    }
}

unsafe extern "system" fn wizard_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WizardState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;
    match msg {
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
            let mut cr = RECT::default();
            let _ = GetClientRect(hwnd, &mut cr);
            if pt.y < 60 && pt.x < cr.right - 72 {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            st.surface.resize(w, h);
            apply_rounded_window_region(hwnd, w, h, 16);
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            st.cursor_x = (lparam.0 & 0xFFFF) as i16 as f32;
            st.cursor_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            if let Some(hit) = st.hits.iter().rev().find(|h| hit_test(h.rect, x, y)) {
                match hit.action.clone() {
                    SetupAction::Close => {
                        PostQuitMessage(0);
                        return LRESULT(0);
                    }
                    SetupAction::BrowseDir => {
                        if let Some(dir) = browse_folder(hwnd) {
                            st.install_dir = dir;
                        }
                    }
                    SetupAction::ToggleStartMenu => {
                        st.opts.start_menu_shortcut = !st.opts.start_menu_shortcut
                    }
                    SetupAction::ToggleDesktop => {
                        st.opts.desktop_shortcut = !st.opts.desktop_shortcut
                    }
                    SetupAction::ToggleStartup => {
                        st.opts.start_with_windows = !st.opts.start_with_windows
                    }
                    SetupAction::ToggleLaunch => {
                        st.opts.launch_after_install = !st.opts.launch_after_install
                    }
                    SetupAction::InstallNow => match perform_install(&st.install_dir, st.opts) {
                        Ok(()) => {
                            st.installed_ok = true;
                            st.status =
                                format!("Installed cleanly to {}", st.install_dir.display());
                        }
                        Err(e) => st.status = format!("Install error: {e}"),
                    },
                    SetupAction::UninstallNow => match perform_uninstall(&st.install_dir, false) {
                        Ok(()) => {
                            st.installed_ok = false;
                            st.status = "Uninstalled PRISM (user config preserved).".into();
                        }
                        Err(e) => st.status = format!("Uninstall error: {e}"),
                    },
                }
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            render_wizard(st);
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
