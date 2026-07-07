use crate::hotkey::Hotkey;

#[derive(Clone, Debug, Default)]
pub struct Software {
    pub id: i64,
    pub name: String,
    pub exe: String,
    pub alias: String,
    /// アイコン取得・将来のメニュー解析用の EXE 実体パス
    pub path: String,
}

#[derive(Clone, Debug, Default)]
pub struct Shortcut {
    pub id: i64,
    pub software_id: i64,
    pub action: String,
    pub hotkey: Hotkey,
    pub description: String,
    pub category: String,
    pub tags: String,
    pub source: String,
    pub use_count: i64,
    pub note: String,
}

impl Shortcut {
    /// カンマ・読点・セミコロン区切りのタグ文字列をリスト化
    pub fn tag_list(&self) -> Vec<String> {
        self.tags
            .split(|c: char| c == ',' || c == '、' || c == '，' || c == ';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    }
}
