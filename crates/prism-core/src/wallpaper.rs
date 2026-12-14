use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use crate::settings::{FramingMode, VisualAdjustments};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallpaperKind {
    Image,
    AnimatedGif,
    Video,
}

impl WallpaperKind {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "bmp" | "webp" => Some(Self::Image),
            "gif" => Some(Self::AnimatedGif),
            "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "wmv" => Some(Self::Video),
            _ => None,
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|s| s.to_str())
            .and_then(Self::from_extension)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallpaperItem {
    pub id: String,
    pub title: String,
    pub path: String,
    pub kind: WallpaperKind,
    pub category: String,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub fps: f32,
    pub file_size_bytes: u64,
    pub thumbnail_path: Option<String>,
    pub favorite: bool,
    pub added_at_unix: u64,
    pub last_used_unix: u64,
}

impl WallpaperItem {
    pub fn new(id: String, path: &Path, kind: WallpaperKind, now_unix: u64) -> Self {
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled Wallpaper")
            .to_string();
        let category = match kind {
            WallpaperKind::Image => "Static",
            WallpaperKind::AnimatedGif => "Animated",
            WallpaperKind::Video => "Video",
        }
        .to_string();
        Self {
            id,
            title,
            path: path.to_string_lossy().to_string(),
            kind,
            category,
            width: 0,
            height: 0,
            duration_ms: 0,
            fps: 0.0,
            file_size_bytes: 0,
            thumbnail_path: None,
            favorite: false,
            added_at_unix: now_unix,
            last_used_unix: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorWallpaperAssignment {
    pub monitor_id: String,
    pub wallpaper_id: String,
    pub framing: FramingMode,
    pub adjustments: VisualAdjustments,
    pub speed: f32,
    pub muted: bool,
    pub volume: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter {
    All,
    Favorites,
    Recent,
    Videos,
    Images,
    Animated,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallpaperLibrary {
    pub version: u32,
    pub items: Vec<WallpaperItem>,
    pub monitor_assignments: HashMap<String, MonitorWallpaperAssignment>,
}

impl Default for WallpaperLibrary {
    fn default() -> Self {
        Self {
            version: 1,
            items: Vec::new(),
            monitor_assignments: HashMap::new(),
        }
    }
}

impl WallpaperLibrary {
    pub fn add_or_update(&mut self, item: WallpaperItem) {
        if let Some(existing) = self
            .items
            .iter_mut()
            .find(|w| w.path.eq_ignore_ascii_case(&item.path))
        {
            existing.title = item.title;
            existing.kind = item.kind;
            existing.width = item.width;
            existing.height = item.height;
            existing.duration_ms = item.duration_ms;
            existing.fps = item.fps;
            existing.file_size_bytes = item.file_size_bytes;
            if item.thumbnail_path.is_some() {
                existing.thumbnail_path = item.thumbnail_path;
            }
            return;
        }
        self.items.push(item);
    }

    pub fn remove_by_id(&mut self, id: &str) -> bool {
        let len_before = self.items.len();
        self.items.retain(|w| w.id != id);
        self.monitor_assignments.retain(|_, a| a.wallpaper_id != id);
        self.items.len() != len_before
    }

    pub fn toggle_favorite(&mut self, id: &str) -> Option<bool> {
        let item = self.items.iter_mut().find(|w| w.id == id)?;
        item.favorite = !item.favorite;
        Some(item.favorite)
    }

    pub fn mark_used(&mut self, id: &str, now_unix: u64) {
        if let Some(item) = self.items.iter_mut().find(|w| w.id == id) {
            item.last_used_unix = now_unix;
        }
    }

    pub fn query(&self, filter: LibraryFilter, search: &str) -> Vec<&WallpaperItem> {
        let q = search.trim().to_ascii_lowercase();
        let mut results: Vec<&WallpaperItem> = self
            .items
            .iter()
            .filter(|w| match filter {
                LibraryFilter::All => true,
                LibraryFilter::Favorites => w.favorite,
                LibraryFilter::Recent => w.last_used_unix > 0,
                LibraryFilter::Videos => w.kind == WallpaperKind::Video,
                LibraryFilter::Images => w.kind == WallpaperKind::Image,
                LibraryFilter::Animated => w.kind == WallpaperKind::AnimatedGif,
            })
            .filter(|w| {
                q.is_empty()
                    || w.title.to_ascii_lowercase().contains(&q)
                    || w.category.to_ascii_lowercase().contains(&q)
            })
            .collect();

        if filter == LibraryFilter::Recent {
            results.sort_by(|a, b| b.last_used_unix.cmp(&a.last_used_unix));
        }
        results
    }
}
