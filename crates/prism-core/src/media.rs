use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaPlaybackStatus {
    Closed,
    Opened,
    Changing,
    Stopped,
    Playing,
    Paused,
}

impl Default for MediaPlaybackStatus {
    fn default() -> Self {
        Self::Closed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    None,
    Track,
    List,
}

impl Default for RepeatMode {
    fn default() -> Self {
        Self::None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaCapabilities {
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_shuffle: bool,
    pub can_repeat: bool,
    pub can_seek: bool,
}

impl Default for MediaCapabilities {
    fn default() -> Self {
        Self {
            can_play_pause: true,
            can_next: true,
            can_previous: true,
            can_shuffle: false,
            can_repeat: false,
            can_seek: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpNextInfo {
    pub title: String,
    pub artist: String,
    pub artwork_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaSessionInfo {
    pub session_id: String,
    pub source_app_id: String,
    pub source_display_name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: MediaPlaybackStatus,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub artwork_path: Option<String>,
    pub up_next: Option<UpNextInfo>,
    pub capabilities: MediaCapabilities,
    pub is_active: bool,
}

impl Default for MediaSessionInfo {
    fn default() -> Self {
        Self {
            session_id: String::new(),
            source_app_id: String::new(),
            source_display_name: "No Media".to_string(),
            title: "Nothing Playing".to_string(),
            artist: String::new(),
            album: String::new(),
            status: MediaPlaybackStatus::Closed,
            position_ms: 0,
            duration_ms: 0,
            shuffle: false,
            repeat: RepeatMode::None,
            artwork_path: None,
            up_next: None,
            capabilities: MediaCapabilities::default(),
            is_active: false,
        }
    }
}

impl MediaSessionInfo {
    pub fn progress_ratio(&self) -> f32 {
        if self.duration_ms == 0 {
            return 0.0;
        }
        (self.position_ms as f32 / self.duration_ms as f32).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockKeysState {
    pub caps_lock: bool,
    pub num_lock: bool,
    pub scroll_lock: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppAudioVolume {
    pub pid: u32,
    pub app_name: String,
    pub volume_percent: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VolumeState {
    pub level_percent: u8,
    pub muted: bool,
    pub device_name: String,
    #[serde(default)]
    pub app_volumes: Vec<AppAudioVolume>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrightnessState {
    pub level_percent: u8,
    pub supported: bool,
    pub display_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlyoutKind {
    Media,
    UpNext,
    LockKeys,
    Volume,
    Brightness,
    Wallpaper,
}

/// Manages active flyout visibility, custom timeout, persistent/pin state, and track-change detection.
#[derive(Debug, Clone)]
pub struct FlyoutStateMachine {
    pub visible: bool,
    pub pinned: bool,
    pub persistent: bool,
    pub active_kind: FlyoutKind,
    pub shown_at_ms: u64,
    pub timeout_ms: u32,
    pub last_track_key: String,
}

impl FlyoutStateMachine {
    pub fn new(kind: FlyoutKind, timeout_ms: u32) -> Self {
        Self {
            visible: false,
            pinned: false,
            persistent: false,
            active_kind: kind,
            shown_at_ms: 0,
            timeout_ms: timeout_ms.clamp(500, 60_000),
            last_track_key: String::new(),
        }
    }

    pub fn trigger(&mut self, kind: FlyoutKind, now_ms: u64) {
        self.active_kind = kind;
        self.visible = true;
        self.shown_at_ms = now_ms;
    }

    pub fn dismiss(&mut self) {
        if !self.pinned {
            self.visible = false;
        }
    }

    pub fn force_dismiss(&mut self) {
        self.pinned = false;
        self.visible = false;
    }

    pub fn should_auto_hide(&self, now_ms: u64) -> bool {
        self.visible
            && !self.pinned
            && !self.persistent
            && now_ms.saturating_sub(self.shown_at_ms) >= self.timeout_ms as u64
    }

    /// Returns true if track identity changed (for triggering media / up-next flyouts).
    pub fn observe_track(&mut self, title: &str, artist: &str) -> bool {
        let key = format!("{title}\0{artist}");
        if !title.is_empty() && key != self.last_track_key {
            self.last_track_key = key;
            return true;
        }
        false
    }
}

pub fn format_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

pub fn is_media_app_blocked(display_name: &str, app_id: &str, blocked: &[String]) -> bool {
    let dn = display_name.trim().to_ascii_lowercase();
    let aid = app_id.trim().to_ascii_lowercase();
    blocked.iter().any(|b| {
        let bl = b.trim().to_ascii_lowercase();
        !bl.is_empty() && (dn.contains(&bl) || aid.contains(&bl))
    })
}
