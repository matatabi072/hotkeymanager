#![windows_subsystem = "windows"]

mod app;
mod db;
mod export;
mod hotkey;
mod icons;
mod import;
mod installed;
mod models;
mod settings;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow};

fn main() -> eframe::Result {
    // シェル経由のアイコン取得（SHGetFileInfo）に必要な COM 初期化
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
        let _ = windows::Win32::System::Ole::OleInitialize(None);
    }
    // 重複起動禁止（既に起動していれば既存ウィンドウを前面に）
    let _mutex = unsafe { CreateMutexW(None, true, w!("HotkeyManager_SingleInstance")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR::null(), w!("HotkeyManager")) } {
            let _ = unsafe { SetForegroundWindow(hwnd) };
        }
        return Ok(());
    }

    let settings = settings::Settings::load();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(egui::vec2(settings.win_w.max(720.0), settings.win_h.max(420.0)))
        .with_min_inner_size(egui::vec2(720.0, 420.0))
        .with_title("HotkeyManager");
    if let (Some(x), Some(y)) = (settings.win_x, settings.win_y) {
        viewport = viewport.with_position(egui::pos2(x, y));
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let dark = settings.dark_mode;
    eframe::run_native(
        "HotkeyManager",
        options,
        Box::new(move |cc| {
            setup_fonts(&cc.egui_ctx);
            // ラベルのテキスト選択を無効化（I カーソルになり行クリックを奪うため）
            cc.egui_ctx
                .style_mut(|s| s.interaction.selectable_labels = false);
            cc.egui_ctx.set_visuals(if dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
            Ok(Box::new(app::App::new(settings)))
        }),
    )
}

/// システム日本語フォントを登録（未登録だと日本語が豆腐になる）
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let candidates = [
        "C:\\Windows\\Fonts\\YuGothM.ttc",
        "C:\\Windows\\Fonts\\meiryo.ttc",
        "C:\\Windows\\Fonts\\msgothic.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("jp".to_string(), egui::FontData::from_owned(bytes));
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push("jp".to_string());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}
