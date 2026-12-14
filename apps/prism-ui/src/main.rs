#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod dialogs;
mod render;
mod state;

use crate::render::UiRenderer;
use crate::state::{NavPage, UiAction, UiAppState};
use prism_config::{ConfigPaths, PrismConfigBundle};
use prism_core::logging::{init_logger, LogLevel};
use prism_core::theme::GlassPalette;
use prism_core::{log_error, log_info, PrismResult};
use prism_renderer::d2d::{hit_test, D2dFactoryBundle, D2dWindowSurface};
use prism_system::icon::create_prism_hicon;
use prism_system::window::{
    apply_glass_backdrop, apply_rounded_window_region, is_system_dark_mode,
    set_window_always_on_top, BackdropKind,
};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{SetWindowRgn, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, IsZoomed, KillTimer, PostQuitMessage, RegisterClassW,
    SendMessageW, SetTimer, SetWindowLongPtrW, ShowWindow, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT,
    HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, ICON_BIG, ICON_SMALL, MINMAXINFO, MSG, SIZE_MINIMIZED,
    SW_SHOWNORMAL, WM_CHAR, WM_DESTROY, WM_DROPFILES, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT, WM_SETICON, WM_SIZE, WM_TIMER, WNDCLASSW,
    WS_CLIPCHILDREN, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_THICKFRAME,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

struct WindowHost {
    state: UiAppState,
    surface: D2dWindowSurface,
    renderer: UiRenderer,
    should_quit: bool,
}

fn main() {
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let paths = ConfigPaths::resolve();
    init_logger("prism-ui", Some(paths.logs_dir.clone()), LogLevel::Info);

    let mut initial_page = NavPage::Dashboard;
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--page") {
        if let Some(p) = args.get(pos + 1).and_then(|s| NavPage::from_arg(s)) {
            initial_page = p;
        }
    }

    if let Err(e) = run_ui(paths, initial_page) {
        log_error!("PRISM.exe fatal error: {e}");
    }
}

