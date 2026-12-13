//! 系统光标替换：把 14 种标准光标替换为 32x32 空白光标，退出时恢复。
//! 移植自 C# CursorReplacer.cs。

use crate::log::log;
use std::sync::Mutex;
use windows_sys::Win32::Graphics::Gdi::{DeleteObject, GetBitmapBits};
use windows_sys::Win32::System::Console::{
    SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT, CTRL_C_EVENT, CTRL_LOGOFF_EVENT,
    CTRL_SHUTDOWN_EVENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CopyIcon, CreateCursor, DestroyCursor, GetIconInfo, LoadCursorW, LoadImageW, SetSystemCursor,
    SystemParametersInfoW, HCURSOR, ICONINFO, IMAGE_CURSOR, LR_DEFAULTCOLOR, SPIF_SENDCHANGE,
    SPI_SETCURSORS,
};

/// 标准光标 ID（与 C# OCR_* 常量一致）。
pub const OCR_NORMAL: u32 = 32512;
pub const OCR_IBEAM: u32 = 32513;
pub const OCR_WAIT: u32 = 32514;
pub const OCR_CROSS: u32 = 32515;
pub const OCR_UP: u32 = 32516;
pub const OCR_SIZENWSE: u32 = 32642;
pub const OCR_SIZENESW: u32 = 32643;
pub const OCR_SIZEWE: u32 = 32644;
pub const OCR_SIZENS: u32 = 32645;
pub const OCR_SIZEALL: u32 = 32646;
pub const OCR_NO: u32 = 32648;
pub const OCR_HAND: u32 = 32649;
pub const OCR_APPSTARTING: u32 = 32650;
pub const OCR_HELP: u32 = 32651;

const CURSOR_IDS: [u32; 14] = [
    OCR_NORMAL,
    OCR_IBEAM,
    OCR_WAIT,
    OCR_CROSS,
    OCR_UP,
    OCR_SIZENWSE,
    OCR_SIZENESW,
    OCR_SIZEWE,
    OCR_SIZENS,
    OCR_SIZEALL,
    OCR_NO,
    OCR_HAND,
    OCR_APPSTARTING,
    OCR_HELP,
];

const UAC_FALLBACK_CURSOR_RESOURCE_ID: u16 = 2;
const MASK_BYTES: usize = 32 * 32 / 8;
const AND_MASK: [u8; MASK_BYTES] = [0xff; MASK_BYTES];
const XOR_MASK: [u8; MASK_BYTES] = [0; MASK_BYTES];

enum CursorState {
    Restored,
    StaticFallback,
    Hidden {
        handles: [usize; CURSOR_IDS.len()],
        recheck_all: bool,
    },
}

static STATE: Mutex<CursorState> = Mutex::new(CursorState::Restored);

fn lock_state() -> std::sync::MutexGuard<'static, CursorState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn get_blank_handle(cursor_id: u32) -> HCURSOR {
    let state = lock_state();
    let CursorState::Hidden { handles, .. } = &*state else {
        return std::ptr::null_mut();
    };
    CURSOR_IDS
        .iter()
        .position(|&id| id == cursor_id)
        .map_or(std::ptr::null_mut(), |i| handles[i] as HCURSOR)
}

fn system_handle(id: u32) -> HCURSOR {
    unsafe { LoadCursorW(std::ptr::null_mut(), id as *const u16) }
}

fn hide_cursor(id: u32) -> bool {
    let blank = create_blank_cursor();
    if blank.is_null() {
        log(&format!("CreateCursor failed for id={id}"));
        return false;
    }
    unsafe {
        if SetSystemCursor(blank, id) == 0 {
            log(&format!("SetSystemCursor failed for id={id}"));
            DestroyCursor(blank);
            return false;
        }
    }
    true
}

/// 先替换默认箭头。若失败，保留用户方案，不继续隐藏其他光标。
pub fn install() -> bool {
    let mut state = lock_state();
    if matches!(*state, CursorState::Hidden { .. }) {
        return true;
    }
    let mut handles = [0; CURSOR_IDS.len()];
    for (i, id) in CURSOR_IDS.into_iter().enumerate() {
        if hide_cursor(id) {
            // SetSystemCursor 成功后销毁传入的光标，须重新取得共享句柄。
            handles[i] = system_handle(id) as usize;
        } else if id == OCR_NORMAL {
            return false;
        }
    }
    *state = CursorState::Hidden {
        handles,
        recheck_all: false,
    };
    true
}

/// 电脑控制工具退出时可能原地重载光标方案，句柄和 CURSOR_SHOWING 都不变。
/// 只检查标准光标。读取失败时保留现状，等下次检查再试。
pub fn repair_hidden(active: HCURSOR) {
    lock_state().repair_hidden(active, system_handle, hide_cursor);
}

