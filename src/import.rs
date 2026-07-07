//! インポートプラグイン（開発順序9、v0.2 は AutoHotkey / PowerToys）。
//! 各プラグインは共通の Import を返し、UI のプレビューで取捨選択してから登録する。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::hotkey::{self, Hotkey};

pub struct ImportItem {
    pub action: String,
    pub hotkey: Hotkey,
    pub description: String,
    pub category: String,
    pub note: String,
    pub selected: bool,
}

pub struct Import {
    pub software_name: String,
    pub software_exe: String,
    pub source: String,
    pub items: Vec<ImportItem>,
    /// 解析対象外として読み飛ばした定義数（ホットストリング・2キー組み合わせ等）
    pub skipped: usize,
}

// ------------------------------------------------------------ AutoHotkey

pub fn ahk(path: &Path) -> Result<Import, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}');
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "スクリプト".to_string());
    let (items, skipped) = parse_ahk(text);
    Ok(Import {
        software_name: format!("AutoHotkey ({name})"),
        software_exe: "AutoHotkey.exe".to_string(),
        source: "設定ファイル (AutoHotkey)".to_string(),
        items,
        skipped,
    })
}

/// `.ahk` スクリプトからホットキー定義（`修飾+キー::`）を抽出する。
/// 機能名は「直前行コメント > 同一行の処理 > 次行の処理」の優先で採用。
fn parse_ahk(text: &str) -> (Vec<ImportItem>, usize) {
    let lines: Vec<&str> = text.lines().collect();
    let mut items: Vec<ImportItem> = Vec::new();
    let mut skipped = 0usize;
    let mut last_comment = String::new();
    let mut in_block_comment = false;
    for (i, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        if in_block_comment {
            if line.starts_with("*/") {
                in_block_comment = false;
            }
            continue;
        }
        if line.starts_with("/*") {
            in_block_comment = true;
            continue;
        }
        if line.is_empty() {
            last_comment.clear();
            continue;
        }
        if let Some(c) = line.strip_prefix(';') {
            last_comment = c.trim().to_string();
            continue;
        }
        let Some(pos) = line.find("::") else {
            last_comment.clear();
            continue;
        };
        // ホットストリング（::btw:: 形式）と 2 キー組み合わせ（a & b::）は対象外
        if line.starts_with(':') || line[..pos].contains('&') {
            skipped += 1;
            last_comment.clear();
            continue;
        }
        let left = line[..pos].trim();
        let (code, trailing) = strip_inline(&line[pos + 2..]);
        let Some(hk) = parse_ahk_keydef(left) else {
            skipped += 1;
            last_comment.clear();
            continue;
        };
        // 機能名の優先順: 直前行コメント > 行末コメント > 同一行の処理 > 次行の処理
        let (action, description) = if !last_comment.is_empty() {
            (last_comment.clone(), code)
        } else if !trailing.is_empty() {
            (trailing, code)
        } else if !code.is_empty() {
            (code, String::new())
        } else {
            (next_statement(&lines, i + 1), String::new())
        };
        let action = if action.is_empty() {
            format!("ホットキー {}", hk.text())
        } else {
            truncate(&action, 80)
        };
        items.push(ImportItem {
            action,
            hotkey: hk,
            description: truncate(&description, 120),
            category: String::new(),
            note: format!("{}行目", i + 1),
            selected: true,
        });
        last_comment.clear();
    }
    dedup_items(&mut items, &mut skipped);
    (items, skipped)
}

/// `^!t` のような修飾記号 + キー名を解析（# Win / ! Alt / ^ Ctrl / + Shift）
fn parse_ahk_keydef(s: &str) -> Option<Hotkey> {
    let mut mods = 0u8;
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        match c {
            '#' => mods |= hotkey::WIN,
            '!' => mods |= hotkey::ALT,
            '^' => mods |= hotkey::CTRL,
            '+' => mods |= hotkey::SHIFT,
            '<' | '>' | '*' | '~' | '$' => {} // 左右指定・オプション接頭辞は無視
            _ => break,
        }
        rest = &rest[c.len_utf8()..];
    }
    let key = rest.trim();
    let key = key
        .strip_suffix(" up")
        .or_else(|| key.strip_suffix(" Up"))
        .unwrap_or(key)
        .trim_end();
    if key.is_empty() || key.contains(' ') || key.contains('"') || key.chars().count() > 20 {
        return None;
    }
    Some(Hotkey {
        mods,
        key: hotkey::canonical_key(key),
    })
}

/// 処理部分と行末コメントに分離し、開きブレースを除去する
fn strip_inline(s: &str) -> (String, String) {
    let (code, comment) = match s.find(" ;") {
        Some(p) => (&s[..p], s[p + 2..].trim()),
        None => (s, ""),
    };
    let code = code.trim();
    let code = code.strip_suffix('{').map(str::trim_end).unwrap_or(code);
    (code.to_string(), comment.to_string())
}

