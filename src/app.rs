use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

use egui::{Color32, RichText};
use egui_extras::{Column, TableBuilder};

use crate::db::Db;
use crate::export;
use crate::hotkey::{self, Hotkey};
use crate::import;
use crate::installed;
use crate::models::{Shortcut, Software};
use crate::settings::{exe_dir, Settings, ViewMode};

const SEARCH_BOX_ID: &str = "hkm_searchbox";
const DUP_SAME_SOFT: Color32 = Color32::from_rgb(240, 80, 80);
const DUP_CROSS_SOFT: Color32 = Color32::from_rgb(235, 160, 40);
/// 配列ビューで割り当てが 1 件だけあるキーの色
const KBD_ASSIGNED: Color32 = Color32::from_rgb(70, 125, 190);

/// キーボード配列ビューの 1 キー分の定義
struct KeyDef {
    label: &'static str,
    /// 正規化キー名。空文字は割り当て対象外（半角/全角等）
    key: &'static str,
    /// 幅（標準キー比）
    w: f32,
    /// 修飾キートグル（CTRL 等のビット）。0 なら通常キー
    mods: u8,
}

const fn kk(label: &'static str, key: &'static str, w: f32) -> KeyDef {
    KeyDef { label, key, w, mods: 0 }
}
const fn km(label: &'static str, mods: u8, w: f32) -> KeyDef {
    KeyDef { label, key: "", w, mods }
}

/// JIS 配列（メインブロック＋ナビゲーションキー）
const KBD_ROWS: &[&[KeyDef]] = &[
    &[
        kk("Esc", "Esc", 1.0),
        kk("F1", "F1", 1.0),
        kk("F2", "F2", 1.0),
        kk("F3", "F3", 1.0),
        kk("F4", "F4", 1.0),
        kk("F5", "F5", 1.0),
        kk("F6", "F6", 1.0),
        kk("F7", "F7", 1.0),
        kk("F8", "F8", 1.0),
        kk("F9", "F9", 1.0),
        kk("F10", "F10", 1.0),
        kk("F11", "F11", 1.0),
        kk("F12", "F12", 1.0),
    ],
    &[
        kk("半/全", "", 1.0),
        kk("1", "1", 1.0),
        kk("2", "2", 1.0),
        kk("3", "3", 1.0),
        kk("4", "4", 1.0),
        kk("5", "5", 1.0),
        kk("6", "6", 1.0),
        kk("7", "7", 1.0),
        kk("8", "8", 1.0),
        kk("9", "9", 1.0),
        kk("0", "0", 1.0),
        kk("-", "-", 1.0),
        kk("^", "^", 1.0),
        kk("¥", "\\", 1.0),
        kk("BS", "Backspace", 1.3),
    ],
    &[
        kk("Tab", "Tab", 1.5),
        kk("Q", "Q", 1.0),
        kk("W", "W", 1.0),
        kk("E", "E", 1.0),
        kk("R", "R", 1.0),
        kk("T", "T", 1.0),
        kk("Y", "Y", 1.0),
        kk("U", "U", 1.0),
        kk("I", "I", 1.0),
        kk("O", "O", 1.0),
        kk("P", "P", 1.0),
        kk("@", "@", 1.0),
        kk("[", "[", 1.0),
        kk("Enter", "Enter", 1.8),
    ],
    &[
        kk("Caps", "CapsLock", 1.8),
        kk("A", "A", 1.0),
        kk("S", "S", 1.0),
        kk("D", "D", 1.0),
        kk("F", "F", 1.0),
        kk("G", "G", 1.0),
        kk("H", "H", 1.0),
        kk("J", "J", 1.0),
        kk("K", "K", 1.0),
        kk("L", "L", 1.0),
        kk(";", ";", 1.0),
        kk(":", ":", 1.0),
        kk("]", "]", 1.0),
    ],
    &[
        km("Shift", crate::hotkey::SHIFT, 2.3),
        kk("Z", "Z", 1.0),
        kk("X", "X", 1.0),
        kk("C", "C", 1.0),
        kk("V", "V", 1.0),
        kk("B", "B", 1.0),
        kk("N", "N", 1.0),
        kk("M", "M", 1.0),
        kk(",", ",", 1.0),
        kk(".", ".", 1.0),
        kk("/", "/", 1.0),
        kk("\\", "", 1.0), // JIS の「\_」キー: ¥ と同じ VK にはならないため配列上は割当対象外
        km("Shift", crate::hotkey::SHIFT, 1.6),
    ],
    &[
        km("Ctrl", crate::hotkey::CTRL, 1.3),
        km("Win", crate::hotkey::WIN, 1.2),
        km("Alt", crate::hotkey::ALT, 1.2),
        kk("無変換", "", 1.2),
        kk("Space", "Space", 3.6),
        kk("変換", "", 1.2),
        kk("かな", "", 1.2),
        km("Alt", crate::hotkey::ALT, 1.2),
        kk("Menu", "Menu", 1.2),
        km("Ctrl", crate::hotkey::CTRL, 1.3),
    ],
    &[
        kk("PrtSc", "PrintScreen", 1.3),
        kk("ScrLk", "ScrollLock", 1.3),
        kk("Pause", "Pause", 1.3),
        kk("Ins", "Insert", 1.3),
        kk("Home", "Home", 1.3),
        kk("PgUp", "PageUp", 1.3),
        kk("Del", "Delete", 1.3),
        kk("End", "End", 1.3),
        kk("PgDn", "PageDown", 1.3),
        kk("←", "Left", 1.0),
        kk("↑", "Up", 1.0),
        kk("↓", "Down", 1.0),
        kk("→", "Right", 1.0),
    ],
];

#[derive(Clone, PartialEq)]
enum Filter {
    All,
    Software(i64),
    Tag(String),
    Source(String),
}

enum Row {
    Header(String),
    Item(i64),
}

#[derive(Clone, Copy)]
enum ImportSource {
    Ahk,
    PowerToys,
    VsCode,
    VisualStudio,
    JetBrains,
    /// import::BUILTINS のインデックス
    Builtin(usize),
}

/// 一覧カラム用の取得元短縮表記（"設定ファイル (AutoHotkey)" → "AutoHotkey"）
fn short_source(s: &str) -> &str {
    match (s.find('('), s.rfind(')')) {
        (Some(a), Some(b)) if a < b => &s[a + 1..b],
        _ => s,
    }
}

#[derive(Clone, Default)]
struct EditState {
    id: Option<i64>,
    software_id: Option<i64>,
    new_software: bool,
    sw_name: String,
    sw_exe: String,
    sw_path: String,
    action: String,
    hotkey_text: String,
    capturing: bool,
    description: String,
    category: String,
    tags: String,
    note: String,
    error: String,
}

