use prism_core::theme::{ColorRgba, GlassPalette};
use prism_core::{PrismError, PrismResult};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::Interface;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_LINE_JOIN_ROUND, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn to_d2d_color(c: ColorRgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Leading,
    Center,
    Trailing,
}

pub struct D2dFactoryBundle {
    pub d2d: ID2D1Factory,
    pub dwrite: IDWriteFactory,
}

impl D2dFactoryBundle {
    pub fn new() -> PrismResult<Self> {
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .map_err(|e| PrismError::Graphics(format!("D2D1CreateFactory failed: {e}")))?;
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
            .map_err(|e| PrismError::Graphics(format!("DWriteCreateFactory failed: {e}")))?;
        Ok(Self { d2d, dwrite })
    }

    pub fn create_text_format(
        &self,
        size: f32,
        bold: bool,
        semi_bold: bool,
        align: TextAlign,
        v_center: bool,
    ) -> PrismResult<IDWriteTextFormat> {
        self.create_text_format_inner(size, bold, semi_bold, align, v_center, false)
    }

    /// Creates a single-line DirectWrite text format with word-wrapping disabled and
    /// character-level ellipsis (`...`) trimming enabled.
    pub fn create_single_line_text_format(
        &self,
        size: f32,
        bold: bool,
        semi_bold: bool,
        align: TextAlign,
        v_center: bool,
    ) -> PrismResult<IDWriteTextFormat> {
        self.create_text_format_inner(size, bold, semi_bold, align, v_center, true)
    }

    fn create_text_format_inner(
        &self,
        size: f32,
        bold: bool,
        semi_bold: bool,
        align: TextAlign,
        v_center: bool,
        single_line: bool,
    ) -> PrismResult<IDWriteTextFormat> {
        // Segoe UI renders crisply on both Windows 10 and Windows 11.
        let font = to_wide("Segoe UI");
        let locale = to_wide("en-US");
        let weight = if bold {
            DWRITE_FONT_WEIGHT_BOLD
        } else if semi_bold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        let fmt = unsafe {
            self.dwrite.CreateTextFormat(
                windows::core::PCWSTR(font.as_ptr()),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                windows::core::PCWSTR(locale.as_ptr()),
            )
        }
        .map_err(|e| PrismError::Graphics(format!("CreateTextFormat failed: {e}")))?;

        unsafe {
            let h_align = match align {
                TextAlign::Leading => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Trailing => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            let _ = fmt.SetTextAlignment(h_align);
            let _ = fmt.SetParagraphAlignment(if v_center {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            });
            if single_line {
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                if let Ok(ellipsis) = self.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let _ = fmt.SetTrimming(&trimming, &ellipsis);
                }
            }
        }
        Ok(fmt)
    }
}

pub struct D2dWindowSurface {
    pub hwnd_rt: ID2D1HwndRenderTarget,
    pub rt: ID2D1RenderTarget,
    pub brush: ID2D1SolidColorBrush,
    pub width: u32,
    pub height: u32,
}

impl D2dWindowSurface {
    pub fn new(
        factories: &D2dFactoryBundle,
        hwnd: HWND,
        width: u32,
        height: u32,
    ) -> PrismResult<Self> {
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: D2D_SIZE_U {
                width: width.max(1),
                height: height.max(1),
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        let hwnd_rt = unsafe { factories.d2d.CreateHwndRenderTarget(&rt_props, &hwnd_props) }
            .map_err(|e| PrismError::Graphics(format!("CreateHwndRenderTarget failed: {e}")))?;
        let rt: ID2D1RenderTarget = hwnd_rt
            .cast()
            .map_err(|e| PrismError::Graphics(format!("ID2D1RenderTarget cast failed: {e}")))?;
        unsafe {
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        let brush = unsafe {
            rt.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
                None,
            )
        }
        .map_err(|e| PrismError::Graphics(format!("CreateSolidColorBrush failed: {e}")))?;

        Ok(Self {
            hwnd_rt,
            rt,
            brush,
            width: width.max(1),
            height: height.max(1),
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        unsafe {
            let _ = self.hwnd_rt.Resize(&D2D_SIZE_U {
                width: w,
                height: h,
            });
        }
        self.width = w;
        self.height = h;
    }

    pub fn begin_draw(&self, clear_color: ColorRgba) {
        let premul = D2D1_COLOR_F {
            r: clear_color.r * clear_color.a,
            g: clear_color.g * clear_color.a,
            b: clear_color.b * clear_color.a,
            a: clear_color.a,
        };
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&premul));
        }
    }

    pub fn end_draw(&self) -> PrismResult<()> {
        unsafe {
            self.rt
                .EndDraw(None, None)
                .map_err(|e| PrismError::Graphics(format!("D2D EndDraw failed: {e}")))
        }
    }

