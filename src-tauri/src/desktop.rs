use std::{sync::Mutex, thread::sleep, time::Duration};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::*,
    System::DataExchange::GetClipboardSequenceNumber,
    UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

struct Selection {
    window: usize,
    pid: u32,
    text: String,
}
#[derive(Default)]
pub struct Original(Mutex<Option<Selection>>);

pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}
#[tauri::command]
pub fn clipboard(text: Option<String>) -> Result<String, String> {
    let mut c = arboard::Clipboard::new().map_err(|_| "剪贴板忙，请重试")?;
    if let Some(s) = text {
        c.set_text(s).map_err(|_| "写入剪贴板失败")?;
        Ok(String::new())
    } else {
        c.get_text().map_err(|_| "剪贴板中没有可用文本".into())
    }
}
#[tauri::command]
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

fn chord(key: u16) -> Result<(), String> {
    let keys = [VK_CONTROL, key, key, VK_CONTROL];
    let inputs: [INPUT; 4] = std::array::from_fn(|i| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: keys[i],
                dwFlags: if i >= 2 { KEYEVENTF_KEYUP } else { 0 },
                ..Default::default()
            },
        },
    });
    if unsafe { SendInput(4, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) } != 4 {
        return Err("目标应用不允许模拟按键".into());
    }
    Ok(())
}
pub fn selected(hwnd: usize) -> Result<String, String> {
    for _ in 0..80 {
        if ![VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .iter()
            .any(|v| unsafe { GetAsyncKeyState(*v as i32) < 0 })
        {
            break;
        }
        sleep(Duration::from_millis(15));
    }
    if [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
        .iter()
        .any(|v| unsafe { GetAsyncKeyState(*v as i32) < 0 })
    {
        return Err("请松开快捷键后重试".into());
    }
    if hwnd == 0 || unsafe { GetForegroundWindow() } as usize != hwnd {
        return Err("原窗口已切换".into());
    }
    let seq = sequence();
    chord(VK_C)?;
    for attempt in 0..60 {
        sleep(Duration::from_millis(if attempt < 8 { 8 } else { 18 }));
        if sequence() != seq {
            if unsafe { GetForegroundWindow() } as usize != hwnd {
                break;
            }
            let fresh = sequence();
            if let Ok(text) = clipboard(None) {
                if unsafe { GetForegroundWindow() } as usize != hwnd || sequence() != fresh {
                    continue;
                }
                if !text.trim().is_empty() && text.len() <= 300_000 {
                    return Ok(text);
                }
                break;
            }
        }
    }
    Err("应用未提供可复制文字，请重新拖选或用框选识字".into())
}
pub fn pid(hwnd: usize) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd as _, &mut pid);
    }
    pid
}
#[tauri::command]
pub async fn replace(app: AppHandle, text: String, source: String) -> Result<(), String> {
    let s = app
        .state::<Original>()
        .0
        .lock()
        .unwrap()
        .take()
        .ok_or("请重新划词")?;
    if s.text != source || pid(s.window) != s.pid || s.pid == 0 {
        return Err("原窗口或原文已变更，请手动复制".into());
    }
    let result = (|| {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.hide();
        }
        unsafe {
            SetForegroundWindow(s.window as _);
        }
        sleep(Duration::from_millis(220));
        if selected(s.window)? != s.text {
            return Err("选区已改变，已取消替换".into());
        }
        clipboard(Some(text))?;
        if unsafe { GetForegroundWindow() } as usize != s.window {
            return Err("原窗口已切换，请手动粘贴".into());
        }
        chord(VK_V)
    })();
    if result.is_err() {
        show(&app)
    }
    result
}

#[tauri::command]
pub async fn shortcuts(app: AppHandle, keys: Vec<String>) -> Result<Vec<String>, String> {
    const ACTIONS: [&str; 6] = [
        "home",
        "select",
        "translate",
        "search",
        "capture",
        "history",
    ];
    let service = app.global_shortcut();
    service.unregister_all().map_err(|e| e.to_string())?;
    let mut errors = vec![];
    for (key, action) in keys.into_iter().zip(ACTIONS) {
        if key.is_empty() {
            continue;
        }
        let Ok(shortcut) = key.parse::<Shortcut>() else {
            errors.push(key);
            continue;
        };
        if service.is_registered(shortcut) {
            errors.push(key);
            continue;
        }
        let r = service.on_shortcut(shortcut, move |a, _, event| {
            if event.state() != ShortcutState::Pressed
                || crate::shot::PICKING.load(std::sync::atomic::Ordering::Relaxed)
            {
                return;
            }
            crate::selection::dismiss();
            let a = a.clone();
            let hwnd = unsafe { GetForegroundWindow() } as usize;
            std::thread::spawn(move || {
                let selected = if matches!(action, "select" | "translate" | "search") {
                    selected(hwnd)
                } else {
                    Ok(String::new())
                };
                match selected {
                    Ok(t) => dispatch(&a, action, hwnd, t, String::new()),
                    Err(e) => dispatch(&a, action, hwnd, String::new(), e),
                }
            });
        });
        if r.is_err() {
            errors.push(key)
        }
    }
    Ok(errors)
}
#[tauri::command]
pub fn search(engine: String, query: String) -> Result<(), String> {
    let (url, key) = match engine.as_str() {
        "Google" => ("https://www.google.com/search", "q"),
        "百度" => ("https://www.baidu.com/s", "wd"),
        "Bing" => ("https://www.bing.com/search", "q"),
        "GitHub" => ("https://github.com/search", "q"),
        "Google 学术" => ("https://scholar.google.com/scholar", "q"),
        _ => return Err("未知搜索引擎".into()),
    };
    let mut url = reqwest::Url::parse(url).unwrap();
    url.query_pairs_mut().append_pair(key, &query);
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let wide: Vec<_> = url.as_str().encode_utf16().chain([0]).collect();
    unsafe {
        if ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            wide.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        ) as usize
            <= 32
        {
            return Err("请设置默认浏览器".into());
        }
    }
    Ok(())
}

