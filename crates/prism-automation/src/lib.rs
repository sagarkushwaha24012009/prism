//! Automation engine: evaluates fullscreen, game/app rules, battery/power events,
//! Windows theme sync, and scheduled wallpaper switches without polling loops.

use prism_audio::wasapi::has_other_active_audio_session;
use prism_core::automation::AutomationConfig;
use prism_core::policy::{evaluate_policy, EffectivePolicy, EnvironmentSnapshot};
use prism_core::settings::AppSettings;
use prism_system::process::{
    foreground_process_name, is_fullscreen_app_active, is_remote_session,
    list_running_process_names, read_power_status,
};
use prism_system::window::is_system_dark_mode;
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Debug, Clone)]
pub struct AutomationTickResult {
    pub policy: EffectivePolicy,
    pub system_is_dark: bool,
    pub scheduled_wallpaper_id: Option<String>,
}

pub struct AutomationEngine {
    pub user_paused: bool,
    pub session_locked: bool,
    pub desktop_occluded: bool,
    last_process_scan_ms: u64,
    cached_processes: Vec<String>,
}

impl AutomationEngine {
    pub fn new() -> Self {
        Self {
            user_paused: false,
            session_locked: false,
            desktop_occluded: false,
            last_process_scan_ms: 0,
            cached_processes: Vec::new(),
        }
    }

    pub fn evaluate(
        &mut self,
        now_ms: u64,
        settings: &AppSettings,
        automation: &AutomationConfig,
    ) -> AutomationTickResult {
        let (on_battery, battery_saver, _) = read_power_status();
        let fullscreen_app_active = is_fullscreen_app_active();
        let foreground_process = foreground_process_name();

        // Only scan process table when enabled app rules exist and at most every 2 seconds.
        let has_rules = automation.app_rules.iter().any(|r| r.enabled);
        if has_rules && now_ms.saturating_sub(self.last_process_scan_ms) >= 2000 {
            self.cached_processes = list_running_process_names();
            self.last_process_scan_ms = now_ms;
        } else if !has_rules {
            self.cached_processes.clear();
        }

        let other_audio_playing = if settings.auto_mute_on_other_audio {
            has_other_active_audio_session()
        } else {
            false
        };

        let env = EnvironmentSnapshot {
            user_paused: self.user_paused,
            desktop_occluded: self.desktop_occluded,
            fullscreen_app_active,
            foreground_process,
            running_processes: self.cached_processes.clone(),
            on_battery,
            battery_saver,
            other_audio_playing,
            session_locked: self.session_locked,
            remote_session: is_remote_session(),
        };

        let policy = evaluate_policy(settings, automation, &env);
        let system_is_dark = is_system_dark_mode();

        let lt = unsafe { GetLocalTime() };
        let scheduled_wallpaper_id = automation
            .resolve_schedule(lt.wHour as u8, lt.wMinute as u8)
            .map(str::to_string);

        AutomationTickResult {
            policy,
            system_is_dark,
            scheduled_wallpaper_id,
        }
    }
}

impl Default for AutomationEngine {
    fn default() -> Self {
        Self::new()
    }
}
