//! 供分层窗口直接绘制的自顶向下 32 位 DIB，颜色采用预乘 ARGB。
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, HGDIOBJ,
};

pub(super) struct Surface {
    pub(super) dc: HDC,
    bitmap: HGDIOBJ,
    previous: HGDIOBJ,
    bits: *mut u32,
    pub(super) w: i32,
    pub(super) h: i32,
}

impl Surface {
    pub(super) unsafe fn new(w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            return None;
        }
        let previous = SelectObject(dc, bitmap);
        if previous.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return None;
        }
        Some(Self {
            dc,
            bitmap,
            previous,
            bits: bits.cast(),
            w,
            h,
        })
    }

    pub(super) fn pixels(&mut self) -> &mut [u32] {
        // The selected top-down, 32-bit DIB is valid until this surface is dropped.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize) }
    }

    /// 直接借用 32 位 DIB。写入 tiny-skia 时颜色需按 Windows 的 BGRA 顺序传入。
    pub(super) fn pixmap(&mut self) -> tiny_skia::PixmapMut<'_> {
        let (w, h) = (self.w as u32, self.h as u32);
        let pixels = self.pixels();
        // 每行恰好 w 个 u32，字节视图与原像素独占借用同一段内存。
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(
                pixels.as_mut_ptr().cast(),
                std::mem::size_of_val(pixels),
            )
        };
        tiny_skia::PixmapMut::from_bytes(bytes, w, h).expect("valid 32-bit DIB")
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

pub(super) fn alpha_byte(value: f32) -> u32 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u32
}

pub(super) fn premultiply(rgb: u32, alpha: u32) -> u32 {
    let red_blue = ((rgb & 0x00ff00ff) * alpha + 0x00800080) >> 8;
    let green = ((rgb & 0x0000ff00) * alpha + 0x00008000) >> 8;
    (alpha << 24) | (red_blue & 0x00ff00ff) | (green & 0x0000ff00)
}

pub(super) fn over(pixel: &mut u32, rgb: u32, opacity: f32) {
    let alpha = alpha_byte(opacity);
    if alpha == 0 {
        return;
    }
    let dest_alpha = ((*pixel >> 24) * (255 - alpha) + 127) / 255;
    let dest = premultiply(*pixel & 0x00ffffff, 255 - alpha) & 0x00ffffff;
    *pixel = premultiply(rgb, alpha) + dest + (dest_alpha << 24);
}

pub(super) struct Raster<'a> {
    pub(super) buf: &'a mut [u32],
    pub(super) w: i32,
    pub(super) h: i32,
}
