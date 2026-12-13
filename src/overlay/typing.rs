//! 只判断当前是否正在打字，不安装键盘钩子，也不转换或保存输入内容。
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN,
};

#[derive(Default)]
pub(super) struct Typing {
    last_input: Option<u32>,
    pointer: Option<((i32, i32), u64)>,
    hidden: bool,
}

impl Typing {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn update(&mut self, pos: (i32, i32), events: u64) -> bool {
        let mut input = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if unsafe { GetLastInputInfo(&mut input) } == 0 {
            self.reset();
            return false;
        }
        self.sample(pos, events, input.dwTime, typing_key_down)
    }

    fn sample(
        &mut self,
        pos: (i32, i32),
        events: u64,
        input: u32,
        typing: impl FnOnce() -> bool,
    ) -> bool {
        let changed = self.last_input.replace(input) != Some(input);
        // 包括滚轮、点击和同帧内回到原处的移动。钩子失效时仍能通过实际位置唤醒。
        if self.pointer.replace((pos, events)) != Some((pos, events)) {
            self.hidden = false;
        } else if changed && !self.hidden && typing() {
            self.hidden = true;
        }
        self.hidden
    }
}

fn typing_key_down() -> bool {
    is_text_input(|key| unsafe { GetAsyncKeyState(i32::from(key)) < 0 })
}

fn is_text_input(down: impl Fn(u16) -> bool) -> bool {
    if [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(&down)
    {
        return false;
    }
    // 退格、空格、IME、主键盘数字与字母、小键盘、标点。排除功能键和导航键。
    [0x08, 0x20, 0xe2, 0xe5, 0xe7].into_iter().any(&down)
        || (0x30..=0x39).any(&down)
        || (0x41..=0x5a).any(&down)
        || (0x60..=0x6f).any(&down)
        || (0xba..=0xc0).any(&down)
        || (0xdb..=0xdf).any(down)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_activity_wins_and_stationary_frames_do_not_poll_keys() {
        let mut t = Typing::default();
        let p = (10, 8);
        assert!(!t.sample(p, 1, 0, || panic!()));
        assert!(!t.sample(p, 1, 0, || panic!()));
        assert!(t.sample(p, 1, 20, || true));
        assert!(t.sample(p, 1, 21, || false));
        assert!(!t.sample(p, 2, 21, || panic!()));
        assert!(t.sample(p, 2, 22, || true));
        assert!(!t.sample((11, 8), 2, 23, || panic!()));
        t.reset();
        assert!(!t.sample(p, 2, 24, || true));
    }

    #[test]
    fn shortcuts_and_navigation_are_not_text_input() {
        for key in [0x20, 0x41, 0x60, 0xe5, 0xdb] {
            assert!(is_text_input(|k| k == key));
            for modifier in [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN] {
                assert!(!is_text_input(|k| k == key || k == modifier));
            }
        }
        for key in [0x10, 0x1b, 0x25, 0x70] {
            assert!(!is_text_input(|k| k == key));
        }
    }
}
