use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleAction {
    PauseWallpaper,
    MuteWallpaper,
    CapFps24,
    AllowNormal,
}

impl Default for RuleAction {
    fn default() -> Self {
        Self::PauseWallpaper
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRule {
    pub id: String,
    pub name: String,
    pub process_names: Vec<String>,
    pub enabled: bool,
    pub priority: i32,
    pub action: RuleAction,
    pub mute_audio: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub start_hour: u8,
    pub start_minute: u8,
    pub wallpaper_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutomationConfig {
    pub version: u32,
    pub fullscreen_pause: bool,
    pub pause_on_battery_saver: bool,
    pub pause_on_battery: bool,
    pub theme_sync_enabled: bool,
    pub scheduled_wallpaper_enabled: bool,
    pub schedules: Vec<ScheduleRule>,
    pub app_rules: Vec<AppRule>,
}

impl Default for AutomationConfig {
    fn default() -> Self {
        Self {
            version: 1,
            fullscreen_pause: true,
            pause_on_battery_saver: true,
            pause_on_battery: false,
            theme_sync_enabled: true,
            scheduled_wallpaper_enabled: false,
            schedules: Vec::new(),
            app_rules: vec![AppRule {
                id: "rule-fullscreen-games".to_string(),
                name: "Pause for Common Games".to_string(),
                process_names: vec![
                    "cs2.exe".into(),
                    "valorant.exe".into(),
                    "eldenring.exe".into(),
                    "cyberpunk2077.exe".into(),
                ],
                enabled: true,
                priority: 10,
                action: RuleAction::PauseWallpaper,
                mute_audio: true,
            }],
        }
    }
}

impl AutomationConfig {
    /// Finds the highest-priority enabled rule matching the foreground or running process name.
    pub fn match_process<'a>(&'a self, process_name: &str) -> Option<&'a AppRule> {
        let needle = process_name.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return None;
        }
        let mut best: Option<&'a AppRule> = None;
        for rule in &self.app_rules {
            if !rule.enabled {
                continue;
            }
            let matches = rule
                .process_names
                .iter()
                .any(|p| p.trim().eq_ignore_ascii_case(&needle));
            if matches && best.map_or(true, |b| rule.priority > b.priority) {
                best = Some(rule);
            }
        }
        best
    }

    /// Resolves the scheduled wallpaper ID for a given local `(hour, minute)`.
    pub fn resolve_schedule(&self, hour: u8, minute: u8) -> Option<&str> {
        if !self.scheduled_wallpaper_enabled {
            return None;
        }
        let now_mins = hour as u16 * 60 + minute as u16;
        let mut candidates: Vec<(u16, &ScheduleRule)> = self
            .schedules
            .iter()
            .filter(|s| s.enabled && !s.wallpaper_id.is_empty())
            .map(|s| (s.start_hour as u16 * 60 + s.start_minute as u16, s))
            .collect();
        candidates.sort_by_key(|(m, _)| *m);
        if candidates.is_empty() {
            return None;
        }
        candidates
            .iter()
            .rev()
            .find(|(m, _)| *m <= now_mins)
            .or_else(|| candidates.last())
            .map(|(_, s)| s.wallpaper_id.as_str())
    }
}
