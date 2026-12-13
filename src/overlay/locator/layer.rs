//! 定位期间临时创建的穿透层。它位于光标后方，既不接收输入也不改变窗口焦点。
use super::{arrow::Frame, Locator, LocatorEffect};
use crate::overlay::surface::{alpha_byte, over, premultiply, Surface};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos,
    UpdateLayeredWindow, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, ULW_ALPHA,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

pub(super) struct Layer {
    hwnd: HWND,
    monitor: RECT,
    cursor_height: f32,
    last_arrow: Option<Frame>,
    surface: Option<Surface>,
    last: Option<((i32, i32), u8)>,
}

impl Layer {
    pub(super) fn new((x, y): (i32, i32), cursor_height: f64) -> Option<Self> {
        unsafe {
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return None;
            }
            let module = GetModuleHandleW(null());
            let name = windows_sys::w!("CurosuLocator");
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.hInstance = module;
            class.lpszClassName = name;
            class.lpfnWndProc = Some(DefWindowProcW);
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST,
                name,
                null(),
                WS_POPUP,
                x,
                y,
                1,
                1,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if hwnd.is_null() {
                return None;
            }
            Some(Self {
                hwnd,
                monitor: info.rcMonitor,
                cursor_height: cursor_height as f32,
                last_arrow: None,
                surface: None,
                last: None,
            })
        }
    }

    pub(super) fn present(
        &mut self,
        cursor: HWND,
        locator: &Locator,
        position: (i32, i32),
        dpi: f64,
        now: f64,
    ) -> bool {
        // 采样与提交之间可能换屏。下一帧按新显示器重建。
        if !(self.monitor.left..self.monitor.right).contains(&position.0)
            || !(self.monitor.top..self.monitor.bottom).contains(&position.1)
        {
            return false;
        }
        let alpha = alpha_byte(locator.intensity() as f32) as u8;
        let region = match locator.effect {
            LocatorEffect::Arrow => {
                let frame = locator.arrow.frame(
                    self.monitor,
                    position,
                    dpi as f32,
                    self.cursor_height,
                    self.last_arrow.as_ref(),
                );
                if self.last == Some((position, alpha)) && self.last_arrow == Some(frame) {
                    return true;
                }
                self.last_arrow = Some(frame);
                local_region(self.monitor, frame.bounds(position))
            }
            LocatorEffect::Trail => {
                let Some(bounds) = locator.trail.bounds(dpi) else {
                    return false;
                };
                local_region(self.monitor, bounds)
            }
            _ if self.last == Some((position, alpha)) => return true,
            _ => self.monitor,
        };
        let (w, h) = (region.right - region.left, region.bottom - region.top);
        let origin = (region.left, region.top);
        let point = (position.0 - origin.0, position.1 - origin.1);
        if self.surface.as_ref().is_none_or(|s| s.w != w || s.h != h) {
            self.surface = unsafe { Surface::new(w, h) };
        }
        let Some(surface) = &mut self.surface else {
            return false;
        };
        if let Some(arrow) = self.last_arrow {
            arrow.draw(surface, point);
        } else if locator.effect == LocatorEffect::Trail {
            let pixels = surface.pixels();
            pixels.fill(0);
            locator.trail.draw(pixels, (w, h), origin, dpi, now);
        } else if self.last.is_none_or(|(p, _)| p != position) {
            let previous = self.last.map(|(p, _)| (p.0 - origin.0, p.1 - origin.1));
            draw_guide(
                surface,
                locator.effect,
                previous,
                point,
                dpi as f32,
                (self.cursor_height + 10.0).max(42.0),
            );
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            if UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &POINT {
                    x: origin.0,
                    y: origin.1,
                },
                &SIZE { cx: w, cy: h },
                surface.dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            ) == 0
            {
                return false;
            }
            if self.last.is_none()
                && SetWindowPos(
                    self.hwnd,
                    cursor,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW,
                ) == 0
            {
                return false;
            }
        }
        self.last = Some((position, alpha));
        true
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

