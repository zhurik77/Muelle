//! Native, opaque desktop canvas. DWM composes live frames on top of it.
use super::layout::Rect;
use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
    core::{Result, w},
};

pub(super) const WHITE: u32 = 0xf5f8ff;
pub(super) const DIM: u32 = 0xb6c4df;
pub(super) const BLUE: u32 = 0x5ca7ff;
pub(super) const DARK: u32 = 0x192334;

pub(super) struct Canvas {
    target: ID2D1HwndRenderTarget,
    brush: ID2D1SolidColorBrush,
    fonts: [IDWriteTextFormat; 3],
    icons: HashMap<String, Option<ID2D1Bitmap>>,
    pub scale: f32,
}

fn bounds(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x as f32,
        top: r.y as f32,
        right: (r.x + r.w) as f32,
        bottom: (r.y + r.h) as f32,
    }
}
fn color(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let [_, r, g, b] = rgb.to_be_bytes();
    D2D1_COLOR_F {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a,
    }
}
impl Rect {
    pub fn pad(self, d: i32) -> Self {
        Self {
            x: self.x - d,
            y: self.y - d,
            w: self.w + 2 * d,
            h: self.h + 2 * d,
        }
    }
    pub fn native(self) -> windows::Win32::Foundation::RECT {
        windows::Win32::Foundation::RECT {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

impl Canvas {
    pub fn new(hwnd: HWND, w: i32, h: i32, scale: f32) -> Result<Self> {
        // SAFETY: HWND and all resources are private to the overview's STA.
        unsafe {
            let f: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = f.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    dpiX: 96.,
                    dpiY: 96.,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd,
                    pixelSize: D2D_SIZE_U {
                        width: w as u32,
                        height: h as u32,
                    },
                    ..Default::default()
                },
            )?;
            let brush = target.CreateSolidColorBrush(&color(WHITE, 1.), None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let font = |size: f32, weight| -> Result<IDWriteTextFormat> {
                let format = write.CreateTextFormat(
                    w!("Segoe UI Variable Text"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size * scale,
                    w!(""),
                )?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                format.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &write.CreateEllipsisTrimmingSign(&format)?,
                )?;
                Ok(format)
            };
            let fonts = [
                font(12., DWRITE_FONT_WEIGHT_MEDIUM)?,
                font(14., DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                font(19., DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            ];
            Ok(Self {
                target,
                brush,
                fonts,
                icons: HashMap::new(),
                scale,
            })
        }
    }
    pub fn px(&self, n: f32) -> i32 {
        (n * self.scale).round() as i32
    }
    pub fn begin(&self, w: i32, h: i32) {
        // SAFETY: Called once per frame before end, on the host's UI thread.
        unsafe {
            self.target.BeginDraw();
            self.target.Clear(Some(&color(0x10182a, 1.)));
            // A diffuse blue halo leaves dark corners for the overview's controls.
            for i in 0..24 {
                let t = 1. - i as f32 / 30.;
                let ellipse = D2D1_ELLIPSE {
                    point: windows_numerics::Vector2::new(w as f32 * 0.52, h as f32 * 0.36),
                    radiusX: w as f32 * t * 0.79,
                    radiusY: h as f32 * t * 0.92,
                };
                self.brush.SetColor(&color(0x587ca4, 0.015));
                self.target.FillEllipse(&ellipse, &self.brush);
            }
        }
    }
    pub fn end(&self) -> Result<()> {
        // SAFETY: Paired with begin.
        unsafe { self.target.EndDraw(None, None) }
    }
    pub fn panel(&self, r: Rect, radius: f32, c: u32, opacity: f32) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        // SAFETY: No draw calls retain the stack rectangle.
        unsafe {
            self.brush.SetColor(&color(c, opacity));
            self.target.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: bounds(r),
                    radiusX: radius * self.scale,
                    radiusY: radius * self.scale,
                },
                &self.brush,
            );
        }
    }
    pub fn text(&self, label: &str, r: Rect, size: usize, c: u32) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        // SAFETY: DrawText copies the UTF-16 slice synchronously.
        unsafe {
            self.brush.SetColor(&color(c, 1.));
            self.target.DrawText(
                &label.encode_utf16().collect::<Vec<_>>(),
                &self.fonts[size],
                &bounds(r),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    pub fn icon(&mut self, app: &str, r: Rect) {
        let size = self.px(24.) as u32;
        // SAFETY: The buffer has exactly four premultiplied bytes per pixel.
        unsafe {
            let bitmap = self.icons.entry(app.to_owned()).or_insert_with(|| {
                let image = muelle_shell::icons::load_icon(app, size).ok()?;
                let (width, height) = (image.width, image.height);
                if width == 0
                    || height == 0
                    || width > 1024
                    || height > 1024
                    || image.bgra.len() != (width * height * 4) as usize
                {
                    return None;
                }
                self.target
                    .CreateBitmap(
                        D2D_SIZE_U { width, height },
                        Some(image.bgra.as_ptr().cast()),
                        4 * width,
                        &D2D1_BITMAP_PROPERTIES {
                            pixelFormat: D2D1_PIXEL_FORMAT {
                                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                            },
                            dpiX: 96.,
                            dpiY: 96.,
                        },
                    )
                    .ok()
            });
            if let Some(bitmap) = bitmap.as_ref() {
                self.target.DrawBitmap(
                    bitmap,
                    Some(&bounds(r)),
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        }
    }
}
