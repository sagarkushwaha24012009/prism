use prism_core::automation::{AppRule, AutomationConfig, RuleAction, ScheduleRule};
use prism_core::media::{
    format_duration_ms, is_media_app_blocked, FlyoutKind, FlyoutStateMachine, MediaSessionInfo,
};
use prism_core::playlist::{PlaylistStore, RotationInterval, WallpaperPlaylist};
use prism_core::policy::{evaluate_policy, EnvironmentSnapshot, PauseReason, RecoveryLadder};
use prism_core::settings::{AppSettings, GlassPreset, PerformanceMode, ThemeMode};
use prism_core::theme::{ColorRgba, GlassPalette};
use prism_core::wallpaper::{LibraryFilter, WallpaperItem, WallpaperKind, WallpaperLibrary};
use std::path::Path;

#[test]
fn settings_sanitize_clamps_bounds() {
    let mut s = AppSettings {
        transparency: 200,
        blur: 150,
        playback_speed: 5.0,
        wallpaper_volume: 3.0,
        wallpaper_fps: 120,
        flyout_timeout_ms: 100,
        window_width: 400,
        window_height: 200,
        ..Default::default()
    };
    s.sanitize();
    assert_eq!(s.transparency, 100);
    assert_eq!(s.blur, 100);
    assert_eq!(s.playback_speed, 2.0);
    assert_eq!(s.wallpaper_volume, 1.0);
    assert_eq!(s.wallpaper_fps, 60);
    assert_eq!(s.flyout_timeout_ms, 500);
    assert_eq!(s.window_width, 850);
    assert_eq!(s.window_height, 580);
}

#[test]
fn playlist_advance_and_retreat() {
    let mut pl = WallpaperPlaylist::new("p1".into(), "Scenic".into());
    pl.add_wallpaper("w1".into());
    pl.add_wallpaper("w2".into());
    pl.add_wallpaper("w3".into());
    assert_eq!(pl.current_wallpaper(), Some("w1"));
    assert_eq!(pl.advance(1), Some("w2"));
    assert_eq!(pl.advance(2), Some("w3"));
    assert_eq!(pl.advance(3), Some("w1"));
    assert_eq!(pl.retreat(), Some("w3"));
    pl.move_item(2, 0);
    assert_eq!(pl.wallpaper_ids, vec!["w3", "w1", "w2"]);

    let mut store = PlaylistStore::default();
    store.active_playlist_id = Some("p1".into());
    store.playlists.push(pl);
    assert!(store.active_mut().is_some());
    assert_eq!(RotationInterval::Hour6.as_secs(), 21600);
}

#[test]
fn wallpaper_library_filters_and_dedupes() {
    let mut lib = WallpaperLibrary::default();
    let w1 = WallpaperItem::new(
        "1".into(),
        Path::new("C:/wall/ocean.mp4"),
        WallpaperKind::Video,
        10,
    );
    let w2 = WallpaperItem::new(
        "2".into(),
        Path::new("C:/wall/neon.png"),
        WallpaperKind::Image,
        20,
    );
    lib.add_or_update(w1);
    lib.add_or_update(w2);
    lib.toggle_favorite("2");
    lib.mark_used("1", 99);

    assert_eq!(lib.query(LibraryFilter::All, "").len(), 2);
    assert_eq!(lib.query(LibraryFilter::Favorites, "").len(), 1);
    assert_eq!(lib.query(LibraryFilter::Videos, "ocean").len(), 1);
    assert_eq!(lib.query(LibraryFilter::Recent, "")[0].id, "1");
    assert!(lib.remove_by_id("1"));
    assert_eq!(lib.items.len(), 1);
}

