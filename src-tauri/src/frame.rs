// Clip the actual Win32 backdrop at the content boundary, including after DPI changes.
use std::mem::size_of;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::{Dwm::*, Gdi::*},
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

pub fn configure(hwnd: HWND) {
    // Older versions of Windows ignore the unsupported border/corner attributes.
    for (attr, value) in [
        (DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED as u32),
        (DWMWA_BORDER_COLOR, 0xfffffffe_u32), // DWMWA_COLOR_NONE
        (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND as u32),
    ] {
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attr as u32,
                (&value as *const u32).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
    clip(hwnd);
}

pub fn clip(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd) != 0 {
            return;
        }
        let mut outer = RECT::default();
        let mut client = RECT::default();
        let mut origin = POINT::default();
        if GetWindowRect(hwnd, &mut outer) == 0
            || GetClientRect(hwnd, &mut client) == 0
            || ClientToScreen(hwnd, &mut origin) == 0
            || client.right < 1
            || client.bottom < 1
        {
            return;
        }
        let x = origin.x - outer.left;
        let y = origin.y - outer.top;
        let dpi = GetDpiForWindow(hwnd);
        let diameter = super::geometry::corner_diameter(dpi, client.right, client.bottom);
        let shape = CreateRoundRectRgn(
            x,
            y,
            x + client.right + 1,
            y + client.bottom + 1,
            diameter,
            diameter,
        );
        if shape.is_null() {
            return;
        }
        // SetWindowRgn can cause a further resize event. Do not reapply the same region.
        let old = CreateRectRgn(0, 0, 0, 0);
        if old.is_null() {
            DeleteObject(shape);
            return;
        }
        let unchanged = GetWindowRgn(hwnd, old) != 0 && EqualRgn(shape, old) != 0;
        DeleteObject(old);
        // The OS takes ownership only when SetWindowRgn succeeds.
        if unchanged || SetWindowRgn(hwnd, shape, 1) == 0 {
            DeleteObject(shape);
        }
    }
}
