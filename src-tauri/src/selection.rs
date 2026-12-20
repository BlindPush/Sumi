// A non-activating Win32 button keeps the source application's selection intact.
// Only mouse button transitions trigger UI Automation. No synthetic copy on selection.
use crate::{geometry::Bar, menu_text::MenuText};
use std::{
    cell::Cell,
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
use tauri::AppHandle;
use windows::Win32::{
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    },
    UI::Accessibility::*,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::{KeyboardAndMouse::*, *},
        WindowsAndMessaging::*,
    },
};

const ACTIONS: [(&str, &str); 7] = [
    ("翻译", "translate"),
    ("搜索", "lookup"),
    ("总结", "summarize"),
    ("解释", "explain"),
    ("复制", "copy"),
    ("润色", "polish"),
    ("更多", "select"),
];
thread_local! {static BAR:Cell<Bar>=Cell::new(Bar::default());}
const DISMISS: u32 = WM_APP + 7;
const ENABLE: u32 = WM_APP + 8;
static WINDOW: AtomicUsize = AtomicUsize::new(0);
thread_local! {static HOVER:Cell<i32>=const{Cell::new(-1)};}
pub fn dismiss() {
    let w = WINDOW.load(Ordering::Acquire);
    if w != 0 {
        unsafe {
            PostMessageW(w as _, DISMISS, 0, 0);
        }
    }
}
#[tauri::command]
pub async fn auto_select(app: AppHandle, enabled: bool) -> Result<(), String> {
    let w = WINDOW.load(Ordering::Acquire);
    if w != 0 {
        unsafe {
            PostMessageW(w as _, ENABLE, enabled as usize, 0);
        }
        return Ok(());
    }
    if !enabled {
        return Ok(());
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || unsafe { worker(app, tx) });
    rx.recv_timeout(Duration::from_secs(3))
        .map_err(|_| "划词服务启动超时")?
}
unsafe fn text_from(el: &IUIAutomationElement) -> Option<String> {
    if el.CurrentIsPassword().ok()?.as_bool() {
        return None;
    }
    let pattern: IUIAutomationTextPattern = el.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
    let ranges = pattern.GetSelection().ok()?;
    if ranges.Length().ok()? != 1 {
        return None;
    }
    let range = ranges.GetElement(0).ok()?;
    if range
        .GetEnclosingElement()
        .ok()?
        .CurrentIsPassword()
        .ok()?
        .as_bool()
    {
        return None;
    }
    let s = range.GetText(100001).ok()?.to_string();
    if s.trim().is_empty() || s.encode_utf16().count() > 100000 {
        None
    } else {
        Some(s)
    }
}
#[derive(Clone)]
enum Pick {
    Text(String),
    // No text is read on drag. Resolve after the user chooses a command.
    CopyOnClick,
}
unsafe fn is_chat(hwnd: usize) -> bool {
    use windows_sys::Win32::System::Threading::*;
    let proc = OpenProcess(
        PROCESS_QUERY_LIMITED_INFORMATION,
        0,
        crate::desktop::pid(hwnd),
    );
    if proc.is_null() {
        return false;
    }
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(proc);
    ok != 0 && crate::compat::chat_client(&String::from_utf16_lossy(&buf[..len as usize]))
}
unsafe fn protected(hwnd: usize) -> bool {
    let tid = GetWindowThreadProcessId(hwnd as _, null_mut());
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as _,
        ..Default::default()
    };
    if GetGUIThreadInfo(tid, &mut info) == 0 || info.hwndFocus.is_null() {
        return false;
    }
    let mut name = [0u16; 128];
    let len = GetClassNameW(info.hwndFocus, name.as_mut_ptr(), name.len() as _).max(0) as usize;
    let class = String::from_utf16_lossy(&name[..len]).to_ascii_lowercase();
    (class == "edit" || class.starts_with("richedit"))
        && GetWindowLongW(info.hwndFocus, GWL_STYLE) & ES_PASSWORD != 0
}
unsafe fn selection(uia: Option<&IUIAutomation>, p: POINT, hwnd: usize) -> Option<Pick> {
    if protected(hwnd) {
        return None;
    }
    let chat = is_chat(hwnd);
    let focus = uia.and_then(|u| u.GetFocusedElement().ok());
    if focus
        .as_ref()
        .is_some_and(|el| el.CurrentIsPassword().is_ok_and(|b| b.as_bool()))
    {
        return None;
    }
    // The edit box and the message area can expose different (stale) UIA ranges.
    // Copy from the active control only when an action is clicked in a chat client.
    if chat {
        return Some(Pick::CopyOnClick);
    }
    let uia = uia?;
    let pt = windows::Win32::Foundation::POINT { x: p.x, y: p.y };
    let mut node = uia.ElementFromPoint(pt).ok();
    let walker = uia.ControlViewWalker().ok();
    for _ in 0..6 {
        let Some(el) = node else { break };
        if el.CurrentIsPassword().is_ok_and(|x| x.as_bool()) {
            return None;
        }
        if let Some(text) = text_from(&el) {
            return Some(Pick::Text(text));
        }
        node = walker.as_ref().and_then(|w| w.GetParentElement(&el).ok());
    }
    focus.as_ref().and_then(|e| text_from(e)).map(Pick::Text)
}
fn perform(app: AppHandle, source: usize, action: &'static str, pick: Pick) {
    let pid = crate::desktop::pid(source);
    std::thread::spawn(move || {
        let data = match pick {
            Pick::Text(s) => Ok(s),
            Pick::CopyOnClick => {
                std::thread::sleep(Duration::from_millis(32));
                if pid == 0 || crate::desktop::pid(source) != pid || unsafe { protected(source) } {
                    return;
                }
                let result = crate::desktop::selected(source);
                // Preserve rich clipboard formats when the source already copied successfully.
                if action == "copy" && result.is_ok() {
                    return;
                }
                result
            }
        };
        match data {
            Ok(text) => crate::desktop::dispatch(&app, action, source, text, String::new()),
            Err(e) => crate::desktop::dispatch(&app, action, source, String::new(), e),
        }
    });
}
unsafe fn fill(dc: HDC, rect: RECT, color: u32) {
    let brush = CreateSolidBrush(color);
    FillRect(dc, &rect, brush);
    DeleteObject(brush);
}
unsafe fn caption(dc: HDC, mut r: RECT, s: &str, color: u32) {
    let data: Vec<_> = s.encode_utf16().collect();
    SetTextColor(dc, color);
    DrawTextW(
        dc,
        data.as_ptr(),
        data.len() as _,
        &mut r,
        DT_SINGLELINE | DT_CENTER | DT_VCENTER,
    );
}
// This runs on the selection thread. Reuse the raster until the display DPI changes.
thread_local! {
    static TEXT: std::cell::RefCell<Option<MenuText>> = const { std::cell::RefCell::new(None) };
    static TILE: std::cell::RefCell<(i32, Vec<u8>)> = const { std::cell::RefCell::new((0, Vec::new())) };
}
fn put_tile(pixels: &mut [u8], bar: Bar) {
    TILE.with_borrow_mut(|(last, bytes)| {
        let side = bar.side as usize;
        if *last != bar.side {
            let Ok(image) = image::load_from_memory(include_bytes!("../icons/icon.png")) else {
                return;
            };
            let mut tile = image.to_rgba8();
            // Windows expects premultiplied BGRA. Premultiply before resampling
            // to keep transparent corners free of black fringes.
            for px in tile.chunks_exact_mut(4) {
                let alpha = px[3] as u16;
                px.swap(0, 2);
                for c in &mut px[..3] {
                    *c = ((*c as u16 * alpha + 127) / 255) as u8
                }
            }
            *bytes = image::imageops::resize(
                &tile,
                side as _,
                side as _,
                image::imageops::FilterType::Triangle,
            )
            .into_raw();
            *last = bar.side;
        }
        for (y, row) in bytes.chunks_exact(side * 4).enumerate() {
            let start = 4 * (y * bar.width as usize + bar.icon as usize);
            let out = &mut pixels[start..start + row.len()];
            if bar.width == bar.side {
                out.copy_from_slice(row);
            } else {
                for (dst, src) in out.chunks_exact_mut(4).zip(row.chunks_exact(4)) {
                    for i in 0..4 {
                        dst[i] = (src[i] as u16
                            + (dst[i] as u16 * (255 - src[3] as u16) + 127) / 255)
                            .min(255) as u8;
                    }
                }
            }
        }
    });
}

