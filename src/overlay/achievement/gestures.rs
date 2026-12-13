//! 一笔五芒星、三圈三角形。保留按时间排序的轨迹，用顶点识别形状，用原始采样验证每条边。
use std::collections::VecDeque;

#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
    time: f64,
    travel: f64,
}

impl Point {
    fn distance(self, other: Self) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

#[derive(Default)]
struct Stroke {
    points: VecDeque<Point>,
    dpi: f64,
}

impl Stroke {
    fn push(&mut self, (x, y): (i32, i32), dpi: f64, now: f64, seconds: f64) -> bool {
        let mut p = Point {
            x: f64::from(x) / dpi,
            y: f64::from(y) / dpi,
            time: now,
            travel: 0.0,
        };
        if let Some(last) = self.points.back_mut() {
            if dpi != self.dpi || now < last.time {
                self.points.clear();
            } else {
                let step = p.distance(*last);
                if step == 0.0 {
                    last.time = now;
                    return false;
                }
                p.travel = last.travel + step;
            }
        }
        self.dpi = dpi;
        while self.points.len() >= 1536
            || self.points.front().is_some_and(|q| now - q.time > seconds)
        {
            self.points.pop_front();
        }
        self.points.push_back(p);
        true
    }

    // 对候选边返回超出 10% 容差最远的点、以及中段采样和回退检查是否通过。
    fn edge(&self, start: usize, end: usize) -> (Option<usize>, bool) {
        let a = self.points[start];
        let b = self.points[end];
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len_sq = dx * dx + dy * dy;
        let mut split = None;
        let mut farthest = len_sq * 0.10_f64.powi(2);
        let mut progress = 0.0;
        let mut reversed = false;
        let mut midpoint = false;
        for i in start + 1..end {
            let p = self.points[i];
            let (x, y) = (p.x - a.x, p.y - a.y);
            let u = ((x * dx + y * dy) / len_sq.max(f64::EPSILON)).clamp(0.0, 1.0);
            let dist_sq = (x - u * dx).powi(2) + (y - u * dy).powi(2);
            if dist_sq > farthest {
                farthest = dist_sq;
                split = Some(i);
            }
            midpoint |= (0.30..=0.70).contains(&u);
            reversed |= u < progress - 0.12;
            progress = u.max(progress);
        }
        (split, midpoint && !reversed)
    }

