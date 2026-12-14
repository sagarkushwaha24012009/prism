use crate::settings::{AppSettings, GlassPreset, ThemeMode};

/// RGBA color encoded in normalized floats [0.0, 1.0] for Direct2D / D3D11.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorRgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorRgba {
    pub const fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self { a: alpha, ..self }
    }

    /// Parses `#RRGGBB` or `#RRGGBBAA` hex color strings.
    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().strip_prefix('#')?;
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::from_rgba8(r, g, b, 255))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::from_rgba8(r, g, b, a))
            }
            _ => None,
        }
    }
}

/// Crystal Clear Glass design system tokens resolved for dark/light/high-contrast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassPalette {
    pub is_dark: bool,
    pub background: ColorRgba,
    pub glass_surface: ColorRgba,
    pub glass_overlay: ColorRgba,
    pub primary_text: ColorRgba,
    pub secondary_text: ColorRgba,
    pub border: ColorRgba,
    pub accent: ColorRgba,
    pub highlight: ColorRgba,
    pub danger: ColorRgba,
    pub success: ColorRgba,
}

impl GlassPalette {
    pub fn dark() -> Self {
        Self {
            is_dark: true,
            background: ColorRgba::from_rgba8(0x10, 0x18, 0x20, 0xFF),
            glass_surface: ColorRgba::from_rgba8(0x17, 0x23, 0x2D, 0xE0),
            glass_overlay: ColorRgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x12),
            primary_text: ColorRgba::from_rgba8(0xF5, 0xFA, 0xFF, 0xFF),
            secondary_text: ColorRgba::from_rgba8(0xAA, 0xBA, 0xC8, 0xFF),
            border: ColorRgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x30),
            accent: ColorRgba::from_rgba8(0xA9, 0xDF, 0xFF, 0xFF),
            highlight: ColorRgba::from_rgba8(0xE8, 0xF7, 0xFF, 0xFF),
            danger: ColorRgba::from_rgba8(0xFF, 0x7A, 0x85, 0xFF),
            success: ColorRgba::from_rgba8(0x7E, 0xE6, 0xB8, 0xFF),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            background: ColorRgba::from_rgba8(0xEA, 0xF1, 0xF6, 0xFF),
            glass_surface: ColorRgba::from_rgba8(0xFF, 0xFF, 0xFF, 0xE6),
            glass_overlay: ColorRgba::from_rgba8(0xFF, 0xFF, 0xFF, 0x70),
            primary_text: ColorRgba::from_rgba8(0x17, 0x23, 0x2D, 0xFF),
            secondary_text: ColorRgba::from_rgba8(0x66, 0x77, 0x85, 0xFF),
            border: ColorRgba::from_rgba8(0xFF, 0xFF, 0xFF, 0xA0),
            accent: ColorRgba::from_rgba8(0x55, 0x9B, 0xCB, 0xFF),
            highlight: ColorRgba::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF),
            danger: ColorRgba::from_rgba8(0xC9, 0x3B, 0x4A, 0xFF),
            success: ColorRgba::from_rgba8(0x1E, 0x8B, 0x5C, 0xFF),
        }
    }

    pub fn resolve(settings: &AppSettings, system_is_dark: bool) -> Self {
        let dark = match settings.theme {
            ThemeMode::System => system_is_dark,
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
        };
        let mut pal = if dark { Self::dark() } else { Self::light() };

        if let Some(custom_accent) = ColorRgba::from_hex(&settings.accent_color) {
            pal.accent = custom_accent;
        }

        if settings.high_contrast {
            if dark {
                pal.background = ColorRgba::from_rgba8(0, 0, 0, 255);
                pal.glass_surface = ColorRgba::from_rgba8(12, 16, 20, 255);
                pal.border = ColorRgba::from_rgba8(255, 255, 255, 230);
                pal.primary_text = ColorRgba::from_rgba8(255, 255, 255, 255);
            } else {
                pal.background = ColorRgba::from_rgba8(255, 255, 255, 255);
                pal.glass_surface = ColorRgba::from_rgba8(245, 248, 252, 255);
                pal.border = ColorRgba::from_rgba8(0, 0, 0, 230);
                pal.primary_text = ColorRgba::from_rgba8(0, 0, 0, 255);
            }
            return pal;
        }

        if settings.disable_transparency {
            pal.glass_surface = pal.glass_surface.with_alpha(1.0);
        } else {
            // Map transparency (0 = opaque, 100 = most transparent) and preset into surface alpha.
            let preset_base = match settings.glass_preset {
                GlassPreset::Crystal => 0.72,
                GlassPreset::Frosted => 0.84,
                GlassPreset::DeepGlass => 0.90,
                GlassPreset::UltraClear => 0.56,
            };
            let t_factor = 1.0 - (settings.transparency as f32 / 100.0) * 0.45;
            let alpha = (preset_base * t_factor).clamp(0.40, 0.98);
            pal.glass_surface = pal.glass_surface.with_alpha(alpha);
        }

        pal
    }
}