pub struct App {
    db: Option<Db>,
    db_error: Option<String>,
    softwares: Vec<Software>,
    shortcuts: Vec<Shortcut>,
    /// dup_key → [(software_id, shortcut_id)]
    dups: HashMap<(u8, String), Vec<(i64, i64)>>,
    settings: Settings,
    search: String,
    filter: Filter,
    selected: Option<i64>,
    visible_items: Vec<i64>,
    scroll_to_selected: bool,
    edit: Option<EditState>,
    confirm_delete: Option<i64>,
    /// ソフト一括削除の確認対象（software_id）
    confirm_delete_software: Option<i64>,
    /// インストール済みソフト一覧（初回参照時にレジストリから取得してキャッシュ）
    installed: Option<Vec<installed::InstalledApp>>,
    icons: crate::icons::IconCache,
    import_preview: Option<import::Import>,
    settings_open: bool,
    /// キーボード配列ビュー
    kbd_open: bool,
    kbd_mods: u8,
    tester_active: bool,
    tester_hotkey: Option<Hotkey>,
    status: Option<(String, Instant)>,
}

impl App {
    pub fn new(settings: Settings) -> App {
        let (db, db_error) = match Db::open() {
            Ok(db) => (Some(db), None),
            Err(e) => (None, Some(e.to_string())),
        };
        let mut app = App {
            db,
            db_error,
            softwares: Vec::new(),
            shortcuts: Vec::new(),
            dups: HashMap::new(),
            search: settings.last_search.clone(),
            settings,
            filter: Filter::All,
            selected: None,
            visible_items: Vec::new(),
            scroll_to_selected: false,
            edit: None,
            confirm_delete: None,
            confirm_delete_software: None,
            installed: None,
            icons: Default::default(),
            import_preview: None,
            settings_open: false,
            kbd_open: false,
            kbd_mods: 0,
            tester_active: false,
            tester_hotkey: None,
            status: None,
        };
        app.reload();
        app
    }

    fn reload(&mut self) {
        if let Some(db) = &self.db {
            self.softwares = db.load_software().unwrap_or_default();
            self.shortcuts = db.load_shortcuts().unwrap_or_default();
        }
        self.softwares
            .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        // フィルター先のソフトが消えていたらリセット
        if let Filter::Software(id) = self.filter {
            if !self.softwares.iter().any(|w| w.id == id) {
                self.filter = Filter::All;
            }
        }
        if let Some(sel) = self.selected {
            if !self.shortcuts.iter().any(|s| s.id == sel) {
                self.selected = None;
            }
        }
        self.recompute_dups();
    }

    fn recompute_dups(&mut self) {
        self.dups.clear();
        for s in &self.shortcuts {
            if s.hotkey.is_empty() {
                continue;
            }
            self.dups
                .entry(s.hotkey.dup_key())
                .or_default()
                .push((s.software_id, s.id));
        }
    }

    fn software(&self, id: i64) -> Option<&Software> {
        self.softwares.iter().find(|w| w.id == id)
    }

    fn software_name(&self, id: i64) -> &str {
        self.software(id).map(|w| w.name.as_str()).unwrap_or("?")
    }

    fn shortcut(&self, id: i64) -> Option<&Shortcut> {
        self.shortcuts.iter().find(|s| s.id == id)
    }

