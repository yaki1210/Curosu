//! 光标热点后的细光带。按路径长度和时间双重衰减，停下后不补点。
use super::layer::Layer;
use crate::overlay::surface::premultiply;
use crate::settings::{
    Settings, DEFAULT_TRAIL_LENGTH, MAX_TRAIL_LENGTH, MAX_TRAIL_WIDTH, MIN_TRAIL_LENGTH,
    MIN_TRAIL_WIDTH,
};
use std::collections::VecDeque;
use std::sync::LazyLock;
use windows_sys::Win32::Foundation::HWND;

const DEFAULT_LIFETIME: f64 = 0.14;
const MAX_SAMPLE_GAP: f64 = 0.14;

#[derive(Clone, Copy)]
struct Style {
    length: usize,
    radius: f32,
    lifetime: f64,
}

impl Style {
    fn new(length: f64, width: f64) -> Self {
        let length = length.clamp(MIN_TRAIL_LENGTH, MAX_TRAIL_LENGTH).round();
        Self {
            length: length as usize,
            radius: width.clamp(MIN_TRAIL_WIDTH, MAX_TRAIL_WIDTH) as f32 * 0.5,
            // 路径上限和淡出时间一起变化，慢速移动时也能分辨长短。
            // 最短保留 60ms，避免低功耗模式下短拖尾在相邻帧间断开。
            lifetime: (DEFAULT_LIFETIME * (length / DEFAULT_TRAIL_LENGTH)).max(0.06),
        }
    }
}

struct Sample {
    x: f32,
    y: f32,
    born: f64,
}

#[derive(Default)]
pub(super) struct Trail {
    layer: Layer,
    points: VecDeque<Sample>,
    previous: Option<((i32, i32), f64, f64)>,
    remainder: f64,
}

impl Trail {
    fn sample(&mut self, pos: (i32, i32), now: f64, dpi: f64, style: Style) {
        let Some(((x, y), then, scale)) = self.previous.replace((pos, now, dpi)) else {
            return;
        };
        let dx = f64::from(pos.0) - f64::from(x);
        let dy = f64::from(pos.1) - f64::from(y);
        let distance = dx.hypot(dy) / dpi;
        if scale != dpi || !(0.0..MAX_SAMPLE_GAP).contains(&(now - then)) || distance > 360.0 {
            self.points.clear();
            self.remainder = 0.0;
            return;
        }
        // 相邻样本相隔一个逻辑像素。沿每帧移动的线段插值，限帧时仍连贯。
        while distance > 0.0 && self.remainder <= distance {
            let t = self.remainder / distance;
            if self.points.len() >= style.length {
                self.points.pop_front();
            }
            self.points.push_back(Sample {
                x: (f64::from(x) + dx * t) as f32,
                y: (f64::from(y) + dy * t) as f32,
                born: then + (now - then) * t,
            });
            self.remainder += 1.0;
        }
        self.remainder -= distance;
        // 拖动滑块缩短轨迹时，即使鼠标此刻停住也要立即裁掉旧的尾部。
        while self.points.len() > style.length
            || self
                .points
                .front()
                .is_some_and(|p| now - p.born >= style.lifetime)
        {
            self.points.pop_front();
        }
    }

    fn bounds(&self, scale: f32, radius: f32) -> Option<((i32, i32), (i32, i32))> {
        let p = self.points.front()?;
        let (mut l, mut t, mut r, mut b) = (p.x, p.y, p.x, p.y);
        for p in &self.points {
            l = l.min(p.x);
            t = t.min(p.y);
            r = r.max(p.x);
            b = b.max(p.y);
        }
        let pad = radius * scale + 1.0;
        let block = |len: f32| ((len + 2.0 * pad) / 64.0).ceil() as i32 * 64;
        let origin = ((l - pad).floor() as i32, (t - pad).floor() as i32);
        Some((origin, (block(r - l), block(b - t))))
    }

    pub(super) fn update(
        &mut self,
        cursor: HWND,
        pos: (i32, i32),
        now: f64,
        dpi: f64,
        settings: &Settings,
    ) {
        let style = Style::new(settings.trail_length, settings.trail_width);
        self.sample(pos, now, dpi, style);
        let scale = dpi as f32;
        let Some((origin, size)) = self.bounds(scale, style.radius) else {
            self.layer.hide();
            return;
        };
        let points = &self.points;
        self.layer.present(cursor, origin, size, |surface| {
            let pixels = surface.pixels();
            // 细光带隔点绘制会变成虚线。
            let step = if settings.low_power && style.radius >= 4.0 {
                2
            } else {
                1
            };
            for (index, p) in points.iter().rev().enumerate().step_by(step) {
                let age = ((now - p.born) / style.lifetime) as f32;
                let fade = 1.0 - age.max(index as f32 / style.length as f32);
                let x = p.x - origin.0 as f32;
                let y = p.y - origin.1 as f32;
                let radius = scale * (1.0 + (style.radius - 1.0) * fade);
                dab(pixels, size, (x, y), radius, fade);
            }
        });
    }
}