/// ホットキー定義の次に来る最初の処理行（またはコメント）を機能名の代わりに使う
fn next_statement(lines: &[&str], from: usize) -> String {
    for l in lines.iter().skip(from).take(6) {
        let t = l.trim();
        if t.is_empty() || t == "{" {
            continue;
        }
        if let Some(c) = t.strip_prefix(';') {
            return c.trim().to_string();
        }
        if t == "}" || t.contains("::") {
            return String::new();
        }
        let (s, _) = strip_inline(t);
        if s.eq_ignore_ascii_case("return") {
            return String::new();
        }
        if !s.is_empty() {
            return s;
        }
    }
    String::new()
}

// ------------------------------------------------------------ PowerToys

pub fn powertoys_dir() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let dir = PathBuf::from(base).join(r"Microsoft\PowerToys");
    dir.is_dir().then_some(dir)
}

/// PowerToys の設定フォルダを走査し、各モジュールのホットキー定義と
/// Keyboard Manager のショートカットリマップを収集する。
pub fn powertoys() -> Result<Import, String> {
    let dir = powertoys_dir().ok_or("PowerToys の設定フォルダが見つかりません")?;
    let mut items: Vec<ImportItem> = Vec::new();
    let mut skipped = 0usize;
    let mut dirs = vec![dir.clone()];
    if let Ok(rd) = std::fs::read_dir(&dir) {
        dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
    }
    for d in &dirs {
        let Ok(text) = std::fs::read_to_string(d.join("settings.json")) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let module = d
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let module = if module.eq_ignore_ascii_case("PowerToys") {
            "全般".to_string()
        } else {
            module
        };
        scan_json_hotkeys(&v, "", &module, &mut items);
    }
    kbm_remaps(&dir, &mut items, &mut skipped);
    dedup_items(&mut items, &mut skipped);
    items.sort_by(|a, b| a.category.cmp(&b.category).then(a.action.cmp(&b.action)));
    Ok(Import {
        software_name: "PowerToys".to_string(),
        software_exe: "PowerToys.exe".to_string(),
        source: "設定ファイル (PowerToys)".to_string(),
        items,
        skipped,
    })
}

/// JSON を再帰的に走査し、`{win,ctrl,alt,shift,code}` 形式のホットキーオブジェクトを拾う
fn scan_json_hotkeys(v: &Value, label: &str, module: &str, out: &mut Vec<ImportItem>) {
    match v {
        Value::Object(map) => {
            if let Some(hk) = hotkey_from_obj(map) {
                let name = label.replace(['_', '-'], " ").trim().to_string();
                out.push(ImportItem {
                    action: if name.is_empty() { module.to_string() } else { name },
                    hotkey: hk,
                    description: String::new(),
                    category: module.to_string(),
                    note: String::new(),
                    selected: true,
                });
                return;
            }
            for (k, child) in map {
                // "value"/"properties" は中継ノードなので親のプロパティ名を引き継ぐ
                let next = if k == "value" || k == "properties" { label } else { k };
                scan_json_hotkeys(child, next, module, out);
            }
        }
        Value::Array(arr) => {
            for c in arr {
                scan_json_hotkeys(c, label, module, out);
            }
        }
        _ => {}
    }
}

fn hotkey_from_obj(o: &serde_json::Map<String, Value>) -> Option<Hotkey> {
    let code = o.get("code")?.as_u64()?;
    // 修飾キーの bool を最低 1 つ持つオブジェクトのみホットキー定義とみなす
    if !["win", "ctrl", "alt", "shift"]
        .iter()
        .any(|k| o.get(*k).map(|v| v.is_boolean()).unwrap_or(false))
    {
        return None;
    }
    let flag = |k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(false);
    let mut mods = 0u8;
    if flag("ctrl") {
        mods |= hotkey::CTRL;
    }
    if flag("shift") {
        mods |= hotkey::SHIFT;
    }
    if flag("alt") {
        mods |= hotkey::ALT;
    }
    if flag("win") {
        mods |= hotkey::WIN;
    }
    let key = vk_name(code as u32)?;
    Some(Hotkey { mods, key })
}