// 烟迹和箭头只更新局部区域，尺寸按块取整，避免每移动一个像素就重建 DIB。
fn local_region(monitor: RECT, (l, t, r, b): (i32, i32, i32, i32)) -> RECT {
    let w = ((r - l + 127) / 128 * 128).min(monitor.right - monitor.left);
    let h = ((b - t + 127) / 128 * 128).min(monitor.bottom - monitor.top);
    let left = (l + (r - l - w) / 2).clamp(monitor.left, monitor.right - w);
    let top = (t + (b - t - h) / 2).clamp(monitor.top, monitor.bottom - h);
    RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

fn draw_guide(
    surface: &mut Surface,
    effect: LocatorEffect,
    previous: Option<(i32, i32)>,
    point: (i32, i32),
    dpi: f32,
    ring_radius: f32,
) {
    let (w, h) = (surface.w, surface.h);
    let pixels = surface.pixels();
    let spot = effect == LocatorEffect::Spotlight;
    let bg = if spot { premultiply(0x100d1d, 167) } else { 0 };
    let radius = ((if spot { 120.0 } else { ring_radius + 6.0 }) * dpi).ceil() as i32;
    // 初帧铺底。之后只擦掉上一帧的圆和两条轴线，避免整屏逐像素计算。
    if let Some((x, y)) = previous {
        for row in (y - radius).max(0)..(y + radius + 1).min(h) {
            let left = (x - radius).max(0);
            let right = (x + radius + 1).min(w);
            pixels[(row * w + left) as usize..(row * w + right) as usize].fill(bg);
        }
        if !spot {
            axes(pixels, (w, h), (x, y), (4.0 * dpi).ceil() as i32, |_| 0);
        }
    } else {
        pixels.fill(bg);
    }
    let (x, y) = point;
    if !spot {
        axes(pixels, (w, h), point, (4.0 * dpi).ceil() as i32, |offset| {
            let d = offset.abs() as f32 / dpi;
            let mut color = premultiply(
                0x21142e,
                alpha_byte(((3.4 - d) * dpi).clamp(0.0, 1.0) * 0.75),
            );
            over(&mut color, 0xff69ac, ((1.7 - d) * dpi).clamp(0.0, 1.0));
            over(&mut color, 0xffffff, ((0.8 - d) * dpi).clamp(0.0, 1.0));
            color
        });
    }
    for row in (y - radius).max(0)..(y + radius + 1).min(h) {
        let dy = (row - y) as f32 / dpi;
        for col in (x - radius).max(0)..(x + radius + 1).min(w) {
            let dx = (col - x) as f32 / dpi;
            let r = (dx * dx + dy * dy).sqrt();
            let pixel = &mut pixels[(row * w + col) as usize];
            if spot {
                let t = ((r - 86.0) / 32.0).clamp(0.0, 1.0);
                *pixel = premultiply(0x100d1d, (167.0 * t * t * (3.0 - 2.0 * t)).round() as u32);
                over(
                    pixel,
                    0xffcce5,
                    (1.5 - (r - 100.0).abs() * dpi).clamp(0.0, 1.0) * 0.9,
                );
            } else if r < ring_radius + 5.0 {
                let d = (r - ring_radius).abs();
                *pixel = premultiply(
                    0x21142e,
                    alpha_byte(((3.4 - d) * dpi).clamp(0.0, 1.0) * 0.8),
                );
                over(pixel, 0xff69ac, ((2.0 - d) * dpi).clamp(0.0, 1.0));
                over(pixel, 0xffffff, ((0.95 - d) * dpi).clamp(0.0, 1.0));
            }
        }
    }
}

fn axes(
    pixels: &mut [u32],
    (w, h): (i32, i32),
    (x, y): (i32, i32),
    extent: i32,
    color: impl Fn(i32) -> u32,
) {
    for offset in -extent..=extent {
        let pixel = color(offset);
        if (0..w).contains(&(x + offset)) {
            for row in pixels.chunks_exact_mut(w as usize) {
                row[(x + offset) as usize] = pixel;
            }
        }
        if (0..h).contains(&(y + offset)) {
            let start = ((y + offset) * w) as usize;
            pixels[start..start + w as usize].fill(pixel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_clears_the_previous_location_at_every_edge() {
        for effect in [LocatorEffect::Spotlight, LocatorEffect::Crosshair] {
            let mut surface = unsafe { Surface::new(540, 360) }.unwrap();
            let mut previous = None;
            for point in [(0, 0), (539, 359), (0, 359), (539, 0), (270, 180)] {
                draw_guide(&mut surface, effect, previous, point, 1.5, 52.5);
                let mut fresh = unsafe { Surface::new(540, 360) }.unwrap();
                draw_guide(&mut fresh, effect, None, point, 1.5, 52.5);
                assert!(surface.pixels() == fresh.pixels());
                assert_eq!(surface.pixels()[(point.1 * 540 + point.0) as usize], 0);
                previous = Some(point);
            }
            let pixels = surface.pixels();
            if effect == LocatorEffect::Spotlight {
                assert_eq!(pixels[0] >> 24, 167);
                assert_eq!(pixels[180 * 540 + 370], 0);
            } else {
                assert_eq!(pixels[0], 0);
                assert!(pixels[180 * 540] >> 24 > 220);
                assert!(pixels[270] >> 24 > 220);
            }
        }
    }

    #[test]
    fn trail_stays_on_the_active_monitor_with_negative_coordinates() {
        let monitor = RECT {
            left: -1920,
            top: -560,
            right: 0,
            bottom: 520,
        };
        let r = local_region(monitor, (-1930, 440, -1710, 538));
        assert_eq!((r.left, r.bottom), (-1920, 520));
        assert!(r.right >= -1710 && r.top <= 440);
        let r = local_region(monitor, (-2600, -800, 320, 625));
        assert_eq!((r.left, r.top, r.right, r.bottom), (-1920, -560, 0, 520));
    }
}
