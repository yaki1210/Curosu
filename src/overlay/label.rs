//! 覆盖层共用的 Torus 字体与抗锯齿文字遮罩。只在文案或 DPI 改变时生成。
use super::surface::{over, Raster, Surface};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    AddFontMemResourceEx, CreateFontW, DeleteObject, DrawTextW, GdiFlush, SelectObject, SetBkMode,
    SetTextColor, ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DT_CALCRECT, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, OUT_DEFAULT_PRECIS,
    TRANSPARENT,
};

// GDI 的内存字体只在当前进程内可见，进程退出时自动释放。
fn font_face(text: &str) -> *const u16 {
    static TORUS: OnceLock<bool> = OnceLock::new();
    if text.is_ascii()
        && *TORUS.get_or_init(|| {
            let bytes = include_bytes!("../../assets/Torus-Regular.otf");
            let mut count = 0;
            unsafe {
                !AddFontMemResourceEx(
                    bytes.as_ptr().cast(),
                    bytes.len() as u32,
                    std::ptr::null(),
                    &raw mut count,
                )
                .is_null()
                    && count != 0
            }
        })
    {
        windows_sys::w!("Torus")
    } else {
        windows_sys::w!("Microsoft YaHei UI")
    }
}

pub(super) struct Label {
    pub(super) mask: Vec<u8>,
    pub(super) w: i32,
    h: i32,
    color: u32,
}

impl Label {
    pub(super) unsafe fn new(
        text: &str,
        w: i32,
        size: i32,
        weight: i32,
        color: u32,
    ) -> Option<Self> {
        let h = (size * 3 / 2).max(1);
        let mut surface = Surface::new(w, h)?;
        surface.pixels().fill(0);
        let dc = surface.dc;
        let face = font_face(text);
        let text: Vec<u16> = text.encode_utf16().collect();
        // 依据实际字体测量长标题。缩小字号时保留原行高，让短标题和长标题居中对齐。
        let mut size = size.max(1);
        let available = (w - 4).max(1);
        let (font, previous) = loop {
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                OUT_DEFAULT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                ANTIALIASED_QUALITY.into(),
                DEFAULT_PITCH.into(),
                face,
            );
            if font.is_null() {
                return None;
            }
            let previous = SelectObject(dc, font);
            let mut bounds: RECT = std::mem::zeroed();
            DrawTextW(
                dc,
                text.as_ptr(),
                text.len() as i32,
                &mut bounds,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            if bounds.right <= available || size == 1 {
                break (font, previous);
            }
            SelectObject(dc, previous);
            DeleteObject(font);
            size = (size * available / bounds.right).max(1);
        };
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00ffffff);
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut rect,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        GdiFlush();
        SelectObject(dc, previous);
        DeleteObject(font);
        let mask = surface.pixels().iter().map(|p| (p >> 8) as u8).collect();
        Some(Self { mask, w, h, color })
    }

    pub(super) fn draw(&self, raster: &mut Raster, x: i32, y: i32, opacity: f32) {
        let (left, top) = (x - self.w / 2, y - self.h / 2);
        if opacity <= 0.0
            || left < 0
            || top < 0
            || left + self.w > raster.w
            || top + self.h > raster.h
        {
            return;
        }
        for row in 0..self.h {
            let start = (top + row) as usize * raster.w as usize + left as usize;
            let source = row as usize * self.w as usize;
            for (pixel, &mask) in raster.buf[start..start + self.w as usize]
                .iter_mut()
                .zip(&self.mask[source..source + self.w as usize])
            {
                if mask != 0 {
                    over(pixel, self.color, f32::from(mask) * opacity / 255.0);
                }
            }
        }
    }
}
