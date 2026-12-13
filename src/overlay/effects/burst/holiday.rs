//! 只在本地特定日期附加短暂的点击图案。无需联网，也不记录日期或点击。
use super::{Canvas, Stamp, INK, PINK, STAR, WHITE};
use std::f32::consts::TAU;
use std::sync::LazyLock;
use tiny_skia::{Path, PathBuilder};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::overlay::effects) enum Holiday {
    Firework,
    Heart,
    Wysi,
    Pumpkin,
    Snow,
}

impl Holiday {
    pub(in crate::overlay::effects) fn today() -> Option<Self> {
        let mut time = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut time) };
        Self::on(time.wMonth, time.wDay)
    }

    fn on(month: u16, day: u16) -> Option<Self> {
        match (month, day) {
            (1, 1) => Some(Self::Firework),
            (2, 14) => Some(Self::Heart),
            (7, 27) => Some(Self::Wysi),
            (10, 31) => Some(Self::Pumpkin),
            (12, 24 | 25) => Some(Self::Snow),
            _ => None,
        }
    }
}

impl Canvas<'_> {
    pub(super) fn celebrate(&mut self, holiday: Holiday, t: f32, phase: f32, low_power: bool) {
        let travel = 1.0 - (1.0 - t).powi(3);
        let alpha = 1.0 - t * t;
        let size = 0.65 + 0.55 * (t * 7.0).min(1.0) - 0.4 * t;
        let rise = -12.0 - 31.0 * travel;
        if matches!(holiday, Holiday::Wysi | Holiday::Pumpkin) {
            let mut badge = self.stamp(0.0, rise, -0.1 + t * 0.2, size, alpha);
            if holiday == Holiday::Wysi {
                badge.wysi();
            } else {
                badge.pumpkin();
            }
            for side in [-1.0, 1.0] {
                self.stamp(
                    side * (15.0 + travel * 12.0),
                    rise + 3.0,
                    t * 3.0,
                    0.7,
                    alpha,
                )
                .fill(&STAR, 0xffd56b);
            }
            return;
        }
        let count = match (holiday, low_power) {
            (Holiday::Firework, true) => 6,
            (Holiday::Firework, false) => 12,
            (_, true) => 3,
            (_, false) => 5,
        };
        for i in 0..count {
            let angle = TAU * i as f32 / count as f32 + phase;
            let (sin, cos) = angle.sin_cos();
            let radius = 9.0 + 33.0 * travel;
            match holiday {
                Holiday::Firework => {
                    static RAY: LazyLock<Path> = LazyLock::new(|| {
                        super::polygon(&[(-5.0, -1.25), (-30.0, 0.0), (-5.0, 1.25)])
                    });
                    let long = i % 2 == 1;
                    let d = radius + if long { 9.0 * travel } else { 0.0 };
                    let (x, y) = (d * cos, d * sin + t * t * 7.0);
                    let color = if long { 0xffed92 } else { 0xffaa62 };
                    let scale = if long { size } else { size * 0.62 };
                    if travel > 0.0 {
                        self.stamp(x, y, angle, scale * (travel * 1.5).min(1.0), alpha * alpha)
                            .fill(&RAY, color);
                    }
                    let mut spark = self.stamp(x, y, angle, scale, alpha);
                    spark.stroke(&STAR, 0xff8a32, 0.9, 1.8);
                    spark.fill(&STAR, color);
                }
                Holiday::Heart => {
                    let mut heart = self.stamp(
                        radius * cos,
                        rise + radius * sin * 0.42,
                        cos * 0.4,
                        size,
                        alpha,
                    );
                    heart.stroke(&HEART, WHITE, 0.9, 2.0);
                    heart.fill(&HEART, if i % 2 == 0 { PINK } else { 0xff91a8 });
                }
                Holiday::Snow => {
                    let mut flake = self.stamp(
                        radius * cos,
                        radius * sin + t * t * 12.0,
                        angle + t * 2.8,
                        size,
                        alpha,
                    );
                    flake.stroke(&SNOW, 0x5a96dc, 0.8, 2.3);
                    flake.stroke(&SNOW, WHITE, 1.0, 1.2);
                }
                _ => {}
            }
        }
    }
}

