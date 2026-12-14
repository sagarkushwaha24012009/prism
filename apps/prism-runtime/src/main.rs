#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use prism_audio::brightness::{get_display_brightness, set_display_brightness};
use prism_audio::system_volume::{
    get_system_volume, list_app_audio_sessions, set_app_audio_volume, set_system_volume,
    toggle_app_audio_mute, toggle_system_mute,
};
use prism_audio::visualizer::AudioSpectrumSampler;
use prism_automation::AutomationEngine;
use prism_config::{ConfigPaths, PrismConfigBundle};
use prism_core::logging::{init_logger, LogLevel};
use prism_core::media::{FlyoutKind, MediaSessionInfo};
use prism_core::policy::RecoveryLadder;
use prism_core::settings::{MediaFlyoutLayout, PerformanceMode};
use prism_core::theme::GlassPalette;
use prism_core::{log_error, log_info, log_warn, PrismResult};
use prism_flyouts::{FlyoutAction, FlyoutSnapshot, FlyoutWindow};
use prism_ipc::{
    default_pipe_name, IpcCommand, IpcMediaAction, IpcRequest, IpcResponse, IpcStatusSnapshot,
    NamedPipeClient, NamedPipeServer,
};
use prism_media::gsmtc::{GsmtcController, MediaControlCommand};
use prism_media::wic::decode_static_image;
use prism_renderer::d2d::D2dFactoryBundle;
use prism_system::icon::create_prism_hicon;
use prism_system::process::{
    read_lock_keys, register_default_hotkeys, sample_system_telemetry, unregister_default_hotkeys,
    CpuSampler, HOTKEY_MUTE_WALLPAPER, HOTKEY_NEXT_WALLPAPER, HOTKEY_PLAY_PAUSE_WALLPAPER,
    HOTKEY_PREV_WALLPAPER, HOTKEY_SHOW_MEDIA_FLYOUT,
};
use prism_system::tray::{
    TrayIcon, TRAY_CMD_EXIT, TRAY_CMD_MEDIA_NEXT, TRAY_CMD_MEDIA_PLAY_PAUSE, TRAY_CMD_MEDIA_PREV,
    TRAY_CMD_NEXT_WALLPAPER, TRAY_CMD_OPEN_PRISM, TRAY_CMD_OPEN_SETTINGS, TRAY_CMD_PERF_BALANCED,
    TRAY_CMD_PERF_PERFORMANCE, TRAY_CMD_PERF_ULTRA, TRAY_CMD_TOGGLE_WALLPAPER, WM_TRAY_CALLBACK,
};
use prism_wallpaper::WallpaperEngine;
use prism_widgets::{WidgetAction, WidgetManager, WidgetRenderData};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, KillTimer, PeekMessageW, PostMessageW,
    PostQuitMessage, RegisterClassW, SetTimer, TranslateMessage, EVENT_OBJECT_REORDER,
    EVENT_SYSTEM_FOREGROUND, MSG, PM_REMOVE, WM_COMMAND, WM_DESTROY, WM_DISPLAYCHANGE, WM_HOTKEY,
    WM_LBUTTONUP, WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER,
    WM_WTSSESSION_CHANGE, WNDCLASSW,
};

const WM_IPC_WAKE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 100;
const TIMER_TICK: usize = 1;
const TIMER_SLOW_POLL: usize = 2;

static WINEVENT_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

struct PendingIpcMsg {
    req: IpcRequest,
    reply_tx: Sender<IpcResponse>,
}

fn main() {
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let paths = ConfigPaths::resolve();
    init_logger(
        "prism-runtime",
        Some(paths.logs_dir.clone()),
        LogLevel::Info,
    );
    log_info!("PRISM.Runtime starting (portable={})", paths.portable);

    // Avoid duplicate runtime instances.
    let pipe_name = default_pipe_name();
    let probe = NamedPipeClient::new(&pipe_name, 150);
    if probe.send(&IpcRequest::new(1, IpcCommand::Ping)).is_ok() {
        log_info!("Existing PRISM.Runtime instance detected; exiting");
        return;
    }

    if let Err(e) = run_runtime(paths, pipe_name) {
        log_error!("PRISM.Runtime fatal error: {e}");
    }
}

