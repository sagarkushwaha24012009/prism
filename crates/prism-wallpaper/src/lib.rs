//! GPU-accelerated multi-monitor wallpaper engine supporting static images (up to 8K),
//! animated GIFs, hardware DXVA videos, framing, color filters, and WASAPI audio.

use prism_audio::wasapi::WallpaperAudioPlayer;
use prism_core::policy::EffectivePolicy;
use prism_core::settings::{AppSettings, DisplayMode, FramingMode, VisualAdjustments};
use prism_core::wallpaper::{WallpaperItem, WallpaperKind, WallpaperLibrary};
use prism_core::{log_error, log_info, log_warn, PrismError, PrismResult};
use prism_media::mf_video::MfVideoDecoder;
use prism_media::wic::{decode_animated_gif, decode_static_image};
use prism_monitor::{
    enumerate_monitors, recover_monitor_assignment, resolve_display_targets, DisplayTarget,
    MonitorInfo,
};
use prism_renderer::d3d11::{D3d11Engine, PresentResult, SwapChainPresenter};
use prism_system::desktop::DesktopHost;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, CS_OWNDC, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

struct GifGpuSequence {
    frames: Vec<(ID3D11Texture2D, u32)>,
    index: usize,
    next_frame_at: Instant,
}

enum LoadedSource {
    None,
    Static {
        texture: ID3D11Texture2D,
        presented_once: bool,
    },
    Gif(GifGpuSequence),
    Video {
        decoder: MfVideoDecoder,
        last_tex: Option<(ID3D11Texture2D, u32)>,
        next_frame_at: Instant,
    },
}

struct MonitorHost {
    target: DisplayTarget,
    hwnd: HWND,
    presenter: SwapChainPresenter,
    source: LoadedSource,
    wallpaper_id: Option<String>,
    framing: FramingMode,
    adjustments: VisualAdjustments,
    speed: f32,
    audio: Option<WallpaperAudioPlayer>,
}

