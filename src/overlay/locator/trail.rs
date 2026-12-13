//! 按移动距离生成烟迹。只保留短暂的屏幕坐标记录，静止时不补点。
use std::collections::VecDeque;
use std::sync::LazyLock;

const LIFETIME: f64 = 0.64;
const STEP: f64 = 4.0;
const LIMIT: usize = 256;
const START_RADIUS: f32 = 11.0;
const GROWTH: f32 = 9.0;
const DRIFT: f32 = 4.0;
const RISE: f32 = 3.0;

struct Puff {
    x: f32,
    y: f32,
    birth: f64,
    angle: f32,
}

#[derive(Default)]
pub(super) struct Trail {
    puffs: VecDeque<Puff>,
    previous: Option<((i32, i32), f64, f64)>,
    until_next: f64,
    angle: f32,
}

impl Trail {
    pub(super) fn is_empty(&self) -> bool {
        self.puffs.is_empty()
    }

    pub(super) fn sample(&mut self, position: (i32, i32), dpi: f64, now: f64) {
        let Some(((x, y), scale, then)) = self.previous.replace((position, dpi, now)) else {
            return;
        };
        let dx = f64::from(position.0) - f64::from(x);
        let dy = f64::from(position.1) - f64::from(y);
        let distance = dx.hypot(dy) / dpi;
        if scale != dpi || !(0.0..=0.12).contains(&(now - then)) || distance > 360.0 {
            self.puffs.clear();
            self.until_next = 0.0;
            return;
        }
        while self
            .puffs
            .front()
            .is_some_and(|p| now - p.birth >= LIFETIME)
        {
            self.puffs.pop_front();
        }
        if distance == 0.0 {
            return;
        }

        // 两次采样之间按等距插值，同时插值出生时间，避免低帧率时出现断带。
        while self.until_next <= distance {
            let t = self.until_next / distance;
            if self.puffs.len() == LIMIT {
                self.puffs.pop_front();
            }
            self.puffs.push_back(Puff {
                x: (f64::from(x) + dx * t) as f32,
                y: (f64::from(y) + dy * t) as f32,
                birth: then + (now - then) * t,
                angle: self.angle,
            });
            self.angle = (self.angle + 2.4) % std::f32::consts::TAU;
            self.until_next += STEP;
        }
        self.until_next -= distance;
    }

    /// 包含膨胀与漂移余量的屏幕像素范围，右、下边界不计入画布。
    pub(super) fn bounds(&self, dpi: f64) -> Option<(i32, i32, i32, i32)> {
        let first = self.puffs.front()?;
        let (mut l, mut t, mut r, mut b) = (first.x, first.y, first.x, first.y);
        for p in &self.puffs {
            l = l.min(p.x);
            t = t.min(p.y);
            r = r.max(p.x);
            b = b.max(p.y);
        }
        let pad = (START_RADIUS + GROWTH + DRIFT + RISE) * dpi as f32;
        Some((
            (l - pad).floor() as i32,
            (t - pad).floor() as i32,
            (r + pad).ceil() as i32,
            (b + pad).ceil() as i32,
        ))
    }