fn run_runtime(paths: ConfigPaths, pipe_name: String) -> PrismResult<()> {
    let mut cfg = PrismConfigBundle::load(paths.clone())?;
    let mut wallpaper = WallpaperEngine::new()?;
    let _ = wallpaper.rebuild_topology(&cfg.settings, &cfg.wallpapers);

    let factories = D2dFactoryBundle::new()?;
    let mut flyout = FlyoutWindow::new(&factories, &cfg.settings)?;
    let mut widgets = WidgetManager::new(&factories)?;
    let _ = widgets.sync_config(
        &factories,
        &cfg.settings,
        &cfg.widgets,
        wallpaper.monitors(),
    );

    let mut automation = AutomationEngine::new();
    let mut gsmtc = GsmtcController::connect().ok();
    let mut cpu_sampler = CpuSampler::default();
    let mut recovery = RecoveryLadder::new();
    let spectrum_sampler = AudioSpectrumSampler::start(
        cfg.settings.taskbar_visualizer_enabled
            || cfg.settings.media_flyout_layout == MediaFlyoutLayout::Visualizer,
    );

    // Create hidden controller window
    let cls = to_wide("PRISM_RuntimeControllerWnd");
    let title = to_wide("PRISM Runtime");
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let wc = WNDCLASSW {
        lpfnWndProc: Some(controller_wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: PCWSTR(cls.as_ptr()),
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(cls.as_ptr()),
            PCWSTR(title.as_ptr()),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            hinst,
            None,
        )
    }
    .map_err(|e| prism_core::PrismError::WindowsApi(format!("CreateWindowExW controller: {e}")))?;

    WINEVENT_HWND.store(hwnd.0 as isize, std::sync::atomic::Ordering::Relaxed);
    register_default_hotkeys(hwnd);

    // Install lightweight WinEvent hooks for instant foreground & desktop Z-order events.
    let hook_fg: HWINEVENTHOOK = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            0,
        )
    };
    let hook_reorder: HWINEVENTHOOK = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_REORDER,
            EVENT_OBJECT_REORDER,
            None,
            Some(win_event_proc),
            0,
            0,
            0,
        )
    };

    let tray_icon_handle = create_prism_hicon(32)?;
    let tray = TrayIcon::new(hwnd, tray_icon_handle, "PRISM Crystal Glass Desktop")?;

    // Start Named Pipe IPC server thread
    let (ipc_tx, ipc_rx): (Sender<PendingIpcMsg>, Receiver<PendingIpcMsg>) = mpsc::channel();
    let ipc_hwnd = hwnd.0 as isize;
    let ipc_pipe = pipe_name.clone();
    std::thread::spawn(move || {
        let server = NamedPipeServer::new(ipc_pipe);
        if let Err(e) = server.serve_loop(|req| {
            let is_shutdown = matches!(req.command, IpcCommand::Shutdown);
            let (rtx, rrx) = mpsc::channel();
            if ipc_tx.send(PendingIpcMsg { req, reply_tx: rtx }).is_ok() {
                unsafe {
                    let _ =
                        PostMessageW(HWND(ipc_hwnd as *mut _), WM_IPC_WAKE, WPARAM(0), LPARAM(0));
                }
                if let Ok(resp) = rrx.recv_timeout(std::time::Duration::from_secs(3)) {
                    return (resp, is_shutdown);
                }
            }
            (IpcResponse::err(0, "Runtime timeout"), is_shutdown)
        }) {
            log_warn!("IPC server loop exited: {e}");
        }
    });

    unsafe {
        let _ = SetTimer(hwnd, TIMER_TICK, 33, None);
        let _ = SetTimer(hwnd, TIMER_SLOW_POLL, 500, None);
    }

    let start_instant = Instant::now();
    let mut last_lock_keys = read_lock_keys();
    let mut last_media: Option<MediaSessionInfo> = None;
    let mut all_media: Vec<MediaSessionInfo> = Vec::new();
    let mut last_scheduled_id: Option<String> = None;
    let mut last_playlist_step = Instant::now();
    let mut last_telemetry = sample_system_telemetry(
        &mut cpu_sampler,
        wallpaper.adapter_name(),
        0.0,
        wallpaper.decoder_mode_label(),
    );

    let mut active_wallpaper_id: Option<String> = None;
    let mut active_wallpaper_title: String = "Default Desktop".into();

    // Auto-apply first assigned wallpaper if any
    if let Some((_, assign)) = cfg.wallpapers.monitor_assignments.iter().next() {
        if let Some(item) = cfg
            .wallpapers
            .items
            .iter()
            .find(|i| i.id == assign.wallpaper_id)
        {
            active_wallpaper_id = Some(item.id.clone());
            active_wallpaper_title = item.title.clone();
        }
    }

    let mut msg = MSG::default();
    let mut running = true;
    let mut prev_lbtn_down = false;

    while running {
        // Block cleanly until a message or timer arrives (zero busy wait!).
        let has_msg = unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetMessageW(&mut msg, None, 0, 0).as_bool()
        };
        if !has_msg {
            break;
        }

        loop {
            match msg.message {
                WM_IPC_WAKE => {
                    while let Ok(pending) = ipc_rx.try_recv() {
                        let id = pending.req.id;
                        let mut shutdown = false;
                        let resp = match pending.req.command {
                            IpcCommand::Ping => IpcResponse::ok(id, None),
                            IpcCommand::GetStatus => {
                                let now_ms = start_instant.elapsed().as_millis() as u64;
                                let auto_res =
                                    automation.evaluate(now_ms, &cfg.settings, &cfg.automation);
                                let sys_vol = get_system_volume().ok();
                                let snap = IpcStatusSnapshot {
                                    runtime_pid: std::process::id(),
                                    wallpaper_paused: auto_res.policy.should_pause,
                                    pause_reason: auto_res
                                        .policy
                                        .pause_reason
                                        .map(|r| format!("{r:?}")),
                                    active_wallpaper_id: active_wallpaper_id.clone(),
                                    active_wallpaper_title: Some(active_wallpaper_title.clone()),
                                    monitor_count: wallpaper.monitor_count(),
                                    active_media: last_media.clone(),
                                    media_sessions: all_media.clone(),
                                    app_volumes: sys_vol
                                        .as_ref()
                                        .map_or_else(list_app_audio_sessions, |v| {
                                            v.app_volumes.clone()
                                        }),
                                    master_volume: sys_vol.as_ref().map_or(50, |v| v.level_percent),
                                    master_muted: sys_vol.as_ref().map_or(false, |v| v.muted),
                                    spectrum: spectrum_sampler.snapshot(),
                                    telemetry: last_telemetry.clone(),
                                };
                                IpcResponse::ok(id, Some(snap))
                            }
                            IpcCommand::ApplyWallpaper {
                                wallpaper_id,
                                monitor_id,
                            } => {
                                cfg.wallpapers =
                                    prism_config::load_json_or_default(&cfg.paths.wallpapers_file);
                                if let Some(item) = cfg
                                    .wallpapers
                                    .items
                                    .iter()
                                    .find(|w| w.id == wallpaper_id)
                                    .cloned()
                                {
                                    match wallpaper.apply_wallpaper(
                                        &item,
                                        monitor_id.as_deref(),
                                        &cfg.settings,
                                        &cfg.wallpapers,
                                    ) {
                                        Ok(()) => {
                                            active_wallpaper_id = Some(item.id.clone());
                                            active_wallpaper_title = item.title.clone();
                                            recovery.reset();
                                            IpcResponse::ok(id, None)
                                        }
                                        Err(e) => IpcResponse::err(id, e.to_string()),
                                    }
                                } else {
                                    IpcResponse::err(id, "Wallpaper ID not found")
                                }
                            }
                            IpcCommand::PauseWallpaper => {
                                automation.user_paused = true;
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::ResumeWallpaper => {
                                automation.user_paused = false;
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::NextWallpaper => {
                                if let Some(next_id) = advance_playlist(&mut cfg, true) {
                                    if let Some(item) = cfg
                                        .wallpapers
                                        .items
                                        .iter()
                                        .find(|w| w.id == next_id)
                                        .cloned()
                                    {
                                        let _ = wallpaper.apply_wallpaper(
                                            &item,
                                            None,
                                            &cfg.settings,
                                            &cfg.wallpapers,
                                        );
                                        active_wallpaper_id = Some(item.id.clone());
                                        active_wallpaper_title = item.title.clone();
                                    }
                                }
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::PreviousWallpaper => {
                                if let Some(prev_id) = advance_playlist(&mut cfg, false) {
                                    if let Some(item) = cfg
                                        .wallpapers
                                        .items
                                        .iter()
                                        .find(|w| w.id == prev_id)
                                        .cloned()
                                    {
                                        let _ = wallpaper.apply_wallpaper(
                                            &item,
                                            None,
                                            &cfg.settings,
                                            &cfg.wallpapers,
                                        );
                                        active_wallpaper_id = Some(item.id.clone());
                                        active_wallpaper_title = item.title.clone();
                                    }
                                }
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::SetWallpaperMuted(m) => {
                                cfg.settings.wallpaper_muted = m;
                                wallpaper.update_visuals(&cfg.settings);
                                let _ = cfg.save_settings();
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::SetWallpaperVolume(v) => {
                                cfg.settings.wallpaper_volume = v.clamp(0.0, 1.0);
                                wallpaper.update_visuals(&cfg.settings);
                                let _ = cfg.save_settings();
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::SetFraming(f) => {
                                cfg.settings.framing_mode = f;
                                wallpaper.update_visuals(&cfg.settings);
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::SetAdjustments(adj) => {
                                cfg.settings.visual_adjustments = adj;
                                wallpaper.update_visuals(&cfg.settings);
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::SetSpeed(sp) => {
                                cfg.settings.playback_speed = sp.clamp(0.25, 2.0);
                                wallpaper.update_visuals(&cfg.settings);
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::SetFps(fps) => {
                                cfg.settings.wallpaper_fps = fps;
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::MediaControl(act) => {
                                execute_media_action(gsmtc.as_ref(), act);
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::SeekMedia(ratio) => {
                                if let Some(g) = gsmtc.as_ref() {
                                    let _ = g.execute(MediaControlCommand::SeekRatio(ratio));
                                }
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::SelectMediaSession(sid) => {
                                if let Some(g) = gsmtc.as_mut() {
                                    g.select_session(if sid.is_empty() { None } else { Some(sid) });
                                }
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::SetSystemVolume(pct) => {
                                let _ = set_system_volume(pct);
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::ToggleSystemMute => {
                                let _ = toggle_system_mute();
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::SetAppVolume { pid, percent } => {
                                let _ = set_app_audio_volume(pid, percent);
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::ToggleAppMute(pid) => {
                                let _ = toggle_app_audio_mute(pid);
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::ShowFlyout(kind) => {
                                let now_ms = start_instant.elapsed().as_millis() as u64;
                                let apps = if kind == FlyoutKind::Volume {
                                    list_app_audio_sessions().len()
                                } else {
                                    0
                                };
                                flyout.trigger(
                                    kind,
                                    now_ms,
                                    &cfg.settings,
                                    wallpaper.monitors(),
                                    apps,
                                );
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::IdentifyMonitors | IpcCommand::ReloadConfig => {
                                let prev_mode = cfg.settings.display_mode;
                                if let Ok(reloaded) = PrismConfigBundle::load(paths.clone()) {
                                    cfg = reloaded;
                                }
                                spectrum_sampler.set_enabled(
                                    cfg.settings.taskbar_visualizer_enabled
                                        || cfg.settings.media_flyout_layout
                                            == MediaFlyoutLayout::Visualizer,
                                );
                                if cfg.settings.display_mode != prev_mode {
                                    let _ =
                                        wallpaper.rebuild_topology(&cfg.settings, &cfg.wallpapers);
                                } else {
                                    wallpaper.update_visuals(&cfg.settings);
                                }
                                let _ = widgets.sync_config(
                                    &factories,
                                    &cfg.settings,
                                    &cfg.widgets,
                                    wallpaper.monitors(),
                                );
                                IpcResponse::ok(id, None)
                            }
                            IpcCommand::Shutdown => {
                                shutdown = true;
                                IpcResponse::ok(id, None)
                            }
                        };
                        let _ = pending.reply_tx.send(resp);
                        if shutdown {
                            wallpaper.stop_and_restore();
                            running = false;
                            unsafe { PostQuitMessage(0) };
                        }
                    }
                }
                WM_HOTKEY => {
                    let now_ms = start_instant.elapsed().as_millis() as u64;
                    match msg.wParam.0 as i32 {
                        HOTKEY_PLAY_PAUSE_WALLPAPER => {
                            automation.user_paused = !automation.user_paused;
                            if cfg.settings.wallpaper_flyout_enabled {
                                flyout.trigger(
                                    FlyoutKind::Wallpaper,
                                    now_ms,
                                    &cfg.settings,
                                    wallpaper.monitors(),
                                    0,
                                );
                            }
                        }
                        HOTKEY_MUTE_WALLPAPER => {
                            cfg.settings.wallpaper_muted = !cfg.settings.wallpaper_muted;
                            wallpaper.update_visuals(&cfg.settings);
                            let _ = cfg.save_settings();
                            if cfg.settings.wallpaper_flyout_enabled {
                                flyout.trigger(
                                    FlyoutKind::Wallpaper,
                                    now_ms,
                                    &cfg.settings,
                                    wallpaper.monitors(),
                                    0,
                                );
                            }
                        }
                        HOTKEY_NEXT_WALLPAPER => {
                            if let Some(nid) = advance_playlist(&mut cfg, true) {
                                if let Some(item) =
                                    cfg.wallpapers.items.iter().find(|w| w.id == nid).cloned()
                                {
                                    let _ = wallpaper.apply_wallpaper(
                                        &item,
                                        None,
                                        &cfg.settings,
                                        &cfg.wallpapers,
                                    );
                                    active_wallpaper_id = Some(item.id.clone());
                                    active_wallpaper_title = item.title.clone();
                                }
                            }
                        }
                        HOTKEY_PREV_WALLPAPER => {
                            if let Some(pid) = advance_playlist(&mut cfg, false) {
                                if let Some(item) =
                                    cfg.wallpapers.items.iter().find(|w| w.id == pid).cloned()
                                {
                                    let _ = wallpaper.apply_wallpaper(
                                        &item,
                                        None,
                                        &cfg.settings,
                                        &cfg.wallpapers,
                                    );
                                    active_wallpaper_id = Some(item.id.clone());
                                    active_wallpaper_title = item.title.clone();
                                }
                            }
                        }
                        HOTKEY_SHOW_MEDIA_FLYOUT => {
                            if cfg.settings.media_flyout_enabled {
                                flyout.trigger(
                                    FlyoutKind::Media,
                                    now_ms,
                                    &cfg.settings,
                                    wallpaper.monitors(),
                                    0,
                                );
                            }
                        }
                        _ => {}
                    }
                }
                WM_TRAY_CALLBACK => {
                    let ev = msg.lParam.0 as u32;
                    if ev == WM_RBUTTONUP {
                        let perf_idx = match cfg.settings.performance_mode {
                            PerformanceMode::UltraSaver => 0,
                            PerformanceMode::Balanced => 1,
                            _ => 2,
                        };
                        let media_sum = last_media
                            .as_ref()
                            .filter(|m| !m.title.is_empty())
                            .map(|m| m.title.as_str());
                        tray.show_context_menu(automation.user_paused, perf_idx, media_sum);
                    } else if ev == WM_LBUTTONUP {
                        launch_ui_app(None);
                    }
                }
                WM_COMMAND => {
                    let cmd = msg.wParam.0 & 0xFFFF;
                    match cmd {
                        TRAY_CMD_OPEN_PRISM => launch_ui_app(None),
                        TRAY_CMD_OPEN_SETTINGS => launch_ui_app(Some("settings")),
                        TRAY_CMD_TOGGLE_WALLPAPER => {
                            automation.user_paused = !automation.user_paused
                        }
                        TRAY_CMD_NEXT_WALLPAPER => {
                            if let Some(nid) = advance_playlist(&mut cfg, true) {
                                if let Some(item) =
                                    cfg.wallpapers.items.iter().find(|w| w.id == nid).cloned()
                                {
                                    let _ = wallpaper.apply_wallpaper(
                                        &item,
                                        None,
                                        &cfg.settings,
                                        &cfg.wallpapers,
                                    );
                                    active_wallpaper_id = Some(item.id.clone());
                                    active_wallpaper_title = item.title.clone();
                                }
                            }
                        }
                        TRAY_CMD_MEDIA_PLAY_PAUSE => {
                            execute_media_action(gsmtc.as_ref(), IpcMediaAction::PlayPause)
                        }
                        TRAY_CMD_MEDIA_NEXT => {
                            execute_media_action(gsmtc.as_ref(), IpcMediaAction::Next)
                        }
                        TRAY_CMD_MEDIA_PREV => {
                            execute_media_action(gsmtc.as_ref(), IpcMediaAction::Previous)
                        }
                        TRAY_CMD_PERF_ULTRA => {
                            cfg.settings.performance_mode = PerformanceMode::UltraSaver;
                            let _ = cfg.save_settings();
                        }
                        TRAY_CMD_PERF_BALANCED => {
                            cfg.settings.performance_mode = PerformanceMode::Balanced;
                            let _ = cfg.save_settings();
                        }
                        TRAY_CMD_PERF_PERFORMANCE => {
                            cfg.settings.performance_mode = PerformanceMode::Performance;
                            let _ = cfg.save_settings();
                        }
                        TRAY_CMD_EXIT => {
                            wallpaper.stop_and_restore();
                            running = false;
                            unsafe { PostQuitMessage(0) };
                        }
                        _ => {}
                    }
                }
                WM_DISPLAYCHANGE => {
                    log_info!("WM_DISPLAYCHANGE received; rebuilding topology");
                    let _ = wallpaper.rebuild_topology(&cfg.settings, &cfg.wallpapers);
                    let _ = widgets.sync_config(
                        &factories,
                        &cfg.settings,
                        &cfg.widgets,
                        wallpaper.monitors(),
                    );
                }
                WM_POWERBROADCAST => {
                    // PBT_APMSUSPEND = 4, PBT_APMRESUMEAUTOMATIC = 18
                    if msg.wParam.0 == 4 {
                        automation.session_locked = true;
                    } else if msg.wParam.0 == 18 || msg.wParam.0 == 7 {
                        automation.session_locked = false;
                        let _ = wallpaper.rebuild_topology(&cfg.settings, &cfg.wallpapers);
                    }
                }
                WM_WTSSESSION_CHANGE => {
                    // WTS_SESSION_LOCK = 7, WTS_SESSION_UNLOCK = 8
                    if msg.wParam.0 == 7 {
                        automation.session_locked = true;
                    } else if msg.wParam.0 == 8 {
                        automation.session_locked = false;
                        wallpaper.ensure_desktop_zorder();
                    }
                }
                WM_SETTINGCHANGE => {
                    wallpaper.ensure_desktop_zorder();
                }
                WM_TIMER => {
                    let now_ms = start_instant.elapsed().as_millis() as u64;
                    let timer_id = msg.wParam.0;
                    let auto_res = automation.evaluate(now_ms, &cfg.settings, &cfg.automation);
                    let pal = GlassPalette::resolve(&cfg.settings, auto_res.system_is_dark);

                    if timer_id == TIMER_TICK {
                        let mut next_ms = wallpaper.tick(&auto_res.policy, &cfg.settings);
                        automation.desktop_occluded = wallpaper.occluded;
                        if flyout.state.visible
                            || (cfg.settings.taskbar_widget_enabled
                                && cfg.settings.taskbar_visualizer_enabled)
                        {
                            next_ms = next_ms.min(33);
                        }
                        unsafe {
                            let _ = SetTimer(hwnd, TIMER_TICK, next_ms.clamp(16, 500), None);
                        }

                        // Drain flyout & widget user interactions immediately
                        for act in flyout.drain_actions() {
                            match act {
                                FlyoutAction::MediaPrev => {
                                    execute_media_action(gsmtc.as_ref(), IpcMediaAction::Previous)
                                }
                                FlyoutAction::MediaPlayPause => {
                                    execute_media_action(gsmtc.as_ref(), IpcMediaAction::PlayPause)
                                }
                                FlyoutAction::MediaNext => {
                                    execute_media_action(gsmtc.as_ref(), IpcMediaAction::Next)
                                }
                                FlyoutAction::MediaShuffle => execute_media_action(
                                    gsmtc.as_ref(),
                                    IpcMediaAction::ToggleShuffle,
                                ),
                                FlyoutAction::MediaRepeat => execute_media_action(
                                    gsmtc.as_ref(),
                                    IpcMediaAction::CycleRepeat,
                                ),
                                FlyoutAction::MediaSeek(ratio) => {
                                    if let Some(g) = gsmtc.as_ref() {
                                        let _ = g.execute(MediaControlCommand::SeekRatio(ratio));
                                    }
                                }
                                FlyoutAction::TogglePin => {
                                    flyout.state.pinned = !flyout.state.pinned
                                }
                                FlyoutAction::TogglePersistent => {
                                    cfg.settings.flyout_persistent =
                                        !cfg.settings.flyout_persistent;
                                    let _ = cfg.save_settings();
                                    flyout.state.persistent = cfg.settings.flyout_persistent;
                                    unsafe {
                                        let _ = PostMessageW(
                                            hwnd,
                                            WM_TIMER,
                                            WPARAM(TIMER_TICK),
                                            LPARAM(0),
                                        );
                                    }
                                }
                                FlyoutAction::Dismiss => flyout.hide(),
                                FlyoutAction::VolumeDown => {
                                    if let Ok(v) = get_system_volume() {
                                        let _ =
                                            set_system_volume(v.level_percent.saturating_sub(5));
                                    }
                                }
                                FlyoutAction::VolumeUp => {
                                    if let Ok(v) = get_system_volume() {
                                        let _ = set_system_volume(
                                            v.level_percent.saturating_add(5).min(100),
                                        );
                                    }
                                }
                                FlyoutAction::VolumeMute => {
                                    let _ = toggle_system_mute();
                                }
                                FlyoutAction::AppVolDown(pid) => {
                                    if let Some(app) =
                                        list_app_audio_sessions().into_iter().find(|a| a.pid == pid)
                                    {
                                        let _ = set_app_audio_volume(
                                            pid,
                                            app.volume_percent.saturating_sub(5),
                                        );
                                    }
                                }
                                FlyoutAction::AppVolUp(pid) => {
                                    if let Some(app) =
                                        list_app_audio_sessions().into_iter().find(|a| a.pid == pid)
                                    {
                                        let _ = set_app_audio_volume(
                                            pid,
                                            app.volume_percent.saturating_add(5).min(100),
                                        );
                                    }
                                }
                                FlyoutAction::AppToggleMute(pid) => {
                                    let _ = toggle_app_audio_mute(pid);
                                }
                                FlyoutAction::BrightnessDown => {
                                    let b = get_display_brightness("Primary");
                                    if b.supported {
                                        let _ = set_display_brightness(
                                            b.level_percent.saturating_sub(10),
                                            "Primary",
                                        );
                                    }
                                }
                                FlyoutAction::BrightnessUp => {
                                    let b = get_display_brightness("Primary");
                                    if b.supported {
                                        let _ = set_display_brightness(
                                            (b.level_percent + 10).min(100),
                                            "Primary",
                                        );
                                    }
                                }
                                FlyoutAction::WallpaperTogglePause => {
                                    automation.user_paused = !automation.user_paused
                                }
                                FlyoutAction::WallpaperNext => {
                                    if let Some(nid) = advance_playlist(&mut cfg, true) {
                                        if let Some(item) = cfg
                                            .wallpapers
                                            .items
                                            .iter()
                                            .find(|w| w.id == nid)
                                            .cloned()
                                        {
                                            let _ = wallpaper.apply_wallpaper(
                                                &item,
                                                None,
                                                &cfg.settings,
                                                &cfg.wallpapers,
                                            );
                                            active_wallpaper_id = Some(item.id.clone());
                                            active_wallpaper_title = item.title.clone();
                                        }
                                    }
                                }
                                FlyoutAction::WallpaperToggleMute => {
                                    cfg.settings.wallpaper_muted = !cfg.settings.wallpaper_muted;
                                    wallpaper.update_visuals(&cfg.settings);
                                }
                            }
                        }

                        let (w_actions, pos_changed) = widgets.drain_actions(&mut cfg.widgets);
                        if pos_changed {
                            let _ = cfg.save_widgets();
                        }
                        for wa in w_actions {
                            match wa {
                                WidgetAction::MediaPrev => {
                                    execute_media_action(gsmtc.as_ref(), IpcMediaAction::Previous)
                                }
                                WidgetAction::MediaPlayPause => {
                                    execute_media_action(gsmtc.as_ref(), IpcMediaAction::PlayPause)
                                }
                                WidgetAction::MediaNext => {
                                    execute_media_action(gsmtc.as_ref(), IpcMediaAction::Next)
                                }
                                WidgetAction::WallpaperTogglePause => {
                                    automation.user_paused = !automation.user_paused
                                }
                                WidgetAction::WallpaperNext => {
                                    if let Some(nid) = advance_playlist(&mut cfg, true) {
                                        if let Some(item) = cfg
                                            .wallpapers
                                            .items
                                            .iter()
                                            .find(|w| w.id == nid)
                                            .cloned()
                                        {
                                            let _ = wallpaper.apply_wallpaper(
                                                &item,
                                                None,
                                                &cfg.settings,
                                                &cfg.wallpapers,
                                            );
                                            active_wallpaper_id = Some(item.id.clone());
                                            active_wallpaper_title = item.title.clone();
                                        }
                                    }
                                }
                                WidgetAction::OpenPrism => launch_ui_app(None),
                            }
                        }

                        let cur_spec = spectrum_sampler.snapshot();
                        if flyout.state.visible {
                            let lbtn = unsafe {
                                (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0
                            };
                            let clicked_outside = !prev_lbtn_down && lbtn;
                            prev_lbtn_down = lbtn;

                            let snap = build_flyout_snapshot(
                                last_media.as_ref(),
                                &active_wallpaper_title,
                                auto_res.policy.should_pause,
                                auto_res.policy.should_mute,
                                cur_spec,
                            );
                            flyout.update_and_draw(
                                now_ms,
                                &cfg.settings,
                                &pal,
                                &snap,
                                clicked_outside,
                            );
                        }
                        if cfg.settings.taskbar_widget_enabled
                            && cfg.settings.taskbar_visualizer_enabled
                        {
                            let wdata = WidgetRenderData {
                                media: last_media.clone().unwrap_or_default(),
                                wallpaper_title: active_wallpaper_title.clone(),
                                wallpaper_paused: auto_res.policy.should_pause,
                                telemetry: last_telemetry.clone(),
                                spectrum: cur_spec,
                                taskbar_visualizer: cfg.settings.taskbar_visualizer_enabled,
                                visualizer_style: cfg.settings.visualizer_style,
                            };
                            widgets.render_all(&pal, &cfg.widgets, &wdata);
                        }
                    } else if timer_id == TIMER_SLOW_POLL {
                        // Lock keys change check
                        let lk = read_lock_keys();
                        if lk != last_lock_keys {
                            last_lock_keys = lk;
                            if cfg.settings.lock_keys_flyout_enabled {
                                flyout.trigger(
                                    FlyoutKind::LockKeys,
                                    now_ms,
                                    &cfg.settings,
                                    wallpaper.monitors(),
                                    0,
                                );
                            }
                        }

                        // Poll GSMTC snapshot with blocked_media_apps filter
                        if gsmtc.is_none() {
                            gsmtc = GsmtcController::connect().ok();
                        }
                        if let Some(g) = &gsmtc {
                            let (active, all) = g.snapshot(
                                Some(&cfg.paths.cache_dir),
                                &cfg.settings.blocked_media_apps,
                            );
                            all_media = all;
                            if let Some(ref m) = active {
                                if let Some(art_path) = &m.artwork_path {
                                    if let Ok(img) =
                                        decode_static_image(Path::new(art_path), Some((128, 128)))
                                    {
                                        flyout.set_art_pixels(
                                            art_path, img.width, img.height, &img.bgra,
                                        );
                                    }
                                } else {
                                    flyout.clear_art();
                                }
                                if flyout.state.observe_track(&m.title, &m.artist)
                                    && cfg.settings.media_flyout_enabled
                                {
                                    flyout.trigger(
                                        FlyoutKind::Media,
                                        now_ms,
                                        &cfg.settings,
                                        wallpaper.monitors(),
                                        0,
                                    );
                                }
                            } else {
                                flyout.clear_art();
                            }
                            last_media = active;
                        }

                        // Scheduled wallpaper rule
                        if let Some(ref sched_id) = auto_res.scheduled_wallpaper_id {
                            if last_scheduled_id.as_ref() != Some(sched_id) {
                                last_scheduled_id = Some(sched_id.clone());
                                if let Some(item) = cfg
                                    .wallpapers
                                    .items
                                    .iter()
                                    .find(|w| &w.id == sched_id)
                                    .cloned()
                                {
                                    let _ = wallpaper.apply_wallpaper(
                                        &item,
                                        None,
                                        &cfg.settings,
                                        &cfg.wallpapers,
                                    );
                                    active_wallpaper_id = Some(item.id.clone());
                                    active_wallpaper_title = item.title.clone();
                                }
                            }
                        }

                        // Active playlist timed rotation
                        if let Some(pl) = cfg.playlists.active_mut() {
                            if pl.timed_rotation && !pl.wallpaper_ids.is_empty() {
                                if last_playlist_step.elapsed().as_secs() >= pl.interval.as_secs() {
                                    last_playlist_step = Instant::now();
                                    if let Some(wid) = pl.advance(now_ms).map(str::to_string) {
                                        let _ = cfg.save_playlists();
                                        if let Some(item) = cfg
                                            .wallpapers
                                            .items
                                            .iter()
                                            .find(|w| w.id == wid)
                                            .cloned()
                                        {
                                            let _ = wallpaper.apply_wallpaper(
                                                &item,
                                                None,
                                                &cfg.settings,
                                                &cfg.wallpapers,
                                            );
                                            active_wallpaper_id = Some(item.id.clone());
                                            active_wallpaper_title = item.title.clone();
                                        }
                                    }
                                }
                            }
                        }

                        last_telemetry = sample_system_telemetry(
                            &mut cpu_sampler,
                            wallpaper.adapter_name(),
                            wallpaper.last_fps,
                            wallpaper.decoder_mode_label(),
                        );

                        if cfg.settings.widgets_enabled || cfg.settings.taskbar_widget_enabled {
                            let wdata = WidgetRenderData {
                                media: last_media.clone().unwrap_or_default(),
                                wallpaper_title: active_wallpaper_title.clone(),
                                wallpaper_paused: auto_res.policy.should_pause,
                                telemetry: last_telemetry.clone(),
                                spectrum: spectrum_sampler.snapshot(),
                                taskbar_visualizer: cfg.settings.taskbar_visualizer_enabled,
                                visualizer_style: cfg.settings.visualizer_style,
                            };
                            widgets.render_all(&pal, &cfg.widgets, &wdata);
                        }
                    }
                }
                _ => {}
            }

            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if !running || !unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() } {
                break;
            }
        }
    }

    unsafe {
        let _ = KillTimer(hwnd, TIMER_TICK);
        let _ = KillTimer(hwnd, TIMER_SLOW_POLL);
        unregister_default_hotkeys(hwnd);
        if !hook_fg.0.is_null() {
            let _ = UnhookWinEvent(hook_fg);
        }
        if !hook_reorder.0.is_null() {
            let _ = UnhookWinEvent(hook_reorder);
        }
    }
    widgets.hide_all();
    wallpaper.stop_and_restore();
    log_info!("PRISM.Runtime shut down cleanly");
    Ok(())
}

fn build_flyout_snapshot(
    media: Option<&MediaSessionInfo>,
    wallpaper_title: &str,
    wallpaper_paused: bool,
    wallpaper_muted: bool,
    spectrum: [f32; 16],
) -> FlyoutSnapshot {
    FlyoutSnapshot {
        media: media.cloned().unwrap_or_default(),
        lock_keys: read_lock_keys(),
        volume: get_system_volume().unwrap_or(prism_core::media::VolumeState {
            level_percent: 50,
            muted: false,
            device_name: "Default Audio".into(),
            app_volumes: Vec::new(),
        }),
        brightness: get_display_brightness("Primary"),
        wallpaper_title: wallpaper_title.to_string(),
        wallpaper_paused,
        wallpaper_muted,
        spectrum,
    }
}

fn execute_media_action(gsmtc: Option<&GsmtcController>, action: IpcMediaAction) {
    let Some(g) = gsmtc else {
        return;
    };
    let cmd = match action {
        IpcMediaAction::PlayPause => MediaControlCommand::PlayPause,
        IpcMediaAction::Next => MediaControlCommand::Next,
        IpcMediaAction::Previous => MediaControlCommand::Previous,
        IpcMediaAction::ToggleShuffle => MediaControlCommand::ToggleShuffle,
        IpcMediaAction::CycleRepeat => MediaControlCommand::CycleRepeat,
    };
    if let Err(e) = g.execute(cmd) {
        log_warn!("GSMTC command failed: {e}");
    }
}

fn advance_playlist(cfg: &mut PrismConfigBundle, forward: bool) -> Option<String> {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    let id = {
        let pl = cfg.playlists.active_mut()?;
        if forward {
            pl.advance(seed).map(str::to_string)
        } else {
            pl.retreat().map(str::to_string)
        }
    };
    if id.is_some() {
        let _ = cfg.save_playlists();
    }
    id
}

fn launch_ui_app(page: Option<&str>) {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let ui_exe = dir.join("PRISM.exe");
            if ui_exe.exists() {
                let mut cmd = Command::new(ui_exe);
                if let Some(p) = page {
                    cmd.arg("--page").arg(p);
                }
                let _ = cmd.spawn();
            }
        }
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_obj: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let target = WINEVENT_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if target != 0 {
        let _ = PostMessageW(
            HWND(target as *mut _),
            WM_TIMER,
            WPARAM(TIMER_TICK),
            LPARAM(0),
        );
    }
}

unsafe extern "system" fn controller_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