impl Drop for MonitorHost {
    fn drop(&mut self) {
        self.audio.take();
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

pub struct WallpaperEngine {
    d3d: D3d11Engine,
    desktop: DesktopHost,
    monitors: Vec<MonitorInfo>,
    hosts: Vec<MonitorHost>,
    class_registered: bool,
    pub occluded: bool,
    pub last_fps: f32,
    fps_counter_frames: u32,
    fps_counter_start: Instant,
}

impl WallpaperEngine {
    pub fn new() -> PrismResult<Self> {
        let d3d = D3d11Engine::new()?;
        let desktop = DesktopHost::discover()?;
        let monitors = enumerate_monitors();
        Ok(Self {
            d3d,
            desktop,
            monitors,
            hosts: Vec::new(),
            class_registered: false,
            occluded: false,
            last_fps: 0.0,
            fps_counter_frames: 0,
            fps_counter_start: Instant::now(),
        })
    }

    pub fn adapter_name(&self) -> &str {
        &self.d3d.caps.adapter_name
    }

    pub fn decoder_mode_label(&self) -> &'static str {
        if self.d3d.caps.is_warp {
            "WARP Software"
        } else if self.d3d.caps.video_processor_supported {
            "D3D11 Hardware + DXVA"
        } else {
            "D3D11 Basic"
        }
    }

    pub fn monitor_count(&self) -> usize {
        self.monitors.len()
    }

    pub fn monitors(&self) -> &[MonitorInfo] {
        &self.monitors
    }

    fn ensure_window_class(&mut self) -> PrismResult<Vec<u16>> {
        let cls = to_wide("PRISM_WallpaperHostWnd");
        if !self.class_registered {
            let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
            let wc = WNDCLASSW {
                style: CS_OWNDC,
                lpfnWndProc: Some(host_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            unsafe {
                let _ = RegisterClassW(&wc);
            }
            self.class_registered = true;
        }
        Ok(cls)
    }

    pub fn rebuild_topology(
        &mut self,
        settings: &AppSettings,
        library: &WallpaperLibrary,
    ) -> PrismResult<()> {
        self.monitors = enumerate_monitors();
        self.hosts.clear();
        self.desktop = DesktopHost::discover()?;

        let targets = resolve_display_targets(&self.monitors, settings.display_mode);
        let cls = self.ensure_window_class()?;
        let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };

        for target in targets {
            let w = (target.rect.right - target.rect.left).max(1) as u32;
            let h = (target.rect.bottom - target.rect.top).max(1) as u32;
            let title = to_wide("PRISM Wallpaper Surface");
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    PCWSTR(cls.as_ptr()),
                    PCWSTR(title.as_ptr()),
                    WS_POPUP,
                    target.rect.left,
                    target.rect.top,
                    w as i32,
                    h as i32,
                    None,
                    None,
                    hinst,
                    None,
                )
            }
            .map_err(|e| {
                PrismError::WindowsApi(format!("CreateWindowExW wallpaper host failed: {e}"))
            })?;

            let _ = self.desktop.attach(hwnd, target.rect);
            let presenter = SwapChainPresenter::new(&self.d3d, hwnd, w, h)?;

            let mut host = MonitorHost {
                target: target.clone(),
                hwnd,
                presenter,
                source: LoadedSource::None,
                wallpaper_id: None,
                framing: settings.framing_mode,
                adjustments: settings.visual_adjustments,
                speed: settings.playback_speed,
                audio: None,
            };

            // Restore monitor assignment if present.
            if let Some(mon) = self
                .monitors
                .iter()
                .find(|m| m.stable_id == target.assigned_monitor_id)
            {
                if let Some(assign) = recover_monitor_assignment(&library.monitor_assignments, mon)
                {
                    if let Some(item) = library.items.iter().find(|i| i.id == assign.wallpaper_id) {
                        host.framing = assign.framing;
                        host.adjustments = assign.adjustments;
                        host.speed = assign.speed;
                        let _ = self.load_item_into_host(&mut host, item, settings);
                    }
                }
            }

            self.hosts.push(host);
        }

        if self.hosts.is_empty() && settings.display_mode != DisplayMode::PerMonitor {
            log_warn!("No display targets resolved");
        }
        Ok(())
    }

    pub fn apply_wallpaper(
        &mut self,
        item: &WallpaperItem,
        monitor_id: Option<&str>,
        settings: &AppSettings,
        library: &WallpaperLibrary,
    ) -> PrismResult<()> {
        if self.hosts.is_empty() {
            self.rebuild_topology(settings, library)?;
        }
        let mut applied_any = false;
        let targets: Vec<usize> = self
            .hosts
            .iter()
            .enumerate()
            .filter(|(_, h)| {
                monitor_id.map_or(true, |id| {
                    h.target.assigned_monitor_id == id || h.target.target_id == id
                })
            })
            .map(|(idx, _)| idx)
            .collect();

        for idx in targets {
            let mut host = self.hosts.swap_remove(idx);
            host.framing = settings.framing_mode;
            host.adjustments = settings.visual_adjustments;
            host.speed = settings.playback_speed;
            let res = self.load_item_into_host(&mut host, item, settings);
            self.hosts.insert(idx, host);
            res?;
            applied_any = true;
        }
        if !applied_any {
            return Err(PrismError::InvalidArgument(
                "No matching monitor target".into(),
            ));
        }
        Ok(())
    }

