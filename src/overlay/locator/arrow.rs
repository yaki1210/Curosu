//! 白色直箭头。位置和长度由弹簧驱动，箭尖、网点和线宽保持原稿比例。
mod motion;
mod paint;

use crate::overlay::surface::Surface;
pub(super) use motion::Motion;
use motion::Pose;
use windows_sys::Win32::Foundation::RECT;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    direction: (f32, f32),
    gap: f32,
    scale: f32,
    extension: f32,
    rays: f32,
    ray_scale: f32,
}

impl Motion {
    pub(super) fn frame(
        &self,
        monitor: RECT,
        point: (i32, i32),
        dpi: f32,
        cursor_height: f32,
        previous: Option<&Frame>,
    ) -> Frame {
        Frame::layout(self.pose(), monitor, point, dpi, cursor_height, previous)
    }
}

impl Frame {
    fn layout(
        pose: Pose,
        monitor: RECT,
        point: (i32, i32),
        dpi: f32,
        cursor_height: f32,
        previous: Option<&Self>,
    ) -> Self {
        let candidate = |angle: f32| {
            let mut frame = Self::at_angle(pose, angle, dpi, cursor_height);
            // 同时覆盖靠近光标和向后回弹两个极值，点按时两翼也不能越界。
            let fits = |extension| {
                [pose.gap.min(14.0), pose.gap.max(52.0)]
                    .into_iter()
                    .all(|gap| {
                        let envelope = Self {
                            gap: frame.gap + (gap - pose.gap) * dpi,
                            scale: dpi,
                            extension,
                            ..frame
                        };
                        let (l, t, r, b) = envelope.body_bounds(point);
                        l >= monitor.left
                            && t >= monitor.top
                            && r <= monitor.right
                            && b <= monitor.bottom
                    })
            };
            // 保留运动方向，优先收短箭杆。只有最短的箭杆也放不下时才转向。
            if !fits(frame.extension) {
                let (mut lo, mut hi) = (-35.0, frame.extension);
                if !fits(lo) {
                    return None;
                }
                while hi - lo > 0.5 {
                    let mid = (hi + lo) * 0.5;
                    if fits(mid) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                frame.extension = lo;
            }
            Some(frame)
        };
        if let Some(preferred) = candidate(pose.angle) {
            return preferred;
        }
        // 箭尾越界时，沿两侧寻找最近的可见方向。同等条件下沿用上一帧的一侧。
        let mut best = None;
        let mut cost = f32::INFINITY;
        for step in 1..=90 {
            let turn = (step as f32 * 2.0).to_radians();
            if turn >= cost {
                break;
            }
            for angle in [pose.angle - turn, pose.angle + turn] {
                let Some(frame) = candidate(angle) else {
                    continue;
                };
                let (x, y) = frame.direction;
                let penalty = previous.map_or(0.0, |old| {
                    (1.0 - x * old.direction.0 - y * old.direction.1).max(0.0) * 0.35
                });
                if turn + penalty < cost {
                    best = Some(frame);
                    cost = turn + penalty;
                }
            }
        }
        best.unwrap_or_else(|| {
            // 极小显示器放不下完整箭杆时，朝屏幕内部收短。
            let dx = (monitor.right - point.0) - (point.0 - monitor.left);
            let dy = (monitor.bottom - point.1) - (point.1 - monitor.top);
            let mut frame = Self::at_angle(pose, (dy as f32).atan2(dx as f32), dpi, cursor_height);
            frame.extension = -35.0;
            frame
        })
    }

    fn at_angle(pose: Pose, angle: f32, dpi: f32, cursor_height: f32) -> Self {
        let (y, x) = angle.sin_cos();
        // 光标的实体在热点下方偏右，指向这一带时给大号指针多留空间。
        let toward = (x * 0.42 + y * 0.91).clamp(-1.0, 1.0);
        let clearance = cursor_height * 0.76 * ((toward - 1.0) / 0.42).exp();
        Self {
            direction: (x, y),
            gap: (pose.gap + clearance) * dpi,
            scale: pose.scale * dpi,
            extension: pose.extension,
            rays: pose.rays,
            ray_scale: pose.ray_scale * dpi,
        }
    }

    // Pen 中箭尖位于轴向 22，头部后沿为 121，杆尾为 218。速度线略长于杆尾。
    fn body_bounds(&self, (x, y): (i32, i32)) -> (i32, i32, i32, i32) {
        let (dx, dy) = self.direction;
        let axis = |along: f32, across: f32| {
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for (u, v) in [
                (22.0, 0.0),
                (121.0, 66.0),
                (234.0 + self.extension * 113.0 / 97.0, 46.0),
            ] {
                let center = (self.gap + (u - 22.0) * self.scale) * along;
                let span = (v * across.abs() + 5.0) * self.scale + 1.0;
                lo = lo.min(center - span);
                hi = hi.max(center + span);
            }
            (lo.floor() as i32, hi.ceil() as i32)
        };
        let (l, r) = axis(dx, dy);
        let (t, b) = axis(dy, dx);
        (x + l, y + t, x + r, y + b)
    }

    pub(super) fn bounds(&self, (x, y): (i32, i32)) -> (i32, i32, i32, i32) {
        let (l, t, r, b) = self.body_bounds((x, y));
        let pad = (74.0 * self.ray_scale).ceil() as i32;
        (
            l.min(x - pad),
            t.min(y - pad),
            r.max(x + pad),
            b.max(y + pad),
        )
    }

    pub(super) fn draw(&self, surface: &mut Surface, point: (i32, i32)) {
        surface.pixels().fill(0);
        paint::arrow(&mut surface.pixmap(), *self, point);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(angle: f32, gap: f32, extension: f32) -> Pose {
        Pose {
            angle,
            gap,
            extension,
            scale: 1.0,
            rays: 1.0,
            ray_scale: 1.0,
        }
    }

    #[test]
    fn shaft_shortens_before_direction_changes() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let p = pose(0.0, 22.0, 110.0);
        let full = Frame::layout(p, screen, (800, 500), 1.0, 42.5, None);
        let short = Frame::layout(p, screen, (1620, 500), 1.0, 42.5, Some(&full));
        assert_eq!(full.extension, 110.0);
        assert!(short.extension < full.extension && short.extension > -35.0);
        assert_eq!(full.direction, short.direction);
        assert_eq!(full.gap, short.gap);
    }

    #[test]
    fn tapping_keeps_the_arrow_inside_the_active_monitor_at_every_edge() {
        let screen = RECT {
            left: -1920,
            top: -380,
            right: 0,
            bottom: 700,
        };
        for dpi in [1.0, 1.5, 2.0] {
            for point in [
                (-1920, -380),
                (-1, -380),
                (-1, 699),
                (-1920, 699),
                (-1920, 160),
                (-960, 699),
            ] {
                for angle in (-180..180).step_by(30) {
                    let mut prev = None;
                    for gap in [22.0, 41.0, 17.0, 22.0] {
                        let p = pose((angle as f32).to_radians(), gap, 0.0);
                        let frame = Frame::layout(p, screen, point, dpi, 90.0, prev.as_ref());
                        let (l, t, r, b) = frame.body_bounds(point);
                        assert!(
                            l >= screen.left
                                && t >= screen.top
                                && r <= screen.right
                                && b <= screen.bottom,
                            "{point:?} {dpi} {frame:?}"
                        );
                        if let Some(old) = prev {
                            assert_eq!(old.direction, frame.direction);
                        }
                        prev = Some(frame);
                    }
                }
            }
        }
    }

    #[test]
    fn stationary_cursor_repaints_animation_without_touching_hotspot() {
        let mut surface = unsafe { Surface::new(620, 420) }.unwrap();
        let mut previous = Vec::new();
        for extension in [102.0, 0.0] {
            let frame = Frame::at_angle(pose(-0.5, 22.0, extension), -0.5, 1.0, 42.5);
            frame.draw(&mut surface, (120, 270));
            let pixels = surface.pixels();
            assert_eq!(pixels[270 * 620 + 120], 0);
            assert!(pixels.contains(&0xffffffff));
            assert!(pixels.contains(&0xff191722));
            assert!(pixels.iter().all(|&px| {
                let a = px >> 24;
                (px & 255) <= a && ((px >> 8) & 255) <= a && ((px >> 16) & 255) <= a
            }));
            if !previous.is_empty() {
                assert!(pixels
                    .iter()
                    .zip(&previous)
                    .any(|(&now, &old)| old != 0 && now == 0));
            }
            previous = pixels.to_vec();
        }
    }
}
