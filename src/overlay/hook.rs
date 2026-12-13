//! 低层鼠标钩子（WH_MOUSE_LL）：更新光标位置与按下边沿（释放由逐帧真实状态校正）。
//! 移植自 C# NativeMethods + MainWindow 的钩子处理。
//! 钩子必须安装在带消息循环的线程上。

use crate::log::log;
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, SetWindowsHookExW, UnhookWindowsHookEx, MSLLHOOKSTRUCT,
    WH_MOUSE_LL, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_XBUTTONDOWN,
};

pub static CURSOR_X: AtomicI32 = AtomicI32::new(0);
pub static CURSOR_Y: AtomicI32 = AtomicI32::new(0);
/// 钩子回调计数（健康监测用：区分"没动鼠标"与"钩子已死"）
pub static EVENT_COUNT: AtomicU64 = AtomicU64::new(0);

static mut HOOK: *mut c_void = std::ptr::null_mut();

// WH_MOUSE_LL 回调与覆盖层消息循环在同一线程。只保留一组节拍所需的按下时间，
// 节拍只计左右键，统计包含全部按键，避免低帧率下合并多次按下。
thread_local! {
    static TAPS: Cell<([u32; 16], usize)> = const { Cell::new(([0; 16], 0)) };
    static PRESSES: Cell<Presses> = const { Cell::new(Presses { points: [(0, 0); 16], len: 0 }) };
}

#[derive(Clone, Copy, Default)]
pub(super) struct Presses {
    points: [(i32, i32); 16],
    len: usize,
}

impl Presses {
    pub(super) fn push(&mut self, pos: (i32, i32)) {
        if self.len == self.points.len() {
            self.points.rotate_left(1);
            self.len -= 1;
        }
        self.points[self.len] = pos;
        self.len += 1;
    }

    pub(super) fn positions(&self) -> &[(i32, i32)] {
        &self.points[..self.len]
    }
}

fn record_tap(time_ms: u32) {
    let (mut times, mut len) = TAPS.get();
    if len == times.len() {
        times.rotate_left(1);
        len -= 1;
    }
    times[len] = time_ms;
    TAPS.set((times, len + 1));
}

pub(super) fn take_taps() -> impl Iterator<Item = u32> {
    let (times, len) = TAPS.take();
    times.into_iter().take(len)
}

pub(super) fn clear_taps() {
    TAPS.take();
}

unsafe extern "system" fn low_level_mouse_proc(
    _ncode: i32,
    wparam: usize,
    lparam: LPARAM,
) -> isize {
    if _ncode >= 0 {
        let data = lparam as *const MSLLHOOKSTRUCT;
        let pt = (*data).pt;
        CURSOR_X.store(pt.x, Ordering::Relaxed);
        CURSOR_Y.store(pt.y, Ordering::Relaxed);
        EVENT_COUNT.fetch_add(1, Ordering::Relaxed);
        match wparam as u32 {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                // 弹窗只旁听按下事件，不消费光标边沿、节拍或发往前台程序的点击。
                super::achievement_popup::on_mouse_down();
                if matches!(wparam as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
                    record_tap((*data).time);
                }
                let mut presses = PRESSES.get();
                presses.push((pt.x, pt.y));
                PRESSES.set(presses);
            }
            _ => {}
        }
    }
    CallNextHookEx(HOOK, _ncode, wparam, lparam)
}

/// 在当前线程安装钩子。成功返回 true。
pub fn install() -> bool {
    unsafe {
        let hook = SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(low_level_mouse_proc),
            GetModuleHandleW(std::ptr::null()),
            0,
        );
        HOOK = hook;
        if hook.is_null() {
            log("mouse hook install failed");
            false
        } else {
            log("mouse hook installed");
            true
        }
    }
}

pub fn uninstall() {
    clear_taps();
    take_presses();
    unsafe {
        if !HOOK.is_null() {
            UnhookWindowsHookEx(HOOK);
            HOOK = std::ptr::null_mut();
        }
    }
}

/// 用当前真实光标位置初始化坐标（避免首个鼠标事件前停留在 0,0）。
pub fn init_position() {
    poll_position();
}

/// 一帧内的每次点击保留各自位置，读完即清空。
pub(super) fn take_presses() -> Presses {
    PRESSES.take()
}

pub fn cursor_pos() -> (i32, i32) {
    (
        CURSOR_X.load(Ordering::Relaxed),
        CURSOR_Y.load(Ordering::Relaxed),
    )
}

/// 当前钩子回调计数。
pub fn event_count() -> u64 {
    EVENT_COUNT.load(Ordering::Relaxed)
}

/// 每帧用 GetCursorPos 刷新位置。位置来源从此不依赖钩子存活
/// （WH_MOUSE_LL 回调超时会被系统静默摘除，导致覆盖层冻结、
/// 而系统光标已是空白 → 表现为"光标消失"）。钩子仅负责点击边沿。
pub fn poll_position() {
    if let Some((x, y)) = system_cursor_pos() {
        CURSOR_X.store(x, Ordering::Relaxed);
        CURSOR_Y.store(y, Ordering::Relaxed);
    }
}

pub(super) fn system_cursor_pos() -> Option<(i32, i32)> {
    let mut pt: windows_sys::Win32::Foundation::POINT = unsafe { std::mem::zeroed() };
    (unsafe { GetCursorPos(&mut pt) } != 0).then_some((pt.x, pt.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_press_positions_survive_a_slow_frame_without_replay() {
        let mut presses = Presses::default();
        for i in 0..18 {
            presses.push((i, -i));
        }
        PRESSES.set(presses);
        assert!(take_presses()
            .positions()
            .iter()
            .copied()
            .eq((2..18).map(|i| (i, -i))));
        assert!(take_presses().positions().is_empty());
    }

    #[test]
    fn taps_are_bounded_ordered_and_consumed_only_once() {
        for i in 0..20 {
            record_tap(i * 200);
        }
        assert!(take_taps().eq((4..20).map(|i| i * 200)));
        assert!(take_taps().next().is_none());
        record_tap(4_000);
        clear_taps();
        record_tap(5_000);
        assert!(take_taps().eq([5_000]));
    }
}
