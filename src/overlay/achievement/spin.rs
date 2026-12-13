use std::f64::consts::{FRAC_PI_3, TAU};

const TARGET_RPM: f64 = 477.0;
const MAX_RETREAT: f64 = 12f64.to_radians();
const EPSILON: f64 = 1e-9;

/// 同一次按下共享轨迹采样，圈数、转速和半径稳定度分别判断。
pub(super) struct Spin {
    center: (i32, i32),
    min_radius_sq: f64,
    previous: Option<(f64, f64, f64)>,
    winding: f64,
    laps: u32,
    lap_start: Option<f64>,
    last_rpm: f64,
    new_lap: bool,
    speed: Speed,
    cyclone: bool,
    orbit: Orbit,
    perfect_orbit: bool,
}

impl Spin {
    pub(super) fn new(center: (i32, i32), dpi_scale: f64) -> Self {
        Self {
            center,
            min_radius_sq: (12.0 * dpi_scale).powi(2),
            previous: None,
            winding: 0.0,
            laps: 0,
            lap_start: None,
            last_rpm: 0.0,
            new_lap: false,
            speed: Speed::default(),
            cyclone: false,
            orbit: Orbit::default(),
            perfect_orbit: false,
        }
    }

    pub(super) fn hundred_turns(&self) -> bool {
        self.laps >= 100
    }

    /// 只在松开时检查。完整圈数不会因反转而减少，转满百圈后不能退回 99 圈。
    pub(super) fn if_fc(&self) -> bool {
        self.laps == 99
    }

    pub(super) fn cyclone(&self) -> bool {
        self.cyclone
    }

    pub(super) fn perfect_orbit(&self) -> bool {
        self.perfect_orbit
    }

    pub(super) fn reading(&self, now: f64) -> super::SpinReading {
        // 用最近一整圈的过线时间计算转速。停转时读数平滑回落到零。
        let elapsed = now - self.lap_start.unwrap_or(now);
        let rpm = if self.new_lap {
            self.last_rpm
        } else {
            let idle = (now - self.speed.last_motion - 0.12).max(0.0);
            self.last_rpm.min(60.0 / elapsed.max(0.001)) * (1.0 - idle / 0.35).max(0.0)
        };
        super::SpinReading {
            center: self.center,
            laps: self.laps,
            new_lap: self.new_lap,
            rpm,
            winding: self.winding,
        }
    }

    pub(super) fn sample(&mut self, position: (i32, i32), now: f64) {
        self.new_lap = false;
        let x = f64::from(position.0) - f64::from(self.center.0);
        let y = f64::from(position.1) - f64::from(self.center.1);
        if x * x + y * y < self.min_radius_sq {
            self.previous = None;
            self.break_path();
            return;
        }
        let Some((px, py, before)) = self.previous.replace((x, y, now)) else {
            return;
        };
        let (dx, dy) = (x - px, y - py);
        let length_sq = dx * dx + dy * dy;
        // 帧时钟跳变或长时间丢帧时重置测速，百圈不要求帧率。
        let valid_time = now > before && now - before <= 0.1;
        if !valid_time && (length_sq > 0.0 || now != before) {
            self.speed = Speed::default();
            self.lap_start = None;
            self.last_rpm = 0.0;
        }
        if length_sq == 0.0 {
            return;
        }
        // 两次采样间直接穿过中心时，不把跳变计为半圈。
        let t = (-(px * dx + py * dy) / length_sq).clamp(0.0, 1.0);
        if (px + t * dx).powi(2) + (py + t * dy).powi(2) < self.min_radius_sq {
            self.break_path();
            return;
        }
        let delta = (px * y - py * x).atan2(px * x + py * y);
        if delta != 0.0 && self.winding == 0.0 {
            self.lap_start = Some(before);
        }
        self.winding += delta;
        if self.winding.abs() >= TAU - EPSILON {
            self.laps = self.laps.saturating_add(1);
            self.winding -= TAU.copysign(self.winding);
            self.new_lap = true;
            let crossing = now - (now - before) * (self.winding / delta).clamp(0.0, 1.0);
            let start = self.lap_start.replace(crossing);
            self.last_rpm = start
                .filter(|&t| valid_time && crossing > t)
                .map_or(0.0, |t| 60.0 / (crossing - t));
        }
        if valid_time {
            self.cyclone |= self.speed.advance(delta, before, now);
        }
        if !self.perfect_orbit {
            self.perfect_orbit = self.orbit.advance(delta, px.hypot(py), x.hypot(y), now);
        }
    }

