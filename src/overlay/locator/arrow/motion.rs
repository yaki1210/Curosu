//! 箭尾指向最近的移动轨迹，方向、落后距离和箭杆长度分别保留惯性。
use std::collections::VecDeque;

const FOLLOW_LIMIT: f64 = 2.0;
const FADE_AFTER: f64 = 1.21;
const FADE_TIME: f64 = 0.20;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Pose {
    pub(super) angle: f32,
    pub(super) gap: f32,
    pub(super) extension: f32,
    pub(super) scale: f32,
    pub(super) rays: f32,
    pub(super) ray_scale: f32,
}

#[derive(Default)]
struct Spring {
    value: f64,
    velocity: f64,
}

impl Spring {
    fn step(&mut self, target: f64, stiffness: f64, damping: f64, dt: f64) {
        self.velocity += ((target - self.value) * stiffness - self.velocity * damping) * dt;
        self.value += self.velocity * dt;
    }
}

#[derive(Default)]
pub(in crate::overlay::locator) struct Motion {
    started: Option<f64>,
    last_trigger: f64,
    last_move: f64,
    history: VecDeque<(f64, (f64, f64))>,
    aim: f64,
    heading: Spring,
    lag: Spring,
    length: Spring,
    pose: Pose,
}

impl Motion {
    pub(super) fn pose(&self) -> Pose {
        self.pose
    }

    // 按时间而非帧数取样，跨过窗口边界的那一帧只使用对应比例的位移。
    fn displacement(&self, mut seconds: f64) -> (f64, f64) {
        let (mut x, mut y) = (0.0, 0.0);
        for &(dt, (dx, dy)) in &self.history {
            let fraction = (seconds / dt).min(1.0);
            x += dx * fraction;
            y += dy * fraction;
            seconds -= dt;
            if seconds <= 0.0 {
                break;
            }
        }
        (x, y)
    }

    pub(in crate::overlay::locator) fn update(
        &mut self,
        delta: (f64, f64),
        dt: f64,
        now: f64,
        trigger: bool,
    ) -> f64 {
        if trigger {
            if self.started.is_none() {
                self.started = Some(now - dt.max(1.0 / 360.0));
                self.aim = (-delta.1).atan2(-delta.0);
                self.heading.value = self.aim;
                self.lag = Spring {
                    value: 86.0,
                    velocity: -180.0,
                };
                self.length = Spring {
                    value: 103.0,
                    velocity: 200.0,
                };
            }
            self.last_trigger = now;
            self.last_move = now;
        }
        let Some(start) = self.started else {
            return 0.0;
        };

        if dt > 0.0 {
            self.history.push_front((dt, delta));
            let mut age = 0.0;
            self.history.retain(|(duration, _)| {
                let keep = age < 0.14;
                age += duration;
                keep
            });
        }
        let (dx, dy) = self.displacement(0.14);
        let distance = dx.hypot(dy);
        let (vx, vy) = self.displacement(0.063);
        let speed = vx.hypot(vy) / 0.063;
        if distance > 10.0 && speed > 65.0 && delta != (0.0, 0.0) {
            // 连续晃动不重播入场，也不按每一趟的反向位移做半圈旋转。
            if now - self.last_trigger >= 0.14 {
                let turn = (-dy).atan2(-dx) - self.heading.value;
                self.aim = self.heading.value + turn.sin().atan2(turn.cos());
            }
            if now - self.last_move < FADE_AFTER {
                self.last_move = now;
            }
        }
        let rest = now - self.last_move.min(self.last_trigger + FOLLOW_LIMIT);
        if rest >= FADE_AFTER + FADE_TIME {
            *self = Self::default();
            return 0.0;
        }

        // 低帧率也按预览中的 360 Hz 子步积分，防止阻尼弹簧发散。
        let steps = (dt * 360.0).ceil().max(1.0) as usize;
        let h = dt / steps as f64;
        for _ in 0..steps {
            self.heading.step(self.aim, 240.0, 20.0, h);
            self.lag.step((distance * 0.74).min(85.0), 100.0, 10.0, h);
            self.length.step((speed * 0.135).min(122.0), 100.0, 10.0, h);
        }
        let enter = out((now - start) / 0.16);
        let fade = out((rest - FADE_AFTER) / FADE_TIME);
        let scale = 0.92 + 0.08 * enter - 0.10 * fade;
        let (jab, hit) = punch(rest - 0.26);
        self.pose = Pose {
            angle: self.heading.value as f32,
            gap: (22.0 + self.lag.value.max(-4.0) * 0.52 + jab + 32.0 * (1.0 - enter) + 30.0 * fade)
                as f32,
            extension: (self.length.value * 0.83 - jab * 0.36).clamp(-35.0, 122.0) as f32,
            scale: scale as f32,
            rays: out((rest - 0.12) / 0.16) as f32,
            ray_scale: ((0.89 + hit * 0.25) * scale) as f32,
        };
        enter * (1.0 - fade)
    }
}

