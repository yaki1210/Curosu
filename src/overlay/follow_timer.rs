//! 高频观察系统光标位置。窗口线程合并通知并在提交前重新取样。

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null;
use std::sync::atomic::{
    AtomicBool, AtomicU64,
    Ordering::{Acquire, Relaxed, Release},
};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use windows_sys::Win32::Foundation::{HWND, POINT, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CancelWaitableTimer, CreateEventW, CreateWaitableTimerExW, SetEvent, SetWaitableTimer,
    WaitForMultipleObjects, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
};
use windows_sys::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, PostMessageW};

const FOLLOW_INTERVAL_MS: i32 = 4;

pub(super) struct FollowTimer {
    state: Arc<TimerState>,
    worker: Option<JoinHandle<()>>,
}

struct TimerState {
    timer: OwnedHandle,
    stop: OwnedHandle,
    active: AtomicBool,
    pending: AtomicBool,
    has_position: AtomicBool,
    position: AtomicU64,
}

impl FollowTimer {
    pub(super) fn start(hwnd: HWND, message: u32) -> Option<Self> {
        let state = unsafe {
            let timer = CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            );
            if timer.is_null() {
                return None;
            }
            let timer = OwnedHandle::from_raw_handle(timer);
            let stop = CreateEventW(null(), 1, 0, null());
            if stop.is_null() {
                return None;
            }
            Arc::new(TimerState {
                timer,
                stop: OwnedHandle::from_raw_handle(stop),
                active: AtomicBool::new(false),
                pending: AtomicBool::new(false),
                has_position: AtomicBool::new(false),
                position: AtomicU64::new(0),
            })
        };
        // 确认系统能够启动高精度定时器。覆盖层显示前保持休眠。
        if !state.arm() || unsafe { CancelWaitableTimer(state.timer.as_raw_handle()) } == 0 {
            return None;
        }

        let hwnd = hwnd as usize;
        let worker_state = Arc::clone(&state);
        let worker = thread::Builder::new()
            .name("curosu-follow".into())
            .spawn(move || worker_state.run(hwnd as HWND, message))
            .ok()?;
        Some(Self {
            state,
            worker: Some(worker),
        })
    }

    pub(super) fn set_active(&self, active: bool) {
        if self.state.active.load(Relaxed) == active {
            return;
        }
        if active {
            if self
                .worker
                .as_ref()
                .is_some_and(|worker| !worker.is_finished())
            {
                self.state.has_position.store(false, Relaxed);
                self.state.active.store(self.state.arm(), Release);
            }
        } else {
            self.state.active.store(false, Release);
            unsafe { CancelWaitableTimer(self.state.timer.as_raw_handle()) };
        }
    }

    pub(super) fn clear_pending(&self) {
        self.state.pending.store(false, Relaxed);
    }

    pub(super) fn acknowledge_position(&self, (x, y): (i32, i32)) {
        // x/y 作为一份快照跨线程发布。
        self.state.position.store(position_key(x, y), Relaxed);
        self.state.has_position.store(true, Release);
    }
}

impl Drop for FollowTimer {
    fn drop(&mut self) {
        unsafe { SetEvent(self.state.stop.as_raw_handle()) };
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl TimerState {
    fn arm(&self) -> bool {
        // 相对超时以负数表示，单位为 100ns。
        let due_time = -i64::from(FOLLOW_INTERVAL_MS) * 10_000;
        unsafe {
            SetWaitableTimer(
                self.timer.as_raw_handle(),
                &due_time,
                FOLLOW_INTERVAL_MS,
                None,
                null(),
                0,
            ) != 0
        }
    }

    fn run(&self, hwnd: HWND, message: u32) {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let handles = [self.stop.as_raw_handle(), self.timer.as_raw_handle()];
        loop {
            let ready = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
            if ready != WAIT_OBJECT_0 + 1 {
                break;
            }
            if !self.active.load(Acquire) || self.pending.load(Relaxed) {
                continue;
            }
            let mut point = POINT { x: 0, y: 0 };
            if unsafe { GetCursorPos(&mut point) } == 0 {
                continue;
            }
            if self.has_position.load(Acquire)
                && self.position.load(Relaxed) == position_key(point.x, point.y)
            {
                continue;
            }
            self.pending.store(true, Relaxed);
            if unsafe { PostMessageW(hwnd, message, 0, 0) } == 0 {
                self.pending.store(false, Relaxed);
            }
        }
        self.active.store(false, Relaxed);
        unsafe { CancelWaitableTimer(self.timer.as_raw_handle()) };
    }
}

fn position_key(x: i32, y: i32) -> u64 {
    (u64::from(x as u32) << 32) | u64::from(y as u32)
}
