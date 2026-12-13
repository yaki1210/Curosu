//! 转盘以首次按下位置为圆心。只消费成就的转圈读数，不改变拖动或点击。
use super::achievement::SpinReading;
use super::effects::layer::Layer;
use super::label::Label;
use super::surface::{Raster, Surface};
use std::f32::consts::{FRAC_PI_2, TAU};
use tiny_skia::{FillRule, Paint, PathBuilder, PixmapMut, Transform};
use windows_sys::Win32::Foundation::HWND;

const PINK: u32 = 0xff70ad;
const BLUE: u32 = 0x82e6ff;
const GOLD: u32 = 0xffd66c;
const FADE: f64 = 0.20;

#[derive(Default)]
pub(super) struct Spinner {
    layer: Layer,
    dial: Option<Dial>,
    labels: Option<Labels>,
    last_frame: Option<f64>,
    settled_angle: Option<f64>,
}

struct Dial {
    reading: SpinReading,
    appeared: f64,
    last_lap: f64,
    released: Option<f64>,
}

impl Dial {
    fn advance(state: &mut Option<Self>, reading: Option<SpinReading>, now: f64) {
        match reading {
            Some(r) if r.laps > 0 => {
                let d = state.get_or_insert(Self {
                    reading: r,
                    appeared: now,
                    last_lap: now,
                    released: None,
                });
                if r.new_lap {
                    d.last_lap = now;
                }
                d.reading = r;
            }
            Some(_) => *state = None,
            None => {
                if let Some(d) = state {
                    let age = now - *d.released.get_or_insert(now);
                    if !(0.0..FADE).contains(&age) {
                        *state = None;
                    }
                }
            }
        }
    }

    fn opacity(&self, now: f64) -> f32 {
        let enter = ((self.released.unwrap_or(now) - self.appeared) / 0.10).clamp(0., 1.);
        let exit = self
            .released
            .map_or(1., |t| (1. - (now - t) / FADE).clamp(0., 1.));
        (enter * exit) as f32
    }
}

impl Spinner {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(super) fn update(
        &mut self,
        cursor: HWND,
        now: f64,
        reading: Option<SpinReading>,
        dpi: f64,
        low_power: bool,
    ) {
        Dial::advance(&mut self.dial, reading, now);
        let Some(dial) = &self.dial else {
            if self.last_frame.is_some() {
                self.reset();
            }
            return;
        };
        let interval = 1.0 / if low_power { 30.0 } else { 90.0 };
        if self
            .last_frame
            .is_some_and(|last| (0.0..interval).contains(&(now - last)))
        {
            return;
        }
        let half = (84.0 * dpi).round() as i32;
        let size = half * 2;
        let spin = dial.reading;
        let origin = (spin.center.0 - half, spin.center.1 - half);
        let pulse = (1. - ((now - dial.last_lap) / 0.24).clamp(0., 1.)) as f32;
        let opacity = dial.opacity(now);
        let key = (half, spin.laps, spin.rpm.round() as u32);
        // 静止长按无需继续重画。在松手的第一帧也允许保持上一张完整位图。
        let settled = (pulse == 0.0 && opacity == 1.0).then_some(spin.winding);
        if settled.is_some()
            && self.settled_angle == settled
            && self.labels.as_ref().is_some_and(|l| l.key == key)
        {
            return;
        }
        self.settled_angle = settled;
        self.last_frame = Some(now);
        if self.labels.as_ref().is_none_or(|l| l.key != key) {
            self.labels = Labels::new(key);
        }
        let labels = &self.labels;
        self.layer.present(cursor, origin, (size, size), |surface| {
            draw(surface, spin, pulse, opacity, labels.as_ref());
        });
    }
}

// 只在数字变化时生成新字形，普通旋转帧直接混合缓存的遮罩。
struct Labels {
    key: (i32, u32, u32),
    laps: Label,
    rpm: Label,
    caption: Label,
}

impl Labels {
    fn new(key: (i32, u32, u32)) -> Option<Self> {
        let (half, laps, rpm) = key;
        let bonus = laps.is_multiple_of(10);
        let px = |n: i32| (n * half + 42) / 84;
        unsafe {
            Some(Self {
                key,
                laps: Label::new(&format!("{laps}x"), px(96), px(35), 700, 0xffffff)?,
                rpm: Label::new(&format!("{rpm} RPM"), px(83), px(15), 500, BLUE)?,
                caption: Label::new(
                    if bonus { "BONUS!" } else { "SPIN" },
                    px(76),
                    px(13),
                    700,
                    if bonus { GOLD } else { PINK },
                )?,
            })
        }
    }
}