/// Keyboard Manager のショートカットリマップ（default.json 等）を取り込む
fn kbm_remaps(base: &Path, out: &mut Vec<ImportItem>, skipped: &mut usize) {
    let km = base.join("Keyboard Manager");
    let cfg = std::fs::read_to_string(km.join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            v.pointer("/properties/activeConfiguration/value")
                .and_then(Value::as_str)
                .map(String::from)
        })
        .unwrap_or_else(|| "default".to_string());
    let Ok(text) = std::fs::read_to_string(km.join(format!("{cfg}.json"))) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    for scope in ["global", "appSpecific"] {
        let Some(arr) = v
            .pointer(&format!("/remapShortcuts/{scope}"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for e in arr {
            let Some(orig) = e.get("originalKeys").and_then(Value::as_str) else {
                continue;
            };
            let Some(hk) = hotkey_from_vk_list(orig) else {
                *skipped += 1;
                continue;
            };
            let target = remap_target(e);
            let app = e.get("targetApp").and_then(Value::as_str).unwrap_or("");
            out.push(ImportItem {
                action: if target.is_empty() {
                    "キーリマップ".to_string()
                } else {
                    format!("リマップ → {target}")
                },
                hotkey: hk,
                description: String::new(),
                category: "Keyboard Manager".to_string(),
                note: if app.is_empty() {
                    String::new()
                } else {
                    format!("対象アプリ: {app}")
                },
                selected: true,
            });
        }
    }
    // 単キーのリマップ (remapKeys) はホットキーではないので対象外
}

/// リマップ先（キー・プログラム起動・URI・テキスト入力）の表示文字列
fn remap_target(e: &Value) -> String {
    for k in ["newRemapKeys", "targetShortcut", "newRemapString"] {
        if let Some(t) = e.get(k).and_then(Value::as_str) {
            if let Some(h) = hotkey_from_vk_list(t) {
                return h.text();
            }
            return t.to_string();
        }
    }
    if let Some(p) = e.get("runProgramFilePath").and_then(Value::as_str) {
        if !p.is_empty() {
            return format!("プログラム起動: {p}");
        }
    }
    if let Some(u) = e.get("openUri").and_then(Value::as_str) {
        if !u.is_empty() {
            return format!("URI を開く: {u}");
        }
    }
    String::new()
}

/// `"17;83"` のような仮想キーコード列（セミコロン区切り）をホットキーに変換
fn hotkey_from_vk_list(s: &str) -> Option<Hotkey> {
    let mut mods = 0u8;
    let mut key = String::new();
    for part in s.split(';') {
        let code: u32 = part.trim().parse().ok()?;
        match code {
            16 | 160 | 161 => mods |= hotkey::SHIFT,
            17 | 162 | 163 => mods |= hotkey::CTRL,
            18 | 164 | 165 => mods |= hotkey::ALT,
            91 | 92 => mods |= hotkey::WIN,
            _ => {
                if !key.is_empty() {
                    return None; // 非修飾キー 2 つ以上（コード入力等）は対象外
                }
                key = vk_name(code)?;
            }
        }
    }
    if key.is_empty() && mods == 0 {
        return None;
    }
    Some(Hotkey { mods, key })
}

/// Windows 仮想キーコード → 正規化キー名
fn vk_name(code: u32) -> Option<String> {
    let s = match code {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x13 => "Pause",
        0x14 => "CapsLock",
        0x1B => "Esc",
        0x20 => "Space",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2C => "PrintScreen",
        0x2D => "Insert",
        0x2E => "Delete",
        0x30..=0x39 => return Some(((b'0' + (code - 0x30) as u8) as char).to_string()),
        0x41..=0x5A => return Some(((code as u8) as char).to_string()),
        0x5D => "Menu",
        0x60..=0x69 => return Some(format!("Numpad{}", code - 0x60)),
        0x6A => "NumpadMult",
        0x6B => "NumpadAdd",
        0x6D => "NumpadSub",
        0x6E => "NumpadDot",
        0x6F => "NumpadDiv",
        0x70..=0x87 => return Some(format!("F{}", code - 0x6F)),
        0x90 => "NumLock",
        0x91 => "ScrollLock",
        0xBA => ";",
        0xBB => "=",
        0xBC => ",",
        0xBD => "-",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "`",
        0xDB => "[",
        0xDC => "\\",
        0xDD => "]",
        0xDE => "'",
        _ => return None,
    };
    Some(s.to_string())
}

// ------------------------------------------------------------ VS Code

/// 同梱テンプレート（公式チートシート準拠の Windows 用デフォルトキーバインド）
const VSCODE_TEMPLATE: &str = include_str!("../templates/vscode_win.tsv");

pub fn vscode_user_file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    let p = PathBuf::from(base).join(r"Code\User\keybindings.json");
    p.is_file().then_some(p)
}

/// VS Code のデフォルトキーバインド（同梱テンプレート）に、ユーザーの
/// keybindings.json（JSONC）による追加・削除（`-command`）を上書きして取り込む。
/// チョード（Ctrl+K Ctrl+S 等の2段階キー）は表現できないため対象外。
pub fn vscode() -> Result<Import, String> {
    let (mut rows, mut skipped) = vscode_template_rows();
    let mut has_user = false;
    if let Some(path) = vscode_user_file() {
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        if let Ok(Value::Array(entries)) = serde_json::from_str::<Value>(&strip_jsonc(&text)) {
            apply_vscode_user(&entries, &mut rows, &mut skipped);
            has_user = true;
        }
    }
    let mut items: Vec<ImportItem> = rows.into_iter().map(|(_, it)| it).collect();
    dedup_items(&mut items, &mut skipped);
    Ok(Import {
        software_name: "VS Code".to_string(),
        software_exe: "Code.exe".to_string(),
        source: if has_user {
            "デフォルト＋ユーザー設定 (VS Code)".to_string()
        } else {
            "デフォルト定義 (VS Code)".to_string()
        },
        items,
        skipped,
    })
}

fn vscode_template_rows() -> (Vec<(String, ImportItem)>, usize) {
    template_rows(VSCODE_TEMPLATE)
}

