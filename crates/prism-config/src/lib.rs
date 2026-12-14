//! Configuration storage, atomic JSON writes, migration backups, and corruption recovery.

use prism_core::automation::AutomationConfig;
use prism_core::playlist::PlaylistStore;
use prism_core::settings::AppSettings;
use prism_core::wallpaper::WallpaperLibrary;
use prism_core::widgets::WidgetStore;
use prism_core::{log_warn, PrismError, PrismResult};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct ConfigPaths {
    pub root_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub thumbnails_dir: PathBuf,
    pub optimized_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub settings_file: PathBuf,
    pub wallpapers_file: PathBuf,
    pub playlists_file: PathBuf,
    pub widgets_file: PathBuf,
    pub automation_file: PathBuf,
    pub portable: bool,
}

impl ConfigPaths {
    /// Resolves storage root: portable (`<exe_dir>/data` when `portable.mode` or local `settings.json` exists)
    /// or `%LOCALAPPDATA%\PRISM`.
    pub fn resolve() -> Self {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let marker = dir.join("portable.mode");
                let local_data = dir.join("data");
                if marker.exists() || local_data.join("settings.json").exists() {
                    return Self::from_root(local_data, true);
                }
            }
        }

        let local_app_data = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::from_root(local_app_data.join("PRISM"), false)
    }

    pub fn from_root(root_dir: PathBuf, portable: bool) -> Self {
        let cache_dir = root_dir.join("cache");
        let thumbnails_dir = cache_dir.join("thumbnails");
        let optimized_dir = cache_dir.join("optimized");
        let logs_dir = root_dir.join("logs");
        Self {
            settings_file: root_dir.join("settings.json"),
            wallpapers_file: root_dir.join("wallpapers.json"),
            playlists_file: root_dir.join("playlists.json"),
            widgets_file: root_dir.join("widgets.json"),
            automation_file: root_dir.join("automation.json"),
            root_dir,
            cache_dir,
            thumbnails_dir,
            optimized_dir,
            logs_dir,
            portable,
        }
    }

    pub fn ensure_dirs(&self) -> PrismResult<()> {
        fs::create_dir_all(&self.root_dir)?;
        fs::create_dir_all(&self.cache_dir)?;
        fs::create_dir_all(&self.thumbnails_dir)?;
        fs::create_dir_all(&self.optimized_dir)?;
        fs::create_dir_all(&self.logs_dir)?;
        Ok(())
    }
}

/// Validates that a user-supplied relative path does not escape its base directory.
pub fn safe_join(base: &Path, relative: &Path) -> PrismResult<PathBuf> {
    if relative.is_absolute() {
        return Err(PrismError::InvalidArgument(
            "Absolute path not allowed".into(),
        ));
    }
    for c in relative.components() {
        match c {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(PrismError::InvalidArgument(
                    "Path traversal rejected".into(),
                ));
            }
            Component::Normal(_) | Component::CurDir => {}
        }
    }
    Ok(base.join(relative))
}

/// Loads JSON with automatic corruption quarantine and fallback to `T::default()`.
pub fn load_json_or_default<T: DeserializeOwned + Default>(path: &Path) -> T {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return T::default(),
        Err(e) => {
            log_warn!("Failed reading {}: {e}; using defaults", path.display());
            return T::default();
        }
    };

    match serde_json::from_str::<T>(&raw) {
        Ok(val) => val,
        Err(e) => {
            log_warn!(
                "Corrupted JSON in {}: {e}; backing up and resetting",
                path.display()
            );
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let corrupt_path = path.with_extension(format!("corrupt.{ts}.json"));
            let _ = fs::rename(path, corrupt_path);
            T::default()
        }
    }
}

/// Atomically writes JSON using a temporary file + `sync_all` + rename, keeping a `.bak` copy if existing.
pub fn save_json_atomic<T: Serialize>(
    path: &Path,
    value: &T,
    create_backup: bool,
) -> PrismResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    if create_backup && path.exists() {
        let bak = path.with_extension("json.bak");
        let _ = fs::copy(path, bak);
    }

    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(value)?;
    {
        let mut f = File::create(&tmp_path)?;
        f.write_all(json.as_bytes())?;
        f.write_all(b"\n")?;
        f.sync_all()?;
    }

    if path.exists() {
        // Windows `rename` can fail if destination exists on older filesystems/locks; remove first or replace.
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Bundles all 5 configuration stores for convenience.
#[derive(Debug, Clone)]
pub struct PrismConfigBundle {
    pub paths: ConfigPaths,
    pub settings: AppSettings,
    pub wallpapers: WallpaperLibrary,
    pub playlists: PlaylistStore,
    pub widgets: WidgetStore,
    pub automation: AutomationConfig,
}

impl PrismConfigBundle {
    pub fn load(paths: ConfigPaths) -> PrismResult<Self> {
        paths.ensure_dirs()?;
        let mut settings: AppSettings = load_json_or_default(&paths.settings_file);
        settings.sanitize();
        if paths.portable {
            settings.portable_mode = true;
        }
        let wallpapers: WallpaperLibrary = load_json_or_default(&paths.wallpapers_file);
        let playlists: PlaylistStore = load_json_or_default(&paths.playlists_file);
        let widgets: WidgetStore = load_json_or_default(&paths.widgets_file);
        let automation: AutomationConfig = load_json_or_default(&paths.automation_file);

        // Persist defaults on first launch so files are inspectable.
        if !paths.settings_file.exists() {
            save_json_atomic(&paths.settings_file, &settings, false)?;
        }
        if !paths.wallpapers_file.exists() {
            save_json_atomic(&paths.wallpapers_file, &wallpapers, false)?;
        }
        if !paths.playlists_file.exists() {
            save_json_atomic(&paths.playlists_file, &playlists, false)?;
        }
        if !paths.widgets_file.exists() {
            save_json_atomic(&paths.widgets_file, &widgets, false)?;
        }
        if !paths.automation_file.exists() {
            save_json_atomic(&paths.automation_file, &automation, false)?;
        }

        Ok(Self {
            paths,
            settings,
            wallpapers,
            playlists,
            widgets,
            automation,
        })
    }

    pub fn save_settings(&mut self) -> PrismResult<()> {
        self.settings.sanitize();
        save_json_atomic(&self.paths.settings_file, &self.settings, true)
    }

    pub fn save_wallpapers(&self) -> PrismResult<()> {
        save_json_atomic(&self.paths.wallpapers_file, &self.wallpapers, true)
    }

    pub fn save_playlists(&self) -> PrismResult<()> {
        save_json_atomic(&self.paths.playlists_file, &self.playlists, true)
    }

    pub fn save_widgets(&self) -> PrismResult<()> {
        save_json_atomic(&self.paths.widgets_file, &self.widgets, true)
    }

    pub fn save_automation(&self) -> PrismResult<()> {
        save_json_atomic(&self.paths.automation_file, &self.automation, true)
    }
}
