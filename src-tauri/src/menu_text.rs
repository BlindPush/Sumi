// The layered window has a solid white interior. Draw glyphs into that opaque
// surface at final pixel size. Only the outline is made transparent afterwards.
use crate::geometry::Bar;
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
        },
    },
};

pub struct MenuText {
    size: i32,
    target: ID2D1DCRenderTarget,
    format: IDWriteTextFormat,
    ink: ID2D1SolidColorBrush,
    accent: ID2D1SolidColorBrush,
    tint: ID2D1SolidColorBrush,
}

fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a: 1.,
    }
}

impl MenuText {
    unsafe fn new(size: i32) -> Result<Self> {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        // Layout is already in physical pixels, including the per-monitor scale.
        let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.,
            dpiY: 96.,
            ..Default::default()
        })?;
        let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let format = write.CreateTextFormat(
            w!("Microsoft YaHei UI"),
            None,
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size as f32,
            w!("zh-CN"),
        )?;
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let ink = target.CreateSolidColorBrush(&rgb(20, 34, 41), None)?;
        let accent = target.CreateSolidColorBrush(&rgb(0, 93, 81), None)?;
        let tint = target.CreateSolidColorBrush(&rgb(228, 247, 241), None)?;
        Ok(Self {
            size,
            target,
            format,
            ink,
            accent,
            tint,
        })
    }

    pub unsafe fn draw(
        cache: &mut Option<Self>,
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        bar: Bar,
        items: &[(&str, &str)],
        hover: i32,
    ) -> Result<()> {
        if cache.as_ref().is_none_or(|c| c.size != bar.font_px) {
            *cache = Some(Self::new(bar.font_px)?);
        }
        let renderer = cache.as_ref().unwrap();
        let rt = &renderer.target;
        rt.BindDC(
            HDC(dc),
            &RECT {
                left: 0,
                top: 0,
                right: bar.width,
                bottom: bar.side,
            },
        )?;
        rt.BeginDraw();
        rt.Clear(Some(&rgb(255, 255, 255)));
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
        for (idx, (label, _)) in items.iter().enumerate() {
            let x = bar.item(idx as i32);
            let hot = hover == idx as i32;
            let rect = D2D_RECT_F {
                left: x as f32,
                right: (x + bar.step) as f32,
                top: 0.,
                bottom: bar.side as f32,
            };
            if hot {
                let pad = (bar.side / 10).max(2) as f32;
                let radius = (bar.side / 6) as f32;
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: rect.left + pad,
                            right: rect.right - pad,
                            top: pad,
                            bottom: rect.bottom - pad,
                        },
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &renderer.tint,
                );
            }
            let text: Vec<_> = label.encode_utf16().collect();
            let brush = if hot { &renderer.accent } else { &renderer.ink };
            rt.DrawText(
                &text,
                &renderer.format,
                &rect,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        rt.EndDraw(None, None)
    }
}