    fn load_item_into_host(
        &self,
        host: &mut MonitorHost,
        item: &WallpaperItem,
        settings: &AppSettings,
    ) -> PrismResult<()> {
        host.audio = None;
        host.source = LoadedSource::None;
        host.wallpaper_id = Some(item.id.clone());

        let path = Path::new(&item.path);
        if !path.exists() {
            return Err(PrismError::Io(format!(
                "Wallpaper file missing: {}",
                item.path
            )));
        }

        match item.kind {
            WallpaperKind::Image => {
                // Cap upload to 7680x4320 (8K) so GPU memory stays bounded.
                let img = decode_static_image(path, Some((7680, 4320)))?;
                let tex = self
                    .d3d
                    .upload_bgra_texture(img.width, img.height, &img.bgra)?;
                host.source = LoadedSource::Static {
                    texture: tex,
                    presented_once: false,
                };
            }
            WallpaperKind::AnimatedGif => {
                let gif = decode_animated_gif(path)?;
                let mut frames = Vec::with_capacity(gif.frames.len());
                for f in &gif.frames {
                    let tex = self
                        .d3d
                        .upload_bgra_texture(gif.width, gif.height, &f.bgra)?;
                    frames.push((tex, f.delay_ms));
                }
                host.source = LoadedSource::Gif(GifGpuSequence {
                    frames,
                    index: 0,
                    next_frame_at: Instant::now(),
                });
            }
            WallpaperKind::Video => {
                let dec = MfVideoDecoder::open(path, &self.d3d)?;
                host.source = LoadedSource::Video {
                    decoder: dec,
                    last_tex: None,
                    next_frame_at: Instant::now(),
                };
                if !settings.wallpaper_muted {
                    host.audio = Some(WallpaperAudioPlayer::start(
                        path.to_path_buf(),
                        settings.wallpaper_volume,
                        settings.wallpaper_muted,
                    ));
                }
            }
        }
        log_info!(
            "Loaded wallpaper '{}' onto {}",
            item.title,
            host.target.target_id
        );
        Ok(())
    }

    pub fn update_visuals(&mut self, settings: &AppSettings) {
        for h in &mut self.hosts {
            h.framing = settings.framing_mode;
            h.adjustments = settings.visual_adjustments;
            h.speed = settings.playback_speed;
            if let LoadedSource::Static { presented_once, .. } = &mut h.source {
                *presented_once = false; // Re-blit static image immediately on filter/framing change.
            }
            if let Some(audio) = &h.audio {
                audio.set_volume(settings.wallpaper_volume);
                audio.set_muted(settings.wallpaper_muted);
            }
        }
    }

    pub fn ensure_desktop_zorder(&mut self) {
        for h in &mut self.hosts {
            let _ = self.desktop.ensure_attached(h.hwnd, h.target.rect);
        }
    }

