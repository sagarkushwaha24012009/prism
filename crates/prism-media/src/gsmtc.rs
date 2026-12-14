use prism_core::media::{
    is_media_app_blocked, MediaCapabilities, MediaPlaybackStatus, MediaSessionInfo, RepeatMode,
};
use prism_core::{log_warn, PrismError, PrismResult};
use std::path::Path;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Media::MediaPlaybackAutoRepeatMode;
use windows::Storage::Streams::{Buffer, InputStreamOptions};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaControlCommand {
    PlayPause,
    Next,
    Previous,
    ToggleShuffle,
    CycleRepeat,
    SeekRatio(f32),
}

/// Queries Windows Global System Media Transport Controls (GSMTC) for active media sessions.
pub struct GsmtcController {
    manager: GlobalSystemMediaTransportControlsSessionManager,
    selected_session_id: Option<String>,
}

impl GsmtcController {
    pub fn connect() -> PrismResult<Self> {
        crate::wic::ensure_com_init();
        let op = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .map_err(|e| PrismError::Media(format!("GSMTC RequestAsync failed: {e}")))?;
        let manager = op
            .get()
            .map_err(|e| PrismError::Media(format!("GSMTC manager get failed: {e}")))?;
        Ok(Self {
            manager,
            selected_session_id: None,
        })
    }

    pub fn select_session(&mut self, session_id: Option<String>) {
        self.selected_session_id = session_id;
    }

    /// Reads all active sessions and returns `(active_session, all_sessions)`, ignoring blocked apps for `active`.
    pub fn snapshot(
        &self,
        artwork_cache_dir: Option<&Path>,
        blocked_apps: &[String],
    ) -> (Option<MediaSessionInfo>, Vec<MediaSessionInfo>) {
        let Ok(sessions) = self.manager.GetSessions() else {
            return (None, Vec::new());
        };
        let current_id = self
            .manager
            .GetCurrentSession()
            .ok()
            .and_then(|s| s.SourceAppUserModelId().ok())
            .map(|h| h.to_string_lossy());

        let count = sessions.Size().unwrap_or(0);
        let mut all = Vec::with_capacity(count as usize);
        let mut active: Option<MediaSessionInfo> = None;

        for i in 0..count {
            let Ok(session) = sessions.GetAt(i) else {
                continue;
            };
            let info = read_session_info(&session, current_id.as_deref(), artwork_cache_dir);
            let blocked =
                is_media_app_blocked(&info.source_display_name, &info.source_app_id, blocked_apps);
            let is_selected = self
                .selected_session_id
                .as_deref()
                .map_or(false, |sel| sel == info.session_id);
            if !blocked && (is_selected || (active.is_none() && info.is_active)) {
                active = Some(info.clone());
            }
            all.push(info);
        }

        if active.is_none() {
            // Prefer non-blocked playing session, otherwise first non-blocked available.
            active = all
                .iter()
                .find(|s| {
                    s.status == MediaPlaybackStatus::Playing
                        && !is_media_app_blocked(
                            &s.source_display_name,
                            &s.source_app_id,
                            blocked_apps,
                        )
                })
                .cloned()
                .or_else(|| {
                    all.iter()
                        .find(|s| {
                            !is_media_app_blocked(
                                &s.source_display_name,
                                &s.source_app_id,
                                blocked_apps,
                            )
                        })
                        .cloned()
                });
        }

        (active, all)
    }

