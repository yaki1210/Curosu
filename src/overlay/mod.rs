//! 覆盖层窗口：跟随鼠标的 160px 点击穿透置顶窗口 + 帧循环 + 悬停检测 + 任务栏预览修复。
//! 移植自 C# MainWindow.cs。

mod achievement;
mod achievement_popup;
pub mod anim;
mod effects;
mod follow_timer;
pub mod hook;
mod label;
mod locator;
pub mod render;
mod spinner;
mod surface;
mod typing;

use crate::audio::TapPlayer;
use crate::log::log;
use crate::settings::{AppCursorRule, Settings};
use crate::system_cursor;
use achievement::Achievements;
pub(crate) use achievement::{Medal, Medals};
use anim::{CursorAnim, CursorGeometry, DragOrigin};
use follow_timer::FollowTimer;
use render::{decode_png, Compositor, CursorTextures};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, OpenInputDesktop, DESKTOP_READOBJECTS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetAncestor, GetClassNameW,
    GetCursorInfo, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, KillTimer, LoadIconW, PostQuitMessage, RegisterClassW, SetTimer, SetWindowPos,
    ShowWindow, TranslateMessage, WindowFromPoint, CS_HREDRAW, CS_VREDRAW, CURSORINFO, GA_ROOT,
    GWL_STYLE, HWND_TOPMOST, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE,
    WM_APP, WM_CONTEXTMENU, WM_CREATE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION,
    WM_LBUTTONUP, WM_QUERYENDSESSION, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const CURSOR_PNG: &[u8] = include_bytes!("../../assets/cursor.png");
const ADDITIVE_PNG: &[u8] = include_bytes!("../../assets/cursor-additive.png");

pub const WM_TRAY: u32 = WM_APP;
pub const MSG_TOGGLE_CURSOR: u32 = WM_APP + 1;
pub const MSG_OPEN_SETTINGS: u32 = WM_APP + 2;
pub const MSG_EXIT: u32 = WM_APP + 3;
pub const MSG_SETTINGS_CHANGED: u32 = WM_APP + 4;
pub const MSG_REPLAY_MEDAL: u32 = WM_APP + 5;
pub const MSG_FLING_MEDAL: u32 = WM_APP + 6;
pub const MSG_WYSI: u32 = WM_APP + 7;
pub const MSG_SHELF_AWARD: u32 = WM_APP + 9;
const MSG_FOLLOW_CURSOR: u32 = WM_APP + 10;

const FRAME_TIMER: usize = 1;
const FRAME_MS: u32 = 10;
const LOW_POWER_FRAME_MS: u32 = 16;
const USAGE_TIMER: usize = 2;
const INPUT_DESKTOP_CHECK_INTERVAL_S: f64 = 0.25;
const FOREGROUND_CHECK_INTERVAL_S: f64 = 0.25;
const CURSOR_CHECK_INTERVAL_S: f64 = 0.10;
const TASKBAR_PREVIEW_TRANSITION_S: f64 = 1.0;

#[derive(Clone, Copy)]
struct CursorPlacement {
    position: (i32, i32),
    margin: i32,
}

/// 精度请求与计时器一起管理，低功耗模式不再要求系统维持 1ms 时钟。
struct FrameTimer {
    hwnd: HWND,
    high_resolution: bool,
}

impl FrameTimer {
    fn new(hwnd: HWND, low_power: bool) -> Option<Self> {
        let mut timer = Self {
            hwnd,
            high_resolution: false,
        };
        timer.schedule(low_power).then_some(timer)
    }

    fn schedule(&mut self, low_power: bool) -> bool {
        let interval = if low_power {
            LOW_POWER_FRAME_MS
        } else {
            FRAME_MS
        };
        unsafe {
            // 同一窗口和 ID 会重设原有计时器，无需先停掉光标跟随。
            if SetTimer(self.hwnd, FRAME_TIMER, interval, None) == 0 {
                log("overlay: cannot schedule frame timer");
                return false;
            }
            if low_power && self.high_resolution {
                timeEndPeriod(1);
                self.high_resolution = false;
            } else if !low_power && !self.high_resolution {
                self.high_resolution = timeBeginPeriod(1) == 0;
            }
            true
        }
    }
}

impl Drop for FrameTimer {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.hwnd, FRAME_TIMER);
            if self.high_resolution {
                timeEndPeriod(1);
            }
        }
    }
}

struct Overlay {
    hwnd: HWND,
    follow_timer: Option<FollowTimer>,
    compositor: Compositor,
    textures: CursorTextures,
    geom: CursorGeometry,
    active: Settings,
    active_exe: String,
    timer: FrameTimer,
    typing: typing::Typing,
    effects: effects::Effects,
    spinner: spinner::Spinner,
    anim: CursorAnim,
    locator: locator::Locator,
    foreground_fullscreen: bool,
    achievements: Achievements,
    settings: Arc<Mutex<Settings>>,
    tap: TapPlayer,
    hover: TapPlayer,

    cursor_enabled: bool,
    session_ending: bool,
    suspended_for_secure_desktop: bool,
    suspended_for_foreground: bool,
    suspended_for_taskbar_preview: bool,
    recent_taskbar_hover: Option<(u32, f64)>,
    last_input_desktop_check_s: f64,
    last_foreground_check_s: f64,
    last_cursor_check_s: f64,
    force_topmost: bool,
    dpi_scale: f64,
    dpi_monitor: HMONITOR,
    drag_origin: DragOrigin,
    last_cursor_handle: *mut core::ffi::c_void,
    baseline_normal_handle: *mut core::ffi::c_void,
    was_hovering: bool,
    was_hover_candidate: bool,
    was_resize_prompt: bool,
    last_hover_sound_s: f64,
    last_frame_time: f64,
    placement: Option<CursorPlacement>,
    last_foreground: HWND,
    last_z_order_refresh_s: f64,
    frame_ready: bool,
    mouse_hook_active: bool,
    hook_events: u64,
    hook_alive_s: f64,
    health_pos: (i32, i32),
}

