use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    MediaPlayer,
    WallpaperController,
    SystemStatus,
    GlassClock,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetConfig {
    pub id: String,
    pub kind: WidgetKind,
    pub enabled: bool,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub opacity: f32,
    pub locked: bool,
    pub always_on_desktop: bool,
    #[serde(default)]
    pub clock_24h: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetStore {
    pub version: u32,
    pub widgets: Vec<WidgetConfig>,
}

impl Default for WidgetStore {
    fn default() -> Self {
        Self {
            version: 1,
            widgets: vec![
                WidgetConfig {
                    id: "media_widget".into(),
                    kind: WidgetKind::MediaPlayer,
                    enabled: false,
                    x: 36,
                    y: 36,
                    width: 340,
                    height: 124,
                    opacity: 0.92,
                    locked: false,
                    always_on_desktop: true,
                    clock_24h: false,
                },
                WidgetConfig {
                    id: "wallpaper_widget".into(),
                    kind: WidgetKind::WallpaperController,
                    enabled: false,
                    x: 36,
                    y: 176,
                    width: 340,
                    height: 108,
                    opacity: 0.92,
                    locked: false,
                    always_on_desktop: true,
                    clock_24h: false,
                },
                WidgetConfig {
                    id: "system_status_widget".into(),
                    kind: WidgetKind::SystemStatus,
                    enabled: false,
                    x: 36,
                    y: 300,
                    width: 340,
                    height: 116,
                    opacity: 0.92,
                    locked: false,
                    always_on_desktop: true,
                    clock_24h: false,
                },
                WidgetConfig {
                    id: "clock_widget".into(),
                    kind: WidgetKind::GlassClock,
                    enabled: false,
                    x: 36,
                    y: 432,
                    width: 340,
                    height: 104,
                    opacity: 0.92,
                    locked: false,
                    always_on_desktop: true,
                    clock_24h: false,
                },
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SystemTelemetry {
    pub cpu_percent: f32,
    pub memory_used_mb: u64,
    pub memory_total_mb: u64,
    pub gpu_name: String,
    pub gpu_percent: Option<f32>,
    pub battery_percent: Option<u8>,
    pub on_battery: bool,
    pub battery_saver: bool,
    pub runtime_memory_mb: f32,
    pub wallpaper_fps: f32,
    pub decoder_mode: String,
}