/// テンプレート TSV（キー\tコマンドID\t機能名\tカテゴリ\t説明）を (コマンドID, 項目) の列に展開する
fn template_rows(tsv: &str) -> (Vec<(String, ImportItem)>, usize) {
    let mut rows = Vec::new();
    let mut skipped = 0usize;
    for line in tsv.lines() {
        let line = line.trim_start_matches('\u{feff}');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 4 {
            // 列不足はテンプレの構文エラー。将来のレグレッションを検出するため skipped で数える
            skipped += 1;
            continue;
        }
        let Some(hk) = parse_vscode_key(f[0]) else {
            skipped += 1;
            continue;
        };
        rows.push((
            f[1].to_string(),
            ImportItem {
                action: f[2].to_string(),
                hotkey: hk,
                description: f.get(4).copied().unwrap_or("").to_string(),
                category: f[3].to_string(),
                note: String::new(),
                selected: true,
            },
        ));
    }
    (rows, skipped)
}

/// keybindings.json のエントリ列をテンプレートへ反映する。
/// `-command` はデフォルト定義の削除、それ以外は追加（名前はテンプレートから引き継ぐ）。
fn apply_vscode_user(
    entries: &[Value],
    rows: &mut Vec<(String, ImportItem)>,
    skipped: &mut usize,
) {
    for e in entries {
        let (Some(key), Some(cmd)) = (
            e.get("key").and_then(Value::as_str),
            e.get("command").and_then(Value::as_str),
        ) else {
            continue;
        };
        if let Some(removed) = cmd.strip_prefix('-') {
            if let Some(hk) = parse_vscode_key(key) {
                rows.retain(|(c, it)| !(c == removed && it.hotkey.dup_key() == hk.dup_key()));
            }
            continue;
        }
        let Some(hk) = parse_vscode_key(key) else {
            *skipped += 1;
            continue;
        };
        let (action, category, description) = rows
            .iter()
            .find(|(c, _)| c == cmd)
            .map(|(_, it)| (it.action.clone(), it.category.clone(), it.description.clone()))
            .unwrap_or_else(|| (cmd.to_string(), "ユーザー定義".to_string(), String::new()));
        let when = e.get("when").and_then(Value::as_str).unwrap_or("");
        rows.push((
            cmd.to_string(),
            ImportItem {
                action,
                hotkey: hk,
                description,
                category,
                note: if when.is_empty() {
                    "ユーザー設定".to_string()
                } else {
                    format!("ユーザー設定 when: {}", truncate(when, 40))
                },
                selected: true,
            },
        ));
    }
}

/// VS Code の "ctrl+shift+p" 形式のキー定義を解析する。
/// スペースを含むチョード（2段階キー）は None。
fn parse_vscode_key(s: &str) -> Option<Hotkey> {
    let s = s.trim();
    if s.is_empty() || s.contains(' ') {
        return None;
    }
    let parts: Vec<&str> = s.split('+').collect();
    let mut mods = 0u8;
    for p in &parts[..parts.len() - 1] {
        match p.to_lowercase().as_str() {
            "ctrl" => mods |= hotkey::CTRL,
            "shift" => mods |= hotkey::SHIFT,
            "alt" => mods |= hotkey::ALT,
            "win" | "meta" | "cmd" => mods |= hotkey::WIN,
            _ => return None,
        }
    }
    let last = parts[parts.len() - 1];
    let key = if last.is_empty() {
        // "ctrl+=" は ["ctrl", "="] になるためここへは来ないが、素の "+" キー対策
        "+".to_string()
    } else {
        vscode_key_name(&last.to_lowercase())
    };
    if key.is_empty() {
        return None;
    }
    Some(Hotkey { mods, key })
}

/// VS Code 固有のキー名を正規化キー名へ変換する
fn vscode_key_name(k: &str) -> String {
    let fixed = match k {
        "numpad_multiply" => "NumpadMult",
        "numpad_add" => "NumpadAdd",
        "numpad_subtract" => "NumpadSub",
        "numpad_decimal" => "NumpadDot",
        "numpad_divide" => "NumpadDiv",
        "pausebreak" => "Pause",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_string();
    }
    if let Some(d) = k.strip_prefix("numpad").and_then(|x| x.parse::<u8>().ok()) {
        if d <= 9 {
            return format!("Numpad{d}");
        }
    }
    hotkey::canonical_key(k)
}

// ------------------------------------------------------------ 定番ソフトの同梱テンプレート

/// 同梱テンプレート1件分（インポートメニューの「定番ソフト」サブメニューに並ぶ）
pub struct Builtin {
    /// ソフト名（メニュー表示・登録先ソフト名）
    pub name: &'static str,
    pub exe: &'static str,
    tsv: &'static str,
}

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        name: "Windows",
        exe: "explorer.exe",
        tsv: include_str!("../templates/windows.tsv"),
    },
    Builtin {
        name: "Excel",
        exe: "EXCEL.EXE",
        tsv: include_str!("../templates/excel.tsv"),
    },
    Builtin {
        name: "Word",
        exe: "WINWORD.EXE",
        tsv: include_str!("../templates/word.tsv"),
    },
    Builtin {
        name: "PowerPoint",
        exe: "POWERPNT.EXE",
        tsv: include_str!("../templates/powerpoint.tsv"),
    },
    Builtin {
        name: "Outlook",
        exe: "OUTLOOK.EXE",
        tsv: include_str!("../templates/outlook.tsv"),
    },
    Builtin {
        name: "Google Chrome",
        exe: "chrome.exe",
        tsv: include_str!("../templates/chrome.tsv"),
    },
    Builtin {
        name: "Microsoft Edge",
        exe: "msedge.exe",
        tsv: include_str!("../templates/edge.tsv"),
    },
    Builtin {
        name: "Firefox",
        exe: "firefox.exe",
        tsv: include_str!("../templates/firefox.tsv"),
    },
    Builtin {
        name: "Adobe Acrobat",
        exe: "Acrobat.exe",
        tsv: include_str!("../templates/acrobat.tsv"),
    },
    Builtin {
        name: "Microsoft Teams",
        exe: "ms-teams.exe",
        tsv: include_str!("../templates/teams.tsv"),
    },
];