static HEART: LazyLock<Path> = LazyLock::new(|| {
    let mut p = PathBuilder::new();
    p.move_to(0.0, -3.0);
    p.cubic_to(-4.0, -8.0, -11.0, -1.0, 0.0, 6.0);
    p.cubic_to(11.0, -1.0, 4.0, -8.0, 0.0, -3.0);
    p.close();
    p.finish().unwrap()
});

static SNOW: LazyLock<Path> = LazyLock::new(|| {
    let mut p = PathBuilder::new();
    for i in 0..6 {
        let (s, c) = (i as f32 * TAU / 6.0).sin_cos();
        p.move_to(0.0, 0.0);
        p.line_to(6.0 * c, 6.0 * s);
        p.move_to(4.5 * c - 1.5 * s, 4.5 * s + 1.5 * c);
        p.line_to(3.0 * c, 3.0 * s);
        p.line_to(4.5 * c + 1.5 * s, 4.5 * s - 1.5 * c);
    }
    p.finish().unwrap()
});

impl Stamp<'_, '_> {
    fn wysi(&mut self) {
        static NUMBER: LazyLock<Path> = LazyLock::new(|| {
            let mut p = PathBuilder::new();
            for x in [-10.0, 10.0] {
                p.move_to(x - 3.0, -5.0);
                p.line_to(x + 4.0, -5.0);
                p.line_to(x - 2.0, 5.0);
            }
            p.move_to(-3.0, -3.0);
            p.cubic_to(0.0, -8.0, 9.0, -4.0, 1.0, 0.0);
            p.quad_to(-2.0, 1.0, -4.0, 5.0);
            p.line_to(2.5, 5.0);
            p.finish().unwrap()
        });
        self.stroke(&NUMBER, INK, 0.6, 7.0);
        self.stroke(&NUMBER, PINK, 1.0, 5.6);
        self.stroke(&NUMBER, WHITE, 1.0, 2.8);
    }

    fn pumpkin(&mut self) {
        static BODY: LazyLock<Path> = LazyLock::new(|| {
            let mut p = PathBuilder::new();
            p.push_circle(-3.0, 0.0, 7.0);
            p.push_circle(3.0, 0.0, 7.0);
            p.finish().unwrap()
        });
        static FACE: LazyLock<Path> = LazyLock::new(|| {
            let mut p = PathBuilder::new();
            for side in [-1.0, 1.0] {
                p.move_to(5.0 * side, -4.0);
                p.line_to(6.5 * side, 0.0);
                p.line_to(1.4 * side, 0.0);
                p.close();
            }
            p.move_to(-5.0, 1.0);
            p.quad_to(0.0, 4.0, 5.0, 1.0);
            p.quad_to(0.0, 9.0, -5.0, 1.0);
            p.close();
            p.finish().unwrap()
        });
        self.stroke(&BODY, INK, 0.9, 2.7);
        self.fill(&BODY, 0xff9a36);
        self.fill(&FACE, INK);
    }
}

#[cfg(test)]
mod tests {
    use super::Holiday;

    #[test]
    fn only_local_calendar_matches_celebrate() {
        assert_eq!(Holiday::on(1, 1), Some(Holiday::Firework));
        assert_eq!(Holiday::on(2, 14), Some(Holiday::Heart));
        assert_eq!(Holiday::on(7, 26), None);
        assert_eq!(Holiday::on(7, 27), Some(Holiday::Wysi));
        assert_eq!(Holiday::on(7, 28), None);
        assert_eq!(Holiday::on(10, 31), Some(Holiday::Pumpkin));
        assert_eq!(Holiday::on(12, 24), Some(Holiday::Snow));
        assert_eq!(Holiday::on(12, 25), Some(Holiday::Snow));
        assert_eq!(Holiday::on(12, 26), None);
    }
}