    pub fn fill_rounded_rect(&self, rect: D2D_RECT_F, radius: f32, color: ColorRgba) {
        let rr = D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.rt.FillRoundedRectangle(&rr, &self.brush);
        }
    }

    pub fn stroke_rounded_rect(
        &self,
        rect: D2D_RECT_F,
        radius: f32,
        stroke: f32,
        color: ColorRgba,
    ) {
        let rr = D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.rt.DrawRoundedRectangle(&rr, &self.brush, stroke, None);
        }
    }

    /// Draws a Crystal Clear Glass card with translucent fill, smooth vertical gradient sheen,
    /// delicate 1px top specular hairline, and crisp 1px rounded border.
    pub fn draw_glass_card(
        &self,
        rect: D2D_RECT_F,
        radius: f32,
        pal: &GlassPalette,
        hovered: bool,
    ) {
        let fill = if hovered {
            ColorRgba {
                a: (pal.glass_surface.a + 0.08).min(0.98),
                ..pal.glass_surface
            }
        } else {
            pal.glass_surface
        };
        self.fill_rounded_rect(rect, radius, fill);

        // Smooth vertical linear gradient sheen fading from top to 65% height (no hard cut seam).
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: to_d2d_color(pal.glass_overlay.with_alpha(0.08)),
            },
            D2D1_GRADIENT_STOP {
                position: 0.65,
                color: to_d2d_color(pal.glass_overlay.with_alpha(0.0)),
            },
        ];
        unsafe {
            if let Ok(collection) =
                self.rt
                    .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            {
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F {
                        x: rect.left,
                        y: rect.top,
                    },
                    endPoint: D2D_POINT_2F {
                        x: rect.left,
                        y: rect.bottom,
                    },
                };
                if let Ok(grad_brush) = self.rt.CreateLinearGradientBrush(&props, None, &collection)
                {
                    let rr = D2D1_ROUNDED_RECT {
                        rect,
                        radiusX: radius,
                        radiusY: radius,
                    };
                    self.rt.FillRoundedRectangle(&rr, &grad_brush);
                }
            }
        }

        // Delicate 1px inner top specular hairline inset inside the corner curvature.
        let card_w = rect.right - rect.left;
        let inset = (radius * 0.7).clamp(4.0, (card_w * 0.42).max(4.0));
        if card_w > inset * 2.0 + 2.0 {
            let hairline_col = pal
                .highlight
                .with_alpha(if pal.is_dark { 0.16 } else { 0.42 });
            self.draw_line(
                D2D_POINT_2F {
                    x: rect.left + inset,
                    y: rect.top + 1.0,
                },
                D2D_POINT_2F {
                    x: rect.right - inset,
                    y: rect.top + 1.0,
                },
                1.0,
                hairline_col,
            );
        }

        let border_col = if hovered {
            pal.accent.with_alpha(0.65)
        } else {
            pal.border
        };
        self.stroke_rounded_rect(rect, radius, 1.0, border_col);
    }

    pub fn draw_text(
        &self,
        text: &str,
        rect: D2D_RECT_F,
        fmt: &IDWriteTextFormat,
        color: ColorRgba,
    ) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.rt.DrawText(
                &wide,
                fmt,
                &rect,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                Default::default(),
            );
        }
    }

    pub fn draw_line(&self, p0: D2D_POINT_2F, p1: D2D_POINT_2F, width: f32, color: ColorRgba) {
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.rt.DrawLine(p0, p1, &self.brush, width, None);
        }
    }

    pub fn create_bitmap_bgra(
        &self,
        width: u32,
        height: u32,
        bgra: &[u8],
    ) -> PrismResult<ID2D1Bitmap> {
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        unsafe {
            self.rt
                .CreateBitmap(
                    D2D_SIZE_U { width, height },
                    Some(bgra.as_ptr() as *const _),
                    width * 4,
                    &props,
                )
                .map_err(|e| PrismError::Graphics(format!("CreateBitmap failed: {e}")))
        }
    }

    pub fn draw_bitmap(&self, bmp: &ID2D1Bitmap, rect: D2D_RECT_F, opacity: f32) {
        unsafe {
            self.rt.DrawBitmap(
                bmp,
                Some(&rect),
                opacity,
                windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }

    // -------------------------------------------------------------------------
    // Vector Geometry & Apple-grade UI Helpers
    // -------------------------------------------------------------------------

    fn factory(&self) -> Option<ID2D1Factory> {
        unsafe { self.rt.GetFactory().ok() }
    }

    fn round_stroke_style(&self) -> Option<ID2D1StrokeStyle> {
        let factory = self.factory()?;
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_SOLID,
            dashOffset: 0.0,
        };
        unsafe { factory.CreateStrokeStyle(&props, None).ok() }
    }

    fn draw_round_line(&self, p0: D2D_POINT_2F, p1: D2D_POINT_2F, width: f32, color: ColorRgba) {
        let style = self.round_stroke_style();
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.rt.DrawLine(p0, p1, &self.brush, width, style.as_ref());
        }
    }

    fn fill_polygon(&self, pts: &[D2D_POINT_2F], color: ColorRgba) {
        if pts.len() < 3 {
            return;
        }
        let Some(factory) = self.factory() else {
            return;
        };
        unsafe {
            if let Ok(geom) = factory.CreatePathGeometry() {
                if let Ok(sink) = geom.Open() {
                    sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddLines(&pts[1..]);
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    if sink.Close().is_ok() {
                        self.brush.SetColor(&to_d2d_color(color));
                        self.rt.FillGeometry(&geom, &self.brush, None);
                    }
                }
            }
        }
    }

    fn stroke_polyline(&self, pts: &[D2D_POINT_2F], width: f32, color: ColorRgba, closed: bool) {
        if pts.len() < 2 {
            return;
        }
        let Some(factory) = self.factory() else {
            return;
        };
        let style = self.round_stroke_style();
        unsafe {
            if let Ok(geom) = factory.CreatePathGeometry() {
                if let Ok(sink) = geom.Open() {
                    sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddLines(&pts[1..]);
                    sink.EndFigure(if closed {
                        D2D1_FIGURE_END_CLOSED
                    } else {
                        D2D1_FIGURE_END_OPEN
                    });
                    if sink.Close().is_ok() {
                        self.brush.SetColor(&to_d2d_color(color));
                        self.rt
                            .DrawGeometry(&geom, &self.brush, width, style.as_ref());
                    }
                }
            }
        }
    }

    fn draw_circle(&self, cx: f32, cy: f32, r: f32, stroke: f32, color: ColorRgba) {
        let ellipse = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.rt.DrawEllipse(&ellipse, &self.brush, stroke, None);
        }
    }

    fn fill_circle(&self, cx: f32, cy: f32, r: f32, color: ColorRgba) {
        let ellipse = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x: cx, y: cy },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.brush.SetColor(&to_d2d_color(color));
            self.rt.FillEllipse(&ellipse, &self.brush);
        }
    }

    fn draw_arc(
        &self,
        cx: f32,
        cy: f32,
        r: f32,
        start_deg: f32,
        sweep_deg: f32,
        stroke: f32,
        color: ColorRgba,
    ) {
        if r <= 0.1 || sweep_deg.abs() < 0.5 {
            return;
        }
        if sweep_deg.abs() >= 359.5 {
            self.draw_circle(cx, cy, r, stroke, color);
            return;
        }
        let Some(factory) = self.factory() else {
            return;
        };
        let start_rad = start_deg.to_radians();
        let end_rad = (start_deg + sweep_deg).to_radians();
        let p0 = D2D_POINT_2F {
            x: cx + r * start_rad.cos(),
            y: cy + r * start_rad.sin(),
        };
        let p1 = D2D_POINT_2F {
            x: cx + r * end_rad.cos(),
            y: cy + r * end_rad.sin(),
        };
        let arc_size = if sweep_deg.abs() > 180.0 {
            D2D1_ARC_SIZE_LARGE
        } else {
            D2D1_ARC_SIZE_SMALL
        };
        let style = self.round_stroke_style();
        unsafe {
            if let Ok(geom) = factory.CreatePathGeometry() {
                if let Ok(sink) = geom.Open() {
                    sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: p1,
                        size: D2D_SIZE_F {
                            width: r,
                            height: r,
                        },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: arc_size,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    if sink.Close().is_ok() {
                        self.brush.SetColor(&to_d2d_color(color));
                        self.rt
                            .DrawGeometry(&geom, &self.brush, stroke, style.as_ref());
                    }
                }
            }
        }
    }

    fn icon_metrics(rect: D2D_RECT_F) -> (f32, f32, f32) {
        let w = (rect.right - rect.left).max(4.0);
        let h = (rect.bottom - rect.top).max(4.0);
        let cx = (rect.left + rect.right) * 0.5;
        let cy = (rect.top + rect.bottom) * 0.5;
        let r = w.min(h) * 0.34;
        (cx, cy, r)
    }

    pub fn draw_icon_minimize(&self, rect: D2D_RECT_F, color: ColorRgba) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let stroke = (r * 0.19).clamp(1.4, 2.2);
        self.draw_round_line(
            D2D_POINT_2F {
                x: cx - r * 0.68,
                y: cy,
            },
            D2D_POINT_2F {
                x: cx + r * 0.68,
                y: cy,
            },
            stroke,
            color,
        );
    }

    pub fn draw_icon_maximize(&self, rect: D2D_RECT_F, color: ColorRgba) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let half = r * 0.62;
        let stroke = (r * 0.17).clamp(1.3, 2.0);
        self.stroke_rounded_rect(
            rect_f(cx - half, cy - half, half * 2.0, half * 2.0),
            (r * 0.22).max(1.5),
            stroke,
            color,
        );
    }

    pub fn draw_icon_close(&self, rect: D2D_RECT_F, color: ColorRgba) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let d = r * 0.54;
        let stroke = (r * 0.19).clamp(1.4, 2.2);
        self.draw_round_line(
            D2D_POINT_2F {
                x: cx - d,
                y: cy - d,
            },
            D2D_POINT_2F {
                x: cx + d,
                y: cy + d,
            },
            stroke,
            color,
        );
        self.draw_round_line(
            D2D_POINT_2F {
                x: cx + d,
                y: cy - d,
            },
            D2D_POINT_2F {
                x: cx - d,
                y: cy + d,
            },
            stroke,
            color,
        );
    }

    pub fn draw_icon_pin(&self, rect: D2D_RECT_F, color: ColorRgba, filled: bool) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let stroke = (r * 0.17).clamp(1.2, 1.9);
        let body = [
            D2D_POINT_2F {
                x: cx - r * 0.34,
                y: cy - r * 0.72,
            },
            D2D_POINT_2F {
                x: cx + r * 0.34,
                y: cy - r * 0.72,
            },
            D2D_POINT_2F {
                x: cx + r * 0.24,
                y: cy - r * 0.14,
            },
            D2D_POINT_2F {
                x: cx + r * 0.56,
                y: cy + r * 0.16,
            },
            D2D_POINT_2F {
                x: cx - r * 0.56,
                y: cy + r * 0.16,
            },
            D2D_POINT_2F {
                x: cx - r * 0.24,
                y: cy - r * 0.14,
            },
        ];
        if filled {
            self.fill_polygon(&body, color);
        } else {
            self.stroke_polyline(&body, stroke, color, true);
        }
        // Top cap & needle
        self.draw_round_line(
            D2D_POINT_2F {
                x: cx - r * 0.44,
                y: cy - r * 0.72,
            },
            D2D_POINT_2F {
                x: cx + r * 0.44,
                y: cy - r * 0.72,
            },
            stroke,
            color,
        );
        self.draw_round_line(
            D2D_POINT_2F {
                x: cx,
                y: cy + r * 0.16,
            },
            D2D_POINT_2F {
                x: cx,
                y: cy + r * 0.82,
            },
            stroke,
            color,
        );
    }

    pub fn draw_icon_play(&self, rect: D2D_RECT_F, color: ColorRgba) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let ox = r * 0.10;
        let pts = [
            D2D_POINT_2F {
                x: cx - r * 0.46 + ox,
                y: cy - r * 0.64,
            },
            D2D_POINT_2F {
                x: cx + r * 0.62 + ox,
                y: cy,
            },
            D2D_POINT_2F {
                x: cx - r * 0.46 + ox,
                y: cy + r * 0.64,
            },
        ];
        self.fill_polygon(&pts, color);
    }

    pub fn draw_icon_pause(&self, rect: D2D_RECT_F, color: ColorRgba) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let bw = (r * 0.34).max(2.2);
        let bh = r * 1.20;
        let gap = (r * 0.28).max(2.0);
        let rad = (bw * 0.42).max(1.0);
        self.fill_rounded_rect(
            rect_f(cx - gap * 0.5 - bw, cy - bh * 0.5, bw, bh),
            rad,
            color,
        );
        self.fill_rounded_rect(rect_f(cx + gap * 0.5, cy - bh * 0.5, bw, bh), rad, color);
    }

    pub fn draw_icon_prev(&self, rect: D2D_RECT_F, color: ColorRgba) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let bar_w = (r * 0.22).max(1.8);
        let bar_h = r * 1.04;
        self.fill_rounded_rect(
            rect_f(cx - r * 0.62, cy - bar_h * 0.5, bar_w, bar_h),
            bar_w * 0.45,
            color,
        );
        let tri = [
            D2D_POINT_2F {
                x: cx - r * 0.30,
                y: cy,
            },
            D2D_POINT_2F {
                x: cx + r * 0.56,
                y: cy - r * 0.54,
            },
            D2D_POINT_2F {
                x: cx + r * 0.56,
                y: cy + r * 0.54,
            },
        ];
        self.fill_polygon(&tri, color);
    }

    pub fn draw_icon_next(&self, rect: D2D_RECT_F, color: ColorRgba) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let bar_w = (r * 0.22).max(1.8);
        let bar_h = r * 1.04;
        let tri = [
            D2D_POINT_2F {
                x: cx - r * 0.56,
                y: cy - r * 0.54,
            },
            D2D_POINT_2F {
                x: cx + r * 0.30,
                y: cy,
            },
            D2D_POINT_2F {
                x: cx - r * 0.56,
                y: cy + r * 0.54,
            },
        ];
        self.fill_polygon(&tri, color);
        self.fill_rounded_rect(
            rect_f(cx + r * 0.62 - bar_w, cy - bar_h * 0.5, bar_w, bar_h),
            bar_w * 0.45,
            color,
        );
    }

    pub fn draw_icon_shuffle(&self, rect: D2D_RECT_F, color: ColorRgba) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let stroke = (r * 0.17).clamp(1.3, 1.9);
        let top_y = cy - r * 0.36;
        let bot_y = cy + r * 0.36;
        // Crossing tracks
        self.stroke_polyline(
            &[
                D2D_POINT_2F {
                    x: cx - r * 0.68,
                    y: bot_y,
                },
                D2D_POINT_2F {
                    x: cx - r * 0.24,
                    y: bot_y,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.24,
                    y: top_y,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.66,
                    y: top_y,
                },
            ],
            stroke,
            color,
            false,
        );
        self.stroke_polyline(
            &[
                D2D_POINT_2F {
                    x: cx - r * 0.68,
                    y: top_y,
                },
                D2D_POINT_2F {
                    x: cx - r * 0.24,
                    y: top_y,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.24,
                    y: bot_y,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.66,
                    y: bot_y,
                },
            ],
            stroke,
            color,
            false,
        );
        // Right arrowheads
        let ah = r * 0.22;
        self.stroke_polyline(
            &[
                D2D_POINT_2F {
                    x: cx + r * 0.44,
                    y: top_y - ah,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.68,
                    y: top_y,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.44,
                    y: top_y + ah,
                },
            ],
            stroke,
            color,
            false,
        );
        self.stroke_polyline(
            &[
                D2D_POINT_2F {
                    x: cx + r * 0.44,
                    y: bot_y - ah,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.68,
                    y: bot_y,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.44,
                    y: bot_y + ah,
                },
            ],
            stroke,
            color,
            false,
        );
    }

    pub fn draw_icon_repeat(&self, rect: D2D_RECT_F, color: ColorRgba) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let stroke = (r * 0.17).clamp(1.3, 1.9);
        let top_y = cy - r * 0.36;
        let bot_y = cy + r * 0.36;
        // Top branch -> right down
        self.stroke_polyline(
            &[
                D2D_POINT_2F {
                    x: cx - r * 0.64,
                    y: cy + r * 0.04,
                },
                D2D_POINT_2F {
                    x: cx - r * 0.64,
                    y: top_y,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.56,
                    y: top_y,
                },
            ],
            stroke,
            color,
            false,
        );
        // Bottom branch -> left up
        self.stroke_polyline(
            &[
                D2D_POINT_2F {
                    x: cx + r * 0.64,
                    y: cy - r * 0.04,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.64,
                    y: bot_y,
                },
                D2D_POINT_2F {
                    x: cx - r * 0.56,
                    y: bot_y,
                },
            ],
            stroke,
            color,
            false,
        );
        let ah = r * 0.22;
        self.stroke_polyline(
            &[
                D2D_POINT_2F {
                    x: cx + r * 0.36,
                    y: top_y - ah,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.60,
                    y: top_y,
                },
                D2D_POINT_2F {
                    x: cx + r * 0.36,
                    y: top_y + ah,
                },
            ],
            stroke,
            color,
            false,
        );
        self.stroke_polyline(
            &[
                D2D_POINT_2F {
                    x: cx - r * 0.36,
                    y: bot_y - ah,
                },
                D2D_POINT_2F {
                    x: cx - r * 0.60,
                    y: bot_y,
                },
                D2D_POINT_2F {
                    x: cx - r * 0.36,
                    y: bot_y + ah,
                },
            ],
            stroke,
            color,
            false,
        );
    }

    pub fn draw_icon_repeat_one(&self, rect: D2D_RECT_F, color: ColorRgba) {
        self.draw_icon_repeat(rect, color);
        let (cx, cy, r) = Self::icon_metrics(rect);
        let stroke = (r * 0.16).clamp(1.2, 1.8);
        self.draw_round_line(
            D2D_POINT_2F {
                x: cx,
                y: cy - r * 0.16,
            },
            D2D_POINT_2F {
                x: cx,
                y: cy + r * 0.18,
            },
            stroke,
            color,
        );
    }

    pub fn draw_icon_speaker(&self, rect: D2D_RECT_F, color: ColorRgba, muted: bool) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let stroke = (r * 0.17).clamp(1.3, 1.9);
        let cone = [
            D2D_POINT_2F {
                x: cx - r * 0.72,
                y: cy - r * 0.24,
            },
            D2D_POINT_2F {
                x: cx - r * 0.38,
                y: cy - r * 0.24,
            },
            D2D_POINT_2F {
                x: cx + r * 0.02,
                y: cy - r * 0.62,
            },
            D2D_POINT_2F {
                x: cx + r * 0.02,
                y: cy + r * 0.62,
            },
            D2D_POINT_2F {
                x: cx - r * 0.38,
                y: cy + r * 0.24,
            },
            D2D_POINT_2F {
                x: cx - r * 0.72,
                y: cy + r * 0.24,
            },
        ];
        self.fill_polygon(&cone, color);
        if muted {
            let x0 = cx + r * 0.26;
            let x1 = cx + r * 0.70;
            let dy = r * 0.24;
            self.draw_round_line(
                D2D_POINT_2F { x: x0, y: cy - dy },
                D2D_POINT_2F { x: x1, y: cy + dy },
                stroke,
                color,
            );
            self.draw_round_line(
                D2D_POINT_2F { x: x1, y: cy - dy },
                D2D_POINT_2F { x: x0, y: cy + dy },
                stroke,
                color,
            );
        } else {
            self.draw_arc(cx + r * 0.06, cy, r * 0.38, -42.0, 84.0, stroke, color);
            self.draw_arc(cx + r * 0.06, cy, r * 0.68, -46.0, 92.0, stroke, color);
        }
    }

    pub fn draw_icon_lock(&self, rect: D2D_RECT_F, color: ColorRgba, locked: bool) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let stroke = (r * 0.17).clamp(1.3, 1.9);
        // Body rectangle
        let body = rect_f(cx - r * 0.54, cy - r * 0.06, r * 1.08, r * 0.78);
        self.stroke_rounded_rect(body, (r * 0.20).max(2.0), stroke, color);
        // Shackle arc
        let shackle_r = r * 0.34;
        if locked {
            self.draw_arc(cx, cy - r * 0.36, shackle_r, 180.0, 180.0, stroke, color);
            self.draw_round_line(
                D2D_POINT_2F {
                    x: cx - shackle_r,
                    y: cy - r * 0.36,
                },
                D2D_POINT_2F {
                    x: cx - shackle_r,
                    y: cy - r * 0.06,
                },
                stroke,
                color,
            );
            self.draw_round_line(
                D2D_POINT_2F {
                    x: cx + shackle_r,
                    y: cy - r * 0.36,
                },
                D2D_POINT_2F {
                    x: cx + shackle_r,
                    y: cy - r * 0.06,
                },
                stroke,
                color,
            );
        } else {
            self.draw_arc(
                cx + r * 0.10,
                cy - r * 0.44,
                shackle_r,
                180.0,
                165.0,
                stroke,
                color,
            );
            self.draw_round_line(
                D2D_POINT_2F {
                    x: cx - shackle_r + r * 0.10,
                    y: cy - r * 0.44,
                },
                D2D_POINT_2F {
                    x: cx - shackle_r + r * 0.10,
                    y: cy - r * 0.06,
                },
                stroke,
                color,
            );
        }
        // Keyhole dot
        self.fill_circle(cx, cy + r * 0.32, (r * 0.11).max(1.3), color);
    }

    /// Draws crisp vector sidebar navigation icons for the 10 PRISM pages (indices 0..=9).
    pub fn draw_nav_icon(&self, index: usize, rect: D2D_RECT_F, color: ColorRgba) {
        let (cx, cy, r) = Self::icon_metrics(rect);
        let stroke = (r * 0.17).clamp(1.3, 1.8);
        match index {
            // 0: Dashboard (2x2 grid)
            0 => {
                let s = r * 0.56;
                let g = r * 0.16;
                let rad = (r * 0.16).max(1.4);
                for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let bx = cx + dx * (s * 0.5 + g * 0.5) - s * 0.5;
                    let by = cy + dy * (s * 0.5 + g * 0.5) - s * 0.5;
                    self.stroke_rounded_rect(rect_f(bx, by, s, s), rad, stroke, color);
                }
            }
            // 1: Wallpapers (mountain/image frame)
            1 => {
                self.stroke_rounded_rect(
                    rect_f(cx - r * 0.72, cy - r * 0.58, r * 1.44, r * 1.16),
                    (r * 0.20).max(2.0),
                    stroke,
                    color,
                );
                self.fill_circle(cx - r * 0.32, cy - r * 0.22, (r * 0.12).max(1.3), color);
                self.stroke_polyline(
                    &[
                        D2D_POINT_2F {
                            x: cx - r * 0.62,
                            y: cy + r * 0.40,
                        },
                        D2D_POINT_2F {
                            x: cx - r * 0.12,
                            y: cy - r * 0.04,
                        },
                        D2D_POINT_2F {
                            x: cx + r * 0.16,
                            y: cy + r * 0.24,
                        },
                        D2D_POINT_2F {
                            x: cx + r * 0.38,
                            y: cy + r * 0.02,
                        },
                        D2D_POINT_2F {
                            x: cx + r * 0.64,
                            y: cy + r * 0.40,
                        },
                    ],
                    stroke,
                    color,
                    false,
                );
            }
            // 2: Playlists (list + note/bars)
            2 => {
                for dy in [-0.44, 0.0, 0.44] {
                    let y = cy + r * dy;
                    self.fill_circle(cx - r * 0.54, y, (r * 0.10).max(1.2), color);
                    self.draw_round_line(
                        D2D_POINT_2F {
                            x: cx - r * 0.24,
                            y,
                        },
                        D2D_POINT_2F {
                            x: cx + r * 0.64,
                            y,
                        },
                        stroke,
                        color,
                    );
                }
            }
            // 3: Media (play circle)
            3 => {
                self.draw_circle(cx, cy, r * 0.74, stroke, color);
                let ox = r * 0.06;
                self.fill_polygon(
                    &[
                        D2D_POINT_2F {
                            x: cx - r * 0.24 + ox,
                            y: cy - r * 0.36,
                        },
                        D2D_POINT_2F {
                            x: cx + r * 0.38 + ox,
                            y: cy,
                        },
                        D2D_POINT_2F {
                            x: cx - r * 0.24 + ox,
                            y: cy + r * 0.36,
                        },
                    ],
                    color,
                );
            }
            // 4: Flyouts (window + spark)
            4 => {
                self.stroke_rounded_rect(
                    rect_f(cx - r * 0.70, cy - r * 0.48, r * 1.40, r * 1.04),
                    (r * 0.22).max(2.0),
                    stroke,
                    color,
                );
                self.draw_round_line(
                    D2D_POINT_2F {
                        x: cx - r * 0.38,
                        y: cy - r * 0.06,
                    },
                    D2D_POINT_2F {
                        x: cx + r * 0.32,
                        y: cy - r * 0.06,
                    },
                    stroke,
                    color,
                );
                self.fill_circle(cx + r * 0.54, cy - r * 0.56, (r * 0.18).max(1.8), color);
            }
            // 5: Widgets (bento squares)
            5 => {
                let rad = (r * 0.16).max(1.4);
                self.stroke_rounded_rect(
                    rect_f(cx - r * 0.68, cy - r * 0.66, r * 0.60, r * 1.32),
                    rad,
                    stroke,
                    color,
                );
                self.stroke_rounded_rect(
                    rect_f(cx + r * 0.08, cy - r * 0.66, r * 0.60, r * 0.58),
                    rad,
                    stroke,
                    color,
                );
                self.stroke_rounded_rect(
                    rect_f(cx + r * 0.08, cy + r * 0.08, r * 0.60, r * 0.58),
                    rad,
                    stroke,
                    color,
                );
            }
            // 6: Automation (bolt)
            6 => {
                let bolt = [
                    D2D_POINT_2F {
                        x: cx + r * 0.12,
                        y: cy - r * 0.78,
                    },
                    D2D_POINT_2F {
                        x: cx - r * 0.44,
                        y: cy + r * 0.06,
                    },
                    D2D_POINT_2F {
                        x: cx - r * 0.02,
                        y: cy + r * 0.06,
                    },
                    D2D_POINT_2F {
                        x: cx - r * 0.14,
                        y: cy + r * 0.78,
                    },
                    D2D_POINT_2F {
                        x: cx + r * 0.46,
                        y: cy - r * 0.08,
                    },
                    D2D_POINT_2F {
                        x: cx + r * 0.04,
                        y: cy - r * 0.08,
                    },
                ];
                self.fill_polygon(&bolt, color);
            }
            // 7: Appearance (palette)
            7 => {
                self.draw_circle(cx, cy, r * 0.72, stroke, color);
                self.fill_circle(cx - r * 0.28, cy - r * 0.20, (r * 0.12).max(1.3), color);
                self.fill_circle(cx + r * 0.04, cy - r * 0.34, (r * 0.12).max(1.3), color);
                self.fill_circle(cx + r * 0.30, cy - r * 0.12, (r * 0.12).max(1.3), color);
                self.fill_circle(cx + r * 0.18, cy + r * 0.26, (r * 0.16).max(1.6), color);
            }
            // 8: Performance (pulse)
            8 => {
                self.stroke_polyline(
                    &[
                        D2D_POINT_2F {
                            x: cx - r * 0.76,
                            y: cy,
                        },
                        D2D_POINT_2F {
                            x: cx - r * 0.40,
                            y: cy,
                        },
                        D2D_POINT_2F {
                            x: cx - r * 0.16,
                            y: cy - r * 0.56,
                        },
                        D2D_POINT_2F {
                            x: cx + r * 0.14,
                            y: cy + r * 0.54,
                        },
                        D2D_POINT_2F {
                            x: cx + r * 0.38,
                            y: cy - r * 0.22,
                        },
                        D2D_POINT_2F {
                            x: cx + r * 0.54,
                            y: cy,
                        },
                        D2D_POINT_2F {
                            x: cx + r * 0.76,
                            y: cy,
                        },
                    ],
                    stroke,
                    color,
                    false,
                );
            }
            // 9+: Settings (gear)
            _ => {
                self.draw_circle(cx, cy, r * 0.46, stroke, color);
                self.draw_circle(cx, cy, r * 0.18, stroke * 0.85, color);
                for i in 0..8 {
                    let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                    self.draw_round_line(
                        D2D_POINT_2F {
                            x: cx + r * 0.50 * ang.cos(),
                            y: cy + r * 0.50 * ang.sin(),
                        },
                        D2D_POINT_2F {
                            x: cx + r * 0.74 * ang.cos(),
                            y: cy + r * 0.74 * ang.sin(),
                        },
                        stroke,
                        color,
                    );
                }
            }
        }
    }

    /// Draws an Apple Control Center thick rounded pill slider track and fill.
    pub fn draw_pill_slider(&self, rect: D2D_RECT_F, ratio: f32, pal: &GlassPalette, dimmed: bool) {
        let w = (rect.right - rect.left).max(0.0);
        let h = (rect.bottom - rect.top).max(2.0);
        let radius = h * 0.5;
        let track_col = if pal.is_dark {
            pal.border.with_alpha(0.28)
        } else {
            pal.secondary_text.with_alpha(0.22)
        };
        self.fill_rounded_rect(rect, radius, track_col);

        let r = ratio.clamp(0.0, 1.0);
        if r > 0.005 && w > 1.0 {
            let fill_w = (w * r).max(h.min(w) * 0.65).min(w);
            let fill_rect = D2D_RECT_F {
                left: rect.left,
                top: rect.top,
                right: rect.left + fill_w,
                bottom: rect.bottom,
            };
            let fill_rad = (fill_w * 0.5).min(radius);
            let fill_col = if dimmed {
                pal.secondary_text.with_alpha(0.55)
            } else {
                pal.accent
            };
            self.fill_rounded_rect(fill_rect, fill_rad, fill_col);
        }

        self.stroke_rounded_rect(rect, radius, 1.0, pal.border.with_alpha(0.45));
    }

    /// Draws an Apple-style circular ring gauge (e.g. CPU / RAM / GPU) with centered value text
    /// and a label positioned cleanly below the ring.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_circular_gauge(
        &self,
        center_x: f32,
        center_y: f32,
        radius: f32,
        ratio: f32,
        label: &str,
        value_text: &str,
        fmt_val: &IDWriteTextFormat,
        fmt_lbl: &IDWriteTextFormat,
        pal: &GlassPalette,
    ) {
        let stroke_w = (radius * 0.19).clamp(3.0, 6.5);
        let track_col = pal.border.with_alpha(if pal.is_dark { 0.30 } else { 0.40 });
        self.draw_circle(center_x, center_y, radius, stroke_w, track_col);

        let r = ratio.clamp(0.0, 1.0);
        if r > 0.005 {
            let arc_col = if r > 0.92 { pal.danger } else { pal.accent };
            self.draw_arc(
                center_x,
                center_y,
                radius,
                -90.0,
                r * 360.0,
                stroke_w,
                arc_col,
            );
        }

        let val_rect = rect_f(
            center_x - radius,
            center_y - radius * 0.55,
            radius * 2.0,
            radius * 1.10,
        );
        self.draw_text(value_text, val_rect, fmt_val, pal.primary_text);

        let lbl_rect = rect_f(
            center_x - radius * 1.45,
            center_y + radius + 4.0,
            radius * 2.90,
            16.0,
        );
        self.draw_text(label, lbl_rect, fmt_lbl, pal.secondary_text);
    }
}

pub fn rect_f(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

pub fn hit_test(r: D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

pub fn _unused_rect_check(_: RECT) {}
