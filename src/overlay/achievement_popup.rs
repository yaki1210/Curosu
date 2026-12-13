mod frames;
mod scene;

use super::achievement::Medal;
use frames::Frames;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, GetWindowLongPtrW,
    IsWindowVisible, PostMessageW, RegisterClassW, SetTimer, SetWindowLongPtrW, ShowWindow,
    SystemParametersInfoW, UpdateLayeredWindow, GWLP_USERDATA, SPI_GETCLIENTAREAANIMATION,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WM_APP, WM_DISPLAYCHANGE, WM_NCDESTROY, WM_TIMER, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const MSG_DISMISS: u32 = WM_APP + 8;
const SOUND: &[u8] = include_bytes!("../../assets/medal-get.wav");
const HOLD_MS: f32 = 4300.0;
const FADE_MS: f32 = 200.0;
const FADE_IN_MS: f32 = 200.0;

/// 以当前前台程序所在的显示器为准，与光标在哪块屏幕及全屏例外设置无关。
pub(super) fn foreground_fullscreen() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || !super::window_covers_monitor(hwnd) {
            return false;
        }
        let class = super::window_class_name(hwnd).unwrap_or_default();
        !super::is_shell_surface(
            &class,
            &super::window_executable_name(hwnd).unwrap_or_default(),
        )
    }
}

struct Popup {
    monitor: RECT,
    frames: Frames,
    started: Instant,
    button_held: bool,
    opacity: u8,
}