// 越靠近光带中心颜色越亮。自交时只保留较亮的样本，避免堆成不透明色块。
static GLOW: LazyLock<[u32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let a = i as u32;
        let (r, g, b) = ((100 + a).min(255), 46 + a * a / 320, (224 + a / 3).min(255));
        premultiply(r << 16 | g << 8 | b, a)
    })
});

fn dab(buf: &mut [u32], (w, h): (i32, i32), (x, y): (f32, f32), radius: f32, fade: f32) {
    let palette = &*GLOW;
    let left = (x - radius).floor().max(0.0) as i32;
    let right = ((x + radius).ceil() as i32).min(w);
    let inverse = 1.0 / (radius * radius);
    for row in (y - radius).floor().max(0.0) as i32..((y + radius).ceil() as i32).min(h) {
        let base = 1.0 - (row as f32 + 0.5 - y).powi(2) * inverse;
        for col in left..right {
            let t = base - (col as f32 + 0.5 - x).powi(2) * inverse;
            if t > 0.0 {
                let a = (255.0 * fade * t * t * t) as u32;
                let pixel = &mut buf[(row * w + col) as usize];
                if a > *pixel >> 24 {
                    *pixel = palette[a as usize];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_bounded_trail_fades_and_never_bridges_warps_or_scale_changes() {
        let settings = Settings::default();
        let style = Style::new(settings.trail_length, settings.trail_width);
        assert_eq!(
            (style.length, style.radius, style.lifetime),
            (180, 7.0, 0.14)
        );
        let mut trail = Trail::default();
        trail.sample((-1000, -120), 1.0, 1.5, style);
        trail.sample((-490, -120), 1.04, 1.5, style);
        assert_eq!(trail.points.len(), style.length);
        let ((x, y), (w, h)) = trail.bounds(1.5, style.radius).unwrap();
        assert!(x < -490 && y < -120 && w <= 320 && h <= 64);
        assert!(trail
            .points
            .iter()
            .all(|p| p.x >= x as f32 && p.x < (x + w) as f32));
        trail.sample((-490, -120), 1.165, 1.5, style);
        assert!(trail.points.len() < style.length);
        trail.sample((-490, -120), 1.2, 1.5, style);
        assert!(trail.points.is_empty());
        trail.sample((90, -120), 1.21, 1.5, style);
        assert!(trail.points.is_empty());
        trail.sample((85, -120), 1.22, 1.5, style);
        assert!(!trail.points.is_empty());
        trail.sample((82, -120), 1.23, 1.0, style);
        assert!(trail.points.is_empty());
    }

    #[test]
    fn changing_length_and_width_resizes_live_trail_in_logical_pixels() {
        let mut trail = Trail::default();
        let long = Style::new(500., 32.);
        let short = Style::new(40., 4.);
        let dpi = 2.;
        for i in 0..=6 {
            trail.sample((i * 200, 80), i as f64 * 0.03, dpi, long);
        }
        assert_eq!(trail.points.len(), 500);
        let ((x, y), (w, h)) = trail.bounds(dpi as f32, long.radius).unwrap();
        for p in &trail.points {
            assert!(p.x - 32. >= x as f32 && p.x + 32. < (x + w) as f32);
            assert!(p.y - 32. >= y as f32 && p.y + 32. < (y + h) as f32);
        }
        trail.sample((1200, 80), 0.19, dpi, short);
        assert_eq!(trail.points.len(), 40);
        assert_eq!(trail.points.front().unwrap().x, 1122.);
        assert_eq!(short.radius, 2.);
        let (_, (_, height)) = trail.bounds(dpi as f32, short.radius).unwrap();
        assert_eq!(height, 64);
        trail.sample((1200, 80), 0.26, dpi, short);
        assert!(trail.points.is_empty());
    }

    #[test]
    fn overlapping_points_do_not_accumulate_or_leak_premultiplied_alpha() {
        let mut buf = [0; 256];
        dab(&mut buf, (16, 16), (8.0, 8.0), 7.0, 1.0);
        let first = buf;
        dab(&mut buf, (16, 16), (8.0, 8.0), 7.0, 0.5);
        assert_eq!(first, buf);
        assert!(buf[136] >> 24 > 200);
        assert!(buf[0] == 0);
        assert!(buf.iter().all(|pixel| {
            let [a, r, g, b] = pixel.to_be_bytes();
            a >= r.max(g).max(b)
        }));
    }
}