static OVERLAY: Mutex<Option<usize>> = Mutex::new(None);
static DPI_CHANGED: AtomicBool = AtomicBool::new(false);

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                return 0;
            }
            WM_TIMER if wparam == USAGE_TIMER => {
                crate::usage::save();
                crate::stats::save();
                return 0;
            }
            WM_TIMER if wparam == FRAME_TIMER => {
                if let Some(o) = overlay_ptr() {
                    (*o).on_frame_timer();
                }
                return 0;
            }
            MSG_FOLLOW_CURSOR => {
                if let Some(o) = overlay_ptr() {
                    (*o).follow_cursor();
                    if let Some(timer) = &(*o).follow_timer {
                        timer.clear_pending();
                    }
                }
                return 0;
            }
            WM_DPICHANGED => {
                // 移动分层窗口也可能同步触发此消息，留到下一帧更新覆盖层状态。
                DPI_CHANGED.store(true, Ordering::Relaxed);
                return 0;
            }
            WM_DISPLAYCHANGE => {
                if let Some(o) = overlay_ptr() {
                    (*o).pause_gestures();
                    (*o).dpi_monitor = std::ptr::null_mut();
                    (*o).frame_ready = false;
                }
            }
            WM_TRAY => {
                if let Some(o) = overlay_ptr() {
                    let event = lparam as u32;
                    if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                        // 托盘菜单会运行自己的消息循环，不持有 Overlay 借用。
                        let enabled = (*o).cursor_enabled;
                        crate::tray::show_menu(hwnd, enabled);
                    } else if event == WM_LBUTTONUP {
                        (*o).open_settings();
                    }
                }
                return 0;
            }
            MSG_TOGGLE_CURSOR => {
                if let Some(o) = overlay_ptr() {
                    let enabled = !(*o).cursor_enabled;
                    (*o).toggle_enabled(enabled);
                }
                return 0;
            }
            MSG_OPEN_SETTINGS => {
                if let Some(o) = overlay_ptr() {
                    (*o).open_settings();
                }
                return 0;
            }
            MSG_EXIT => {
                system_cursor::restore_force();
                PostQuitMessage(0);
                return 0;
            }
            MSG_SETTINGS_CHANGED => {
                if let Some(o) = overlay_ptr() {
                    (*o).reapply_settings();
                }
                return 0;
            }
            MSG_WYSI => {
                if let Some(o) = overlay_ptr() {
                    hook::poll_position();
                    (*o).achievements.unlock(Medal::Wysi, Some(hook::cursor_pos()));
                }
                return 0;
            }
            MSG_REPLAY_MEDAL | MSG_FLING_MEDAL | MSG_SHELF_AWARD => {
                if let Some(o) = overlay_ptr() {
                    hook::poll_position();
                    if msg == MSG_SHELF_AWARD {
                        (*o).achievements.shelf_award(wparam, hook::cursor_pos());
                    } else {
                        (*o).achievements.interact(
                            wparam,
                            msg == MSG_FLING_MEDAL,
                            hook::cursor_pos(),
                        );
                    }
                }
                return 0;
            }
            WM_DESTROY => {
                system_cursor::restore_force();
                PostQuitMessage(0);
                return 0;
            }
            WM_QUERYENDSESSION => {
                // 关机/注销确认框可能在本进程仍存活时出现；必须立刻还原系统光标。
                if let Some(o) = overlay_ptr() {
                    (*o).session_ending = true;
                    (*o).sync_follow_timer();
                    (*o).pause_gestures();
                    ShowWindow((*o).hwnd, SW_HIDE);
                }
                system_cursor::restore_force();
                return 1;
            }
            WM_ENDSESSION => {
                if wparam != 0 {
                    system_cursor::restore_force();
                    crate::usage::save();
                    crate::stats::save();
                    PostQuitMessage(0);
                } else if let Some(o) = overlay_ptr() {
                    // 取消关机后，前台应用可能已变化。
                    (*o).session_ending = false;
                    if (*o).cursor_enabled
                        && !(*o).suspended_for_secure_desktop
                        && !(*o).suspended_for_taskbar_preview
                    {
                        (*o).update_foreground_state(now_seconds(), true);
                    }
                }
                return 0;
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

fn overlay_ptr() -> Option<*mut Overlay> {
    let g = OVERLAY.lock().unwrap_or_else(|e| e.into_inner());
    g.filter(|p| *p != 0).map(|p| p as *mut Overlay)
}

/// 主入口：创建覆盖层并运行消息循环，直到收到退出。
pub fn run(settings: Arc<Mutex<Settings>>, tap: TapPlayer, hover: TapPlayer) {
    unsafe {
        // 消息循环结束、panic unwind 或提前 return 时都会还原系统光标。
        let _cursor_restore_guard = system_cursor::RestoreGuard;

        // 显式把本线程设为 Per-Monitor-V2：无论 manifest/兼容性覆盖如何，
        // 本线程所有坐标（GetCursorPos/SetWindowPos/钩子 pt）与 DPI 均按
        // 物理像素处理，避免定位与渲染比例不一致导致的右下偏移。
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinst = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        let class_name: Vec<u16> = "CurosuOverlay\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: LoadIconW(hinst, 1 as *const u16),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let active = settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let geom = anim::geometry_for_width(active.cursor_width);
        let win_w = geom.window_size.ceil() as i32;
        let win_h = geom.window_size.ceil() as i32;

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name.as_ptr(),
            std::ptr::null(),
            WS_POPUP,
            0,
            0,
            win_w,
            win_h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            log("overlay: CreateWindowExW failed");
            return;
        }

        let textures = CursorTextures {
            cursor: decode_png(CURSOR_PNG).expect("cursor.png"),
            additive: decode_png(ADDITIVE_PNG).expect("cursor-additive.png"),
        };
        let Some(compositor) = Compositor::new(win_w as u32, win_h as u32) else {
            log("overlay: compositor failed");
            return;
        };

        let Some(timer) = FrameTimer::new(hwnd, active.low_power) else {
            return;
        };
        let mut overlay = Box::new(Overlay {
            hwnd,
            follow_timer: FollowTimer::start(hwnd, MSG_FOLLOW_CURSOR),
            compositor,
            textures,
            geom,
            timer,
            locator: locator::Locator::new(active.locator_effect),
            active,
            active_exe: String::new(),
            typing: typing::Typing::default(),
            effects: effects::Effects::default(),
            spinner: spinner::Spinner::default(),
            anim: CursorAnim::default(),
            foreground_fullscreen: false,
            achievements: Achievements::load(),
            settings,
            tap,
            hover,
            cursor_enabled: false,
            session_ending: false,
            suspended_for_secure_desktop: false,
            suspended_for_foreground: false,
            suspended_for_taskbar_preview: false,
            recent_taskbar_hover: None,
            last_input_desktop_check_s: f64::NEG_INFINITY,
            last_foreground_check_s: f64::NEG_INFINITY,
            last_cursor_check_s: f64::NEG_INFINITY,
            force_topmost: true,
            dpi_scale: 1.0,
            dpi_monitor: std::ptr::null_mut(),
            drag_origin: DragOrigin::new((0, 0)),
            last_cursor_handle: std::ptr::null_mut(),
            baseline_normal_handle: std::ptr::null_mut(),
            was_hovering: false,
            was_hover_candidate: false,
            was_resize_prompt: false,
            last_hover_sound_s: f64::NEG_INFINITY,
            last_frame_time: f64::NEG_INFINITY,
            placement: None,
            last_foreground: std::ptr::null_mut(),
            last_z_order_refresh_s: f64::NEG_INFINITY,
            frame_ready: false,
            mouse_hook_active: false,
            hook_events: 0,
            hook_alive_s: f64::NEG_INFINITY,
            health_pos: (i32::MIN, i32::MIN),
        });

        SetTimer(hwnd, USAGE_TIMER, 60_000, None);

        // 共享指针给 WndProc（存为 usize 以满足 Send）
        *OVERLAY.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(&mut *overlay as *mut Overlay as usize);

        // 托盘图标
        crate::tray::add(hwnd);

        // 启动和从托盘重新启用都先检查前台应用。
        overlay.toggle_enabled(true);

        // 首次启动自动打开设置
        if !crate::settings::exists() {
            overlay.open_settings();
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // 清理
        drop(overlay.follow_timer.take());
        KillTimer(hwnd, USAGE_TIMER);
        crate::settings_ui::quit(); // 通知设置线程退出
        hook::uninstall();
        system_cursor::restore_force();
        overlay.pause_gestures();
        overlay.achievements.check_runtime(crate::usage::total(), None);
        crate::tray::remove(hwnd);
        *OVERLAY.lock().unwrap_or_else(|e| e.into_inner()) = None;
        drop(overlay);
    }
}

impl Overlay {
    fn pause_gestures(&mut self) {
        hook::clear_taps();
        hook::take_presses();
        self.achievements.cancel_tracking();
        self.locator.reset();
        self.typing.reset();
        self.reset_effects();
    }

    fn reset_effects(&mut self) {
        self.effects.reset();
        self.spinner.reset();
        crate::stats::pause();
    }

    fn cursor_visible(&self) -> bool {
        self.cursor_enabled
            && !self.session_ending
            && !self.suspended_for_secure_desktop
            && !self.suspended_for_foreground
            && !self.suspended_for_taskbar_preview
    }

    fn can_follow_cursor(&self) -> bool {
        !self.active.low_power && self.cursor_visible() && self.placement.is_some()
    }

    fn sync_follow_timer(&self) {
        if let Some(timer) = &self.follow_timer {
            timer.set_active(self.can_follow_cursor());
        }
    }

    fn on_frame_timer(&mut self) {
        self.frame();
        self.sync_follow_timer();
        // 时长只取决于进程运行时间。光标暂停或游戏全屏期间也及时记账，避免切回后补播。
        let notify = self.cursor_visible() && !self.foreground_fullscreen;
        self.achievements
            .check_runtime(crate::usage::total(), notify.then(hook::cursor_pos));
    }

    fn frame(&mut self) {
        if !self.cursor_enabled || self.session_ending {
            return;
        }
        let now = now_seconds();
        self.update_secure_desktop_state(now);
        if !self.cursor_enabled || self.suspended_for_secure_desktop {
            self.pause_gestures();
            return;
        }
        self.update_foreground_state(now, false);
        if !self.cursor_enabled || self.suspended_for_foreground {
            self.pause_gestures();
            return;
        }
        // 即使钩子失效或覆盖层暂停，也要用当前位置判断是否离开预览。
        hook::poll_position();
        self.update_taskbar_preview_state(now);
        if !self.cursor_enabled || self.suspended_for_taskbar_preview {
            self.pause_gestures();
            return;
        }
        // 外部还原光标方案未必会广播消息。仅在动画覆盖层工作时检查。
        if now - self.last_cursor_check_s >= CURSOR_CHECK_INTERVAL_S {
            self.last_cursor_check_s = now;
            system_cursor::repair_hidden(self.last_cursor_handle);
        }
        let mut dt = now - self.last_frame_time;
        self.last_frame_time = now;
        if dt <= 0.0 || dt > 0.1 {
            dt = 1.0 / 60.0;
        }
        self.force_topmost |= DPI_CHANGED.swap(false, Ordering::Relaxed);
        unsafe {
            // 开始菜单、任务栏预览和部分全屏窗口会重新整理 Z 序。
            // 定期补一次 TOPMOST，解决光标停住时自绘层被遮住的问题。
            if now - self.last_z_order_refresh_s >= 0.20 || IsWindowVisible(self.hwnd) == 0 {
                self.force_topmost = true;
            }
        }
        // 按光标所在显示器实时求 DPI（修复跨显示器/事件丢失时的右下偏移）。
        self.update_dpi();
        // 钩子健康监测：超时无回调且光标在动 → 自动重装。
        self.check_hook_health(now);
        let (cx, cy) = hook::cursor_pos();
        let held = any_mouse_button_pressed();
        let mut presses = hook::take_presses();
        if self.active.hide_while_typing
            && !self.foreground_fullscreen
            && !held
            && presses.positions().is_empty()
            && !self.anim.mouse_down
        {
            if self.typing.update((cx, cy), hook::event_count()) {
                // 隐藏时暂停高频跟随，鼠标唤醒后由下一次绘制重建位置。
                self.placement = None;
                self.frame_ready = false;
                if unsafe { IsWindowVisible(self.hwnd) } != 0 {
                    self.reset_effects();
                    self.locator.reset();
                    self.achievements.cancel_tracking();
                    self.anim = CursorAnim::default();
                    unsafe { ShowWindow(self.hwnd, SW_HIDE) };
                }
                return;
            }
        } else {
            self.typing.reset();
        }
        self.update_mouse_state(&mut presses, held, now);
        let previous_anim = self.anim;
        self.drag_origin.update(
            &mut self.anim,
            dt,
            (cx, cy),
            self.dpi_scale,
            self.geom.cursor_width,
        );
        let locating = self.locator.update(
            self.active.shake_to_locate && !self.foreground_fullscreen && !self.anim.mouse_down,
            (cx, cy),
            self.dpi_scale,
            now,
        );
        self.render_frame(locating || self.anim.visual_changed_from(&previous_anim), now);
        self.locator.present(
            self.hwnd,
            (cx, cy),
            self.geom.cursor_height,
            self.dpi_scale,
            now,
        );
        // 定位效果结束后再展示奖章，避免遮住用户正在寻找的光标。
        let visible = self.locator.is_showing();
        if !self.foreground_fullscreen {
            self.effects.update(
                self.hwnd,
                now,
                (cx, cy),
                presses.positions(),
                self.dpi_scale,
                &self.active,
                visible,
            );
        }
        let rapid_shake = visible && self.locator.rapid_shake_completed();
        self.achievements
            .motion((cx, cy), self.dpi_scale, now, rapid_shake);
        self.achievements
            .finish_return(self.anim.is_idle() && !visible, (cx, cy));
    }

    /// UAC 默认切换到 Winlogon 安全桌面；普通进程不能访问该桌面，覆盖层也
    /// 无法绘制。此时必须还原全局系统光标，否则安全桌面会没有可见鼠标。
    fn update_secure_desktop_state(&mut self, now: f64) {
        if now - self.last_input_desktop_check_s < INPUT_DESKTOP_CHECK_INTERVAL_S {
            return;
        }
        self.last_input_desktop_check_s = now;

        let input_desktop_available = unsafe {
            let desktop = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
            if desktop.is_null() {
                false
            } else {
                CloseDesktop(desktop);
                true
            }
        };

        if !input_desktop_available && !self.suspended_for_secure_desktop {
            log("secure desktop entered; switching to static fallback cursor");
            self.suspended_for_secure_desktop = true;
            self.suspended_for_foreground = false;
            self.suspended_for_taskbar_preview = false;
            self.recent_taskbar_hover = None;
            system_cursor::restore();
            if !system_cursor::install_static_fallback(self.geom.cursor_width * self.dpi_scale) {
                log("UAC fallback cursor installation failed; using the user's cursor scheme");
            }
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        } else if input_desktop_available && self.suspended_for_secure_desktop {
            log("secure desktop left; checking foreground application");
            self.suspended_for_secure_desktop = false;
            system_cursor::restore();
            self.update_foreground_state(now, true);
        }
    }

    /// 切换应用时立即检查，同一窗口内的全屏切换保留定时检测。
    /// 启动、重新启用或换回普通桌面时，系统光标已还原，需要重新应用当前规则。
    fn update_foreground_state(&mut self, now: f64, reapply: bool) {
        let foreground = unsafe { GetForegroundWindow() };
        if foreground != self.last_foreground {
            self.force_topmost = true;
            self.typing.reset();
        } else if !reapply && now - self.last_foreground_check_s < FOREGROUND_CHECK_INTERVAL_S {
            return;
        }
        self.last_foreground = foreground;
        self.last_foreground_check_s = now;

        let (suspend, fullscreen, executable) =
            unsafe { foreground_policy(foreground, &self.settings) };
        if !crate::settings::same_executable(&self.active_exe, &executable) {
            self.active_exe = executable;
            self.achievements.cancel_press();
            self.reset_effects();
            self.apply_profile();
        }
        if self.foreground_fullscreen != fullscreen {
            self.pause_gestures();
            self.foreground_fullscreen = fullscreen;
        }
        if !reapply && suspend == self.suspended_for_foreground {
            return;
        }
        self.suspended_for_foreground = suspend;
        if suspend {
            log("foreground application: restoring native cursor");
            self.suspended_for_taskbar_preview = false;
            self.recent_taskbar_hover = None;
            self.anim = CursorAnim::default();
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
            system_cursor::restore();
        } else {
            log("foreground application: restoring cursor overlay");
            // 暂停期间鼠标钩子仍在工作，不能在切回桌面时重放游戏中的点击。
            hook::take_presses();
            hook::clear_taps();
            if system_cursor::install() {
                hook::init_position();
                self.force_topmost = true;
                self.frame_ready = false;
                unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
            } else {
                self.toggle_enabled(false);
            }
        }
    }

    /// 在任务栏缩略图内用 Windows 绘制静态 Curosu 光标。
    fn update_taskbar_preview_state(&mut self, now: f64) {
        let (cx, cy) = hook::cursor_pos();
        let over_preview = unsafe {
            let window = WindowFromPoint(windows_sys::Win32::Foundation::POINT { x: cx, y: cy });
            if window.is_null() {
                false
            } else {
                let root = GetAncestor(window, GA_ROOT);
                let root = if root.is_null() { window } else { root };
                let root_class = window_class_name(root);
                match root_class.as_deref() {
                    Some("Shell_TrayWnd" | "Shell_SecondaryTrayWnd") => {
                        let mut process_id = 0;
                        GetWindowThreadProcessId(root, &mut process_id);
                        self.recent_taskbar_hover = Some((process_id, now));
                        false
                    }
                    Some("XamlExplorerHostIslandWindow" | "XamlExplorerHostIslandWindow_WASDK") => {
                        // XAML 宿主也用于其他弹窗。只接受从同进程任务栏进入的宿主。
                        self.recent_taskbar_hover.is_some_and(|(taskbar_pid, last_hover)| {
                            let mut process_id = 0;
                            GetWindowThreadProcessId(root, &mut process_id);
                            process_id != 0
                                && process_id == taskbar_pid
                                && (self.suspended_for_taskbar_preview
                                    || now - last_hover <= TASKBAR_PREVIEW_TRANSITION_S)
                        })
                    }
                    _ => root_class.as_deref().is_some_and(is_taskbar_preview_window_class)
                        || (root != window
                            && window_class_name(window)
                                .as_deref()
                                .is_some_and(is_taskbar_preview_window_class)),
                }
            }
        };
        if over_preview && !self.suspended_for_taskbar_preview {
            log("taskbar thumbnail entered; switching to static Curosu cursor");
            self.suspended_for_taskbar_preview = true;
            self.update_dpi();
            system_cursor::restore();
            if !system_cursor::install_static_fallback(self.geom.cursor_width * self.dpi_scale) {
                system_cursor::restore_force();
            }
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        } else if !over_preview && self.suspended_for_taskbar_preview {
            log("taskbar thumbnail left; restoring cursor overlay");
            self.suspended_for_taskbar_preview = false;
            system_cursor::restore();
            if system_cursor::install() {
                self.force_topmost = true;
                self.frame_ready = false;
                unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
            } else {
                self.cursor_enabled = false;
            }
        }
    }

    /// 按光标所在显示器求有效 DPI，按 HMONITOR 缓存。
    /// 窗口物理定位与合成器尺寸共用该 scale，跨显示器一帧内自愈。
    fn update_dpi(&mut self) {
        let (cx, cy) = hook::cursor_pos();
        unsafe {
            let mon = MonitorFromPoint(
                windows_sys::Win32::Foundation::POINT { x: cx, y: cy },
                MONITOR_DEFAULTTONEAREST,
            );
            if !mon.is_null() && mon != self.dpi_monitor {
                self.locator.reset();
                self.achievements.cancel_press();
                self.reset_effects();
                let mut dx: u32 = 96;
                let mut dy: u32 = 96;
                if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 {
                    let next_scale = dx as f64 / 96.0;
                    if (next_scale - self.dpi_scale).abs() > 0.001 {
                        self.dpi_scale = next_scale;
                        self.frame_ready = false;
                        self.force_topmost = true;
                    }
                    self.dpi_monitor = mon;
                }
            }
        }
    }

    /// 钩子被系统静默摘除（LowLevelHooksTimeout 超时）后不自愈会导致
    /// 点击事件丢失。这里检测"光标在动但超过 20 秒无任何钩子回调"并重装。
    fn check_hook_health(&mut self, now: f64) {
        let count = hook::event_count();
        if count != self.hook_events {
            self.hook_events = count;
            self.hook_alive_s = now;
        }
        let (cx, cy) = hook::cursor_pos();
        let moved = (cx, cy) != self.health_pos;
        self.health_pos = (cx, cy);

        if self.mouse_hook_active && moved && now - self.hook_alive_s > 20.0 {
            log("mouse hook stale >20s while cursor moved, reinstalling");
            hook::uninstall();
            self.mouse_hook_active = hook::install();
            hook::init_position();
            self.hook_events = hook::event_count();
            self.hook_alive_s = now;
        }
    }

    fn update_mouse_state(&mut self, presses: &mut hook::Presses, held: bool, now: f64) {
        for time_ms in hook::take_taps() {
            self.achievements.tap(time_ms);
        }
        // 钩子只提供快速点击及按下坐标；真实按键状态始终参与校正，
        // 避免丢失 MouseUp / 钩子静默失效 / 暂停恢复后永久保持按下。
        let detected = !presses.positions().is_empty();
        let (begin, end) = mouse_button_actions(self.anim.mouse_down, detected, held);
        if begin && !detected {
            presses.push(hook::cursor_pos());
        }
        if let Some(&position) = presses.positions().last() {
            self.begin_press(position);
        }
        let reading = self.achievements.sample(hook::cursor_pos(), self.dpi_scale);
        if !self.foreground_fullscreen {
            if self.active.collect_stats {
                crate::stats::sample(hook::cursor_pos(), presses.positions());
                if let Some(spin) = reading.filter(|s| s.new_lap) {
                    crate::stats::spin(1, spin.rpm);
                }
            }
            if self.active.spinner {
                self.spinner.update(
                    self.hwnd,
                    now,
                    reading,
                    self.dpi_scale,
                    self.active.low_power,
                );
            }
        }
        if end {
            self.end_press();
        }

        // Win 键按下强制置顶
        let win_pressed = unsafe {
            (GetAsyncKeyState(0x5B) as i32 & 0x8000) != 0
                || (GetAsyncKeyState(0x5C) as i32 & 0x8000) != 0
        };
        if win_pressed {
            self.force_topmost = true;
        }

        self.update_hover();
    }

    fn begin_press(&mut self, position: (i32, i32)) {
        if self.anim.mouse_down && self.anim.drag_active {
            return;
        }
        if !self.anim.mouse_down {
            let measure =
                !self.foreground_fullscreen && (self.active.spinner || self.active.collect_stats);
            self.achievements.begin(position, self.dpi_scale, measure);
        }
        self.anim.begin_press(self.active.animation_style);
        self.drag_origin = DragOrigin::new(position);
        self.force_topmost = true;
        self.play_tap(1.0);
    }

    fn end_press(&mut self) {
        self.achievements.release(self.anim.style());
        self.anim.end_press();
        self.play_tap(0.8);
        self.force_topmost = true;
    }

    fn update_hover(&mut self) {
        let mut info: CURSORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
        if unsafe { GetCursorInfo(&mut info) } == 0 {
            return;
        }
        let normal_handle = system_cursor::get_blank_handle(system_cursor::OCR_NORMAL);
        let hand_handle = system_cursor::get_blank_handle(system_cursor::OCR_HAND);

        if info.hCursor != self.last_cursor_handle {
            self.last_cursor_handle = info.hCursor;
            self.force_topmost = true;
        }

        // 与原版一致：只有被替换后的 OCR_HAND 句柄触发悬停样式。
        let pointer_hover = !info.hCursor.is_null() && info.hCursor == hand_handle;
        self.anim.pointer_hover = pointer_hover;

        // 只有系统明确给出调整大小光标，且鼠标确实位于可缩放窗口的边框时，
        // 才覆盖静止朝向。按下期间也持续更新：角度逻辑按下/未按下共用，
        // 按下只叠加粉色与缩放，不改变该朝向；开始拖动后由拖动方向接管。
        let resize_angle = self.resize_cursor_angle(info.hCursor, info.ptScreenPos.x, info.ptScreenPos.y);
        self.anim.resize_angle = resize_angle;

        let resize_prompt_mode = self.active.hover_sound_as_resize_prompt;
        if resize_prompt_mode {
            let resize = resize_angle.is_some();
            if resize && !self.was_resize_prompt && !self.anim.mouse_down {
                self.play_hover();
            }
            self.was_resize_prompt = resize;
        } else {
            if self.baseline_normal_handle.is_null()
                && !info.hCursor.is_null()
                && info.hCursor != hand_handle
            {
                self.baseline_normal_handle = info.hCursor;
            }
            let is_hover_candidate = pointer_hover
                || (!info.hCursor.is_null()
                    && info.hCursor != normal_handle
                    && info.hCursor != self.baseline_normal_handle);
            if is_hover_candidate && !self.was_hover_candidate && !self.anim.mouse_down {
                self.play_hover();
            }
            if !is_hover_candidate {
                self.baseline_normal_handle = if info.hCursor == normal_handle {
                    normal_handle
                } else {
                    info.hCursor
                };
            }
            self.was_hover_candidate = is_hover_candidate;
            self.was_hovering = pointer_hover;
        }
    }

    /// 依据真实窗口边框返回指向窗口内部的箭头角度。默认光标视觉上从向上
    /// 向左偏 24°，即屏幕坐标的 -114°；旋转角度须为“目标方向 - 默认方向”。
    fn resize_cursor_angle(
        &self,
        cursor_handle: *mut core::ffi::c_void,
        px: i32,
        py: i32,
    ) -> Option<f64> {
        let is_resize_handle = [
            system_cursor::OCR_SIZEWE,
            system_cursor::OCR_SIZENS,
            system_cursor::OCR_SIZENWSE,
            system_cursor::OCR_SIZENESW,
        ]
        .into_iter()
        .any(|id| {
            let handle = system_cursor::get_blank_handle(id);
            !handle.is_null() && cursor_handle == handle
        });
        if !is_resize_handle {
            return None;
        }

        unsafe {
            let window = WindowFromPoint(windows_sys::Win32::Foundation::POINT { x: px, y: py });
            if window.is_null() {
                return None;
            }
            let root = GetAncestor(window, GA_ROOT);
            if root.is_null() || root == self.hwnd {
                return None;
            }
            let style = GetWindowLongPtrW(root, GWL_STYLE);
            let ws_maximize: isize = 0x01000000;
            let ws_thickframe: isize = 0x00040000;
            if (style & ws_maximize) != 0 || (style & ws_thickframe) == 0 {
                return None;
            }
            let mut rect: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
            if GetWindowRect(root, &mut rect) == 0 {
                return None;
            }
            // 实际非客户区命中带 = SM_CXSIZEFRAME/SM_CYSIZEFRAME + SM_CXPADDEDBORDER(92)。
            // 只用 32/33 会比系统真实 resize 光标区（WM_NCHITTEST）窄几像素，
            // 导致光标已变形但边缘动画未触发。
            let border_x = (GetSystemMetrics(32) + GetSystemMetrics(92)).max(1);
            let border_y = (GetSystemMetrics(33) + GetSystemMetrics(92)).max(1);
            let left = px <= rect.left + border_x;
            let right = px >= rect.right - border_x;
            let top = py <= rect.top + border_y;
            let bottom = py >= rect.bottom - border_y;

            // 旋转坐标系的正方向在屏幕坐标中为顺时针。资源的默认主轴为
            // 左上 24°（相对向上向左偏 24°），不是 0° 或 45°。
            const DEFAULT_CURSOR_DIRECTION_DEG: f64 = -114.0;
            let target_direction = if left && top {
                // 左上角 -> 右下。
                45.0
            } else if right && top {
                // 右上角 -> 左下。
                135.0
            } else if left && bottom {
                // 左下角 -> 右上。
                -45.0
            } else if right && bottom {
                // 右下角 -> 左上。
                -135.0
            } else if left {
                0.0
            } else if right {
                180.0
            } else if top {
                90.0
            } else if bottom {
                -90.0
            } else {
                return None;
            };
            Some(target_direction - DEFAULT_CURSOR_DIRECTION_DEG)
        }
    }

    fn play_tap(&self, base_freq: f64) {
        let settings = &self.active;
        if !settings.tap_sound_enabled || settings.tap_sound_volume <= 0.0 {
            return;
        }
        let freq = base_freq - 0.01 + rand_f() * 0.02;
        let volume = base_freq * settings.tap_sound_volume;
        let balance = self.get_balance();
        self.tap.play(freq, volume, balance);
    }

    fn play_hover(&mut self) {
        let settings = &self.active;
        if !settings.hover_sound_enabled || settings.hover_sound_volume <= 0.0 {
            return;
        }
        let now = now_seconds();
        if now - self.last_hover_sound_s < 0.02 {
            return;
        }
        self.last_hover_sound_s = now;
        let freq = 0.99 + rand_f() * 0.02;
        let balance = self.get_balance();
        self.hover.play(freq, settings.hover_sound_volume, balance);
    }

    fn get_balance(&self) -> f64 {
        // 虚拟屏幕宽度内做声像
        let (cx, _) = hook::cursor_pos();
        let vleft = unsafe { GetSystemMetrics(76) };
        let vwidth = unsafe { GetSystemMetrics(78) }.max(1);
        let x_dip = cx as f64 / self.dpi_scale;
        (((x_dip - vleft as f64) / vwidth as f64) * 2.0 - 1.0).clamp(-0.6, 0.6)
    }

    fn follow_cursor(&mut self) {
        if !self.can_follow_cursor() {
            return;
        }
        if let Some(cursor) = hook::system_cursor_pos() {
            self.move_cursor_window(cursor, None);
        }
    }

    fn move_cursor_window(&mut self, cursor: (i32, i32), topmost_at: Option<f64>) {
        let Some(placement) = &mut self.placement else {
            return;
        };
        let position = (cursor.0 - placement.margin, cursor.1 - placement.margin);
        let moved = position != placement.position;
        if moved || topmost_at.is_some() {
            let mut flags = SWP_NOACTIVATE | SWP_NOSIZE;
            if topmost_at.is_some() {
                flags |= SWP_SHOWWINDOW;
            } else {
                flags |= SWP_NOZORDER;
            }
            if !moved {
                flags |= SWP_NOMOVE;
            }
            let ok = unsafe {
                SetWindowPos(self.hwnd, HWND_TOPMOST, position.0, position.1, 0, 0, flags)
            };
            if ok == 0 {
                return;
            }
            placement.position = position;
            if let Some(now) = topmost_at {
                self.last_z_order_refresh_s = now;
                self.force_topmost = false;
            }
        }
        if let Some(timer) = &self.follow_timer {
            timer.acknowledge_position(cursor);
        }
    }

    fn render_frame(&mut self, visual_changed: bool, now: f64) {
        let geom = self.locator.geometry(self.geom);
        let ps = geom.window_size * self.dpi_scale;
        let size = ps.ceil() as u32;
        let size_changed = self.compositor.w != size || self.compositor.h != size;
        if size_changed {
            let Some(compositor) = Compositor::new(size, size) else {
                self.follow_cursor();
                return;
            };
            self.compositor = compositor;
        }
        let pgeom = CursorGeometry {
            cursor_width: geom.cursor_width * self.dpi_scale,
            cursor_height: geom.cursor_height * self.dpi_scale,
            window_size: ps,
            window_margin: geom.window_margin * self.dpi_scale,
        };
        let redraw = size_changed || visual_changed || !self.frame_ready;
        if redraw {
            self.compositor.draw(
                &pgeom,
                &self.anim,
                &self.textures,
                self.active.cursor_opacity,
            );
        }

        // 位图准备好后再取位置，避免用帧开头的手势样本定位窗口。
        let cursor = hook::system_cursor_pos().unwrap_or_else(hook::cursor_pos);
        if redraw {
            let margin = pgeom.window_margin.round() as i32;
            let position = (cursor.0 - margin, cursor.1 - margin);
            if !self.compositor.present(self.hwnd, position, self.active.cursor_opacity) {
                self.frame_ready = false;
                self.follow_cursor();
                return;
            }
            self.placement = Some(CursorPlacement { position, margin });
            self.frame_ready = true;
        }
        self.move_cursor_window(cursor, self.force_topmost.then_some(now));
    }

    fn toggle_enabled(&mut self, enabled: bool) {
        if self.cursor_enabled == enabled {
            return;
        }
        self.cursor_enabled = enabled;
        if enabled {
            self.update_foreground_state(now_seconds(), true);
            if !self.cursor_enabled {
                return;
            }
            self.mouse_hook_active = hook::install();
            hook::init_position();
            self.hook_events = hook::event_count();
            self.hook_alive_s = now_seconds();
            self.health_pos = hook::cursor_pos();
        } else {
            self.pause_gestures();
            self.suspended_for_secure_desktop = false;
            self.suspended_for_foreground = false;
            self.suspended_for_taskbar_preview = false;
            self.recent_taskbar_hover = None;
            hook::uninstall();
            self.mouse_hook_active = false;
            system_cursor::restore();
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
        self.sync_follow_timer();
    }

    fn open_settings(&mut self) {
        // 幂等：常驻设置线程只启动一次，之后通过命令通道显示窗口。
        crate::settings_ui::ensure_started(self.settings.clone(), self.hwnd);
        crate::settings_ui::show();
    }

    fn reapply_settings(&mut self) {
        self.last_foreground_check_s = f64::NEG_INFINITY;
        self.apply_profile();
        crate::autostart::apply(self.active.auto_start);
    }

    fn apply_profile(&mut self) {
        let s = {
            let g = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            g.effective_for(&self.active_exe)
        };
        if s.low_power != self.active.low_power {
            self.timer.schedule(s.low_power);
        }
        if !s.collect_stats && self.active.collect_stats {
            crate::stats::pause();
        }
        if !s.spinner {
            self.spinner.reset();
        }
        self.tap.set_enabled(s.tap_sound_enabled);
        self.tap.set_volume(s.tap_sound_volume);
        self.hover.set_enabled(s.hover_sound_enabled);
        self.hover.set_volume(s.hover_sound_volume);
        if self.active.shake_to_locate != s.shake_to_locate
            || self.locator.effect() != s.locator_effect
        {
            self.locator = locator::Locator::new(s.locator_effect);
            self.frame_ready = false;
        }
        if (self.active.cursor_opacity - s.cursor_opacity).abs() > 0.001 {
            self.frame_ready = false;
        }
        // 光标尺寸变更
        let g = anim::geometry_for_width(s.cursor_width);
        if (g.cursor_width - self.geom.cursor_width).abs() > 0.001 {
            self.locator.reset();
            self.geom = g;
            self.frame_ready = false;
            self.force_topmost = true;
        }
        self.active = s;
        self.sync_follow_timer();
    }
}

fn now_seconds() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

fn rand_f() -> f64 {
    // 轻量伪随机 0..1
    let t = now_seconds() * 1_000_000_000.0;
    let frac = (t * 2654435761.0).fract();
    frac.abs()
}

/// 先读取窗口信息，再短暂锁定设置，避免持锁时向其他窗口发送消息。
/// 返回是否暂停覆盖层、是否为全屏应用及配置所用的进程名。例外规则只改变前者。
unsafe fn foreground_policy(hwnd: HWND, settings: &Mutex<Settings>) -> (bool, bool, String) {
    if hwnd.is_null() || IsWindowVisible(hwnd) == 0 {
        return (false, false, String::new());
    }
    let class_name = window_class_name(hwnd).unwrap_or_default();
    let executable = window_executable_name(hwnd).unwrap_or_default();
    let fullscreen = window_covers_monitor(hwnd);
    let title = if fullscreen {
        window_title(hwnd)
    } else {
        String::new()
    };
    let settings = settings.lock().unwrap_or_else(|e| e.into_inner());
    let suspend = should_suspend_overlay(&settings, &executable, &class_name, &title, fullscreen);
    if is_shell_surface(&class_name, &executable) {
        (false, false, String::new())
    } else {
        (suspend, fullscreen, executable)
    }
}

fn is_shell_surface(class_name: &str, executable: &str) -> bool {
    matches!(class_name, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
        || is_shell_menu_window(class_name, executable)
}

fn should_suspend_overlay(
    settings: &Settings,
    executable: &str,
    class_name: &str,
    title: &str,
    fullscreen: bool,
) -> bool {
    // Explorer 桌面及开始菜单不属于用户选择的应用窗口。
    if is_shell_surface(class_name, executable) {
        return false;
    }
    // 显式规则优先于浏览器、截图工具和旧版全屏例外。
    if let Some(rule) = settings.app_rule(executable) {
        return rule == AppCursorRule::AlwaysHide;
    }
    fullscreen
        && !matches!(class_name, "Chrome_WidgetWin_1" | "MozillaWindowClass")
        && !matches!(executable, "ScreenClippingHost.exe" | "SnippingTool.exe")
        && !matches_fullscreen_exclusion(
            &settings.fullscreen_overlay_exclusions,
            executable,
            class_name,
            title,
        )
}

unsafe fn window_covers_monitor(hwnd: HWND) -> bool {
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    if monitor.is_null() {
        return false;
    }

    let mut monitor_info: MONITORINFO = std::mem::zeroed();
    monitor_info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let mut window_rect: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
    if GetMonitorInfoW(monitor, &mut monitor_info) == 0
        || GetWindowRect(hwnd, &mut window_rect) == 0
    {
        return false;
    }

    const EDGE_TOLERANCE: i32 = 8;
    let monitor_rect = monitor_info.rcMonitor;
    window_rect.left <= monitor_rect.left + EDGE_TOLERANCE
        && window_rect.top <= monitor_rect.top + EDGE_TOLERANCE
        && window_rect.right >= monitor_rect.right - EDGE_TOLERANCE
        && window_rect.bottom >= monitor_rect.bottom - EDGE_TOLERANCE
}

/// 兼容旧配置中按程序名、窗口类名或标题关键字设置的全屏例外。
fn matches_fullscreen_exclusion(
    rules: &str,
    executable: &str,
    class_name: &str,
    title: &str,
) -> bool {
    rules.lines().map(str::trim).any(|rule| {
        if let Some(value) = rule.strip_prefix("exe:") {
            executable.eq_ignore_ascii_case(value.trim())
        } else if let Some(value) = rule.strip_prefix("class:") {
            class_name.eq_ignore_ascii_case(value.trim())
        } else if let Some(value) = rule.strip_prefix("title:") {
            title.to_lowercase().contains(&value.trim().to_lowercase())
        } else {
            false
        }
    })
}

unsafe fn window_class_name(hwnd: HWND) -> Option<String> {
    let mut class_name = [0u16; 64];
    let len = GetClassNameW(hwnd, class_name.as_mut_ptr(), class_name.len() as i32);
    if len <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&class_name[..len as usize]))
}

unsafe fn window_title(hwnd: HWND) -> String {
    let mut title = [0u16; 512];
    let len = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
    String::from_utf16_lossy(&title[..len.max(0) as usize])
}

pub(crate) unsafe fn window_executable_name(hwnd: HWND) -> Option<String> {
    let mut process_id = 0;
    GetWindowThreadProcessId(hwnd, &mut process_id);
    if process_id == 0 {
        return None;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id);
    if process.is_null() {
        return None;
    }

    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let queried =
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut len);
    CloseHandle(process);
    if queried == 0 || len == 0 {
        return None;
    }
    std::path::Path::new(&String::from_utf16_lossy(&path[..len as usize]))
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

/// Windows 10/11 的开始菜单和搜索独立于 Explorer 运行。
/// 同时校验进程和窗口类，避免把系统菜单误判成全屏应用并隐藏动画光标。
fn is_shell_menu_window(class_name: &str, executable: &str) -> bool {
    matches!(
        class_name,
        "Windows.UI.Core.CoreWindow"
            | "Windows.UI.Composition.DesktopWindowContentBridge"
            | "XamlExplorerHostIslandWindow"
    ) && is_shell_menu_executable(executable)
}

fn is_shell_menu_executable(executable: &str) -> bool {
    ["StartMenuExperienceHost.exe", "SearchHost.exe", "SearchApp.exe", "SearchUI.exe"]
        .iter()
        .any(|name| executable.eq_ignore_ascii_case(name))
}

fn is_taskbar_preview_window_class(class_name: &str) -> bool {
    class_name.starts_with("TaskListThumb")
}

/// 保留一帧内已完成的短点击，同时用当前状态补偿丢失的按下/抬起事件。
fn mouse_button_actions(was_down: bool, press_event: bool, held: bool) -> (bool, bool) {
    let begin = press_event || (held && !was_down);
    let end = !held && (was_down || begin);
    (begin, end)
}

/// lazer only returns after the last held mouse button is released.
fn any_mouse_button_pressed() -> bool {
    [0x01, 0x02, 0x04, 0x05, 0x06]
        .into_iter()
        .any(|key| unsafe { GetAsyncKeyState(key) as u16 & 0x8000 != 0 })
}

#[cfg(test)]
mod foreground_rule_tests {
    use super::{should_suspend_overlay, AppCursorRule, Settings};

    #[test]
    fn keeping_the_cursor_visible_does_not_disable_fullscreen_quiet_mode() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetSystemMetrics, SetLayeredWindowAttributes,
            SetWindowPos, HWND_BOTTOM, LWA_ALPHA, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
            SWP_SHOWWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_TRANSPARENT, WS_POPUP,
        };
        let settings = std::sync::Mutex::new(Settings::default());
        let image = std::env::current_exe().unwrap();
        let exe = image.file_name().unwrap().to_str().unwrap();
        // 透明、穿透、置底且不激活，只测试窗口几何和例外规则，不接管前台。
        unsafe {
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                windows_sys::w!("STATIC"), std::ptr::null(), WS_POPUP,
                0, 0, 1, 1, std::ptr::null_mut(), std::ptr::null_mut(),
                std::ptr::null_mut(), std::ptr::null(),
            );
            assert!(!window.is_null());
            assert_ne!(SetLayeredWindowAttributes(window, 0, 0, LWA_ALPHA), 0);
            assert_ne!(SetWindowPos(
                window, HWND_BOTTOM, 0, 0, GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN), SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ), 0);
            let normal = super::foreground_policy(window, &settings);
            settings.lock().unwrap().set_app_rule(exe, Some(AppCursorRule::ShowInFullscreen));
            let exception = super::foreground_policy(window, &settings);
            DestroyWindow(window);
            assert_eq!(normal, (true, true, exe.to_owned()));
            assert_eq!(exception, (false, true, exe.to_owned()));
        }
    }

    #[test]
    fn windowed_process_is_matched_by_image_name_and_can_be_removed_live() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, ShowWindow, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_POPUP,
        };
        let settings = std::sync::Mutex::new(Settings::default());
        let image = std::env::current_exe().unwrap();
        let exe = image.file_name().unwrap().to_str().unwrap();
        // 测试窗口不抢焦点、不出现在任务栏，也不安装系统光标。
        unsafe {
            let class: Vec<_> = "STATIC\0".encode_utf16().collect();
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                -32000,
                -32000,
                64,
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!window.is_null());
            ShowWindow(window, SW_SHOWNOACTIVATE);
            let check = || super::foreground_policy(window, &settings).0;
            let before = check();
            settings
                .lock()
                .unwrap()
                .set_app_rule(exe, Some(AppCursorRule::AlwaysHide));
            let hidden = check();
            settings.lock().unwrap().set_app_rule(exe, None);
            let after = check();
            DestroyWindow(window);
            assert_eq!((before, hidden, after), (false, true, false));
        }
    }

    #[test]
    fn a_windowed_game_yields_the_cursor_only_while_in_front() {
        let mut s = Settings::default();
        s.set_app_rule("Heroes3.exe", Some(AppCursorRule::AlwaysHide));
        let suspend = |exe, full| should_suspend_overlay(&s, exe, "GameWindow", "", full);
        assert!(!suspend("editor.exe", false));
        assert!(suspend("HEROES3.EXE", false));
        assert!(suspend("Heroes3.exe", true));
        assert!(!suspend("editor.exe", false));
        assert!(!suspend("OtherHeroes3.exe", false));
        assert!(!suspend("", false));
        s.set_app_rule("Heroes3.exe", None);
        assert!(!should_suspend_overlay(&s, "Heroes3.exe", "", "", false));
        assert!(should_suspend_overlay(&s, "Heroes3.exe", "", "", true));
    }

    #[test]
    fn explicit_hide_overrides_legacy_and_browser_exceptions() {
        let mut s = Settings {
            fullscreen_overlay_exclusions: "exe:game.exe\nclass:Player\ntitle:Slides".into(),
            ..Settings::default()
        };
        s.set_app_rule("vlc.exe", Some(AppCursorRule::ShowInFullscreen));
        assert!(!should_suspend_overlay(&s, "vlc.exe", "", "", true));
        assert!(!should_suspend_overlay(&s, "game.exe", "", "", true));
        assert!(!should_suspend_overlay(&s, "app.exe", "PLAYER", "", true));
        assert!(!should_suspend_overlay(
            &s,
            "app.exe",
            "",
            "My slides",
            true
        ));
        assert!(!should_suspend_overlay(
            &s,
            "app.exe",
            "Chrome_WidgetWin_1",
            "",
            true
        ));
        s.set_app_rule("game.exe", Some(AppCursorRule::AlwaysHide));
        for full in [false, true] {
            assert!(should_suspend_overlay(
                &s,
                "game.exe",
                "Chrome_WidgetWin_1",
                "",
                full
            ));
        }
        s.set_app_rule("explorer.exe", Some(AppCursorRule::AlwaysHide));
        assert!(!should_suspend_overlay(
            &s,
            "explorer.exe",
            "Progman",
            "",
            true
        ));
    }
}