/// 同梱テンプレートを取り込む（ユーザー設定の上書きなし）
pub fn builtin(idx: usize) -> Result<Import, String> {
    let b = BUILTINS.get(idx).ok_or("不明なテンプレートです")?;
    let (rows, mut skipped) = template_rows(b.tsv);
    let mut items: Vec<ImportItem> = rows.into_iter().map(|(_, it)| it).collect();
    dedup_items(&mut items, &mut skipped);
    Ok(Import {
        software_name: b.name.to_string(),
        software_exe: b.exe.to_string(),
        source: format!("デフォルト定義 ({})", b.name),
        items,
        skipped,
    })
}

// ------------------------------------------------------------ Visual Studio

const VSTUDIO_TEMPLATE: &str = include_str!("../templates/visualstudio_win.tsv");

/// Visual Studio のデフォルトキーバインド（同梱テンプレートのみ）。
/// ユーザー変更分は .vssettings の手動エクスポートでしか取得できないため対象外。
pub fn visualstudio() -> Result<Import, String> {
    let (rows, mut skipped) = template_rows(VSTUDIO_TEMPLATE);
    let mut items: Vec<ImportItem> = rows.into_iter().map(|(_, it)| it).collect();
    dedup_items(&mut items, &mut skipped);
    Ok(Import {
        software_name: "Visual Studio".to_string(),
        software_exe: "devenv.exe".to_string(),
        source: "デフォルト定義 (Visual Studio)".to_string(),
        items,
        skipped,
    })
}

// ------------------------------------------------------------ JetBrains

const JETBRAINS_TEMPLATE: &str = include_str!("../templates/jetbrains_win.tsv");

/// %APPDATA%\JetBrains\<製品>\keymaps\*.xml のうち最も新しいものを返す
pub fn jetbrains_keymap_file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    let root = PathBuf::from(base).join("JetBrains");
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
    for prod in std::fs::read_dir(&root).ok()?.flatten() {
        let Ok(rd) = std::fs::read_dir(prod.path().join("keymaps")) else {
            continue;
        };
        for f in rd.flatten() {
            let p = f.path();
            if !p
                .extension()
                .map(|e| e.eq_ignore_ascii_case("xml"))
                .unwrap_or(false)
            {
                continue;
            }
            let t = f
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            if newest.as_ref().map(|(bt, _)| t > *bt).unwrap_or(true) {
                newest = Some((t, p));
            }
        }
    }
    newest.map(|(_, p)| p)
}

/// JetBrains IDE のデフォルトキーマップ（同梱テンプレート）に、ユーザーの
/// カスタムキーマップ XML（デフォルトとの差分）を上書きして取り込む。
pub fn jetbrains() -> Result<Import, String> {
    let (mut rows, mut skipped) = template_rows(JETBRAINS_TEMPLATE);
    let mut name = "JetBrains IDE".to_string();
    let mut exe = "idea64.exe".to_string();
    let mut has_user = false;
    if let Some(path) = jetbrains_keymap_file() {
        if let Ok(text) = std::fs::read_to_string(&path) {
            apply_jetbrains_keymap(&text, &mut rows, &mut skipped);
            has_user = true;
        }
        // keymaps の親フォルダ名（例: IntelliJIdea2024.1）から製品名を推定
        if let Some(prod) = path
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
        {
            let (n, e) = jetbrains_product(&prod.to_string_lossy());
            name = n;
            exe = e;
        }
    }
    let mut items: Vec<ImportItem> = rows.into_iter().map(|(_, it)| it).collect();
    dedup_items(&mut items, &mut skipped);
    Ok(Import {
        software_name: name,
        software_exe: exe,
        source: if has_user {
            "デフォルト＋ユーザー設定 (JetBrains)".to_string()
        } else {
            "デフォルト定義 (JetBrains)".to_string()
        },
        items,
        skipped,
    })
}