impl CursorState {
    fn repair_hidden(
        &mut self,
        active: HCURSOR,
        load: impl Fn(u32) -> HCURSOR,
        mut hide: impl FnMut(u32) -> bool,
    ) {
        let Self::Hidden {
            handles,
            recheck_all,
        } = self
        else {
            return;
        };
        // 默认箭头排在首位。平时只读取它、当前光标和句柄发生变化的光标。
        let mut scan_all = std::mem::take(recheck_all);
        for (id, saved) in CURSOR_IDS.into_iter().zip(handles) {
            let current = load(id);
            if !scan_all && id != OCR_NORMAL && current != active && current as usize == *saved {
                continue;
            }
            match is_blank_cursor(current) {
                Some(true) => *saved = current as usize,
                Some(false) => {
                    // 系统会逐个重载光标。此轮修复后，下轮再核对整套方案，
                    // 避免留下刚检查完就被外部重置的光标。
                    scan_all = true;
                    *recheck_all = true;
                    *saved = if hide(id) { load(id) as usize } else { 0 };
                }
                None => {}
            }
        }
    }
}

fn is_blank_cursor(cursor: HCURSOR) -> Option<bool> {
    unsafe {
        let mut icon: ICONINFO = std::mem::zeroed();
        if cursor.is_null() || GetIconInfo(cursor, &mut icon) == 0 {
            return None;
        }
        // CreateCursor 生成单色光标，掩码位图的上半为 AND，下半为 XOR。
        let result = if !icon.hbmColor.is_null() {
            DeleteObject(icon.hbmColor);
            Some(false)
        } else {
            let mut bits = [0u8; MASK_BYTES * 2];
            let len = GetBitmapBits(icon.hbmMask, bits.len() as i32, bits.as_mut_ptr().cast());
            (len > 0).then(|| {
                len as usize == bits.len()
                    && bits[..MASK_BYTES] == AND_MASK
                    && bits[MASK_BYTES..] == XOR_MASK
            })
        };
        DeleteObject(icon.hbmMask);
        result
    }
}

/// 覆盖层无法绘制的位置（例如 UAC 安全桌面或 DWM 任务栏缩略图）使用的
/// 静态光标。它只替换当前会话的系统光标，调用 `restore` 后会重新载入用户
/// 原来的鼠标方案。资源按覆盖层当前的物理像素宽度加载，保证 UAC 时的
/// 临时指针尺寸与设置中的光标大小一致。
pub fn install_static_fallback(cursor_width_px: f64) -> bool {
    let mut state = lock_state();
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let size = cursor_width_px.round().clamp(16.0, 64.0) as i32;
        let source = LoadImageW(
            hinst,
            UAC_FALLBACK_CURSOR_RESOURCE_ID as usize as *const u16,
            IMAGE_CURSOR,
            size,
            size,
            LR_DEFAULTCOLOR,
        );
        if source.is_null() {
            log(&format!(
                "LoadImageW failed for static fallback cursor size={size}"
            ));
            return false;
        }

        let mut installed_normal = false;
        for id in CURSOR_IDS {
            // SetSystemCursor 会销毁传入的句柄，资源句柄必须先复制。
            let cursor = CopyIcon(source);
            if cursor.is_null() {
                log(&format!("CopyIcon failed for static fallback id={id}"));
                continue;
            }
            if SetSystemCursor(cursor, id) == 0 {
                log(&format!(
                    "SetSystemCursor failed for static fallback id={id}"
                ));
                DestroyCursor(cursor);
                continue;
            }
            if id == OCR_NORMAL {
                installed_normal = true;
            }
        }
        DestroyCursor(source);
        log(&format!(
            "system_cursor::install_static_fallback installed={installed_normal} size={size}"
        ));
        if installed_normal {
            *state = CursorState::StaticFallback;
        }
        installed_normal
    }
}

/// 若当前替换了系统光标，则恢复用户原来的鼠标方案。
pub fn restore() {
    let mut state = lock_state();
    if !matches!(*state, CursorState::Restored) {
        restore_locked(&mut state);
    }
}

/// 无条件从注册表重载用户的鼠标方案。关机、Ctrl+C、panic、析构等路径使用，
/// 不依赖安装标志（标志可能因竞态不准）。
pub fn restore_force() {
    restore_locked(&mut lock_state());
}

fn restore_locked(state: &mut CursorState) {
    let restored =
        unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), SPIF_SENDCHANGE) };
    log(&format!("Restore system cursors ok={restored}"));
    if restored == 0 {
        restore_default_cursors();
    }
    *state = CursorState::Restored;
}

fn restore_default_cursors() {
    unsafe {
        for id in CURSOR_IDS.iter() {
            let original = system_handle(*id);
            if original.is_null() {
                continue;
            }
            let copy = CopyIcon(original);
            if !copy.is_null() {
                SetSystemCursor(copy, *id);
            }
        }
        log("Restored cursors from default system cursor handles.");
    }
}

