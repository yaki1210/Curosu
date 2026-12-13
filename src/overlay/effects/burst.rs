//! 点击时固定在按下点播放。粒子用初始相位和实际时间求位置，帧率不会改变飞行距离。
use super::layer::Layer;
use crate::overlay::surface::{alpha_byte, over};
use crate::settings::ClickEffect;
use std::f32::consts::TAU;
use std::sync::LazyLock;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform,
};
use windows_sys::Win32::Foundation::HWND;

mod holiday;
pub(super) use holiday::Holiday;

const PINK: u32 = 0xff66aa;
const WHITE: u32 = 0xffffff;
const INK: u32 = 0x311c52;
const RIPPLE_S: f64 = 0.34;
const PARTICLE_S: f64 = 0.44;
const HOLIDAY_S: f64 = 0.62;

pub(super) struct Burst {
    layer: Layer,
    center: (i32, i32),
    dpi: f32,
    born: f64,
    click: ClickEffect,
    holiday: Option<Holiday>,
}

impl Burst {
    pub(super) fn new(
        center: (i32, i32),
        dpi: f64,
        born: f64,
        click: ClickEffect,
        holiday: Option<Holiday>,
    ) -> Self {
        Self {
            layer: Layer::default(),
            center,
            dpi: dpi as f32,
            born,
            click,
            holiday,
        }
    }

    pub(super) fn active(&self, now: f64, click: ClickEffect, seasonal: bool) -> bool {
        let duration = if self.holiday.is_some() {
            HOLIDAY_S
        } else if click == ClickEffect::Ripple {
            RIPPLE_S
        } else {
            PARTICLE_S
        };
        self.click == click
            && (self.holiday.is_none() || seasonal)
            && (0.0..duration).contains(&(now - self.born))
    }

    pub(super) fn present(&mut self, cursor: HWND, now: f64, low_power: bool) {
        let (x, y) = self.center;
        let radius = (68.0 * self.dpi).ceil() as i32;
        let origin = (x - radius, y - radius);
        let size = (radius * 2, radius * 2);
        self.layer.present(cursor, origin, size, |surface| {
            let mut canvas = Canvas {
                target: surface.pixmap(),
                scale: self.dpi,
                center: radius as f32,
            };
            canvas.draw(
                self.click,
                self.holiday,
                now - self.born,
                self.born.fract() as f32 * TAU,
                low_power,
            );
        });
    }
}

struct Canvas<'a> {
    target: PixmapMut<'a>,
    scale: f32,
    center: f32,
}

impl<'a> Canvas<'a> {
    fn draw(
        &mut self,
        click: ClickEffect,
        holiday: Option<Holiday>,
        t: f64,
        phase: f32,
        low_power: bool,
    ) {
        if matches!(click, ClickEffect::Ripple | ClickEffect::Both) && t < RIPPLE_S {
            self.ripple((t / RIPPLE_S) as f32);
        }
        if matches!(click, ClickEffect::Particles | ClickEffect::Both) && t < PARTICLE_S {
            self.particles((t / PARTICLE_S) as f32, phase, low_power);
        }
        if let Some(holiday) = holiday {
            self.celebrate(holiday, (t / HOLIDAY_S) as f32, phase, low_power);
        }
    }

    fn stamp(&mut self, x: f32, y: f32, angle: f32, size: f32, alpha: f32) -> Stamp<'_, 'a> {
        let (s, c) = angle.sin_cos();
        let (a, b) = (c * size * self.scale, s * size * self.scale);
        let transform = Transform::from_row(
            a,
            b,
            -b,
            a,
            self.center + x * self.scale,
            self.center + y * self.scale,
        );
        Stamp {
            target: &mut self.target,
            transform,
            alpha,
        }
    }

    fn ripple(&mut self, t: f32) {
        let k = 1.0 - t;
        let radius = (7.0 + 36.0 * (1.0 - k * k * k)) * self.scale;
        let rim = (1.0 + 2.5 * k) * self.scale + 0.5;
        let pink = (0.5 + 2.0 * k) * self.scale + 0.5;
        let core = (0.3 + 0.75 * k) * self.scale + 0.5;
        // 只扫描圆环的一个象限，镜像到其余三个。直接写入预乘 BGRA。
        let stride = self.target.width() as usize;
        let center = self.center as usize;
        let buf = self.target.data_mut();
        for y in 0..(radius + rim).ceil() as usize {
            let dy2 = (y as f32 + 0.5).powi(2);
            let left = ((radius - rim).powi(2) - dy2).max(0.0).sqrt() as usize;
            let right = ((radius + rim).powi(2) - dy2).max(0.0).sqrt().ceil() as usize;
            for x in left..right {
                let d = (((x as f32 + 0.5).powi(2) + dy2).sqrt() - radius).abs();
                let mut pixel = 0;
                over(&mut pixel, INK, (rim - d).clamp(0.0, 1.0) * k * 0.38);
                over(&mut pixel, PINK, (pink - d).clamp(0.0, 1.0) * k);
                over(&mut pixel, WHITE, (core - d).clamp(0.0, 1.0) * k);
                for row in [center - y - 1, center + y] {
                    for column in [center - x - 1, center + x] {
                        let start = (row * stride + column) * 4;
                        buf[start..start + 4].copy_from_slice(&pixel.to_le_bytes());
                    }
                }
            }
        }
    }

