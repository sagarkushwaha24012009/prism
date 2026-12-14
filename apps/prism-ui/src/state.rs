use prism_config::PrismConfigBundle;
use prism_core::automation::{AppRule, RuleAction};
use prism_core::media::FlyoutKind;
use prism_core::playlist::{RotationInterval, WallpaperPlaylist};
use prism_core::settings::{
    AnimationPreset, DisplayMode, FlyoutPosition, FramingMode, GlassPreset, MediaFlyoutLayout,
    PerformanceMode, TaskbarPillPosition, ThemeMode, VisualAdjustments, VisualizerStyle,
};
use prism_core::wallpaper::{LibraryFilter, WallpaperItem, WallpaperKind};
use prism_core::{log_info, log_warn};
use prism_ipc::{
    default_pipe_name, IpcCommand, IpcMediaAction, IpcRequest, IpcStatusSnapshot, NamedPipeClient,
};
use prism_media::wic::decode_static_image;
use prism_monitor::{enumerate_monitors, MonitorInfo};
use prism_renderer::d2d::D2dWindowSurface;
use prism_system::process::set_start_with_windows;
use prism_system::window::set_window_always_on_top;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavPage {
    Dashboard,
    Wallpapers,
    Playlists,
    Media,
    Flyouts,
    Widgets,
    Automation,
    Appearance,
    Performance,
    Settings,
}

impl NavPage {
    pub fn all() -> &'static [Self] {
        &[
            Self::Dashboard,
            Self::Wallpapers,
            Self::Playlists,
            Self::Media,
            Self::Flyouts,
            Self::Widgets,
            Self::Automation,
            Self::Appearance,
            Self::Performance,
            Self::Settings,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Wallpapers => "Wallpapers",
            Self::Playlists => "Playlists",
            Self::Media => "Media",
            Self::Flyouts => "Flyouts",
            Self::Widgets => "Widgets",
            Self::Automation => "Automation",
            Self::Appearance => "Appearance",
            Self::Performance => "Performance",
            Self::Settings => "Settings",
        }
    }

    pub fn from_arg(s: &str) -> Option<Self> {
        Self::all()
            .iter()
            .copied()
            .find(|p| p.label().eq_ignore_ascii_case(s))
    }
}

#[derive(Debug, Clone)]
pub enum UiAction {
    WindowMinimize,
    WindowMaximize,
    WindowClose,
    SelectPage(NavPage),
    ToggleWallpaperEnabled,
    PauseResumeWallpaper,
    NextWallpaper,
    PrevWallpaper,
    ToggleWallpaperMute,
    SetWallpaperVolume(f32),
    ImportFiles,
    ImportFolder,
    SetFilter(LibraryFilter),
    FocusSearch,
    SelectWallpaper(String),
    ApplyWallpaper(String),
    ToggleFavorite(String),
    RemoveWallpaper(String),
    OptimizeWallpaper(String),
    SelectMonitor(Option<String>),
    SetDisplayMode(DisplayMode),
    SetFramingMode(FramingMode),
    SetSpeed(f32),
    SetFps(u32),
    AdjustBrightness(f32),
    AdjustContrast(f32),
    AdjustSaturation(f32),
    AdjustHue(f32),
    AdjustSharpness(f32),
    ResetAdjustments,
    CreatePlaylist,
    SelectPlaylist(String),
    DeletePlaylist(String),
    ActivatePlaylist(String),
    AddSelectedToPlaylist,
    RemoveFromPlaylist(String),
    MovePlaylistItemUp(usize),
    TogglePlaylistShuffle,
    TogglePlaylistRepeat,
    TogglePlaylistRotation,
    CyclePlaylistInterval,
    MediaAction(IpcMediaAction),
    SeekMedia(f32),
    SelectMediaSession(String),
    ToggleBlockedMediaApp(String),
    SetMasterVolume(u8),
    ToggleMasterMute,
    SetAppVolume(u32, u8),
    ToggleAppMute(u32),
    PreviewFlyout(FlyoutKind),
    ToggleFlyoutEnabled(FlyoutKind),
    SetFlyoutPosition(FlyoutPosition),
    SetFlyoutTimeout(u32),
    AdjustFlyoutTimeout(i32),
    ToggleFlyoutPersistent,
    ToggleMainWindowAlwaysOnTop,
    ToggleFlyoutsAlwaysOnTop,
    ToggleWidgetsAlwaysOnTop,
    SetMediaFlyoutLayout(MediaFlyoutLayout),
    ToggleGlobalWidgets,
    ToggleTaskbarWidget,
    ToggleTaskbarVisualizer,
    SetVisualizerStyle(VisualizerStyle),
    SetTaskbarPillPosition(TaskbarPillPosition),
    ToggleWidget(String),
    ToggleWidgetLock(String),
    ToggleClock24h,
    SetWidgetOpacity(String, f32),
    ToggleFullscreenPause,
    ToggleBatterySaverPause,
    ToggleBatteryPause,
    ToggleAutoMuteFullscreen,
    ToggleAutoMuteOtherAudio,
    ToggleThemeSync,
    ToggleScheduledWallpaper,
    ToggleAppRule(String),
    AddGameAppRule,
    SetGlassPreset(GlassPreset),
    SetTheme(ThemeMode),
    SetAnimationPreset(AnimationPreset),
    SetTransparency(u8),
    SetBlur(u8),
    SetAccentColor(String),
    ToggleAnimations,
    ToggleReduceMotion,
    ToggleHighContrast,
    ToggleDisableTransparency,
    SetPerformanceMode(PerformanceMode),
    ToggleStartWithWindows,
    ToggleMinimizeToTray,
    OpenConfigFolder,
    EnsureRuntimeRunning,
    RestoreStaticDesktop,
    ResetDefaults,
}