pub fn dispatch(app: &AppHandle, action: &str, hwnd: usize, data: String, mut error: String) {
    if action == "copy" && error.is_empty() {
        match clipboard(Some(data.clone())) {
            Ok(_) => return,
            Err(e) => error = e,
        }
    }
    let external = hwnd != 0 && pid(hwnd) != std::process::id();
    if external
        && matches!(
            action,
            "translate" | "select" | "summarize" | "explain" | "polish"
        )
        && !data.is_empty()
    {
        *app.state::<Original>().0.lock().unwrap() = Some(Selection {
            window: hwnd,
            pid: pid(hwnd),
            text: data.clone(),
        });
    }
    let payload =
        serde_json::json!({"action":action,"text":data,"error":error,"external":external});
    let _ = app.emit_to("main", "hotkey", payload);
}
pub fn request(a: &AppHandle, action: &str) {
    crate::selection::dismiss();
    dispatch(a, action, 0, String::new(), String::new());
}

pub unsafe fn work_area(p: POINT) -> (RECT, f64) {
    let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(monitor, &mut mi);
    let (mut dpi, mut y) = (96, 96);
    GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y);
    (mi.rcWork, dpi.max(96) as f64 / 96.)
}

// Reuse a single WebView for all panels. Keep the main workspace out of the taskbar in lite mode.
#[tauri::command]
pub async fn present(
    window: tauri::WebviewWindow,
    compact: bool,
    screen: u8,
    near: bool,
    visible: bool,
) -> Result<(), String> {
    use tauri::{LogicalSize, PhysicalPosition, PhysicalSize};
    let err = |e: tauri::Error| e.to_string();
    if !visible {
        window.hide().map_err(err)?;
    }
    if window.is_maximized().unwrap_or(false) {
        window.unmaximize().map_err(err)?;
    }
    let (minw, minh) = if compact { (416., 350.) } else { (790., 590.) };
    window
        .set_min_size(Some(LogicalSize::new(minw, minh)))
        .map_err(err)?;
    window.set_skip_taskbar(compact).map_err(err)?;
    let mut cursor = POINT::default();
    let (area, scale) = unsafe {
        GetCursorPos(&mut cursor);
        work_area(cursor)
    };
    let (lw, lh) = if !compact {
        (940., 692.)
    } else {
        match screen {
            1 => (470., 355.),
            2 => (660., 485.),
            3 => (480., 465.),
            4 => (475., 470.),
            5 => (475., 520.),
            6 => (500., 570.),
            _ => (460., 460.),
        }
    };
    let width = ((lw * scale) as i32).min(area.right - area.left).max(1);
    let height = ((lh * scale) as i32).min(area.bottom - area.top).max(1);
    let old = window.outer_position().ok();
    let (x, y) = if near && compact {
        let right = cursor.x + 16;
        let x = if right + width <= area.right {
            right
        } else {
            cursor.x - width - 16
        };
        let y = if cursor.y + height + 16 <= area.bottom {
            cursor.y + 16
        } else {
            cursor.y - height - 16
        };
        (x, y)
    } else if !near && compact && window.is_visible().unwrap_or(false) && old.is_some() {
        let pos = old.unwrap();
        (pos.x, pos.y)
    } else {
        (
            (area.left + area.right - width) / 2,
            (area.top + area.bottom - height) / 2,
        )
    };
    let pos = PhysicalPosition::new(
        x.clamp(area.left, (area.right - width).max(area.left)),
        y.clamp(area.top, (area.bottom - height).max(area.top)),
    );
    if window.is_minimized().unwrap_or(false) {
        let _ = window.unminimize();
    }
    window.set_position(pos).map_err(err)?;
    window
        .set_size(PhysicalSize::new(width as u32, height as u32))
        .map_err(err)?;
    if visible {
        window.show().map_err(err)?;
        let _ = window.set_focus();
    }
    Ok(())
}
