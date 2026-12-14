use prism_core::media::{AppAudioVolume, FlyoutKind, MediaSessionInfo};
use prism_core::settings::{FramingMode, VisualAdjustments};
use prism_core::widgets::SystemTelemetry;
use prism_core::{PrismError, PrismResult};
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_IPC_MESSAGE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IpcMediaAction {
    PlayPause,
    Next,
    Previous,
    ToggleShuffle,
    CycleRepeat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", content = "payload", rename_all = "snake_case")]
pub enum IpcCommand {
    Ping,
    GetStatus,
    ApplyWallpaper {
        wallpaper_id: String,
        monitor_id: Option<String>,
    },
    PauseWallpaper,
    ResumeWallpaper,
    NextWallpaper,
    PreviousWallpaper,
    SetWallpaperMuted(bool),
    SetWallpaperVolume(f32),
    SetFraming(FramingMode),
    SetAdjustments(VisualAdjustments),
    SetSpeed(f32),
    SetFps(u32),
    MediaControl(IpcMediaAction),
    SeekMedia(f32),
    SelectMediaSession(String),
    SetSystemVolume(u8),
    ToggleSystemMute,
    SetAppVolume {
        pid: u32,
        percent: u8,
    },
    ToggleAppMute(u32),
    ShowFlyout(FlyoutKind),
    IdentifyMonitors,
    ReloadConfig,
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcRequest {
    pub version: u32,
    pub id: u64,
    pub command: IpcCommand,
}

impl IpcRequest {
    pub fn new(id: u64, command: IpcCommand) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            id,
            command,
        }
    }

    pub fn encode_line(&self) -> PrismResult<Vec<u8>> {
        let mut s = serde_json::to_string(self).map_err(|e| PrismError::Ipc(e.to_string()))?;
        s.push('\n');
        if s.len() > MAX_IPC_MESSAGE_BYTES {
            return Err(PrismError::Ipc("Message exceeds maximum IPC size".into()));
        }
        Ok(s.into_bytes())
    }

    pub fn decode_line(line: &str) -> PrismResult<Self> {
        if line.len() > MAX_IPC_MESSAGE_BYTES {
            return Err(PrismError::Ipc("Malformed IPC frame: oversized".into()));
        }
        let req: Self = serde_json::from_str(line.trim())
            .map_err(|e| PrismError::Ipc(format!("Malformed JSON: {e}")))?;
        if req.version != PROTOCOL_VERSION {
            return Err(PrismError::Ipc(format!(
                "Unsupported protocol version {} (expected {})",
                req.version, PROTOCOL_VERSION
            )));
        }
        Ok(req)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct IpcStatusSnapshot {
    pub runtime_pid: u32,
    pub wallpaper_paused: bool,
    pub pause_reason: Option<String>,
    pub active_wallpaper_id: Option<String>,
    pub active_wallpaper_title: Option<String>,
    pub monitor_count: usize,
    pub active_media: Option<MediaSessionInfo>,
    pub media_sessions: Vec<MediaSessionInfo>,
    #[serde(default)]
    pub app_volumes: Vec<AppAudioVolume>,
    #[serde(default)]
    pub master_volume: u8,
    #[serde(default)]
    pub master_muted: bool,
    #[serde(default)]
    pub spectrum: [f32; 16],
    pub telemetry: SystemTelemetry,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcResponse {
    pub version: u32,
    pub id: u64,
    pub ok: bool,
    pub error: Option<String>,
    pub status: Option<IpcStatusSnapshot>,
}

impl IpcResponse {
    pub fn ok(id: u64, status: Option<IpcStatusSnapshot>) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            id,
            ok: true,
            error: None,
            status,
        }
    }

    pub fn err(id: u64, msg: impl Into<String>) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            id,
            ok: false,
            error: Some(msg.into()),
            status: None,
        }
    }

    pub fn encode_line(&self) -> PrismResult<Vec<u8>> {
        let mut s = serde_json::to_string(self).map_err(|e| PrismError::Ipc(e.to_string()))?;
        s.push('\n');
        Ok(s.into_bytes())
    }

    pub fn decode_line(line: &str) -> PrismResult<Self> {
        let resp: Self = serde_json::from_str(line.trim())
            .map_err(|e| PrismError::Ipc(format!("Malformed JSON: {e}")))?;
        if resp.version != PROTOCOL_VERSION {
            return Err(PrismError::Ipc(format!(
                "Unsupported response version {}",
                resp.version
            )));
        }
        Ok(resp)
    }
}