    /// Advances wallpaper frames as scheduled and returns milliseconds until next frame is due.
    pub fn tick(&mut self, policy: &EffectivePolicy, settings: &AppSettings) -> u32 {
        if self.d3d.is_device_lost() {
            log_warn!("D3D11 device lost; rebuilding wallpaper engine");
            if let Ok(new_d3d) = D3d11Engine::new() {
                self.d3d = new_d3d;
                self.hosts.clear();
            }
            return 250;
        }

        // Sync audio pause & mute with current policy.
        for h in &mut self.hosts {
            if let Some(audio) = &h.audio {
                audio.set_paused(policy.should_pause);
                audio.set_muted(policy.should_mute);
                audio.set_volume(settings.wallpaper_volume);
            } else if !policy.should_pause && !policy.should_mute {
                if let (LoadedSource::Video { .. }, Some(wid)) = (&h.source, &h.wallpaper_id) {
                    let _ = wid; // Audio starts on unmute when re-applied or can be started lazily if desired.
                }
            }
        }

        if policy.should_pause {
            // If occluded, probe at 500ms cadence so desktop return wakes immediately.
            if self.occluded {
                let any_visible = self.hosts.iter().any(|h| !h.presenter.is_occluded());
                if any_visible {
                    self.occluded = false;
                }
                return 500;
            }
            self.last_fps = 0.0;
            return 200;
        }

        let now = Instant::now();
        let mut next_wait_ms = 250u32;

        for h in &mut self.hosts {
            if h.presenter.is_occluded() {
                self.occluded = true;
                next_wait_ms = next_wait_ms.min(500);
                continue;
            }
            self.occluded = false;

            let framing = h.framing;
            let adj = h.adjustments;
            match &mut h.source {
                LoadedSource::None => {
                    let _ = h
                        .presenter
                        .clear_and_present(&self.d3d, [0.06, 0.09, 0.12, 1.0]);
                }
                LoadedSource::Static {
                    texture,
                    presented_once,
                } => {
                    if !*presented_once {
                        match h
                            .presenter
                            .present_texture(&self.d3d, texture, 0, framing, &adj, 0)
                        {
                            Ok(PresentResult::Presented) => {
                                *presented_once = true;
                                self.fps_counter_frames += 1;
                            }
                            Ok(PresentResult::Occluded) => self.occluded = true,
                            Ok(PresentResult::DeviceLost) | Err(_) => {}
                        }
                    }
                }
                LoadedSource::Gif(seq) => {
                    if seq.frames.is_empty() {
                        continue;
                    }
                    if now >= seq.next_frame_at {
                        let (tex, delay_ms) = &seq.frames[seq.index];
                        let eff_delay =
                            ((*delay_ms as f32 / policy.speed_multiplier.max(0.25)) as u64).max(16);
                        let cap_delay = policy
                            .target_fps
                            .map(|f| (1000 / f.max(1)) as u64)
                            .unwrap_or(16);
                        let step_ms = eff_delay.max(cap_delay);
                        if let Ok(PresentResult::Presented) = h
                            .presenter
                            .present_texture(&self.d3d, tex, 0, framing, &adj, 0)
                        {
                            self.fps_counter_frames += 1;
                        }
                        seq.index = (seq.index + 1) % seq.frames.len();
                        seq.next_frame_at = now + Duration::from_millis(step_ms);
                    }
                    let rem = seq.next_frame_at.saturating_duration_since(now).as_millis() as u32;
                    next_wait_ms = next_wait_ms.min(rem.max(8));
                }
                LoadedSource::Video {
                    decoder,
                    last_tex,
                    next_frame_at,
                } => {
                    let native_fps = decoder.metadata.fps.max(1.0);
                    let eff_fps = (native_fps * policy.speed_multiplier.max(0.25))
                        .min(policy.target_fps.map_or(120.0, |f| f as f32))
                        .clamp(1.0, 120.0);
                    let interval = Duration::from_secs_f32(1.0 / eff_fps);

                    if now >= *next_frame_at {
                        match decoder.next_frame(&self.d3d) {
                            Ok(Some(frame)) => {
                                let rot = decoder.metadata.rotation_deg;
                                let res = h.presenter.present_texture(
                                    &self.d3d,
                                    &frame.texture,
                                    frame.subresource,
                                    framing,
                                    &adj,
                                    rot,
                                );
                                if let Ok(PresentResult::Presented) = res {
                                    self.fps_counter_frames += 1;
                                }
                                *last_tex = Some((frame.texture, frame.subresource));
                            }
                            Ok(None) => {
                                if let Some((tex, sub)) = last_tex {
                                    let _ = h.presenter.present_texture(
                                        &self.d3d,
                                        tex,
                                        *sub,
                                        framing,
                                        &adj,
                                        decoder.metadata.rotation_deg,
                                    );
                                }
                            }
                            Err(e) => {
                                log_error!("Video frame decode error: {e}");
                            }
                        }
                        *next_frame_at = now + interval;
                    }
                    let rem = next_frame_at.saturating_duration_since(now).as_millis() as u32;
                    next_wait_ms = next_wait_ms.min(rem.max(4));
                }
            }
        }

        let elapsed = self.fps_counter_start.elapsed();
        if elapsed >= Duration::from_secs(1) {
            self.last_fps = self.fps_counter_frames as f32 / elapsed.as_secs_f32();
            self.fps_counter_frames = 0;
            self.fps_counter_start = Instant::now();
        }

        next_wait_ms
    }

    pub fn stop_and_restore(&mut self) {
        self.hosts.clear();
        DesktopHost::restore_static_wallpaper();
    }
}

impl Drop for WallpaperEngine {
    fn drop(&mut self) {
        self.hosts.clear();
    }
}

unsafe extern "system" fn host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub fn _unused_rect_ref(_: RECT) {}
