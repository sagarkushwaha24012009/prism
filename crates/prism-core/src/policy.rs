use crate::automation::{AutomationConfig, RuleAction};
use crate::settings::{AppSettings, PerformanceMode};

#[derive(Debug, Clone, Default)]
pub struct EnvironmentSnapshot {
    pub user_paused: bool,
    pub desktop_occluded: bool,
    pub fullscreen_app_active: bool,
    pub foreground_process: String,
    pub running_processes: Vec<String>,
    pub on_battery: bool,
    pub battery_saver: bool,
    pub other_audio_playing: bool,
    pub session_locked: bool,
    pub remote_session: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PauseReason {
    User,
    Disabled,
    Occluded,
    Fullscreen,
    AppRule(String),
    BatterySaver,
    OnBattery,
    UltraSaver,
    SessionLocked,
    RemoteSession,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EffectivePolicy {
    pub should_pause: bool,
    pub pause_reason: Option<PauseReason>,
    pub should_mute: bool,
    pub target_fps: Option<u32>,
    pub speed_multiplier: f32,
    pub animations_enabled: bool,
}

/// Pure policy governor that decides wallpaper playback, mute, FPS, and animation state.
pub fn evaluate_policy(
    settings: &AppSettings,
    automation: &AutomationConfig,
    env: &EnvironmentSnapshot,
) -> EffectivePolicy {
    let mut should_pause = false;
    let mut pause_reason = None;
    let mut should_mute = settings.wallpaper_muted;
    let mut target_fps = if settings.wallpaper_fps == 0 {
        None
    } else {
        Some(settings.wallpaper_fps)
    };
    let mut speed_multiplier = settings.playback_speed;
    let mut animations_enabled = settings.animations && !settings.reduce_motion;

    if !settings.wallpaper_enabled {
        should_pause = true;
        pause_reason = Some(PauseReason::Disabled);
    } else if env.user_paused {
        should_pause = true;
        pause_reason = Some(PauseReason::User);
    } else if env.session_locked {
        should_pause = true;
        pause_reason = Some(PauseReason::SessionLocked);
    } else if env.remote_session {
        should_pause = true;
        pause_reason = Some(PauseReason::RemoteSession);
    } else if settings.performance_mode == PerformanceMode::UltraSaver {
        should_pause = true;
        pause_reason = Some(PauseReason::UltraSaver);
        animations_enabled = false;
    } else if env.desktop_occluded {
        should_pause = true;
        pause_reason = Some(PauseReason::Occluded);
    } else if env.fullscreen_app_active
        && (settings.pause_in_fullscreen || automation.fullscreen_pause)
    {
        should_pause = true;
        pause_reason = Some(PauseReason::Fullscreen);
    }

    // Check foreground and running processes against user rules.
    if !should_pause {
        let mut matched_rule = automation.match_process(&env.foreground_process);
        if matched_rule.is_none() {
            for proc_name in &env.running_processes {
                if let Some(r) = automation.match_process(proc_name) {
                    matched_rule = Some(r);
                    break;
                }
            }
        }
        if let Some(rule) = matched_rule {
            if rule.mute_audio {
                should_mute = true;
            }
            match rule.action {
                RuleAction::PauseWallpaper => {
                    should_pause = true;
                    pause_reason = Some(PauseReason::AppRule(rule.name.clone()));
                }
                RuleAction::MuteWallpaper => {
                    should_mute = true;
                }
                RuleAction::CapFps24 => {
                    target_fps = Some(target_fps.map_or(24, |f| f.min(24)));
                }
                RuleAction::AllowNormal => {}
            }
        }
    }

    if !should_pause
        && env.battery_saver
        && (settings.pause_on_battery_saver || automation.pause_on_battery_saver)
    {
        should_pause = true;
        pause_reason = Some(PauseReason::BatterySaver);
    } else if !should_pause && env.on_battery && automation.pause_on_battery {
        should_pause = true;
        pause_reason = Some(PauseReason::OnBattery);
    }

    if env.fullscreen_app_active && settings.auto_mute_in_fullscreen {
        should_mute = true;
    }
    if env.other_audio_playing && settings.auto_mute_on_other_audio {
        should_mute = true;
    }

    if settings.performance_mode == PerformanceMode::Performance && env.fullscreen_app_active {
        animations_enabled = false;
    }
    if env.battery_saver && !should_pause {
        speed_multiplier *= 0.5;
        target_fps = Some(target_fps.map_or(24, |f| f.min(24)));
    }

    EffectivePolicy {
        should_pause,
        pause_reason,
        should_mute,
        target_fps,
        speed_multiplier,
        animations_enabled,
    }
}

/// Bounded exponential backoff ladder (250 ms .. 30 s) for runtime recovery.
#[derive(Debug, Clone)]
pub struct RecoveryLadder {
    attempts: u32,
}

impl RecoveryLadder {
    pub fn new() -> Self {
        Self { attempts: 0 }
    }

    pub fn reset(&mut self) {
        self.attempts = 0;
    }

    pub fn next_delay_ms(&mut self) -> u64 {
        let shift = self.attempts.min(7);
        self.attempts = self.attempts.saturating_add(1);
        (250u64 << shift).min(30_000)
    }
}

impl Default for RecoveryLadder {
    fn default() -> Self {
        Self::new()
    }
}
