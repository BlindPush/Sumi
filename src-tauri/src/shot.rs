use base64::{engine::general_purpose::STANDARD, Engine};
use std::sync::atomic::AtomicBool;
use std::{
    collections::HashMap,
    ptr::null_mut,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
};
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};
pub static PICKING: AtomicBool = AtomicBool::new(false);
pub type Pins = Mutex<HashMap<String, String>>;
static SEQ: AtomicUsize = AtomicUsize::new(1);
#[tauri::command]
pub async fn capture(window: WebviewWindow) -> Result<Response, String> {
    if PICKING.swap(true, Ordering::SeqCst) {
        return Ok(Response::new(Vec::<u8>::new()));
    }
    crate::selection::dismiss();
    let visible = window.is_visible().unwrap_or(false);
    if visible {
        let _ = window.hide();
    }
    // Wait for the compositor instead of sleeping 130 ms on every shot.
    unsafe {
        windows_sys::Win32::Graphics::Dwm::DwmFlush();
    }
    let res =
        tauri::async_runtime::spawn_blocking(|| crate::region::pick()?.map(desktop).transpose())
            .await
            .map_err(|e| e.to_string())
            .and_then(|x| x);
    PICKING.store(false, Ordering::SeqCst);
    if visible && !matches!(res, Ok(Some(_))) {
        crate::desktop::show(window.app_handle());
    }
    res.map(|v| Response::new(v.unwrap_or_default()))
}
fn desktop(r: RECT) -> Result<Vec<u8>, String> {
    let (w, h, mut buf) = unsafe {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 || w as i64 * h as i64 > 50_000_000 {
            return Err("不支持此屏幕尺寸".into());
        }
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return Err("无法获取桌面".into());
        }
        let mem = CreateCompatibleDC(screen);
        let bm = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bm);
        let copied = BitBlt(mem, 0, 0, w, h, screen, r.left, r.top, SRCCOPY | CAPTUREBLT);
        SelectObject(mem, old);
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as _,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize + 8];
        let rows = GetDIBits(
            mem,
            bm,
            0,
            h as _,
            buf[8..].as_mut_ptr().cast(),
            &mut bi,
            DIB_RGB_COLORS,
        );
        DeleteObject(bm);
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);
        if copied == 0 || rows != h {
            return Err("无法截取该屏幕".into());
        }
        (w as u32, h as u32, buf)
    };
    // Native IPC response: width and height in little-endian u32 followed by RGBA8.
    buf[..4].copy_from_slice(&w.to_le_bytes());
    buf[4..8].copy_from_slice(&h.to_le_bytes());
    for p in buf[8..].chunks_exact_mut(4) {
        p.swap(0, 2);
        p[3] = 255;
    }
    Ok(buf)
}
fn png(data: &str) -> Result<Vec<u8>, String> {
    if data.len() > 128 * 1024 * 1024 {
        return Err("图片过大".into());
    }
    STANDARD
        .decode(
            data.strip_prefix("data:image/png;base64,")
                .ok_or("无效的 PNG 图片")?,
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn export_png(data: String, copy: bool) -> Result<bool, String> {
    let bytes = png(&data)?;
    if copy {
        let im = image::load_from_memory(&bytes)
            .map_err(|e| e.to_string())?
            .into_rgba8();
        let img = arboard::ImageData {
            width: im.width() as _,
            height: im.height() as _,
            bytes: im.into_raw().into(),
        };
        arboard::Clipboard::new()
            .and_then(|mut c| c.set_image(img))
            .map_err(|e| e.to_string())?;
    } else {
        let Some(file) = rfd::AsyncFileDialog::new()
            .set_file_name("Sumi.png")
            .add_filter("PNG", &["png"])
            .save_file()
            .await
        else {
            return Ok(false);
        };
        file.write(&bytes).await.map_err(|e| e.to_string())?;
    }
    Ok(true)
}
#[tauri::command]
pub async fn ocr(data: String) -> Result<String, String> {
    use windows::{
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
    };
    let mut image = image::load_from_memory(&png(&data)?)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    for pix in image.pixels_mut() {
        pix.0.swap(0, 2)
    }
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    // Run WinRT on a worker thread and balance every successful initialization.
    let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let run = || -> windows::core::Result<String> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(image.as_raw())?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &writer.DetachBuffer()?,
            BitmapPixelFormat::Bgra8,
            image.width() as i32,
            image.height() as i32,
        )?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let lines = engine.RecognizeAsync(&bitmap)?.get()?.Lines()?;
        let mut text = Vec::new();
        for i in 0..lines.Size()? {
            text.push(lines.GetAt(i)?.Text()?.to_string());
        }
        Ok(text.join("\n"))
    };
    let result = run();
    if initialized {
        unsafe { RoUninitialize() }
    }
    result.map_err(|e| format!("识别失败，请安装 Windows OCR 语言包或缩小图片。{e}"))
}
#[tauri::command]
pub async fn pin(app: AppHandle, data: String, width: f64, height: f64) -> Result<(), String> {
    let label = format!("pin-{}", SEQ.fetch_add(1, Ordering::Relaxed));
    let scale = (750.0 / width).min(500.0 / height).min(1.0);
    let state = app.state::<Pins>();
    state.lock().unwrap().insert(label.clone(), data);
    let result = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("index.html".into()))
        .title("速墨贴图")
        .inner_size((width * scale).max(110.), (height * scale).max(70.))
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .center()
        .build();
    if let Err(e) = result {
        state.lock().unwrap().remove(&label);
        return Err(e.to_string());
    }
    Ok(())
}
#[tauri::command]
pub fn pinned(window: WebviewWindow, state: State<Pins>) -> Option<String> {
    state.lock().unwrap().remove(window.label())
}
