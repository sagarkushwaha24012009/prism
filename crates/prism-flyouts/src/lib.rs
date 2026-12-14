//! Independent floating Crystal Clear Glass flyout windows:
//! Media (with live Audio Visualizer & Seekbar), Up Next, Lock Keys,
//! Volume Mixer (Master + Per-App), Brightness, and Wallpaper Controls.

use prism_core::media::{
    format_duration_ms, BrightnessState, FlyoutKind, FlyoutStateMachine, LockKeysState,
    MediaPlaybackStatus, MediaSessionInfo, RepeatMode, VolumeState,
};
use prism_core::settings::{AppSettings, FlyoutPosition, MediaFlyoutLayout, VisualizerStyle};
use prism_core::theme::GlassPalette;
use prism_core::{PrismError, PrismResult};
use prism_monitor::MonitorInfo;
use prism_renderer::d2d::{
    ease_out_cubic, hit_test, rect_f, D2dFactoryBundle, D2dWindowSurface, TextAlign,
};
use prism_system::window::{
    apply_glass_backdrop, apply_rounded_window_region, set_window_always_on_top, BackdropKind,
};
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::{Arc, Mutex};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowLongPtrW,
    RegisterClassW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA, HWND_TOP, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE,
    SW_HIDE, SW_SHOWNOACTIVATE, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FlyoutAction {
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaShuffle,
    MediaRepeat,
    MediaSeek(f32),
    TogglePin,
    TogglePersistent,
    Dismiss,
    VolumeDown,
    VolumeUp,
    VolumeMute,
    AppVolDown(u32),
    AppVolUp(u32),
    AppToggleMute(u32),
    BrightnessDown,
    BrightnessUp,
    WallpaperTogglePause,
    WallpaperNext,
    WallpaperToggleMute,
}

#[derive(Debug, Clone)]
pub struct FlyoutSnapshot {
    pub media: MediaSessionInfo,
    pub lock_keys: LockKeysState,
    pub volume: VolumeState,
    pub brightness: BrightnessState,
    pub wallpaper_title: String,
    pub wallpaper_paused: bool,
    pub wallpaper_muted: bool,
    pub spectrum: [f32; 16],
}

enum HitKind {
    Action(FlyoutAction),
    SeekBar(D2D_RECT_F),
}

struct HitZone {
    rect: D2D_RECT_F,
    kind: HitKind,
}

struct SharedFlyoutEvents {
    actions: VecDeque<FlyoutAction>,
    cursor_x: f32,
    cursor_y: f32,
    hit_zones: Vec<HitZone>,
}

pub struct FlyoutWindow {
    hwnd: HWND,
    surface: D2dWindowSurface,
    fmt_title: IDWriteTextFormat,
    fmt_sub: IDWriteTextFormat,
    fmt_small: IDWriteTextFormat,
    fmt_small_center: IDWriteTextFormat,
    fmt_btn: IDWriteTextFormat,
    pub state: FlyoutStateMachine,
    anim_progress: f32,
    events: Arc<Mutex<SharedFlyoutEvents>>,
    cached_art: Option<(String, ID2D1Bitmap)>,
}

