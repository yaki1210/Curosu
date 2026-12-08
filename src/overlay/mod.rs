//! 覆盖层窗口：跟随鼠标的 160px 点击穿透置顶窗口 + 帧循环 + 悬停检测 + 任务栏预览修复。
//! 移植自 C# MainWindow.cs。

mod achievement;
mod achievement_popup;
pub mod anim;
pub mod hook;
pub mod render;

use crate::audio::TapPlayer;
use crate::log::log;
use crate::settings::{AnimationStyle, Settings};
use crate::system_cursor;
use achievement::HundredTurns;
use anim::{CursorAnim, CursorGeometry};
use render::{decode_png, Compositor, CursorTextures};
use std::sync::{Arc, Mutex};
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
    GWL_STYLE, HWND_TOPMOST, MSG, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE,
    WM_APP, WM_CONTEXTMENU, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_ENDSESSION, WM_LBUTTONUP,
    WM_PAINT, WM_QUERYENDSESSION, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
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

const FRAME_MS: u32 = 8;
const INPUT_DESKTOP_CHECK_INTERVAL_S: f64 = 0.25;
const FULLSCREEN_CHECK_INTERVAL_S: f64 = 0.25;
const TASKBAR_PREVIEW_TRANSITION_S: f64 = 1.0;

struct Overlay {
    hwnd: HWND,
    compositor: Compositor,
    textures: CursorTextures,
    geom: CursorGeometry,
    cursor_opacity: f64,
    animation_style: AnimationStyle,
    anim: CursorAnim,
    hundred_turns: HundredTurns,
    settings: Arc<Mutex<Settings>>,
    tap: TapPlayer,
    hover: TapPlayer,

    cursor_enabled: bool,
    suspended_for_secure_desktop: bool,
    suspended_for_fullscreen: bool,
    suspended_for_taskbar_preview: bool,
    recent_taskbar_hover: Option<(u32, f64)>,
    last_input_desktop_check_s: f64,
    last_fullscreen_check_s: f64,
    force_topmost: bool,
    dpi_scale: f64,
    dpi_monitor: HMONITOR,
    down_start: (f64, f64),
    last_cursor_handle: *mut core::ffi::c_void,
    baseline_normal_handle: *mut core::ffi::c_void,
    was_hovering: bool,
    was_hover_candidate: bool,
    was_resize_prompt: bool,
    last_hover_sound_s: f64,
    last_frame_time: f64,
    last_window: (i32, i32, i32, i32),
    last_foreground: HWND,
    last_z_order_refresh_s: f64,
    frame_ready: bool,
    mouse_hook_active: bool,
    hook_events: u64,
    hook_alive_s: f64,
    health_pos: (i32, i32),
}