    fn particles(&mut self, t: f32, phase: f32, low_power: bool) {
        static SHARD: LazyLock<Path> =
            LazyLock::new(|| polygon(&[(5.0, 0.0), (-4.0, 2.2), (-2.2, -2.6)]));
        static DOT: LazyLock<Path> =
            LazyLock::new(|| PathBuilder::from_circle(0.0, 0.0, 1.7).unwrap());
        let count = if low_power { 6 } else { 12 };
        for i in 0..count {
            let angle = phase + TAU * i as f32 / count as f32;
            let variation = (phase + 4.2 * i as f32).sin();
            let reach = 6.0 + (33.0 + 10.0 * variation) * (1.0 - (1.0 - t).powi(3));
            let (sin, cos) = (angle + variation * 0.13).sin_cos();
            let (x, y) = (reach * cos, reach * sin + 10.0 * t * t);
            let size = (1.0 - 0.78 * t) * (1.0 + 0.2 * variation);
            let mut spark = self.stamp(x, y, angle + t * variation * 3.0, size, 1.0 - t * t);
            let (path, accent) = match i % 3 {
                0 => (&*STAR, PINK),
                1 => (&*SHARD, 0xbd8aff),
                _ => (&*DOT, 0x77e3ff),
            };
            spark.stroke(path, INK, 0.5, 2.5);
            spark.fill(path, accent);
            if i % 3 != 1 {
                spark.stroke(path, WHITE, 1.0, 0.9);
            }
        }
    }
}

fn polygon(points: &[(f32, f32)]) -> Path {
    let mut path = PathBuilder::new();
    path.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        path.line_to(x, y);
    }
    path.close();
    path.finish().unwrap()
}

static STAR: LazyLock<Path> = LazyLock::new(|| {
    polygon(&[
        (0.0, -5.5),
        (1.2, -1.2),
        (4.2, 0.0),
        (1.2, 1.2),
        (0.0, 5.5),
        (-1.2, 1.2),
        (-4.2, 0.0),
        (-1.2, -1.2),
    ])
});

struct Stamp<'a, 'b> {
    target: &'a mut PixmapMut<'b>,
    transform: Transform,
    alpha: f32,
}

impl Stamp<'_, '_> {
    fn paint(&self, rgb: u32, alpha: f32) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color_rgba8(
            rgb as u8,
            (rgb >> 8) as u8,
            (rgb >> 16) as u8,
            alpha_byte(alpha * self.alpha) as u8,
        );
        p
    }

    fn fill(&mut self, path: &Path, rgb: u32) {
        self.target.fill_path(
            path,
            &self.paint(rgb, 1.0),
            FillRule::Winding,
            self.transform,
            None,
        );
    }

    fn stroke(&mut self, path: &Path, rgb: u32, alpha: f32, width: f32) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.target
            .stroke_path(path, &self.paint(rgb, alpha), &stroke, self.transform, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    #[test]
    fn effects_expire_in_wall_time_and_stop_on_policy_change() {
        let ripple = Burst::new((-200, 120), 1.25, 2.0, ClickEffect::Ripple, None);
        assert!(ripple.active(2.30, ClickEffect::Ripple, false));
        assert!(!ripple.active(2.36, ClickEffect::Ripple, false));
        assert!(!ripple.active(1.9, ClickEffect::Ripple, false));
        assert!(!ripple.active(2.2, ClickEffect::Off, false));
        let egg = Burst::new((50, 40), 1.0, 2.0, ClickEffect::Off, Some(Holiday::Wysi));
        assert!(egg.active(2.55, ClickEffect::Off, true));
        assert!(!egg.active(2.55, ClickEffect::Off, false));
        assert!(!egg.active(2.65, ClickEffect::Off, true));
    }

    #[test]
    fn independent_click_and_calendar_effects_render_inside_a_local_layer() {
        use ClickEffect::*;
        use Holiday::*;
        for (click, holiday) in [
            (Off, None),
            (Ripple, None),
            (Particles, None),
            (Both, None),
            (Off, Some(Firework)),
            (Off, Some(Heart)),
            (Off, Some(Wysi)),
            (Off, Some(Pumpkin)),
            (Off, Some(Snow)),
        ] {
            let mut pixels = Pixmap::new(204, 204).unwrap();
            let mut canvas = Canvas {
                target: pixels.as_mut(),
                scale: 1.5,
                center: 102.0,
            };
            canvas.draw(click, holiday, 0.13, 0.4, false);
            let visible = pixels.pixels().iter().any(|p| p.alpha() > 90);
            assert_eq!(visible, click != Off || holiday.is_some());
            assert!(pixels
                .pixels()
                .chunks(204)
                .all(|row| row[0].alpha() == 0 && row[203].alpha() == 0));
            assert!(pixels.pixels()[..204].iter().all(|p| p.alpha() == 0));
            assert!(pixels.pixels()[203 * 204..].iter().all(|p| p.alpha() == 0));
            assert_eq!(pixels.pixel(102, 102).unwrap().alpha(), 0);
        }
    }
}
