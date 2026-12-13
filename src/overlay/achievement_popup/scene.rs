use crate::overlay::achievement::Medal;
use crate::overlay::render::{decode_png, Texture};
use crate::overlay::surface::{alpha_byte, over, premultiply, Surface};
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    AddFontMemResourceEx, CreateFontW, DeleteObject, DrawTextW, GdiFlush, SelectObject, SetBkMode,
    SetTextColor, ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DT_CALCRECT, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, OUT_DEFAULT_PRECIS,
    TRANSPARENT,
};

mod light;

// osu!lazer 的 MedalAnimation 和 DrawableMedal 分阶段揭晓奖章。
// 桌面版压缩等待时间，把圆盘、图标、名称分别对齐音效的三次重音。
const ICON_MS: f32 = 700.0;
const UNLOCKED_MS: f32 = 1150.0;
const INFO_MS: f32 = 1600.0;
pub(super) const REVEAL_MS: f32 = INFO_MS + 500.0;
const WHITE: u32 = 0xffffff;
const BLUE: u32 = 0x66ccff;

// GDI 的内存字体只在当前进程内可见，进程退出时自动释放。
fn font_face(text: &str) -> *const u16 {
    static TORUS: OnceLock<bool> = OnceLock::new();
    if text.is_ascii()
        && *TORUS.get_or_init(|| {
            let bytes = include_bytes!("../../../assets/Torus-Regular.otf");
            let mut count = 0;
            unsafe {
                !AddFontMemResourceEx(
                    bytes.as_ptr().cast(),
                    bytes.len() as u32,
                    std::ptr::null(),
                    &raw mut count,
                )
                .is_null()
                    && count != 0
            }
        })
    {
        windows_sys::w!("Torus")
    } else {
        windows_sys::w!("Microsoft YaHei UI")
    }
}

struct Label {
    mask: Vec<u8>,
    w: i32,
    h: i32,
    color: u32,
}

