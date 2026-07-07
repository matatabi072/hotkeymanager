//! インストール済みソフトの取得（開発順序8）。
//! レジストリの Uninstall キー（HKLM 64/32bit + HKCU）から表示名と EXE を収集する。

use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

#[derive(Clone)]
pub struct InstalledApp {
    pub name: String,
    pub exe: String,
    pub path: String,
}

pub fn scan() -> Vec<InstalledApp> {
    let roots = [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
    ];
    let mut apps: Vec<InstalledApp> = Vec::new();
    for (hive, root) in roots {
        let Ok(key) = RegKey::predef(hive).open_subkey(root) else {
            continue;
        };
        for sub in key.enum_keys().flatten() {
            let Ok(k) = key.open_subkey(&sub) else { continue };
            let name = k
                .get_value::<String, _>("DisplayName")
                .unwrap_or_default()
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }
            // OS コンポーネント・更新プログラムは除外
            if k.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 {
                continue;
            }
            if !k
                .get_value::<String, _>("ParentKeyName")
                .unwrap_or_default()
                .is_empty()
            {
                continue;
            }
            let icon: String = k.get_value("DisplayIcon").unwrap_or_default();
            let install: String = k.get_value("InstallLocation").unwrap_or_default();
            let (exe, exe_path) = exe_from_icon(&icon);
            let path = if exe_path.is_empty() {
                install.trim().to_string()
            } else {
                exe_path
            };
            apps.push(InstalledApp { name, exe, path });
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps.dedup_by(|a, b| a.name.to_lowercase() == b.name.to_lowercase());
    apps
}

/// DisplayIcon（`"C:\..\app.exe",0` 形式など）から EXE 名とフルパスを取り出す
fn exe_from_icon(icon: &str) -> (String, String) {
    let s = icon.trim().trim_matches('"');
    let s = match s.rsplit_once(',') {
        Some((left, idx)) if idx.trim().parse::<i32>().is_ok() => left,
        _ => s,
    };
    let s = s.trim().trim_matches('"');
    if !s.to_lowercase().ends_with(".exe") {
        return (String::new(), String::new());
    }
    let exe = std::path::Path::new(s)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    (exe, s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_parse() {
        assert_eq!(
            exe_from_icon(r#""C:\Apps\Foo\foo.exe",0"#),
            ("foo.exe".to_string(), r"C:\Apps\Foo\foo.exe".to_string())
        );
        assert_eq!(
            exe_from_icon(r"C:\Apps\Bar\bar.exe"),
            ("bar.exe".to_string(), r"C:\Apps\Bar\bar.exe".to_string())
        );
        assert_eq!(exe_from_icon(r"C:\Apps\baz.ico"), (String::new(), String::new()));
    }

    #[test]
    fn scan_runs() {
        // 実行環境依存だが、取得できた項目は必ず名前を持つ
        assert!(scan().iter().all(|a| !a.name.is_empty()));
    }
}