fn punch(elapsed: f64) -> (f64, f64) {
    let phase = elapsed / 0.305;
    if !(0.0..2.0).contains(&phase) {
        return (0.0, 0.0);
    }
    let t = phase.fract();
    let wind = out(t / 0.34) * (1.0 - ease((t - 0.30) / 0.30, 0.77, 0.175, 0.0));
    let hit = out((t - 0.42) / 0.21) * (1.0 - ease((t - 0.63) / 0.37, 0.77, 0.175, 0.0));
    (wind * 19.0 - hit * 5.0, hit)
}

fn out(t: f64) -> f64 {
    ease(t, 0.23, 0.32, 1.0)
}

// 两条预览曲线的第二个控制点高度都是 1。
fn ease(x: f64, x1: f64, x2: f64, y1: f64) -> f64 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let cubic = |a, b, t: f64| 3.0 * t * (1.0 - t) * (a * (1.0 - t) + b * t) + t * t * t;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..15 {
        let t = (lo + hi) * 0.5;
        if cubic(x1, x2, t) < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    cubic(y1, 1.0, (lo + hi) * 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_is_invisible_and_stopping_produces_exactly_two_taps() {
        for fps in [30, 60, 144] {
            let dt = 1.0 / f64::from(fps);
            let mut motion = Motion::default();
            assert_eq!(motion.update((80.0, 0.0), dt, 0.0, false), 0.0);
            assert!(motion.update((-50.0, 0.0), dt, dt, true) > 0.0);
            let mut hits = 0;
            let mut striking = false;
            for i in 1..=fps * 2 {
                let rest = f64::from(i) * dt;
                let opacity = motion.update((0.0, 0.0), dt, dt + rest, false);
                assert_eq!(opacity > 0.0, rest < FADE_AFTER + FADE_TIME);
                let p = motion.pose();
                let hit = p.ray_scale > 1.04;
                if hit && !striking {
                    assert!(p.gap < 23.0);
                    hits += 1;
                }
                striking = hit;
            }
            assert_eq!(hits, 2);
        }
    }

    #[test]
    fn repeated_reversals_do_not_restart_or_spin_the_arrow() {
        let mut motion = Motion::default();
        assert!(motion.update((-50.0, 0.0), 0.0, 0.0, true) > 0.0);
        for i in 1..=40 {
            let x = if i % 2 == 0 { -50.0 } else { 50.0 };
            let alpha = motion.update((x, 0.0), 0.1, f64::from(i) * 0.1, true);
            if i > 1 {
                assert_eq!(alpha, 1.0);
            }
            assert_eq!(motion.pose().angle, 0.0);
        }
    }

    #[test]
    fn moving_stretches_the_shaft_and_turns_across_pi_without_spinning() {
        for fps in [30, 60, 144] {
            let mut motion = Motion::default();
            let dt = 1.0 / f64::from(fps);
            for i in 0..=fps * 4 {
                let age = f64::from(i) * dt;
                let dy = if i == 0 { -dt } else { dt };
                let opacity = motion.update((900.0 * dt, dy), dt, age, i == 0);
                let p = motion.pose();
                if age <= 2.0 {
                    assert!(opacity > 0.0);
                    assert!((p.angle - std::f32::consts::PI).abs() < 0.01);
                    assert!((80.0..=122.0).contains(&p.extension));
                } else if age > 3.42 {
                    assert_eq!(opacity, 0.0);
                }
            }
        }
    }
}