    fn break_path(&mut self) {
        self.winding = 0.0;
        self.lap_start = None;
        self.last_rpm = 0.0;
        self.speed = Speed::default();
        self.orbit = Orbit::default();
    }
}

#[derive(Default)]
struct Orbit {
    min: f64,
    max: f64,
    angle: f64,
    retreat: f64,
    last_motion: f64,
}

impl Orbit {
    fn advance(&mut self, delta: f64, from: f64, to: f64, now: f64) -> bool {
        // 从按下点向外移动到起始半径的过程不计入稳定度。
        if self.angle == 0.0 && delta == 0.0 {
            return false;
        }
        // 整段最大半径与最小半径之比不超过 1.4，避免渐扩的螺旋被当成圆。
        const RATIO: f64 = 1.4;
        let low = from.min(to);
        let high = from.max(to);
        if delta.abs() > FRAC_PI_3 || high > low * RATIO {
            *self = Self::default();
            return false;
        }
        if self.max.max(high) > self.min.min(low) * RATIO
            || !(0.0..=0.4).contains(&(now - self.last_motion))
        {
            *self = Self {
                min: low,
                ..Self::default()
            };
        }
        self.min = self.min.min(low);
        self.max = self.max.max(high);
        self.last_motion = now;
        // 反向抖动扣除已转角度。超过 12° 视为换向，从折返点重新算。
        if self.angle * delta < 0.0 {
            self.retreat += delta.abs();
        } else {
            self.retreat = (self.retreat - delta.abs()).max(0.0);
        }
        self.angle += delta;
        if self.retreat > MAX_RETREAT {
            self.angle = self.retreat.copysign(delta);
            self.retreat = 0.0;
        }
        self.angle.abs() >= 10.0 * TAU - EPSILON
    }
}

#[derive(Default)]
struct Speed {
    direction: f64,
    angle: f64,
    retreat: f64,
    last_motion: f64,
    lap_start: f64,
    laps: u8,
    fast_lap: bool,
}

impl Speed {
    fn advance(&mut self, delta: f64, before: f64, now: f64) -> bool {
        if delta == 0.0 {
            return false;
        }
        // 小幅回摆抵扣角度，明显换向或停住后重新起算，不能拼接多次冲刺。
        self.retreat = (self.retreat - self.direction * delta).max(0.0);
        if self.direction == 0.0 || self.retreat > MAX_RETREAT || now - self.last_motion > 0.1 {
            *self = Self {
                direction: delta.signum(),
                lap_start: before,
                ..Self::default()
            };
        }
        self.last_motion = now;
        self.angle += self.direction * delta;
        if self.angle < TAU - EPSILON {
            return false;
        }
        self.angle = (self.angle - TAU).max(0.0);
        // 在相邻采样间插值出整圈过线时刻，避免帧率影响临界转速。
        let crossing = now - (now - before) * (self.angle / delta.abs());
        // 只认完整一圈的速度。前三圈中任一圈达标即可，之后每圈也可冲刺。
        self.fast_lap |= crossing - self.lap_start <= 60.0 / TARGET_RPM + 1e-6;
        self.lap_start = crossing;
        self.laps = self.laps.saturating_add(1);
        self.laps >= 3 && self.fast_lap
    }
}

#[cfg(test)]
mod tests {
    use super::Spin;

    fn rotate(spin: &mut Spin, start: f64, rpm: f64, turns: usize) -> f64 {
        let direction = rpm.signum() as i32;
        let quarter = 15.0 / rpm.abs();
        let path = [
            (100, 0),
            (0, 100 * direction),
            (-100, 0),
            (0, -100 * direction),
        ];
        for i in 0..=turns * 4 {
            spin.sample(path[i % 4], start + i as f64 * quarter);
        }
        start + turns as f64 * 4.0 * quarter
    }