impl Label {
    unsafe fn new(text: &str, w: i32, size: i32, weight: i32, color: u32) -> Option<Self> {
        let h = (size * 3 / 2).max(1);
        let mut surface = Surface::new(w, h)?;
        surface.pixels().fill(0);
        let dc = surface.dc;
        let face = font_face(text);
        let text: Vec<u16> = text.encode_utf16().collect();
        // 依据实际字体测量长标题。缩小字号时保留原行高，让短标题和长标题居中对齐。
        let mut size = size.max(1);
        let available = (w - 4).max(1);
        let (font, previous) = loop {
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                OUT_DEFAULT_PRECIS.into(),
                CLIP_DEFAULT_PRECIS.into(),
                ANTIALIASED_QUALITY.into(),
                DEFAULT_PITCH.into(),
                face,
            );
            if font.is_null() {
                return None;
            }
            let previous = SelectObject(dc, font);
            let mut bounds: RECT = std::mem::zeroed();
            DrawTextW(
                dc,
                text.as_ptr(),
                text.len() as i32,
                &mut bounds,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            if bounds.right <= available || size == 1 {
                break (font, previous);
            }
            SelectObject(dc, previous);
            DeleteObject(font);
            size = (size * available / bounds.right).max(1);
        };
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00ffffff);
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut rect,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        GdiFlush();
        SelectObject(dc, previous);
        DeleteObject(font);
        let mask = surface.pixels().iter().map(|p| (p >> 8) as u8).collect();
        Some(Self { mask, w, h, color })
    }

    fn draw(&self, raster: &mut Raster, x: i32, y: i32, opacity: f32) {
        let (left, top) = (x - self.w / 2, y - self.h / 2);
        if opacity <= 0.0
            || left < 0
            || top < 0
            || left + self.w > raster.w
            || top + self.h > raster.h
        {
            return;
        }
        for row in 0..self.h {
            let start = (top + row) as usize * raster.w as usize + left as usize;
            let source = row as usize * self.w as usize;
            for (pixel, &mask) in raster.buf[start..start + self.w as usize]
                .iter_mut()
                .zip(&self.mask[source..source + self.w as usize])
            {
                if mask != 0 {
                    over(pixel, self.color, f32::from(mask) * opacity / 255.0);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Reveal {
    disc: f32,
    scale: f32,
    beams: f32,
    medal: f32,
    pop: f32,
    medal_rise: f32,
    heading: f32,
    name: f32,
    detail: f32,
    elapsed: f32,
}

impl Reveal {
    fn at(ms: f32, reduce_motion: bool) -> Self {
        let elapsed = if reduce_motion { REVEAL_MS } else { ms };
        let phase = |delay: f32, duration: f32| ((elapsed - delay) / duration).clamp(0.0, 1.0);
        let first = ease(phase(UNLOCKED_MS, 450.0));
        let second = ease(phase(INFO_MS, 450.0));
        Self {
            disc: phase(150.0, 250.0),
            scale: 0.8 + 0.2 * elastic(phase(150.0, 500.0)),
            beams: phase(ICON_MS, 450.0),
            medal: phase(ICON_MS, 200.0),
            pop: elastic(phase(ICON_MS, 450.0)),
            medal_rise: first + second,
            heading: phase(UNLOCKED_MS, 250.0),
            name: phase(INFO_MS, 250.0),
            detail: phase(INFO_MS, 500.0),
            elapsed,
        }
    }
}

// OutElastic 与光标回弹同源，圆盘和奖章使用完整频率。
fn elastic(t: f32) -> f32 {
    if t >= 1.0 {
        return 1.0;
    }
    1.0 - (-10.0 * t).exp2() * (std::f32::consts::TAU * t / 0.3).cos()
}

// Native approximation of cubic-bezier(0.23, 1, 0.32, 1).
pub(super) fn ease(progress: f32) -> f32 {
    if progress <= 0.0 {
        return 0.0;
    }
    if progress >= 1.0 {
        return 1.0;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..13 {
        let t = (low + high) * 0.5;
        let u = 1.0 - t;
        let x = 3.0 * u * u * t * 0.23 + 3.0 * u * t * t * 0.32 + t * t * t;
        if x < progress {
            low = t;
        } else {
            high = t;
        }
    }
    1.0 - (1.0_f32 - (low + high) * 0.5).powi(3)
}

pub(super) struct Scene {
    w: i32,
    h: i32,
    light_buffer: Vec<u32>,
    medal: Texture,
    radius: f32,
    heading: Label,
    name: Label,
    detail: Label,
}

impl Scene {
    pub(super) unsafe fn new(w: i32, h: i32, medal: Medal) -> Option<Self> {
        let radius = 200.0 * (h as f32 / 768.0).min(w as f32 / 1024.0);
        let label = |text: &str, width: f32, ratio: f32, weight, color| {
            Label::new(
                text,
                (radius * width).round() as i32,
                (radius * ratio).round() as i32,
                weight,
                color,
            )
        };
        Some(Self {
            w,
            h,
            light_buffer: Vec::new(),
            medal: decode_png(medal.png())?,
            radius,
            heading: label("MEDAL UNLOCKED", 1.65, 0.108, 300, WHITE)?,
            name: label(medal.name(), 1.56, 0.107, 700, WHITE)?,
            detail: label(medal.detail(), 1.43, 0.083, 400, 0x99eeff)?,
        })
    }

    pub(super) fn draw(&mut self, pixels: &mut [u32], age: f32, reduce_motion: bool) {
        let frame = Reveal::at(age, reduce_motion);
        let (w, h) = (self.w, self.h);
        let mut raster = Raster { buf: pixels, w, h };
        // 原版的底层是 60/255 黑色。淡入时只给一层短促的亮色，不产生全屏白闪。
        let flash = 1.0 - (frame.elapsed / 400.0).clamp(0.0, 1.0);
        let background = premultiply(tint(0, WHITE, flash * flash), 60);
        let (x, y) = (w / 2, h / 2);
        let r = self.radius * frame.scale;
        if self.radius >= 320.0 && frame.disc > 0.0 {
            let (sw, sh) = ((w + 1) / 2, (h + 1) / 2);
            self.light_buffer.resize(sw as usize * sh as usize, 0);
            self.light_buffer.fill(background);
            let mut lights = Raster {
                buf: &mut self.light_buffer,
                w: sw,
                h: sh,
            };
            lights.backdrop(sw / 2, sh / 2, r * 0.5, frame);
            raster.expand_background(&self.light_buffer);
        } else {
            raster.buf.fill(background);
            if frame.disc > 0.0 {
                raster.backdrop(x, y, r, frame);
            }
        }
        if frame.medal == 0.0 {
            return;
        }
        // 图标先居中弹出，再缩至 76% 和 60%，分两次给标题和说明让出位置。
        let first = frame.medal_rise.min(1.0);
        let second = frame.medal_rise - first;
        let scale = 1.0 - 0.24 * first - 0.16 * second;
        let medal_y = y - (r * 0.15 * frame.medal_rise).round() as i32;
        let size = r * 0.86 * scale * frame.pop;
        raster.halo(x, medal_y, size, frame.medal);
        raster.medal(&self.medal, x, medal_y, size, frame.medal);

        let baseline = |offset: f32| medal_y + (r * offset * scale).round() as i32;
        self.heading
            .draw(&mut raster, x, baseline(0.64), frame.heading);
        self.name.draw(&mut raster, x, baseline(0.93), frame.name);
        self.detail
            .draw(&mut raster, x, baseline(1.17), frame.detail);
    }
}

struct Raster<'a> {
    buf: &'a mut [u32],
    w: i32,
    h: i32,
}

impl Raster<'_> {
    fn area(&mut self, rect: (i32, i32, i32, i32), mut paint: impl FnMut(i32, i32, &mut u32)) {
        let (left, top, right, bottom) = rect;
        let left = left.clamp(0, self.w) as usize;
        let right = right.clamp(0, self.w) as usize;
        if left >= right {
            return;
        }
        for y in top.max(0)..bottom.min(self.h) {
            let offset = y as usize * self.w as usize;
            let pixels = &mut self.buf[offset + left..offset + right];
            for (x, pixel) in (left..right).zip(pixels) {
                paint(x as i32, y, pixel);
            }
        }
    }

    fn medal(&mut self, medal: &Texture, x: i32, y: i32, size: f32, opacity: f32) {
        let longest = medal.w.max(medal.h) as f32;
        let w = (medal.w as f32 / longest * size).round().max(1.0) as i32;
        let h = (medal.h as f32 / longest * size).round().max(1.0) as i32;
        let (left, top) = (x - w / 2, y - h / 2);
        let sample_x = medal.w as f32 / w as f32;
        let sample_y = medal.h as f32 / h as f32;
        self.area((left, top, left + w, top + h), |px, py, pixel| {
            let fx = (((px - left) as f32 + 0.5) * sample_x - 0.5).clamp(0.0, (medal.w - 1) as f32);
            let fy = (((py - top) as f32 + 0.5) * sample_y - 0.5).clamp(0.0, (medal.h - 1) as f32);
            let (r, g, b, a) = medal.sample(fx, fy);
            let rgb = (alpha_byte(r) << 16) | (alpha_byte(g) << 8) | alpha_byte(b);
            over(pixel, rgb, opacity * a);
        });
    }
}

fn tint(from: u32, to: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let a = ((from >> shift) & 255) as f32;
        let b = ((to >> shift) & 255) as f32;
        (((a + (b - a) * amount).round()) as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::{premultiply, Medal, Reveal, Scene, REVEAL_MS};

    #[test]
    fn all_medals_render_with_transparency_and_unclipped_labels() {
        for medal in Medal::ALL {
            let mut scene = unsafe { Scene::new(800, 450, medal) }
                .unwrap_or_else(|| panic!("could not render {}", medal.name()));
            let texture = &scene.medal;
            assert_eq!((texture.w, texture.h), (222, medal.png_height()));
            let (pixels, remainder) = texture.data.as_chunks::<4>();
            assert!(remainder.is_empty());
            assert!(pixels.iter().any(|pixel| pixel[3] == 0));
            assert!(pixels.iter().any(|pixel| pixel[3] == 255));
            for label in [&scene.heading, &scene.name, &scene.detail] {
                assert!(
                    label.mask.iter().any(|&alpha| alpha > 0),
                    "{}",
                    medal.name()
                );
                assert!(
                    label
                        .mask
                        .chunks_exact(label.w as usize)
                        .all(|row| row[0] == 0 && row[row.len() - 1] == 0),
                    "{}",
                    medal.name()
                );
            }
            let mut pixels = vec![0; 800 * 450];
            scene.draw(&mut pixels, REVEAL_MS, false);
            assert!(pixels.iter().any(|pixel| (pixel >> 24) == 255));
        }
    }

    #[test]
    fn reveal_stages_disc_then_medal_then_text() {
        let disc = Reveal::at(400.0, false);
        assert!(disc.disc > 0.0 && disc.medal == 0.0);
        let badge = Reveal::at(1000.0, false);
        assert!(badge.beams > 0.0 && badge.medal == 1.0 && badge.heading == 0.0);
        let heading = Reveal::at(1500.0, false);
        assert!(heading.medal_rise > 0.0 && heading.heading > 0.0 && heading.name == 0.0);
        let full = Reveal::at(REVEAL_MS, false);
        assert_eq!(full.medal_rise, 2.0);
        assert_eq!((full.heading, full.name, full.detail), (1.0, 1.0, 1.0));
        let reduced = Reveal::at(0.0, true);
        assert_eq!(reduced.detail, full.detail);
    }

    #[test]
    fn motion_keeps_playing_behind_readable_text_unless_reduced() {
        let mut scene = unsafe { Scene::new(450, 800, Medal::Rhythm) }.unwrap();
        let mut pixels = vec![0; 450 * 800];
        scene.draw(&mut pixels, 0.0, true);
        let still = pixels.clone();
        scene.draw(&mut pixels, REVEAL_MS + 500.0, true);
        assert_eq!(pixels, still);
        scene.draw(&mut pixels, REVEAL_MS + 500.0, false);
        assert!(pixels != still);
    }

    #[test]
    fn renders_a_monitor_wide_scrim_with_light_reaching_toward_the_edges() {
        let mut scene = unsafe { Scene::new(800, 450, Medal::HamsterWheel) }.unwrap();
        let mut pixels = vec![0; 800 * 450];
        scene.draw(&mut pixels, REVEAL_MS, false);
        let corner = pixels[0];
        assert_eq!(corner, 60 << 24);
        assert!((pixels[225 * 800 + 30] >> 24) > (corner >> 24));
        assert!((pixels[225 * 800 + 400] >> 24) >= 250);
        assert_eq!(premultiply(0, 255), 0xff000000);
    }
}