impl Popup {
    unsafe fn present(&mut self, hwnd: HWND, age: f32) -> bool {
        let opacity =
            scene::ease(age / FADE_IN_MS) * (1.0 - scene::ease((age - HOLD_MS) / FADE_MS));
        let alpha = (opacity * 255.0).round() as u8;
        let Some(redrawn) = self.frames.poll(age) else {
            return false;
        };
        if !redrawn && alpha == self.opacity && age > 0.0 {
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
            self.frames.dc(),
            &origin,
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }
}

#[derive(Clone, Copy)]
struct Request {
    position: (i32, i32),
    medal: Medal,
}

// 同一次松手可解锁多枚奖章。队首保留到窗口销毁，避免弹窗和音效互相覆盖。
thread_local! {
    static QUEUE: RefCell<VecDeque<Request>> = const { RefCell::new(VecDeque::new()) };
    static ACTIVE: Cell<HWND> = const { Cell::new(null_mut()) };
    static DISMISS_PRESS: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// 钩子与弹窗同线程。只发异步消息，避免在低层钩子中销毁窗口、释放画布或停音。
pub(super) fn on_mouse_down() {
    let hwnd = ACTIVE.get();
    if hwnd.is_null() {
        DISMISS_PRESS.set(None);
        return;
    }
    DISMISS_PRESS.set(Some(Instant::now()));
    unsafe { PostMessageW(hwnd, MSG_DISMISS, 0, 0) };
}

fn clicked_since(started: Instant, held: &mut bool, down: bool) -> bool {
    // 暂停光标或钩子失效时用轮询兜底。弹出时已经按住的键不能取消本次解锁。
    if down && !*held {
        DISMISS_PRESS.set(Some(Instant::now()));
    }
    *held = down;
    DISMISS_PRESS.get().is_some_and(|press| press >= started)
}

pub(super) fn show(position: (i32, i32), medal: Medal) {
    if enqueue(position, medal, foreground_fullscreen()) {
        start_queued();
    }
}

/// 返回是否需要立即启动队首的弹窗。
fn enqueue(position: (i32, i32), medal: Medal, fullscreen: bool) -> bool {
    // 已有弹窗时，新奖章不会立即进入 start_queued，入队前也要检查全屏。
    if fullscreen {
        return false;
    }
    QUEUE.with_borrow_mut(|queue| {
        queue.push_back(Request { position, medal });
        queue.len() == 1
    })
}

fn consumes_dismissal() -> bool {
    // 弹窗穿透，按下取消时松手可能点中背后的奖章。下一次按下立即解除限制，
    // 无钩子时也只忽略这次松手产生的一条重播请求。
    DISMISS_PRESS
        .take()
        .is_some_and(|press| press.elapsed() < Duration::from_secs(1))
}

pub(super) fn replay(position: (i32, i32), medal: Medal) {
    if !consumes_dismissal() && QUEUE.with_borrow(VecDeque::is_empty) {
        show(position, medal);
    }
}

fn discard_notifications() {
    QUEUE.with_borrow_mut(VecDeque::clear);
}

fn start_queued() {
    // 不跨 Win32 调用持有借用，窗口过程可能被同步调用。
    while let Some(request) = QUEUE.with_borrow(|queue| queue.front().copied()) {
        if foreground_fullscreen() {
            discard_notifications();
            break;
        }
        if open(request).is_some() {
            break;
        }
        QUEUE.with_borrow_mut(VecDeque::pop_front);
    }
}

fn open(Request { position, medal }: Request) -> Option<()> {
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
            return None;
        }
        let monitor = info.rcMonitor;
        let (width, height) = (monitor.right - monitor.left, monitor.bottom - monitor.top);
        let mut animations = 1i32;
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut animations as *mut i32).cast(),
            0,
        );

        let frames = Frames::new(width, height, medal, animations == 0)?;
        let module = GetModuleHandleW(null());
        let name = windows_sys::w!("CurosuAchievement");
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.hInstance = module;
        class.lpszClassName = name;
        class.lpfnWndProc = Some(popup_proc);
        RegisterClassW(&class);
        let title: Vec<u16> = format!("Curosu · {}\0", medal.name())
            .encode_utf16()
            .collect();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            name,
            title.as_ptr(),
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
            return None;
        }
        let mut popup = Box::new(Popup {
            monitor,
            frames,
            started: Instant::now(),
            button_held: super::any_mouse_button_pressed(),
            opacity: 0,
        });
        // 首帧准备期间可能刚好切换到游戏，播放声音前再确认一次。
        if !popup.present(hwnd, 0.0) || foreground_fullscreen() || SetTimer(hwnd, 1, 16, None) == 0
        {
            DestroyWindow(hwnd);
            return None;
        }
        popup.started = Instant::now();
        // 从这里开始由 WM_NCDESTROY 释放资源并推进队列。
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(popup) as isize);
        ACTIVE.set(hwnd);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        PlaySoundW(
            SOUND.as_ptr().cast(),
            null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
        Some(())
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
        MSG_DISMISS | WM_DISPLAYCHANGE => {
            discard_notifications();
            DestroyWindow(hwnd);
            0
        }
        WM_TIMER => {
            let popup = &mut *raw;
            if clicked_since(
                popup.started,
                &mut popup.button_held,
                super::any_mouse_button_pressed(),
            ) || foreground_fullscreen()
            {
                discard_notifications();
                DestroyWindow(hwnd);
                return 0;
            }
            let age = popup.started.elapsed().as_secs_f32() * 1000.0;
            if age >= HOLD_MS + FADE_MS || !popup.present(hwnd, age) {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_NCDESTROY => {
            ACTIVE.set(null_mut());
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            // 只停止奖章的 PlaySoundW。光标点击音使用独立的 waveOut。
            PlaySoundW(null(), null_mut(), 0);
            drop(Box::from_raw(raw));
            let result = DefWindowProcW(hwnd, msg, wparam, lparam);
            QUEUE.with_borrow_mut(VecDeque::pop_front);
            start_queued();
            result
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::is_shell_surface;

    #[test]
    fn triggering_press_does_not_dismiss_but_the_next_down_does() {
        on_mouse_down();
        let started = Instant::now();
        let mut held = true;
        assert!(!clicked_since(started, &mut held, true));
        assert!(!clicked_since(started, &mut held, false));
        assert!(clicked_since(started, &mut held, true));
        assert!(consumes_dismissal());
        assert!(!consumes_dismissal());
        DISMISS_PRESS.set(Some(Instant::now()));
        on_mouse_down();
        assert!(!consumes_dismissal());
    }

    #[test]
    fn a_short_click_posts_dismissal_even_before_the_first_timer_tick() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, IsWindow, PeekMessageW, UnregisterClassW, HWND_MESSAGE, MSG,
            PM_REMOVE,
        };

        // 只创建消息窗口，在不显示动画、不播放音效的情况下验证真实的异步消息路径。
        unsafe {
            let class = WNDCLASSW {
                hInstance: GetModuleHandleW(null()),
                lpszClassName: windows_sys::w!("CurosuAchievementTest"),
                lpfnWndProc: Some(popup_proc),
                ..std::mem::zeroed()
            };
            assert_ne!(RegisterClassW(&class), 0);
            let hwnd = CreateWindowExW(
                0,
                class.lpszClassName,
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                class.hInstance,
                null(),
            );
            assert!(!hwnd.is_null());
            let started = Instant::now();
            let mut popup = Box::new(Popup {
                monitor: std::mem::zeroed(),
                frames: Frames::new(400, 300, Medal::Wysi, false).unwrap(),
                started,
                button_held: false,
                opacity: 0,
            });
            popup.frames.poll(850.0).unwrap();
            assert!(enqueue((0, 0), Medal::Wysi, false));
            assert!(!enqueue((0, 0), Medal::Rhythm, false));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(popup) as isize);
            ACTIVE.set(hwnd);
            on_mouse_down();
            let mut message: MSG = std::mem::zeroed();
            let received = PeekMessageW(&mut message, hwnd, MSG_DISMISS, MSG_DISMISS, PM_REMOVE);
            assert_ne!(received, 0);
            assert_eq!(message.message, MSG_DISMISS);
            DispatchMessageW(&message);
            assert_eq!(IsWindow(hwnd), 0);
            assert!(ACTIVE.get().is_null());
            assert!(QUEUE.with_borrow(VecDeque::is_empty));
            UnregisterClassW(class.lpszClassName, class.hInstance);
            let mut held = false;
            assert!(clicked_since(started, &mut held, false));
            assert!(consumes_dismissal());
        }
    }

    #[test]
    fn fullscreen_apps_are_quiet_even_if_the_cursor_has_an_exception() {
        for class in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
        ] {
            assert!(is_shell_surface(class, "explorer.exe"));
        }
        assert!(is_shell_surface(
            "Windows.UI.Core.CoreWindow",
            "StartMenuExperienceHost.exe"
        ));
        assert!(!is_shell_surface("Windows.UI.Core.CoreWindow", "Game.exe"));
        assert!(!is_shell_surface("Chrome_WidgetWin_1", "chrome.exe"));
        assert!(!is_shell_surface("GameWindow", "game.exe"));
    }

    #[test]
    fn interrupting_a_popup_discards_all_queued_notifications() {
        QUEUE.with_borrow_mut(|q| {
            q.extend(Medal::ALL.map(|medal| Request {
                position: (-300, 400),
                medal,
            }))
        });
        discard_notifications();
        assert!(QUEUE.with_borrow(std::collections::VecDeque::is_empty));
    }

    #[test]
    fn fullscreen_awards_never_enter_an_empty_or_busy_queue() {
        assert!(!enqueue((0, 0), Medal::SevenDays, true));
        assert!(QUEUE.with_borrow(std::collections::VecDeque::is_empty));
        assert!(enqueue((1, 1), Medal::WhereAmI, false));
        assert!(!enqueue((2, 2), Medal::Rhythm, true));
        QUEUE.with_borrow_mut(|q| {
            assert_eq!(q.pop_front().unwrap().medal, Medal::WhereAmI);
            assert!(q.is_empty());
        });
    }

    #[test]
    fn active_popup_queues_other_unlocks_but_ignores_replay() {
        // Simulate an active popup without opening a window or playing audio.
        QUEUE.with_borrow_mut(|q| {
            q.push_back(Request {
                position: (0, 0),
                medal: Medal::HamsterWheel,
            })
        });
        replay((1, 1), Medal::HamsterWheel);
        assert!(!enqueue((2, 2), Medal::Cyclone, false));
        replay((3, 3), Medal::Cyclone);
        assert!(!enqueue((4, 4), Medal::CourierCatapult, false));
        QUEUE.with_borrow_mut(|q| {
            let positions: Vec<_> = q.drain(..).map(|r| r.position).collect();
            assert_eq!(positions, [(0, 0), (2, 2), (4, 4)]);
        });
    }
}