pub struct HitRect {
    pub rect: D2D_RECT_F,
    pub action: UiAction,
}

pub struct UiAppState {
    pub cfg: PrismConfigBundle,
    pub page: NavPage,
    pub status: IpcStatusSnapshot,
    pub runtime_connected: bool,
    pub monitors: Vec<MonitorInfo>,
    pub selected_monitor_id: Option<String>,
    pub selected_wallpaper_id: Option<String>,
    pub selected_playlist_id: Option<String>,
    pub filter: LibraryFilter,
    pub search_query: String,
    pub search_focused: bool,
    pub status_banner: String,
    pub hit_rects: Vec<HitRect>,
    pub cursor_x: f32,
    pub cursor_y: f32,
    pub thumb_cache: HashMap<String, ID2D1Bitmap>,
    ipc: NamedPipeClient,
    next_ipc_id: u64,
}

impl UiAppState {
    pub fn new(cfg: PrismConfigBundle, initial_page: NavPage) -> Self {
        let pipe = default_pipe_name();
        let selected_wallpaper_id = cfg.wallpapers.items.first().map(|w| w.id.clone());
        let selected_playlist_id = cfg
            .playlists
            .active_playlist_id
            .clone()
            .or_else(|| cfg.playlists.playlists.first().map(|p| p.id.clone()));

        let mut st = Self {
            cfg,
            page: initial_page,
            status: IpcStatusSnapshot::default(),
            runtime_connected: false,
            monitors: enumerate_monitors(),
            selected_monitor_id: None,
            selected_wallpaper_id,
            selected_playlist_id,
            filter: LibraryFilter::All,
            search_query: String::new(),
            search_focused: false,
            status_banner: "Ready".to_string(),
            hit_rects: Vec::new(),
            cursor_x: -1.0,
            cursor_y: -1.0,
            thumb_cache: HashMap::new(),
            ipc: NamedPipeClient::new(pipe, 400),
            next_ipc_id: 1,
        };
        st.ensure_runtime_started();
        st.refresh_status();
        st
    }

    pub fn send_ipc(&mut self, cmd: IpcCommand) -> Option<IpcStatusSnapshot> {
        let id = self.next_ipc_id;
        self.next_ipc_id += 1;
        match self.ipc.send(&IpcRequest::new(id, cmd)) {
            Ok(resp) => {
                self.runtime_connected = true;
                if !resp.ok {
                    if let Some(err) = resp.error {
                        self.status_banner = err;
                    }
                }
                resp.status
            }
            Err(_) => {
                self.runtime_connected = false;
                None
            }
        }
    }

    pub fn refresh_status(&mut self) {
        if let Some(snap) = self.send_ipc(IpcCommand::GetStatus) {
            self.status = snap;
        }
    }