impl FlyoutWindow {
    pub fn new(factories: &D2dFactoryBundle, settings: &AppSettings) -> PrismResult<Self> {
        let cls = to_wide("PRISM_GlassFlyoutWnd");
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(flyout_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let events = Arc::new(Mutex::new(SharedFlyoutEvents {
            actions: VecDeque::new(),
            cursor_x: -1.0,
            cursor_y: -1.0,
            hit_zones: Vec::new(),
        }));
        let ptr = Arc::into_raw(events.clone()) as isize;

        let title = to_wide("PRISM Flyout");
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                100,
                100,
                396,
                172,
                None,
                None,
                hinst,
                None,
            )
        }
        .map_err(|e| PrismError::WindowsApi(format!("CreateWindowExW flyout failed: {e}")))?;

        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr);
            let _ = SetLayeredWindowAttributes(
                hwnd,
                windows::Win32::Foundation::COLORREF(0),
                255,
                LWA_ALPHA,
            );
        }
        apply_glass_backdrop(hwnd, true, BackdropKind::Acrylic, 0xCC201810, true);
        apply_rounded_window_region(hwnd, 396, 172, 14);

        let surface = D2dWindowSurface::new(factories, hwnd, 396, 172)?;
        let fmt_title = factories.create_single_line_text_format(
            15.0,
            false,
            true,
            TextAlign::Leading,
            true,
        )?;
        let fmt_sub = factories.create_single_line_text_format(
            12.5,
            false,
            false,
            TextAlign::Leading,
            true,
        )?;
        let fmt_small = factories.create_single_line_text_format(
            11.0,
            false,
            false,
            TextAlign::Leading,
            true,
        )?;
        let fmt_small_center =
            factories.create_single_line_text_format(11.0, false, true, TextAlign::Center, true)?;
        let fmt_btn =
            factories.create_single_line_text_format(12.5, false, true, TextAlign::Center, true)?;

        let mut state = FlyoutStateMachine::new(FlyoutKind::Media, settings.flyout_timeout_ms);
        state.persistent = settings.flyout_persistent;

        Ok(Self {
            hwnd,
            surface,
            fmt_title,
            fmt_sub,
            fmt_small,
            fmt_small_center,
            fmt_btn,
            state,
            anim_progress: 0.0,
            events,
            cached_art: None,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn set_art_pixels(&mut self, key: &str, w: u32, h: u32, bgra: &[u8]) {
        if self.cached_art.as_ref().map_or(false, |(k, _)| k == key) {
            return;
        }
        if let Ok(bmp) = self.surface.create_bitmap_bgra(w, h, bgra) {
            self.cached_art = Some((key.to_string(), bmp));
        }
    }

    /// Clears cached album art so fallback placeholder renders when no media/artwork exists.
    pub fn clear_art(&mut self) {
        self.cached_art = None;
    }

    pub fn trigger(
        &mut self,
        kind: FlyoutKind,
        now_ms: u64,
        settings: &AppSettings,
        monitors: &[MonitorInfo],
        app_count: usize,
    ) {
        self.state.timeout_ms = settings.flyout_timeout_ms.clamp(500, 60_000);
        self.state.persistent = settings.flyout_persistent;
        self.state.trigger(kind, now_ms);
        self.anim_progress = if settings.animations && !settings.reduce_motion {
            0.05
        } else {
            1.0
        };
        let (w, h) = dimensions_for(kind, settings, app_count);
        let (x, y) = compute_flyout_origin(settings, monitors, w, h);
        self.surface.resize(w, h);
        let z_order = if settings.flyouts_always_on_top {
            HWND_TOPMOST
        } else {
            HWND_TOP
        };
        unsafe {
            let _ = SetWindowPos(self.hwnd, z_order, x, y, w as i32, h as i32, SWP_NOACTIVATE);
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        let radius_px = if kind == FlyoutKind::LockKeys { 26 } else { 14 };
        apply_rounded_window_region(self.hwnd, w, h, radius_px);
    }

    pub fn hide(&mut self) {
        self.state.force_dismiss();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn drain_actions(&self) -> Vec<FlyoutAction> {
        if let Ok(mut ev) = self.events.lock() {
            ev.actions.drain(..).collect()
        } else {
            Vec::new()
        }
    }

    pub fn update_and_draw(
        &mut self,
        now_ms: u64,
        settings: &AppSettings,
        pal: &GlassPalette,
        snap: &FlyoutSnapshot,
        mouse_clicked_outside: bool,
    ) {
        if !self.state.visible {
            return;
        }

        self.state.timeout_ms = settings.flyout_timeout_ms.clamp(500, 60_000);
        self.state.persistent = settings.flyout_persistent;

        if mouse_clicked_outside && !self.state.pinned && !self.cursor_inside() {
            self.hide();
            return;
        }

        if self.state.should_auto_hide(now_ms) {
            self.hide();
            return;
        }

        // Resize dynamically if Volume Mixer apps count changes while open.
        if self.state.active_kind == FlyoutKind::Volume {
            let (dw, dh) =
                dimensions_for(FlyoutKind::Volume, settings, snap.volume.app_volumes.len());
            if dh != self.surface.height {
                self.surface.resize(dw, dh);
                unsafe {
                    let _ = SetWindowPos(
                        self.hwnd,
                        if settings.flyouts_always_on_top {
                            HWND_TOPMOST
                        } else {
                            HWND_TOP
                        },
                        0,
                        0,
                        dw as i32,
                        dh as i32,
                        SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE,
                    );
                }
                apply_rounded_window_region(self.hwnd, dw, dh, 14);
            }
        }
        set_window_always_on_top(self.hwnd, settings.flyouts_always_on_top);

        if self.anim_progress < 1.0 {
            self.anim_progress = (self.anim_progress + 0.18).min(1.0);
        }
        let alpha = (ease_out_cubic(self.anim_progress) * 255.0).round() as u8;
        unsafe {
            let _ = SetLayeredWindowAttributes(
                self.hwnd,
                windows::Win32::Foundation::COLORREF(0),
                alpha.max(24),
                LWA_ALPHA,
            );
        }

        apply_glass_backdrop(
            self.hwnd,
            pal.is_dark,
            if settings.disable_transparency {
                BackdropKind::None
            } else {
                BackdropKind::Acrylic
            },
            if pal.is_dark { 0xCC201810 } else { 0xCCF5F1EA },
            true,
        );

        self.render(settings, pal, snap);
    }

    fn cursor_inside(&self) -> bool {
        let mut pt = POINT::default();
        let mut r = windows::Win32::Foundation::RECT::default();
        unsafe {
            if GetCursorPos(&mut pt).is_err()
                || windows::Win32::UI::WindowsAndMessaging::GetWindowRect(self.hwnd, &mut r)
                    .is_err()
            {
                return false;
            }
        }
        pt.x >= r.left && pt.x <= r.right && pt.y >= r.top && pt.y <= r.bottom
    }

    fn render(&mut self, settings: &AppSettings, pal: &GlassPalette, snap: &FlyoutSnapshot) {
        let w = self.surface.width as f32;
        let h = self.surface.height as f32;

        let (cx, cy) = self
            .events
            .lock()
            .map(|e| (e.cursor_x, e.cursor_y))
            .unwrap_or((-1.0, -1.0));

        let mut zones = Vec::new();
        let clear = pal.background.with_alpha(0.08);
        self.surface.begin_draw(clear);

        let outer = rect_f(1.0, 1.0, w - 2.0, h - 2.0);
        let card_radius = if self.state.active_kind == FlyoutKind::LockKeys {
            26.0
        } else {
            14.0
        };
        self.surface.draw_glass_card(outer, card_radius, pal, false);

        // Custom timer badge (clickable -> TogglePersistent) + vector Pin + vector Close pills top-right
        let timer_badge = if self.state.pinned {
            "Pinned".to_string()
        } else if self.state.persistent {
            "Stay Open".to_string()
        } else {
            format!("{:.1}s", settings.flyout_timeout_ms as f32 / 1000.0)
        };
        let badge_r = rect_f(w - 134.0, 10.0, 68.0, 20.0);
        let badge_active = self.state.persistent || self.state.pinned;
        let badge_bg = if badge_active {
            pal.accent.with_alpha(0.34)
        } else if hit_test(badge_r, cx, cy) {
            pal.glass_overlay.with_alpha(0.35)
        } else {
            pal.glass_overlay
        };
        self.surface.fill_rounded_rect(badge_r, 6.0, badge_bg);
        if badge_active {
            self.surface
                .stroke_rounded_rect(badge_r, 6.0, 1.0, pal.accent.with_alpha(0.75));
        }
        self.surface.draw_text(
            &timer_badge,
            badge_r,
            &self.fmt_small_center,
            pal.primary_text,
        );
        zones.push(HitZone {
            rect: badge_r,
            kind: HitKind::Action(FlyoutAction::TogglePersistent),
        });

        let pin_r = rect_f(w - 60.0, 10.0, 24.0, 20.0);
        let close_r = rect_f(w - 32.0, 10.0, 22.0, 20.0);
        let pin_col = if self.state.pinned {
            pal.accent.with_alpha(0.38)
        } else if hit_test(pin_r, cx, cy) {
            pal.glass_overlay.with_alpha(0.35)
        } else {
            pal.glass_overlay
        };
        self.surface.fill_rounded_rect(pin_r, 6.0, pin_col);
        if self.state.pinned {
            self.surface
                .stroke_rounded_rect(pin_r, 6.0, 1.0, pal.accent.with_alpha(0.75));
        }
        self.surface.draw_icon_pin(
            pin_r,
            if self.state.pinned {
                pal.accent
            } else {
                pal.primary_text
            },
            self.state.pinned,
        );
        self.surface.fill_rounded_rect(
            close_r,
            6.0,
            if hit_test(close_r, cx, cy) {
                pal.danger.with_alpha(0.45)
            } else {
                pal.glass_overlay
            },
        );
        self.surface.draw_icon_close(close_r, pal.primary_text);
        zones.push(HitZone {
            rect: pin_r,
            kind: HitKind::Action(FlyoutAction::TogglePin),
        });
        zones.push(HitZone {
            rect: close_r,
            kind: HitKind::Action(FlyoutAction::Dismiss),
        });

        match self.state.active_kind {
            FlyoutKind::Media => {
                let layout = settings.media_flyout_layout;
                let art_sz = if layout == MediaFlyoutLayout::Compact {
                    54.0
                } else {
                    72.0
                };
                let art_r = rect_f(14.0, 14.0, art_sz, art_sz);
                self.surface
                    .fill_rounded_rect(art_r, 10.0, pal.glass_overlay);
                if let Some((_, bmp)) = &self.cached_art {
                    self.surface.draw_bitmap(bmp, art_r, 1.0);
                } else {
                    self.surface.draw_icon_play(art_r, pal.accent);
                }
                self.surface
                    .stroke_rounded_rect(art_r, 10.0, 1.0, pal.border);

                let text_x = 14.0 + art_sz + 12.0;
                let text_w = (w - text_x - 144.0).max(80.0);
                self.surface.draw_text(
                    &snap.media.source_display_name,
                    rect_f(text_x, 11.0, text_w, 18.0),
                    &self.fmt_small,
                    pal.accent,
                );
                let title = if snap.media.title.is_empty() {
                    "No Active Media"
                } else {
                    &snap.media.title
                };
                self.surface.draw_text(
                    title,
                    rect_f(text_x, 31.0, w - text_x - 16.0, 22.0),
                    &self.fmt_title,
                    pal.primary_text,
                );
                let artist = if snap.media.artist.is_empty() {
                    &snap.media.album
                } else {
                    &snap.media.artist
                };
                self.surface.draw_text(
                    artist,
                    rect_f(text_x, 53.0, w - text_x - 16.0, 18.0),
                    &self.fmt_sub,
                    pal.secondary_text,
                );

                // Live Audio Spectrum Visualizer
                let mut prog_y = if layout == MediaFlyoutLayout::Compact {
                    78.0
                } else {
                    96.0
                };
                if layout == MediaFlyoutLayout::Visualizer {
                    let vis_r = rect_f(text_x, 73.0, w - text_x - 18.0, 24.0);
                    draw_spectrum_bars(
                        &self.surface,
                        vis_r,
                        &snap.spectrum,
                        settings.visualizer_style,
                        pal,
                    );
                    prog_y = 104.0;
                }

                // Interactive Seekbar + Timestamps (for Full & Visualizer layouts)
                if layout != MediaFlyoutLayout::Compact {
                    let seek_hit = rect_f(14.0, prog_y - 4.0, w - 28.0, 14.0);
                    let prog_bg = rect_f(14.0, prog_y, w - 28.0, 5.0);
                    self.surface.fill_rounded_rect(prog_bg, 2.5, pal.border);
                    let ratio = snap.media.progress_ratio();
                    if ratio > 0.0 {
                        let prog_fg = rect_f(14.0, prog_y, (w - 28.0) * ratio, 5.0);
                        self.surface.fill_rounded_rect(prog_fg, 2.5, pal.accent);
                    }
                    zones.push(HitZone {
                        rect: seek_hit,
                        kind: HitKind::SeekBar(prog_bg),
                    });

                    let pos_txt = format_duration_ms(snap.media.position_ms);
                    let dur_txt = format_duration_ms(snap.media.duration_ms);
                    self.surface.draw_text(
                        &pos_txt,
                        rect_f(14.0, prog_y + 7.0, 60.0, 14.0),
                        &self.fmt_small,
                        pal.secondary_text,
                    );
                    self.surface.draw_text(
                        &dur_txt,
                        rect_f(w - 64.0, prog_y + 7.0, 50.0, 14.0),
                        &self.fmt_small_center,
                        pal.secondary_text,
                    );
                }

                let btn_y = h - 38.0;
                let btn_specs = [
                    (FlyoutAction::MediaShuffle, snap.media.shuffle),
                    (FlyoutAction::MediaPrev, false),
                    (
                        FlyoutAction::MediaPlayPause,
                        snap.media.status == MediaPlaybackStatus::Playing,
                    ),
                    (FlyoutAction::MediaNext, false),
                    (
                        FlyoutAction::MediaRepeat,
                        snap.media.repeat != RepeatMode::None,
                    ),
                ];

                let btn_w = 54.0;
                let gap = 10.0;
                let total_w = btn_specs.len() as f32 * btn_w + (btn_specs.len() - 1) as f32 * gap;
                let start_x = (w - total_w) * 0.5;
                for (i, (act, active)) in btn_specs.iter().enumerate() {
                    let bx = start_x + i as f32 * (btn_w + gap);
                    let br = rect_f(bx, btn_y, btn_w, 28.0);
                    let hovered = hit_test(br, cx, cy);
                    let bg = if *active {
                        pal.accent.with_alpha(0.32)
                    } else if hovered {
                        pal.glass_overlay.with_alpha(0.35)
                    } else {
                        pal.glass_overlay
                    };
                    self.surface.fill_rounded_rect(br, 8.0, bg);
                    self.surface.stroke_rounded_rect(
                        br,
                        8.0,
                        1.0,
                        if *active {
                            pal.accent.with_alpha(0.75)
                        } else {
                            pal.border
                        },
                    );
                    let icon_col = if *active {
                        pal.accent
                    } else {
                        pal.primary_text
                    };
                    match act {
                        FlyoutAction::MediaShuffle => self.surface.draw_icon_shuffle(br, icon_col),
                        FlyoutAction::MediaPrev => {
                            self.surface.draw_icon_prev(br, pal.primary_text)
                        }
                        FlyoutAction::MediaPlayPause => {
                            if snap.media.status == MediaPlaybackStatus::Playing {
                                self.surface.draw_icon_pause(br, pal.primary_text);
                            } else {
                                self.surface.draw_icon_play(br, pal.primary_text);
                            }
                        }
                        FlyoutAction::MediaNext => {
                            self.surface.draw_icon_next(br, pal.primary_text)
                        }
                        FlyoutAction::MediaRepeat => {
                            if snap.media.repeat == RepeatMode::Track {
                                self.surface.draw_icon_repeat_one(br, icon_col);
                            } else {
                                self.surface.draw_icon_repeat(br, icon_col);
                            }
                        }
                        _ => {}
                    }
                    zones.push(HitZone {
                        rect: br,
                        kind: HitKind::Action(*act),
                    });
                }
            }
            FlyoutKind::UpNext => {
                self.surface.draw_text(
                    "UP NEXT",
                    rect_f(16.0, 11.0, 140.0, 18.0),
                    &self.fmt_small,
                    pal.accent,
                );
                let (t, a) = if let Some(un) = &snap.media.up_next {
                    (un.title.as_str(), un.artist.as_str())
                } else {
                    (snap.media.title.as_str(), snap.media.artist.as_str())
                };
                self.surface.draw_text(
                    if t.is_empty() {
                        "Queue Info Unavailable"
                    } else {
                        t
                    },
                    rect_f(16.0, 33.0, w - 32.0, 22.0),
                    &self.fmt_title,
                    pal.primary_text,
                );
                self.surface.draw_text(
                    a,
                    rect_f(16.0, 56.0, w - 32.0, 18.0),
                    &self.fmt_sub,
                    pal.secondary_text,
                );
            }
            FlyoutKind::LockKeys => {
                let any_on = snap.lock_keys.caps_lock
                    || snap.lock_keys.num_lock
                    || snap.lock_keys.scroll_lock;
                self.surface.draw_icon_lock(
                    rect_f(18.0, 11.0, 18.0, 18.0),
                    if any_on {
                        pal.accent
                    } else {
                        pal.secondary_text
                    },
                    any_on,
                );
                self.surface.draw_text(
                    "LOCK KEYS",
                    rect_f(40.0, 11.0, 140.0, 18.0),
                    &self.fmt_small,
                    pal.accent,
                );

                let island_r = rect_f(14.0, 34.0, w - 28.0, 28.0);
                let island_bg = if pal.is_dark {
                    pal.background.with_alpha(0.55)
                } else {
                    pal.glass_overlay.with_alpha(0.65)
                };
                self.surface.fill_rounded_rect(island_r, 14.0, island_bg);
                self.surface.stroke_rounded_rect(
                    island_r,
                    14.0,
                    1.0,
                    if any_on {
                        pal.accent.with_alpha(0.65)
                    } else {
                        pal.border
                    },
                );
                let on_off = |b: bool| if b { "ON" } else { "OFF" };
                let summary = format!(
                    "Caps Lock {}  •  Num Lock {}  •  Scroll {}",
                    on_off(snap.lock_keys.caps_lock),
                    on_off(snap.lock_keys.num_lock),
                    on_off(snap.lock_keys.scroll_lock),
                );
                self.surface
                    .draw_text(&summary, island_r, &self.fmt_btn, pal.primary_text);
            }
            FlyoutKind::Volume => {
                self.surface.draw_icon_speaker(
                    rect_f(16.0, 11.0, 18.0, 18.0),
                    if snap.volume.muted {
                        pal.secondary_text
                    } else {
                        pal.accent
                    },
                    snap.volume.muted,
                );
                self.surface.draw_text(
                    "VOLUME MIXER",
                    rect_f(38.0, 11.0, 160.0, 18.0),
                    &self.fmt_small,
                    pal.accent,
                );
                let val_txt = if snap.volume.muted {
                    "Master: Muted".to_string()
                } else {
                    format!("Master: {}%", snap.volume.level_percent)
                };
                self.surface.draw_text(
                    &val_txt,
                    rect_f(16.0, 32.0, 200.0, 22.0),
                    &self.fmt_title,
                    pal.primary_text,
                );

                // Apple Control Center thick rounded pill slider
                self.surface.draw_pill_slider(
                    rect_f(16.0, 56.0, w - 32.0, 14.0),
                    snap.volume.level_percent as f32 / 100.0,
                    pal,
                    snap.volume.muted,
                );

                let b_dn = rect_f(16.0, 78.0, 58.0, 24.0);
                let b_mt = rect_f(82.0, 78.0, 76.0, 24.0);
                let b_up = rect_f(166.0, 78.0, 58.0, 24.0);
                for (r, txt, act) in [
                    (b_dn, "-5%", FlyoutAction::VolumeDown),
                    (
                        b_mt,
                        if snap.volume.muted { "Unmute" } else { "Mute" },
                        FlyoutAction::VolumeMute,
                    ),
                    (b_up, "+5%", FlyoutAction::VolumeUp),
                ] {
                    let hovered = hit_test(r, cx, cy);
                    let bg = if hovered {
                        pal.glass_overlay.with_alpha(0.35)
                    } else {
                        pal.glass_overlay
                    };
                    self.surface.fill_rounded_rect(r, 7.0, bg);
                    self.surface.stroke_rounded_rect(r, 7.0, 1.0, pal.border);
                    self.surface
                        .draw_text(txt, r, &self.fmt_btn, pal.primary_text);
                    zones.push(HitZone {
                        rect: r,
                        kind: HitKind::Action(act),
                    });
                }

                // Per-App Volume Mixer rows
                for (i, app) in snap.volume.app_volumes.iter().take(4).enumerate() {
                    let ay = 114.0 + i as f32 * 34.0;
                    self.surface.draw_text(
                        &app.app_name,
                        rect_f(16.0, ay, 110.0, 24.0),
                        &self.fmt_sub,
                        pal.primary_text,
                    );
                    self.surface.draw_pill_slider(
                        rect_f(130.0, ay + 6.0, 104.0, 12.0),
                        app.volume_percent as f32 / 100.0,
                        pal,
                        app.muted,
                    );
                    let r_dn = rect_f(242.0, ay, 30.0, 22.0);
                    let r_up = rect_f(276.0, ay, 30.0, 22.0);
                    let r_mt = rect_f(310.0, ay, 54.0, 22.0);
                    let pct_lbl = if app.muted {
                        "Unm".to_string()
                    } else {
                        format!("{}%", app.volume_percent)
                    };
                    for (r, lbl, act) in [
                        (r_dn, "-", FlyoutAction::AppVolDown(app.pid)),
                        (r_up, "+", FlyoutAction::AppVolUp(app.pid)),
                        (r_mt, pct_lbl.as_str(), FlyoutAction::AppToggleMute(app.pid)),
                    ] {
                        let hovered = hit_test(r, cx, cy);
                        let bg = if hovered {
                            pal.glass_overlay.with_alpha(0.35)
                        } else {
                            pal.glass_overlay
                        };
                        self.surface.fill_rounded_rect(r, 6.0, bg);
                        self.surface.stroke_rounded_rect(r, 6.0, 1.0, pal.border);
                        self.surface
                            .draw_text(lbl, r, &self.fmt_btn, pal.primary_text);
                        zones.push(HitZone {
                            rect: r,
                            kind: HitKind::Action(act),
                        });
                    }
                }
            }
            FlyoutKind::Brightness => {
                self.surface.draw_text(
                    &format!("BRIGHTNESS — {}", snap.brightness.display_name),
                    rect_f(16.0, 11.0, w - 160.0, 18.0),
                    &self.fmt_small,
                    pal.accent,
                );
                if snap.brightness.supported {
                    self.surface.draw_text(
                        &format!("{}%", snap.brightness.level_percent),
                        rect_f(16.0, 34.0, w - 32.0, 22.0),
                        &self.fmt_title,
                        pal.primary_text,
                    );
                    self.surface.draw_pill_slider(
                        rect_f(16.0, 61.0, w - 32.0, 14.0),
                        snap.brightness.level_percent as f32 / 100.0,
                        pal,
                        false,
                    );
                    let b_dn = rect_f(16.0, 84.0, 74.0, 24.0);
                    let b_up = rect_f(100.0, 84.0, 74.0, 24.0);
                    for (r, label, act) in [
                        (b_dn, "-10%", FlyoutAction::BrightnessDown),
                        (b_up, "+10%", FlyoutAction::BrightnessUp),
                    ] {
                        let hovered = hit_test(r, cx, cy);
                        let bg = if hovered {
                            pal.glass_overlay.with_alpha(0.35)
                        } else {
                            pal.glass_overlay
                        };
                        self.surface.fill_rounded_rect(r, 7.0, bg);
                        self.surface.stroke_rounded_rect(r, 7.0, 1.0, pal.border);
                        self.surface
                            .draw_text(label, r, &self.fmt_btn, pal.primary_text);
                        zones.push(HitZone {
                            rect: r,
                            kind: HitKind::Action(act),
                        });
                    }
                } else {
                    self.surface.draw_text(
                        "Brightness Unavailable",
                        rect_f(16.0, 34.0, w - 32.0, 22.0),
                        &self.fmt_title,
                        pal.secondary_text,
                    );
                    self.surface.draw_text(
                        "Display brightness control unavailable on this monitor",
                        rect_f(16.0, 56.0, w - 32.0, 18.0),
                        &self.fmt_sub,
                        pal.secondary_text,
                    );
                    self.surface.draw_pill_slider(
                        rect_f(16.0, 82.0, w - 32.0, 12.0),
                        0.0,
                        pal,
                        true,
                    );
                }
            }
            FlyoutKind::Wallpaper => {
                self.surface.draw_text(
                    "WALLPAPER CONTROLS",
                    rect_f(16.0, 11.0, w - 160.0, 18.0),
                    &self.fmt_small,
                    pal.accent,
                );
                self.surface.draw_text(
                    &snap.wallpaper_title,
                    rect_f(16.0, 35.0, w - 32.0, 22.0),
                    &self.fmt_title,
                    pal.primary_text,
                );

                let b1 = rect_f(16.0, 72.0, 108.0, 28.0);
                let b2 = rect_f(134.0, 72.0, 100.0, 28.0);
                let b3 = rect_f(244.0, 72.0, 96.0, 28.0);
                for (r, label, act) in [
                    (
                        b1,
                        if snap.wallpaper_paused {
                            "Resume"
                        } else {
                            "Pause"
                        },
                        FlyoutAction::WallpaperTogglePause,
                    ),
                    (b2, "Next", FlyoutAction::WallpaperNext),
                    (
                        b3,
                        if snap.wallpaper_muted {
                            "Unmute"
                        } else {
                            "Mute"
                        },
                        FlyoutAction::WallpaperToggleMute,
                    ),
                ] {
                    let hovered = hit_test(r, cx, cy);
                    let bg = if hovered {
                        pal.glass_overlay.with_alpha(0.35)
                    } else {
                        pal.glass_overlay
                    };
                    self.surface.fill_rounded_rect(r, 8.0, bg);
                    self.surface.stroke_rounded_rect(r, 8.0, 1.0, pal.border);
                    self.surface
                        .draw_text(label, r, &self.fmt_btn, pal.primary_text);
                    zones.push(HitZone {
                        rect: r,
                        kind: HitKind::Action(act),
                    });
                }
            }
        }

        let _ = self.surface.end_draw();
        if let Ok(mut ev) = self.events.lock() {
            ev.hit_zones = zones;
        }
    }
}

pub fn draw_spectrum_bars(
    surface: &D2dWindowSurface,
    bounds: D2D_RECT_F,
    bands: &[f32; 16],
    style: VisualizerStyle,
    pal: &GlassPalette,
) {
    let bw = (bounds.right - bounds.left).max(16.0);
    let bh = (bounds.bottom - bounds.top).max(6.0);
    let bar_slot = bw / 16.0;
    let bar_w = (bar_slot * 0.62).max(2.0);
    for (i, &lvl) in bands.iter().enumerate() {
        let amp = lvl.clamp(0.08, 1.0);
        let x = bounds.left + i as f32 * bar_slot;
        let rect = match style {
            VisualizerStyle::Bars => {
                let h = bh * amp;
                rect_f(x, bounds.bottom - h, bar_w, h)
            }
            VisualizerStyle::Mirror => {
                let h = bh * amp;
                rect_f(x, bounds.top + (bh - h) * 0.5, bar_w, h)
            }
            VisualizerStyle::Pulse => {
                let avg = bands.iter().sum::<f32>() / 16.0;
                let h = (bh * (0.3 + avg * 0.7) * (0.65 + 0.35 * amp)).min(bh);
                rect_f(x, bounds.bottom - h, bar_w, h)
            }
        };
        surface.fill_rounded_rect(rect, 1.5, pal.accent.with_alpha(0.45 + amp * 0.52));
    }
}

impl Drop for FlyoutWindow {
    fn drop(&mut self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let ptr =
                    GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *const Mutex<SharedFlyoutEvents>;
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                if !ptr.is_null() {
                    let _ = Arc::from_raw(ptr);
                }
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn dimensions_for(kind: FlyoutKind, settings: &AppSettings, app_count: usize) -> (u32, u32) {
    match kind {
        FlyoutKind::Media => match settings.media_flyout_layout {
            MediaFlyoutLayout::Compact => (360, 128),
            MediaFlyoutLayout::Full => (396, 166),
            MediaFlyoutLayout::Visualizer => (396, 182),
        },
        FlyoutKind::UpNext => (340, 84),
        FlyoutKind::LockKeys => (420, 74),
        FlyoutKind::Volume => {
            let rows = app_count.min(4) as u32;
            (380, 116 + rows * 34)
        }
        FlyoutKind::Brightness => (360, 122),
        FlyoutKind::Wallpaper => (370, 116),
    }
}

/// Computes position within the primary monitor's work area (`rcWork`), avoiding taskbar overlap.
pub fn compute_flyout_origin(
    settings: &AppSettings,
    monitors: &[MonitorInfo],
    w: u32,
    h: u32,
) -> (i32, i32) {
    let work =
        monitors
            .first()
            .map(MonitorInfo::work_rect)
            .unwrap_or(windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            });
    let margin = 16i32;
    let wi = w as i32;
    let hi = h as i32;
    match settings.flyout_position {
        FlyoutPosition::TopLeft => (work.left + margin, work.top + margin),
        FlyoutPosition::TopCenter => (
            work.left + (work.right - work.left - wi) / 2,
            work.top + margin,
        ),
        FlyoutPosition::TopRight => (work.right - wi - margin, work.top + margin),
        FlyoutPosition::BottomLeft => (work.left + margin, work.bottom - hi - margin),
        FlyoutPosition::BottomCenter => (
            work.left + (work.right - work.left - wi) / 2,
            work.bottom - hi - margin,
        ),
        FlyoutPosition::BottomRight => (work.right - wi - margin, work.bottom - hi - margin),
        FlyoutPosition::Custom => (
            settings
                .flyout_custom_x
                .clamp(work.left, (work.right - wi).max(work.left)),
            settings
                .flyout_custom_y
                .clamp(work.top, (work.bottom - hi).max(work.top)),
        ),
    }
}

unsafe extern "system" fn flyout_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Mutex<SharedFlyoutEvents>;
    if !ptr.is_null() {
        let events = &*ptr;
        match msg {
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                if let Ok(mut ev) = events.lock() {
                    ev.cursor_x = x;
                    ev.cursor_y = y;
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                if let Ok(mut ev) = events.lock() {
                    let found = ev
                        .hit_zones
                        .iter()
                        .find(|z| hit_test(z.rect, x, y))
                        .map(|z| match &z.kind {
                            HitKind::Action(a) => *a,
                            HitKind::SeekBar(bar) => {
                                let ratio = ((x - bar.left) / (bar.right - bar.left).max(1.0))
                                    .clamp(0.0, 1.0);
                                FlyoutAction::MediaSeek(ratio)
                            }
                        });
                    if let Some(act) = found {
                        ev.actions.push_back(act);
                    }
                }
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                if wparam.0 as u16 == VK_ESCAPE.0 {
                    if let Ok(mut ev) = events.lock() {
                        ev.actions.push_back(FlyoutAction::Dismiss);
                    }
                    return LRESULT(0);
                }
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