    #[test]
    fn readout_tracks_each_completed_lap_in_both_directions_and_settles_at_rest() {
        for rpm in [240.0_f64, -500.0] {
            let mut spin = Spin::new((0, 0), 1.0);
            let now = rotate(&mut spin, 0., rpm, 105);
            let state = spin.reading(now);
            assert_eq!(state.laps, 105);
            assert!(state.new_lap);
            assert!((state.rpm - rpm.abs()).abs() < 0.01);
            spin.sample((100, 0), now + 0.01);
            assert!(!spin.reading(now + 0.01).new_lap);
            assert_eq!(spin.reading(now + 0.6).rpm, 0.0);
        }
    }

    #[test]
    fn if_fc_covers_the_99th_completed_lap_only_in_both_directions() {
        // 使用非整分的采样角度，覆盖过线时的浮点误差。
        const STEPS: usize = 37;
        for direction in [-1., 1.] {
            let mut spin = Spin::new((0, 0), 1.5);
            for i in 0..=101 * STEPS {
                let angle = direction * std::f64::consts::TAU * (i % STEPS) as f64 / STEPS as f64;
                let (y, x) = angle.sin_cos();
                spin.sample(
                    ((100. * x).round() as i32, (100. * y).round() as i32),
                    i as f64 / 120.,
                );
                assert_eq!(spin.if_fc(), i / STEPS == 99);
                assert_eq!(spin.hundred_turns(), i / STEPS >= 100);
            }
        }
    }

    #[test]
    fn reversing_or_crossing_the_centre_cannot_restore_if_fc() {
        let mut spin = Spin::new((0, 0), 1.);
        let now = rotate(&mut spin, 0., 120., 99);
        assert!(spin.if_fc());
        let now = rotate(&mut spin, now, -120., 1);
        assert!(spin.hundred_turns() && !spin.if_fc());
        spin.sample((0, 0), now + 0.01);
        rotate(&mut spin, now + 0.02, 120., 2);
        assert!(spin.hundred_turns() && !spin.if_fc());
    }

    #[test]
    fn stable_orbit_in_either_direction_with_realistic_wobble() {
        for (dpi, steps) in [(1.0, 24), (1.25, 42), (2.0, 100)] {
            for direction in [1., -1.] {
                let mut spin = Spin::new((-300, 50), dpi);
                spin.sample((-300, 50), 0.);
                for distance in (20..85).step_by(5) {
                    spin.sample(
                        (-300 + (distance as f64 * dpi) as i32, 50),
                        distance as f64 / 5000.,
                    );
                }
                for i in 0..=10 * steps {
                    let angle = direction * std::f64::consts::TAU * i as f64 / steps as f64;
                    let r = (85. + 9. * (3. * angle).sin()) * dpi;
                    let p = (
                        (r * angle.cos()).round() as i32 - 300,
                        (r * angle.sin()).round() as i32 + 50,
                    );
                    spin.sample(p, 0.02 + i as f64 / 120.);
                    assert_eq!(spin.perfect_orbit(), i == 10 * steps);
                }
                spin.sample((-300, 50), 60.);
                assert!(spin.perfect_orbit());
            }
        }
    }

    #[test]
    fn sparse_corners_uneven_radii_and_direction_changes_break_orbit_only() {
        let mut sparse = Spin::new((0, 0), 1.);
        rotate(&mut sparse, 0., 520., 100);
        assert!(sparse.hundred_turns() && sparse.cyclone());
        assert!(!sparse.perfect_orbit());

        for mode in 0..4 {
            let mut spin = Spin::new((0, 0), 1.);
            for i in 0..=480 {
                let turn = if mode == 0 && i > 240 { 480 - i } else { i };
                let angle = std::f64::consts::TAU * turn as f64 / 40.;
                let mut r = 90.;
                let mut now = i as f64 / 100.;
                if mode == 1 {
                    r += 28. * (4. * angle).sin();
                }
                if mode == 2 {
                    r += 0.22 * i as f64;
                }
                if mode == 3 && i > 240 {
                    now += 0.7;
                }
                spin.sample(((r * angle.cos()) as i32, (r * angle.sin()) as i32), now);
            }
            assert!(!spin.perfect_orbit());
            assert!(spin.laps >= 10);
        }
    }