    pub fn ensure_runtime_started(&mut self) {
        if self.send_ipc(IpcCommand::Ping).is_some() {
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let rt = ["PRISM.Runtime.exe", "PRISM_Runtime.exe"]
                    .iter()
                    .map(|n| dir.join(n))
                    .find(|p| p.exists());
                if let Some(rt) = rt {
                    if Command::new(&rt).spawn().is_ok() {
                        log_info!("Launched {}", rt.display());
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        let _ = self.send_ipc(IpcCommand::Ping);
                    }
                }
            }
        }
    }

    pub fn get_or_load_thumb(
        &mut self,
        surface: &D2dWindowSurface,
        path: &str,
    ) -> Option<&ID2D1Bitmap> {
        if !self.thumb_cache.contains_key(path) {
            if let Ok(img) = decode_static_image(Path::new(path), Some((320, 180))) {
                if let Ok(bmp) = surface.create_bitmap_bgra(img.width, img.height, &img.bgra) {
                    self.thumb_cache.insert(path.to_string(), bmp);
                }
            }
        }
        self.thumb_cache.get(path)
    }

    pub fn import_paths(&mut self, paths: &[PathBuf]) {
        let mut added = 0usize;
        for p in paths {
            if p.is_dir() {
                if let Ok(entries) = std::fs::read_dir(p) {
                    for ent in entries.flatten() {
                        if self.import_single_file(&ent.path()) {
                            added += 1;
                        }
                    }
                }
            } else if self.import_single_file(p) {
                added += 1;
            }
        }
        if added > 0 {
            let _ = self.cfg.save_wallpapers();
            self.status_banner = format!("Imported {added} wallpaper(s)");
        } else {
            self.status_banner = "No supported media files found".to_string();
        }
    }

    fn import_single_file(&mut self, path: &Path) -> bool {
        let Some(kind) = WallpaperKind::from_path(path) else {
            return false;
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let id = format!(
            "wp_{:x}_{}",
            path.to_string_lossy()
                .bytes()
                .fold(5381u64, |h, b| h.wrapping_mul(33).wrapping_add(b as u64)),
            now
        );
        let mut item = WallpaperItem::new(id.clone(), path, kind, now);
        if let Ok(meta) = std::fs::metadata(path) {
            item.file_size_bytes = meta.len();
        }

        // Generate thumbnail via PRISM.Media.exe if available, or WIC inline for images.
        let thumb_path = self.cfg.paths.thumbnails_dir.join(format!("{id}.png"));
        if let Some((w, h, fps, dur)) = self.probe_via_worker_or_inline(path, &thumb_path, kind) {
            item.width = w;
            item.height = h;
            item.fps = fps;
            item.duration_ms = dur;
            if thumb_path.exists() {
                item.thumbnail_path = Some(thumb_path.to_string_lossy().to_string());
            }
        }

        self.selected_wallpaper_id = Some(item.id.clone());
        self.cfg.wallpapers.add_or_update(item);
        true
    }

    fn probe_via_worker_or_inline(
        &self,
        path: &Path,
        thumb_path: &Path,
        kind: WallpaperKind,
    ) -> Option<(u32, u32, f32, u64)> {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let worker = ["PRISM.Media.exe", "PRISM_Media.exe"]
                    .iter()
                    .map(|n| dir.join(n))
                    .find(|p| p.exists());
                if let Some(worker) = worker {
                    if let Ok(out) = Command::new(&worker)
                        .arg("--probe")
                        .arg(path)
                        .arg("--thumb")
                        .arg(thumb_path)
                        .output()
                    {
                        if out.status.success() {
                            if let Ok(val) =
                                serde_json::from_slice::<serde_json::Value>(&out.stdout)
                            {
                                let w =
                                    val.get("width").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                                let h =
                                    val.get("height").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                                let fps =
                                    val.get("fps").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                                let dur =
                                    val.get("duration_ms").and_then(|x| x.as_u64()).unwrap_or(0);
                                return Some((w, h, fps, dur));
                            }
                        }
                    }
                }
            }
        }

        if kind == WallpaperKind::Image {
            if let Ok(img) = decode_static_image(path, Some((320, 180))) {
                let _ = prism_media::wic::save_bgra_as_png(
                    thumb_path, img.width, img.height, &img.bgra,
                );
                return Some((img.width, img.height, 0.0, 0));
            }
        }
        None
    }

    pub fn execute(&mut self, hwnd: HWND, action: UiAction) -> bool {
        match action {
            UiAction::WindowMinimize => unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE,
                );
            },
            UiAction::WindowMaximize => unsafe {
                let zoomed = windows::Win32::UI::WindowsAndMessaging::IsZoomed(hwnd).as_bool();
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                    hwnd,
                    if zoomed {
                        windows::Win32::UI::WindowsAndMessaging::SW_RESTORE
                    } else {
                        windows::Win32::UI::WindowsAndMessaging::SW_MAXIMIZE
                    },
                );
            },
            UiAction::WindowClose => return true,
            UiAction::SelectPage(p) => {
                self.page = p;
                self.search_focused = false;
            }
            UiAction::ToggleWallpaperEnabled => {
                self.cfg.settings.wallpaper_enabled = !self.cfg.settings.wallpaper_enabled;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::PauseResumeWallpaper => {
                if self.status.wallpaper_paused {
                    self.send_ipc(IpcCommand::ResumeWallpaper);
                } else {
                    self.send_ipc(IpcCommand::PauseWallpaper);
                }
                self.refresh_status();
            }
            UiAction::NextWallpaper => {
                self.send_ipc(IpcCommand::NextWallpaper);
                self.refresh_status();
            }
            UiAction::PrevWallpaper => {
                self.send_ipc(IpcCommand::PreviousWallpaper);
                self.refresh_status();
            }
            UiAction::ToggleWallpaperMute => {
                self.cfg.settings.wallpaper_muted = !self.cfg.settings.wallpaper_muted;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetWallpaperMuted(
                    self.cfg.settings.wallpaper_muted,
                ));
            }
            UiAction::SetWallpaperVolume(v) => {
                self.cfg.settings.wallpaper_volume = v.clamp(0.0, 1.0);
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetWallpaperVolume(
                    self.cfg.settings.wallpaper_volume,
                ));
            }
            UiAction::ImportFiles => {
                let files = crate::dialogs::pick_wallpaper_files(hwnd);
                if !files.is_empty() {
                    self.import_paths(&files);
                }
            }
            UiAction::ImportFolder => {
                if let Some(dir) = crate::dialogs::pick_wallpaper_folder(hwnd) {
                    self.import_paths(&[dir]);
                }
            }
            UiAction::SetFilter(f) => self.filter = f,
            UiAction::FocusSearch => self.search_focused = true,
            UiAction::SelectWallpaper(id) => {
                self.selected_wallpaper_id = Some(id);
            }
            UiAction::ApplyWallpaper(id) => {
                self.ensure_runtime_started();
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                self.cfg.wallpapers.mark_used(&id, now);
                let target_mon = self
                    .selected_monitor_id
                    .clone()
                    .or_else(|| self.monitors.first().map(|m| m.stable_id.clone()));
                if let Some(mon) = target_mon {
                    self.cfg.wallpapers.monitor_assignments.insert(
                        mon,
                        prism_core::wallpaper::MonitorWallpaperAssignment {
                            monitor_id: self.selected_monitor_id.clone().unwrap_or_default(),
                            wallpaper_id: id.clone(),
                            framing: self.cfg.settings.framing_mode,
                            adjustments: self.cfg.settings.visual_adjustments,
                            speed: self.cfg.settings.playback_speed,
                            muted: self.cfg.settings.wallpaper_muted,
                            volume: self.cfg.settings.wallpaper_volume,
                        },
                    );
                }
                let _ = self.cfg.save_wallpapers();
                self.send_ipc(IpcCommand::ApplyWallpaper {
                    wallpaper_id: id,
                    monitor_id: self.selected_monitor_id.clone(),
                });
                self.refresh_status();
                self.status_banner = "Applied wallpaper".into();
            }
            UiAction::ToggleFavorite(id) => {
                self.cfg.wallpapers.toggle_favorite(&id);
                let _ = self.cfg.save_wallpapers();
            }
            UiAction::RemoveWallpaper(id) => {
                self.cfg.wallpapers.remove_by_id(&id);
                if self.selected_wallpaper_id.as_deref() == Some(id.as_str()) {
                    self.selected_wallpaper_id =
                        self.cfg.wallpapers.items.first().map(|w| w.id.clone());
                }
                let _ = self.cfg.save_wallpapers();
            }
            UiAction::OptimizeWallpaper(id) => {
                if let Some(item) = self
                    .cfg
                    .wallpapers
                    .items
                    .iter()
                    .find(|w| w.id == id)
                    .cloned()
                {
                    if item.kind == WallpaperKind::Video {
                        let out_path = self
                            .cfg
                            .paths
                            .optimized_dir
                            .join(format!("{}_opt.mp4", item.id));
                        let mon = self.monitors.first();
                        let tw = mon.map_or(1920, |m| m.width);
                        let th = mon.map_or(1080, |m| m.height);
                        let fps = if self.cfg.settings.wallpaper_fps == 0 {
                            30
                        } else {
                            self.cfg.settings.wallpaper_fps
                        };
                        if let Ok(exe) = std::env::current_exe() {
                            if let Some(dir) = exe.parent() {
                                let worker = ["PRISM.Media.exe", "PRISM_Media.exe"]
                                    .iter()
                                    .map(|n| dir.join(n))
                                    .find(|p| p.exists());
                                if let Some(worker) = worker {
                                    let _ = Command::new(worker)
                                        .arg("--optimize")
                                        .arg(&item.path)
                                        .arg(&out_path)
                                        .arg(tw.to_string())
                                        .arg(th.to_string())
                                        .arg(fps.to_string())
                                        .spawn();
                                    self.status_banner =
                                        "Started background H.264 optimization (original kept intact)".into();
                                }
                            }
                        }
                    } else {
                        self.status_banner = "Optimization applies to video wallpapers".into();
                    }
                }
            }
            UiAction::SelectMonitor(m) => self.selected_monitor_id = m,
            UiAction::SetDisplayMode(m) => {
                self.cfg.settings.display_mode = m;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetFramingMode(f) => {
                self.cfg.settings.framing_mode = f;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetFraming(f));
            }
            UiAction::SetSpeed(sp) => {
                self.cfg.settings.playback_speed = sp.clamp(0.25, 2.0);
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetSpeed(self.cfg.settings.playback_speed));
            }
            UiAction::SetFps(fps) => {
                self.cfg.settings.wallpaper_fps = fps;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetFps(fps));
            }
            UiAction::AdjustBrightness(d) => {
                self.cfg.settings.visual_adjustments.brightness += d;
                self.cfg.settings.visual_adjustments.clamp();
                let adj = self.cfg.settings.visual_adjustments;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetAdjustments(adj));
            }
            UiAction::AdjustContrast(d) => {
                self.cfg.settings.visual_adjustments.contrast += d;
                self.cfg.settings.visual_adjustments.clamp();
                let adj = self.cfg.settings.visual_adjustments;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetAdjustments(adj));
            }
            UiAction::AdjustSaturation(d) => {
                self.cfg.settings.visual_adjustments.saturation += d;
                self.cfg.settings.visual_adjustments.clamp();
                let adj = self.cfg.settings.visual_adjustments;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetAdjustments(adj));
            }
            UiAction::AdjustHue(d) => {
                self.cfg.settings.visual_adjustments.hue += d;
                self.cfg.settings.visual_adjustments.clamp();
                let adj = self.cfg.settings.visual_adjustments;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetAdjustments(adj));
            }
            UiAction::AdjustSharpness(d) => {
                self.cfg.settings.visual_adjustments.sharpness += d;
                self.cfg.settings.visual_adjustments.clamp();
                let adj = self.cfg.settings.visual_adjustments;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetAdjustments(adj));
            }
            UiAction::ResetAdjustments => {
                self.cfg.settings.visual_adjustments = VisualAdjustments::default();
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::SetAdjustments(VisualAdjustments::default()));
            }
            UiAction::CreatePlaylist => {
                let n = self.cfg.playlists.playlists.len() + 1;
                let id = format!("pl_{n}");
                let pl = WallpaperPlaylist::new(id.clone(), format!("Playlist {n}"));
                self.cfg.playlists.playlists.push(pl);
                self.selected_playlist_id = Some(id);
                let _ = self.cfg.save_playlists();
            }
            UiAction::SelectPlaylist(id) => self.selected_playlist_id = Some(id),
            UiAction::DeletePlaylist(id) => {
                self.cfg.playlists.remove_playlist(&id);
                self.selected_playlist_id =
                    self.cfg.playlists.playlists.first().map(|p| p.id.clone());
                let _ = self.cfg.save_playlists();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ActivatePlaylist(id) => {
                self.cfg.playlists.active_playlist_id = Some(id);
                let _ = self.cfg.save_playlists();
                self.send_ipc(IpcCommand::ReloadConfig);
                self.send_ipc(IpcCommand::NextWallpaper);
                self.refresh_status();
            }
            UiAction::AddSelectedToPlaylist => {
                if let (Some(pid), Some(wid)) = (
                    self.selected_playlist_id.clone(),
                    self.selected_wallpaper_id.clone(),
                ) {
                    if let Some(pl) = self.cfg.playlists.get_mut(&pid) {
                        pl.add_wallpaper(wid);
                        let _ = self.cfg.save_playlists();
                        self.send_ipc(IpcCommand::ReloadConfig);
                    }
                }
            }
            UiAction::RemoveFromPlaylist(wid) => {
                if let Some(pid) = self.selected_playlist_id.clone() {
                    if let Some(pl) = self.cfg.playlists.get_mut(&pid) {
                        pl.remove_wallpaper(&wid);
                        let _ = self.cfg.save_playlists();
                        self.send_ipc(IpcCommand::ReloadConfig);
                    }
                }
            }
            UiAction::MovePlaylistItemUp(idx) => {
                if let Some(pid) = self.selected_playlist_id.clone() {
                    if let Some(pl) = self.cfg.playlists.get_mut(&pid) {
                        if idx > 0 {
                            pl.move_item(idx, idx - 1);
                            let _ = self.cfg.save_playlists();
                        }
                    }
                }
            }
            UiAction::TogglePlaylistShuffle => {
                if let Some(pid) = self.selected_playlist_id.clone() {
                    if let Some(pl) = self.cfg.playlists.get_mut(&pid) {
                        pl.shuffle = !pl.shuffle;
                        let _ = self.cfg.save_playlists();
                        self.send_ipc(IpcCommand::ReloadConfig);
                    }
                }
            }
            UiAction::TogglePlaylistRepeat => {
                if let Some(pid) = self.selected_playlist_id.clone() {
                    if let Some(pl) = self.cfg.playlists.get_mut(&pid) {
                        pl.repeat = !pl.repeat;
                        let _ = self.cfg.save_playlists();
                        self.send_ipc(IpcCommand::ReloadConfig);
                    }
                }
            }
            UiAction::TogglePlaylistRotation => {
                if let Some(pid) = self.selected_playlist_id.clone() {
                    if let Some(pl) = self.cfg.playlists.get_mut(&pid) {
                        pl.timed_rotation = !pl.timed_rotation;
                        let _ = self.cfg.save_playlists();
                        self.send_ipc(IpcCommand::ReloadConfig);
                    }
                }
            }
            UiAction::CyclePlaylistInterval => {
                if let Some(pid) = self.selected_playlist_id.clone() {
                    if let Some(pl) = self.cfg.playlists.get_mut(&pid) {
                        let all = RotationInterval::all();
                        let pos = all.iter().position(|&x| x == pl.interval).unwrap_or(0);
                        pl.interval = all[(pos + 1) % all.len()];
                        let _ = self.cfg.save_playlists();
                        self.send_ipc(IpcCommand::ReloadConfig);
                    }
                }
            }
            UiAction::MediaAction(act) => {
                self.send_ipc(IpcCommand::MediaControl(act));
                self.refresh_status();
            }
            UiAction::SeekMedia(ratio) => {
                self.send_ipc(IpcCommand::SeekMedia(ratio));
                self.refresh_status();
            }
            UiAction::SelectMediaSession(sid) => {
                self.send_ipc(IpcCommand::SelectMediaSession(sid));
                self.refresh_status();
            }
            UiAction::ToggleBlockedMediaApp(app) => {
                let key = app.trim().to_string();
                if let Some(pos) = self
                    .cfg
                    .settings
                    .blocked_media_apps
                    .iter()
                    .position(|a| a.eq_ignore_ascii_case(&key))
                {
                    self.cfg.settings.blocked_media_apps.remove(pos);
                } else if !key.is_empty() {
                    self.cfg.settings.blocked_media_apps.push(key);
                }
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
                self.refresh_status();
            }
            UiAction::SetMasterVolume(pct) => {
                self.send_ipc(IpcCommand::SetSystemVolume(pct.min(100)));
                self.refresh_status();
            }
            UiAction::ToggleMasterMute => {
                self.send_ipc(IpcCommand::ToggleSystemMute);
                self.refresh_status();
            }
            UiAction::SetAppVolume(pid, pct) => {
                self.send_ipc(IpcCommand::SetAppVolume {
                    pid,
                    percent: pct.min(100),
                });
                self.refresh_status();
            }
            UiAction::ToggleAppMute(pid) => {
                self.send_ipc(IpcCommand::ToggleAppMute(pid));
                self.refresh_status();
            }
            UiAction::PreviewFlyout(kind) => {
                self.ensure_runtime_started();
                self.send_ipc(IpcCommand::ShowFlyout(kind));
            }
            UiAction::ToggleFlyoutEnabled(kind) => {
                match kind {
                    FlyoutKind::Media => {
                        self.cfg.settings.media_flyout_enabled =
                            !self.cfg.settings.media_flyout_enabled
                    }
                    FlyoutKind::UpNext => {
                        self.cfg.settings.up_next_flyout_enabled =
                            !self.cfg.settings.up_next_flyout_enabled
                    }
                    FlyoutKind::LockKeys => {
                        self.cfg.settings.lock_keys_flyout_enabled =
                            !self.cfg.settings.lock_keys_flyout_enabled
                    }
                    FlyoutKind::Volume => {
                        self.cfg.settings.volume_flyout_enabled =
                            !self.cfg.settings.volume_flyout_enabled
                    }
                    FlyoutKind::Brightness => {
                        self.cfg.settings.brightness_flyout_enabled =
                            !self.cfg.settings.brightness_flyout_enabled
                    }
                    FlyoutKind::Wallpaper => {
                        self.cfg.settings.wallpaper_flyout_enabled =
                            !self.cfg.settings.wallpaper_flyout_enabled
                    }
                }
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetFlyoutPosition(pos) => {
                self.cfg.settings.flyout_position = pos;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetFlyoutTimeout(ms) => {
                self.cfg.settings.flyout_timeout_ms = ms.clamp(500, 60_000);
                self.cfg.settings.flyout_persistent = false;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::AdjustFlyoutTimeout(delta_ms) => {
                let cur = self.cfg.settings.flyout_timeout_ms as i32;
                self.cfg.settings.flyout_timeout_ms = (cur + delta_ms).clamp(500, 60_000) as u32;
                self.cfg.settings.flyout_persistent = false;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleFlyoutPersistent => {
                self.cfg.settings.flyout_persistent = !self.cfg.settings.flyout_persistent;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleMainWindowAlwaysOnTop => {
                self.cfg.settings.main_window_always_on_top =
                    !self.cfg.settings.main_window_always_on_top;
                set_window_always_on_top(hwnd, self.cfg.settings.main_window_always_on_top);
                let _ = self.cfg.save_settings();
            }
            UiAction::ToggleFlyoutsAlwaysOnTop => {
                self.cfg.settings.flyouts_always_on_top = !self.cfg.settings.flyouts_always_on_top;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleWidgetsAlwaysOnTop => {
                self.cfg.settings.widgets_always_on_top = !self.cfg.settings.widgets_always_on_top;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetMediaFlyoutLayout(layout) => {
                self.cfg.settings.media_flyout_layout = layout;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleGlobalWidgets => {
                self.cfg.settings.widgets_enabled = !self.cfg.settings.widgets_enabled;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleTaskbarWidget => {
                self.cfg.settings.taskbar_widget_enabled =
                    !self.cfg.settings.taskbar_widget_enabled;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleTaskbarVisualizer => {
                self.cfg.settings.taskbar_visualizer_enabled =
                    !self.cfg.settings.taskbar_visualizer_enabled;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetVisualizerStyle(st) => {
                self.cfg.settings.visualizer_style = st;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetTaskbarPillPosition(pos) => {
                self.cfg.settings.taskbar_pill_position = pos;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleWidget(id) => {
                if let Some(w) = self.cfg.widgets.widgets.iter_mut().find(|w| w.id == id) {
                    w.enabled = !w.enabled;
                    let _ = self.cfg.save_widgets();
                    self.send_ipc(IpcCommand::ReloadConfig);
                }
            }
            UiAction::ToggleWidgetLock(id) => {
                if let Some(w) = self.cfg.widgets.widgets.iter_mut().find(|w| w.id == id) {
                    w.locked = !w.locked;
                    let _ = self.cfg.save_widgets();
                    self.send_ipc(IpcCommand::ReloadConfig);
                }
            }
            UiAction::ToggleClock24h => {
                if let Some(w) = self
                    .cfg
                    .widgets
                    .widgets
                    .iter_mut()
                    .find(|w| w.id == "clock_widget")
                {
                    w.clock_24h = !w.clock_24h;
                    let _ = self.cfg.save_widgets();
                    self.send_ipc(IpcCommand::ReloadConfig);
                }
            }
            UiAction::SetWidgetOpacity(id, op) => {
                if let Some(w) = self.cfg.widgets.widgets.iter_mut().find(|w| w.id == id) {
                    w.opacity = op.clamp(0.3, 1.0);
                    let _ = self.cfg.save_widgets();
                    self.send_ipc(IpcCommand::ReloadConfig);
                }
            }
            UiAction::ToggleFullscreenPause => {
                self.cfg.settings.pause_in_fullscreen = !self.cfg.settings.pause_in_fullscreen;
                self.cfg.automation.fullscreen_pause = self.cfg.settings.pause_in_fullscreen;
                let _ = self.cfg.save_settings();
                let _ = self.cfg.save_automation();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleBatterySaverPause => {
                self.cfg.settings.pause_on_battery_saver =
                    !self.cfg.settings.pause_on_battery_saver;
                self.cfg.automation.pause_on_battery_saver =
                    self.cfg.settings.pause_on_battery_saver;
                let _ = self.cfg.save_settings();
                let _ = self.cfg.save_automation();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleBatteryPause => {
                self.cfg.automation.pause_on_battery = !self.cfg.automation.pause_on_battery;
                let _ = self.cfg.save_automation();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleAutoMuteFullscreen => {
                self.cfg.settings.auto_mute_in_fullscreen =
                    !self.cfg.settings.auto_mute_in_fullscreen;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleAutoMuteOtherAudio => {
                self.cfg.settings.auto_mute_on_other_audio =
                    !self.cfg.settings.auto_mute_on_other_audio;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleThemeSync => {
                self.cfg.automation.theme_sync_enabled = !self.cfg.automation.theme_sync_enabled;
                if self.cfg.automation.theme_sync_enabled {
                    self.cfg.settings.theme = ThemeMode::System;
                }
                let _ = self.cfg.save_settings();
                let _ = self.cfg.save_automation();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleScheduledWallpaper => {
                self.cfg.automation.scheduled_wallpaper_enabled =
                    !self.cfg.automation.scheduled_wallpaper_enabled;
                let _ = self.cfg.save_automation();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleAppRule(id) => {
                if let Some(r) = self
                    .cfg
                    .automation
                    .app_rules
                    .iter_mut()
                    .find(|r| r.id == id)
                {
                    r.enabled = !r.enabled;
                    let _ = self.cfg.save_automation();
                    self.send_ipc(IpcCommand::ReloadConfig);
                }
            }
            UiAction::AddGameAppRule => {
                let n = self.cfg.automation.app_rules.len() + 1;
                self.cfg.automation.app_rules.push(AppRule {
                    id: format!("rule_{n}"),
                    name: format!("Custom Rule {n} (obs64.exe / games)"),
                    process_names: vec!["obs64.exe".into(), "witcher3.exe".into()],
                    enabled: true,
                    priority: 5,
                    action: RuleAction::PauseWallpaper,
                    mute_audio: true,
                });
                let _ = self.cfg.save_automation();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetGlassPreset(gp) => {
                self.cfg.settings.glass_preset = gp;
                self.cfg.settings.blur = gp.default_blur();
                self.cfg.settings.transparency = gp.default_transparency();
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetTheme(tm) => {
                self.cfg.settings.theme = tm;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetAnimationPreset(ap) => {
                self.cfg.settings.animation_preset = ap;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetTransparency(v) => {
                self.cfg.settings.transparency = v.min(100);
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetBlur(v) => {
                self.cfg.settings.blur = v.min(100);
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetAccentColor(hex) => {
                self.cfg.settings.accent_color = hex;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleAnimations => {
                self.cfg.settings.animations = !self.cfg.settings.animations;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleReduceMotion => {
                self.cfg.settings.reduce_motion = !self.cfg.settings.reduce_motion;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleHighContrast => {
                self.cfg.settings.high_contrast = !self.cfg.settings.high_contrast;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleDisableTransparency => {
                self.cfg.settings.disable_transparency = !self.cfg.settings.disable_transparency;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::SetPerformanceMode(pm) => {
                self.cfg.settings.performance_mode = pm;
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
            }
            UiAction::ToggleStartWithWindows => {
                let target = !self.cfg.settings.start_with_windows;
                if let Ok(exe) = std::env::current_exe() {
                    if let Some(dir) = exe.parent() {
                        let rt = dir.join("PRISM.Runtime.exe");
                        match set_start_with_windows(target, &rt) {
                            Ok(()) => {
                                self.cfg.settings.start_with_windows = target;
                                let _ = self.cfg.save_settings();
                            }
                            Err(e) => log_warn!("Startup registry failed: {e}"),
                        }
                    }
                }
            }
            UiAction::ToggleMinimizeToTray => {
                self.cfg.settings.minimize_to_tray = !self.cfg.settings.minimize_to_tray;
                let _ = self.cfg.save_settings();
            }
            UiAction::OpenConfigFolder => {
                crate::dialogs::open_folder_in_explorer(&self.cfg.paths.root_dir);
            }
            UiAction::EnsureRuntimeRunning => {
                self.ensure_runtime_started();
                self.refresh_status();
            }
            UiAction::RestoreStaticDesktop => {
                self.send_ipc(IpcCommand::Shutdown);
                prism_system::desktop::DesktopHost::restore_static_wallpaper();
                self.runtime_connected = false;
                self.status_banner = "Stopped runtime & restored static desktop".into();
            }
            UiAction::ResetDefaults => {
                self.cfg.settings = prism_core::settings::AppSettings::default();
                let _ = self.cfg.save_settings();
                self.send_ipc(IpcCommand::ReloadConfig);
                self.status_banner = "Settings reset to Crystal Glass defaults".into();
            }
        }
        false
    }
}
