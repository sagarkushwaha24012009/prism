use prism_config::{load_json_or_default, safe_join, ConfigPaths, PrismConfigBundle};
use prism_core::settings::AppSettings;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> std::path::PathBuf {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("prism_cfg_{name}_{ts}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn atomic_save_and_corrupt_recovery() {
    let dir = temp_dir("recover");
    let paths = ConfigPaths::from_root(dir.clone(), true);
    let mut bundle = PrismConfigBundle::load(paths.clone()).unwrap();
    bundle.settings.wallpaper_fps = 60;
    bundle.save_settings().unwrap();
    assert!(paths.settings_file.with_extension("json.bak").exists());

    // Corrupt settings.json and ensure recovery falls back cleanly.
    fs::write(&paths.settings_file, "{ invalid json !!!").unwrap();
    let recovered: AppSettings = load_json_or_default(&paths.settings_file);
    assert_eq!(recovered.wallpaper_fps, 30);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn safe_join_rejects_traversal() {
    let base = Path::new("X:/prism/data");
    assert!(safe_join(base, Path::new("cache/thumb.png")).is_ok());
    assert!(safe_join(base, Path::new("../secret.json")).is_err());
    assert!(safe_join(base, Path::new("C:/Windows/System32")).is_err());
}