/// 設定フォルダ名から製品名と EXE 名を推定する
fn jetbrains_product(dir: &str) -> (String, String) {
    const MAP: &[(&str, &str, &str)] = &[
        ("IntelliJIdea", "IntelliJ IDEA", "idea64.exe"),
        ("IdeaIC", "IntelliJ IDEA CE", "idea64.exe"),
        ("PyCharm", "PyCharm", "pycharm64.exe"),
        ("WebStorm", "WebStorm", "webstorm64.exe"),
        ("PhpStorm", "PhpStorm", "phpstorm64.exe"),
        ("Rider", "Rider", "rider64.exe"),
        ("CLion", "CLion", "clion64.exe"),
        ("GoLand", "GoLand", "goland64.exe"),
        ("RubyMine", "RubyMine", "rubymine64.exe"),
        ("DataGrip", "DataGrip", "datagrip64.exe"),
    ];
    for (pre, n, e) in MAP {
        if dir.starts_with(pre) {
            return (n.to_string(), e.to_string());
        }
    }
    ("JetBrains IDE".to_string(), "idea64.exe".to_string())
}

/// カスタムキーマップ XML を反映する。<action id="..."> ブロックは
/// そのアクションの割り当てを丸ごと置き換える（空なら削除）。
fn apply_jetbrains_keymap(xml: &str, rows: &mut Vec<(String, ImportItem)>, skipped: &mut usize) {
    for chunk in xml.split("<action").skip(1) {
        // 先頭タグ部分から id 属性を取る
        let head = &chunk[..chunk.find('>').unwrap_or(chunk.len())];
        let Some(id) = attr_value(head, "id") else {
            continue;
        };
        // 置き換え元の名前・カテゴリを引き継ぐ
        let inherit = rows
            .iter()
            .find(|(c, _)| c == &id)
            .map(|(_, it)| (it.action.clone(), it.category.clone(), it.description.clone()));
        rows.retain(|(c, _)| c != &id);
        for ks in chunk.split("<keyboard-shortcut").skip(1) {
            let tag = &ks[..ks.find('>').unwrap_or(ks.len())];
            let Some(first) = attr_value(tag, "first-keystroke") else {
                continue;
            };
            if attr_value(tag, "second-keystroke").is_some() {
                *skipped += 1; // チョードは対象外
                continue;
            }
            let Some(hk) = parse_jetbrains_keystroke(&first) else {
                *skipped += 1;
                continue;
            };
            let (action, category, description) = inherit
                .clone()
                .unwrap_or_else(|| (id.clone(), "ユーザー定義".to_string(), String::new()));
            rows.push((
                id.clone(),
                ImportItem {
                    action,
                    hotkey: hk,
                    description,
                    category,
                    note: "ユーザー設定".to_string(),
                    selected: true,
                },
            ));
        }
    }
}

/// `name="value"` 形式の属性値を取り出す（簡易 XML パース）
fn attr_value(s: &str, name: &str) -> Option<String> {
    let pat = format!("{name}=\"");
    let start = s.find(&pat)? + pat.len();
    let end = s[start..].find('"')? + start;
    Some(s[start..end].to_string())
}

/// `"ctrl shift A"` 形式のキーストロークを解析する
fn parse_jetbrains_keystroke(s: &str) -> Option<Hotkey> {
    let mut mods = 0u8;
    let mut key = String::new();
    for tok in s.split_whitespace() {
        match tok.to_lowercase().as_str() {
            "ctrl" | "control" => mods |= hotkey::CTRL,
            "shift" => mods |= hotkey::SHIFT,
            "alt" | "altgraph" => mods |= hotkey::ALT,
            "meta" => mods |= hotkey::WIN,
            k => {
                if !key.is_empty() {
                    return None;
                }
                key = jetbrains_key_name(k)?;
            }
        }
    }
    if key.is_empty() {
        return None;
    }
    Some(Hotkey { mods, key })
}

/// JetBrains キーマップのキー名（Java KeyEvent 由来）を正規化キー名へ変換する
fn jetbrains_key_name(k: &str) -> Option<String> {
    let fixed = match k {
        "back_space" => "Backspace",
        "back_quote" => "`",
        "open_bracket" => "[",
        "close_bracket" => "]",
        "semicolon" => ";",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "back_slash" => "\\",
        "minus" => "-",
        "equals" => "=",
        "quote" => "'",
        "add" => "NumpadAdd",
        "subtract" => "NumpadSub",
        "multiply" => "NumpadMult",
        "divide" => "NumpadDiv",
        "decimal" => "NumpadDot",
        "page_up" => "PageUp",
        "page_down" => "PageDown",
        "escape" => "Esc",
        "caps_lock" => "CapsLock",
        "context_menu" => "Menu",
        "print_screen" => "PrintScreen",
        _ => "",
    };
    if !fixed.is_empty() {
        return Some(fixed.to_string());
    }
    if let Some(d) = k.strip_prefix("numpad").and_then(|x| x.parse::<u8>().ok()) {
        if d <= 9 {
            return Some(format!("Numpad{d}"));
        }
    }
    let c = hotkey::canonical_key(k);
    if c.is_empty() || c.chars().count() > 20 {
        None
    } else {
        Some(c)
    }
}