static OVERLAY: Mutex<Option<usize>> = Mutex::new(None);

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                return 0;
            }
            WM_TIMER => {
                if let Some(o) = overlay_ptr() {
                    (*o).frame();
                }
                return 0;
            }
            WM_PAINT => {
                if let Some(o) = overlay_ptr() {
                    (*o).frame();
                }
                return 0;
            }
            WM_DPICHANGED => {
                // DPI 每帧按光标所在显示器求值（update_dpi），不依赖此事件
                // （分层 + NOACTIVATE 窗口该事件触发不可靠）。
                if let Some(o) = overlay_ptr() {
                    (*o).force_topmost = true;
                }
                return 0;
            }
            WM_TRAY => {
                if let Some(o) = overlay_ptr() {
                    (*o).handle_tray(lparam as u32);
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
            WM_DESTROY => {
                system_cursor::restore_force();
                PostQuitMessage(0);
                return 0;
            }
            WM_QUERYENDSESSION => {
                // 关机/注销确认框可能在本进程仍存活时出现；必须立刻还原系统光标。
                system_cursor::restore_force();
                if let Some(o) = overlay_ptr() {
                    ShowWindow((*o).hwnd, SW_HIDE);
                }
                return 1;
            }
            WM_ENDSESSION => {
                if wparam != 0 {
                    system_cursor::restore_force();
                    PostQuitMessage(0);
                } else if let Some(o) = overlay_ptr() {
                    // 用户取消了关机/注销：若覆盖层本应继续工作，重新隐藏系统光标。
                    if (*o).cursor_enabled
                        && !(*o).suspended_for_secure_desktop
                        && !(*o).suspended_for_fullscreen
                        && !(*o).suspended_for_taskbar_preview
                    {
                        if system_cursor::install() {
                            (*o).force_topmost = true;
                            (*o).frame_ready = false;
                            ShowWindow((*o).hwnd, SW_SHOWNOACTIVATE);
                        }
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

        // 提高系统计时器精度到 1ms：SetTimer(8ms) 默认受 15.6ms 计时器周期
        // 限制（实际 ~64fps），会拖累弹性回弹快扫段的渲染帧数。与原版
        // WPF 渲染时钟（vsync 60~144Hz）拉齐后转圈动画更流畅。
        timeBeginPeriod(1);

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

        let (geom, cursor_opacity, animation_style) = {
            let s = settings.lock().unwrap_or_else(|e| e.into_inner());
            (anim::geometry_for_width(s.cursor_width), s.cursor_opacity, s.animation_style)
        };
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

        let mut overlay = Box::new(Overlay {
            hwnd,
            compositor,
            textures,
            geom,
            cursor_opacity,
            animation_style,
            anim: CursorAnim::default(),
            hundred_turns: HundredTurns::load(),
            settings,
            tap,
            hover,
            cursor_enabled: true,
            suspended_for_secure_desktop: false,
            suspended_for_fullscreen: false,
            suspended_for_taskbar_preview: false,
            recent_taskbar_hover: None,
            last_input_desktop_check_s: f64::NEG_INFINITY,
            last_fullscreen_check_s: f64::NEG_INFINITY,
            force_topmost: true,
            dpi_scale: 1.0,
            dpi_monitor: std::ptr::null_mut(),
            down_start: (0.0, 0.0),
            last_cursor_handle: std::ptr::null_mut(),
            baseline_normal_handle: std::ptr::null_mut(),
            was_hovering: false,
            was_hover_candidate: false,
            was_resize_prompt: false,
            last_hover_sound_s: f64::NEG_INFINITY,
            last_frame_time: 0.0,
            last_window: (i32::MIN, i32::MIN, 0, 0),
            last_foreground: std::ptr::null_mut(),
            last_z_order_refresh_s: f64::NEG_INFINITY,
            frame_ready: false,
            mouse_hook_active: false,
            hook_events: 0,
            hook_alive_s: f64::NEG_INFINITY,
            health_pos: (i32::MIN, i32::MIN),
        });

        // 共享指针给 WndProc（存为 usize 以满足 Send）
        *OVERLAY.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(&mut *overlay as *mut Overlay as usize);

        // 托盘图标
        crate::tray::add(hwnd);

        // 安装系统光标替换 + 鼠标钩子（钩子失败时帧循环自动回退轮询）
        if system_cursor::install() {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            overlay.mouse_hook_active = hook::install();
            hook::init_position();
            overlay.hook_events = hook::event_count();
            overlay.hook_alive_s = now_seconds();
        }
        SetTimer(hwnd, 1, FRAME_MS, None);
        overlay.force_topmost = true;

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
        KillTimer(hwnd, 1);
        timeEndPeriod(1);
        crate::settings_ui::quit(); // 通知设置线程退出
        hook::uninstall();
        system_cursor::restore_force();
        crate::tray::remove(hwnd);
        *OVERLAY.lock().unwrap_or_else(|e| e.into_inner()) = None;
        drop(overlay);
    }
}

impl Overlay {
    fn frame(&mut self) {
        if !self.cursor_enabled {
            return;
        }
        let now = now_seconds();
        self.update_secure_desktop_state(now);
        if self.suspended_for_secure_desktop {
            self.hundred_turns.cancel_tracking();
            return;
        }
        self.update_fullscreen_state(now);
        if self.suspended_for_fullscreen {
            self.hundred_turns.cancel_tracking();
            return;
        }
        // 即使钩子失效或覆盖层暂停，也要用当前位置判断是否离开预览。
        hook::poll_position();
        self.update_taskbar_preview_state(now);
        if self.suspended_for_taskbar_preview {
            self.hundred_turns.cancel_tracking();
            return;
        }
        let mut dt = now - self.last_frame_time;
        self.last_frame_time = now;
        if dt <= 0.0 || dt > 0.1 {
            dt = 1.0 / 60.0;
        }
        unsafe {
            let foreground = GetForegroundWindow();
            if foreground != self.last_foreground {
                self.last_foreground = foreground;
                self.force_topmost = true;
            }
            // 开始菜单、任务栏预览和部分全屏窗口会重新整理 Z 序。
            // 定期补一次 TOPMOST，解决光标停住时自绘层被遮住的问题。
            if now - self.last_z_order_refresh_s >= 0.20 || IsWindowVisible(self.hwnd) == 0 {
                self.force_topmost = true;
            }
        }
        // 按光标所在显示器实时求 DPI（修复跨显示器/事件丢失时的右下偏移）。
        self.update_dpi();
        self.update_mouse_state();
        // 钩子健康监测：超时无回调且光标在动 → 自动重装。
        self.check_hook_health(now);
        let (cx, cy) = hook::cursor_pos();
        let (dx, dy) = (cx as f64 - self.down_start.0, cy as f64 - self.down_start.1);
        let previous_anim = self.anim;
        self.anim.update(dt, dx / self.dpi_scale, dy / self.dpi_scale);
        // lazer Update: float the rotation origin once distance exceeds 60 logical units.
        if self.anim.mouse_down
            && self.anim.style() == AnimationStyle::Lazer
            && dx.hypot(dy) > 60.0 * self.dpi_scale
        {
            let amount = (0.04 / (dt * 1000.0)).clamp(0.0, 1.0);
            self.down_start.0 += dx * amount;
            self.down_start.1 += dy * amount;
        }
        self.render_frame(self.anim.visual_changed_from(&previous_anim), now);
        if self.hundred_turns.finish_return(self.anim.is_idle()) {
            achievement::present((cx, cy));
        }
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
            self.suspended_for_fullscreen = false;
            self.suspended_for_taskbar_preview = false;
            self.recent_taskbar_hover = None;
            system_cursor::restore();
            if !system_cursor::install_static_fallback(self.geom.cursor_width * self.dpi_scale) {
                log("UAC fallback cursor installation failed; using the user's cursor scheme");
            }
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        } else if input_desktop_available && self.suspended_for_secure_desktop {
            log("secure desktop left; restoring cursor overlay");
            self.suspended_for_secure_desktop = false;
            // 移除仅在 UAC 期间使用的静态 .cur，再恢复原有动画覆盖层。
            system_cursor::restore();
            if system_cursor::install() {
                hook::init_position();
                self.force_topmost = true;
                self.frame_ready = false;
                unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
            } else {
                // 如果恢复失败，保持普通系统光标，避免再次出现无鼠标的状态。
                self.cursor_enabled = false;
            }
        }
    }

    /// 真正独占全屏可绕过 DWM 合成，桌面覆盖层不保证能显示。检测到前台窗口覆盖
    /// 整个显示器时，停止覆盖层并还原用户原来的鼠标方案；退出全屏后恢复动画。
    fn update_fullscreen_state(&mut self, now: f64) {
        if now - self.last_fullscreen_check_s < FULLSCREEN_CHECK_INTERVAL_S {
            return;
        }
        self.last_fullscreen_check_s = now;

        let (fullscreen_exclusions, fullscreen_exclusion_executables) = {
            let settings = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            (
                settings.fullscreen_overlay_exclusions.clone(),
                settings.fullscreen_overlay_exclusion_executables.clone(),
            )
        };
        let fullscreen = unsafe {
            foreground_window_covers_monitor(
                &fullscreen_exclusions,
                &fullscreen_exclusion_executables,
            )
        };
        if fullscreen && !self.suspended_for_fullscreen {
            log("fullscreen foreground entered; restoring user's system cursor");
            self.suspended_for_fullscreen = true;
            self.suspended_for_taskbar_preview = false;
            self.recent_taskbar_hover = None;
            system_cursor::restore();
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        } else if !fullscreen && self.suspended_for_fullscreen {
            log("fullscreen foreground left; restoring cursor overlay");
            self.suspended_for_fullscreen = false;
            if system_cursor::install() {
                hook::init_position();
                self.force_topmost = true;
                self.frame_ready = false;
                unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
            } else {
                self.cursor_enabled = false;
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

    fn update_mouse_state(&mut self) {
        // 钩子只提供快速点击及按下坐标；真实按键状态始终参与校正，
        // 避免丢失 MouseUp / 钩子静默失效 / 暂停恢复后永久保持按下。
        let press_event = hook::take_press();
        let held = any_mouse_button_pressed();
        let (begin, end) = mouse_button_actions(self.anim.mouse_down, press_event, held);
        if begin {
            let position = if press_event {
                hook::press_pos()
            } else {
                hook::cursor_pos()
            };
            self.begin_press(position);
        }
        self.hundred_turns.sample(hook::cursor_pos());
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

        self.update_drag();
        self.update_hover();
    }

    fn begin_press(&mut self, position: (i32, i32)) {
        if self.anim.mouse_down && self.anim.drag_active {
            return;
        }
        if !self.anim.mouse_down && self.animation_style == AnimationStyle::Lazer {
            self.hundred_turns.begin(position, self.dpi_scale);
        }
        self.anim.begin_press(self.animation_style);
        let (cx, cy) = position;
        self.down_start = (cx as f64, cy as f64);
        self.force_topmost = true;
        self.play_tap(1.0);
    }

    fn end_press(&mut self) {
        self.hundred_turns.release();
        self.anim.end_press();
        self.play_tap(0.8);
        self.force_topmost = true;
    }

    fn update_drag(&mut self) {
        if self.anim.mouse_down && !self.anim.drag_active {
            let (cx, cy) = hook::cursor_pos();
            let dx = cx as f64 - self.down_start.0;
            let dy = cy as f64 - self.down_start.1;
            let threshold = match self.anim.style() {
                AnimationStyle::Lazer => 80.0,
                AnimationStyle::Classic => self.geom.cursor_width,
            } * self.dpi_scale;
            if (dx * dx + dy * dy) > threshold * threshold {
                self.anim.drag_active = true;
            }
        }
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

        let resize_prompt_mode = {
            let g = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            g.hover_sound_as_resize_prompt
        };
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
        let settings = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        if !settings.tap_sound_enabled || settings.tap_sound_volume <= 0.0 {
            return;
        }
        let freq = base_freq - 0.01 + rand_f() * 0.02;
        let volume = base_freq * settings.tap_sound_volume;
        let balance = self.get_balance();
        self.tap.play(freq, volume, balance);
    }

    fn play_hover(&mut self) {
        let settings = self.settings.lock().unwrap_or_else(|e| e.into_inner());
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

    fn render_frame(&mut self, visual_changed: bool, now: f64) {
        let ps = self.geom.window_size * self.dpi_scale;
        let win_w = ps.ceil() as u32;
        let win_h = ps.ceil() as u32;
        let mut redraw = visual_changed;
        if self.compositor.w != win_w || self.compositor.h != win_h {
            if let Some(c) = Compositor::new(win_w, win_h) {
                self.compositor = c;
                redraw = true;
            }
        }
        let pgeom = CursorGeometry {
            cursor_width: self.geom.cursor_width * self.dpi_scale,
            cursor_height: self.geom.cursor_height * self.dpi_scale,
            window_size: ps,
            window_margin: self.geom.window_margin * self.dpi_scale,
        };
        let (cx, cy) = hook::cursor_pos();
        let x = cx - (self.geom.window_margin * self.dpi_scale).round() as i32;
        let y = cy - (self.geom.window_margin * self.dpi_scale).round() as i32;
        let cur = (x, y, win_w as i32, win_h as i32);
        if self.force_topmost || cur != self.last_window {
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    win_w as i32,
                    win_h as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            self.last_window = cur;
            if self.force_topmost {
                self.last_z_order_refresh_s = now;
            }
            self.force_topmost = false;
        }
        if redraw || !self.frame_ready {
            self.compositor.draw(
                &pgeom,
                &self.anim,
                &self.textures,
                self.cursor_opacity,
            );
            self.compositor.present(self.hwnd, self.cursor_opacity);
            self.frame_ready = true;
        }
    }

    fn toggle_enabled(&mut self, enabled: bool) {
        if self.cursor_enabled == enabled {
            return;
        }
        self.cursor_enabled = enabled;
        if enabled {
            if !system_cursor::install() {
                self.cursor_enabled = false;
                return;
            }
            self.mouse_hook_active = hook::install();
            hook::init_position();
            self.hook_events = hook::event_count();
            self.hook_alive_s = now_seconds();
            self.health_pos = hook::cursor_pos();
            self.force_topmost = true;
            self.frame_ready = false;
            unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
        } else {
            self.hundred_turns.cancel_tracking();
            self.suspended_for_secure_desktop = false;
            self.suspended_for_fullscreen = false;
            self.suspended_for_taskbar_preview = false;
            self.recent_taskbar_hover = None;
            hook::uninstall();
            self.mouse_hook_active = false;
            system_cursor::restore();
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    fn open_settings(&mut self) {
        // 幂等：常驻设置线程只启动一次，之后通过命令通道显示窗口。
        crate::settings_ui::ensure_started(self.settings.clone(), self.hwnd);
        crate::settings_ui::show();
    }

    fn reapply_settings(&mut self) {
        let s = {
            let g = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            g.clone()
        };
        self.tap.set_enabled(s.tap_sound_enabled);
        self.tap.set_volume(s.tap_sound_volume);
        self.hover.set_enabled(s.hover_sound_enabled);
        self.hover.set_volume(s.hover_sound_volume);
        crate::autostart::apply(s.auto_start);
        self.animation_style = s.animation_style;
        if (self.cursor_opacity - s.cursor_opacity).abs() > 0.001 {
            self.cursor_opacity = s.cursor_opacity;
            self.frame_ready = false;
        }
        // 光标尺寸变更
        let g = anim::geometry_for_width(s.cursor_width);
        if (g.cursor_width - self.geom.cursor_width).abs() > 0.001 {
            self.geom = g;
            self.force_topmost = true;
        }
    }

    fn handle_tray(&mut self, lparam: u32) {
        if lparam == WM_RBUTTONUP as u32 || lparam == WM_CONTEXTMENU as u32 {
            crate::tray::show_menu(self.hwnd, self.cursor_enabled);
        } else if lparam == WM_LBUTTONUP as u32 {
            self.open_settings();
        }
    }
}

fn now_seconds() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn rand_f() -> f64 {
    // 轻量伪随机 0..1
    let t = now_seconds() * 1_000_000_000.0;
    let frac = (t * 2654435761.0).fract();
    frac.abs()
}

/// 返回前台窗口是否需要全屏降级。浏览器全屏视频仍由 DWM/浏览器窗口承载，
/// 因而保留动画覆盖层；其余覆盖显示器的程序（例如游戏）则恢复系统鼠标。
unsafe fn foreground_window_covers_monitor(
    fullscreen_exclusions: &str,
    fullscreen_exclusion_executables: &[String],
) -> bool {
    let hwnd = GetForegroundWindow();
    if hwnd.is_null()
        || IsWindowVisible(hwnd) == 0
        || is_desktop_shell_window(hwnd)
        || is_windows_screen_capture_overlay(hwnd)
        || is_browser_window(hwnd)
        || matches_fullscreen_exclusion(
            hwnd,
            fullscreen_exclusions,
            fullscreen_exclusion_executables,
        )
    {
        return false;
    }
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

/// 点击桌面后 Explorer 的 Progman / WorkerW 可能成为前台窗口，且其矩形覆盖
/// 整个显示器。它们不是独占全屏程序，必须在全屏降级检测中排除。
unsafe fn is_desktop_shell_window(hwnd: HWND) -> bool {
    matches!(
        window_class_name(hwnd).as_deref(),
        Some("Progman") | Some("WorkerW")
    ) || is_shell_menu_window(hwnd)
}

/// Win+Shift+S 的全屏选区由系统截图宿主显示。它不是游戏全屏，因此保持
/// Curosu 的动画覆盖层，而不是回退到系统鼠标。
unsafe fn is_windows_screen_capture_overlay(hwnd: HWND) -> bool {
    matches!(
        window_executable_name(hwnd).as_deref(),
        Some("ScreenClippingHost.exe") | Some("SnippingTool.exe")
    )
}

/// Chromium 系浏览器共用 Chrome_WidgetWin_1；Firefox 使用 MozillaWindowClass。
/// 这些窗口的视频全屏无需禁用 Curosu 动画覆盖层。
unsafe fn is_browser_window(hwnd: HWND) -> bool {
    matches!(
        window_class_name(hwnd).as_deref(),
        Some("Chrome_WidgetWin_1") | Some("MozillaWindowClass")
    )
}

/// 用户可在设置中按程序名、窗口类名或标题关键字排除全屏降级。空行与未知格式
/// 被忽略，规则比较不区分 ASCII 大小写。
unsafe fn matches_fullscreen_exclusion(
    hwnd: HWND,
    rules: &str,
    executables: &[String],
) -> bool {
    let class_name = window_class_name(hwnd).unwrap_or_default();
    let title = window_title(hwnd);
    let executable = window_executable_name(hwnd).unwrap_or_default();

    if executables
        .iter()
        .any(|entry| executable.eq_ignore_ascii_case(entry.trim()))
    {
        return true;
    }
    if rules.trim().is_empty() {
        return false;
    }

    rules.lines().map(str::trim).filter(|rule| !rule.is_empty()).any(|rule| {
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

unsafe fn window_executable_name(hwnd: HWND) -> Option<String> {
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
    let queried = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut len);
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
unsafe fn is_shell_menu_window(hwnd: HWND) -> bool {
    let Some(class_name) = window_class_name(hwnd) else { return false; };
    if !matches!(class_name.as_str(), "Windows.UI.Core.CoreWindow" | "Windows.UI.Composition.DesktopWindowContentBridge" | "XamlExplorerHostIslandWindow") {
        return false;
    }
    window_executable_name(hwnd).as_deref().is_some_and(is_shell_menu_executable)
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
    use super::{mouse_button_actions, AnimationStyle, CursorAnim};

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
