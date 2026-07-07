use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Debug)]
pub enum ViewMode {
    #[default]
    Flat,
    BySoftware,
    ByKey,
    ByTag,
    DupOnly,
}

impl ViewMode {
    pub const ALL: [ViewMode; 5] = [
        ViewMode::Flat,
        ViewMode::BySoftware,
        ViewMode::ByKey,
        ViewMode::ByTag,
        ViewMode::DupOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Flat => "フラット",
            ViewMode::BySoftware => "ソフト別",
            ViewMode::ByKey => "キー別",
            ViewMode::ByTag => "タグ別",
            ViewMode::DupOnly => "重複のみ",
        }
    }
}

/// EXE と同じフォルダに JSON サイドカーとして保存（ポータブル）
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub win_x: Option<f32>,
    pub win_y: Option<f32>,
    pub win_w: f32,
    pub win_h: f32,
    pub dark_mode: bool,
    pub view_mode: ViewMode,
    pub show_filter: bool,
    pub show_detail: bool,
    pub last_search: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            win_x: None,
            win_y: None,
            win_w: 1100.0,
            win_h: 660.0,
            dark_mode: true,
            view_mode: ViewMode::Flat,
            show_filter: true,
            show_detail: true,
            last_search: String::new(),
        }
    }
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Settings {
    fn path() -> PathBuf {
        exe_dir().join("settings.json")
    }

    pub fn load() -> Settings {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), json);
        }
    }
}
