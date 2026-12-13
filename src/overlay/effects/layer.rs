//! 小面积特效层。始终排在主光标之后，不抢焦点，且不接收鼠标输入。
use super::super::surface::Surface;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos,
    UpdateLayeredWindow, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, ULW_ALPHA,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

#[derive(Default)]
pub(crate) struct Layer {
    hwnd: HWND,
    surface: Option<Surface>,
}

impl Layer {
    fn create() -> HWND {
        unsafe {
            let class = WNDCLASSW {
                hInstance: GetModuleHandleW(null()),
                lpszClassName: windows_sys::w!("CurosuEffect"),
                lpfnWndProc: Some(DefWindowProcW),
                ..std::mem::zeroed()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST,
                class.lpszClassName,
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                class.hInstance,
                null(),
            )
        }
    }

    pub(crate) fn present(
        &mut self,
        cursor: HWND,
        (x, y): (i32, i32),
        (w, h): (i32, i32),
        draw: impl FnOnce(&mut Surface),
    ) {
        let first = self.hwnd.is_null();
        if first {
            self.hwnd = Self::create();
            if self.hwnd.is_null() {
                return;
            }
        }
        if self.surface.as_ref().is_none_or(|s| (s.w, s.h) != (w, h)) {
            self.surface = unsafe { Surface::new(w, h) };
        }
        let Some(surface) = &mut self.surface else {
            self.hide();
            return;
        };
        surface.pixels().fill(0);
        draw(surface);

        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            if UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &POINT { x, y },
                &SIZE { cx: w, cy: h },
                surface.dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            ) == 0
                || (first
                    && SetWindowPos(
                        self.hwnd,
                        cursor,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW,
                    ) == 0)
            {
                self.hide();
            }
        }
    }

    pub(crate) fn hide(&mut self) {
        if !self.hwnd.is_null() {
            unsafe { DestroyWindow(self.hwnd) };
            self.hwnd = null_mut();
        }
        self.surface = None;
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        self.hide();
    }
}
