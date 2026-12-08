mod scene;

use scene::Scene;
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, RegisterClassW, SetTimer,
    SetWindowLongPtrW, ShowWindow, SystemParametersInfoW, UpdateLayeredWindow, GWLP_USERDATA,
    SPI_GETCLIENTAREAANIMATION, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_DISPLAYCHANGE, WM_NCDESTROY,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const SOUND: &[u8] = include_bytes!("../../assets/medal-get.wav");
const HOLD_MS: f32 = 7600.0;
const FADE_MS: f32 = 240.0;
const FADE_IN_MS: f32 = 200.0;

struct Popup {
    monitor: RECT,
    scene: Scene,
    started: Instant,
    reduce_motion: bool,
    scene_settled: bool,
    opacity: u8,
}

impl Popup {
    unsafe fn present(&mut self, hwnd: HWND, age: f32) -> bool {
        let opacity =
            scene::ease(age / FADE_IN_MS) * (1.0 - scene::ease((age - HOLD_MS) / FADE_MS));
        let alpha = (opacity * 255.0).round() as u8;
        if !self.scene_settled {
            self.scene.draw(age, self.reduce_motion);
            self.scene_settled = self.reduce_motion || age >= scene::REVEAL_MS;
        } else if alpha == self.opacity {
            return true;
        }
        self.opacity = alpha;
        let dest = POINT {
            x: self.monitor.left,
            y: self.monitor.top,
        };
        let size = SIZE {
            cx: self.monitor.right - self.monitor.left,
            cy: self.monitor.bottom - self.monitor.top,
        };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &dest,
            &size,
            self.scene.dc(),
            &origin,
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }
}

pub(super) fn show(position: (i32, i32), laps: u32, caption: &str) {
    unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: position.0,
                y: position.1,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let monitor = info.rcMonitor;
        let (width, height) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
        let Some(scene) = Scene::new(width, height, laps, caption) else {
            return;
        };
        let mut animations = 1i32;
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut animations as *mut i32).cast(),
            0,
        );

        let module = GetModuleHandleW(null());
        let name = windows_sys::w!("CurosuAchievement");
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.hInstance = module;
        class.lpszClassName = name;
        class.lpfnWndProc = Some(popup_proc);
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            name,
            windows_sys::w!("Curosu · Hamster Wheel"),
            WS_POPUP,
            monitor.left,
            monitor.top,
            width,
            height,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let mut popup = Box::new(Popup {
            monitor,
            scene,
            started: Instant::now(),
            reduce_motion: animations == 0,
            scene_settled: false,
            opacity: 0,
        });
        if !popup.present(hwnd, 0.0) {
            DestroyWindow(hwnd);
            return;
        }
        popup.started = Instant::now();
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(popup) as isize);
        if SetTimer(hwnd, 1, 16, None) == 0 {
            DestroyWindow(hwnd);
            return;
        }
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        PlaySoundW(
            SOUND.as_ptr().cast(),
            null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

unsafe extern "system" fn popup_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Popup;
    if raw.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    match msg {
        WM_TIMER => {
            let popup = &mut *raw;
            let age = popup.started.elapsed().as_secs_f32() * 1000.0;
            if age >= HOLD_MS + FADE_MS || !popup.present(hwnd, age) {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DISPLAYCHANGE => {
            DestroyWindow(hwnd);
            0
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(raw));
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
