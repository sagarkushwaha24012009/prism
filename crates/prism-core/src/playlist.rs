use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RotationInterval {
    Sec10,
    Sec30,
    Min1,
    Min5,
    Min15,
    Min30,
    Hour1,
    Hour6,
    Hour12,
    Hour24,
}

impl Default for RotationInterval {
    fn default() -> Self {
        Self::Min5
    }
}

impl RotationInterval {
    pub fn as_secs(self) -> u64 {
        match self {
            Self::Sec10 => 10,
            Self::Sec30 => 30,
            Self::Min1 => 60,
            Self::Min5 => 300,
            Self::Min15 => 900,
            Self::Min30 => 1800,
            Self::Hour1 => 3600,
            Self::Hour6 => 21_600,
            Self::Hour12 => 43_200,
            Self::Hour24 => 86_400,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sec10 => "10 seconds",
            Self::Sec30 => "30 seconds",
            Self::Min1 => "1 minute",
            Self::Min5 => "5 minutes",
            Self::Min15 => "15 minutes",
            Self::Min30 => "30 minutes",
            Self::Hour1 => "1 hour",
            Self::Hour6 => "6 hours",
            Self::Hour12 => "12 hours",
            Self::Hour24 => "24 hours",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Sec10,
            Self::Sec30,
            Self::Min1,
            Self::Min5,
            Self::Min15,
            Self::Min30,
            Self::Hour1,
            Self::Hour6,
            Self::Hour12,
            Self::Hour24,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WallpaperPlaylist {
    pub id: String,
    pub name: String,
    pub wallpaper_ids: Vec<String>,
    pub shuffle: bool,
    pub repeat: bool,
    pub timed_rotation: bool,
    pub interval: RotationInterval,
    pub current_index: usize,
}

impl WallpaperPlaylist {
    pub fn new(id: String, name: String) -> Self {
        Self {
            id,
            name,
            wallpaper_ids: Vec::new(),
            shuffle: false,
            repeat: true,
            timed_rotation: true,
            interval: RotationInterval::Min5,
            current_index: 0,
        }
    }

    pub fn add_wallpaper(&mut self, wallpaper_id: String) {
        if !self.wallpaper_ids.iter().any(|x| x == &wallpaper_id) {
            self.wallpaper_ids.push(wallpaper_id);
        }
    }

    pub fn remove_wallpaper(&mut self, wallpaper_id: &str) {
        self.wallpaper_ids.retain(|x| x != wallpaper_id);
        if self.current_index >= self.wallpaper_ids.len() {
            self.current_index = 0;
        }
    }

    pub fn move_item(&mut self, from: usize, to: usize) {
        if from < self.wallpaper_ids.len() && to < self.wallpaper_ids.len() && from != to {
            let item = self.wallpaper_ids.remove(from);
            self.wallpaper_ids.insert(to, item);
            if self.current_index == from {
                self.current_index = to;
            }
        }
    }

    pub fn current_wallpaper(&self) -> Option<&str> {
        self.wallpaper_ids
            .get(self.current_index)
            .map(String::as_str)
    }

    /// Advances to the next wallpaper in the playlist using deterministic pseudo-shuffle when enabled.
    pub fn advance(&mut self, seed: u64) -> Option<&str> {
        let len = self.wallpaper_ids.len();
        if len == 0 {
            return None;
        }
        if len == 1 {
            return self.current_wallpaper();
        }
        if self.shuffle {
            let step = ((seed.wrapping_mul(6364136223846793005).wrapping_add(1)) % (len as u64 - 1))
                as usize
                + 1;
            self.current_index = (self.current_index + step) % len;
        } else if self.current_index + 1 < len {
            self.current_index += 1;
        } else if self.repeat {
            self.current_index = 0;
        } else {
            return None;
        }
        self.current_wallpaper()
    }

    pub fn retreat(&mut self) -> Option<&str> {
        let len = self.wallpaper_ids.len();
        if len == 0 {
            return None;
        }
        if self.current_index > 0 {
            self.current_index -= 1;
        } else if self.repeat {
            self.current_index = len - 1;
        }
        self.current_wallpaper()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaylistStore {
    pub version: u32,
    pub active_playlist_id: Option<String>,
    pub playlists: Vec<WallpaperPlaylist>,
}

impl Default for PlaylistStore {
    fn default() -> Self {
        Self {
            version: 1,
            active_playlist_id: None,
            playlists: Vec::new(),
        }
    }
}

impl PlaylistStore {
    pub fn get_mut(&mut self, id: &str) -> Option<&mut WallpaperPlaylist> {
        self.playlists.iter_mut().find(|p| p.id == id)
    }

    pub fn active_mut(&mut self) -> Option<&mut WallpaperPlaylist> {
        let id = self.active_playlist_id.clone()?;
        self.get_mut(&id)
    }

    pub fn remove_playlist(&mut self, id: &str) -> bool {
        let before = self.playlists.len();
        self.playlists.retain(|p| p.id != id);
        if self.active_playlist_id.as_deref() == Some(id) {
            self.active_playlist_id = None;
        }
        self.playlists.len() != before
    }
}