/// JSONC（コメント・末尾カンマ付き JSON）を素の JSON に変換する。
/// コメント除去 → 末尾カンマ除去の2パス（コメントを挟んだ末尾カンマに対応するため）。
fn strip_jsonc(text: &str) -> String {
    let b: Vec<char> = text.chars().collect();
    let mut pass1 = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str {
            pass1.push(c);
            if c == '\\' && i + 1 < b.len() {
                pass1.push(b[i + 1]);
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                pass1.push(c);
                i += 1;
            }
            '/' if i + 1 < b.len() && b[i + 1] == '/' => {
                while i < b.len() && b[i] != '\n' {
                    i += 1;
                }
            }
            '/' if i + 1 < b.len() && b[i + 1] == '*' => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                    i += 1;
                }
                i = (i + 2).min(b.len());
            }
            _ => {
                pass1.push(c);
                i += 1;
            }
        }
    }
    let b: Vec<char> = pass1.chars().collect();
    let mut out = String::with_capacity(pass1.len());
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str {
            out.push(c);
            if c == '\\' && i + 1 < b.len() {
                out.push(b[i + 1]);
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
        } else if c == ',' {
            // 末尾カンマ: 次の非空白が ] か } なら捨てる
            let mut j = i + 1;
            while j < b.len() && b[j].is_whitespace() {
                j += 1;
            }
            if j < b.len() && (b[j] == ']' || b[j] == '}') {
                i += 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

// ------------------------------------------------------------ 共通

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect::<String>() + "…"
    }
}

/// 同一（機能名, キー）の重複を除去し、除去数を skipped に加算
fn dedup_items(items: &mut Vec<ImportItem>, skipped: &mut usize) {
    let mut seen: HashSet<(String, (u8, String))> = HashSet::new();
    let before = items.len();
    items.retain(|it| seen.insert((it.action.clone(), it.hotkey.dup_key())));
    *skipped += before - items.len();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ahk_basic() {
        let src = "\
; 定型文を挿入
^!t::SendText \"よろしく\"

#s::Run notepad.exe  ; メモ帳

F3 & F4::MsgBox
::btw::by the way

XButton1::
{
    Send \"{Volume_Up}\"
}
";
        let (items, skipped) = parse_ahk(src);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].action, "定型文を挿入");
        assert_eq!(items[0].hotkey.text(), "Ctrl+Alt+T");
        assert_eq!(items[0].description, "SendText \"よろしく\"");
        assert_eq!(items[1].hotkey.text(), "Win+S");
        assert_eq!(items[1].action, "メモ帳");
        assert_eq!(items[1].description, "Run notepad.exe");
        assert_eq!(items[2].hotkey.text(), "XButton1");
        assert_eq!(items[2].action, "Send \"{Volume_Up}\"");
        assert_eq!(skipped, 2);
    }

    #[test]
    fn ahk_sample_file() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("sample").join("demo.ahk");
        let imp = ahk(&p).unwrap();
        assert_eq!(imp.items.len(), 5);
        assert_eq!(imp.skipped, 2);
        assert_eq!(imp.items[2].action, "日付を入力");
        assert_eq!(imp.items[2].hotkey.text(), "Ctrl+Alt+D");
    }

    #[test]
    fn powertoys_hotkey_object() {
        let v: Value = serde_json::from_str(
            r#"{"properties":{"ActivationShortcut":{"value":{"win":true,"ctrl":false,"alt":false,"shift":true,"code":67}}}}"#,
        )
        .unwrap();
        let mut out = Vec::new();
        scan_json_hotkeys(&v, "", "ColorPicker", &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].hotkey.text(), "Shift+Win+C");
        assert_eq!(out[0].action, "ActivationShortcut");
        assert_eq!(out[0].category, "ColorPicker");
    }

    #[test]
    fn vscode_keys() {
        assert_eq!(parse_vscode_key("ctrl+shift+p").unwrap().text(), "Ctrl+Shift+P");
        assert_eq!(parse_vscode_key("ctrl+=").unwrap().text(), "Ctrl+=");
        assert_eq!(parse_vscode_key("ctrl+`").unwrap().text(), "Ctrl+`");
        assert_eq!(parse_vscode_key("f11").unwrap().text(), "F11");
        assert_eq!(parse_vscode_key("shift+alt+0").unwrap().text(), "Shift+Alt+0");
        assert_eq!(parse_vscode_key("ctrl+numpad_add").unwrap().text(), "Ctrl+NumpadAdd");
        // チョード（2段階キー）は対象外
        assert!(parse_vscode_key("ctrl+k ctrl+s").is_none());
        assert!(parse_vscode_key("xyz+a").is_none());
    }

    #[test]
    fn vscode_template_all_parse() {
        // テンプレートは全行が解析可能であること
        let (rows, skipped) = vscode_template_rows();
        assert_eq!(skipped, 0);
        assert!(rows.len() >= 90, "rows={}", rows.len());
        let cp = rows
            .iter()
            .find(|(c, _)| c == "workbench.action.showCommands")
            .unwrap();
        assert_eq!(cp.1.action, "コマンドパレットを表示");
        assert_eq!(cp.1.hotkey.text(), "Ctrl+Shift+P");
    }

    #[test]
    fn vscode_user_overlay() {
        let jsonc = r#"
// ユーザー設定のコメント
[
    { "key": "ctrl+shift+p", "command": "-workbench.action.showCommands" },
    { "key": "ctrl+alt+n", "command": "workbench.action.files.newUntitledFile" },
    { "key": "ctrl+k ctrl+q", "command": "some.chord.command", }, /* 末尾カンマ+チョード */
]
"#;
        let v: Value = serde_json::from_str(&strip_jsonc(jsonc)).unwrap();
        let entries = v.as_array().unwrap();
        let (mut rows, mut skipped) = vscode_template_rows();
        apply_vscode_user(entries, &mut rows, &mut skipped);
        // Ctrl+Shift+P の割り当ては削除されるが F1 の同コマンドは残る
        let cps: Vec<_> = rows
            .iter()
            .filter(|(c, _)| c == "workbench.action.showCommands")
            .collect();
        assert_eq!(cps.len(), 1);
        assert_eq!(cps[0].1.hotkey.text(), "F1");
        // 追加分はテンプレートから機能名を引き継ぐ
        let added = rows
            .iter()
            .find(|(_, it)| it.hotkey.text() == "Ctrl+Alt+N")
            .unwrap();
        assert_eq!(added.1.action, "新規ファイル");
        assert_eq!(added.1.note, "ユーザー設定");
        // チョードの追加は解析対象外としてカウント
        assert_eq!(skipped, 1);
    }

    #[test]
    fn builtin_templates_all_parse() {
        for (i, b) in BUILTINS.iter().enumerate() {
            let imp = builtin(i).unwrap();
            assert_eq!(imp.skipped, 0, "{} に解析できない行がある", b.name);
            assert!(imp.items.len() >= 15, "{} items={}", b.name, imp.items.len());
            assert_eq!(imp.software_name, b.name);
        }
        // 代表値の確認
        let win = builtin(0).unwrap();
        let snip = win
            .items
            .iter()
            .find(|it| it.action == "範囲を指定してスクリーンショット")
            .unwrap();
        assert_eq!(snip.hotkey.text(), "Shift+Win+S");
    }

    #[test]
    fn vs_jetbrains_templates_all_parse() {
        let (rows, skipped) = template_rows(VSTUDIO_TEMPLATE);
        assert_eq!(skipped, 0);
        assert!(rows.len() >= 60, "vs rows={}", rows.len());
        let (rows, skipped) = template_rows(JETBRAINS_TEMPLATE);
        assert_eq!(skipped, 0);
        assert!(rows.len() >= 100, "jb rows={}", rows.len());
        let rn = rows.iter().find(|(c, _)| c == "RenameElement").unwrap();
        assert_eq!(rn.1.hotkey.text(), "Shift+F6");
    }

    #[test]
    fn jetbrains_keystrokes() {
        assert_eq!(
            parse_jetbrains_keystroke("ctrl shift A").unwrap().text(),
            "Ctrl+Shift+A"
        );
        assert_eq!(
            parse_jetbrains_keystroke("alt F7").unwrap().text(),
            "Alt+F7"
        );
        assert_eq!(
            parse_jetbrains_keystroke("ctrl BACK_QUOTE").unwrap().text(),
            "Ctrl+`"
        );
        assert_eq!(
            parse_jetbrains_keystroke("ctrl add").unwrap().text(),
            "Ctrl+NumpadAdd"
        );
        assert!(parse_jetbrains_keystroke("").is_none());
    }

    #[test]
    fn jetbrains_keymap_overlay() {
        let xml = r#"<?xml version="1.0"?>
<keymap version="1" name="Windows copy" parent="$default">
  <action id="RenameElement">
    <keyboard-shortcut first-keystroke="ctrl alt R" />
  </action>
  <action id="Find" />
  <action id="my.custom.Action">
    <keyboard-shortcut first-keystroke="ctrl alt K" second-keystroke="ctrl S" />
    <keyboard-shortcut first-keystroke="ctrl F2" />
  </action>
</keymap>
"#;
        let (mut rows, mut skipped) = template_rows(JETBRAINS_TEMPLATE);
        let before_skip = skipped;
        apply_jetbrains_keymap(xml, &mut rows, &mut skipped);
        // Rename は Ctrl+Alt+R に置き換わり、名前はテンプレートから引き継ぐ
        let rn: Vec<_> = rows.iter().filter(|(c, _)| c == "RenameElement").collect();
        assert_eq!(rn.len(), 1);
        assert_eq!(rn[0].1.hotkey.text(), "Ctrl+Alt+R");
        assert_eq!(rn[0].1.action, "名前の変更");
        // 空 action は削除
        assert!(!rows.iter().any(|(c, _)| c == "Find"));
        // 未知アクションはID名で追加、チョードは対象外カウント
        let cu = rows.iter().find(|(c, _)| c == "my.custom.Action").unwrap();
        assert_eq!(cu.1.hotkey.text(), "Ctrl+F2");
        assert_eq!(cu.1.category, "ユーザー定義");
        assert_eq!(skipped, before_skip + 1);
    }

    #[test]
    fn vk_list() {
        assert_eq!(hotkey_from_vk_list("17;83").unwrap().text(), "Ctrl+S");
        assert_eq!(hotkey_from_vk_list("17;16;112").unwrap().text(), "Ctrl+Shift+F1");
        assert!(hotkey_from_vk_list("17;65;66").is_none());
        assert!(hotkey_from_vk_list("abc").is_none());
    }
}
