//! 横向八字。以最近一段轨迹的包围盒定位两瓣，起笔位置和方向不限。
use std::collections::VecDeque;

struct Point {
    x: f64,
    y: f64,
    time: f64,
}

#[derive(Default)]
pub(super) struct Infinity {
    points: VecDeque<Point>,
    dpi: f64,
}

impl Infinity {
    pub(super) fn sample(&mut self, (x, y): (i32, i32), dpi: f64, now: f64) -> bool {
        let x = f64::from(x) / dpi;
        let y = f64::from(y) / dpi;
        if let Some(last) = self.points.back() {
            let distance_sq = (x - last.x).powi(2) + (y - last.y).powi(2);
            if dpi != self.dpi
                || !(0.0..=0.45).contains(&(now - last.time))
                || distance_sq > 240.0_f64.powi(2)
            {
                self.points.clear();
            } else if distance_sq < 9.0 {
                // 静止或不足 3 个逻辑像素的移动不参与拟合，也不刷新超时。
                return false;
            }
        }
        self.dpi = dpi;
        while self.points.len() >= 768 || self.points.front().is_some_and(|p| now - p.time > 9.0) {
            self.points.pop_front();
        }
        self.points.push_back(Point { x, y, time: now });

        // 从终点回看，过滤掉手势开始前的任意移动。三次八字横向各往返一次。
        let (mut left, mut right, mut top, mut bottom) = (x, x, y, y);
        let (mut previous, mut travel) = (x, 0.0);
        let mut checks = 0;
        for (i, p) in self.points.iter().enumerate().rev() {
            travel += (previous - p.x).abs();
            previous = p.x;
            left = left.min(p.x);
            right = right.max(p.x);
            top = top.min(p.y);
            bottom = bottom.max(p.y);
            let (w, h) = (right - left, bottom - top);
            if w < 96.0
                || h < 40.0
                || !(1.15..=4.5).contains(&(w / h))
                || travel < 5.0 * w
                || (p.x - x).abs() > w * 0.09
                || (p.y - y).abs() > h * 0.15
            {
                continue;
            }
            if self.is_eight(i, left, top, w, h) {
                self.points.clear();
                return true;
            }
            // 密集重叠时只验证最近的三个闭合候选，单次采样最多线性扫描。
            checks += 1;
            if checks == 3 {
                break;
            }
        }
        false
    }

    fn is_eight(&self, start: usize, left: f64, top: f64, w: f64, h: f64) -> bool {
        // 四个象限之间留出缓冲带。八字每经过一格都换上下，每隔两格换左右。
        // 普通椭圆经过中间时会留在同一侧，直线往返则总是只经过两个象限。
        let mut gates = [0u8; 13];
        let mut n = 0;
        for point in self.points.range(start..) {
            let x = (point.x - left) / w - 0.5;
            let y = (point.y - top) / h - 0.5;
            if x.abs() < 0.26 || y.abs() < 0.12 {
                continue;
            }
            let gate = (u8::from(x > 0.0) << 1) | u8::from(y > 0.0);
            if n > 0 && gates[n - 1] == gate {
                continue;
            }
            if n == gates.len()
                || (n > 0 && (gates[n - 1] ^ gate) & 1 == 0)
                || (n > 1 && (gates[n - 2] ^ gate) != 2)
            {
                return false;
            }
            gates[n] = gate;
            n += 1;
        }
        // 起笔在某一格内时，最后一次闭合会再次经过这一格。
        n == 12 || n == 13
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn trace(steps: usize, dpi: f64, path: impl Fn(f64) -> (f64, f64)) -> Option<f64> {
        let mut detector = Infinity::default();
        // 起笔前的移动位于八字之外，不能把它当成八字的边界。
        detector.sample((-280 + (140.0 * dpi) as i32, 80), dpi, -0.01);
        for i in 0..=steps * 3 {
            let lap = i as f64 / steps as f64;
            let (x, y) = path(lap * TAU);
            let p = (
                (x * dpi).round() as i32 - 280,
                (y * dpi).round() as i32 + 80,
            );
            if detector.sample(p, dpi, i as f64 / 60.0) {
                return Some(lap);
            }
        }
        None
    }

    #[test]
    fn three_eights_in_any_phase_direction_and_dpi() {
        for (steps, dpi) in [(24, 1.0), (60, 1.25), (135, 2.0)] {
            for phase in [0., 0.45, 1.57, 2.35] {
                for sign in [1., -1.] {
                    let at = trace(steps, dpi, |t| {
                        let a = phase + sign * t;
                        (
                            105. * a.sin() + 1.5 * (15. * a).sin(),
                            48. * (2. * a).sin() + 2. * (11. * a).cos(),
                        )
                    });
                    assert!(
                        at.is_some_and(|t| t >= 2.9),
                        "{steps} {dpi} {phase} {sign}: {at:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn drifting_lemniscate_needs_three_complete_passes() {
        let at = trace(96, 1.5, |a| {
            let scale = 125. / (1. + a.cos().powi(2));
            (
                scale * a.sin() + 0.35 * a,
                scale * a.sin() * a.cos() - 0.12 * a,
            )
        });
        assert!(at.is_some_and(|t| t >= 2.9));
    }

    #[test]
    fn rejects_circles_ovals_vertical_eights_and_ordinary_mouse_shaking() {
        for steps in [30, 60, 120] {
            for (w, h, f) in [
                (100., 100., 1.),
                (120., 50., 1.),
                (40., 100., 2.),
                (40., 22., 2.),
                (150., 9., 2.),
            ] {
                assert_eq!(
                    trace(steps, 1., |a| (
                        w * a.sin(),
                        h * if f == 1. { a.cos() } else { (f * a).sin() }
                    )),
                    None
                );
            }
            assert_eq!(trace(steps, 1., |a| (100. * a.sin(), 45. * a.sin())), None);
            assert_eq!(
                trace(steps, 1., |a| (60. * (2. * a).sin(), 110. * a.sin())),
                None
            );
        }
    }

    #[test]
    fn pauses_discontinuities_and_too_slow_drawings_do_not_join() {
        for mode in 0..4 {
            let mut detector = Infinity::default();
            for i in 0..=360 {
                let a = TAU * i as f64 / 120.;
                let p = ((95. * a.sin()) as i32, (45. * (2. * a).sin()) as i32);
                let mut time = i as f64 / 60.;
                let mut dpi = 1.;
                if mode == 0 && i >= 180 {
                    time += 0.7;
                }
                if mode == 1 && i >= 180 {
                    dpi = 1.25;
                }
                if mode == 2 && i == 180 {
                    detector.sample((900, 560), dpi, time);
                }
                if mode == 3 {
                    time *= 2.;
                }
                assert!(!detector.sample(p, dpi, time));
            }
        }
    }
}
