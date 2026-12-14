use crate::state::{HitRect, NavPage, UiAction, UiAppState};
use prism_core::media::{
    format_duration_ms, is_media_app_blocked, FlyoutKind, MediaPlaybackStatus, RepeatMode,
};
use prism_core::settings::{
    AnimationPreset, DisplayMode, FlyoutPosition, FramingMode, GlassPreset, MediaFlyoutLayout,
    PerformanceMode, TaskbarPillPosition, ThemeMode, VisualizerStyle,
};
use prism_core::theme::{ColorRgba, GlassPalette};
use prism_core::wallpaper::LibraryFilter;
use prism_ipc::IpcMediaAction;
use prism_renderer::d2d::{
    hit_test, rect_f, to_d2d_color, D2dFactoryBundle, D2dWindowSurface, TextAlign,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;

#[derive(Clone, Copy)]
enum TransportGlyph {
    Prev,
    Play,
    Pause,
    Next,
    Browse,
    Flyout,
}

pub struct UiRenderer {
    fmt_h1: IDWriteTextFormat,
    fmt_h2: IDWriteTextFormat,
    fmt_title_sm: IDWriteTextFormat,
    fmt_body: IDWriteTextFormat,
    fmt_small: IDWriteTextFormat,
    fmt_small_center: IDWriteTextFormat,
    fmt_center: IDWriteTextFormat,
    fmt_gauge_val: IDWriteTextFormat,
}

impl UiRenderer {
    pub fn new(factories: &D2dFactoryBundle) -> prism_core::PrismResult<Self> {
        Ok(Self {
            fmt_h1: factories.create_single_line_text_format(
                20.0,
                true,
                false,
                TextAlign::Leading,
                true,
            )?,
            fmt_h2: factories.create_single_line_text_format(
                14.5,
                false,
                true,
                TextAlign::Leading,
                true,
            )?,
            fmt_title_sm: factories.create_single_line_text_format(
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
            fmt_small: factories.create_single_line_text_format(
                11.0,
                false,
                false,
                TextAlign::Leading,
                true,
            )?,
            fmt_small_center: factories.create_single_line_text_format(
                10.5,
                false,
                true,
                TextAlign::Center,
                true,
            )?,
            fmt_center: factories.create_single_line_text_format(
                12.0,
                false,
                true,
                TextAlign::Center,
                true,
            )?,
            fmt_gauge_val: factories.create_single_line_text_format(
                14.0,
                true,
                false,
                TextAlign::Center,
                true,
            )?,
        })
    }

    pub fn render(
        &self,
        surface: &mut D2dWindowSurface,
        state: &mut UiAppState,
        pal: &GlassPalette,
    ) {
        let w = surface.width as f32;
        let h = surface.height as f32;
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        let mut hits: Vec<HitRect> = Vec::new();

        // Pre-warm visible wallpaper thumbnails + active wallpaper/media artwork before BeginDraw.
        let mut thumb_paths: Vec<String> = state
            .cfg
            .wallpapers
            .items
            .iter()
            .filter_map(|it| it.thumbnail_path.clone())
            .take(18)
            .collect();
        if let Some(active_id) = state.status.active_wallpaper_id.as_ref() {
            if let Some(tp) = state
                .cfg
                .wallpapers
                .items
                .iter()
                .find(|it| &it.id == active_id)
                .and_then(|it| it.thumbnail_path.clone())
            {
                if !thumb_paths.contains(&tp) {
                    thumb_paths.push(tp);
                }
            }
        }
        for tp in thumb_paths {
            let _ = state.get_or_load_thumb(surface, &tp);
        }
        if let Some(art) = state
            .status
            .active_media
            .as_ref()
            .and_then(|m| m.artwork_path.clone())
        {
            let _ = state.get_or_load_thumb(surface, &art);
        }

        let clear = if state.cfg.settings.disable_transparency {
            pal.background
        } else {
            pal.background.with_alpha(0.68)
        };
        surface.begin_draw(clear);

        // Outer glass hairline frame for crisp Apple-grade definition
        surface.stroke_rounded_rect(
            rect_f(0.5, 0.5, w - 1.0, h - 1.0),
            16.0,
            1.0,
            pal.border.with_alpha(if pal.is_dark { 0.45 } else { 0.70 }),
        );

        // Custom Apple Liquid Crystal Glass titlebar (height 44px)
        let title_r = rect_f(0.0, 0.0, w, 44.0);
        surface.fill_rounded_rect(title_r, 0.0, pal.glass_surface.with_alpha(0.45));
        surface.draw_line(
            D2D_POINT_2F { x: 14.0, y: 44.0 },
            D2D_POINT_2F {
                x: w - 14.0,
                y: 44.0,
            },
            1.0,
            pal.border.with_alpha(0.28),
        );

        // Small prism crystal emblem + crisp "PRISM" title
        self.draw_prism_emblem(surface, rect_f(16.0, 11.0, 22.0, 22.0), pal);
        surface.draw_text(
            "PRISM",
            rect_f(44.0, 8.0, 120.0, 28.0),
            &self.fmt_h2,
            pal.primary_text,
        );

        // Runtime Active emerald-dot pill (positioned safely to the left of cr.right - 290)
        let rt_pill = rect_f(w - 486.0, 9.0, 190.0, 26.0);
        surface.fill_rounded_rect(rt_pill, 13.0, pal.glass_overlay);
        surface.stroke_rounded_rect(rt_pill, 13.0, 1.0, pal.border.with_alpha(0.45));
        let dot_col = if state.runtime_connected {
            pal.success
        } else {
            pal.danger
        };
        surface.fill_rounded_rect(
            rect_f(rt_pill.left + 9.0, rt_pill.top + 7.0, 12.0, 12.0),
            6.0,
            dot_col.with_alpha(0.28),
        );
        surface.fill_rounded_rect(
            rect_f(rt_pill.left + 11.0, rt_pill.top + 9.0, 8.0, 8.0),
            4.0,
            dot_col,
        );
        let rt_badge = if state.runtime_connected {
            format!("Runtime Active (PID {})", state.status.runtime_pid)
        } else {
            "Runtime Offline".to_string()
        };
        surface.draw_text(
            &rt_badge,
            rect_f(
                rt_pill.left + 26.0,
                rt_pill.top,
                rt_pill.right - rt_pill.left - 34.0,
                26.0,
            ),
            &self.fmt_small,
            pal.primary_text,
        );

        // Always on Top sleek pill with vector pin icon (inside cr.right - 290..cr.right)
        let pinned = state.cfg.settings.main_window_always_on_top;
        let aot_r = rect_f(w - 278.0, 9.0, 134.0, 26.0);
        let aot_hov = hit_test(aot_r, cx, cy);
        let aot_bg = if pinned {
            pal.accent.with_alpha(0.28)
        } else if aot_hov {
            pal.glass_overlay.with_alpha(0.45)
        } else {
            pal.glass_overlay
        };
        surface.fill_rounded_rect(aot_r, 13.0, aot_bg);
        surface.stroke_rounded_rect(
            aot_r,
            13.0,
            1.0,
            if pinned {
                pal.accent.with_alpha(0.8)
            } else {
                pal.border.with_alpha(0.5)
            },
        );
        surface.draw_icon_pin(
            rect_f(aot_r.left + 8.0, aot_r.top + 4.0, 18.0, 18.0),
            if pinned {
                pal.accent
            } else {
                pal.secondary_text
            },
            pinned,
        );
        surface.draw_text(
            if pinned {
                "Pinned: Top"
            } else {
                "Always on Top"
            },
            rect_f(
                aot_r.left + 27.0,
                aot_r.top,
                aot_r.right - aot_r.left - 35.0,
                26.0,
            ),
            &self.fmt_small,
            pal.primary_text,
        );
        hits.push(HitRect {
            rect: aot_r,
            action: UiAction::ToggleMainWindowAlwaysOnTop,
        });

        // Vector window buttons (minimize / maximize / close)
        for (i, act) in [
            UiAction::WindowMinimize,
            UiAction::WindowMaximize,
            UiAction::WindowClose,
        ]
        .into_iter()
        .enumerate()
        {
            let br = rect_f(w - 134.0 + i as f32 * 40.0, 9.0, 34.0, 26.0);
            let hov = hit_test(br, cx, cy);
            let is_close = matches!(act, UiAction::WindowClose);
            let bg = if hov && is_close {
                pal.danger.with_alpha(0.65)
            } else if hov {
                pal.glass_overlay.with_alpha(0.48)
            } else {
                pal.glass_overlay
            };
            surface.fill_rounded_rect(br, 8.0, bg);
            surface.stroke_rounded_rect(br, 8.0, 1.0, pal.border.with_alpha(0.35));
            match act {
                UiAction::WindowMinimize => surface.draw_icon_minimize(br, pal.primary_text),
                UiAction::WindowMaximize => surface.draw_icon_maximize(br, pal.primary_text),
                UiAction::WindowClose => surface.draw_icon_close(br, pal.primary_text),
                _ => {}
            }
            hits.push(HitRect {
                rect: br,
                action: act,
            });
        }

        // Left navigation rail (width 192px) with vector icons + Apple pill active state
        let rail_r = rect_f(12.0, 54.0, 192.0, h - 106.0);
        surface.draw_glass_card(rail_r, 14.0, pal, false);
        let nav_step =
            ((rail_r.bottom - rail_r.top - 22.0) / NavPage::all().len() as f32).clamp(32.0, 42.0);
        let nav_h = (nav_step - 5.0).max(28.0);
        for (idx, &nav) in NavPage::all().iter().enumerate() {
            let nr = rect_f(
                22.0,
                rail_r.top + 12.0 + idx as f32 * nav_step,
                172.0,
                nav_h,
            );
            let active = state.page == nav;
            let hov = hit_test(nr, cx, cy);
            if active {
                surface.fill_rounded_rect(nr, 10.0, pal.accent.with_alpha(0.24));
                surface.stroke_rounded_rect(nr, 10.0, 1.0, pal.accent.with_alpha(0.68));
            } else if hov {
                surface.fill_rounded_rect(nr, 10.0, pal.glass_overlay.with_alpha(0.45));
            }
            let icon_col = if active {
                pal.accent
            } else if hov {
                pal.primary_text
            } else {
                pal.secondary_text
            };
            surface.draw_nav_icon(
                idx,
                rect_f(nr.left + 10.0, nr.top + (nav_h - 18.0) * 0.5, 18.0, 18.0),
                icon_col,
            );
            surface.draw_text(
                nav.label(),
                rect_f(nr.left + 36.0, nr.top, 128.0, nav_h),
                &self.fmt_title_sm,
                if active {
                    pal.primary_text
                } else {
                    pal.secondary_text
                },
            );
            hits.push(HitRect {
                rect: nr,
                action: UiAction::SelectPage(nav),
            });
        }

        // Bottom transport & status footer (status restricted to w - 350.0 so it never overlaps buttons)
        let foot_r = rect_f(12.0, h - 44.0, w - 24.0, 34.0);
        surface.draw_glass_card(foot_r, 10.0, pal, false);
        surface.draw_text(
            &format!(
                "{}   ·   FPS: {:.0}   ·   CPU: {:.1}%   ·   Runtime RAM: {:.1} MB",
                state.status_banner,
                state.status.telemetry.wallpaper_fps,
                state.status.telemetry.cpu_percent,
                state.status.telemetry.runtime_memory_mb
            ),
            rect_f(24.0, h - 44.0, (w - 350.0).max(120.0), 34.0),
            &self.fmt_small,
            pal.secondary_text,
        );
        let pause_btn = rect_f(w - 310.0, h - 40.0, 86.0, 26.0);
        let prev_btn = rect_f(w - 216.0, h - 40.0, 96.0, 26.0);
        let next_btn = rect_f(w - 112.0, h - 40.0, 96.0, 26.0);
        self.btn(
            surface,
            &mut hits,
            pause_btn,
            if state.status.wallpaper_paused {
                "Resume"
            } else {
                "Pause"
            },
            UiAction::PauseResumeWallpaper,
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            &mut hits,
            prev_btn,
            "Prev Wall",
            UiAction::PrevWallpaper,
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            &mut hits,
            next_btn,
            "Next Wall",
            UiAction::NextWallpaper,
            pal,
            cx,
            cy,
            false,
        );

        // Main content region
        let content = rect_f(216.0, 54.0, w - 228.0, h - 106.0);
        match state.page {
            NavPage::Dashboard => self.render_dashboard(surface, state, pal, content, &mut hits),
            NavPage::Wallpapers => self.render_wallpapers(surface, state, pal, content, &mut hits),
            NavPage::Playlists => self.render_playlists(surface, state, pal, content, &mut hits),
            NavPage::Media => self.render_media(surface, state, pal, content, &mut hits),
            NavPage::Flyouts => self.render_flyouts(surface, state, pal, content, &mut hits),
            NavPage::Widgets => self.render_widgets(surface, state, pal, content, &mut hits),
            NavPage::Automation => self.render_automation(surface, state, pal, content, &mut hits),
            NavPage::Appearance => self.render_appearance(surface, state, pal, content, &mut hits),
            NavPage::Performance => {
                self.render_performance(surface, state, pal, content, &mut hits)
            }
            NavPage::Settings => self.render_settings(surface, state, pal, content, &mut hits),
        }

        let _ = surface.end_draw();
        state.hit_rects = hits;
    }

    fn draw_prism_emblem(&self, surface: &D2dWindowSurface, r: D2D_RECT_F, pal: &GlassPalette) {
        let cx = (r.left + r.right) * 0.5;
        let top = r.top + 2.0;
        let bot = r.bottom - 2.0;
        let left = r.left + 2.0;
        let right = r.right - 2.0;
        if let Ok(factory) = unsafe { surface.rt.GetFactory() } {
            unsafe {
                if let Ok(geom) = factory.CreatePathGeometry() {
                    if let Ok(sink) = geom.Open() {
                        sink.BeginFigure(D2D_POINT_2F { x: cx, y: top }, D2D1_FIGURE_BEGIN_FILLED);
                        sink.AddLines(&[
                            D2D_POINT_2F { x: right, y: bot },
                            D2D_POINT_2F { x: left, y: bot },
                        ]);
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        if sink.Close().is_ok() {
                            surface
                                .brush
                                .SetColor(&to_d2d_color(pal.accent.with_alpha(0.38)));
                            surface.rt.FillGeometry(&geom, &surface.brush, None);
                            surface
                                .brush
                                .SetColor(&to_d2d_color(pal.highlight.with_alpha(0.9)));
                            surface.rt.DrawGeometry(&geom, &surface.brush, 1.3, None);
                        }
                    }
                }
            }
        }
        surface.draw_line(
            D2D_POINT_2F {
                x: cx,
                y: top + 1.0,
            },
            D2D_POINT_2F {
                x: cx + (right - cx) * 0.25,
                y: bot - 1.0,
            },
            1.0,
            pal.accent.with_alpha(0.85),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn btn(
        &self,
        surface: &D2dWindowSurface,
        hits: &mut Vec<HitRect>,
        r: D2D_RECT_F,
        label: &str,
        action: UiAction,
        pal: &GlassPalette,
        cx: f32,
        cy: f32,
        active: bool,
    ) {
        let hov = hit_test(r, cx, cy);
        let bg = if active {
            pal.accent.with_alpha(0.30)
        } else if hov {
            pal.glass_overlay.with_alpha(0.46)
        } else {
            pal.glass_overlay
        };
        surface.fill_rounded_rect(r, 8.0, bg);
        surface.stroke_rounded_rect(
            r,
            8.0,
            1.0,
            if active {
                pal.accent.with_alpha(0.85)
            } else {
                pal.border
            },
        );
        surface.draw_text(label, r, &self.fmt_center, pal.primary_text);
        hits.push(HitRect { rect: r, action });
    }

    #[allow(clippy::too_many_arguments)]
    fn btn_dimmed(
        &self,
        surface: &D2dWindowSurface,
        hits: &mut Vec<HitRect>,
        r: D2D_RECT_F,
        label: &str,
        action: UiAction,
        pal: &GlassPalette,
        cx: f32,
        cy: f32,
    ) {
        let hov = hit_test(r, cx, cy);
        let bg = if hov {
            pal.glass_overlay.with_alpha(0.32)
        } else {
            pal.glass_overlay.with_alpha(0.18)
        };
        surface.fill_rounded_rect(r, 8.0, bg);
        surface.stroke_rounded_rect(r, 8.0, 1.0, pal.border.with_alpha(0.32));
        surface.draw_text(
            label,
            r,
            &self.fmt_center,
            pal.secondary_text.with_alpha(0.65),
        );
        hits.push(HitRect { rect: r, action });
    }

    #[allow(clippy::too_many_arguments)]
    fn icon_pill_btn(
        &self,
        surface: &D2dWindowSurface,
        hits: &mut Vec<HitRect>,
        r: D2D_RECT_F,
        glyph: TransportGlyph,
        action: UiAction,
        pal: &GlassPalette,
        cx: f32,
        cy: f32,
        active: bool,
    ) {
        let hov = hit_test(r, cx, cy);
        let rad = ((r.bottom - r.top) * 0.5).min(14.0);
        let bg = if active {
            pal.accent.with_alpha(0.34)
        } else if hov {
            pal.glass_overlay.with_alpha(0.55)
        } else {
            pal.glass_overlay.with_alpha(0.30)
        };
        surface.fill_rounded_rect(r, rad, bg);
        surface.stroke_rounded_rect(
            r,
            rad,
            1.0,
            if active {
                pal.accent.with_alpha(0.85)
            } else {
                pal.border.with_alpha(0.55)
            },
        );
        let col = pal.primary_text;
        match glyph {
            TransportGlyph::Prev => surface.draw_icon_prev(r, col),
            TransportGlyph::Play => surface.draw_icon_play(r, col),
            TransportGlyph::Pause => surface.draw_icon_pause(r, col),
            TransportGlyph::Next => surface.draw_icon_next(r, col),
            TransportGlyph::Browse => surface.draw_nav_icon(1, r, col),
            TransportGlyph::Flyout => surface.draw_nav_icon(4, r, col),
        }
        hits.push(HitRect { rect: r, action });
    }

    fn render_dashboard(
        &self,
        surface: &D2dWindowSurface,
        state: &UiAppState,
        pal: &GlassPalette,
        c: D2D_RECT_F,
        hits: &mut Vec<HitRect>,
    ) {
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        let full_w = c.right - c.left;
        let full_h = c.bottom - c.top;
        surface.draw_text(
            "Dashboard",
            rect_f(c.left, c.top, 260.0, 26.0),
            &self.fmt_h1,
            pal.primary_text,
        );

        let top_h = (full_h * 0.42).clamp(180.0, 224.0);
        let cw = (full_w - 14.0) * 0.5;

        // Card 1 (Top-Left): Live Wallpaper Hero Preview
        let c1 = rect_f(c.left, c.top + 32.0, cw, top_h);
        surface.draw_glass_card(c1, 14.0, pal, false);
        surface.draw_text(
            "Live Wallpaper Hero Preview",
            rect_f(c1.left + 14.0, c1.top + 8.0, cw - 28.0, 20.0),
            &self.fmt_h2,
            pal.primary_text,
        );

        let hero_r = rect_f(
            c1.left + 14.0,
            c1.top + 32.0,
            cw - 28.0,
            (top_h - 80.0).max(70.0),
        );
        let active_wp = state
            .status
            .active_wallpaper_id
            .as_ref()
            .and_then(|id| state.cfg.wallpapers.items.iter().find(|w| &w.id == id))
            .or_else(|| {
                state
                    .cfg
                    .wallpapers
                    .monitor_assignments
                    .values()
                    .next()
                    .and_then(|a| {
                        state
                            .cfg
                            .wallpapers
                            .items
                            .iter()
                            .find(|w| w.id == a.wallpaper_id)
                    })
            });

        let mut drew_thumb = false;
        if let Some(item) = active_wp {
            if let Some(tp) = &item.thumbnail_path {
                if let Some(bmp) = state.thumb_cache.get(tp) {
                    surface.draw_bitmap(bmp, hero_r, 1.0);
                    drew_thumb = true;
                }
            }
        }
        if !drew_thumb {
            surface.fill_rounded_rect(hero_r, 10.0, pal.glass_overlay.with_alpha(0.35));
            surface.fill_rounded_rect(
                rect_f(
                    hero_r.left + 12.0,
                    hero_r.top + 12.0,
                    (hero_r.right - hero_r.left) * 0.55,
                    22.0,
                ),
                11.0,
                pal.accent.with_alpha(0.18),
            );
            surface.fill_rounded_rect(
                rect_f(
                    hero_r.left + 44.0,
                    hero_r.top + 40.0,
                    (hero_r.right - hero_r.left) * 0.60,
                    18.0,
                ),
                9.0,
                pal.success.with_alpha(0.14),
            );
        }
        surface.stroke_rounded_rect(hero_r, 10.0, 1.0, pal.border.with_alpha(0.70));

        // Glowing LIVE / PAUSED / OFF badge top-right of hero preview
        let (badge_txt, badge_col) = if !state.cfg.settings.wallpaper_enabled {
            ("OFF", pal.danger)
        } else if state.status.wallpaper_paused {
            ("PAUSED", ColorRgba::from_rgba8(255, 196, 102, 255))
        } else {
            ("LIVE", pal.success)
        };
        let badge_r = rect_f(hero_r.right - 68.0, hero_r.top + 8.0, 60.0, 20.0);
        surface.fill_rounded_rect(
            rect_f(badge_r.left - 2.0, badge_r.top - 2.0, 64.0, 24.0),
            12.0,
            badge_col.with_alpha(0.24),
        );
        surface.fill_rounded_rect(badge_r, 10.0, pal.background.with_alpha(0.72));
        surface.stroke_rounded_rect(badge_r, 10.0, 1.0, badge_col.with_alpha(0.90));
        surface.draw_text(badge_txt, badge_r, &self.fmt_small_center, badge_col);

        // Centered frosted glass vector transport pills over bottom of hero preview
        let pill_w = 30.0;
        let pill_h = 26.0;
        let pill_gap = 6.0;
        let bar_w = pill_w * 4.0 + pill_gap * 3.0;
        let bar_x = (hero_r.left + hero_r.right - bar_w) * 0.5;
        let bar_y = hero_r.bottom - pill_h - 8.0;
        surface.fill_rounded_rect(
            rect_f(bar_x - 6.0, bar_y - 3.0, bar_w + 12.0, pill_h + 6.0),
            16.0,
            pal.background.with_alpha(0.55),
        );
        self.icon_pill_btn(
            surface,
            hits,
            rect_f(bar_x, bar_y, pill_w, pill_h),
            TransportGlyph::Prev,
            UiAction::PrevWallpaper,
            pal,
            cx,
            cy,
            false,
        );
        self.icon_pill_btn(
            surface,
            hits,
            rect_f(bar_x + pill_w + pill_gap, bar_y, pill_w, pill_h),
            if state.status.wallpaper_paused {
                TransportGlyph::Play
            } else {
                TransportGlyph::Pause
            },
            UiAction::PauseResumeWallpaper,
            pal,
            cx,
            cy,
            !state.status.wallpaper_paused,
        );
        self.icon_pill_btn(
            surface,
            hits,
            rect_f(bar_x + (pill_w + pill_gap) * 2.0, bar_y, pill_w, pill_h),
            TransportGlyph::Next,
            UiAction::NextWallpaper,
            pal,
            cx,
            cy,
            false,
        );
        self.icon_pill_btn(
            surface,
            hits,
            rect_f(bar_x + (pill_w + pill_gap) * 3.0, bar_y, pill_w, pill_h),
            TransportGlyph::Browse,
            UiAction::SelectPage(NavPage::Wallpapers),
            pal,
            cx,
            cy,
            false,
        );

        // Single-line ellipsis title + monitor/mode metadata below hero preview
        let wp_title = active_wp
            .map(|w| w.title.as_str())
            .or(state.status.active_wallpaper_title.as_deref())
            .unwrap_or("No live wallpaper applied");
        let meta_y = hero_r.bottom + 6.0;
        surface.draw_text(
            wp_title,
            rect_f(c1.left + 14.0, meta_y, cw - 28.0, 18.0),
            &self.fmt_title_sm,
            pal.primary_text,
        );
        surface.draw_text(
            &format!(
                "{} Display{}  ·  {:?}",
                state.monitors.len(),
                if state.monitors.len() == 1 { "" } else { "s" },
                state.cfg.settings.display_mode
            ),
            rect_f(c1.left + 14.0, meta_y + 18.0, cw - 28.0, 16.0),
            &self.fmt_small,
            pal.secondary_text,
        );

        // Card 2 (Top-Right): Now Playing
        let c2 = rect_f(c.left + cw + 14.0, c.top + 32.0, cw, top_h);
        surface.draw_glass_card(c2, 14.0, pal, false);
        surface.draw_text(
            "Now Playing",
            rect_f(c2.left + 14.0, c2.top + 8.0, cw - 28.0, 20.0),
            &self.fmt_h2,
            pal.primary_text,
        );

        let art_sz = (top_h - 86.0).clamp(64.0, 96.0);
        let art_r = rect_f(c2.left + 14.0, c2.top + 34.0, art_sz, art_sz);
        let mut drew_art = false;
        if let Some(art_path) = state
            .status
            .active_media
            .as_ref()
            .and_then(|m| m.artwork_path.as_ref())
        {
            if let Some(bmp) = state.thumb_cache.get(art_path) {
                surface.draw_bitmap(bmp, art_r, 1.0);
                drew_art = true;
            }
        }
        if !drew_art {
            surface.fill_rounded_rect(art_r, 12.0, pal.glass_overlay.with_alpha(0.42));
            surface.fill_rounded_rect(
                rect_f(
                    art_r.left + 10.0,
                    art_r.top + 10.0,
                    art_sz - 20.0,
                    art_sz - 20.0,
                ),
                10.0,
                pal.accent.with_alpha(0.14),
            );
            surface.draw_nav_icon(3, art_r, pal.accent.with_alpha(0.75));
        }
        surface.stroke_rounded_rect(art_r, 12.0, 1.0, pal.border.with_alpha(0.65));

        let tx = art_r.right + 12.0;
        let tw = (c2.right - 14.0 - tx).max(76.0);
        if let Some(m) = &state.status.active_media {
            let track_title = if m.title.is_empty() {
                "Nothing Playing"
            } else {
                m.title.as_str()
            };
            let artist_line = if m.artist.is_empty() {
                m.source_display_name.as_str()
            } else {
                m.artist.as_str()
            };
            surface.draw_text(
                track_title,
                rect_f(tx, art_r.top + 2.0, tw, 22.0),
                &self.fmt_h2,
                pal.primary_text,
            );
            surface.draw_text(
                artist_line,
                rect_f(tx, art_r.top + 24.0, tw, 18.0),
                &self.fmt_body,
                pal.secondary_text,
            );
        } else {
            surface.draw_text(
                "Nothing Playing",
                rect_f(tx, art_r.top + 2.0, tw, 22.0),
                &self.fmt_h2,
                pal.primary_text,
            );
            surface.draw_text(
                "No active Windows media",
                rect_f(tx, art_r.top + 24.0, tw, 18.0),
                &self.fmt_body,
                pal.secondary_text,
            );
        }

        let is_playing = state
            .status
            .active_media
            .as_ref()
            .is_some_and(|m| m.status == MediaPlaybackStatus::Playing);
        let mc_w = ((tw - 18.0) / 4.0).clamp(24.0, 32.0);
        let mc_h = 26.0;
        let mc_y = art_r.bottom - mc_h;
        self.icon_pill_btn(
            surface,
            hits,
            rect_f(tx, mc_y, mc_w, mc_h),
            TransportGlyph::Prev,
            UiAction::MediaAction(IpcMediaAction::Previous),
            pal,
            cx,
            cy,
            false,
        );
        self.icon_pill_btn(
            surface,
            hits,
            rect_f(tx + mc_w + 6.0, mc_y, mc_w, mc_h),
            if is_playing {
                TransportGlyph::Pause
            } else {
                TransportGlyph::Play
            },
            UiAction::MediaAction(IpcMediaAction::PlayPause),
            pal,
            cx,
            cy,
            is_playing,
        );
        self.icon_pill_btn(
            surface,
            hits,
            rect_f(tx + (mc_w + 6.0) * 2.0, mc_y, mc_w, mc_h),
            TransportGlyph::Next,
            UiAction::MediaAction(IpcMediaAction::Next),
            pal,
            cx,
            cy,
            false,
        );
        self.icon_pill_btn(
            surface,
            hits,
            rect_f(tx + (mc_w + 6.0) * 3.0, mc_y, mc_w, mc_h),
            TransportGlyph::Flyout,
            UiAction::PreviewFlyout(FlyoutKind::Media),
            pal,
            cx,
            cy,
            false,
        );

        // Live mirrored waveform bars from state.status.spectrum
        let wave_r = rect_f(c2.left + 14.0, c2.bottom - 36.0, cw - 28.0, 24.0);
        let wave_mid_y = (wave_r.top + wave_r.bottom) * 0.5;
        surface.draw_line(
            D2D_POINT_2F {
                x: wave_r.left,
                y: wave_mid_y,
            },
            D2D_POINT_2F {
                x: wave_r.right,
                y: wave_mid_y,
            },
            1.0,
            pal.border.with_alpha(0.28),
        );
        let wave_w = wave_r.right - wave_r.left;
        let bar_count = 32usize;
        let slot = wave_w / bar_count as f32;
        let bw = (slot * 0.45).clamp(2.0, 4.0);
        for i in 0..bar_count {
            let spec_idx = (i / 2).min(15);
            let raw = state.status.spectrum[spec_idx];
            let amp = (raw * if i % 2 == 0 { 1.0 } else { 0.72 }).clamp(0.10, 1.0);
            let bh = (amp * 20.0).max(3.0);
            let bx = wave_r.left + i as f32 * slot + (slot - bw) * 0.5;
            surface.fill_rounded_rect(
                rect_f(bx, wave_mid_y - bh * 0.5, bw, bh),
                bw * 0.5,
                if is_playing {
                    pal.accent.with_alpha(0.55 + amp * 0.40)
                } else {
                    pal.secondary_text.with_alpha(0.40)
                },
            );
        }

        // Middle Strip: System Telemetry Strip + Quick Settings Pills
        let strip_y = c1.bottom + 10.0;
        let strip_r = rect_f(c.left, strip_y, full_w, 84.0);
        surface.draw_glass_card(strip_r, 14.0, pal, false);

        let t = &state.status.telemetry;
        let col_w = (full_w - 28.0) / 3.0;
        let row1_y = strip_r.top + 10.0;

        // Col 1: CPU %
        let c1x = strip_r.left + 14.0;
        surface.draw_text(
            &format!("CPU  {:.0}%", t.cpu_percent),
            rect_f(c1x, row1_y, 74.0, 22.0),
            &self.fmt_small,
            pal.primary_text,
        );
        surface.draw_pill_slider(
            rect_f(c1x + 76.0, row1_y + 6.0, (col_w - 90.0).max(40.0), 10.0),
            (t.cpu_percent / 100.0).clamp(0.0, 1.0),
            pal,
            false,
        );

        // Col 2: GPU / FPS
        let c2x = c1x + col_w;
        surface.draw_line(
            D2D_POINT_2F {
                x: c2x - 8.0,
                y: row1_y + 2.0,
            },
            D2D_POINT_2F {
                x: c2x - 8.0,
                y: row1_y + 22.0,
            },
            1.0,
            pal.border.with_alpha(0.32),
        );
        let gpu_label = if let Some(gp) = t.gpu_percent {
            format!("GPU  {:.0}% · {:.0} FPS", gp, t.wallpaper_fps)
        } else {
            format!("FPS  {:.0}", t.wallpaper_fps)
        };
        let gpu_ratio = t
            .gpu_percent
            .map(|g| g / 100.0)
            .unwrap_or_else(|| (t.wallpaper_fps / 60.0).clamp(0.0, 1.0));
        surface.draw_text(
            &gpu_label,
            rect_f(c2x, row1_y, 92.0, 22.0),
            &self.fmt_small,
            pal.primary_text,
        );
        surface.draw_pill_slider(
            rect_f(c2x + 94.0, row1_y + 6.0, (col_w - 108.0).max(36.0), 10.0),
            gpu_ratio,
            pal,
            false,
        );

        // Col 3: RAM GB / GB
        let c3x = c1x + col_w * 2.0;
        surface.draw_line(
            D2D_POINT_2F {
                x: c3x - 8.0,
                y: row1_y + 2.0,
            },
            D2D_POINT_2F {
                x: c3x - 8.0,
                y: row1_y + 22.0,
            },
            1.0,
            pal.border.with_alpha(0.32),
        );
        let used_gb = t.memory_used_mb as f32 / 1024.0;
        let total_gb = t.memory_total_mb as f32 / 1024.0;
        let ram_ratio = if t.memory_total_mb > 0 {
            (t.memory_used_mb as f32 / t.memory_total_mb as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        surface.draw_text(
            &format!("RAM  {used_gb:.1}/{total_gb:.0} GB"),
            rect_f(c3x, row1_y, 108.0, 22.0),
            &self.fmt_small,
            pal.primary_text,
        );
        surface.draw_pill_slider(
            rect_f(c3x + 110.0, row1_y + 6.0, (col_w - 116.0).max(36.0), 10.0),
            ram_ratio,
            pal,
            false,
        );

        // Subtle divider before Quick Settings pills
        surface.draw_line(
            D2D_POINT_2F {
                x: strip_r.left + 14.0,
                y: strip_r.top + 40.0,
            },
            D2D_POINT_2F {
                x: strip_r.right - 14.0,
                y: strip_r.top + 40.0,
            },
            1.0,
            pal.border.with_alpha(0.25),
        );

        let qw = ((full_w - 28.0 - 24.0) / 4.0).max(90.0);
        let qy = strip_r.top + 47.0;
        let shown_w = state
            .cfg
            .widgets
            .widgets
            .iter()
            .filter(|w| w.enabled)
            .count();
        let total_w = state.cfg.widgets.widgets.len();
        let widgets_lbl = if state.cfg.settings.widgets_enabled {
            format!("Widgets: {shown_w}/{total_w} Shown")
        } else {
            format!("Widgets: OFF ({shown_w}/{total_w})")
        };

        self.btn(
            surface,
            hits,
            rect_f(strip_r.left + 14.0, qy, qw, 28.0),
            if state.cfg.settings.wallpaper_enabled {
                "Wallpaper: ON"
            } else {
                "Wallpaper: OFF"
            },
            UiAction::ToggleWallpaperEnabled,
            pal,
            cx,
            cy,
            state.cfg.settings.wallpaper_enabled,
        );
        self.btn(
            surface,
            hits,
            rect_f(strip_r.left + 14.0 + (qw + 8.0), qy, qw, 28.0),
            if state.cfg.settings.media_flyout_enabled {
                "Media Flyout: ON"
            } else {
                "Media Flyout: OFF"
            },
            UiAction::ToggleFlyoutEnabled(FlyoutKind::Media),
            pal,
            cx,
            cy,
            state.cfg.settings.media_flyout_enabled,
        );
        self.btn(
            surface,
            hits,
            rect_f(strip_r.left + 14.0 + (qw + 8.0) * 2.0, qy, qw, 28.0),
            if state.cfg.settings.pause_in_fullscreen {
                "Fullscreen Pause: ON"
            } else {
                "Fullscreen Pause: OFF"
            },
            UiAction::ToggleFullscreenPause,
            pal,
            cx,
            cy,
            state.cfg.settings.pause_in_fullscreen,
        );
        self.btn(
            surface,
            hits,
            rect_f(strip_r.left + 14.0 + (qw + 8.0) * 3.0, qy, qw, 28.0),
            &widgets_lbl,
            UiAction::ToggleGlobalWidgets,
            pal,
            cx,
            cy,
            state.cfg.settings.widgets_enabled && shown_w > 0,
        );

        // Bottom Strip: Wallpaper Gallery (up to 4 rounded thumbnail cards with title below)
        let gal_y = strip_r.bottom + 10.0;
        let gal_h = (c.bottom - gal_y).max(112.0);
        let gal_r = rect_f(c.left, gal_y, full_w, gal_h);
        surface.draw_glass_card(gal_r, 14.0, pal, false);
        surface.draw_text(
            "Wallpaper Gallery",
            rect_f(gal_r.left + 14.0, gal_r.top + 8.0, 220.0, 20.0),
            &self.fmt_h2,
            pal.primary_text,
        );
        self.btn(
            surface,
            hits,
            rect_f(gal_r.right - 134.0, gal_r.top + 7.0, 120.0, 22.0),
            "Explore Gallery",
            UiAction::SelectPage(NavPage::Wallpapers),
            pal,
            cx,
            cy,
            false,
        );

        let recent = state.cfg.wallpapers.query(LibraryFilter::All, "");
        let card_w = ((full_w - 28.0 - 30.0) / 4.0).max(96.0);
        let thumb_h = (gal_h - 58.0).clamp(48.0, 120.0);
        for (i, item) in recent.iter().take(4).enumerate() {
            let bx = gal_r.left + 14.0 + i as f32 * (card_w + 10.0);
            let thumb_r = rect_f(bx, gal_r.top + 33.0, card_w, thumb_h);
            let card_hit = rect_f(bx, gal_r.top + 33.0, card_w, thumb_h + 22.0);
            let is_active = state.status.active_wallpaper_id.as_deref() == Some(item.id.as_str());
            let hov = hit_test(card_hit, cx, cy);

            if let Some(tp) = &item.thumbnail_path {
                if let Some(bmp) = state.thumb_cache.get(tp) {
                    surface.draw_bitmap(bmp, thumb_r, 1.0);
                } else {
                    surface.fill_rounded_rect(thumb_r, 8.0, pal.glass_overlay);
                }
            } else {
                surface.fill_rounded_rect(thumb_r, 8.0, pal.glass_overlay);
            }
            surface.stroke_rounded_rect(
                thumb_r,
                8.0,
                if is_active { 1.8 } else { 1.0 },
                if is_active || hov {
                    pal.accent
                } else {
                    pal.border.with_alpha(0.65)
                },
            );
            surface.draw_text(
                &item.title,
                rect_f(bx + 2.0, thumb_r.bottom + 3.0, card_w - 4.0, 17.0),
                &self.fmt_small_center,
                if is_active {
                    pal.accent
                } else {
                    pal.primary_text
                },
            );
            hits.push(HitRect {
                rect: card_hit,
                action: UiAction::ApplyWallpaper(item.id.clone()),
            });
        }
        if recent.is_empty() {
            surface.draw_text(
                "Import images, GIFs, or videos in Wallpapers or drag & drop files onto this window.",
                rect_f(gal_r.left + 14.0, gal_r.top + 48.0, full_w - 28.0, 24.0),
                &self.fmt_body,
                pal.secondary_text,
            );
        }
    }

    fn render_wallpapers(
        &self,
        surface: &D2dWindowSurface,
        state: &UiAppState,
        pal: &GlassPalette,
        c: D2D_RECT_F,
        hits: &mut Vec<HitRect>,
    ) {
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        surface.draw_text(
            "Wallpapers Library",
            rect_f(c.left, c.top, 260.0, 28.0),
            &self.fmt_h1,
            pal.primary_text,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.right - 250.0, c.top, 118.0, 30.0),
            "+ Import Files",
            UiAction::ImportFiles,
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.right - 122.0, c.top, 122.0, 30.0),
            "+ Import Folder",
            UiAction::ImportFolder,
            pal,
            cx,
            cy,
            false,
        );

        // Search + category filters
        let search_w = ((c.right - c.left) * 0.30).clamp(160.0, 240.0);
        let search_r = rect_f(c.left, c.top + 38.0, search_w, 30.0);
        surface.fill_rounded_rect(search_r, 8.0, pal.glass_overlay);
        surface.stroke_rounded_rect(
            search_r,
            8.0,
            1.0,
            if state.search_focused {
                pal.accent
            } else {
                pal.border
            },
        );
        let search_txt = if state.search_query.is_empty() {
            "Search wallpapers..."
        } else {
            &state.search_query
        };
        surface.draw_text(
            search_txt,
            rect_f(search_r.left + 10.0, search_r.top, search_w - 20.0, 30.0),
            &self.fmt_body,
            if state.search_query.is_empty() {
                pal.secondary_text
            } else {
                pal.primary_text
            },
        );
        hits.push(HitRect {
            rect: search_r,
            action: UiAction::FocusSearch,
        });

        let filters = [
            ("All", LibraryFilter::All),
            ("Favorites", LibraryFilter::Favorites),
            ("Recent", LibraryFilter::Recent),
            ("Videos", LibraryFilter::Videos),
            ("Images", LibraryFilter::Images),
            ("GIF", LibraryFilter::Animated),
        ];
        let filter_avail = (c.right - c.left - search_w - 12.0).max(240.0);
        let fw = ((filter_avail - 30.0) / 6.0).max(40.0);
        for (i, (lbl, f)) in filters.iter().enumerate() {
            let fr = rect_f(
                c.left + search_w + 12.0 + i as f32 * (fw + 6.0),
                c.top + 38.0,
                fw,
                30.0,
            );
            self.btn(
                surface,
                hits,
                fr,
                lbl,
                UiAction::SetFilter(*f),
                pal,
                cx,
                cy,
                state.filter == *f,
            );
        }

        // Left: Thumbnail grid; Right: Preview & Playback Controls panel
        let panel_w = 300.0;
        let grid_w = (c.right - c.left - panel_w - 14.0).max(260.0);
        let grid_r = rect_f(c.left, c.top + 78.0, grid_w, c.bottom - c.top - 78.0);
        surface.draw_glass_card(grid_r, 12.0, pal, false);

        let items = state
            .cfg
            .wallpapers
            .query(state.filter, &state.search_query);
        let cols = ((grid_w - 20.0) / 172.0).floor().max(1.0) as usize;
        let card_w = (grid_w - 20.0 - (cols.saturating_sub(1) as f32 * 10.0)) / cols as f32;
        let card_h = 128.0;

        for (idx, item) in items.iter().take(12).enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            let x = grid_r.left + 10.0 + col as f32 * (card_w + 10.0);
            let y = grid_r.top + 10.0 + row as f32 * (card_h + 10.0);
            if y + card_h > grid_r.bottom - 6.0 {
                break;
            }
            let cr = rect_f(x, y, card_w, card_h);
            let selected = state.selected_wallpaper_id.as_deref() == Some(item.id.as_str());
            surface.draw_glass_card(cr, 10.0, pal, selected);
            let thumb_r = rect_f(x + 6.0, y + 6.0, card_w - 12.0, 82.0);
            if let Some(tp) = &item.thumbnail_path {
                if let Some(bmp) = state.thumb_cache.get(tp) {
                    surface.draw_bitmap(bmp, thumb_r, 1.0);
                } else {
                    surface.fill_rounded_rect(thumb_r, 6.0, pal.glass_overlay);
                }
            } else {
                surface.fill_rounded_rect(thumb_r, 6.0, pal.glass_overlay);
            }
            surface.draw_text(
                &item.title,
                rect_f(x + 8.0, y + 92.0, card_w - 16.0, 18.0),
                &self.fmt_small,
                pal.primary_text,
            );
            surface.draw_text(
                &format!(
                    "{}x{} {}",
                    item.width,
                    item.height,
                    if item.favorite { "*" } else { "" }
                ),
                rect_f(x + 8.0, y + 108.0, card_w - 16.0, 16.0),
                &self.fmt_small,
                pal.secondary_text,
            );
            hits.push(HitRect {
                rect: cr,
                action: UiAction::SelectWallpaper(item.id.clone()),
            });
        }

        // Right Preview & Settings panel (tuned so all sections + Vol % fit cleanly at 580px+)
        let pr = rect_f(
            c.right - panel_w,
            c.top + 78.0,
            panel_w,
            c.bottom - c.top - 78.0,
        );
        surface.draw_glass_card(pr, 12.0, pal, false);
        let px = pr.left + 12.0;
        let pw = panel_w - 24.0;
        let mut py = pr.top + 10.0;

        if let Some(sel) = state
            .selected_wallpaper_id
            .as_ref()
            .and_then(|id| state.cfg.wallpapers.items.iter().find(|w| &w.id == id))
        {
            surface.draw_text(
                &sel.title,
                rect_f(px, py, pw, 20.0),
                &self.fmt_h2,
                pal.primary_text,
            );
            py += 20.0;
            surface.draw_text(
                &format!("{:?}  ·  {}x{}", sel.kind, sel.width, sel.height),
                rect_f(px, py, pw, 16.0),
                &self.fmt_small,
                pal.secondary_text,
            );
            py += 20.0;
            self.btn(
                surface,
                hits,
                rect_f(px, py, pw, 28.0),
                "Apply Wallpaper",
                UiAction::ApplyWallpaper(sel.id.clone()),
                pal,
                cx,
                cy,
                true,
            );
            py += 32.0;
            self.btn(
                surface,
                hits,
                rect_f(px, py, 86.0, 24.0),
                if sel.favorite { "Unfav" } else { "Favorite" },
                UiAction::ToggleFavorite(sel.id.clone()),
                pal,
                cx,
                cy,
                sel.favorite,
            );
            self.btn(
                surface,
                hits,
                rect_f(px + 92.0, py, 92.0, 24.0),
                "Optimize",
                UiAction::OptimizeWallpaper(sel.id.clone()),
                pal,
                cx,
                cy,
                false,
            );
            self.btn(
                surface,
                hits,
                rect_f(px + 190.0, py, 86.0, 24.0),
                "Remove",
                UiAction::RemoveWallpaper(sel.id.clone()),
                pal,
                cx,
                cy,
                false,
            );
            py += 30.0;
        } else {
            surface.draw_text(
                "No wallpaper selected",
                rect_f(px, py, pw, 22.0),
                &self.fmt_body,
                pal.secondary_text,
            );
            py += 30.0;
        }

        // Monitor target selector + Display mode & Framing
        surface.draw_text(
            "MONITOR, DISPLAY & FRAMING",
            rect_f(px, py, pw, 16.0),
            &self.fmt_small,
            pal.accent,
        );
        py += 18.0;
        self.btn(
            surface,
            hits,
            rect_f(px, py, 74.0, 22.0),
            "All Mon",
            UiAction::SelectMonitor(None),
            pal,
            cx,
            cy,
            state.selected_monitor_id.is_none(),
        );
        for (i, mon) in state.monitors.iter().take(2).enumerate() {
            let mx = px + 80.0 + i as f32 * 98.0;
            self.btn(
                surface,
                hits,
                rect_f(mx, py, 92.0, 22.0),
                &format!("Mon {}", i + 1),
                UiAction::SelectMonitor(Some(mon.stable_id.clone())),
                pal,
                cx,
                cy,
                state.selected_monitor_id.as_deref() == Some(mon.stable_id.as_str()),
            );
        }
        py += 26.0;
        for (i, (lbl, dm)) in [
            ("PerMon", DisplayMode::PerMonitor),
            ("Dup", DisplayMode::Duplicate),
            ("Span", DisplayMode::Span),
        ]
        .iter()
        .enumerate()
        {
            self.btn(
                surface,
                hits,
                rect_f(px + i as f32 * 92.0, py, 86.0, 22.0),
                lbl,
                UiAction::SetDisplayMode(*dm),
                pal,
                cx,
                cy,
                state.cfg.settings.display_mode == *dm,
            );
        }
        py += 26.0;
        for (i, (lbl, fm)) in [
            ("Fill", FramingMode::Fill),
            ("Fit", FramingMode::Fit),
            ("Stretch", FramingMode::Stretch),
            ("Center", FramingMode::Center),
        ]
        .iter()
        .enumerate()
        {
            self.btn(
                surface,
                hits,
                rect_f(px + i as f32 * 69.0, py, 65.0, 22.0),
                lbl,
                UiAction::SetFramingMode(*fm),
                pal,
                cx,
                cy,
                state.cfg.settings.framing_mode == *fm,
            );
        }
        py += 28.0;

        // Speed & FPS
        surface.draw_text(
            &format!(
                "SPEED {:.2}x  &  FPS LIMIT",
                state.cfg.settings.playback_speed
            ),
            rect_f(px, py, pw, 16.0),
            &self.fmt_small,
            pal.accent,
        );
        py += 18.0;
        for (i, sp) in [0.5f32, 1.0, 1.5, 2.0].iter().enumerate() {
            self.btn(
                surface,
                hits,
                rect_f(px + i as f32 * 69.0, py, 65.0, 22.0),
                &format!("{sp}x"),
                UiAction::SetSpeed(*sp),
                pal,
                cx,
                cy,
                (state.cfg.settings.playback_speed - sp).abs() < 0.05,
            );
        }
        py += 26.0;
        for (i, (lbl, fps)) in [("Nat", 0u32), ("24", 24), ("30", 30), ("60", 60)]
            .iter()
            .enumerate()
        {
            self.btn(
                surface,
                hits,
                rect_f(px + i as f32 * 69.0, py, 65.0, 22.0),
                lbl,
                UiAction::SetFps(*fps),
                pal,
                cx,
                cy,
                state.cfg.settings.wallpaper_fps == *fps,
            );
        }
        py += 28.0;

        // Visual Adjustments (compact 2-col grid) + Explicit Wallpaper Volume
        let adj = &state.cfg.settings.visual_adjustments;
        surface.draw_text(
            "VISUAL ADJUSTMENTS & AUDIO",
            rect_f(px, py, pw, 16.0),
            &self.fmt_small,
            pal.accent,
        );
        py += 18.0;
        let adj_items: [(&str, f32, UiAction, UiAction); 5] = [
            (
                "Brt",
                adj.brightness,
                UiAction::AdjustBrightness(-0.1),
                UiAction::AdjustBrightness(0.1),
            ),
            (
                "Cnt",
                adj.contrast,
                UiAction::AdjustContrast(-0.1),
                UiAction::AdjustContrast(0.1),
            ),
            (
                "Sat",
                adj.saturation,
                UiAction::AdjustSaturation(-0.1),
                UiAction::AdjustSaturation(0.1),
            ),
            (
                "Hue",
                adj.hue,
                UiAction::AdjustHue(-0.1),
                UiAction::AdjustHue(0.1),
            ),
            (
                "Shp",
                adj.sharpness,
                UiAction::AdjustSharpness(-0.1),
                UiAction::AdjustSharpness(0.1),
            ),
        ];
        for (idx, (lbl, val, minus, plus)) in adj_items.into_iter().enumerate() {
            let col = idx % 2;
            let row = idx / 2;
            let ax = px + col as f32 * 141.0;
            let ay = py + row as f32 * 24.0;
            if ay + 22.0 > pr.bottom - 34.0 {
                break;
            }
            surface.draw_text(
                &format!("{lbl} {val:+.1}"),
                rect_f(ax, ay, 72.0, 20.0),
                &self.fmt_small,
                pal.primary_text,
            );
            self.btn(
                surface,
                hits,
                rect_f(ax + 74.0, ay, 28.0, 20.0),
                "-",
                minus,
                pal,
                cx,
                cy,
                false,
            );
            self.btn(
                surface,
                hits,
                rect_f(ax + 105.0, ay, 28.0, 20.0),
                "+",
                plus,
                pal,
                cx,
                cy,
                false,
            );
        }
        // Reset Visuals sits in the 6th slot of the 2x3 grid
        let reset_y = py + 2.0 * 24.0;
        if reset_y + 22.0 <= pr.bottom - 34.0 {
            self.btn(
                surface,
                hits,
                rect_f(px + 141.0, reset_y, 133.0, 20.0),
                "Reset Visuals",
                UiAction::ResetAdjustments,
                pal,
                cx,
                cy,
                false,
            );
        }

        let audio_y = (pr.bottom - 32.0).max(py + 74.0);
        let vol_pct = (state.cfg.settings.wallpaper_volume * 100.0).round() as u32;
        self.btn(
            surface,
            hits,
            rect_f(px, audio_y, 76.0, 24.0),
            if state.cfg.settings.wallpaper_muted {
                "Muted"
            } else {
                "Audio"
            },
            UiAction::ToggleWallpaperMute,
            pal,
            cx,
            cy,
            !state.cfg.settings.wallpaper_muted,
        );
        surface.draw_text(
            &format!("Vol: {vol_pct}%"),
            rect_f(px + 84.0, audio_y, 78.0, 24.0),
            &self.fmt_body,
            pal.primary_text,
        );
        self.btn(
            surface,
            hits,
            rect_f(px + 168.0, audio_y, 50.0, 24.0),
            "-",
            UiAction::SetWallpaperVolume((state.cfg.settings.wallpaper_volume - 0.1).max(0.0)),
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            hits,
            rect_f(px + 224.0, audio_y, 50.0, 24.0),
            "+",
            UiAction::SetWallpaperVolume((state.cfg.settings.wallpaper_volume + 0.1).min(1.0)),
            pal,
            cx,
            cy,
            false,
        );
    }

    fn render_playlists(
        &self,
        surface: &D2dWindowSurface,
        state: &UiAppState,
        pal: &GlassPalette,
        c: D2D_RECT_F,
        hits: &mut Vec<HitRect>,
    ) {
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        surface.draw_text(
            "Playlists & Rotation",
            rect_f(c.left, c.top, 280.0, 28.0),
            &self.fmt_h1,
            pal.primary_text,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.right - 150.0, c.top, 150.0, 30.0),
            "+ New Playlist",
            UiAction::CreatePlaylist,
            pal,
            cx,
            cy,
            false,
        );

        let left_r = rect_f(c.left, c.top + 40.0, 240.0, c.bottom - c.top - 40.0);
        surface.draw_glass_card(left_r, 12.0, pal, false);
        if state.cfg.playlists.playlists.is_empty() {
            surface.draw_text(
                "No playlists created",
                rect_f(left_r.left + 16.0, left_r.top + 20.0, 208.0, 22.0),
                &self.fmt_body,
                pal.secondary_text,
            );
        } else {
            for (i, pl) in state.cfg.playlists.playlists.iter().enumerate() {
                let pr = rect_f(
                    left_r.left + 10.0,
                    left_r.top + 12.0 + i as f32 * 44.0,
                    220.0,
                    36.0,
                );
                if pr.bottom > left_r.bottom - 8.0 {
                    break;
                }
                let sel = state.selected_playlist_id.as_deref() == Some(pl.id.as_str());
                let act = state.cfg.playlists.active_playlist_id.as_deref() == Some(pl.id.as_str());
                let lbl = if act {
                    format!("{} [Active]", pl.name)
                } else {
                    pl.name.clone()
                };
                self.btn(
                    surface,
                    hits,
                    pr,
                    &lbl,
                    UiAction::SelectPlaylist(pl.id.clone()),
                    pal,
                    cx,
                    cy,
                    sel,
                );
            }
        }

        let right_r = rect_f(
            c.left + 254.0,
            c.top + 40.0,
            c.right - c.left - 254.0,
            c.bottom - c.top - 40.0,
        );
        surface.draw_glass_card(right_r, 12.0, pal, false);
        let rx = right_r.left + 16.0;
        let ry = right_r.top + 16.0;
        let rw = right_r.right - right_r.left - 32.0;

        if let Some(pl) = state
            .selected_playlist_id
            .as_ref()
            .and_then(|id| state.cfg.playlists.playlists.iter().find(|p| &p.id == id))
        {
            surface.draw_text(
                &pl.name,
                rect_f(rx, ry, rw, 24.0),
                &self.fmt_h2,
                pal.primary_text,
            );
            let top_bw = ((rw - 16.0) / 3.0).min(156.0);
            self.btn(
                surface,
                hits,
                rect_f(rx, ry + 34.0, top_bw, 28.0),
                "Activate",
                UiAction::ActivatePlaylist(pl.id.clone()),
                pal,
                cx,
                cy,
                false,
            );
            self.btn(
                surface,
                hits,
                rect_f(rx + top_bw + 8.0, ry + 34.0, top_bw, 28.0),
                "+ Add Selected",
                UiAction::AddSelectedToPlaylist,
                pal,
                cx,
                cy,
                false,
            );
            self.btn(
                surface,
                hits,
                rect_f(rx + (top_bw + 8.0) * 2.0, ry + 34.0, top_bw, 28.0),
                "Delete",
                UiAction::DeletePlaylist(pl.id.clone()),
                pal,
                cx,
                cy,
                false,
            );

            let opt_bw = ((rw - 24.0) / 4.0).max(74.0);
            self.btn(
                surface,
                hits,
                rect_f(rx, ry + 72.0, opt_bw, 28.0),
                if pl.shuffle {
                    "Shuffle: ON"
                } else {
                    "Shuffle: OFF"
                },
                UiAction::TogglePlaylistShuffle,
                pal,
                cx,
                cy,
                pl.shuffle,
            );
            self.btn(
                surface,
                hits,
                rect_f(rx + opt_bw + 8.0, ry + 72.0, opt_bw, 28.0),
                if pl.repeat {
                    "Repeat: ON"
                } else {
                    "Repeat: OFF"
                },
                UiAction::TogglePlaylistRepeat,
                pal,
                cx,
                cy,
                pl.repeat,
            );
            self.btn(
                surface,
                hits,
                rect_f(rx + (opt_bw + 8.0) * 2.0, ry + 72.0, opt_bw, 28.0),
                if pl.timed_rotation {
                    "Rotate: ON"
                } else {
                    "Rotate: OFF"
                },
                UiAction::TogglePlaylistRotation,
                pal,
                cx,
                cy,
                pl.timed_rotation,
            );
            self.btn(
                surface,
                hits,
                rect_f(rx + (opt_bw + 8.0) * 3.0, ry + 72.0, opt_bw, 28.0),
                pl.interval.label(),
                UiAction::CyclePlaylistInterval,
                pal,
                cx,
                cy,
                false,
            );

            if pl.wallpaper_ids.is_empty() {
                surface.draw_text(
                    "This playlist is empty. Select a wallpaper in Wallpapers and click '+ Add Selected'.",
                    rect_f(rx, ry + 124.0, rw, 24.0),
                    &self.fmt_body,
                    pal.secondary_text,
                );
            } else {
                for (i, wid) in pl.wallpaper_ids.iter().enumerate() {
                    let y = ry + 116.0 + i as f32 * 36.0;
                    if y + 32.0 > right_r.bottom - 10.0 {
                        break;
                    }
                    let title = state
                        .cfg
                        .wallpapers
                        .items
                        .iter()
                        .find(|w| &w.id == wid)
                        .map(|w| w.title.as_str())
                        .unwrap_or(wid.as_str());
                    surface.draw_text(
                        &format!("{}. {title}", i + 1),
                        rect_f(rx, y, (rw - 148.0).max(80.0), 28.0),
                        &self.fmt_body,
                        pal.primary_text,
                    );
                    self.btn(
                        surface,
                        hits,
                        rect_f(right_r.right - 154.0, y, 56.0, 26.0),
                        "Up",
                        UiAction::MovePlaylistItemUp(i),
                        pal,
                        cx,
                        cy,
                        false,
                    );
                    self.btn(
                        surface,
                        hits,
                        rect_f(right_r.right - 92.0, y, 76.0, 26.0),
                        "Remove",
                        UiAction::RemoveFromPlaylist(wid.clone()),
                        pal,
                        cx,
                        cy,
                        false,
                    );
                }
            }
        } else {
            // Empty-state card with Create Playlist CTA
            let empty_w = (rw * 0.86).clamp(240.0, 380.0);
            let empty_h = 164.0;
            let ex = (right_r.left + right_r.right - empty_w) * 0.5;
            let ey = (right_r.top + right_r.bottom - empty_h) * 0.5;
            let empty_r = rect_f(ex, ey, empty_w, empty_h);
            surface.draw_glass_card(empty_r, 14.0, pal, false);
            surface.draw_nav_icon(
                2,
                rect_f(
                    (empty_r.left + empty_r.right) * 0.5 - 14.0,
                    ey + 18.0,
                    28.0,
                    28.0,
                ),
                pal.accent,
            );
            surface.draw_text(
                "Create Your First Playlist",
                rect_f(ex + 16.0, ey + 52.0, empty_w - 32.0, 24.0),
                &self.fmt_center,
                pal.primary_text,
            );
            surface.draw_text(
                "Automatically rotate wallpapers on a schedule or shuffle favorites.",
                rect_f(ex + 16.0, ey + 78.0, empty_w - 32.0, 20.0),
                &self.fmt_small_center,
                pal.secondary_text,
            );
            self.btn(
                surface,
                hits,
                rect_f(
                    (empty_r.left + empty_r.right - 168.0) * 0.5,
                    ey + 110.0,
                    168.0,
                    34.0,
                ),
                "Create Playlist",
                UiAction::CreatePlaylist,
                pal,
                cx,
                cy,
                true,
            );
        }
    }

    fn render_media(
        &self,
        surface: &D2dWindowSurface,
        state: &UiAppState,
        pal: &GlassPalette,
        c: D2D_RECT_F,
        hits: &mut Vec<HitRect>,
    ) {
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        let full_w = c.right - c.left;
        surface.draw_text(
            "Media Center & Audio",
            rect_f(c.left, c.top, (full_w - 356.0).max(160.0), 28.0),
            &self.fmt_h1,
            pal.primary_text,
        );
        if let Some(next_sess) = state.status.media_sessions.iter().find(|s| !s.is_active) {
            self.btn(
                surface,
                hits,
                rect_f(c.right - 344.0, c.top, 166.0, 30.0),
                &format!("Switch: {}", next_sess.source_display_name),
                UiAction::SelectMediaSession(next_sess.session_id.clone()),
                pal,
                cx,
                cy,
                false,
            );
        }
        self.btn(
            surface,
            hits,
            rect_f(c.right - 170.0, c.top, 170.0, 30.0),
            "Show Media Flyout",
            UiAction::PreviewFlyout(FlyoutKind::Media),
            pal,
            cx,
            cy,
            false,
        );

        let card = rect_f(c.left, c.top + 38.0, full_w, 164.0);
        surface.draw_glass_card(card, 14.0, pal, false);
        let art_r = rect_f(card.left + 16.0, card.top + 16.0, 118.0, 118.0);
        surface.fill_rounded_rect(art_r, 12.0, pal.glass_overlay);

        if let Some(m) = &state.status.active_media {
            if let Some(art_path) = &m.artwork_path {
                if let Some(bmp) = state.thumb_cache.get(art_path) {
                    surface.draw_bitmap(bmp, art_r, 1.0);
                }
            }
            surface.stroke_rounded_rect(art_r, 12.0, 1.0, pal.border.with_alpha(0.6));
            surface.draw_text(
                &m.source_display_name,
                rect_f(
                    card.left + 150.0,
                    card.top + 14.0,
                    (full_w - 310.0).max(120.0),
                    18.0,
                ),
                &self.fmt_small,
                pal.accent,
            );
            surface.draw_text(
                &m.title,
                rect_f(card.left + 150.0, card.top + 34.0, full_w - 170.0, 24.0),
                &self.fmt_h2,
                pal.primary_text,
            );
            surface.draw_text(
                &format!("{}  —  {}", m.artist, m.album),
                rect_f(card.left + 150.0, card.top + 60.0, full_w - 170.0, 20.0),
                &self.fmt_body,
                pal.secondary_text,
            );

            let pb_w = (full_w - 280.0).max(160.0);
            let pb_bg = rect_f(card.left + 150.0, card.top + 90.0, pb_w, 6.0);
            surface.fill_rounded_rect(pb_bg, 3.0, pal.border);
            let prog = pb_w * m.progress_ratio();
            if prog > 0.0 {
                surface.fill_rounded_rect(
                    rect_f(card.left + 150.0, card.top + 90.0, prog, 6.0),
                    3.0,
                    pal.accent,
                );
            }
            surface.draw_text(
                &format!(
                    "{} / {}",
                    format_duration_ms(m.position_ms),
                    format_duration_ms(m.duration_ms)
                ),
                rect_f(card.left + 156.0 + pb_w, card.top + 83.0, 100.0, 18.0),
                &self.fmt_small,
                pal.secondary_text,
            );
            // Clickable quick seek buttons (25% / 50% / 75%)
            self.btn(
                surface,
                hits,
                rect_f(card.right - 140.0, card.top + 14.0, 40.0, 22.0),
                "25%",
                UiAction::SeekMedia(0.25),
                pal,
                cx,
                cy,
                false,
            );
            self.btn(
                surface,
                hits,
                rect_f(card.right - 96.0, card.top + 14.0, 40.0, 22.0),
                "50%",
                UiAction::SeekMedia(0.50),
                pal,
                cx,
                cy,
                false,
            );
            self.btn(
                surface,
                hits,
                rect_f(card.right - 52.0, card.top + 14.0, 40.0, 22.0),
                "75%",
                UiAction::SeekMedia(0.75),
                pal,
                cx,
                cy,
                false,
            );

            let is_playing = m.status == MediaPlaybackStatus::Playing;
            self.btn(
                surface,
                hits,
                rect_f(card.left + 150.0, card.top + 112.0, 82.0, 30.0),
                if m.shuffle { "Shuffle*" } else { "Shuffle" },
                UiAction::MediaAction(IpcMediaAction::ToggleShuffle),
                pal,
                cx,
                cy,
                m.shuffle,
            );
            self.btn(
                surface,
                hits,
                rect_f(card.left + 240.0, card.top + 112.0, 74.0, 30.0),
                "Prev",
                UiAction::MediaAction(IpcMediaAction::Previous),
                pal,
                cx,
                cy,
                false,
            );
            self.btn(
                surface,
                hits,
                rect_f(card.left + 322.0, card.top + 112.0, 92.0, 30.0),
                if is_playing { "Pause" } else { "Play" },
                UiAction::MediaAction(IpcMediaAction::PlayPause),
                pal,
                cx,
                cy,
                is_playing,
            );
            self.btn(
                surface,
                hits,
                rect_f(card.left + 422.0, card.top + 112.0, 74.0, 30.0),
                "Next",
                UiAction::MediaAction(IpcMediaAction::Next),
                pal,
                cx,
                cy,
                false,
            );
            let rep_lbl = match m.repeat {
                RepeatMode::Track => "Rep 1",
                RepeatMode::List => "Rep All",
                RepeatMode::None => "Repeat",
            };
            self.btn(
                surface,
                hits,
                rect_f(card.left + 504.0, card.top + 112.0, 88.0, 30.0),
                rep_lbl,
                UiAction::MediaAction(IpcMediaAction::CycleRepeat),
                pal,
                cx,
                cy,
                m.repeat != RepeatMode::None,
            );
        } else {
            surface.draw_nav_icon(3, art_r, pal.accent.with_alpha(0.65));
            surface.stroke_rounded_rect(art_r, 12.0, 1.0, pal.border.with_alpha(0.6));
            surface.draw_text(
                "No active GSMTC media session detected",
                rect_f(
                    card.left + 150.0,
                    card.top + 56.0,
                    (full_w - 170.0).max(160.0),
                    24.0,
                ),
                &self.fmt_h2,
                pal.secondary_text,
            );
        }

        // Bottom row: Left = Per-App Volume Mixer; Right = Live Audio Visualizer + App Filtering
        let hw = (full_w - 14.0) * 0.5;
        let mixer_r = rect_f(
            c.left,
            c.top + 214.0,
            hw,
            (c.bottom - c.top - 214.0).max(200.0),
        );
        surface.draw_glass_card(mixer_r, 14.0, pal, false);
        surface.draw_text(
            "PER-APP VOLUME MIXER",
            rect_f(mixer_r.left + 14.0, mixer_r.top + 10.0, hw - 120.0, 18.0),
            &self.fmt_small,
            pal.accent,
        );
        self.btn(
            surface,
            hits,
            rect_f(mixer_r.right - 110.0, mixer_r.top + 8.0, 96.0, 24.0),
            "Mixer Flyout",
            UiAction::PreviewFlyout(FlyoutKind::Volume),
            pal,
            cx,
            cy,
            false,
        );

        // Master Volume row
        let my = mixer_r.top + 38.0;
        surface.draw_text(
            &format!("Master: {}%", state.status.master_volume),
            rect_f(mixer_r.left + 14.0, my, (hw - 192.0).max(80.0), 24.0),
            &self.fmt_body,
            pal.primary_text,
        );
        self.btn(
            surface,
            hits,
            rect_f(mixer_r.right - 170.0, my, 42.0, 24.0),
            "-5",
            UiAction::SetMasterVolume(state.status.master_volume.saturating_sub(5)),
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            hits,
            rect_f(mixer_r.right - 122.0, my, 42.0, 24.0),
            "+5",
            UiAction::SetMasterVolume(state.status.master_volume.saturating_add(5).min(100)),
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            hits,
            rect_f(mixer_r.right - 74.0, my, 60.0, 24.0),
            if state.status.master_muted {
                "Unmute"
            } else {
                "Mute"
            },
            UiAction::ToggleMasterMute,
            pal,
            cx,
            cy,
            state.status.master_muted,
        );

        for (i, app) in state.status.app_volumes.iter().take(4).enumerate() {
            let ay = my + 34.0 + i as f32 * 32.0;
            surface.draw_text(
                &format!("{} ({}%)", app.app_name, app.volume_percent),
                rect_f(mixer_r.left + 14.0, ay, (hw - 190.0).max(80.0), 24.0),
                &self.fmt_small,
                pal.secondary_text,
            );
            self.btn(
                surface,
                hits,
                rect_f(mixer_r.right - 170.0, ay, 42.0, 22.0),
                "-5",
                UiAction::SetAppVolume(app.pid, app.volume_percent.saturating_sub(5)),
                pal,
                cx,
                cy,
                false,
            );
            self.btn(
                surface,
                hits,
                rect_f(mixer_r.right - 122.0, ay, 42.0, 22.0),
                "+5",
                UiAction::SetAppVolume(app.pid, app.volume_percent.saturating_add(5).min(100)),
                pal,
                cx,
                cy,
                false,
            );
            self.btn(
                surface,
                hits,
                rect_f(mixer_r.right - 74.0, ay, 60.0, 22.0),
                if app.muted { "Unm" } else { "Mute" },
                UiAction::ToggleAppMute(app.pid),
                pal,
                cx,
                cy,
                app.muted,
            );
        }
        if state.status.app_volumes.is_empty() {
            surface.draw_text(
                "Play audio in any app to control per-app levels here.",
                rect_f(mixer_r.left + 14.0, my + 42.0, hw - 28.0, 24.0),
                &self.fmt_small,
                pal.secondary_text,
            );
        }

        // Right card: Audio Visualizer + Media Session App Filtering
        let right_r = rect_f(
            c.left + hw + 14.0,
            c.top + 214.0,
            hw,
            (c.bottom - c.top - 214.0).max(200.0),
        );
        surface.draw_glass_card(right_r, 14.0, pal, false);
        surface.draw_text(
            "AUDIO VISUALIZER & APP FILTERING",
            rect_f(right_r.left + 14.0, right_r.top + 10.0, hw - 28.0, 18.0),
            &self.fmt_small,
            pal.accent,
        );

        // Live 16-band spectrum preview
        let vis_box = rect_f(right_r.left + 14.0, right_r.top + 34.0, hw - 28.0, 46.0);
        surface.fill_rounded_rect(vis_box, 8.0, pal.glass_overlay);
        let slot = (hw - 44.0) / 16.0;
        for (i, &v) in state.status.spectrum.iter().enumerate() {
            let amp = v.clamp(0.1, 1.0);
            let bh = 36.0 * amp;
            surface.fill_rounded_rect(
                rect_f(
                    vis_box.left + 8.0 + i as f32 * slot,
                    vis_box.bottom - 5.0 - bh,
                    (slot * 0.62).max(4.0),
                    bh,
                ),
                2.0,
                pal.accent.with_alpha(0.45 + amp * 0.5),
            );
        }

        let vy = right_r.top + 88.0;
        let vis_bw = ((hw - 44.0) / 3.0).max(64.0);
        for (i, (lbl, st)) in [
            ("Bars", VisualizerStyle::Bars),
            ("Mirror", VisualizerStyle::Mirror),
            ("Pulse", VisualizerStyle::Pulse),
        ]
        .iter()
        .enumerate()
        {
            self.btn(
                surface,
                hits,
                rect_f(
                    right_r.left + 14.0 + i as f32 * (vis_bw + 8.0),
                    vy,
                    vis_bw,
                    24.0,
                ),
                lbl,
                UiAction::SetVisualizerStyle(*st),
                pal,
                cx,
                cy,
                state.cfg.settings.visualizer_style == *st,
            );
        }

        // App filtering chips with unambiguous Allow / Blocked labels
        surface.draw_text(
            "MEDIA APP FILTER (Click to Allow / Block)",
            rect_f(right_r.left + 14.0, vy + 34.0, hw - 28.0, 18.0),
            &self.fmt_small,
            pal.accent,
        );
        let mut apps: Vec<String> = vec![
            "Spotify".into(),
            "Chrome".into(),
            "Edge".into(),
            "VLC".into(),
            "Firefox".into(),
        ];
        for s in &state.status.media_sessions {
            if !s.source_display_name.is_empty()
                && !apps
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(&s.source_display_name))
            {
                apps.push(s.source_display_name.clone());
            }
        }
        let chip_w = ((hw - 36.0) / 2.0).max(96.0);
        for (i, app_name) in apps.iter().take(6).enumerate() {
            let col = i % 2;
            let row = i / 2;
            let bx = right_r.left + 14.0 + col as f32 * (chip_w + 8.0);
            let by = vy + 56.0 + row as f32 * 28.0;
            if by + 24.0 > right_r.bottom - 8.0 {
                break;
            }
            let blocked =
                is_media_app_blocked(app_name, app_name, &state.cfg.settings.blocked_media_apps);
            let lbl = if blocked {
                format!("Blocked: {app_name}")
            } else {
                format!("Allow: {app_name}")
            };
            let br = rect_f(bx, by, chip_w, 24.0);
            if blocked {
                let hov = hit_test(br, cx, cy);
                surface.fill_rounded_rect(
                    br,
                    8.0,
                    pal.danger.with_alpha(if hov { 0.28 } else { 0.16 }),
                );
                surface.stroke_rounded_rect(br, 8.0, 1.0, pal.danger.with_alpha(0.65));
                surface.draw_text(&lbl, br, &self.fmt_small_center, pal.primary_text);
                hits.push(HitRect {
                    rect: br,
                    action: UiAction::ToggleBlockedMediaApp(app_name.clone()),
                });
            } else {
                self.btn(
                    surface,
                    hits,
                    br,
                    &lbl,
                    UiAction::ToggleBlockedMediaApp(app_name.clone()),
                    pal,
                    cx,
                    cy,
                    true,
                );
            }
        }
    }

    fn render_flyouts(
        &self,
        surface: &D2dWindowSurface,
        state: &UiAppState,
        pal: &GlassPalette,
        c: D2D_RECT_F,
        hits: &mut Vec<HitRect>,
    ) {
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        let full_w = c.right - c.left;
        let hw = (full_w - 14.0) * 0.5;
        surface.draw_text(
            "Flyouts, Custom Timer & Always on Top",
            rect_f(c.left, c.top, full_w, 28.0),
            &self.fmt_h1,
            pal.primary_text,
        );

        // Top Left: Custom Flyout Timing
        let time_card = rect_f(c.left, c.top + 36.0, hw, 128.0);
        surface.draw_glass_card(time_card, 12.0, pal, false);
        let dur_label = if state.cfg.settings.flyout_persistent {
            "Persistent (Never Auto-Hide)".to_string()
        } else {
            format!(
                "Custom Duration: {:.1}s",
                state.cfg.settings.flyout_timeout_ms as f32 / 1000.0
            )
        };
        surface.draw_text(
            &dur_label,
            rect_f(time_card.left + 14.0, time_card.top + 10.0, hw - 28.0, 18.0),
            &self.fmt_small,
            pal.accent,
        );
        let bw4 = ((hw - 52.0) / 4.0).max(52.0);
        self.btn(
            surface,
            hits,
            rect_f(time_card.left + 14.0, time_card.top + 34.0, bw4, 26.0),
            "-1.0s",
            UiAction::AdjustFlyoutTimeout(-1000),
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            hits,
            rect_f(
                time_card.left + 14.0 + (bw4 + 8.0),
                time_card.top + 34.0,
                bw4,
                26.0,
            ),
            "-0.5s",
            UiAction::AdjustFlyoutTimeout(-500),
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            hits,
            rect_f(
                time_card.left + 14.0 + (bw4 + 8.0) * 2.0,
                time_card.top + 34.0,
                bw4,
                26.0,
            ),
            "+0.5s",
            UiAction::AdjustFlyoutTimeout(500),
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            hits,
            rect_f(
                time_card.left + 14.0 + (bw4 + 8.0) * 3.0,
                time_card.top + 34.0,
                bw4,
                26.0,
            ),
            "+1.0s",
            UiAction::AdjustFlyoutTimeout(1000),
            pal,
            cx,
            cy,
            false,
        );

        for (i, (lbl, ms)) in [
            ("1.5s", 1500u32),
            ("4.5s", 4500),
            ("10s", 10_000),
            ("30s", 30_000),
        ]
        .iter()
        .enumerate()
        {
            self.btn(
                surface,
                hits,
                rect_f(
                    time_card.left + 14.0 + i as f32 * (bw4 + 8.0),
                    time_card.top + 66.0,
                    bw4,
                    24.0,
                ),
                lbl,
                UiAction::SetFlyoutTimeout(*ms),
                pal,
                cx,
                cy,
                !state.cfg.settings.flyout_persistent
                    && state.cfg.settings.flyout_timeout_ms == *ms,
            );
        }
        self.btn(
            surface,
            hits,
            rect_f(time_card.left + 14.0, time_card.top + 96.0, hw - 28.0, 24.0),
            if state.cfg.settings.flyout_persistent {
                "Never Auto-Hide (Persistent): ON"
            } else {
                "Never Auto-Hide (Persistent): OFF"
            },
            UiAction::ToggleFlyoutPersistent,
            pal,
            cx,
            cy,
            state.cfg.settings.flyout_persistent,
        );

        // Top Right: Always-on-Top & Media Layout
        let aot_card = rect_f(c.left + hw + 14.0, c.top + 36.0, hw, 128.0);
        surface.draw_glass_card(aot_card, 12.0, pal, false);
        surface.draw_text(
            "ALWAYS ON TOP & MEDIA LAYOUT",
            rect_f(aot_card.left + 14.0, aot_card.top + 10.0, hw - 28.0, 18.0),
            &self.fmt_small,
            pal.accent,
        );
        let bw3 = ((hw - 44.0) / 3.0).max(74.0);
        self.btn(
            surface,
            hits,
            rect_f(aot_card.left + 14.0, aot_card.top + 34.0, bw3, 28.0),
            if state.cfg.settings.main_window_always_on_top {
                "Main: Top"
            } else {
                "Main: Norm"
            },
            UiAction::ToggleMainWindowAlwaysOnTop,
            pal,
            cx,
            cy,
            state.cfg.settings.main_window_always_on_top,
        );
        self.btn(
            surface,
            hits,
            rect_f(
                aot_card.left + 14.0 + (bw3 + 8.0),
                aot_card.top + 34.0,
                bw3,
                28.0,
            ),
            if state.cfg.settings.flyouts_always_on_top {
                "Flyout: Top"
            } else {
                "Flyout: Norm"
            },
            UiAction::ToggleFlyoutsAlwaysOnTop,
            pal,
            cx,
            cy,
            state.cfg.settings.flyouts_always_on_top,
        );
        self.btn(
            surface,
            hits,
            rect_f(
                aot_card.left + 14.0 + (bw3 + 8.0) * 2.0,
                aot_card.top + 34.0,
                bw3,
                28.0,
            ),
            if state.cfg.settings.widgets_always_on_top {
                "Widget: Top"
            } else {
                "Widget: Desk"
            },
            UiAction::ToggleWidgetsAlwaysOnTop,
            pal,
            cx,
            cy,
            state.cfg.settings.widgets_always_on_top,
        );

        surface.draw_text(
            "Media Flyout Layout:",
            rect_f(aot_card.left + 14.0, aot_card.top + 68.0, hw - 28.0, 18.0),
            &self.fmt_small,
            pal.secondary_text,
        );
        for (i, (lbl, ly)) in [
            ("Compact", MediaFlyoutLayout::Compact),
            ("Full", MediaFlyoutLayout::Full),
            ("Visualizer", MediaFlyoutLayout::Visualizer),
        ]
        .iter()
        .enumerate()
        {
            self.btn(
                surface,
                hits,
                rect_f(
                    aot_card.left + 14.0 + i as f32 * (bw3 + 8.0),
                    aot_card.top + 90.0,
                    bw3,
                    28.0,
                ),
                lbl,
                UiAction::SetMediaFlyoutLayout(*ly),
                pal,
                cx,
                cy,
                state.cfg.settings.media_flyout_layout == *ly,
            );
        }

        // Middle: 6 Independent Flyouts (2 columns x 3 rows)
        let items = [
            (
                "Media Flyout",
                FlyoutKind::Media,
                state.cfg.settings.media_flyout_enabled,
            ),
            (
                "Up Next Flyout",
                FlyoutKind::UpNext,
                state.cfg.settings.up_next_flyout_enabled,
            ),
            (
                "Lock Keys Flyout",
                FlyoutKind::LockKeys,
                state.cfg.settings.lock_keys_flyout_enabled,
            ),
            (
                "Volume Mixer Flyout",
                FlyoutKind::Volume,
                state.cfg.settings.volume_flyout_enabled,
            ),
            (
                "Brightness Flyout",
                FlyoutKind::Brightness,
                state.cfg.settings.brightness_flyout_enabled,
            ),
            (
                "Wallpaper Controls",
                FlyoutKind::Wallpaper,
                state.cfg.settings.wallpaper_flyout_enabled,
            ),
        ];

        for (i, (name, kind, enabled)) in items.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let x = c.left + col as f32 * (hw + 14.0);
            let y = c.top + 176.0 + row as f32 * 44.0;
            let card = rect_f(x, y, hw, 38.0);
            surface.draw_glass_card(card, 10.0, pal, false);
            surface.draw_text(
                name,
                rect_f(x + 12.0, y, hw - 178.0, 38.0),
                &self.fmt_body,
                pal.primary_text,
            );
            self.btn(
                surface,
                hits,
                rect_f(x + hw - 160.0, y + 6.0, 74.0, 26.0),
                if *enabled { "On" } else { "Off" },
                UiAction::ToggleFlyoutEnabled(*kind),
                pal,
                cx,
                cy,
                *enabled,
            );
            self.btn(
                surface,
                hits,
                rect_f(x + hw - 80.0, y + 6.0, 70.0, 26.0),
                "Preview",
                UiAction::PreviewFlyout(*kind),
                pal,
                cx,
                cy,
                false,
            );
        }

        // Bottom: Position selector
        let pos_card = rect_f(c.left, c.top + 314.0, full_w, 78.0);
        surface.draw_glass_card(pos_card, 12.0, pal, false);
        surface.draw_text(
            "FLYOUT POSITION",
            rect_f(pos_card.left + 14.0, pos_card.top + 8.0, 240.0, 18.0),
            &self.fmt_small,
            pal.accent,
        );
        let positions = [
            ("Top Left", FlyoutPosition::TopLeft),
            ("Top Center", FlyoutPosition::TopCenter),
            ("Top Right", FlyoutPosition::TopRight),
            ("Bot Left", FlyoutPosition::BottomLeft),
            ("Bot Center", FlyoutPosition::BottomCenter),
            ("Bot Right", FlyoutPosition::BottomRight),
        ];
        let pw = ((full_w - 68.0) / 6.0).max(80.0);
        for (i, (lbl, pos)) in positions.iter().enumerate() {
            let bx = pos_card.left + 14.0 + i as f32 * (pw + 8.0);
            self.btn(
                surface,
                hits,
                rect_f(bx, pos_card.top + 34.0, pw, 30.0),
                lbl,
                UiAction::SetFlyoutPosition(*pos),
                pal,
                cx,
                cy,
                state.cfg.settings.flyout_position == *pos,
            );
        }
    }

    fn render_widgets(
        &self,
        surface: &D2dWindowSurface,
        state: &UiAppState,
        pal: &GlassPalette,
        c: D2D_RECT_F,
        hits: &mut Vec<HitRect>,
    ) {
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        let full_w = c.right - c.left;
        surface.draw_text(
            "Desktop & Taskbar Widgets",
            rect_f(c.left, c.top, (full_w - 350.0).max(160.0), 28.0),
            &self.fmt_h1,
            pal.primary_text,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.right - 340.0, c.top, 160.0, 30.0),
            if state.cfg.settings.widgets_enabled {
                "All Widgets: ON"
            } else {
                "All Widgets: OFF"
            },
            UiAction::ToggleGlobalWidgets,
            pal,
            cx,
            cy,
            state.cfg.settings.widgets_enabled,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.right - 170.0, c.top, 170.0, 30.0),
            if state.cfg.settings.taskbar_widget_enabled {
                "Taskbar Pill: ON"
            } else {
                "Taskbar Pill: OFF"
            },
            UiAction::ToggleTaskbarWidget,
            pal,
            cx,
            cy,
            state.cfg.settings.taskbar_widget_enabled,
        );

        for (i, w) in state.cfg.widgets.widgets.iter().enumerate() {
            let y = c.top + 44.0 + i as f32 * 64.0;
            let row = rect_f(c.left, y, full_w, 56.0);
            surface.draw_glass_card(row, 12.0, pal, false);
            surface.draw_text(
                &format!("{:?}   (Pos: {}, {})", w.kind, w.x, w.y),
                rect_f(row.left + 16.0, y + 16.0, (full_w - 392.0).max(120.0), 24.0),
                &self.fmt_h2,
                pal.primary_text,
            );
            self.btn(
                surface,
                hits,
                rect_f(row.right - 366.0, y + 13.0, 88.0, 30.0),
                if w.enabled { "Shown" } else { "Hidden" },
                UiAction::ToggleWidget(w.id.clone()),
                pal,
                cx,
                cy,
                w.enabled,
            );
            self.btn(
                surface,
                hits,
                rect_f(row.right - 270.0, y + 13.0, 92.0, 30.0),
                if w.locked { "Locked" } else { "Unlocked" },
                UiAction::ToggleWidgetLock(w.id.clone()),
                pal,
                cx,
                cy,
                w.locked,
            );

            // Cycle opacity cleanly through 50% -> 70% -> 85% -> 92% -> 100%
            let op_pct = (w.opacity * 100.0).round() as u32;
            let next_op = if w.opacity < 0.60 {
                0.70
            } else if w.opacity < 0.80 {
                0.85
            } else if w.opacity < 0.90 {
                0.92
            } else if w.opacity < 0.98 {
                1.00
            } else {
                0.50
            };
            self.btn(
                surface,
                hits,
                rect_f(row.right - 170.0, y + 13.0, 156.0, 30.0),
                &format!("Opacity: {op_pct}% (Cycle)"),
                UiAction::SetWidgetOpacity(w.id.clone(), next_op),
                pal,
                cx,
                cy,
                false,
            );
        }

        let by = c.top + 312.0;
        let clock_24h = state
            .cfg
            .widgets
            .widgets
            .iter()
            .find(|w| w.id == "clock_widget")
            .is_some_and(|w| w.clock_24h);
        let pill_on = state.cfg.settings.taskbar_widget_enabled;

        self.btn(
            surface,
            hits,
            rect_f(c.left, by, 148.0, 30.0),
            if clock_24h {
                "Clock: 24h"
            } else {
                "Clock: 12h"
            },
            UiAction::ToggleClock24h,
            pal,
            cx,
            cy,
            clock_24h,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.left + 156.0, by, 176.0, 30.0),
            if state.cfg.settings.widgets_always_on_top {
                "Widgets: Always Top"
            } else {
                "Widgets: On Desktop"
            },
            UiAction::ToggleWidgetsAlwaysOnTop,
            pal,
            cx,
            cy,
            state.cfg.settings.widgets_always_on_top,
        );

        let vis_r = rect_f(
            c.left + 340.0,
            by,
            (c.right - c.left - 340.0).max(180.0),
            30.0,
        );
        if pill_on {
            self.btn(
                surface,
                hits,
                vis_r,
                if state.cfg.settings.taskbar_visualizer_enabled {
                    "Taskbar Visualizer: ON"
                } else {
                    "Taskbar Visualizer: OFF"
                },
                UiAction::ToggleTaskbarVisualizer,
                pal,
                cx,
                cy,
                state.cfg.settings.taskbar_visualizer_enabled,
            );
        } else {
            self.btn_dimmed(
                surface,
                hits,
                vis_r,
                "Visualizer: Enable Taskbar Pill first",
                UiAction::ToggleTaskbarVisualizer,
                pal,
                cx,
                cy,
            );
        }

        let py = by + 40.0;
        for (i, (lbl, pos)) in [
            ("Pill Left", TaskbarPillPosition::Left),
            ("Pill Center", TaskbarPillPosition::Center),
            ("Pill Right", TaskbarPillPosition::Right),
        ]
        .iter()
        .enumerate()
        {
            let pr = rect_f(c.left + i as f32 * 124.0, py, 116.0, 28.0);
            if pill_on {
                self.btn(
                    surface,
                    hits,
                    pr,
                    lbl,
                    UiAction::SetTaskbarPillPosition(*pos),
                    pal,
                    cx,
                    cy,
                    state.cfg.settings.taskbar_pill_position == *pos,
                );
            } else {
                self.btn_dimmed(
                    surface,
                    hits,
                    pr,
                    lbl,
                    UiAction::SetTaskbarPillPosition(*pos),
                    pal,
                    cx,
                    cy,
                );
            }
        }
        if !pill_on {
            surface.draw_text(
                "Enable Taskbar Pill first to position the taskbar pill",
                rect_f(
                    c.left + 376.0,
                    py,
                    (c.right - c.left - 376.0).max(120.0),
                    28.0,
                ),
                &self.fmt_small,
                pal.secondary_text.with_alpha(0.75),
            );
        }
    }

    fn render_automation(
        &self,
        surface: &D2dWindowSurface,
        state: &UiAppState,
        pal: &GlassPalette,
        c: D2D_RECT_F,
        hits: &mut Vec<HitRect>,
    ) {
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        let full_w = c.right - c.left;
        surface.draw_text(
            "Automation Engine",
            rect_f(c.left, c.top, 280.0, 28.0),
            &self.fmt_h1,
            pal.primary_text,
        );

        let toggles = [
            (
                "Fullscreen App Pause",
                state.cfg.settings.pause_in_fullscreen,
                UiAction::ToggleFullscreenPause,
            ),
            (
                "Pause on Battery Saver",
                state.cfg.settings.pause_on_battery_saver,
                UiAction::ToggleBatterySaverPause,
            ),
            (
                "Pause Whenever on Battery",
                state.cfg.automation.pause_on_battery,
                UiAction::ToggleBatteryPause,
            ),
            (
                "Auto-Mute in Fullscreen",
                state.cfg.settings.auto_mute_in_fullscreen,
                UiAction::ToggleAutoMuteFullscreen,
            ),
            (
                "Auto-Mute on Other Audio",
                state.cfg.settings.auto_mute_on_other_audio,
                UiAction::ToggleAutoMuteOtherAudio,
            ),
            (
                "Sync with Windows Light/Dark Theme",
                state.cfg.automation.theme_sync_enabled,
                UiAction::ToggleThemeSync,
            ),
            (
                "Scheduled Wallpaper Rotation",
                state.cfg.automation.scheduled_wallpaper_enabled,
                UiAction::ToggleScheduledWallpaper,
            ),
        ];

        for (i, (lbl, on, act)) in toggles.into_iter().enumerate() {
            let y = c.top + 38.0 + i as f32 * 36.0;
            let row = rect_f(c.left, y, full_w, 31.0);
            surface.draw_glass_card(row, 9.0, pal, false);
            surface.draw_text(
                lbl,
                rect_f(row.left + 14.0, y, (full_w - 134.0).max(120.0), 31.0),
                &self.fmt_body,
                pal.primary_text,
            );
            self.btn(
                surface,
                hits,
                rect_f(row.right - 108.0, y + 3.0, 96.0, 25.0),
                if on { "Enabled" } else { "Disabled" },
                act,
                pal,
                cx,
                cy,
                on,
            );
        }

        let rules_y = c.top + 300.0;
        surface.draw_text(
            "APPLICATION PAUSE RULES",
            rect_f(c.left, rules_y, 260.0, 22.0),
            &self.fmt_small,
            pal.accent,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.right - 160.0, rules_y - 2.0, 160.0, 26.0),
            "+ Add Sample Rule",
            UiAction::AddGameAppRule,
            pal,
            cx,
            cy,
            false,
        );
        for (i, r) in state.cfg.automation.app_rules.iter().take(4).enumerate() {
            let y = rules_y + 28.0 + i as f32 * 36.0;
            if y + 30.0 > c.bottom {
                break;
            }
            let row = rect_f(c.left, y, full_w, 30.0);
            surface.draw_glass_card(row, 8.0, pal, false);
            surface.draw_text(
                &format!("{} ({})", r.name, r.process_names.join(", ")),
                rect_f(row.left + 12.0, y, (full_w - 124.0).max(140.0), 30.0),
                &self.fmt_small,
                pal.primary_text,
            );
            self.btn(
                surface,
                hits,
                rect_f(row.right - 102.0, y + 3.0, 90.0, 24.0),
                if r.enabled { "Active" } else { "Off" },
                UiAction::ToggleAppRule(r.id.clone()),
                pal,
                cx,
                cy,
                r.enabled,
            );
        }
    }

    fn render_appearance(
        &self,
        surface: &D2dWindowSurface,
        state: &UiAppState,
        pal: &GlassPalette,
        c: D2D_RECT_F,
        hits: &mut Vec<HitRect>,
    ) {
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        let full_w = c.right - c.left;
        surface.draw_text(
            "Crystal Clear Glass Appearance",
            rect_f(c.left, c.top, full_w, 28.0),
            &self.fmt_h1,
            pal.primary_text,
        );

        let mut y = c.top + 40.0;
        surface.draw_text(
            "GLASS PRESETS",
            rect_f(c.left, y, 200.0, 18.0),
            &self.fmt_small,
            pal.accent,
        );
        y += 22.0;
        let gp_w = ((full_w - 30.0) / 4.0).max(100.0);
        for (i, gp) in [
            GlassPreset::Crystal,
            GlassPreset::Frosted,
            GlassPreset::DeepGlass,
            GlassPreset::UltraClear,
        ]
        .iter()
        .enumerate()
        {
            self.btn(
                surface,
                hits,
                rect_f(c.left + i as f32 * (gp_w + 10.0), y, gp_w, 32.0),
                gp.label(),
                UiAction::SetGlassPreset(*gp),
                pal,
                cx,
                cy,
                state.cfg.settings.glass_preset == *gp,
            );
        }

        y += 46.0;
        surface.draw_text(
            "THEME & ACCENT",
            rect_f(c.left, y, 200.0, 18.0),
            &self.fmt_small,
            pal.accent,
        );
        y += 22.0;
        let half_w = (full_w - 18.0) * 0.5;
        let tm_w = ((half_w - 16.0) / 3.0).max(74.0);
        for (i, (lbl, tm)) in [
            ("System", ThemeMode::System),
            ("Dark", ThemeMode::Dark),
            ("Light", ThemeMode::Light),
        ]
        .iter()
        .enumerate()
        {
            self.btn(
                surface,
                hits,
                rect_f(c.left + i as f32 * (tm_w + 8.0), y, tm_w, 30.0),
                lbl,
                UiAction::SetTheme(*tm),
                pal,
                cx,
                cy,
                state.cfg.settings.theme == *tm,
            );
        }
        let ac_x = c.left + half_w + 18.0;
        let ac_w = ((half_w - 24.0) / 4.0).max(58.0);
        for (i, (lbl, hex)) in [
            ("Ice", "#A9DFFF"),
            ("Sky", "#559BCB"),
            ("Mint", "#7EE6B8"),
            ("Amber", "#FFD180"),
        ]
        .iter()
        .enumerate()
        {
            self.btn(
                surface,
                hits,
                rect_f(ac_x + i as f32 * (ac_w + 8.0), y, ac_w, 30.0),
                lbl,
                UiAction::SetAccentColor((*hex).into()),
                pal,
                cx,
                cy,
                state.cfg.settings.accent_color.eq_ignore_ascii_case(hex),
            );
        }

        y += 46.0;
        surface.draw_text(
            &format!(
                "TRANSPARENCY: {}%   ·   BLUR: {}%",
                state.cfg.settings.transparency, state.cfg.settings.blur
            ),
            rect_f(c.left, y, full_w, 18.0),
            &self.fmt_small,
            pal.accent,
        );
        y += 22.0;
        let sl_w = ((half_w - 24.0) / 4.0).max(58.0);
        for (i, v) in [25u8, 50, 75, 95].iter().enumerate() {
            self.btn(
                surface,
                hits,
                rect_f(c.left + i as f32 * (sl_w + 8.0), y, sl_w, 28.0),
                &format!("Op {v}%"),
                UiAction::SetTransparency(*v),
                pal,
                cx,
                cy,
                state.cfg.settings.transparency == *v,
            );
        }
        for (i, v) in [10u8, 25, 55, 85].iter().enumerate() {
            self.btn(
                surface,
                hits,
                rect_f(ac_x + i as f32 * (sl_w + 8.0), y, sl_w, 28.0),
                &format!("Blur {v}%"),
                UiAction::SetBlur(*v),
                pal,
                cx,
                cy,
                state.cfg.settings.blur == *v,
            );
        }

        y += 46.0;
        surface.draw_text(
            "ANIMATIONS & ACCESSIBILITY",
            rect_f(c.left, y, 300.0, 18.0),
            &self.fmt_small,
            pal.accent,
        );
        y += 22.0;
        let anims = [
            ("Fade", AnimationPreset::Fade),
            ("Slide", AnimationPreset::Slide),
            ("Scale", AnimationPreset::Scale),
            ("Blur", AnimationPreset::BlurTransition),
            ("Glass Reveal", AnimationPreset::GlassReveal),
            ("Minimal", AnimationPreset::Minimal),
        ];
        let an_w = ((full_w - 40.0) / 6.0).max(76.0);
        for (i, (lbl, ap)) in anims.iter().enumerate() {
            self.btn(
                surface,
                hits,
                rect_f(c.left + i as f32 * (an_w + 8.0), y, an_w, 28.0),
                lbl,
                UiAction::SetAnimationPreset(*ap),
                pal,
                cx,
                cy,
                state.cfg.settings.animation_preset == *ap,
            );
        }
        y += 40.0;
        let acc_w = ((full_w - 24.0) / 4.0).max(110.0);
        self.btn(
            surface,
            hits,
            rect_f(c.left, y, acc_w, 30.0),
            if state.cfg.settings.animations {
                "Animations: ON"
            } else {
                "Animations: OFF"
            },
            UiAction::ToggleAnimations,
            pal,
            cx,
            cy,
            state.cfg.settings.animations,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.left + acc_w + 8.0, y, acc_w, 30.0),
            if state.cfg.settings.reduce_motion {
                "Reduce Motion: ON"
            } else {
                "Reduce Motion: OFF"
            },
            UiAction::ToggleReduceMotion,
            pal,
            cx,
            cy,
            state.cfg.settings.reduce_motion,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.left + (acc_w + 8.0) * 2.0, y, acc_w, 30.0),
            if state.cfg.settings.high_contrast {
                "High Contrast: ON"
            } else {
                "High Contrast: OFF"
            },
            UiAction::ToggleHighContrast,
            pal,
            cx,
            cy,
            state.cfg.settings.high_contrast,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.left + (acc_w + 8.0) * 3.0, y, acc_w, 30.0),
            if state.cfg.settings.disable_transparency {
                "Transparency: OFF"
            } else {
                "Transparency: ON"
            },
            UiAction::ToggleDisableTransparency,
            pal,
            cx,
            cy,
            state.cfg.settings.disable_transparency,
        );
    }

    fn render_performance(
        &self,
        surface: &D2dWindowSurface,
        state: &UiAppState,
        pal: &GlassPalette,
        c: D2D_RECT_F,
        hits: &mut Vec<HitRect>,
    ) {
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        let full_w = c.right - c.left;
        surface.draw_text(
            "Performance & Resource Governance",
            rect_f(c.left, c.top, full_w, 28.0),
            &self.fmt_h1,
            pal.primary_text,
        );

        let t = &state.status.telemetry;

        // Top Card: 3 Apple Circular Ring Gauges (CPU, System RAM, PRISM Runtime)
        let gauge_card = rect_f(c.left, c.top + 38.0, full_w, 168.0);
        surface.draw_glass_card(gauge_card, 14.0, pal, false);
        let col_w = full_w / 3.0;
        let gy = gauge_card.top + 74.0;
        let radius = 42.0;

        let cpu_ratio = (t.cpu_percent / 100.0).clamp(0.0, 1.0);
        surface.draw_circular_gauge(
            gauge_card.left + col_w * 0.5,
            gy,
            radius,
            cpu_ratio,
            "CPU Usage",
            &format!("{:.0}%", t.cpu_percent),
            &self.fmt_gauge_val,
            &self.fmt_small_center,
            pal,
        );

        let ram_ratio = if t.memory_total_mb > 0 {
            (t.memory_used_mb as f32 / t.memory_total_mb as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let used_gb = t.memory_used_mb as f32 / 1024.0;
        let total_gb = t.memory_total_mb as f32 / 1024.0;
        surface.draw_circular_gauge(
            gauge_card.left + col_w * 1.5,
            gy,
            radius,
            ram_ratio,
            &format!("System RAM ({total_gb:.0} GB)"),
            &format!("{used_gb:.1}G"),
            &self.fmt_gauge_val,
            &self.fmt_small_center,
            pal,
        );

        let rt_ratio = (t.runtime_memory_mb / 256.0).clamp(0.0, 1.0);
        surface.draw_circular_gauge(
            gauge_card.left + col_w * 2.5,
            gy,
            radius,
            rt_ratio,
            "PRISM Runtime",
            &format!("{:.0}M", t.runtime_memory_mb),
            &self.fmt_gauge_val,
            &self.fmt_small_center,
            pal,
        );

        // Middle Card: Hardware & Decoder Summary
        let info_card = rect_f(c.left, c.top + 218.0, full_w, 108.0);
        surface.draw_glass_card(info_card, 14.0, pal, false);
        let lines = [
            format!(
                "GPU Adapter: {}   ·   Decoder: {}",
                t.gpu_name, t.decoder_mode
            ),
            format!(
                "Wallpaper FPS: {:.1}   ·   Active Displays: {}",
                t.wallpaper_fps,
                state.monitors.len()
            ),
            format!(
                "Power State: {}",
                if t.battery_saver {
                    "Battery Saver Active"
                } else if t.on_battery {
                    "On Battery"
                } else {
                    "AC Power"
                }
            ),
        ];
        for (i, line) in lines.iter().enumerate() {
            surface.draw_text(
                line,
                rect_f(
                    info_card.left + 18.0,
                    info_card.top + 16.0 + i as f32 * 26.0,
                    full_w - 36.0,
                    22.0,
                ),
                &self.fmt_body,
                if i == 0 {
                    pal.primary_text
                } else {
                    pal.secondary_text
                },
            );
        }

        // Bottom Card: Performance Mode Selector
        let mode_card = rect_f(c.left, c.top + 338.0, full_w, 94.0);
        surface.draw_glass_card(mode_card, 14.0, pal, false);
        surface.draw_text(
            "PERFORMANCE MODE",
            rect_f(mode_card.left + 16.0, mode_card.top + 12.0, 240.0, 18.0),
            &self.fmt_small,
            pal.accent,
        );
        let pm_w = ((full_w - 32.0 - 30.0) / 4.0).max(100.0);
        for (i, (lbl, pm)) in [
            ("Ultra Saver", PerformanceMode::UltraSaver),
            ("Balanced", PerformanceMode::Balanced),
            ("Performance", PerformanceMode::Performance),
            ("Custom", PerformanceMode::Custom),
        ]
        .iter()
        .enumerate()
        {
            self.btn(
                surface,
                hits,
                rect_f(
                    mode_card.left + 16.0 + i as f32 * (pm_w + 10.0),
                    mode_card.top + 38.0,
                    pm_w,
                    36.0,
                ),
                lbl,
                UiAction::SetPerformanceMode(*pm),
                pal,
                cx,
                cy,
                state.cfg.settings.performance_mode == *pm,
            );
        }
    }

    fn render_settings(
        &self,
        surface: &D2dWindowSurface,
        state: &UiAppState,
        pal: &GlassPalette,
        c: D2D_RECT_F,
        hits: &mut Vec<HitRect>,
    ) {
        let cx = state.cursor_x;
        let cy = state.cursor_y;
        let full_w = c.right - c.left;
        surface.draw_text(
            "Settings & Runtime",
            rect_f(c.left, c.top, 320.0, 28.0),
            &self.fmt_h1,
            pal.primary_text,
        );

        let mut y = c.top + 44.0;
        let bw2 = ((full_w - 14.0) * 0.5).min(280.0);
        self.btn(
            surface,
            hits,
            rect_f(c.left, y, bw2, 34.0),
            if state.cfg.settings.start_with_windows {
                "Start with Windows: ON"
            } else {
                "Start with Windows: OFF"
            },
            UiAction::ToggleStartWithWindows,
            pal,
            cx,
            cy,
            state.cfg.settings.start_with_windows,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.left + bw2 + 14.0, y, bw2, 34.0),
            if state.cfg.settings.minimize_to_tray {
                "Minimize to Tray: ON"
            } else {
                "Minimize to Tray: OFF"
            },
            UiAction::ToggleMinimizeToTray,
            pal,
            cx,
            cy,
            state.cfg.settings.minimize_to_tray,
        );

        y += 50.0;
        let bw3 = ((full_w - 24.0) / 3.0).max(140.0);
        self.btn(
            surface,
            hits,
            rect_f(c.left, y, bw3, 34.0),
            "Open Config Folder",
            UiAction::OpenConfigFolder,
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.left + bw3 + 12.0, y, bw3, 34.0),
            "Start / Reconnect Runtime",
            UiAction::EnsureRuntimeRunning,
            pal,
            cx,
            cy,
            false,
        );
        self.btn(
            surface,
            hits,
            rect_f(c.left + (bw3 + 12.0) * 2.0, y, bw3, 34.0),
            "Stop & Restore Desktop",
            UiAction::RestoreStaticDesktop,
            pal,
            cx,
            cy,
            false,
        );

        y += 50.0;
        self.btn(
            surface,
            hits,
            rect_f(c.left, y, bw3, 34.0),
            "Reset Default Settings",
            UiAction::ResetDefaults,
            pal,
            cx,
            cy,
            false,
        );

        y += 56.0;
        let info = rect_f(c.left, y, full_w, 150.0);
        surface.draw_glass_card(info, 14.0, pal, false);
        surface.draw_text(
            "PRISM Crystal Glass Desktop  v1.0.0",
            rect_f(info.left + 16.0, info.top + 16.0, full_w - 32.0, 24.0),
            &self.fmt_h2,
            pal.primary_text,
        );
        surface.draw_text(
            &format!(
                "Storage Mode: {}   ·   Path: {}",
                if state.cfg.paths.portable {
                    "Portable"
                } else {
                    "LocalAppData"
                },
                state.cfg.paths.root_dir.display()
            ),
            rect_f(info.left + 16.0, info.top + 48.0, full_w - 32.0, 22.0),
            &self.fmt_body,
            pal.secondary_text,
        );
        surface.draw_text("Hotkeys: Ctrl+Alt+P (Pause)  ·  Ctrl+Alt+M (Mute)  ·  Ctrl+Alt+Left/Right (Prev/Next)  ·  Ctrl+Alt+F (Flyout)", rect_f(info.left + 16.0, info.top + 78.0, full_w - 32.0, 22.0), &self.fmt_small, pal.secondary_text);
        surface.draw_text("Local-first & Privacy-first: Zero telemetry, zero background network traffic, zero WebView/Chromium.", rect_f(info.left + 16.0, info.top + 104.0, full_w - 32.0, 22.0), &self.fmt_small, pal.accent);
    }
}
