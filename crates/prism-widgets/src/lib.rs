//! Optional floating Crystal Glass desktop widgets (Media, Wallpaper, System Status, Clock)
//! and supported Taskbar Compact Media & Wallpaper widget (docked near taskbar without shell injection).

use prism_core::media::{MediaPlaybackStatus, MediaSessionInfo};
use prism_core::settings::{AppSettings, TaskbarPillPosition, VisualizerStyle};
use prism_core::theme::GlassPalette;
use prism_core::widgets::{SystemTelemetry, WidgetConfig, WidgetKind, WidgetStore};
use prism_core::{PrismError, PrismResult};
use prism_monitor::MonitorInfo;
use prism_renderer::d2d::{hit_test, rect_f, D2dFactoryBundle, D2dWindowSurface, TextAlign};
use prism_system::window::{
    apply_glass_backdrop, apply_rounded_window_region, set_window_always_on_top, BackdropKind,
};
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::{Arc, Mutex};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, GetWindowRect,
    RegisterClassW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HWND_BOTTOM, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn is_taskbar_autohide() -> bool {
    let mut abd = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd) };
    (state & ABS_AUTOHIDE as usize) != 0
}

fn frosted_widget_palette(pal: &GlassPalette) -> GlassPalette {
    let mut out = *pal;
    out.glass_surface = pal.glass_surface.with_alpha(pal.glass_surface.a.max(0.84));
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetAction {
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    WallpaperTogglePause,
    WallpaperNext,
    OpenPrism,
}

#[derive(Debug, Clone)]
pub struct WidgetRenderData {
    pub media: MediaSessionInfo,
    pub wallpaper_title: String,
    pub wallpaper_paused: bool,
    pub telemetry: SystemTelemetry,
    pub spectrum: [f32; 16],
    pub taskbar_visualizer: bool,
    pub visualizer_style: VisualizerStyle,
}

struct HitZone {
    rect: D2D_RECT_F,
    action: WidgetAction,
}

struct SharedWidgetState {
    actions: VecDeque<WidgetAction>,
    hit_zones: Vec<HitZone>,
    locked: bool,
    dragging: bool,
    drag_start_screen_x: i32,
    drag_start_screen_y: i32,
    drag_win_x: i32,
    drag_win_y: i32,
    moved_pos: Option<(i32, i32)>,
}

struct WidgetHost {
    id: String,
    kind: WidgetKind,
    hwnd: HWND,
    surface: D2dWindowSurface,
    state: Arc<Mutex<SharedWidgetState>>,
}

impl Drop for WidgetHost {
    fn drop(&mut self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let ptr =
                    GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *const Mutex<SharedWidgetState>;
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                if !ptr.is_null() {
                    let _ = Arc::from_raw(ptr);
                }
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

pub struct WidgetManager {
    hosts: Vec<WidgetHost>,
    taskbar_host: Option<WidgetHost>,
    fmt_title: IDWriteTextFormat,
    fmt_sub: IDWriteTextFormat,
    fmt_big: IDWriteTextFormat,
    fmt_btn: IDWriteTextFormat,
    fmt_gauge_val: IDWriteTextFormat,
    fmt_gauge_lbl: IDWriteTextFormat,
    class_registered: bool,
}

impl WidgetManager {
    pub fn new(factories: &D2dFactoryBundle) -> PrismResult<Self> {
        let fmt_title = factories.create_single_line_text_format(
            14.0,
            false,
            true,
            TextAlign::Leading,
            true,
        )?;
        let fmt_sub = factories.create_single_line_text_format(
            12.0,
            false,
            false,
            TextAlign::Leading,
            true,
        )?;
        let fmt_big = factories.create_single_line_text_format(
            28.0,
            true,
            false,
            TextAlign::Leading,
            true,
        )?;
        let fmt_btn =
            factories.create_single_line_text_format(12.5, false, true, TextAlign::Center, true)?;
        let fmt_gauge_val =
            factories.create_single_line_text_format(11.5, true, false, TextAlign::Center, true)?;
        let fmt_gauge_lbl =
            factories.create_single_line_text_format(10.5, false, true, TextAlign::Center, true)?;
        Ok(Self {
            hosts: Vec::new(),
            taskbar_host: None,
            fmt_title,
            fmt_sub,
            fmt_big,
            fmt_btn,
            fmt_gauge_val,
            fmt_gauge_lbl,
            class_registered: false,
        })
    }

    fn ensure_class(&mut self) -> Vec<u16> {
        let cls = to_wide("PRISM_GlassWidgetWnd");
        if !self.class_registered {
            let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(widget_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            unsafe {
                let _ = RegisterClassW(&wc);
            }
            self.class_registered = true;
        }
        cls
    }

    #[allow(clippy::too_many_arguments)]
    fn create_host(
        &mut self,
        factories: &D2dFactoryBundle,
        id: &str,
        kind: WidgetKind,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        opacity: f32,
        locked: bool,
        topmost: bool,
        corner_radius: i32,
    ) -> PrismResult<WidgetHost> {
        let cls = self.ensure_class();
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let title = to_wide("PRISM Widget");
        let ex_style = WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_LAYERED
            | if topmost {
                WS_EX_TOPMOST
            } else {
                Default::default()
            };

        let w_clamped = w.max(120);
        let h_clamped = h.max(40);
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                x,
                y,
                w_clamped as i32,
                h_clamped as i32,
                None,
                None,
                hinst,
                None,
            )
        }
        .map_err(|e| PrismError::WindowsApi(format!("CreateWindowExW widget failed: {e}")))?;

        let state = Arc::new(Mutex::new(SharedWidgetState {
            actions: VecDeque::new(),
            hit_zones: Vec::new(),
            locked,
            dragging: false,
            drag_start_screen_x: 0,
            drag_start_screen_y: 0,
            drag_win_x: x,
            drag_win_y: y,
            moved_pos: None,
        }));
        let ptr = Arc::into_raw(state.clone()) as isize;
        let alpha = (opacity.clamp(0.25, 1.0) * 255.0).round() as u8;

        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
            let _ = SetWindowPos(
                hwnd,
                if topmost { HWND_TOPMOST } else { HWND_BOTTOM },
                x,
                y,
                w_clamped as i32,
                h_clamped as i32,
                SWP_NOACTIVATE,
            );
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        apply_glass_backdrop(hwnd, true, BackdropKind::Acrylic, 0xCC201810, true);
        apply_rounded_window_region(hwnd, w_clamped, h_clamped, corner_radius);
        let surface = D2dWindowSurface::new(factories, hwnd, w_clamped, h_clamped)?;
        Ok(WidgetHost {
            id: id.to_string(),
            kind,
            hwnd,
            surface,
            state,
        })
    }

    pub fn sync_config(
        &mut self,
        factories: &D2dFactoryBundle,
        settings: &AppSettings,
        store: &WidgetStore,
        monitors: &[MonitorInfo],
    ) -> PrismResult<()> {
        if !settings.widgets_enabled {
            self.hosts.clear();
        } else {
            self.hosts
                .retain(|h| store.widgets.iter().any(|w| w.id == h.id && w.enabled));
            for cfg in &store.widgets {
                if !cfg.enabled {
                    continue;
                }
                if let Some(existing) = self.hosts.iter_mut().find(|h| h.id == cfg.id) {
                    if let Ok(mut st) = existing.state.lock() {
                        st.locked = cfg.locked;
                    }
                    let cw = cfg.width.max(120);
                    let ch = cfg.height.max(40);
                    if cw != existing.surface.width || ch != existing.surface.height {
                        existing.surface.resize(cw, ch);
                        unsafe {
                            let _ = SetWindowPos(
                                existing.hwnd,
                                None,
                                0,
                                0,
                                cw as i32,
                                ch as i32,
                                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
                            );
                        }
                        apply_rounded_window_region(existing.hwnd, cw, ch, 14);
                    }
                    let topmost = settings.widgets_always_on_top || !cfg.always_on_desktop;
                    set_window_always_on_top(existing.hwnd, topmost);
                    if !topmost {
                        unsafe {
                            let _ = SetWindowPos(
                                existing.hwnd,
                                HWND_BOTTOM,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                            );
                        }
                    }
                    let alpha = (cfg.opacity.clamp(0.25, 1.0) * 255.0).round() as u8;
                    unsafe {
                        let _ = SetLayeredWindowAttributes(
                            existing.hwnd,
                            COLORREF(0),
                            alpha,
                            LWA_ALPHA,
                        );
                    }
                } else {
                    let host = self.create_host(
                        factories,
                        &cfg.id,
                        cfg.kind,
                        cfg.x,
                        cfg.y,
                        cfg.width,
                        cfg.height,
                        cfg.opacity,
                        cfg.locked,
                        settings.widgets_always_on_top || !cfg.always_on_desktop,
                        14,
                    )?;
                    self.hosts.push(host);
                }
            }
        }

        // Optional taskbar compact media & visualizer pill docked cleanly near taskbar.
        if settings.taskbar_widget_enabled {
            let work = monitors
                .first()
                .map(MonitorInfo::work_rect)
                .unwrap_or(RECT {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1040,
                });
            let tw = if settings.taskbar_visualizer_enabled {
                386u32
            } else {
                310u32
            };
            let th = 42u32;
            let tx = match settings.taskbar_pill_position {
                TaskbarPillPosition::Left => work.left + 12,
                TaskbarPillPosition::Center => work.left + (work.right - work.left - tw as i32) / 2,
                TaskbarPillPosition::Right => work.right - tw as i32 - 12,
            };
            // Avoid collision with auto-hide Windows taskbar when revealed.
            let bottom_gap = if is_taskbar_autohide() { 50 } else { 6 };
            let ty = work.bottom - th as i32 - bottom_gap;

            if let Some(tb) = &mut self.taskbar_host {
                let resized = tw != tb.surface.width || th != tb.surface.height;
                tb.surface.resize(tw, th);
                unsafe {
                    let _ = SetWindowPos(
                        tb.hwnd,
                        HWND_TOPMOST,
                        tx,
                        ty,
                        tw as i32,
                        th as i32,
                        SWP_NOACTIVATE,
                    );
                }
                if resized {
                    apply_rounded_window_region(tb.hwnd, tw, th, 20);
                }
            } else {
                let host = self.create_host(
                    factories,
                    "taskbar_compact_widget",
                    WidgetKind::MediaPlayer,
                    tx,
                    ty,
                    tw,
                    th,
                    0.96,
                    true,
                    true,
                    20,
                )?;
                self.taskbar_host = Some(host);
            }
        } else {
            self.taskbar_host = None;
        }
        Ok(())
    }

    pub fn hide_all(&self) {
        for h in &self.hosts {
            unsafe {
                let _ = ShowWindow(h.hwnd, SW_HIDE);
            }
        }
        if let Some(tb) = &self.taskbar_host {
            unsafe {
                let _ = ShowWindow(tb.hwnd, SW_HIDE);
            }
        }
    }

    pub fn drain_actions(&mut self, store: &mut WidgetStore) -> (Vec<WidgetAction>, bool) {
        let mut out = Vec::new();
        let mut positions_changed = false;

        for host in &self.hosts {
            if let Ok(mut st) = host.state.lock() {
                out.extend(st.actions.drain(..));
                if let Some((nx, ny)) = st.moved_pos.take() {
                    if let Some(cfg) = store.widgets.iter_mut().find(|w| w.id == host.id) {
                        cfg.x = nx;
                        cfg.y = ny;
                        positions_changed = true;
                    }
                }
            }
        }
        if let Some(tb) = &self.taskbar_host {
            if let Ok(mut st) = tb.state.lock() {
                out.extend(st.actions.drain(..));
            }
        }
        (out, positions_changed)
    }

    pub fn render_all(&mut self, pal: &GlassPalette, store: &WidgetStore, data: &WidgetRenderData) {
        for host in &mut self.hosts {
            let cfg = store.widgets.iter().find(|w| w.id == host.id);
            render_widget_host(
                host,
                pal,
                cfg,
                data,
                &self.fmt_title,
                &self.fmt_sub,
                &self.fmt_big,
                &self.fmt_btn,
                &self.fmt_gauge_val,
                &self.fmt_gauge_lbl,
            );
        }
        if let Some(tb) = &mut self.taskbar_host {
            render_taskbar_pill(tb, pal, data, &self.fmt_title, &self.fmt_sub);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_widget_host(
    host: &mut WidgetHost,
    pal: &GlassPalette,
    cfg: Option<&WidgetConfig>,
    data: &WidgetRenderData,
    fmt_title: &IDWriteTextFormat,
    fmt_sub: &IDWriteTextFormat,
    fmt_big: &IDWriteTextFormat,
    fmt_btn: &IDWriteTextFormat,
    fmt_gauge_val: &IDWriteTextFormat,
    fmt_gauge_lbl: &IDWriteTextFormat,
) {
    let w = host.surface.width as f32;
    let h = host.surface.height as f32;
    let mut zones = Vec::new();
    let widget_pal = frosted_widget_palette(pal);

    host.surface
        .begin_draw(widget_pal.background.with_alpha(0.08));
    host.surface
        .draw_glass_card(rect_f(1.0, 1.0, w - 2.0, h - 2.0), 14.0, &widget_pal, false);

    match host.kind {
        WidgetKind::MediaPlayer => {
            let title = if data.media.title.is_empty() {
                "No Media Playing"
            } else {
                &data.media.title
            };
            host.surface.draw_text(
                "MEDIA",
                rect_f(14.0, 10.0, 100.0, 16.0),
                fmt_sub,
                widget_pal.accent,
            );
            host.surface.draw_text(
                title,
                rect_f(14.0, 27.0, w - 28.0, 22.0),
                fmt_title,
                widget_pal.primary_text,
            );
            host.surface.draw_text(
                &data.media.artist,
                rect_f(14.0, 50.0, w - 28.0, 18.0),
                fmt_sub,
                widget_pal.secondary_text,
            );

            let b1 = rect_f(14.0, h - 38.0, 62.0, 26.0);
            let b2 = rect_f(86.0, h - 38.0, 72.0, 26.0);
            let b3 = rect_f(168.0, h - 38.0, 62.0, 26.0);
            let playing = data.media.status == MediaPlaybackStatus::Playing;
            for (r, act) in [
                (b1, WidgetAction::MediaPrev),
                (b2, WidgetAction::MediaPlayPause),
                (b3, WidgetAction::MediaNext),
            ] {
                host.surface
                    .fill_rounded_rect(r, 8.0, widget_pal.glass_overlay);
                host.surface
                    .stroke_rounded_rect(r, 8.0, 1.0, widget_pal.border);
                match act {
                    WidgetAction::MediaPrev => {
                        host.surface.draw_icon_prev(r, widget_pal.primary_text)
                    }
                    WidgetAction::MediaPlayPause => {
                        if playing {
                            host.surface.draw_icon_pause(r, widget_pal.primary_text);
                        } else {
                            host.surface.draw_icon_play(r, widget_pal.primary_text);
                        }
                    }
                    WidgetAction::MediaNext => {
                        host.surface.draw_icon_next(r, widget_pal.primary_text)
                    }
                    _ => {}
                }
                zones.push(HitZone {
                    rect: r,
                    action: act,
                });
            }
        }
        WidgetKind::WallpaperController => {
            host.surface.draw_text(
                "WALLPAPER",
                rect_f(14.0, 10.0, 120.0, 16.0),
                fmt_sub,
                widget_pal.accent,
            );
            host.surface.draw_text(
                &data.wallpaper_title,
                rect_f(14.0, 28.0, w - 28.0, 22.0),
                fmt_title,
                widget_pal.primary_text,
            );
            let b1 = rect_f(14.0, h - 38.0, 92.0, 26.0);
            let b2 = rect_f(116.0, h - 38.0, 82.0, 26.0);
            let b3 = rect_f(208.0, h - 38.0, 92.0, 26.0);
            for (r, lbl, act) in [
                (
                    b1,
                    if data.wallpaper_paused {
                        "Resume"
                    } else {
                        "Pause"
                    },
                    WidgetAction::WallpaperTogglePause,
                ),
                (b2, "Next", WidgetAction::WallpaperNext),
                (b3, "PRISM", WidgetAction::OpenPrism),
            ] {
                host.surface
                    .fill_rounded_rect(r, 8.0, widget_pal.glass_overlay);
                host.surface
                    .stroke_rounded_rect(r, 8.0, 1.0, widget_pal.border);
                host.surface
                    .draw_text(lbl, r, fmt_btn, widget_pal.primary_text);
                zones.push(HitZone {
                    rect: r,
                    action: act,
                });
            }
        }
        WidgetKind::SystemStatus => {
            host.surface.draw_text(
                "SYSTEM STATUS",
                rect_f(14.0, 10.0, 160.0, 16.0),
                fmt_sub,
                widget_pal.accent,
            );
            let fps_txt = format!("{:.0} FPS", data.telemetry.wallpaper_fps);
            host.surface.draw_text(
                &fps_txt,
                rect_f(w - 86.0, 10.0, 72.0, 16.0),
                fmt_gauge_lbl,
                widget_pal.secondary_text,
            );

            let slot_w = (w - 28.0) / 3.0;
            let radius = ((h - 54.0) * 0.36).clamp(18.0, 26.0);
            let cy = (h * 0.53).clamp(48.0, h - radius - 22.0);

            let cpu_ratio = (data.telemetry.cpu_percent / 100.0).clamp(0.0, 1.0);
            let cpu_val = format!("{:.0}%", data.telemetry.cpu_percent);
            host.surface.draw_circular_gauge(
                14.0 + slot_w * 0.5,
                cy,
                radius,
                cpu_ratio,
                "CPU",
                &cpu_val,
                fmt_gauge_val,
                fmt_gauge_lbl,
                &widget_pal,
            );

            let ram_ratio = if data.telemetry.memory_total_mb > 0 {
                (data.telemetry.memory_used_mb as f32 / data.telemetry.memory_total_mb as f32)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let ram_val = format!("{:.0}%", ram_ratio * 100.0);
            host.surface.draw_circular_gauge(
                14.0 + slot_w * 1.5,
                cy,
                radius,
                ram_ratio,
                "RAM",
                &ram_val,
                fmt_gauge_val,
                fmt_gauge_lbl,
                &widget_pal,
            );

            let (gpu_ratio, gpu_val, gpu_lbl) = if let Some(gpu_pct) = data.telemetry.gpu_percent {
                (
                    (gpu_pct / 100.0).clamp(0.0, 1.0),
                    format!("{:.0}%", gpu_pct),
                    "GPU",
                )
            } else {
                (
                    (data.telemetry.runtime_memory_mb / 256.0).clamp(0.04, 1.0),
                    format!("{:.0}M", data.telemetry.runtime_memory_mb),
                    "App Mem",
                )
            };
            host.surface.draw_circular_gauge(
                14.0 + slot_w * 2.5,
                cy,
                radius,
                gpu_ratio,
                gpu_lbl,
                &gpu_val,
                fmt_gauge_val,
                fmt_gauge_lbl,
                &widget_pal,
            );
        }
        WidgetKind::GlassClock => {
            let lt = unsafe { GetLocalTime() };
            let use_24h = cfg.map_or(false, |c| c.clock_24h);
            let time_str = if use_24h {
                format!("{:02}:{:02}", lt.wHour, lt.wMinute)
            } else {
                let ampm = if lt.wHour >= 12 { "PM" } else { "AM" };
                let h12 = match lt.wHour % 12 {
                    0 => 12,
                    v => v,
                };
                format!("{h12}:{:02} {ampm}", lt.wMinute)
            };
            let weekday = match lt.wDayOfWeek {
                0 => "Sun",
                1 => "Mon",
                2 => "Tue",
                3 => "Wed",
                4 => "Thu",
                5 => "Fri",
                _ => "Sat",
            };
            let month = match lt.wMonth {
                1 => "Jan",
                2 => "Feb",
                3 => "Mar",
                4 => "Apr",
                5 => "May",
                6 => "Jun",
                7 => "Jul",
                8 => "Aug",
                9 => "Sep",
                10 => "Oct",
                11 => "Nov",
                _ => "Dec",
            };
            let date_str = format!("{weekday}, {month} {} • {:04}", lt.wDay, lt.wYear);
            host.surface.draw_text(
                &time_str,
                rect_f(20.0, 16.0, w - 40.0, 44.0),
                fmt_big,
                widget_pal.primary_text,
            );
            host.surface.draw_text(
                &date_str,
                rect_f(20.0, 64.0, w - 40.0, 22.0),
                fmt_sub,
                widget_pal.accent,
            );
        }
    }

    let _ = host.surface.end_draw();
    if let Ok(mut st) = host.state.lock() {
        st.hit_zones = zones;
    }
}

fn render_taskbar_pill(
    host: &mut WidgetHost,
    pal: &GlassPalette,
    data: &WidgetRenderData,
    fmt_title: &IDWriteTextFormat,
    fmt_sub: &IDWriteTextFormat,
) {
    let w = host.surface.width as f32;
    let h = host.surface.height as f32;
    let mut zones = Vec::new();
    let widget_pal = frosted_widget_palette(pal);

    host.surface
        .begin_draw(widget_pal.background.with_alpha(0.08));
    host.surface
        .draw_glass_card(rect_f(1.0, 1.0, w - 2.0, h - 2.0), 20.0, &widget_pal, false);

    let label = if data.media.title.is_empty() {
        data.wallpaper_title.as_str()
    } else {
        data.media.title.as_str()
    };
    let text_w = if data.taskbar_visualizer {
        150.0
    } else {
        164.0
    };
    host.surface.draw_text(
        label,
        rect_f(16.0, 4.0, text_w, 20.0),
        fmt_title,
        widget_pal.primary_text,
    );
    host.surface.draw_text(
        &data.media.artist,
        rect_f(16.0, 22.0, text_w, 16.0),
        fmt_sub,
        widget_pal.secondary_text,
    );

    if data.taskbar_visualizer && w > 340.0 {
        let bar_slot = 72.0 / 12.0;
        for (i, &lvl) in data.spectrum.iter().take(12).enumerate() {
            let amp = lvl.clamp(0.10, 1.0);
            let bh = 22.0 * amp;
            let bx = 176.0 + i as f32 * bar_slot;
            let by = match data.visualizer_style {
                VisualizerStyle::Mirror => 10.0 + (22.0 - bh) * 0.5,
                _ => 32.0 - bh,
            };
            host.surface.fill_rounded_rect(
                rect_f(bx, by, 4.0, bh),
                1.5,
                widget_pal.accent.with_alpha(0.5 + amp * 0.48),
            );
        }
    }

    let ctrl_x = w - 122.0;
    let b1 = rect_f(ctrl_x, 8.0, 32.0, 26.0);
    let b2 = rect_f(ctrl_x + 36.0, 8.0, 36.0, 26.0);
    let b3 = rect_f(ctrl_x + 76.0, 8.0, 32.0, 26.0);
    let playing = data.media.status == MediaPlaybackStatus::Playing;
    for (r, act) in [
        (b1, WidgetAction::MediaPrev),
        (b2, WidgetAction::MediaPlayPause),
        (b3, WidgetAction::MediaNext),
    ] {
        host.surface
            .fill_rounded_rect(r, 8.0, widget_pal.glass_overlay);
        host.surface
            .stroke_rounded_rect(r, 8.0, 1.0, widget_pal.border);
        match act {
            WidgetAction::MediaPrev => host.surface.draw_icon_prev(r, widget_pal.primary_text),
            WidgetAction::MediaPlayPause => {
                if playing {
                    host.surface.draw_icon_pause(r, widget_pal.primary_text);
                } else {
                    host.surface.draw_icon_play(r, widget_pal.primary_text);
                }
            }
            WidgetAction::MediaNext => host.surface.draw_icon_next(r, widget_pal.primary_text),
            _ => {}
        }
        zones.push(HitZone {
            rect: r,
            action: act,
        });
    }
    let _ = host.surface.end_draw();
    if let Ok(mut st) = host.state.lock() {
        st.hit_zones = zones;
    }
}

unsafe extern "system" fn widget_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Mutex<SharedWidgetState>;
    if !ptr.is_null() {
        let state = &*ptr;
        match msg {
            WM_LBUTTONDOWN => {
                let lx = (lparam.0 & 0xFFFF) as i16 as f32;
                let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                if let Ok(mut st) = state.lock() {
                    if let Some(hit) = st.hit_zones.iter().find(|z| hit_test(z.rect, lx, ly)) {
                        let act = hit.action;
                        st.actions.push_back(act);
                    } else if !st.locked {
                        let mut pt = windows::Win32::Foundation::POINT::default();
                        let mut r = RECT::default();
                        let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
                        let _ = GetWindowRect(hwnd, &mut r);
                        st.dragging = true;
                        st.drag_start_screen_x = pt.x;
                        st.drag_start_screen_y = pt.y;
                        st.drag_win_x = r.left;
                        st.drag_win_y = r.top;
                        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetCapture(hwnd);
                    }
                }
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                if let Ok(st) = state.lock() {
                    if st.dragging {
                        let mut pt = windows::Win32::Foundation::POINT::default();
                        let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
                        let nx = st.drag_win_x + (pt.x - st.drag_start_screen_x);
                        let ny = st.drag_win_y + (pt.y - st.drag_start_screen_y);
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            nx,
                            ny,
                            0,
                            0,
                            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
                        );
                    }
                }
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                if let Ok(mut st) = state.lock() {
                    if st.dragging {
                        st.dragging = false;
                        let mut r = RECT::default();
                        if GetWindowRect(hwnd, &mut r).is_ok() {
                            st.moved_pos = Some((r.left, r.top));
                        }
                        let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                    }
                }
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
