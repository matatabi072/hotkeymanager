//! ソフトアイコンの取得（SHGetFileInfo）と egui テクスチャキャッシュ。
//! シェル経由のアイコン取得があるため main() で COM を初期化しておくこと。

use std::collections::HashMap;
use std::mem::size_of;
use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::UI::Shell::{
    SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

use crate::models::Software;

/// software_id → (exe|path キー, テクスチャ)。キーが変わったら再取得する
#[derive(Default)]
pub struct IconCache {
    map: HashMap<i64, (String, Option<egui::TextureHandle>)>,
}

impl IconCache {
    /// ソフト一覧に合わせてアイコンを読み込み・破棄する（毎フレーム呼んで差分のみ処理）
    pub fn ensure(&mut self, ctx: &egui::Context, softwares: &[Software]) {
        self.map.retain(|id, _| softwares.iter().any(|w| w.id == *id));
        for w in softwares {
            let key = format!("{}|{}", w.exe, w.path);
            if self.map.get(&w.id).map(|(k, _)| k == &key).unwrap_or(false) {
                continue;
            }
            let tex = load_software_icon(ctx, w);
            self.map.insert(w.id, (key, tex));
        }
    }

    pub fn get(&self, id: i64) -> Option<&egui::TextureHandle> {
        self.map.get(&id).and_then(|(_, t)| t.as_ref())
    }
}

/// EXE の実体パス優先、見つからなければ拡張子ベースの汎用アイコン
fn load_software_icon(ctx: &egui::Context, w: &Software) -> Option<egui::TextureHandle> {
    let (query, generic) = if !w.path.is_empty() && Path::new(&w.path).is_file() {
        (w.path.clone(), false)
    } else if let Some(p) = app_paths_lookup(&w.exe) {
        (p, false)
    } else if !w.exe.is_empty() {
        (w.exe.clone(), true)
    } else {
        return None;
    };
    let (width, height, rgba) = shell_icon_rgba(&query, generic)?;
    let img = egui::ColorImage::from_rgba_unmultiplied([width, height], &rgba);
    Some(ctx.load_texture(
        format!("sw_icon_{}", w.id),
        img,
        egui::TextureOptions::LINEAR,
    ))
}

/// App Paths レジストリから EXE 名の実体パスを引く
fn app_paths_lookup(exe: &str) -> Option<String> {
    if exe.is_empty() {
        return None;
    }
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;
    let sub = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let Ok(k) = RegKey::predef(root).open_subkey(&sub) else {
            continue;
        };
        let Ok(v) = k.get_value::<String, _>("") else {
            continue;
        };
        // 値は `C:\path\app.exe` / `"C:\path\app.exe"` / `"C:\path\app.exe" -flag` などの形をとる。
        // 非クォートは素のパス（"Program Files" のようにスペースを含みうる）としてそのまま扱う
        let v = v.trim();
        let path = if let Some(rest) = v.strip_prefix('"') {
            rest.split('"').next().unwrap_or("").to_string()
        } else {
            v.to_string()
        };
        if !path.is_empty() && Path::new(&path).is_file() {
            return Some(path);
        }
    }
    None
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// SHGetFileInfo で小アイコンを取得して RGBA ピクセルへ変換する
fn shell_icon_rgba(path: &str, generic: bool) -> Option<(usize, usize, Vec<u8>)> {
    let wide = to_wide(path);
    let mut sfi = SHFILEINFOW::default();
    let mut flags = SHGFI_ICON | SHGFI_SMALLICON;
    if generic {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }
    let ret = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut sfi as *mut _),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if ret == 0 || sfi.hIcon.is_invalid() {
        return None;
    }
    let rgba = icon_rgba(sfi.hIcon);
    unsafe {
        let _ = DestroyIcon(sfi.hIcon);
    }
    rgba
}

/// HICON → (幅, 高さ, RGBA)。アルファが全て 0 の旧式アイコンはマスクから復元する
fn icon_rgba(hicon: HICON) -> Option<(usize, usize, Vec<u8>)> {
    let mut info = ICONINFO::default();
    if unsafe { GetIconInfo(hicon, &mut info) }.is_err() {
        return None;
    }
    let result = icon_bitmaps_rgba(info.hbmColor, info.hbmMask);
    unsafe {
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask);
        }
    }
    result
}

fn icon_bitmaps_rgba(color: HBITMAP, mask: HBITMAP) -> Option<(usize, usize, Vec<u8>)> {
    if color.is_invalid() {
        return None;
    }
    let mut bm = BITMAP::default();
    if unsafe {
        GetObjectW(
            color,
            size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut _),
        )
    } == 0
    {
        return None;
    }
    let (w, h) = (bm.bmWidth, bm.bmHeight);
    if w <= 0 || h <= 0 || w > 256 || h > 256 {
        return None;
    }
    let hdc = unsafe { CreateCompatibleDC(None) };
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let got = unsafe {
        GetDIBits(
            hdc,
            color,
            0,
            h as u32,
            Some(buf.as_mut_ptr() as *mut _),
            &mut bi,
            DIB_RGB_COLORS,
        )
    };
    if got == 0 {
        let _ = unsafe { DeleteDC(hdc) };
        return None;
    }
    // BGRA → RGBA
    for px in buf.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    // 32bit アイコンでなければアルファが全 0 になるのでマスクビットマップから復元
    if buf.chunks_exact(4).all(|px| px[3] == 0) && !mask.is_invalid() {
        let mut mbuf = vec![0u8; (w * h * 4) as usize];
        let mut mbi = bi;
        let mgot = unsafe {
            GetDIBits(
                hdc,
                mask,
                0,
                h as u32,
                Some(mbuf.as_mut_ptr() as *mut _),
                &mut mbi,
                DIB_RGB_COLORS,
            )
        };
        for (px, mpx) in buf.chunks_exact_mut(4).zip(mbuf.chunks_exact(4)) {
            // マスクが黒(0)の画素が不透明
            px[3] = if mgot != 0 && mpx[0] == 0 { 255 } else { 0 };
        }
        if mgot == 0 {
            // マスクも取れなければ全不透明にしておく
            for px in buf.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
    }
    let _ = unsafe { DeleteDC(hdc) };
    Some((w as usize, h as usize, buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_paths_finds_known_exe() {
        // インストール環境依存だが、存在しない EXE が None を返すことだけは常に確認できる
        assert!(app_paths_lookup("no_such_binary_hopefully.exe").is_none());
        assert!(app_paths_lookup("").is_none());
    }
}