unsafe fn paint_bar(hwnd: HWND, at: Option<POINT>) {
    let bar = BAR.get();
    let (w, h) = (bar.width, bar.side);
    if w <= 0 || h <= 0 {
        return;
    }
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return;
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bitmap.is_null() {
        DeleteDC(dc);
        return;
    }
    let saved = SelectObject(dc, bitmap);
    let drawn = w > h
        && TEXT.with_borrow_mut(|cache| {
            if MenuText::draw(cache, dc, bar, &ACTIONS, HOVER.get()).is_ok() {
                true
            } else {
                // Recreate a lost target on the next repaint. Retain a readable GDI fallback.
                *cache = None;
                false
            }
        });
    if w > h && !drawn {
        let bounds = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        fill(dc, bounds, 0xffffff);
        let font = CreateFontW(
            -bar.font_px,
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            windows_sys::w!("Microsoft YaHei UI"),
        );
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as _);
        for (idx, (label, _)) in ACTIONS.iter().enumerate() {
            let left = bar.item(idx as i32);
            let rect = RECT {
                left,
                right: left + bar.step,
                ..bounds
            };
            let hot = HOVER.get() == idx as i32;
            if hot {
                let pad = (h / 10).max(2);
                let brush = CreateSolidBrush(0xf1f7e4);
                let prev = SelectObject(dc, brush);
                let pen = SelectObject(dc, GetStockObject(NULL_PEN));
                RoundRect(
                    dc,
                    left + pad,
                    pad,
                    left + bar.step - pad + 1,
                    h - pad + 1,
                    h / 3,
                    h / 3,
                );
                SelectObject(dc, pen);
                SelectObject(dc, prev);
                DeleteObject(brush);
            }
            caption(dc, rect, label, if hot { 0x515d00 } else { 0x292214 });
        }
        SelectObject(dc, old);
        DeleteObject(font);
    }
    if w > h {
        GdiFlush();
    }
    let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), (4 * w * h) as usize);
    if w > h {
        // GDI text doesn't define an alpha channel. Restore it and antialias the outline.
        let radius = h as f32 * 0.27;
        let rim = (h as f32 / 30.).max(1.);
        for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i as i32 % w, i as i32 / w);
            let u = x.min(w - 1 - x) as f32 + 0.5;
            let v = y.min(h - 1 - y) as f32 + 0.5;
            let inset = radius - (radius - u).max(0.).hypot((radius - v).max(0.));
            let alpha = (inset + 0.5).clamp(0., 1.);
            let mix = (rim + 0.5 - inset).clamp(0., 1.);
            for (color, edge) in px[..3].iter_mut().zip([226., 226., 213.]) {
                *color = (alpha * (*color as f32 * (1. - mix) + edge * mix)).round() as u8;
            }
            px[3] = (255. * alpha).round() as u8;
        }
    } else {
        pixels.fill(0);
    }
    put_tile(pixels, bar);
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let size = SIZE { cx: w, cy: h };
    let pos = at.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
    UpdateLayeredWindow(
        hwnd,
        null_mut(),
        pos,
        &size,
        dc,
        &POINT::default(),
        0,
        &blend,
        ULW_ALPHA,
    );
    SelectObject(dc, saved);
    DeleteObject(bitmap);
    DeleteDC(dc);
}
unsafe extern "system" fn proc(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        WM_ERASEBKGND => 1,
        _ => DefWindowProcW(w, m, a, b),
    }
}
unsafe fn place(hwnd: HWND, p: POINT, expanded: bool) {
    let (r, scale) = crate::desktop::work_area(p);
    let bar = Bar::at(p.x, r.left, r.right, scale, ACTIONS.len(), expanded);
    BAR.set(bar);
    let (side, x) = (bar.side, bar.x);
    let y = if p.y + side + 15 < r.bottom {
        p.y + 12
    } else {
        (p.y - side - 12).max(r.top)
    };
    paint_bar(hwnd, Some(POINT { x, y }));
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
}

