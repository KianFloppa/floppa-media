//! Settings, saved as JSON in %APPDATA%\FloppaMedia (Windows) or ~/.config/floppa-media (Linux).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backdrop {
    Dark,
    Black,
    Light,
    Checker,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub backdrop: Backdrop,
    pub upscale_small: bool,
    pub pixelated_zoom: bool,
    pub confirm_delete: bool,
    pub slideshow_secs: f32,
    pub hwdec: bool,
    pub autoplay_next: bool,
    pub remember_position: bool,
    pub volume: f64,
    pub muted: bool,
    pub show_info: bool,
    pub gallery_size: f32,
    pub sort_newest: bool,
    /// updates itself: looks once a day and installs
    pub check_updates: bool,
    /// "Allow automatic updates?" was answered
    pub updates_asked: bool,
    pub last_update_check: i64,
    pub skipped_version: String,
    pub recent: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeChoice::Dark,
            backdrop: Backdrop::Dark,
            upscale_small: false,
            pixelated_zoom: true,
            confirm_delete: true,
            slideshow_secs: 4.0,
            hwdec: true,
            autoplay_next: true,
            remember_position: true,
            volume: 100.0,
            muted: false,
            show_info: false,
            gallery_size: 170.0,
            sort_newest: false,
            check_updates: true,
            updates_asked: false,
            last_update_check: 0,
            skipped_version: String::new(),
            recent: Vec::new(),
        }
    }
}

impl Settings {
    /// Asked once, also in copies from before the question; not when somebody already switched it off
    pub fn ask_updates(&self) -> bool {
        self.check_updates && !self.updates_asked
    }
    pub fn auto_update(&self) -> bool {
        self.check_updates && self.updates_asked
    }
}

pub fn config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(a) = std::env::var_os("APPDATA") {
            return PathBuf::from(a).join("FloppaMedia");
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(x) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(x).join("floppa-media");
        }
        if let Some(h) = std::env::var_os("HOME") {
            return PathBuf::from(h).join(".config").join("floppa-media");
        }
    }
    std::env::temp_dir().join("FloppaMedia")
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read(config_dir().join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
            .map(|mut s| {
                s.volume = s.volume.clamp(0.0, 150.0);
                s.slideshow_secs = s.slideshow_secs.clamp(1.0, 60.0);
                s
            })
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(j) = serde_json::to_vec_pretty(self) {
            let tmp = dir.join("settings.tmp");
            if std::fs::write(&tmp, &j).is_ok() {
                let _ = std::fs::rename(&tmp, dir.join("settings.json"));
            }
        }
    }

    pub fn push_recent(&mut self, p: &std::path::Path) {
        self.recent.retain(|r| r != p);
        self.recent.insert(0, p.to_path_buf());
        self.recent.truncate(10);
    }
}
