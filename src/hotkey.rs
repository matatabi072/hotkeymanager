//! ホットキーの構造化データモデル。
//! 保存は「修飾キービットフラグ + 正規化キー名」で行い、表示文字列は都度生成する。
//! 表示順は仕様書5章のとおり Ctrl → Shift → Alt → Win に正規化。

use egui::Key;

pub const CTRL: u8 = 1;
pub const SHIFT: u8 = 2;
pub const ALT: u8 = 4;
pub const WIN: u8 = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hotkey {
    pub mods: u8,
    pub key: String,
}

impl Hotkey {
    pub fn is_empty(&self) -> bool {
        self.mods == 0 && self.key.is_empty()
    }

    /// Ctrl → Shift → Alt → Win の順に正規化した表示文字列
    pub fn text(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.mods & CTRL != 0 {
            parts.push("Ctrl");
        }
        if self.mods & SHIFT != 0 {
            parts.push("Shift");
        }
        if self.mods & ALT != 0 {
            parts.push("Alt");
        }
        if self.mods & WIN != 0 {
            parts.push("Win");
        }
        if !self.key.is_empty() {
            parts.push(&self.key);
        }
        parts.join("+")
    }

    /// 重複判定・キー検索用の同一性キー
    pub fn dup_key(&self) -> (u8, String) {
        (self.mods, self.key.to_lowercase())
    }

    /// "ctrl + shift + p" / "Control+Shift+P" 等の表記ゆれを吸収して構造化する
    pub fn parse(text: &str) -> Hotkey {
        let mut hk = Hotkey::default();
        for raw in text.split(['+', '＋']) {
            let part = raw.trim();
            if part.is_empty() {
                continue;
            }
            match part.to_lowercase().as_str() {
                "ctrl" | "control" | "ctl" => hk.mods |= CTRL,
                "shift" => hk.mods |= SHIFT,
                "alt" | "option" => hk.mods |= ALT,
                "win" | "windows" | "meta" | "super" | "cmd" | "command" => hk.mods |= WIN,
                _ => hk.key = canonical_key(part),
            }
        }
        hk
    }
}

pub fn mods_from(m: egui::Modifiers) -> u8 {
    let mut v = 0;
    if m.ctrl || m.command {
        v |= CTRL;
    }
    if m.shift {
        v |= SHIFT;
    }
    if m.alt {
        v |= ALT;
    }
    v
}

pub fn mods_text(m: egui::Modifiers) -> String {
    Hotkey { mods: mods_from(m), key: String::new() }.text()
}

/// キー名の表記ゆれを正規化する
pub fn canonical_key(s: &str) -> String {
    let t = s.trim();
    let low = t.to_lowercase();
    let fixed = match low.as_str() {
        "esc" | "escape" => "Esc",
        "enter" | "return" => "Enter",
        "space" => "Space",
        "tab" => "Tab",
        "backspace" | "bs" => "Backspace",
        "delete" | "del" => "Delete",
        "insert" | "ins" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" | "pgup" => "PageUp",
        "pagedown" | "pgdn" => "PageDown",
        "up" | "arrowup" => "Up",
        "down" | "arrowdown" => "Down",
        "left" | "arrowleft" => "Left",
        "right" | "arrowright" => "Right",
        "printscreen" | "prtsc" | "prtscn" => "PrintScreen",
        "capslock" => "CapsLock",
        "numlock" => "NumLock",
        "scrolllock" => "ScrollLock",
        "pause" => "Pause",
        "menu" | "apps" => "Menu",
        "plus" => "Plus",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_string();
    }
    // F1〜F24
    if let Some(n) = low.strip_prefix('f').and_then(|x| x.parse::<u8>().ok()) {
        if (1..=24).contains(&n) {
            return format!("F{n}");
        }
    }
    if t.chars().count() == 1 {
        return t.to_uppercase();
    }
    t.to_string()
}

/// egui のキーイベントを正規化キー名へ変換する
pub fn key_label(key: Key) -> String {
    use Key::*;
    let s = match key {
        ArrowUp => "Up",
        ArrowDown => "Down",
        ArrowLeft => "Left",
        ArrowRight => "Right",
        Escape => "Esc",
        Num0 => "0",
        Num1 => "1",
        Num2 => "2",
        Num3 => "3",
        Num4 => "4",
        Num5 => "5",
        Num6 => "6",
        Num7 => "7",
        Num8 => "8",
        Num9 => "9",
        Minus => "-",
        Plus => "Plus",
        Equals => "=",
        Comma => ",",
        Period => ".",
        Semicolon => ";",
        Colon => ":",
        Backslash => "\\",
        Slash => "/",
        OpenBracket => "[",
        CloseBracket => "]",
        Backtick => "`",
        Quote => "'",
        Pipe => "|",
        Questionmark => "?",
        _ => return canonical_key(key.name()),
    };
    s.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_normalizes_order() {
        // 入力順がバラバラでも Ctrl→Shift→Alt→Win に正規化される
        assert_eq!(Hotkey::parse("shift + ctrl + p").text(), "Ctrl+Shift+P");
        assert_eq!(Hotkey::parse("Alt+Win+X").text(), "Alt+Win+X");
        assert_eq!(Hotkey::parse("Control+Shift+esc").text(), "Ctrl+Shift+Esc");
    }

    #[test]
    fn dup_key_ignores_case() {
        assert_eq!(
            Hotkey::parse("Ctrl+P").dup_key(),
            Hotkey::parse("ctrl+p").dup_key()
        );
    }

    #[test]
    fn canonical_keys() {
        assert_eq!(canonical_key("f5"), "F5");
        assert_eq!(canonical_key("pgup"), "PageUp");
        assert_eq!(canonical_key("a"), "A");
    }
}