#[test]
fn policy_governor_handles_fullscreen_rules_and_battery() {
    let settings = AppSettings::default();
    let mut auto = AutomationConfig::default();
    auto.app_rules.push(AppRule {
        id: "blender".into(),
        name: "Blender Cap".into(),
        process_names: vec!["blender.exe".into()],
        enabled: true,
        priority: 20,
        action: RuleAction::CapFps24,
        mute_audio: false,
    });

    let env_fs = EnvironmentSnapshot {
        fullscreen_app_active: true,
        ..Default::default()
    };
    let res = evaluate_policy(&settings, &auto, &env_fs);
    assert!(res.should_pause);
    assert_eq!(res.pause_reason, Some(PauseReason::Fullscreen));
    assert!(res.should_mute);

    let env_app = EnvironmentSnapshot {
        foreground_process: "BLENDER.EXE".into(),
        ..Default::default()
    };
    let res2 = evaluate_policy(&settings, &auto, &env_app);
    assert!(!res2.should_pause);
    assert_eq!(res2.target_fps, Some(24));

    let mut s2 = settings.clone();
    s2.performance_mode = PerformanceMode::UltraSaver;
    let res3 = evaluate_policy(&s2, &auto, &EnvironmentSnapshot::default());
    assert!(res3.should_pause);
    assert_eq!(res3.pause_reason, Some(PauseReason::UltraSaver));
}

#[test]
fn schedule_and_flyout_state_machine() {
    let mut auto = AutomationConfig {
        scheduled_wallpaper_enabled: true,
        schedules: vec![
            ScheduleRule {
                id: "s1".into(),
                name: "Morning".into(),
                enabled: true,
                start_hour: 7,
                start_minute: 0,
                wallpaper_id: "day".into(),
            },
            ScheduleRule {
                id: "s2".into(),
                name: "Night".into(),
                enabled: true,
                start_hour: 20,
                start_minute: 0,
                wallpaper_id: "night".into(),
            },
        ],
        ..Default::default()
    };
    assert_eq!(auto.resolve_schedule(14, 0), Some("day"));
    assert_eq!(auto.resolve_schedule(22, 30), Some("night"));
    assert_eq!(auto.resolve_schedule(3, 0), Some("night"));
    auto.scheduled_wallpaper_enabled = false;
    assert_eq!(auto.resolve_schedule(14, 0), None);

    let mut fm = FlyoutStateMachine::new(FlyoutKind::Media, 3000);
    assert!(fm.observe_track("Song A", "Artist"));
    assert!(!fm.observe_track("Song A", "Artist"));
    fm.trigger(FlyoutKind::Media, 1000);
    assert!(!fm.should_auto_hide(3500));
    assert!(fm.should_auto_hide(4000));
    fm.pinned = true;
    assert!(!fm.should_auto_hide(10_000));
    fm.pinned = false;
    fm.persistent = true;
    assert!(!fm.should_auto_hide(99_000));

    assert_eq!(format_duration_ms(84_000), "1:24");
    assert!(is_media_app_blocked(
        "Microsoft Edge",
        "msedge.exe",
        &["edge".into()]
    ));
    assert!(!is_media_app_blocked(
        "Spotify",
        "Spotify.exe",
        &["edge".into()]
    ));

    let mut s_time = AppSettings {
        flyout_timeout_ms: 200,
        ..Default::default()
    };
    s_time.sanitize();
    assert_eq!(s_time.flyout_timeout_ms, 500);
    s_time.flyout_timeout_ms = 90_000;
    s_time.sanitize();
    assert_eq!(s_time.flyout_timeout_ms, 60_000);

    let mut info = MediaSessionInfo {
        position_ms: 30_000,
        duration_ms: 120_000,
        ..Default::default()
    };
    assert!((info.progress_ratio() - 0.25).abs() < 0.001);
    info.duration_ms = 0;
    assert_eq!(info.progress_ratio(), 0.0);
}

#[test]
fn theme_and_recovery_ladder() {
    let mut s = AppSettings {
        theme: ThemeMode::Dark,
        glass_preset: GlassPreset::DeepGlass,
        ..Default::default()
    };
    let pal = GlassPalette::resolve(&s, false);
    assert!(pal.is_dark);
    assert_eq!(ColorRgba::from_hex("#A9DFFF"), Some(pal.accent));
    s.high_contrast = true;
    let hc = GlassPalette::resolve(&s, false);
    assert_eq!(hc.background, ColorRgba::from_rgba8(0, 0, 0, 255));

    let mut ladder = RecoveryLadder::new();
    assert_eq!(ladder.next_delay_ms(), 250);
    assert_eq!(ladder.next_delay_ms(), 500);
    assert_eq!(ladder.next_delay_ms(), 1000);
    ladder.reset();
    assert_eq!(ladder.next_delay_ms(), 250);
}