fn run_ui(paths: ConfigPaths, initial_page: NavPage) -> PrismResult<()> {
    let mut cfg = PrismConfigBundle::load(paths)?;
    let mons = prism_monitor::enumerate_monitors();
    let work = mons.first().map(|m| m.work_rect()).unwrap_or(RECT {
        left: 0,
        top: 0,
        right: 1280,
        bottom: 800,
    });
    let work_w = (work.right - work.left).max(860) as u32;
    let work_h = (work.bottom - work.top).max(600) as u32;

    let w = cfg
        .settings
        .window_width
        .clamp(850, work_w.saturating_sub(24).max(850));
    let h = cfg
        .settings
        .window_height
        .clamp(580, work_h.saturating_sub(24).max(580));
    let def_x = work.left + ((work_w as i32 - w as i32) / 2).max(0);
    let def_y = work.top + ((work_h as i32 - h as i32) / 2).max(0);
    let x = cfg
        .settings
        .window_x
        .unwrap_or(def_x)
        .clamp(work.left, (work.right - w as i32).max(work.left));
    let y = cfg
        .settings
        .window_y
        .unwrap_or(def_y)
        .clamp(work.top, (work.bottom - h as i32).max(work.top));

    // Seed bundled sample wallpapers if library is empty so users can preview immediately.
    if cfg.wallpapers.items.is_empty() {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for candidate_dir in [dir.join("samples"), dir.join("assets\\samples")] {
                    if candidate_dir.exists() {
                        if let Ok(entries) = std::fs::read_dir(&candidate_dir) {
                            for ent in entries.flatten() {
                                let p = ent.path();
                                if let Some(kind) =
                                    prism_core::wallpaper::WallpaperKind::from_path(&p)
                                {
                                    let id = format!(
                                        "sample_{}",
                                        p.file_stem().and_then(|s| s.to_str()).unwrap_or("wall")
                                    );
                                    let mut item = prism_core::wallpaper::WallpaperItem::new(
                                        id.clone(),
                                        &p,
                                        kind,
                                        1,
                                    );
                                    if let Ok(img) =
                                        prism_media::wic::decode_static_image(&p, Some((320, 180)))
                                    {
                                        let thumb =
                                            cfg.paths.thumbnails_dir.join(format!("{id}.png"));
                                        let _ = prism_media::wic::save_bgra_as_png(
                                            &thumb, img.width, img.height, &img.bgra,
                                        );
                                        item.thumbnail_path =
                                            Some(thumb.to_string_lossy().to_string());
                                        item.width = 1920;
                                        item.height = 1080;
                                    }
                                    cfg.wallpapers.add_or_update(item);
                                }
                            }
                            let _ = cfg.save_wallpapers();
                        }
                        break;
                    }
                }
            }
        }
    }

    let cls = to_wide("PRISM_MainGlassWnd");
    let title = to_wide("PRISM");
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(main_wnd_proc),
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
            WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_CLIPCHILDREN,
            x,
            y,
            w as i32,
            h as i32,
            None,
            None,
            hinst,
            None,
        )
    }
    .map_err(|e| prism_core::PrismError::WindowsApi(format!("CreateWindowExW PRISM.exe: {e}")))?;

    if let Ok(icon_big) = create_prism_hicon(48) {
        unsafe {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_BIG as usize),
                LPARAM(icon_big.0 as isize),
            );
        }
    }
    if let Ok(icon_sm) = create_prism_hicon(16) {
        unsafe {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_SMALL as usize),
                LPARAM(icon_sm.0 as isize),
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
    let renderer = UiRenderer::new(&factories)?;
    let state = UiAppState::new(cfg, initial_page);

    let sys_dark = is_system_dark_mode();
    let pal = GlassPalette::resolve(&state.cfg.settings, sys_dark);
    apply_glass_backdrop(
        hwnd,
        pal.is_dark,
        if state.cfg.settings.disable_transparency {
            BackdropKind::None
        } else {
            BackdropKind::Acrylic
        },
        if pal.is_dark { 0xB8101820 } else { 0xB8EDF3F8 },
        true,
    );
    apply_rounded_window_region(hwnd, cw, ch, 16);

    let host = Box::new(WindowHost {
        state,
        surface,
        renderer,
        should_quit: false,
    });
    set_window_always_on_top(hwnd, host.state.cfg.settings.main_window_always_on_top);
    let host_ptr = Box::into_raw(host);

    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, host_ptr as isize);
        DragAcceptFiles(hwnd, true);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetTimer(hwnd, 1, 250, None);
    }

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe {
        let _ = KillTimer(hwnd, 1);
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowHost;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        if !ptr.is_null() {
            let mut hbox = Box::from_raw(ptr);
            let mut wr = RECT::default();
            if GetWindowRect(hwnd, &mut wr).is_ok() {
                hbox.state.cfg.settings.window_x = Some(wr.left);
                hbox.state.cfg.settings.window_y = Some(wr.top);
                hbox.state.cfg.settings.window_width = (wr.right - wr.left).max(850) as u32;
                hbox.state.cfg.settings.window_height = (wr.bottom - wr.top).max(580) as u32;
                let _ = hbox.state.cfg.save_settings();
            }
        }
    }

    log_info!("PRISM.exe exited cleanly (0 MB UI footprint)");
    Ok(())
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowHost;
    if ptr.is_null() {
        if msg == WM_GETMINMAXINFO {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            mmi.ptMinTrackSize = POINT { x: 850, y: 580 };
            return LRESULT(0);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let host = &mut *ptr;
    match msg {
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
            mmi.ptMinTrackSize = POINT { x: 850, y: 580 };
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
            let mut cr = RECT::default();
            let _ = GetClientRect(hwnd, &mut cr);
            let border = 6;
            let top = pt.y < border;
            let left = pt.x < border;
            let right = pt.x >= cr.right - border;
            let bottom = pt.y >= cr.bottom - border;
            if top && left {
                return LRESULT(HTTOPLEFT as isize);
            }
            if top && right {
                return LRESULT(HTTOPRIGHT as isize);
            }
            if bottom && left {
                return LRESULT(HTBOTTOMLEFT as isize);
            }
            if bottom && right {
                return LRESULT(HTBOTTOMRIGHT as isize);
            }
            if left {
                return LRESULT(HTLEFT as isize);
            }
            if right {
                return LRESULT(HTRIGHT as isize);
            }
            if top {
                return LRESULT(HTTOP as isize);
            }
            if bottom {
                return LRESULT(HTBOTTOM as isize);
            }
            // Allow dragging custom titlebar outside top-right Always-on-Top & window control buttons.
            if pt.y < 44 && pt.x < cr.right - 290 {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_SIZE => {
            if wparam.0 as u32 != SIZE_MINIMIZED {
                let w = (lparam.0 & 0xFFFF) as u32;
                let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
                host.surface.resize(w, h);
                if IsZoomed(hwnd).as_bool() {
                    let _ = SetWindowRgn(hwnd, None, true);
                } else {
                    apply_rounded_window_region(hwnd, w, h, 16);
                }
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            host.state.cursor_x = (lparam.0 & 0xFFFF) as i16 as f32;
            host.state.cursor_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as f32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            if let Some(hit) = host
                .state
                .hit_rects
                .iter()
                .rev()
                .find(|h| hit_test(h.rect, x, y))
            {
                let action = hit.action.clone();
                if host.state.execute(hwnd, action) {
                    host.should_quit = true;
                    PostQuitMessage(0);
                    return LRESULT(0);
                }
                let pal = GlassPalette::resolve(&host.state.cfg.settings, is_system_dark_mode());
                apply_glass_backdrop(
                    hwnd,
                    pal.is_dark,
                    if host.state.cfg.settings.disable_transparency {
                        BackdropKind::None
                    } else {
                        BackdropKind::Acrylic
                    },
                    if pal.is_dark { 0xB8101820 } else { 0xB8EDF3F8 },
                    true,
                );
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if host.state.search_focused {
                let ch = char::from_u32(wparam.0 as u32).unwrap_or('\0');
                if ch == '\u{8}' {
                    host.state.search_query.pop();
                } else if !ch.is_control() && host.state.search_query.len() < 48 {
                    host.state.search_query.push(ch);
                }
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            // Keyboard page switching 1..9 or Escape clears search
            if wparam.0 == 0x1B && host.state.search_focused {
                host.state.search_focused = false;
                host.state.search_query.clear();
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            } else if !host.state.search_focused && wparam.0 == 0x09 {
                let all = NavPage::all();
                let pos = all.iter().position(|&p| p == host.state.page).unwrap_or(0);
                let _ = host
                    .state
                    .execute(hwnd, UiAction::SelectPage(all[(pos + 1) % all.len()]));
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_DROPFILES => {
            let hdrop = HDROP(wparam.0 as *mut _);
            let count = DragQueryFileW(hdrop, u32::MAX, None);
            let mut paths = Vec::with_capacity(count as usize);
            for i in 0..count {
                let mut buf = [0u16; 512];
                let len = DragQueryFileW(hdrop, i, Some(&mut buf));
                if len > 0 {
                    paths.push(PathBuf::from(String::from_utf16_lossy(
                        &buf[..len as usize],
                    )));
                }
            }
            DragFinish(hdrop);
            if !paths.is_empty() {
                host.state.import_paths(&paths);
                host.state.page = NavPage::Wallpapers;
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            host.state.refresh_status();
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_PAINT => {
            let pal = GlassPalette::resolve(&host.state.cfg.settings, is_system_dark_mode());
            host.renderer
                .render(&mut host.surface, &mut host.state, &pal);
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