fn dot(map: &mut PixmapMut<'_>, center: (f32, f32), radius: f32, color: u32, alpha: f32) {
    let Some(path) = PathBuilder::from_circle(center.0, center.1, radius) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(
        color as u8,
        (color >> 8) as u8,
        (color >> 16) as u8,
        (alpha * 255.) as u8,
    );
    map.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

fn draw(
    surface: &mut Surface,
    spin: SpinReading,
    pulse: f32,
    opacity: f32,
    labels: Option<&Labels>,
) {
    let size = surface.w;
    let c = size as f32 / 2.;
    let scale = c / 84.;
    let accent = if spin.laps.is_multiple_of(10) {
        GOLD
    } else {
        PINK
    };
    let angle = spin.winding as f32;
    let orbit = |a: f32, r: f32| {
        let (y, x) = (a - FRAC_PI_2).sin_cos();
        (c + r * scale * x, c + r * scale * y)
    };
    let mut map = surface.pixmap();
    dot(
        &mut map,
        (c, c),
        (70. + 10. * pulse) * scale,
        accent,
        0.22 * opacity * pulse,
    );
    dot(&mut map, (c, c), 70. * scale, 0x181326, 0.85 * opacity);
    dot(&mut map, (c, c), 56. * scale, 0x393049, 0.97 * opacity);
    dot(&mut map, (c, c), 54. * scale, 0x211d30, 0.96 * opacity);
    for i in 0..60 {
        let a = TAU * i as f32 / 60.;
        let major = i % 5 == 0;
        let active = a <= angle.abs();
        let color = if active { accent } else { 0xd4cde8 };
        dot(
            &mut map,
            orbit(a.copysign(angle), 63.),
            (if major { 2.1 } else { 1.2 }) * scale,
            color,
            if active { opacity } else { opacity * 0.35 },
        );
    }
    for (offset, color) in [(0., accent), (TAU * 0.5, BLUE)] {
        let p = orbit(angle + offset, 63.);
        dot(&mut map, p, 9. * scale, color, opacity * 0.3);
        dot(&mut map, p, 5. * scale, 0xffffff, opacity);
        dot(&mut map, p, 3.5 * scale, color, opacity);
    }
    if let Some(l) = labels {
        let mut raster = Raster {
            buf: surface.pixels(),
            w: size,
            h: size,
        };
        let mid = size / 2;
        l.caption.draw(
            &mut raster,
            mid,
            mid - (27. * scale).round() as i32,
            opacity,
        );
        l.laps.draw(&mut raster, mid, mid, opacity);
        l.rpm.draw(
            &mut raster,
            mid,
            mid + (28. * scale).round() as i32,
            opacity,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(laps: u32) -> SpinReading {
        SpinReading {
            center: (30, 80),
            laps,
            new_lap: true,
            rpm: 325.,
            winding: 4.3,
        }
    }

    #[test]
    fn ordinary_drags_stay_clear_and_releasing_dismisses_the_dial() {
        let mut state = None;
        Dial::advance(&mut state, Some(sample(0)), 0.0);
        assert!(state.is_none());
        Dial::advance(&mut state, Some(sample(1)), 1.);
        assert_eq!(state.as_ref().unwrap().opacity(1.2), 1.);
        Dial::advance(&mut state, None, 2.);
        assert!((state.as_ref().unwrap().opacity(2.1) - 0.5).abs() < 0.01);
        Dial::advance(&mut state, None, 2.3);
        assert!(state.is_none());
    }

    #[test]
    fn dial_is_bounded_and_centre_is_legible_at_multiple_scales() {
        for half in [84, 105, 168] {
            let mut surface = unsafe { Surface::new(half * 2, half * 2).unwrap() };
            surface.pixels().fill(0);
            let labels = Labels::new((half, 10, 325)).unwrap();
            draw(&mut surface, sample(10), 1., 1., Some(&labels));
            assert!(surface.pixels()[..half as usize * 2]
                .iter()
                .all(|&p| p == 0));
            assert!(surface.pixels().contains(&0xffffffff));
        }
    }
}