    // 从末端反向做折线简化，每次在离线段最远的采样点处分割。只拟合最后 N 个顶点，
    // 不限制起笔前的移动。限制分割次数，避免乱划时退化成二次复杂度。
    fn corners<const N: usize>(&self) -> Option<[usize; N]> {
        let mut result = [self.points.len() - 1; N];
        let mut next = N - 1;
        let mut starts = [0; 32];
        let mut pending = 1;
        let mut complete = true;
        for _ in 0..48 {
            if pending == 0 {
                break;
            }
            pending -= 1;
            let start = starts[pending];
            let end = result[next];
            let (split, valid) = self.edge(start, end);
            if let Some(i) = split {
                if pending + 2 > starts.len() {
                    return None;
                }
                starts[pending + 1] = i;
                pending += 2;
                continue;
            }
            // 轻微弯曲的长边可能被从中间切开。合并前仍用全部原始采样验证。
            if next + 1 < N && self.edge(start, result[next + 1]) == (None, true) {
                complete = true;
            } else {
                if !complete || next == 0 {
                    return None;
                }
                next -= 1;
                complete = valid;
            }
            result[next] = start;
            if next == 0 && complete {
                return Some(result);
            }
        }
        None
    }
}

#[derive(Default)]
pub(super) struct Triangle(Stroke);

impl Triangle {
    pub(super) fn sample(&mut self, pos: (i32, i32), dpi: f64, now: f64) -> bool {
        if !self.0.push(pos, dpi, now, 5.0) {
            return false;
        }
        let points = &self.0.points;
        if points.len() < 19 || points[points.len() - 1].travel - points[0].travel < 1400.0 {
            return false;
        }
        let Some(indices) = self.0.corners::<10>() else {
            return false;
        };
        let mut vertices = indices.map(|i| points[i]);
        // 若接近起点的路线恰好与第一条边连成直线，以第一次回到该顶点的位置校正起笔。
        let reference = vertices[3];
        let side = vertices[1].distance(reference);
        if vertices[0].distance(reference) > side * 0.12 {
            let mut nearest = indices[0];
            for i in indices[0] + 1..indices[1] {
                if points[i].distance(reference) < points[nearest].distance(reference) {
                    nearest = i;
                }
            }
            if points[nearest].distance(reference) < side * 0.08
                && self.0.edge(nearest, indices[1]) == (None, true)
            {
                vertices[0] = points[nearest];
            }
        }
        // 每圈独立检查尺寸。最后一边按该圈起点计算，进入起点容差区就能完成。
        let mut radius = 0.0;
        for &[a, b, c] in vertices.as_chunks::<3>().0 {
            let lengths = [a.distance(b), b.distance(c), c.distance(a)];
            let shortest = lengths.into_iter().fold(f64::INFINITY, f64::min);
            if shortest < 200.0 || lengths.iter().any(|&s| s > shortest * 1.25) {
                return false;
            }
            if radius == 0.0 {
                // 首圈固定三个顶点和行进顺序。误差始终相对首圈，不可逐圈漂移。
                radius = lengths.iter().sum::<f64>() / 3.0 * 0.12;
            }
        }
        if vertices[2].distance(vertices[3]) < 200.0 || vertices[5].distance(vertices[6]) < 200.0 {
            return false;
        }
        (3..=9).all(|i| vertices[i].distance(vertices[i % 3]) <= radius)
    }
}

#[derive(Default)]
pub(super) struct Star(Stroke);

impl Star {
    // now 为按下后经过的秒数，外部在每次按下时重置。
    pub(super) fn sample(&mut self, pos: (i32, i32), dpi: f64, now: f64) -> bool {
        if now > 5.0 || !self.0.push(pos, dpi, now, 5.0) {
            return false;
        }
        let points = &self.0.points;
        let first = points[0];
        let last = points[points.len() - 1];
        if points.len() < 11 || last.travel < 460.0 || last.distance(first) > last.travel * 0.04 {
            return false;
        }
        let Some(indices) = self.0.corners::<6>() else {
            return false;
        };
        if indices[0] != 0 {
            return false;
        }
        let vertices = indices.map(|i| points[i]);
        let sides: [f64; 5] = std::array::from_fn(|i| vertices[i].distance(vertices[(i + 1) % 5]));
        let min = sides.into_iter().fold(f64::INFINITY, f64::min);
        if min < 96.0
            || sides.iter().any(|&s| s > 1.7 * min)
            || last.distance(first) > 0.15 * sides.iter().sum::<f64>() / 5.0
        {
            return false;
        }
        // 五个转角同向且均为尖角，方向总变化为两圈，排除普通五边形和折返乱划。
        let mut direction = 0.0;
        for i in 0..5 {
            let a = vertices[i];
            let b = vertices[(i + 1) % 5];
            let c = vertices[(i + 2) % 5];
            let (x, y) = (a.x - b.x, a.y - b.y);
            let (u, v) = (c.x - b.x, c.y - b.y);
            let cosine = (x * u + y * v) / (sides[i] * sides[(i + 1) % 5]);
            let cross = x * v - y * u;
            if !(0.45..=0.97).contains(&cosine) || cross * direction < 0.0 {
                return false;
            }
            direction = cross;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    type XY = (f64, f64);

    fn trace(
        path: &[XY],
        steps: usize,
        seconds: f64,
        dpi: f64,
        bow: f64,
        mut sample: impl FnMut((i32, i32), f64, f64) -> bool,
    ) -> Option<f64> {
        for (index, pair) in path.windows(2).enumerate() {
            let [(a, b), (x, y)] = [pair[0], pair[1]];
            for j in usize::from(index != 0)..=steps {
                let f = j as f64 / steps as f64;
                let u = (1.0 - (f * TAU / 2.).cos()) / 2.;
                let t = (index as f64 + f) * seconds / (path.len() - 1) as f64;
                let offset = bow * (TAU / 2. * u).sin() / (x - a).hypot(y - b);
                let pos = (
                    ((a + (x - a) * u - (y - b) * offset) * dpi).round() as i32 - 1536,
                    ((b + (y - b) * u + (x - a) * offset) * dpi).round() as i32 + 56,
                );
                if sample(pos, dpi, t) {
                    return Some(t);
                }
            }
        }
        None
    }

    fn triangle(side: f64, altitude: f64) -> [XY; 10] {
        std::array::from_fn(|i| [(0., 0.), (side, 0.), (side / 2., altitude)][i % 3])
    }

    fn tri(path: &[XY], steps: usize, seconds: f64, dpi: f64, bow: f64) -> Option<f64> {
        let mut detector = Triangle::default();
        trace(path, steps, seconds, dpi, bow, |p, d, t| {
            detector.sample(p, d, t)
        })
    }

    #[test]
    fn triangle_any_direction_or_rotation_at_different_speeds() {
        for (steps, dpi) in [(2, 1.), (12, 1.25), (24, 1.5), (120, 2.)] {
            for sign in [1., -1.] {
                let path: [XY; 10] = std::array::from_fn(|i| {
                    let (y, x) = (0.72 + sign * TAU * i as f64 / 3.).sin_cos();
                    (
                        150. * x + 7. * (7.1 * i as f64).sin(),
                        150. * y + 7. * (5.3 * i as f64).sin(),
                    )
                });
                let when = tri(&path, steps, 4., dpi, 6.);
                assert!(
                    when.is_some_and(|t| t >= 3.8),
                    "{steps} {dpi} {sign} {when:?}"
                );
            }
        }
        assert!(tri(&triangle(200., 174.), 24, 4., 1., 0.).is_some());
        assert!(tri(&triangle(260., 209.), 24, 4., 1., 0.).is_some());
        assert!(tri(&triangle(390., 337.), 24, 3.5, 1., 0.).is_some());
    }

    #[test]
    fn triangle_ignores_leading_movements() {
        let path = triangle(260., 225.);
        for prelude in [(-280., 0.), (-44., 0.), (-190., -130.), (125., 310.)] {
            let mut points = vec![prelude];
            points.extend(path);
            assert!(tri(&points, 24, 4., 1., 0.).is_some(), "{prelude:?}");
        }
    }

    #[test]
    fn each_lap_has_its_own_minimum_even_within_the_vertex_tolerance() {
        for lap in [1, 2] {
            let mut path = triangle(210., 182.);
            path[lap * 3 + 1].0 = 199.;
            assert!(tri(&path, 24, 3.6, 1., 0.).is_none());
        }
        let mut path = triangle(200., 174.);
        path[9] = (9., 16.);
        assert!(tri(&path, 24, 4., 1., 0.).is_some());
    }

    #[test]
    fn triangle_allows_up_to_five_seconds() {
        let path = triangle(260., 225.);
        assert!(tri(&path, 24, 4.5, 1., 0.).is_some_and(|t| t > 4.));
        // 每条边只采样中点和终点，确保进入闭合容差区的时间恰好是末次采样。
        assert_eq!(tri(&path, 2, 5., 1., 0.), Some(5.));
        assert!(tri(&path, 2, 5.001, 1., 0.).is_none());
        assert!(tri(&path, 24, 5.4, 1., 0.).is_none());
    }

    #[test]
    fn rejects_wrong_shape_missing_edges_wrong_order_and_drifting_vertices() {
        let path = triangle(260., 225.);
        assert!(tri(&triangle(199., 174.), 24, 3.6, 1., 0.).is_none());
        assert!(tri(&triangle(210., 350.), 24, 3.6, 1., 0.).is_none());
        assert!(tri(&path, 24, 3.6, 1., 62.).is_none());
        assert!(tri(&path, 1, 3.6, 1., 0.).is_none());
        assert!(tri(&path[..9], 24, 3.6, 1., 0.).is_none());
        let mut reversed = path;
        reversed.swap(7, 8);
        assert!(tri(&reversed, 24, 3.6, 1., 0.).is_none());
        let mut shifted = path;
        for (i, p) in shifted.iter_mut().enumerate() {
            p.0 += 20. * i as f64;
        }
        assert!(tri(&shifted, 24, 3.6, 1., 0.).is_none());
    }

    fn pentagram(increment: f64) -> [XY; 6] {
        std::array::from_fn(|i| {
            let (y, x) = (TAU * i as f64 * increment / 5. + 0.51).sin_cos();
            (125. * x, 125. * y)
        })
    }

    #[test]
    fn one_closed_star_in_five_seconds() {
        for (steps, dpi) in [(2, 1.), (18, 1.25), (100, 2.)] {
            for sign in [-2., 2.] {
                let mut star = Star::default();
                assert!(trace(&pentagram(sign), steps, 5., dpi, 8., |p, d, t| star
                    .sample(p, d, t))
                .is_some());
            }
        }
        let valid = pentagram(2.);
        let mut crossed = valid;
        crossed.swap(2, 3);
        let small = valid.map(|(x, y)| (x * 0.2, y * 0.2));
        for (shape, seconds) in [
            (valid, 5.9),
            (small, 4.),
            (pentagram(1.), 4.),
            (crossed, 3.),
        ] {
            let mut star = Star::default();
            assert!(trace(&shape, 24, seconds, 1., 0., |p, d, t| star.sample(p, d, t)).is_none());
        }
    }

    #[test]
    fn circles_and_ellipses_unlock_neither_medal() {
        for (height, steps) in [(155., 216), (155., 72), (220., 240), (45., 128)] {
            let mut tri = Triangle::default();
            let mut star = Star::default();
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                let (y, x) = (t * 3. * TAU).sin_cos();
                let point = ((155. * x) as i32, (height * y) as i32);
                assert!(!tri.sample(point, 1., 3.6 * t));
                assert!(!star.sample(point, 1., 3.6 * t));
            }
        }
    }

    #[test]
    fn switching_dpi_cannot_join_two_partial_gestures() {
        let mut tri = Triangle::default();
        let mut star = Star::default();
        let scale = |t: f64| if t < 2.0 { 1.0 } else { 1.25 };
        assert!(trace(&triangle(260., 225.), 24, 3.6, 1., 0., |p, _, t| tri
            .sample(p, scale(t), t))
        .is_none());
        assert!(
            trace(&pentagram(2.), 24, 3.6, 1., 0., |p, _, t| star.sample(
                p,
                scale(t),
                t
            ))
            .is_none()
        );
    }
}
