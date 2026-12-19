// Selection overlay. The desktop remains live and no pixels are read until mouse-up.
use std::{cell::Cell, mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmFlush, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Default)]
struct Drag {
    origin: Option<POINT>,
    now: POINT,
}
thread_local! {static DRAG:Cell<Drag>=Cell::new(Drag::default());}
fn bounds(a: POINT, b: POINT) -> RECT {
    let [left, top, right, bottom] = crate::geometry::bounds((a.x, a.y), (b.x, b.y));
    RECT {
        left,
        top,
        right,
        bottom,
    }
}
fn tag(r: RECT, w: i32, h: i32) -> RECT {
    let x = r.left.clamp(0, (w - 128).max(0));
    let y = if r.top >= 31 {
        r.top - 30
    } else {
        (r.bottom + 5).min(h - 26)
    };
    RECT {
        left: x,
        top: y,
        right: x + 128,
        bottom: y + 25,
    }
}
unsafe fn damage(hwnd: HWND, old: Drag, new: Drag, w: i32, h: i32) {
    let (Some(a), Some(b)) = (old.origin, new.origin) else {
        InvalidateRect(hwnd, null_mut(), 0);
        return;
    };
    let first = bounds(a, old.now);
    let last = bounds(b, new.now);
    let rect = |r: RECT| [r.left, r.top, r.right, r.bottom];
    if rect(first) == rect(last) {
        return;
    }
    for [left, top, right, bottom] in crate::geometry::dirty(rect(first), rect(last)) {
        InvalidateRect(
            hwnd,
            &RECT {
                left,
                top,
                right,
                bottom,
            },
            0,
        );
    }
    InvalidateRect(hwnd, &tag(first, w, h), 0);
    InvalidateRect(hwnd, &tag(last, w, h), 0);
}
unsafe fn paint_box(dc: HDC, r: &RECT, color: u32) {
    let brush = CreateSolidBrush(color);
    FillRect(dc, r, brush);
    DeleteObject(brush);
}
const CLEAR: u32 = 0x0000ff;
unsafe extern "system" fn proc(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(w, &mut ps);
            let mut client = RECT::default();
            GetClientRect(w, &mut client);
            paint_box(dc, &ps.rcPaint, 0x24180f);
            let d = DRAG.get();
            let (mut rect, label) = if let Some(start) = d.origin {
                let r = bounds(start, d.now);
                paint_box(
                    dc,
                    &RECT {
                        left: r.left - 3,
                        top: r.top - 3,
                        right: r.right + 3,
                        bottom: r.bottom + 3,
                    },
                    0xe7ed58,
                );
                paint_box(dc, &r, CLEAR);
                (
                    tag(r, client.right, client.bottom),
                    format!("{} × {} px", r.right - r.left, r.bottom - r.top),
                )
            } else {
                let mut pt = POINT::default();
                GetCursorPos(&mut pt);
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as _,
                    ..Default::default()
                };
                GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut info);
                let mut anchor = POINT {
                    x: (info.rcMonitor.left + info.rcMonitor.right) / 2,
                    y: info.rcMonitor.top + 34,
                };
                ScreenToClient(w, &mut anchor);
                (
                    RECT {
                        left: anchor.x - 200,
                        top: anchor.y,
                        right: anchor.x + 200,
                        bottom: anchor.y + 40,
                    },
                    "拖动鼠标框选截图   ·   右键或 Esc 取消".to_string(),
                )
            };
            paint_box(dc, &rect, 0x291c12);
            SetBkMode(dc, TRANSPARENT as _);
            SetTextColor(dc, 0xffffff);
            let label: Vec<_> = label.encode_utf16().collect();
            DrawTextW(
                dc,
                label.as_ptr(),
                label.len() as _,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            EndPaint(w, &ps);
            0
        }
        _ => DefWindowProcW(w, m, a, b),
    }
}
pub fn pick() -> Result<Option<RECT>, String> {
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        let class = windows_sys::w!("SumiAreaSelector");
        let wc = WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(proc),
            lpszClassName: class,
            hCursor: LoadCursorW(null_mut(), IDC_CROSS),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let (x, y, w, h) = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        );
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            class,
            WS_POPUP,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return Err("无法创建截图选区".into());
        }
        if SetLayeredWindowAttributes(hwnd, CLEAR, 116, LWA_ALPHA | LWA_COLORKEY) == 0 {
            DestroyWindow(hwnd);
            return Err("无法显示截图选区".into());
        }
        DRAG.set(Drag::default());
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        UpdateWindow(hwnd);
        SetTimer(hwnd, 1, 50, None);
        let mut msg = MSG::default();
        let mut out = None;
        let mut active = false;
        let mut last_paint = std::time::Instant::now();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if IsWindow(hwnd) == 0 {
                break;
            }
            if GetForegroundWindow() == hwnd {
                active = true
            }
            if active && GetForegroundWindow() != hwnd {
                break;
            }
            if GetAsyncKeyState(VK_ESCAPE as i32) < 0 {
                break;
            }
            if msg.hwnd == hwnd {
                let old = DRAG.get();
                let mut d = old;
                let p = POINT {
                    x: (msg.pt.x - x).clamp(0, w),
                    y: (msg.pt.y - y).clamp(0, h),
                };
                match msg.message {
                    WM_CLOSE | WM_RBUTTONDOWN => break,
                    WM_KEYDOWN if msg.wParam == VK_ESCAPE as usize => break,
                    WM_LBUTTONDOWN => {
                        SetCapture(hwnd);
                        d.origin = Some(p);
                        d.now = p;
                    }
                    WM_MOUSEMOVE if d.origin.is_some() => {
                        d.now = p;
                    }
                    WM_LBUTTONUP if d.origin.is_some() => {
                        let mut r = bounds(d.origin.unwrap(), p);
                        if r.right - r.left >= 2 && r.bottom - r.top >= 2 {
                            r.left += x;
                            r.right += x;
                            r.top += y;
                            r.bottom += y;
                            out = Some(r);
                            break;
                        }
                        ReleaseCapture();
                        d.origin = None;
                    }
                    _ => {
                        DispatchMessageW(&msg);
                        continue;
                    }
                }
                DRAG.set(d);
                damage(hwnd, old, d, w, h);
                // High-rate mice can keep low-priority WM_PAINT queued. Flush pending
                // dirty strips if the message loop has been busy for a frame.
                if last_paint.elapsed() >= std::time::Duration::from_millis(8) {
                    UpdateWindow(hwnd);
                    last_paint = std::time::Instant::now();
                }
            } else {
                DispatchMessageW(&msg);
            }
        }
        ReleaseCapture();
        ShowWindow(hwnd, SW_HIDE);
        DestroyWindow(hwnd);
        DwmFlush();
        Ok(out)
    }
}