unsafe fn subscribe(hwnd: HWND, enable: bool) -> bool {
    let device = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 2,
        dwFlags: if enable {
            RIDEV_INPUTSINK
        } else {
            RIDEV_REMOVE
        },
        hwndTarget: if enable { hwnd } else { null_mut() },
    };
    RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as _) != 0
}
unsafe fn worker(app: AppHandle, ready: std::sync::mpsc::SyncSender<Result<(), String>>) {
    use windows_sys::Win32::UI::HiDpi::{
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    // This dedicated thread creates only the selection widget.
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
    let uia: Option<IUIAutomation> =
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok();
    let instance = GetModuleHandleW(null_mut());
    let class = windows_sys::w!("SumiSelectionBar");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        lpszClassName: class,
        hCursor: LoadCursorW(null_mut(), IDC_HAND),
        ..Default::default()
    };
    RegisterClassW(&wc);
    let window = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
        class,
        class,
        WS_POPUP,
        0,
        0,
        36,
        36,
        null_mut(),
        null_mut(),
        instance,
        null_mut(),
    );
    if window.is_null() || !subscribe(window, true) {
        let _ = ready.send(Err("无法监听鼠标选区，请使用快捷键".into()));
        return;
    }
    WINDOW.store(window as _, Ordering::Release);
    let _ = ready.send(Ok(()));
    let mut button: Option<(POINT, bool)> = None;
    let mut last: Option<(Instant, POINT)> = None;
    let mut pending: Option<(usize, POINT)> = None;
    let mut current: Option<(usize, POINT, Pick)> = None;
    let mut opened = Instant::now();
    let mut pressed = -1;
    let mut expanded = false;
    let mut enabled = true;
    let mut msg = MSG::default();
    let hide = |item: &mut Option<(usize, POINT, Pick)>| {
        if item.take().is_some() {
            ShowWindow(window, SW_HIDE);
        }
        KillTimer(window, 2);
    };
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.hwnd != window {
            DispatchMessageW(&msg);
            continue;
        }
        match msg.message {
            ENABLE | DISMISS => {
                if msg.message == ENABLE {
                    enabled = msg.wParam != 0;
                    subscribe(window, enabled);
                }
                hide(&mut current);
                button = None;
                pending = None;
                last = None;
                KillTimer(window, 1);
            }
            WM_INPUT => {
                let mut raw = RAWINPUT::default();
                let mut len = size_of::<RAWINPUT>() as u32;
                let n = GetRawInputData(
                    msg.lParam as _,
                    RID_INPUT,
                    (&mut raw as *mut RAWINPUT).cast(),
                    &mut len,
                    size_of::<RAWINPUTHEADER>() as _,
                );
                DispatchMessageW(&msg);
                if n == u32::MAX
                    || raw.header.dwType != RIM_TYPEMOUSE
                    || !enabled
                    || crate::shot::PICKING.load(Ordering::Relaxed)
                {
                    continue;
                }
                let flags = raw.data.mouse.Anonymous.Anonymous.usButtonFlags as u32;
                if flags == 0 {
                    continue;
                }
                let mut pt = msg.pt;
                GetCursorPos(&mut pt);
                let mut area = RECT::default();
                if current.is_some()
                    && GetWindowRect(window, &mut area) != 0
                    && PtInRect(&area, pt) != 0
                {
                    continue;
                }
                if flags
                    & (RI_MOUSE_LEFT_BUTTON_DOWN
                        | RI_MOUSE_RIGHT_BUTTON_DOWN
                        | RI_MOUSE_WHEEL
                        | RI_MOUSE_MIDDLE_BUTTON_DOWN)
                    != 0
                {
                    hide(&mut current);
                    pending = None;
                    KillTimer(window, 1);
                    button = None;
                }
                if flags & RI_MOUSE_LEFT_BUTTON_DOWN != 0 {
                    let double = last.is_some_and(|(time, a)| {
                        time.elapsed() <= Duration::from_millis(GetDoubleClickTime() as u64)
                            && (pt.x - a.x).abs() <= 5
                            && (pt.y - a.y).abs() <= 5
                    });
                    last = Some((Instant::now(), pt));
                    button = Some((pt, double));
                }
                if flags & RI_MOUSE_LEFT_BUTTON_UP != 0 {
                    let Some((start, double)) = button.take() else {
                        continue;
                    };
                    if !double && (pt.x - start.x).abs() < 4 && (pt.y - start.y).abs() < 4 {
                        continue;
                    }
                    let target = GetForegroundWindow() as usize;
                    if target == 0 || crate::desktop::pid(target) == std::process::id() {
                        continue;
                    }
                    pending = Some((target, pt));
                    SetTimer(window, 1, 75, None);
                }
            }
            WM_TIMER if msg.wParam == 1 => {
                KillTimer(window, 1);
                let Some((target, p)) = pending.take() else {
                    continue;
                };
                if !enabled
                    || target != GetForegroundWindow() as usize
                    || crate::shot::PICKING.load(Ordering::Relaxed)
                {
                    continue;
                }
                if let Some(text) = selection(uia.as_ref(), p, target) {
                    if target != GetForegroundWindow() as usize
                        || crate::shot::PICKING.load(Ordering::Relaxed)
                    {
                        continue;
                    }
                    current = Some((target, p, text));
                    expanded = false;
                    HOVER.set(-1);
                    pressed = -1;
                    place(window, p, false);
                    opened = Instant::now();
                    SetTimer(window, 2, 125, None);
                }
            }
            WM_TIMER if msg.wParam == 2 => {
                if let Some((target, _, _)) = current.as_ref() {
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt);
                    if WindowFromPoint(pt) == window {
                        opened = Instant::now()
                    }
                    if GetAsyncKeyState(VK_ESCAPE as i32) < 0
                        || *target != GetForegroundWindow() as usize
                        || opened.elapsed() > Duration::from_secs(7)
                    {
                        hide(&mut current)
                    }
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
                let Some((target, p, text)) = current.as_ref() else {
                    continue;
                };
                if !expanded {
                    expanded = true;
                    place(window, *p, true);
                    continue;
                }
                let x = msg.lParam as i16 as i32;
                let idx = BAR.get().hit(x);
                if msg.message == WM_LBUTTONDOWN {
                    pressed = idx;
                }
                if HOVER.replace(idx) != idx {
                    paint_bar(window, None);
                }
                if msg.message == WM_LBUTTONUP
                    && std::mem::replace(&mut pressed, -1) == idx
                    && *target == GetForegroundWindow() as usize
                {
                    if let Some((_, action)) = ACTIONS.get(idx as usize) {
                        let (source, s) = (*target, text.clone());
                        hide(&mut current);
                        perform(app.clone(), source, *action, s);
                    }
                }
            }
            WM_RBUTTONDOWN => hide(&mut current),
            _ => {
                DispatchMessageW(&msg);
            }
        }
    }
    TEXT.with_borrow_mut(|cache| *cache = None);
    drop(uia);
    if init {
        CoUninitialize()
    }
}
