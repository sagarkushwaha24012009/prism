use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    System,
    Dark,
    Light,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlassPreset {
    Crystal,
    Frosted,
    DeepGlass,
    UltraClear,
}

impl Default for GlassPreset {
    fn default() -> Self {
        Self::Crystal
    }
}

impl GlassPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Crystal => "Crystal",
            Self::Frosted => "Frosted",
            Self::DeepGlass => "Deep Glass",
            Self::UltraClear => "Ultra Clear",
        }
    }

    pub fn default_blur(self) -> u8 {
        match self {
            Self::Crystal => 25,
            Self::Frosted => 55,
            Self::DeepGlass => 60,
            Self::UltraClear => 8,
        }
    }

    pub fn default_transparency(self) -> u8 {
        match self {
            Self::Crystal => 75,
            Self::Frosted => 55,
            Self::DeepGlass => 32,
            Self::UltraClear => 90,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationPreset {
    Fade,
    Slide,
    Scale,
    BlurTransition,
    GlassReveal,
    Minimal,
}

impl Default for AnimationPreset {
    fn default() -> Self {
        Self::GlassReveal
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceMode {
    UltraSaver,
    Balanced,
    Performance,
    Custom,
}

impl Default for PerformanceMode {
    fn default() -> Self {
        Self::Balanced
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayMode {
    PerMonitor,
    Duplicate,
    Span,
}

impl Default for DisplayMode {
    fn default() -> Self {
        Self::PerMonitor
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FramingMode {
    Fill,
    Fit,
    Stretch,
    Center,
}

impl Default for FramingMode {
    fn default() -> Self {
        Self::Fill
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlyoutPosition {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
    Custom,
}

impl Default for FlyoutPosition {
    fn default() -> Self {
        Self::TopRight
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaFlyoutLayout {
    Compact,
    Full,
    Visualizer,
}

impl Default for MediaFlyoutLayout {
    fn default() -> Self {
        Self::Visualizer
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualizerStyle {
    Bars,
    Mirror,
    Pulse,
}

impl Default for VisualizerStyle {
    fn default() -> Self {
        Self::Bars
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarPillPosition {
    Left,
    Center,
    Right,
}

impl Default for TaskbarPillPosition {
    fn default() -> Self {
        Self::Center
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FpsLimit {
    Native,
    Fps24,
    Fps30,
    Fps60,
}

impl FpsLimit {
    pub fn as_hz(self) -> Option<u32> {
        match self {
            Self::Native => None,
            Self::Fps24 => Some(24),
            Self::Fps30 => Some(30),
            Self::Fps60 => Some(60),
        }
    }

    pub fn from_u32(val: u32) -> Self {
        match val {
            0 => Self::Native,
            1..=24 => Self::Fps24,
            25..=30 => Self::Fps30,
            _ => Self::Fps60,
        }
    }
}

/// Hardware-backed or shader-backed color and sharpness adjustments.
/// Normalized around 0.0 (neutral) in [-1.0, 1.0].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VisualAdjustments {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub hue: f32,
    pub sharpness: f32,
}

impl Default for VisualAdjustments {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            hue: 0.0,
            sharpness: 0.0,
        }
    }
}

impl VisualAdjustments {
    pub fn clamp(&mut self) {
        self.brightness = self.brightness.clamp(-1.0, 1.0);
        self.contrast = self.contrast.clamp(-1.0, 1.0);
        self.saturation = self.saturation.clamp(-1.0, 1.0);
        self.hue = self.hue.clamp(-1.0, 1.0);
        self.sharpness = self.sharpness.clamp(0.0, 1.0);
    }

    pub fn is_neutral(&self) -> bool {
        self.brightness.abs() < 0.001
            && self.contrast.abs() < 0.001
            && self.saturation.abs() < 0.001
            && self.hue.abs() < 0.001
            && self.sharpness.abs() < 0.001
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub glass_preset: GlassPreset,
    pub transparency: u8,
    pub blur: u8,
    pub animations: bool,
    pub animation_preset: AnimationPreset,
    pub reduce_motion: bool,
    pub high_contrast: bool,
    pub disable_transparency: bool,
    pub accent_color: String,
    pub start_with_windows: bool,
    pub minimize_to_tray: bool,
    pub wallpaper_enabled: bool,
    pub wallpaper_fps: u32,
    pub playback_speed: f32,
    pub wallpaper_volume: f32,
    pub wallpaper_muted: bool,
    pub display_mode: DisplayMode,
    pub framing_mode: FramingMode,
    pub visual_adjustments: VisualAdjustments,
    pub performance_mode: PerformanceMode,
    pub pause_in_fullscreen: bool,
    pub pause_on_battery_saver: bool,
    pub auto_mute_in_fullscreen: bool,
    pub auto_mute_on_other_audio: bool,
    pub media_flyout_enabled: bool,
    pub up_next_flyout_enabled: bool,
    pub lock_keys_flyout_enabled: bool,
    pub volume_flyout_enabled: bool,
    pub brightness_flyout_enabled: bool,
    pub wallpaper_flyout_enabled: bool,
    pub flyout_position: FlyoutPosition,
    pub flyout_custom_x: i32,
    pub flyout_custom_y: i32,
    pub flyout_timeout_ms: u32,
    pub flyout_persistent: bool,
    pub main_window_always_on_top: bool,
    pub flyouts_always_on_top: bool,
    pub widgets_always_on_top: bool,
    pub media_flyout_layout: MediaFlyoutLayout,
    pub taskbar_widget_enabled: bool,
    pub taskbar_visualizer_enabled: bool,
    pub visualizer_style: VisualizerStyle,
    pub taskbar_pill_position: TaskbarPillPosition,
    pub blocked_media_apps: Vec<String>,
    pub widgets_enabled: bool,
    pub telemetry_enabled: bool,
    pub automatic_updates: bool,
    pub portable_mode: bool,
    pub window_x: Option<i32>,
    pub window_y: Option<i32>,
    pub window_width: u32,
    pub window_height: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            glass_preset: GlassPreset::Crystal,
            transparency: 75,
            blur: 25,
            animations: true,
            animation_preset: AnimationPreset::GlassReveal,
            reduce_motion: false,
            high_contrast: false,
            disable_transparency: false,
            accent_color: "#A9DFFF".to_string(),
            start_with_windows: false,
            minimize_to_tray: true,
            wallpaper_enabled: true,
            wallpaper_fps: 30,
            playback_speed: 1.0,
            wallpaper_volume: 0.5,
            wallpaper_muted: true,
            display_mode: DisplayMode::PerMonitor,
            framing_mode: FramingMode::Fill,
            visual_adjustments: VisualAdjustments::default(),
            performance_mode: PerformanceMode::Balanced,
            pause_in_fullscreen: true,
            pause_on_battery_saver: true,
            auto_mute_in_fullscreen: true,
            auto_mute_on_other_audio: false,
            media_flyout_enabled: true,
            up_next_flyout_enabled: true,
            lock_keys_flyout_enabled: true,
            volume_flyout_enabled: true,
            brightness_flyout_enabled: true,
            wallpaper_flyout_enabled: true,
            flyout_position: FlyoutPosition::TopRight,
            flyout_custom_x: 0,
            flyout_custom_y: 0,
            flyout_timeout_ms: 4500,
            flyout_persistent: false,
            main_window_always_on_top: false,
            flyouts_always_on_top: true,
            widgets_always_on_top: false,
            media_flyout_layout: MediaFlyoutLayout::Visualizer,
            taskbar_widget_enabled: false,
            taskbar_visualizer_enabled: true,
            visualizer_style: VisualizerStyle::Bars,
            taskbar_pill_position: TaskbarPillPosition::Center,
            blocked_media_apps: Vec::new(),
            widgets_enabled: true,
            telemetry_enabled: false,
            automatic_updates: false,
            portable_mode: false,
            window_x: None,
            window_y: None,
            window_width: 1180,
            window_height: 760,
        }
    }
}

impl AppSettings {
    /// Clamps numeric fields to safe operating ranges.
    pub fn sanitize(&mut self) {
        self.transparency = self.transparency.min(100);
        self.blur = self.blur.min(100);
        self.playback_speed = self.playback_speed.clamp(0.25, 2.0);
        self.wallpaper_volume = self.wallpaper_volume.clamp(0.0, 1.0);
        self.wallpaper_fps = match self.wallpaper_fps {
            0 => 0,
            1..=24 => 24,
            25..=30 => 30,
            _ => 60,
        };
        self.flyout_timeout_ms = self.flyout_timeout_ms.clamp(500, 60_000);
        self.window_width = self.window_width.max(850);
        self.window_height = self.window_height.max(580);
        self.visual_adjustments.clamp();
    }
}