fn create_blank_cursor() -> HCURSOR {
    unsafe {
        CreateCursor(
            std::ptr::null_mut(),
            0,
            0,
            32,
            32,
            AND_MASK.as_ptr().cast(),
            XOR_MASK.as_ptr().cast(),
        )
    }
}

/// 离开作用域时无条件恢复系统光标（覆盖正常返回与 panic unwind）。
pub struct RestoreGuard;

impl Drop for RestoreGuard {
    fn drop(&mut self) {
        restore_force();
    }
}

unsafe extern "system" fn ctrl_handler(ctrl_type: u32) -> i32 {
    match ctrl_type {
        CTRL_C_EVENT | CTRL_BREAK_EVENT | CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT
        | CTRL_SHUTDOWN_EVENT => {
            // 必须先还原再让默认处理继续；否则进程可能被直接结束而看不到鼠标。
            restore_force();
            0
        }
        _ => 0,
    }
}

/// 注册控制台/关机控制处理（Ctrl+C、控制台关闭、注销、关机）。
/// GUI 子系统进程通常收不到 Ctrl+C，但仍可能收到关闭与会话结束通知。
pub fn install_process_exit_handlers() {
    unsafe {
        SetConsoleCtrlHandler(Some(ctrl_handler), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 使用进程私有光标和模拟的替换操作，不改动测试机器上的系统光标。
    struct TestCursor(HCURSOR);

    impl TestCursor {
        fn visible() -> Self {
            let mut mask = AND_MASK;
            mask[0] = 0;
            let cursor = unsafe {
                CreateCursor(
                    std::ptr::null_mut(),
                    0,
                    0,
                    32,
                    32,
                    mask.as_ptr().cast(),
                    XOR_MASK.as_ptr().cast(),
                )
            };
            assert!(!cursor.is_null());
            Self(cursor)
        }
    }

    impl Drop for TestCursor {
        fn drop(&mut self) {
            unsafe { DestroyCursor(self.0) };
        }
    }

    fn hidden(load: impl Fn(u32) -> HCURSOR) -> CursorState {
        CursorState::Hidden {
            handles: CURSOR_IDS.map(|id| load(id) as usize),
            recheck_all: false,
        }
    }

    #[test]
    fn detects_scheme_reload_even_when_handles_are_unchanged() {
        let blank = TestCursor(create_blank_cursor());
        let visible = TestCursor::visible();
        assert_eq!(is_blank_cursor(blank.0), Some(true));
        assert_eq!(is_blank_cursor(visible.0), Some(false));
        let mut state = hidden(|_| visible.0);
        let mut repaired = Vec::new();
        state.repair_hidden(
            std::ptr::null_mut(),
            |_| visible.0,
            |id| {
                repaired.push(id);
                true
            },
        );
        assert_eq!(repaired, CURSOR_IDS);
        state.repair_hidden(blank.0, |_| blank.0, |_| panic!("already blank"));
    }

    #[test]
    fn rechecks_inactive_cursors_after_a_partial_reload() {
        let blank = TestCursor(create_blank_cursor());
        let text = TestCursor::visible();
        let hand = TestCursor::visible();
        let load = |id| match id {
            OCR_IBEAM => text.0,
            OCR_HAND => hand.0,
            _ => blank.0,
        };
        let mut state = hidden(load);
        let mut repaired = Vec::new();
        // 本轮检查手形时，已跳过句柄未变的文本光标。下轮应补查它。
        state.repair_hidden(hand.0, load, |id| {
            repaired.push(id);
            true
        });
        assert_eq!(repaired, [OCR_HAND]);
        state.repair_hidden(
            blank.0,
            |id| if id == OCR_HAND { blank.0 } else { load(id) },
            |id| {
                repaired.push(id);
                true
            },
        );
        assert_eq!(repaired, [OCR_HAND, OCR_IBEAM]);
    }

    #[test]
    fn retries_only_the_failed_cursor_after_it_stops_being_active() {
        let blank = TestCursor(create_blank_cursor());
        let hand = TestCursor::visible();
        let load = |id| if id == OCR_HAND { hand.0 } else { blank.0 };
        let mut state = hidden(load);
        let mut attempts = Vec::new();
        for active in [hand.0, blank.0] {
            state.repair_hidden(active, load, |id| {
                attempts.push(id);
                false
            });
        }
        assert_eq!(attempts, [OCR_HAND, OCR_HAND]);
    }

    #[test]
    fn skips_unreadable_cursors_and_inactive_modes() {
        let null = std::ptr::null_mut();
        let mut state = hidden(|_| null);
        state.repair_hidden(null, |_| null, |_| panic!("unknown cursor"));
        for mut state in [CursorState::Restored, CursorState::StaticFallback] {
            state.repair_hidden(null, |_| panic!("inactive"), |_| panic!("inactive"));
        }
    }
}