    fn set_status(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    // ------------------------------------------------------------ フィルタ

    fn passes(&self, s: &Shortcut) -> bool {
        match &self.filter {
            Filter::All => {}
            Filter::Software(id) => {
                if s.software_id != *id {
                    return false;
                }
            }
            Filter::Tag(t) => {
                if !s.tag_list().iter().any(|x| x == t) {
                    return false;
                }
            }
            Filter::Source(src) => {
                if &s.source != src {
                    return false;
                }
            }
        }
        // テスター動作中はキー完全一致で検索（テキスト検索より優先）
        if self.tester_active {
            if let Some(hk) = &self.tester_hotkey {
                return s.hotkey.dup_key() == hk.dup_key();
            }
        }
        let q = self.search.trim().to_lowercase();
        if !q.is_empty() {
            let sw = self.software(s.software_id);
            let hay = format!(
                "{} {} {} {} {} {} {} {} {}",
                sw.map(|w| w.name.as_str()).unwrap_or(""),
                sw.map(|w| w.alias.as_str()).unwrap_or(""),
                sw.map(|w| w.exe.as_str()).unwrap_or(""),
                s.action,
                s.hotkey.text(),
                s.description,
                s.category,
                s.tags,
                s.note
            )
            .to_lowercase();
            for term in q.split_whitespace() {
                if !hay.contains(term) {
                    return false;
                }
            }
        }
        true
    }

    fn build_rows(&self) -> Vec<Row> {
        let mut items: Vec<&Shortcut> = self.shortcuts.iter().filter(|s| self.passes(s)).collect();
        let mut rows = Vec::new();
        match self.settings.view_mode {
            ViewMode::Flat => {
                items.sort_by_key(|s| (self.software_name(s.software_id).to_lowercase(), s.hotkey.text()));
                rows.extend(items.iter().map(|s| Row::Item(s.id)));
            }
            ViewMode::BySoftware => {
                items.sort_by_key(|s| (self.software_name(s.software_id).to_lowercase(), s.hotkey.text()));
                let mut counts: HashMap<i64, usize> = HashMap::new();
                for s in &items {
                    *counts.entry(s.software_id).or_default() += 1;
                }
                let mut cur = None;
                for s in &items {
                    if cur != Some(s.software_id) {
                        cur = Some(s.software_id);
                        rows.push(Row::Header(format!(
                            "📦 {} ({})",
                            self.software_name(s.software_id),
                            counts[&s.software_id]
                        )));
                    }
                    rows.push(Row::Item(s.id));
                }
            }
            ViewMode::ByKey => {
                items.sort_by_key(|s| (s.hotkey.dup_key(), self.software_name(s.software_id).to_lowercase()));
                let mut cur: Option<(u8, String)> = None;
                for s in &items {
                    let k = s.hotkey.dup_key();
                    if cur.as_ref() != Some(&k) {
                        let label = if s.hotkey.is_empty() {
                            "（キー未設定）".to_string()
                        } else {
                            s.hotkey.text()
                        };
                        rows.push(Row::Header(format!("⌨ {label}")));
                        cur = Some(k);
                    }
                    rows.push(Row::Item(s.id));
                }
            }
            ViewMode::ByTag => {
                let mut map: BTreeMap<String, Vec<&Shortcut>> = BTreeMap::new();
                for s in &items {
                    let tags = s.tag_list();
                    if tags.is_empty() {
                        map.entry("（タグなし）".to_string()).or_default().push(s);
                    } else {
                        for t in tags {
                            map.entry(t).or_default().push(s);
                        }
                    }
                }
                for (tag, mut v) in map {
                    rows.push(Row::Header(format!("🏷 {} ({})", tag, v.len())));
                    v.sort_by_key(|s| (self.software_name(s.software_id).to_lowercase(), s.hotkey.text()));
                    rows.extend(v.iter().map(|s| Row::Item(s.id)));
                }
            }
            ViewMode::DupOnly => {
                items.retain(|s| {
                    !s.hotkey.is_empty()
                        && self.dups.get(&s.hotkey.dup_key()).map(|v| v.len() > 1).unwrap_or(false)
                });
                items.sort_by_key(|s| (s.hotkey.dup_key(), self.software_name(s.software_id).to_lowercase()));
                let mut cur: Option<(u8, String)> = None;
                for s in &items {
                    let k = s.hotkey.dup_key();
                    if cur.as_ref() != Some(&k) {
                        let n = self.dups.get(&k).map(|v| v.len()).unwrap_or(0);
                        rows.push(Row::Header(format!("⚠ {} ({}件)", s.hotkey.text(), n)));
                        cur = Some(k);
                    }
                    rows.push(Row::Item(s.id));
                }
            }
        }
        rows
    }

    // ------------------------------------------------------------ 操作

    fn open_new(&mut self) {
        let software_id = match self.filter {
            Filter::Software(id) => Some(id),
            _ => None,
        };
        self.edit = Some(EditState {
            software_id,
            new_software: self.softwares.is_empty(),
            ..Default::default()
        });
    }

    fn open_edit(&mut self) {
        let Some(s) = self.selected.and_then(|id| self.shortcut(id)).cloned() else {
            return;
        };
        self.edit = Some(EditState {
            id: Some(s.id),
            software_id: Some(s.software_id),
            action: s.action.clone(),
            hotkey_text: s.hotkey.text(),
            description: s.description.clone(),
            category: s.category.clone(),
            tags: s.tags.clone(),
            note: s.note.clone(),
            ..Default::default()
        });
    }

    fn save_edit(&mut self) {
        let Some(ed) = self.edit.clone() else { return };
        let hk = Hotkey::parse(&ed.hotkey_text);
        let err = if ed.action.trim().is_empty() {
            "機能名を入力してください"
        } else if hk.is_empty() {
            "ホットキーを入力してください"
        } else if ed.new_software && ed.sw_name.trim().is_empty() {
            "ソフト名を入力してください"
        } else if !ed.new_software && ed.software_id.is_none() {
            "ソフトを選択してください"
        } else {
            ""
        };
        if !err.is_empty() {
            if let Some(e) = self.edit.as_mut() {
                e.error = err.to_string();
            }
            return;
        }
        let Some(db) = &self.db else {
            if let Some(e) = self.edit.as_mut() {
                e.error = "データベース未接続です".to_string();
            }
            return;
        };
        // ソフト決定（新規名が既存と同名なら再利用）
        let software_id = if ed.new_software {
            let name = ed.sw_name.trim();
            match self.softwares.iter().find(|w| w.name == name) {
                Some(w) => w.id,
                None => match db.insert_software(name, ed.sw_exe.trim(), ed.sw_path.trim()) {
                    Ok(id) => id,
                    Err(e) => {
                        if let Some(ex) = self.edit.as_mut() {
                            ex.error = format!("ソフト登録に失敗: {e}");
                        }
                        return;
                    }
                },
            }
        } else {
            ed.software_id.unwrap()
        };
        let sc = Shortcut {
            id: ed.id.unwrap_or(0),
            software_id,
            action: ed.action.trim().to_string(),
            hotkey: hk,
            description: ed.description.trim().to_string(),
            category: ed.category.trim().to_string(),
            tags: ed.tags.trim().to_string(),
            source: "手動登録".to_string(),
            use_count: 0,
            note: ed.note.trim().to_string(),
        };
        let result = match ed.id {
            Some(_) => db.update_shortcut(&sc).map(|_| sc.id),
            None => db.insert_shortcut(&sc),
        };
        match result {
            Ok(id) => {
                self.edit = None;
                self.reload();
                self.selected = Some(id);
                self.scroll_to_selected = true;
                self.set_status("保存しました");
            }
            Err(e) => {
                if let Some(ex) = self.edit.as_mut() {
                    ex.error = format!("保存に失敗: {e}");
                }
            }
        }
    }

    fn do_export(&mut self, kind: export::Kind) {
        // 現在の表示（フィルター・検索適用後）をフラット順で書き出す
        let mut items: Vec<&Shortcut> = self.shortcuts.iter().filter(|s| self.passes(s)).collect();
        items.sort_by_key(|s| (self.software_name(s.software_id).to_lowercase(), s.hotkey.text()));
        if items.is_empty() {
            self.set_status("エクスポート対象がありません");
            return;
        }
        let rows: Vec<export::Row> = items
            .iter()
            .map(|s| export::Row {
                software: self.software_name(s.software_id).to_string(),
                hotkey: s.hotkey.text(),
                action: s.action.clone(),
                description: s.description.clone(),
                category: s.category.clone(),
                tags: s.tags.clone(),
                source: s.source.clone(),
                use_count: s.use_count,
                note: s.note.clone(),
            })
            .collect();
        let (label, ext, name) = match kind {
            export::Kind::Csv => ("CSV", "csv", "shortcuts.csv"),
            export::Kind::Json => ("JSON", "json", "shortcuts.json"),
            export::Kind::Markdown => ("Markdown", "md", "shortcuts.md"),
            export::Kind::Xlsx => ("Excel", "xlsx", "shortcuts.xlsx"),
        };
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(name)
            .add_filter(label, &[ext])
            .save_file()
        else {
            return;
        };
        match export::write(kind, &path, &rows) {
            Ok(()) => self.set_status(format!("{} 件を書き出しました", rows.len())),
            Err(e) => self.set_status(format!("エクスポート失敗: {e}")),
        }
    }

    fn do_import(&mut self, src: ImportSource) {
        let result = match src {
            ImportSource::Ahk => {
                let Some(path) = rfd::FileDialog::new()
                    .add_filter("AutoHotkey", &["ahk"])
                    .pick_file()
                else {
                    return;
                };
                import::ahk(&path)
            }
            ImportSource::PowerToys => import::powertoys(),
            ImportSource::VsCode => import::vscode(),
            ImportSource::VisualStudio => import::visualstudio(),
            ImportSource::JetBrains => import::jetbrains(),
            ImportSource::Builtin(i) => import::builtin(i),
        };
        match result {
            Ok(imp) if imp.items.is_empty() => {
                self.set_status("取り込めるホットキー定義が見つかりませんでした");
            }
            Ok(mut imp) => {
                self.mark_existing(&mut imp);
                self.import_preview = Some(imp);
            }
            Err(e) => self.set_status(format!("インポート失敗: {e}")),
        }
    }

    /// 既に同名ソフトへ登録済みの項目は選択を外して「登録済み」と表示する
    fn mark_existing(&self, imp: &mut import::Import) {
        let Some(sw) = self.softwares.iter().find(|w| w.name == imp.software_name) else {
            return;
        };
        let existing: HashSet<(String, (u8, String))> = self
            .shortcuts
            .iter()
            .filter(|s| s.software_id == sw.id)
            .map(|s| (s.action.clone(), s.hotkey.dup_key()))
            .collect();
        for it in &mut imp.items {
            if existing.contains(&(it.action.clone(), it.hotkey.dup_key())) {
                it.selected = false;
                it.note = if it.note.is_empty() {
                    "登録済み".to_string()
                } else {
                    format!("{}（登録済み）", it.note)
                };
            }
        }
    }

    fn register_import(&mut self) {
        let Some(imp) = self.import_preview.take() else { return };
        let Some(db) = &self.db else {
            self.set_status("データベース未接続です");
            return;
        };
        let name = imp.software_name.trim();
        if name.is_empty() {
            self.set_status("ソフト名が空のため登録できません");
            self.import_preview = Some(imp);
            return;
        }
        let software_id = match self.softwares.iter().find(|w| w.name == name) {
            Some(w) => w.id,
            None => match db.insert_software(name, &imp.software_exe, "") {
                Ok(id) => id,
                Err(e) => {
                    self.set_status(format!("ソフト登録に失敗: {e}"));
                    return;
                }
            },
        };
        // 同一（機能名, キー）が既にあればスキップ
        let existing: HashSet<(String, (u8, String))> = self
            .shortcuts
            .iter()
            .filter(|s| s.software_id == software_id)
            .map(|s| (s.action.clone(), s.hotkey.dup_key()))
            .collect();
        let mut added = 0usize;
        let mut skipped = 0usize;
        for it in imp.items.iter().filter(|i| i.selected) {
            if existing.contains(&(it.action.clone(), it.hotkey.dup_key())) {
                skipped += 1;
                continue;
            }
            let sc = Shortcut {
                software_id,
                action: it.action.clone(),
                hotkey: it.hotkey.clone(),
                description: it.description.clone(),
                category: it.category.clone(),
                source: imp.source.clone(),
                note: it.note.clone(),
                ..Default::default()
            };
            match db.insert_shortcut(&sc) {
                Ok(_) => added += 1,
                Err(_) => skipped += 1,
            }
        }
        self.reload();
        self.set_status(format!("{added} 件を追加しました（{skipped} 件スキップ）"));
    }

    fn delete_selected_confirmed(&mut self, id: i64) {
        if let Some(db) = &self.db {
            match db.delete_shortcut(id) {
                Ok(()) => {
                    self.reload();
                    self.set_status("削除しました");
                }
                Err(e) => self.set_status(format!("削除に失敗: {e}")),
            }
        }
        self.confirm_delete = None;
    }

    /// ソフトとそのショートカットを一括削除する（DB 側は ON DELETE CASCADE）
    fn delete_software_confirmed(&mut self, id: i64) {
        let name = self.software_name(id).to_string();
        let count = self.shortcuts.iter().filter(|s| s.software_id == id).count();
        if let Some(db) = &self.db {
            match db.delete_software(id) {
                Ok(()) => {
                    self.reload();
                    self.set_status(format!(
                        "「{name}」とショートカット {count} 件を削除しました"
                    ));
                }
                Err(e) => self.set_status(format!("削除に失敗: {e}")),
            }
        }
        self.confirm_delete_software = None;
    }

    fn move_selection(&mut self, delta: i32) {
        if self.visible_items.is_empty() {
            return;
        }
        let idx = self
            .selected
            .and_then(|id| self.visible_items.iter().position(|&x| x == id));
        let new_idx = match idx {
            Some(i) => (i as i32 + delta).clamp(0, self.visible_items.len() as i32 - 1) as usize,
            None => {
                if delta > 0 {
                    0
                } else {
                    self.visible_items.len() - 1
                }
            }
        };
        self.selected = Some(self.visible_items[new_idx]);
        self.scroll_to_selected = true;
    }

    // ------------------------------------------------------------ キー処理

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let capturing_edit = self.edit.as_ref().map(|e| e.capturing).unwrap_or(false);
        // キャプチャモード（テスター / 編集ダイアログのキー取得）
        if capturing_edit || self.tester_active {
            let events = ctx.input(|i| i.events.clone());
            for e in events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = e
                {
                    if key == egui::Key::Escape && modifiers.is_none() {
                        if capturing_edit {
                            if let Some(ed) = self.edit.as_mut() {
                                ed.capturing = false;
                            }
                        } else {
                            self.tester_active = false;
                            self.tester_hotkey = None;
                        }
                        continue;
                    }
                    let hk = Hotkey {
                        mods: hotkey::mods_from(modifiers),
                        key: hotkey::key_label(key),
                    };
                    if capturing_edit {
                        if let Some(ed) = self.edit.as_mut() {
                            ed.hotkey_text = hk.text();
                            ed.capturing = false;
                        }
                    } else {
                        self.tester_hotkey = Some(hk);
                    }
                }
            }
            return;
        }
        // ダイアログ表示中は Esc で閉じるのみ
        if self.edit.is_some()
            || self.confirm_delete.is_some()
            || self.confirm_delete_software.is_some()
            || self.import_preview.is_some()
        {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.edit = None;
                self.confirm_delete = None;
                self.confirm_delete_software = None;
                self.import_preview = None;
            }
            return;
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::N)) {
            self.open_new();
            return;
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::new(SEARCH_BOX_ID)));
            return;
        }
        // テキスト入力中はリスト操作キーを無効化
        let focused = ctx.memory(|m| m.focused().is_some());
        if focused {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.move_selection(1);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.move_selection(-1);
        }
        if self.selected.is_some() {
            if ctx.input(|i| i.key_pressed(egui::Key::F2) || i.key_pressed(egui::Key::Enter)) {
                self.open_edit();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                self.confirm_delete = self.selected;
            }
        }
    }

    // ------------------------------------------------------------ UI 各部

    fn toolbar(&mut self, ctx: &egui::Context) {
        let mut export_kind: Option<export::Kind> = None;
        let mut import_req: Option<ImportSource> = None;
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("➕ 新規").on_hover_text("Ctrl+N").clicked() {
                    self.open_new();
                }
                let has_sel = self.selected.is_some();
                if ui
                    .add_enabled(has_sel, egui::Button::new("✏ 編集"))
                    .on_hover_text("Enter / F2")
                    .clicked()
                {
                    self.open_edit();
                }
                if ui
                    .add_enabled(has_sel, egui::Button::new("🗑 削除"))
                    .on_hover_text("Delete")
                    .clicked()
                {
                    self.confirm_delete = self.selected;
                }
                ui.separator();
                ui.menu_button("📥 インポート", |ui| {
                    ui.label(RichText::new("設定ファイルから取り込み").weak());
                    if ui.button("AutoHotkey スクリプト (.ahk)...").clicked() {
                        import_req = Some(ImportSource::Ahk);
                        ui.close_menu();
                    }
                    let pt = import::powertoys_dir().is_some();
                    if ui
                        .add_enabled(pt, egui::Button::new("PowerToys 設定"))
                        .on_disabled_hover_text("PowerToys の設定フォルダが見つかりません")
                        .clicked()
                    {
                        import_req = Some(ImportSource::PowerToys);
                        ui.close_menu();
                    }
                    let vsc_hover = if import::vscode_user_file().is_some() {
                        "同梱のデフォルト定義にユーザーの keybindings.json を上書きして取り込みます"
                    } else {
                        "同梱のデフォルト定義を取り込みます（keybindings.json は未検出）"
                    };
                    if ui
                        .button("VS Code キーバインド")
                        .on_hover_text(vsc_hover)
                        .clicked()
                    {
                        import_req = Some(ImportSource::VsCode);
                        ui.close_menu();
                    }
                    if ui
                        .button("Visual Studio キーバインド")
                        .on_hover_text(
                            "同梱のデフォルト定義（全般プロファイル）を取り込みます（ユーザー変更分は対象外）",
                        )
                        .clicked()
                    {
                        import_req = Some(ImportSource::VisualStudio);
                        ui.close_menu();
                    }
                    let jb_hover = if import::jetbrains_keymap_file().is_some() {
                        "同梱のデフォルトキーマップにユーザーのカスタムキーマップを上書きして取り込みます"
                    } else {
                        "同梱のデフォルトキーマップを取り込みます（カスタムキーマップは未検出）"
                    };
                    if ui
                        .button("JetBrains IDE キーマップ")
                        .on_hover_text(jb_hover)
                        .clicked()
                    {
                        import_req = Some(ImportSource::JetBrains);
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.menu_button("定番ソフトのテンプレート", |ui| {
                        ui.label(RichText::new("公式ドキュメント準拠のデフォルト定義").weak());
                        for (i, b) in import::BUILTINS.iter().enumerate() {
                            if ui.button(b.name).clicked() {
                                import_req = Some(ImportSource::Builtin(i));
                                ui.close_menu();
                            }
                        }
                    });
                });
                ui.menu_button("📤 エクスポート", |ui| {
                    ui.label(RichText::new("表示中の一覧を書き出し").weak());
                    if ui.button("CSV (.csv)").clicked() {
                        export_kind = Some(export::Kind::Csv);
                        ui.close_menu();
                    }
                    if ui.button("Excel (.xlsx)").clicked() {
                        export_kind = Some(export::Kind::Xlsx);
                        ui.close_menu();
                    }
                    if ui.button("Markdown (.md)").clicked() {
                        export_kind = Some(export::Kind::Markdown);
                        ui.close_menu();
                    }
                    if ui.button("JSON (.json)").clicked() {
                        export_kind = Some(export::Kind::Json);
                        ui.close_menu();
                    }
                });
                ui.separator();
                egui::ComboBox::from_id_salt("viewmode")
                    .selected_text(format!("表示: {}", self.settings.view_mode.label()))
                    .show_ui(ui, |ui| {
                        for vm in ViewMode::ALL {
                            ui.selectable_value(&mut self.settings.view_mode, vm, vm.label());
                        }
                    });
                if ui
                    .selectable_label(self.kbd_open, "⌨ 配列")
                    .on_hover_text("キーボード配列ビュー（キー割り当ての分布を表示）")
                    .clicked()
                {
                    self.kbd_open = !self.kbd_open;
                }
                if ui.button("⚙ 設定").clicked() {
                    self.settings_open = !self.settings_open;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("✖").on_hover_text("検索クリア").clicked() {
                        self.search.clear();
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .id(egui::Id::new(SEARCH_BOX_ID))
                            .hint_text("🔍 検索 (Ctrl+F)")
                            .desired_width(220.0),
                    );
                });
            });
            ui.add_space(4.0);
        });
        if let Some(kind) = export_kind {
            self.do_export(kind);
        }
        if let Some(src) = import_req {
            self.do_import(src);
        }
    }

    fn left_panel(&mut self, ctx: &egui::Context) {
        let total = self.shortcuts.len();
        let dup_groups = self.dups.values().filter(|v| v.len() > 1).count();
        let sw_rows: Vec<(i64, String, usize)> = self
            .softwares
            .iter()
            .map(|w| {
                let count = self.shortcuts.iter().filter(|s| s.software_id == w.id).count();
                (w.id, w.name.clone(), count)
            })
            .collect();
        let mut tag_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut src_counts: BTreeMap<String, usize> = BTreeMap::new();
        for s in &self.shortcuts {
            for t in s.tag_list() {
                *tag_counts.entry(t).or_default() += 1;
            }
            if !s.source.is_empty() {
                *src_counts.entry(s.source.clone()).or_default() += 1;
            }
        }
        let mut new_filter: Option<Filter> = None;
        let mut toggle_dup = false;
        let mut del_software: Option<i64> = None;
        egui::SidePanel::left("filters")
            .resizable(true)
            .default_width(175.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let all_active =
                        self.filter == Filter::All && self.settings.view_mode != ViewMode::DupOnly;
                    if ui
                        .selectable_label(all_active, format!("📦 すべて ({total})"))
                        .clicked()
                    {
                        new_filter = Some(Filter::All);
                    }
                    if ui
                        .selectable_label(
                            self.settings.view_mode == ViewMode::DupOnly,
                            format!("⚠ 重複 ({dup_groups})"),
                        )
                        .clicked()
                    {
                        toggle_dup = true;
                    }
                    ui.separator();
                    egui::CollapsingHeader::new("📂 ソフト")
                        .default_open(true)
                        .show(ui, |ui| {
                            for (id, name, count) in &sw_rows {
                                let resp = ui
                                    .horizontal(|ui| {
                                        if let Some(tex) = self.icons.get(*id) {
                                            ui.image((tex.id(), egui::vec2(16.0, 16.0)));
                                        }
                                        ui.selectable_label(
                                            self.filter == Filter::Software(*id),
                                            format!("{name} ({count})"),
                                        )
                                    })
                                    .inner;
                                if resp.clicked() {
                                    new_filter = Some(Filter::Software(*id));
                                }
                                resp.context_menu(|ui| {
                                    if ui
                                        .button(format!(
                                            "🗑 「{name}」を削除（ショートカット {count} 件も削除）"
                                        ))
                                        .clicked()
                                    {
                                        del_software = Some(*id);
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                    egui::CollapsingHeader::new("🏷 タグ")
                        .default_open(false)
                        .show(ui, |ui| {
                            for (tag, count) in &tag_counts {
                                if ui
                                    .selectable_label(
                                        self.filter == Filter::Tag(tag.clone()),
                                        format!("{tag} ({count})"),
                                    )
                                    .clicked()
                                {
                                    new_filter = Some(Filter::Tag(tag.clone()));
                                }
                            }
                        });
                    egui::CollapsingHeader::new("🧩 取得元")
                        .default_open(false)
                        .show(ui, |ui| {
                            for (src, count) in &src_counts {
                                if ui
                                    .selectable_label(
                                        self.filter == Filter::Source(src.clone()),
                                        format!("{src} ({count})"),
                                    )
                                    .clicked()
                                {
                                    new_filter = Some(Filter::Source(src.clone()));
                                }
                            }
                        });
                });
            });
        if let Some(f) = new_filter {
            let reset_all = f == Filter::All;
            self.filter = f;
            if reset_all && self.settings.view_mode == ViewMode::DupOnly {
                self.settings.view_mode = ViewMode::Flat;
            }
        }
        if toggle_dup {
            self.settings.view_mode = if self.settings.view_mode == ViewMode::DupOnly {
                ViewMode::Flat
            } else {
                ViewMode::DupOnly
            };
        }
        if del_software.is_some() {
            self.confirm_delete_software = del_software;
        }
    }

    fn detail_panel(&mut self, ctx: &egui::Context) {
        let sel: Option<(Shortcut, String)> = self.selected.and_then(|id| {
            self.shortcut(id)
                .map(|s| (s.clone(), self.software_name(s.software_id).to_string()))
        });
        let mut edit_clicked = false;
        let mut bump_clicked = false;
        egui::SidePanel::right("detail")
            .resizable(true)
            .default_width(235.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.strong("詳細");
                ui.separator();
                let Some((s, sw)) = &sel else {
                    ui.weak("ショートカットを選択してください");
                    return;
                };
                ui.label(RichText::new(&s.action).strong().size(15.0));
                ui.label(
                    RichText::new(s.hotkey.text())
                        .monospace()
                        .size(15.0)
                        .color(Color32::from_rgb(120, 180, 250)),
                );
                ui.add_space(6.0);
                egui::Grid::new("detail_grid")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.weak("ソフト");
                        ui.horizontal(|ui| {
                            if let Some(tex) = self.icons.get(s.software_id) {
                                ui.image((tex.id(), egui::vec2(16.0, 16.0)));
                            }
                            ui.label(sw);
                        });
                        ui.end_row();
                        ui.weak("カテゴリ");
                        ui.label(if s.category.is_empty() { "-" } else { &s.category });
                        ui.end_row();
                        ui.weak("タグ");
                        ui.label(if s.tags.is_empty() { "-" } else { &s.tags });
                        ui.end_row();
                        ui.weak("取得元");
                        ui.label(&s.source);
                        ui.end_row();
                        ui.weak("使用回数");
                        ui.label(s.use_count.to_string());
                        ui.end_row();
                    });
                if !s.description.is_empty() {
                    ui.add_space(6.0);
                    ui.weak("説明");
                    ui.label(&s.description);
                }
                if !s.note.is_empty() {
                    ui.add_space(6.0);
                    ui.weak("備考");
                    ui.label(&s.note);
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("✏ 編集").clicked() {
                        edit_clicked = true;
                    }
                    if ui
                        .button("👆 使った +1")
                        .on_hover_text("使用回数を加算")
                        .clicked()
                    {
                        bump_clicked = true;
                    }
                });
            });
        if edit_clicked {
            self.open_edit();
        }
        if bump_clicked {
            if let (Some(db), Some(id)) = (&self.db, self.selected) {
                let _ = db.bump_use_count(id);
                self.reload();
            }
        }
    }

    fn central(&mut self, ctx: &egui::Context) {
        let rows = self.build_rows();
        self.visible_items = rows
            .iter()
            .filter_map(|r| match r {
                Row::Item(id) => Some(*id),
                _ => None,
            })
            .collect();
        let item_count = self.visible_items.len();
        let mut clicked: Option<i64> = None;
        let mut dbl: Option<i64> = None;
        let scroll_to = if self.scroll_to_selected {
            self.scroll_to_selected = false;
            rows.iter()
                .position(|r| matches!(r, Row::Item(id) if Some(*id) == self.selected))
        } else {
            None
        };
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(err) = &self.db_error {
                ui.colored_label(
                    Color32::RED,
                    format!("データベースを開けませんでした: {err}"),
                );
                ui.separator();
            }
            ui.horizontal(|ui| {
                ui.weak(format!("{item_count} 件表示"));
            });
            let mut tb = TableBuilder::new(ui)
                .striped(true)
                .sense(egui::Sense::click())
                .column(Column::initial(150.0).at_least(60.0).resizable(true))
                .column(Column::initial(140.0).at_least(70.0).resizable(true))
                .column(Column::remainder().at_least(100.0))
                .column(Column::initial(100.0).at_least(40.0).resizable(true))
                .column(Column::initial(75.0).at_least(40.0))
                .column(Column::initial(40.0).at_least(30.0));
            if let Some(i) = scroll_to {
                tb = tb.scroll_to_row(i, Some(egui::Align::Center));
            }
            tb.header(22.0, |mut h| {
                for t in ["ソフト", "ホットキー", "機能", "タグ", "取得元", "回数"] {
                    h.col(|ui| {
                        ui.strong(t);
                    });
                }
            })
            .body(|body| {
                body.rows(22.0, rows.len(), |mut tr| {
                    match &rows[tr.index()] {
                        Row::Header(t) => {
                            tr.col(|ui| {
                                ui.strong(t);
                            });
                            for _ in 0..5 {
                                tr.col(|_ui| {});
                            }
                        }
                        Row::Item(id) => {
                            let id = *id;
                            let Some(s) = self.shortcut(id) else { return };
                            tr.set_selected(self.selected == Some(id));
                            let dup = self
                                .dups
                                .get(&s.hotkey.dup_key())
                                .map(|v| (v.len(), v.iter().filter(|(sw, _)| *sw == s.software_id).count()))
                                .unwrap_or((0, 0));
                            tr.col(|ui| {
                                ui.horizontal(|ui| {
                                    match self.icons.get(s.software_id) {
                                        Some(tex) => {
                                            ui.image((tex.id(), egui::vec2(16.0, 16.0)));
                                        }
                                        None => {
                                            ui.label("📄");
                                        }
                                    }
                                    ui.label(self.software_name(s.software_id));
                                });
                            });
                            tr.col(|ui| {
                                let mut t = RichText::new(s.hotkey.text()).monospace();
                                if dup.0 > 1 {
                                    t = t
                                        .color(if dup.1 > 1 { DUP_SAME_SOFT } else { DUP_CROSS_SOFT })
                                        .strong();
                                }
                                ui.label(t);
                                if dup.0 > 1 {
                                    ui.weak(format!("×{}", dup.0));
                                }
                            });
                            tr.col(|ui| {
                                ui.label(&s.action);
                            });
                            tr.col(|ui| {
                                ui.label(&s.tags);
                            });
                            tr.col(|ui| {
                                ui.weak(short_source(&s.source)).on_hover_text(&s.source);
                            });
                            tr.col(|ui| {
                                ui.weak(s.use_count.to_string());
                            });
                            let resp = tr.response();
                            if resp.clicked() {
                                clicked = Some(id);
                            }
                            if resp.double_clicked() {
                                dbl = Some(id);
                            }
                        }
                    }
                });
            });
        });
        if let Some(id) = clicked {
            self.selected = Some(id);
        }
        if let Some(id) = dbl {
            self.selected = Some(id);
            self.open_edit();
        }
    }

    fn tester_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("tester").show(ctx, |ui| {
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                let label = ui
                    .selectable_label(self.tester_active, "⌨ キー入力待ち")
                    .on_hover_text(
                        "ON にしてキーを押すと、そのキーに割り当てられた機能を即検索します\n（Win キーは取得不可 / Esc で解除）",
                    );
                if label.clicked() {
                    self.tester_active = !self.tester_active;
                    if !self.tester_active {
                        self.tester_hotkey = None;
                    }
                }
                if self.tester_active {
                    let display = match &self.tester_hotkey {
                        Some(hk) => hk.text(),
                        None => {
                            let m = ctx.input(|i| i.modifiers);
                            let t = hotkey::mods_text(m);
                            if t.is_empty() {
                                "キーを押してください...".to_string()
                            } else {
                                format!("{t}+...")
                            }
                        }
                    };
                    ui.label(RichText::new(format!("[ {display} ]")).strong().monospace());
                    if let Some(hk) = &self.tester_hotkey {
                        let key = hk.dup_key();
                        let matches: Vec<String> = self
                            .shortcuts
                            .iter()
                            .filter(|s| s.hotkey.dup_key() == key)
                            .map(|s| format!("{}: {}", self.software_name(s.software_id), s.action))
                            .collect();
                        if matches.is_empty() {
                            ui.weak("一致なし");
                        } else {
                            ui.label(matches.join(" ／ "));
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some((msg, at)) = &self.status {
                        if at.elapsed().as_secs_f32() < 4.0 {
                            ui.weak(msg);
                        }
                    }
                });
            });
            ui.add_space(3.0);
        });
    }

    fn edit_window(&mut self, ctx: &egui::Context) {
        if self.edit.is_none() {
            return;
        }
        if self.installed.is_none() {
            // 新規ソフト登録の候補用に初回のみレジストリから取得
            self.installed = Some(installed::scan());
        }
        let installed_apps = self.installed.clone().unwrap_or_default();
        let sw_list: Vec<(i64, String)> = self
            .softwares
            .iter()
            .map(|w| (w.id, w.name.clone()))
            .collect();
        let save_kb = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter));
        let mut open = true;
        let mut save = false;
        let mut cancel = false;
        {
            let ed = self.edit.as_mut().unwrap();
            let title = if ed.id.is_some() { "ショートカット編集" } else { "新規登録" };
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    egui::Grid::new("edit_grid")
                        .num_columns(2)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("ソフト*");
                            ui.horizontal(|ui| {
                                if ed.new_software {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut ed.sw_name)
                                            .hint_text("ソフト名")
                                            .desired_width(170.0),
                                    );
                                    if !sw_list.is_empty() && ui.small_button("既存から選択").clicked() {
                                        ed.new_software = false;
                                    }
                                } else {
                                    let sel_name = ed
                                        .software_id
                                        .and_then(|id| {
                                            sw_list.iter().find(|(i, _)| *i == id).map(|(_, n)| n.clone())
                                        })
                                        .unwrap_or_else(|| "選択...".to_string());
                                    egui::ComboBox::from_id_salt("edit_sw")
                                        .selected_text(sel_name)
                                        .width(170.0)
                                        .show_ui(ui, |ui| {
                                            for (id, name) in &sw_list {
                                                ui.selectable_value(&mut ed.software_id, Some(*id), name);
                                            }
                                        });
                                    if ui.small_button("新規ソフト...").clicked() {
                                        ed.new_software = true;
                                    }
                                }
                            });
                            ui.end_row();
                            if ed.new_software {
                                ui.label("EXE名");
                                ui.add(
                                    egui::TextEdit::singleline(&mut ed.sw_exe)
                                        .hint_text("例: code.exe（任意）")
                                        .desired_width(240.0),
                                );
                                ui.end_row();
                                if !installed_apps.is_empty() {
                                    ui.label("");
                                    egui::ComboBox::from_id_salt("edit_installed")
                                        .selected_text("📦 インストール済みから選択")
                                        .width(240.0)
                                        .show_ui(ui, |ui| {
                                            for a in &installed_apps {
                                                let label = if a.exe.is_empty() {
                                                    a.name.clone()
                                                } else {
                                                    format!("{} ({})", a.name, a.exe)
                                                };
                                                let resp = ui.selectable_label(false, label);
                                                let resp = if a.path.is_empty() {
                                                    resp
                                                } else {
                                                    resp.on_hover_text(&a.path)
                                                };
                                                if resp.clicked() {
                                                    ed.sw_name = a.name.clone();
                                                    ed.sw_exe = a.exe.clone();
                                                    ed.sw_path = a.path.clone();
                                                }
                                            }
                                        });
                                    ui.end_row();
                                }
                            }
                            ui.label("機能名*");
                            ui.add(
                                egui::TextEdit::singleline(&mut ed.action)
                                    .hint_text("例: コマンドパレット")
                                    .desired_width(240.0),
                            );
                            ui.end_row();
                            ui.label("ホットキー*");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut ed.hotkey_text)
                                        .hint_text("例: Ctrl+Shift+P")
                                        .desired_width(150.0),
                                );
                                let cap = ui.selectable_label(
                                    ed.capturing,
                                    if ed.capturing { "キーを押してください..." } else { "⌨ キー取得" },
                                );
                                if cap.clicked() {
                                    ed.capturing = !ed.capturing;
                                }
                            });
                            ui.end_row();
                            ui.label("説明");
                            ui.add(
                                egui::TextEdit::singleline(&mut ed.description).desired_width(240.0),
                            );
                            ui.end_row();
                            ui.label("カテゴリ");
                            ui.add(egui::TextEdit::singleline(&mut ed.category).desired_width(240.0));
                            ui.end_row();
                            ui.label("タグ");
                            ui.add(
                                egui::TextEdit::singleline(&mut ed.tags)
                                    .hint_text("カンマ区切り")
                                    .desired_width(240.0),
                            );
                            ui.end_row();
                            ui.label("備考");
                            ui.add(
                                egui::TextEdit::multiline(&mut ed.note)
                                    .desired_rows(2)
                                    .desired_width(240.0),
                            );
                            ui.end_row();
                        });
                    // 正規化プレビュー
                    let parsed = Hotkey::parse(&ed.hotkey_text);
                    if !parsed.is_empty() && parsed.text() != ed.hotkey_text {
                        ui.weak(format!("正規化: {}", parsed.text()));
                    }
                    if !ed.error.is_empty() {
                        ui.colored_label(Color32::RED, &ed.error);
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("💾 保存 (Ctrl+Enter)").clicked() {
                            save = true;
                        }
                        if ui.button("キャンセル (Esc)").clicked() {
                            cancel = true;
                        }
                    });
                });
        }
        if save || save_kb {
            self.save_edit();
        } else if cancel || !open {
            self.edit = None;
        }
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.confirm_delete else { return };
        let name = self
            .shortcut(id)
            .map(|s| format!("「{} / {}」", self.software_name(s.software_id), s.action))
            .unwrap_or_default();
        let mut do_del = false;
        let mut cancel = false;
        egui::Window::new("削除の確認")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!("{name} を削除しますか？"));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("🗑 削除する").clicked() {
                        do_del = true;
                    }
                    if ui.button("キャンセル (Esc)").clicked() {
                        cancel = true;
                    }
                });
            });
        if do_del {
            self.delete_selected_confirmed(id);
        } else if cancel {
            self.confirm_delete = None;
        }
    }

    fn confirm_software_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.confirm_delete_software else { return };
        let name = self.software_name(id).to_string();
        let count = self.shortcuts.iter().filter(|s| s.software_id == id).count();
        let mut do_del = false;
        let mut cancel = false;
        egui::Window::new("ソフト削除の確認")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!(
                    "「{name}」とそのショートカット {count} 件をすべて削除しますか？"
                ));
                ui.weak("この操作は取り消せません");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("🗑 削除する").clicked() {
                        do_del = true;
                    }
                    if ui.button("キャンセル (Esc)").clicked() {
                        cancel = true;
                    }
                });
            });
        if do_del {
            self.delete_software_confirmed(id);
        } else if cancel {
            self.confirm_delete_software = None;
        }
    }

    // ------------------------------------------------------------ キーボード配列ビュー

    fn keyboard_window(&mut self, ctx: &egui::Context) {
        if !self.kbd_open {
            return;
        }
        let mut open = true;
        let mut toggle_mods: u8 = 0;
        let mut picked: Option<Hotkey> = None;
        egui::Window::new("キーボード配列ビュー")
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("修飾キーをクリックして組み合わせを選択:");
                    let combo = Hotkey {
                        mods: self.kbd_mods,
                        key: "□".to_string(),
                    }
                    .text();
                    ui.label(RichText::new(combo).monospace().strong());
                });
                ui.horizontal(|ui| {
                    ui.weak("色:");
                    ui.label(RichText::new("■").color(KBD_ASSIGNED));
                    ui.weak("割り当てあり");
                    ui.label(RichText::new("■").color(DUP_CROSS_SOFT));
                    ui.weak("複数ソフトで重複");
                    ui.label(RichText::new("■").color(DUP_SAME_SOFT));
                    ui.weak("同一ソフト内で競合");
                });
                ui.add_space(6.0);
                let unit = 34.0;
                for row in KBD_ROWS {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        for kd in *row {
                            let size = egui::vec2(unit * kd.w, 30.0);
                            if kd.mods != 0 {
                                let on = self.kbd_mods & kd.mods != 0;
                                if ui
                                    .add_sized(size, egui::SelectableLabel::new(on, kd.label))
                                    .clicked()
                                {
                                    toggle_mods |= kd.mods;
                                }
                                continue;
                            }
                            if kd.key.is_empty() {
                                ui.add_enabled(
                                    false,
                                    egui::Button::new(RichText::new(kd.label).size(10.0))
                                        .min_size(size),
                                );
                                continue;
                            }
                            let dk = (self.kbd_mods, kd.key.to_lowercase());
                            let hits: &[(i64, i64)] =
                                self.dups.get(&dk).map(|v| v.as_slice()).unwrap_or(&[]);
                            let count = hits.len();
                            let mut per: HashMap<i64, usize> = HashMap::new();
                            for (sw, _) in hits {
                                *per.entry(*sw).or_default() += 1;
                            }
                            let same = per.values().copied().max().unwrap_or(0);
                            let mut btn =
                                egui::Button::new(RichText::new(kd.label).size(10.0));
                            if count > 0 {
                                let fill = if same > 1 {
                                    DUP_SAME_SOFT
                                } else if count > 1 {
                                    DUP_CROSS_SOFT
                                } else {
                                    KBD_ASSIGNED
                                };
                                btn = btn.fill(fill);
                            }
                            let mut resp = ui.add_sized(size, btn);
                            if count > 0 {
                                resp = resp.on_hover_ui(|ui| {
                                    for (_, sid) in hits.iter().take(10) {
                                        if let Some(s) = self.shortcut(*sid) {
                                            ui.label(format!(
                                                "{}: {}",
                                                self.software_name(s.software_id),
                                                s.action
                                            ));
                                        }
                                    }
                                    if count > 10 {
                                        ui.weak(format!("ほか {} 件", count - 10));
                                    }
                                });
                            }
                            if resp.clicked() && count > 0 {
                                picked = Some(Hotkey {
                                    mods: self.kbd_mods,
                                    key: kd.key.to_string(),
                                });
                            }
                        }
                    });
                }
                ui.add_space(4.0);
                ui.weak("色付きキーをクリックすると、そのキー割り当てだけを一覧に表示します（テスター連動）");
            });
        if toggle_mods != 0 {
            self.kbd_mods ^= toggle_mods;
        }
        if let Some(hk) = picked {
            // テスターの完全一致検索に連動させる
            self.tester_active = true;
            self.tester_hotkey = Some(hk);
        }
        self.kbd_open = open;
    }

    fn import_window(&mut self, ctx: &egui::Context) {
        if self.import_preview.is_none() {
            return;
        }
        let mut register = false;
        let mut cancel = false;
        {
            let imp = self.import_preview.as_mut().unwrap();
            egui::Window::new("インポートプレビュー")
                .collapsible(false)
                .resizable(false)
                .default_width(520.0)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("登録先ソフト名:");
                        ui.add(
                            egui::TextEdit::singleline(&mut imp.software_name).desired_width(240.0),
                        );
                        ui.weak(&imp.source);
                    });
                    let sel = imp.items.iter().filter(|i| i.selected).count();
                    ui.horizontal(|ui| {
                        let skipped = if imp.skipped > 0 {
                            format!("（{} 件は解析対象外）", imp.skipped)
                        } else {
                            String::new()
                        };
                        ui.weak(format!("{} 件検出 / {} 件選択中{}", imp.items.len(), sel, skipped));
                        if ui.small_button("全選択").clicked() {
                            for it in &mut imp.items {
                                it.selected = true;
                            }
                        }
                        if ui.small_button("全解除").clicked() {
                            for it in &mut imp.items {
                                it.selected = false;
                            }
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        egui::Grid::new("import_grid")
                            .num_columns(4)
                            .spacing([10.0, 3.0])
                            .striped(true)
                            .show(ui, |ui| {
                                for it in &mut imp.items {
                                    ui.checkbox(&mut it.selected, "");
                                    ui.label(RichText::new(it.hotkey.text()).monospace());
                                    let resp = ui.label(&it.action);
                                    if !it.description.is_empty() {
                                        resp.on_hover_text(&it.description);
                                    }
                                    ui.weak(if it.note.is_empty() { &it.category } else { &it.note });
                                    ui.end_row();
                                }
                            });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(sel > 0, egui::Button::new(format!("📥 {sel} 件を登録")))
                            .clicked()
                        {
                            register = true;
                        }
                        if ui.button("キャンセル (Esc)").clicked() {
                            cancel = true;
                        }
                    });
                });
        }
        if register {
            self.register_import();
        } else if cancel {
            self.import_preview = None;
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut open = true;
        egui::Window::new("設定")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                let was_dark = self.settings.dark_mode;
                ui.checkbox(&mut self.settings.dark_mode, "ダークモード");
                if was_dark != self.settings.dark_mode {
                    ctx.set_visuals(if self.settings.dark_mode {
                        egui::Visuals::dark()
                    } else {
                        egui::Visuals::light()
                    });
                }
                ui.checkbox(&mut self.settings.show_filter, "フィルターペインを表示");
                ui.checkbox(&mut self.settings.show_detail, "詳細ペインを表示");
                ui.separator();
                ui.weak(format!("データ保存先: {}", exe_dir().display()));
                ui.weak("DB・設定は EXE と同じフォルダに保存されます（ポータブル）");
            });
        self.settings_open = open;
    }

    fn track_window(&mut self, ctx: &egui::Context) {
        let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
        if let Some(r) = outer {
            self.settings.win_x = Some(r.min.x);
            self.settings.win_y = Some(r.min.y);
        }
        if let Some(r) = inner {
            self.settings.win_w = r.width();
            self.settings.win_h = r.height();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.icons.ensure(ctx, &self.softwares);
        self.track_window(ctx);
        self.handle_keys(ctx);
        self.toolbar(ctx);
        self.tester_bar(ctx);
        if self.settings.show_filter {
            self.left_panel(ctx);
        }
        if self.settings.show_detail {
            self.detail_panel(ctx);
        }
        self.central(ctx);
        self.edit_window(ctx);
        self.confirm_window(ctx);
        self.confirm_software_window(ctx);
        self.keyboard_window(ctx);
        self.import_window(ctx);
        self.settings_window(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.settings.last_search = self.search.clone();
        self.settings.save();
    }
}
