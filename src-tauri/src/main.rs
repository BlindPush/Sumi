#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod ai;
mod compat;
mod desktop;
mod frame;
mod geometry;
mod menu_text;
mod protocol;
mod region;
mod selection;
mod shot;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager,
};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            desktop::request(app, "home")
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(ai::Cancel::default())
        .manage(shot::Pins::default())
        .manage(desktop::Original::default())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                // Keep WebView2's per-pixel alpha. A whole-HWND acrylic accent tints even
                // fully transparent corner pixels on some Windows compositors.
                if let Ok(hwnd) = window.hwnd() {
                    frame::configure(hwnd.0.cast());
                }
            }
            let menu = Menu::new(app)?;
            for (name, title) in [
                ("home", "AI 助手"),
                ("web", "网页搜索"),
                ("capture", "框选截图"),
                ("history", "剪贴板"),
                ("commands", "快捷指令"),
                ("bindings", "快捷键"),
                ("settings", "设置"),
                ("switch", "切换轻量 / 标准模式"),
                ("toggle", "开启 / 关闭自动划词"),
                ("quit", "退出速墨"),
            ] {
                menu.append(&MenuItem::with_id(app, name, title, true, None::<&str>)?)?;
            }
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("速墨 Sumi · 左键打开助手，右键选择功能")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|a, e| match e.id.as_ref() {
                    "quit" => a.exit(0),
                    action => desktop::request(a, action),
                })
                .on_tray_icon_event(|tray, e| {
                    if matches!(
                        e,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        desktop::request(tray.app_handle(), "home")
                    }
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() == "main" {
                if matches!(
                    e,
                    tauri::WindowEvent::Resized(_)
                        | tauri::WindowEvent::ScaleFactorChanged { .. }
                        | tauri::WindowEvent::Focused(true)
                ) {
                    if let Ok(hwnd) = w.hwnd() {
                        frame::clip(hwnd.0.cast());
                    }
                }
                if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            ai::has_key,
            ai::store_key,
            ai::chat,
            ai::stop,
            shot::capture,
            shot::export_png,
            shot::pin,
            shot::pinned,
            shot::ocr,
            desktop::shortcuts,
            desktop::present,
            selection::auto_select,
            desktop::clipboard,
            desktop::replace,
            desktop::sequence,
            desktop::search
        ])
        .run(tauri::generate_context!())
        .expect("无法启动速墨");
}