    #[test]
    fn cyclone_requires_three_laps_but_only_one_at_477_rpm() {
        for dir in [-1.0, 1.0] {
            for sprint in 1..=4 {
                let mut spin = Spin::new((0, 0), 1.5);
                let mut now = 1_800_000_000.0;
                for lap in 1..=4 {
                    let rpm = if lap == sprint { 477.0 } else { 280.0 };
                    now = rotate(&mut spin, now, dir * rpm, 1);
                    assert_eq!(spin.cyclone(), lap >= 3 && lap >= sprint);
                }
                assert!(!spin.hundred_turns());
            }
            let mut slow = Spin::new((0, 0), 1.);
            rotate(&mut slow, 0., dir * 476.0, 5);
            assert!(!slow.cyclone());
        }
    }

    #[test]
    fn fast_quarter_turns_alone_are_not_a_fast_lap() {
        let mut spin = Spin::new((0, 0), 1.);
        let mut now = 0.;
        spin.sample((100, 0), now);
        for _ in 0..4 {
            for (position, dt) in [
                ((0, 100), 0.01),
                ((-100, 0), 0.05),
                ((0, -100), 0.05),
                ((100, 0), 0.05),
            ] {
                now += dt;
                spin.sample(position, now);
            }
        }
        assert_eq!(spin.laps, 4);
        assert!(!spin.cyclone());
    }

    #[test]
    fn slight_wobble_deducts_progress_without_losing_the_fast_lap() {
        let mut spin = Spin::new((0, 0), 1.);
        let t = rotate(&mut spin, 0., 500., 1);
        spin.sample((100, -10), t + 0.01);
        spin.sample((100, 0), t + 0.02);
        let t = rotate(&mut spin, t + 0.02, 300., 1);
        assert!(!spin.cyclone());
        rotate(&mut spin, t, 300., 1);
        assert!(spin.cyclone());
    }

    #[test]
    fn idle_frames_cannot_bridge_a_fast_lap_and_two_later_laps() {
        let mut spin = Spin::new((0, 0), 1.);
        let t = rotate(&mut spin, 0., 520., 1);
        for i in 1..=20 {
            spin.sample((100, 0), t + i as f64 / 100.);
        }
        rotate(&mut spin, t + 0.2, 300., 2);
        assert!(!spin.cyclone());
    }

    #[test]
    fn reversals_centre_crossings_and_pauses_interrupt_speed_only() {
        let mut spin = Spin::new((0, 0), 1.0);
        let now = rotate(&mut spin, 0.0, 600.0, 2);
        let now = rotate(&mut spin, now, -600.0, 2);
        assert!(!spin.cyclone());
        spin.sample((-100, 0), now + 0.01);
        let now = rotate(&mut spin, now + 0.02, -600.0, 2);
        spin.sample((5, 0), now + 0.01);
        let now = rotate(&mut spin, now + 0.02, -600.0, 2);
        let now = rotate(&mut spin, now + 1.0, -600.0, 2);
        assert!(!spin.cyclone());
        let now = rotate(&mut spin, now + 1.0, -180.0, 90);
        assert!(spin.hundred_turns());
        assert!(!spin.cyclone());
        rotate(&mut spin, now, 500.0, 3);
        assert!(spin.cyclone());
    }

    #[test]
    fn a_fast_start_remains_earned_after_a_slow_finish() {
        let mut spin = Spin::new((0, 0), 1.0);
        let now = rotate(&mut spin, 0.0, -520.0, 3);
        spin.sample((0, 0), now + 0.01);
        rotate(&mut spin, now + 1.0, 60.0, 97);
        assert!(spin.cyclone() && spin.hundred_turns());
    }

    #[test]
    fn clock_jumps_cannot_join_short_bursts() {
        for gap in [-0.05, 0.15] {
            let mut spin = Spin::new((0, 0), 1.0);
            let now = rotate(&mut spin, 0.0, 1000.0, 2);
            rotate(&mut spin, now + gap, 1000.0, 1);
            assert!(!spin.cyclone());
        }
    }
}