    pub fn execute(&self, cmd: MediaControlCommand) -> PrismResult<()> {
        let session = self.resolve_target_session()?;
        match cmd {
            MediaControlCommand::PlayPause => {
                let _ = session
                    .TryTogglePlayPauseAsync()
                    .map_err(|e| PrismError::Media(format!("TryTogglePlayPauseAsync: {e}")))?
                    .get();
            }
            MediaControlCommand::Next => {
                let _ = session
                    .TrySkipNextAsync()
                    .map_err(|e| PrismError::Media(format!("TrySkipNextAsync: {e}")))?
                    .get();
            }
            MediaControlCommand::Previous => {
                let _ = session
                    .TrySkipPreviousAsync()
                    .map_err(|e| PrismError::Media(format!("TrySkipPreviousAsync: {e}")))?
                    .get();
            }
            MediaControlCommand::ToggleShuffle => {
                let cur = session
                    .GetPlaybackInfo()
                    .ok()
                    .and_then(|p| p.IsShuffleActive().ok())
                    .and_then(|r| r.Value().ok())
                    .unwrap_or(false);
                let _ = session
                    .TryChangeShuffleActiveAsync(!cur)
                    .map_err(|e| PrismError::Media(format!("TryChangeShuffleActiveAsync: {e}")))?
                    .get();
            }
            MediaControlCommand::CycleRepeat => {
                let cur = session
                    .GetPlaybackInfo()
                    .ok()
                    .and_then(|p| p.AutoRepeatMode().ok())
                    .and_then(|r| r.Value().ok())
                    .unwrap_or(MediaPlaybackAutoRepeatMode::None);
                let next = match cur {
                    MediaPlaybackAutoRepeatMode::None => MediaPlaybackAutoRepeatMode::List,
                    MediaPlaybackAutoRepeatMode::List => MediaPlaybackAutoRepeatMode::Track,
                    _ => MediaPlaybackAutoRepeatMode::None,
                };
                let _ = session
                    .TryChangeAutoRepeatModeAsync(next)
                    .map_err(|e| PrismError::Media(format!("TryChangeAutoRepeatModeAsync: {e}")))?
                    .get();
            }
            MediaControlCommand::SeekRatio(ratio) => {
                let ratio = ratio.clamp(0.0, 1.0);
                if let Ok(tl) = session.GetTimelineProperties() {
                    if let Ok(end) = tl.EndTime() {
                        let target_100ns =
                            ((end.Duration.max(0) as f64) * ratio as f64).round() as i64;
                        let _ = session
                            .TryChangePlaybackPositionAsync(target_100ns)
                            .map_err(|e| {
                                PrismError::Media(format!("TryChangePlaybackPositionAsync: {e}"))
                            })?
                            .get();
                    }
                }
            }
        }
        Ok(())
    }

    fn resolve_target_session(&self) -> PrismResult<GlobalSystemMediaTransportControlsSession> {
        if let Some(sel) = self.selected_session_id.as_deref() {
            if let Ok(sessions) = self.manager.GetSessions() {
                let n = sessions.Size().unwrap_or(0);
                for i in 0..n {
                    if let Ok(s) = sessions.GetAt(i) {
                        if let Ok(id) = s.SourceAppUserModelId() {
                            if id.to_string_lossy() == sel {
                                return Ok(s);
                            }
                        }
                    }
                }
            }
        }
        self.manager
            .GetCurrentSession()
            .map_err(|e| PrismError::Media(format!("No active GSMTC media session: {e}")))
    }
}

fn friendly_app_name(aumid: &str) -> String {
    let lower = aumid.to_ascii_lowercase();
    if lower.contains("spotify") {
        "Spotify".into()
    } else if lower.contains("chrome") {
        "Chrome".into()
    } else if lower.contains("msedge") {
        "Microsoft Edge".into()
    } else if lower.contains("firefox") {
        "Firefox".into()
    } else if lower.contains("vlc") {
        "VLC".into()
    } else if lower.contains("zune") || lower.contains("mediaplayer") {
        "Windows Media Player".into()
    } else {
        aumid
            .split('!')
            .next()
            .unwrap_or(aumid)
            .trim_end_matches(".exe")
            .to_string()
    }
}

