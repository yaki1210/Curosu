//! 软件绘制不能阻塞处理鼠标钩子的消息线程。仅像素缓冲区在线程之间传递，
//! HWND、GDI 画布和音效始终由窗口线程管理。
use super::scene::{Scene, REVEAL_MS};
use super::Medal;
use crate::overlay::surface::Surface;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use windows_sys::Win32::Graphics::Gdi::HDC;

pub(super) struct Frames {
    surface: Surface,
    request: Sender<(f32, Vec<u32>)>,
    ready: Receiver<Vec<u32>>,
    spare: Option<Vec<u32>>,
    last_draw: Option<f32>,
    reduce_motion: bool,
}

impl Frames {
    pub(super) unsafe fn new(w: i32, h: i32, medal: Medal, reduce_motion: bool) -> Option<Self> {
        let surface = Surface::new(w, h)?;
        let mut scene = Scene::new(w, h, medal)?;
        let (request, work) = channel::<(f32, Vec<u32>)>();
        let (done, ready) = channel();
        // 只流转一个缓冲区，慢帧不会排队。关闭时丢弃通道即可，不等待绘制线程。
        std::thread::Builder::new()
            .name("curosu-medal".into())
            .spawn(move || {
                for (age, mut pixels) in work {
                    pixels.resize(w as usize * h as usize, 0);
                    scene.draw(&mut pixels, age, reduce_motion);
                    if done.send(pixels).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            surface,
            request,
            ready,
            spare: Some(Vec::new()),
            last_draw: None,
            reduce_motion,
        })
    }

    pub(super) fn dc(&self) -> HDC {
        self.surface.dc
    }

    /// 收取上一帧后根据当前时间请求下一帧，断开时由调用者关闭窗口。
    pub(super) fn poll(&mut self, age: f32) -> Option<bool> {
        let changed = match self.ready.try_recv() {
            Ok(pixels) => {
                self.surface.pixels().copy_from_slice(&pixels);
                self.spare = Some(pixels);
                true
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => return None,
        };
        // 文字稳定后只有背景缓慢转动。系统关闭动画时仅绘制一次。
        if self.last_draw.is_none_or(|last| {
            !self.reduce_motion && (last < REVEAL_MS || age - last >= 1000.0 / 30.0)
        }) {
            if let Some(buffer) = self.spare.take() {
                self.request.send((age, buffer)).ok()?;
                self.last_draw = Some(age);
            }
        }
        Some(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn reduced_motion_produces_one_complete_frame_without_requeueing() {
        let mut frames = unsafe { Frames::new(400, 300, Medal::Wysi, true) }.unwrap();
        assert_eq!(frames.poll(0.0), Some(false));
        let start = Instant::now();
        while !frames.poll(100.0).unwrap() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(frames.surface.pixels().iter().any(|p| p >> 24 == 255));
        assert_eq!(frames.poll(3000.0), Some(false));
        assert!(frames.spare.is_some());
    }
}