#[cfg(test)]
mod shell_cursor_tests {
    #[test]
    fn recognizes_start_and_search_hosts() {
        for name in ["StartMenuExperienceHost.exe", "SearchHost.exe", "SearchApp.exe", "SearchUI.exe", "searchhost.EXE"] {
            assert!(super::is_shell_menu_executable(name));
        }
        for name in ["explorer.exe", "ApplicationFrameHost.exe", "chrome.exe", "MySearchHost.exe", ""] {
            assert!(!super::is_shell_menu_executable(name));
        }
    }
}

#[cfg(test)]
mod mouse_input_tests {
    use super::{mouse_button_actions, CursorAnim};
    use crate::settings::AnimationStyle;

    fn frame(anim: &mut CursorAnim, press_event: bool, held: bool) {
        let (begin, end) = mouse_button_actions(anim.mouse_down, press_event, held);
        if begin { anim.begin_press(AnimationStyle::Lazer); }
        if end { anim.end_press(); }
        anim.update(1.0 / 60.0, 0.0, 0.0);
    }

    #[test]
    fn missed_release_recovers_without_another_mouse_event() {
        let mut anim = CursorAnim::default();
        frame(&mut anim, true, true);
        assert!(anim.mouse_down);
        // No release notification: only the physical state changes.
        frame(&mut anim, false, false);
        assert!(!anim.mouse_down);
        for _ in 0..120 { frame(&mut anim, false, false); }
        assert_eq!(anim.scale_value, 1.0);
        assert_eq!(anim.additive_opacity, 0.0);
    }

    #[test]
    fn multiple_buttons_remain_pressed_until_last_button_released() {
        let mut anim = CursorAnim::default();
        frame(&mut anim, true, true);
        frame(&mut anim, true, true);
        frame(&mut anim, false, true); // One button released, another still held.
        assert!(anim.mouse_down);
        frame(&mut anim, false, false);
        assert!(!anim.mouse_down);
    }

    #[test]
    fn short_click_and_stale_press_do_not_leave_pressed_state() {
        assert_eq!(mouse_button_actions(false, true, false), (true, true));
        let mut anim = CursorAnim::default();
        frame(&mut anim, true, false);
        assert!(!anim.mouse_down);
        // Hook lost the down edge; polling also recovers a currently held button.
        frame(&mut anim, false, true);
        assert!(anim.mouse_down);
        frame(&mut anim, false, false);
        assert!(!anim.mouse_down);
        assert_eq!(mouse_button_actions(false, false, false), (false, false));
    }
}