fn read_session_info(
    session: &GlobalSystemMediaTransportControlsSession,
    current_aumid: Option<&str>,
    artwork_cache_dir: Option<&Path>,
) -> MediaSessionInfo {
    let source_app_id = session
        .SourceAppUserModelId()
        .map(|h| h.to_string_lossy())
        .unwrap_or_default();
    let source_display_name = friendly_app_name(&source_app_id);
    let is_active = current_aumid == Some(source_app_id.as_str());

    let mut title = String::new();
    let mut artist = String::new();
    let mut album = String::new();
    let mut artwork_path = None;

    if let Ok(op) = session.TryGetMediaPropertiesAsync() {
        if let Ok(props) = op.get() {
            title = props
                .Title()
                .map(|s| s.to_string_lossy())
                .unwrap_or_default();
            artist = props
                .Artist()
                .map(|s| s.to_string_lossy())
                .unwrap_or_default();
            album = props
                .AlbumTitle()
                .map(|s| s.to_string_lossy())
                .unwrap_or_default();

            if let (Some(cache_dir), Ok(thumb_ref)) = (artwork_cache_dir, props.Thumbnail()) {
                artwork_path =
                    extract_thumbnail_to_file(&thumb_ref, cache_dir, &source_app_id, &title);
            }
        }
    }

    let mut status = MediaPlaybackStatus::Closed;
    let mut shuffle = false;
    let mut repeat = RepeatMode::None;
    let mut caps = MediaCapabilities::default();

    if let Ok(pb) = session.GetPlaybackInfo() {
        if let Ok(st) = pb.PlaybackStatus() {
            status = match st {
                GlobalSystemMediaTransportControlsSessionPlaybackStatus::Opened => {
                    MediaPlaybackStatus::Opened
                }
                GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing => {
                    MediaPlaybackStatus::Changing
                }
                GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped => {
                    MediaPlaybackStatus::Stopped
                }
                GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => {
                    MediaPlaybackStatus::Playing
                }
                GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => {
                    MediaPlaybackStatus::Paused
                }
                _ => MediaPlaybackStatus::Closed,
            };
        }
        if let Ok(shuf_ref) = pb.IsShuffleActive() {
            shuffle = shuf_ref.Value().unwrap_or(false);
        }
        if let Ok(rep_ref) = pb.AutoRepeatMode() {
            repeat = match rep_ref.Value().unwrap_or(MediaPlaybackAutoRepeatMode::None) {
                MediaPlaybackAutoRepeatMode::Track => RepeatMode::Track,
                MediaPlaybackAutoRepeatMode::List => RepeatMode::List,
                _ => RepeatMode::None,
            };
        }
        if let Ok(ctrl) = pb.Controls() {
            caps.can_play_pause = ctrl.IsPlayPauseToggleEnabled().unwrap_or(true);
            caps.can_next = ctrl.IsNextEnabled().unwrap_or(true);
            caps.can_previous = ctrl.IsPreviousEnabled().unwrap_or(true);
            caps.can_shuffle = ctrl.IsShuffleEnabled().unwrap_or(false);
            caps.can_repeat = ctrl.IsRepeatEnabled().unwrap_or(false);
            caps.can_seek = ctrl.IsPlaybackPositionEnabled().unwrap_or(false);
        }
    }

    let (mut position_ms, mut duration_ms) = (0u64, 0u64);
    if let Ok(tl) = session.GetTimelineProperties() {
        if let Ok(pos) = tl.Position() {
            position_ms = (pos.Duration.max(0) as u64) / 10_000;
        }
        if let Ok(end) = tl.EndTime() {
            duration_ms = (end.Duration.max(0) as u64) / 10_000;
        }
    }

    MediaSessionInfo {
        session_id: source_app_id.clone(),
        source_app_id,
        source_display_name,
        title,
        artist,
        album,
        status,
        position_ms,
        duration_ms,
        shuffle,
        repeat,
        artwork_path,
        up_next: None, // Windows GSMTC exposes current track; Up Next is populated by queue-aware updates when available.
        capabilities: caps,
        is_active,
    }
}

fn extract_thumbnail_to_file(
    thumb_ref: &windows::Storage::Streams::IRandomAccessStreamReference,
    cache_dir: &Path,
    app_id: &str,
    title: &str,
) -> Option<String> {
    if title.is_empty() {
        return None;
    }
    let key: u64 = app_id
        .bytes()
        .chain(title.bytes())
        .fold(14695981039346656037u64, |h, b| {
            (h ^ b as u64).wrapping_mul(1099511628211)
        });
    let out_path = cache_dir.join(format!("art_{key:016x}.img"));
    if out_path.exists() {
        return Some(out_path.to_string_lossy().to_string());
    }

    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 10 * 1024 * 1024 {
        return None;
    }
    let buf = Buffer::Create(size).ok()?;
    let read_buf = stream
        .ReadAsync(&buf, size, InputStreamOptions::None)
        .ok()?
        .get()
        .ok()?;
    let len = read_buf.Length().ok()? as usize;
    if len == 0 {
        return None;
    }

    let reader = windows::Storage::Streams::DataReader::FromBuffer(&read_buf).ok()?;
    let mut bytes = vec![0u8; len];
    if reader.ReadBytes(&mut bytes).is_err() {
        log_warn!("Failed reading GSMTC artwork bytes");
        return None;
    }

    if std::fs::create_dir_all(cache_dir).is_ok() && std::fs::write(&out_path, &bytes).is_ok() {
        Some(out_path.to_string_lossy().to_string())
    } else {
        None
    }
}