    pub(super) fn draw(
        &self,
        pixels: &mut [u32],
        (w, h): (i32, i32),
        origin: (i32, i32),
        dpi: f64,
        now: f64,
    ) {
        let scale = dpi as f32;
        let palette = &*SMOKE;
        for puff in self.puffs.iter().rev() {
            let age = ((now - puff.birth) / LIFETIME).clamp(0.0, 1.0) as f32;
            let strength = 244.0 * (1.0 - age) * (1.0 - age * 0.35);
            if strength < 1.0 {
                continue;
            }
            let (sin, cos) = (puff.angle + age * 0.85).sin_cos();
            let drift = age * scale;
            let cx = puff.x - origin.0 as f32 + cos * DRIFT * drift;
            let cy = puff.y - origin.1 as f32 + (sin * DRIFT - RISE) * drift;
            let radius = (START_RADIUS + GROWTH * age) * scale;
            let left = ((cx - radius).floor() as i32).max(0);
            let right = ((cx + radius).ceil() as i32).min(w);
            if left >= right {
                continue;
            }
            let top = ((cy - radius).floor() as i32).max(0);
            let bottom = ((cy + radius).ceil() as i32).min(h);
            let inv = radius.recip();
            let dx = (left as f32 + 0.5 - cx) * inv;
            let step = cos * inv;
            // 旋转椭圆的浓度是横坐标的二次函数。按行求初值和差分，内层只需两次加法推进。
            let second = -2.0 * (inv * inv + 0.32 * step * step);
            for y in top..bottom {
                let row = y as usize * w as usize;
                let dy = (y as f32 + 0.5 - cy) * inv;
                let axis = dx * cos + dy * sin;
                let mut weight = 1.0 - dx * dx - dy * dy - 0.32 * axis * axis;
                let mut delta = 0.5 * second - 2.0 * (dx * inv + 0.32 * axis * step);
                for pixel in &mut pixels[row + left as usize..row + right as usize] {
                    if weight > 0.0 {
                        // 取最浓的烟雾，避免快速反复扫过时累积成不透明白块。
                        let alpha = (strength * weight * weight) as u8;
                        if u32::from(alpha) > *pixel >> 24 {
                            *pixel = palette[alpha as usize];
                        }
                    }
                    weight += delta;
                    delta += second;
                }
            }
        }
    }
}

// 预乘 ARGB。高浓度呈白色亮心，周围逐渐转粉紫，暗色外沿在浅色桌面仍可辨认。
static SMOKE: LazyLock<[u32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let a = i as u32;
        let (lo, hi, start, end) = match a {
            0..=60 => (0, 60, [43, 30, 71], [82, 52, 145]),
            61..=136 => (60, 136, [82, 52, 145], [178, 132, 255]),
            137..=192 => (136, 192, [178, 132, 255], [255, 181, 222]),
            _ => (192, 255, [255, 181, 222], [255, 255, 255]),
        };
        let channel = |n: usize| {
            let value = (start[n] * (hi - a) + end[n] * (a - lo)) / (hi - lo);
            (value * a + 127) / 255
        };
        a << 24 | channel(0) << 16 | channel(1) << 8 | channel(2)
    })
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_follows_logical_distance_and_stationary_trails_disappear() {
        let mut trail = Trail::default();
        trail.sample((0, 0), 2.0, 0.0);
        trail.sample((10, 0), 2.0, 0.01);
        trail.sample((42, 0), 2.0, 0.04);
        assert_eq!(
            trail.puffs.iter().map(|p| p.x).collect::<Vec<_>>(),
            [0., 8., 16., 24., 32., 40.]
        );
        for i in 1..=8 {
            trail.sample((42, 0), 2.0, 0.04 + i as f64 * 0.1);
        }
        assert!(trail.bounds(2.0).is_none());
    }

    #[test]
    fn samples_are_bounded_and_do_not_connect_across_discontinuities() {
        let mut trail = Trail::default();
        for i in 0..20 {
            trail.sample((i * 120, 0), 1.0, i as f64 * 0.01);
        }
        assert_eq!(trail.puffs.len(), LIMIT);
        trail.sample((-800, 20), 1.0, 0.2);
        assert!(trail.puffs.is_empty());
        trail.sample((-820, 20), 1.0, 0.21);
        trail.sample((-830, 20), 1.5, 0.22);
        assert!(trail.puffs.is_empty());
    }

    #[test]
    fn cropped_smoke_is_premultiplied_and_fades() {
        let mut trail = Trail::default();
        trail.sample((-100, -8), 1.0, 0.0);
        trail.sample((0, -8), 1.0, 0.06);
        let mut pixels = [0; 48 * 24];
        let mut peak = |now| {
            pixels.fill(0);
            trail.draw(&mut pixels, (48, 24), (-80, -20), 1.0, now);
            for p in pixels {
                let [a, r, g, b] = p.to_be_bytes();
                assert!(r.max(g).max(b) <= a);
            }
            pixels.iter().max().unwrap() >> 24
        };
        let fresh = peak(0.06);
        let fading = peak(0.42);
        assert!(fresh > 200 && fresh > fading && fading > 0);
        assert_eq!(peak(0.71), 0);
    }
}
