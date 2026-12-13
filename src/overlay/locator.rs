//! 快速往复移动时短暂突出光标。只有放大模式会改变主光标的绘制尺寸。
mod arrow;
mod layer;
mod trail;

use super::anim::CursorGeometry;
use crate::settings::LocatorEffect;
use layer::Layer;
use trail::Trail;
use windows_sys::Win32::Foundation::HWND;

const LOCATE_SWEEPS: usize = 4;
const SHAKE_REVERSALS: usize = 10;
const SHAKE_WINDOW_S: f64 = 2.0;

#[derive(Default)]
struct Sweeps {
    direction: f64,
    travel: f64,
    alignment: f64,
    count: usize,
    since: f64,
    // 第一次有效移动只确定方向，后续每次反向越过阈值才算一次晃动。
    ends: [f64; SHAKE_REVERSALS + 1],
}

impl Sweeps {
    fn sample(&mut self, along: f64, across: f64, now: f64) -> bool {
        if now - self.since > 0.22 {
            *self = Self {
                since: now,
                ..Self::default()
            };
        }
        self.travel += along;
        // 从上一次有效换向起统计整段路径，包括越过阈值后仍在延伸的一段。
        // 只在横向偏移不大于主轴路程的 60% 时计数，避免低帧率下把画圈当作晃动。
        self.alignment += along.abs() * 0.60 - across.abs();
        if self.travel * self.direction > 0.0 {
            // 上一趟仍在延伸，反向距离要从最新的折返点算起。
            self.travel = 0.0;
        } else if self.travel.abs() >= 44.0 {
            if self.alignment < 0.0 {
                *self = Self::default();
                return false;
            }
            self.direction = self.travel.signum();
            self.travel = 0.0;
            self.alignment = 0.0;
            self.since = now;
            self.ends.rotate_left(1);
            self.ends[SHAKE_REVERSALS] = now;
            self.count = (self.count + 1).min(self.ends.len());
            return self.count >= LOCATE_SWEEPS;
        }
        false
    }

    fn rapid_shake_completed(&self) -> bool {
        self.count == self.ends.len() && self.since - self.ends[0] <= SHAKE_WINDOW_S
    }
}

#[derive(Default)]
pub(super) struct Locator {
    effect: LocatorEffect,
    layer: Option<Layer>,
    trail: Trail,
    arrow: arrow::Motion,
    previous: Option<((i32, i32), f64, f64)>,
    horizontal: Sweeps,
    vertical: Sweeps,
    last_shake: Option<f64>,
    progress: f64,
}

impl Locator {
    pub(super) fn new(effect: LocatorEffect) -> Self {
        Self {
            effect,
            ..Self::default()
        }
    }

    pub(super) fn effect(&self) -> LocatorEffect {
        self.effect
    }

    pub(super) fn is_showing(&self) -> bool {
        match self.effect {
            LocatorEffect::Magnify => self.progress > 0.0,
            _ => self.layer.is_some(),
        }
    }

    pub(super) fn rapid_shake_completed(&self) -> bool {
        self.horizontal.rapid_shake_completed() || self.vertical.rapid_shake_completed()
    }

    pub(super) fn reset(&mut self) {
        *self = Self::new(self.effect);
    }

    /// now 为秒。关闭、按键按下及覆盖层暂停时均不保留未完成的手势。
    /// 返回值只表示主光标纹理是否需要重新绘制。
    pub(super) fn update(
        &mut self,
        enabled: bool,
        position: (i32, i32),
        dpi: f64,
        now: f64,
    ) -> bool {
        let before = self.progress;
        let magnify = self.effect == LocatorEffect::Magnify;
        if !enabled {
            if self.previous.is_some() {
                self.reset();
            }
            return magnify && before > 0.0;
        }
        if self.effect == LocatorEffect::Trail {
            // 从触发前就采样，这样刚完成晃动就停下仍能看见轨迹。
            self.trail.sample(position, dpi, now);
        }
        let Some(((x, y), scale, time)) = self.previous.replace((position, dpi, now)) else {
            return false;
        };
        let dt = now - time;
        if !(0.0..=0.12).contains(&dt) {
            self.reset();
            return magnify && before > 0.0;
        }
        let dx = (f64::from(position.0) - f64::from(x)) / dpi;
        let dy = (f64::from(position.1) - f64::from(y)) / dpi;
        if scale != dpi || dx * dx + dy * dy > 360.0 * 360.0 {
            self.horizontal = Sweeps::default();
            self.vertical = Sweeps::default();
            if self.effect == LocatorEffect::Arrow {
                self.reset();
                return false;
            }
        } else {
            let horizontal = self.horizontal.sample(dx, dy, now);
            let vertical = self.vertical.sample(dy, dx, now);
            if self.effect == LocatorEffect::Arrow {
                self.progress = self.arrow.update((dx, dy), dt, now, horizontal || vertical);
                return false;
            }
            if horizontal || vertical {
                self.last_shake = Some(now);
            }
        }
        if self.last_shake.is_some_and(|t| now - t < 0.50) {
            self.progress = (before + dt / 0.13).min(1.0);
        } else {
            self.progress = (before - dt / 0.30).max(0.0);
        }
        magnify && self.progress != before
    }

    fn intensity(&self) -> f64 {
        if self.effect == LocatorEffect::Arrow {
            return self.progress;
        }
        self.progress * self.progress * (3.0 - 2.0 * self.progress)
    }

    pub(super) fn present(
        &mut self,
        cursor: HWND,
        position: (i32, i32),
        cursor_height: f64,
        dpi: f64,
        now: f64,
    ) {
        if self.effect == LocatorEffect::Magnify
            || self.progress == 0.0
            || (self.effect == LocatorEffect::Trail && self.trail.is_empty())
        {
            self.layer = None;
            return;
        }
        let Some(mut layer) = self
            .layer
            .take()
            .or_else(|| Layer::new(position, cursor_height))
        else {
            return;
        };
        if layer.present(cursor, self, position, dpi, now) {
            self.layer = Some(layer);
        }
    }

    /// 放大期间画布保持固定，预留任意朝向下的旋转空间。原点沿用光标热点。
    pub(super) fn geometry(&self, base: CursorGeometry) -> CursorGeometry {
        if self.effect != LocatorEffect::Magnify || self.progress == 0.0 {
            return base;
        }
        let peak = (base.cursor_width * 3.0).clamp(64.0, 124.0);
        let t = self.intensity();
        let width = base.cursor_width + (peak - base.cursor_width) * t;
        CursorGeometry {
            cursor_width: width,
            cursor_height: base.cursor_height * width / base.cursor_width,
            window_margin: peak * 2.0,
            window_size: peak * 4.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::anim::geometry_for_width;
    use super::*;
    use std::f64::consts::TAU;

    fn trace(fps: u32, dpi: f64, path: impl Fn(f64) -> (f64, f64)) -> Locator {
        let mut locator = Locator::default();
        for i in 0..=fps {
            let now = f64::from(i) / f64::from(fps);
            let (x, y) = path(now);
            locator.update(true, ((x * dpi) as i32, (y * dpi) as i32), dpi, now);
        }
        locator
    }

    #[test]
    fn ten_reversals_are_timed_from_the_first_sweep_in_a_sliding_window() {
        for extra_ms in [0, 1] {
            let mut sweeps = Sweeps::default();
            for i in 0..=10 {
                let ms = i * 200 + if i == 10 { extra_ms } else { 0 };
                let dx = if i % 2 == 0 { 44.0 } else { -44.0 };
                assert_eq!(
                    sweeps.sample(dx, 0.0, 10.0 + f64::from(ms) / 1000.0),
                    i >= 3
                );
                assert_eq!(sweeps.rapid_shake_completed(), i == 10 && extra_ms == 0);
            }
            // 超过 2 秒的首段滑出窗口，下一次有效换向可以立即补齐。
            sweeps.sample(-44.0, 0.0, 12.15);
            assert!(sweeps.rapid_shake_completed());
        }
    }

    #[test]
    fn rapid_shake_counts_real_reversals_for_every_effect_and_axis() {
        for effect in [
            LocatorEffect::Magnify,
            LocatorEffect::Spotlight,
            LocatorEffect::Crosshair,
            LocatorEffect::Trail,
            LocatorEffect::Arrow,
        ] {
            for (vertical, dpi) in [(false, 1.0), (true, 1.5), (false, 2.0)] {
                let mut locator = Locator::new(effect);
                for i in 0..=11 {
                    let delta = if i % 2 == 0 { 0 } else { (44.0 * dpi) as i32 };
                    let pos = if vertical { (0, delta) } else { (delta, 0) };
                    locator.update(true, pos, dpi, f64::from(i) / 10.0);
                    assert_eq!(locator.progress > 0.0, i >= 4);
                    assert_eq!(locator.rapid_shake_completed(), i == 11);
                }
                locator.update(false, (0, 0), dpi, 1.15);
                assert!(!locator.rapid_shake_completed());
            }
        }
    }

    #[test]
    fn movement_on_different_axes_and_interrupted_shakes_do_not_combine() {
        for (pos, dpi, dt, vertical) in [
            ((0, 0), 1.0, 0.05, true),    // 换成竖向晃动
            ((0, 0), 1.5, 0.05, false),   // 跨 DPI
            ((900, 0), 1.0, 0.05, false), // 瞬移
            ((0, 0), 1.0, 0.3, false),    // 暂停
        ] {
            let mut locator = Locator::default();
            for i in 0..=8 {
                locator.update(true, (80 * (i % 2), 0), 1.0, f64::from(i) / 10.0);
            }
            locator.update(true, pos, dpi, 0.8 + dt);
            for i in 1..=5 {
                let offset = 80 * (i % 2);
                let next = if vertical {
                    (0, offset)
                } else {
                    (pos.0 + offset, 0)
                };
                locator.update(true, next, dpi, 0.8 + dt + f64::from(i) / 10.0);
                assert!(!locator.rapid_shake_completed());
            }
        }
    }

    #[test]
    fn fast_reversals_on_either_axis_work_across_frame_rates_and_dpi() {
        for (fps, dpi) in [(30, 1.0), (60, 1.5), (144, 2.0)] {
            for vertical in [false, true] {
                let mut locator = trace(fps, dpi, |t| {
                    let v = (t * TAU * 4.0).sin() * 80.0;
                    if vertical {
                        (v * 0.1, v)
                    } else {
                        (v, v * 0.1)
                    }
                });
                assert_eq!(locator.progress, 1.0);
                for i in 1..=60 {
                    locator.update(true, (0, 0), dpi, 1.0 + f64::from(i) / 60.0);
                }
                assert_eq!(locator.progress, 0.0);
                assert!(!locator.update(true, (0, 0), dpi, 2.01));
            }
        }
    }

    #[test]
    fn normal_motion_jitter_circles_and_pointer_warps_do_not_trigger() {
        assert_eq!(trace(60, 1.0, |t| (t * 1500.0, 0.0)).progress, 0.0);
        for (frequency, radius) in [(1.0, 100.0), (8.0, 15.0)] {
            assert_eq!(
                trace(60, 1.0, |t| ((t * TAU * frequency).sin() * radius, 0.0)).progress,
                0.0
            );
        }
        for fps in [30, 60, 144] {
            for (radius, frequency) in [(90.0, 4.0), (30.0, 5.0)] {
                let circle = trace(fps, 1.0, |t| {
                    let angle = t * TAU * frequency;
                    (angle.sin() * radius, angle.cos() * radius)
                });
                assert!(circle.last_shake.is_none());
            }
        }
        assert_eq!(
            trace(60, 1.0, |t| ((t * TAU * 5.0).sin().signum() * 600.0, 0.0)).progress,
            0.0
        );
    }

    #[test]
    fn disabling_or_pressing_cancels_the_gesture_and_restores_original_geometry() {
        let mut locator = trace(60, 1.0, |t| ((t * TAU * 4.0).sin() * 80.0, 0.0));
        let base = geometry_for_width(30.0);
        assert_eq!(locator.geometry(base).cursor_width, 90.0);
        assert!(locator.update(false, (0, 0), 1.0, 1.01));
        assert_eq!(locator.geometry(base).cursor_width, 30.0);
        assert!(!locator.update(true, (100, 0), 1.0, 1.02));
    }

    #[test]
    fn auxiliary_effects_keep_hotspot_and_cancel_on_pause() {
        for effect in [
            LocatorEffect::Spotlight,
            LocatorEffect::Crosshair,
            LocatorEffect::Trail,
            LocatorEffect::Arrow,
        ] {
            let mut locator = Locator::new(effect);
            let base = geometry_for_width(30.0);
            for i in 0..=60 {
                let now = f64::from(i) / 60.0;
                let x = ((now * TAU * 4.0).sin() * 80.0) as i32;
                assert!(!locator.update(true, (x, 0), 1.0, now));
            }
            assert_eq!(locator.intensity(), 1.0);
            assert_eq!(locator.geometry(base).cursor_width, base.cursor_width);
            assert_eq!(locator.geometry(base).window_margin, base.window_margin);
            assert_eq!(!locator.trail.is_empty(), effect == LocatorEffect::Trail);
            locator.update(false, (0, 0), 1.0, 1.01);
            assert_eq!(locator.effect(), effect);
            assert!(locator.trail.is_empty());
            assert_eq!(locator.intensity(), 0.0);
            assert!(locator.last_shake.is_none());
        }
    }

    #[test]
    fn animated_canvas_is_constant_and_holds_the_rotated_cursor() {
        for width in [16.0, 30.0, 64.0] {
            let base = geometry_for_width(width);
            let locator = Locator {
                progress: 1.0,
                ..Default::default()
            };
            let peak = locator.geometry(base);
            let radius = peak.cursor_width.hypot(peak.cursor_height) * 1.1;
            assert!(peak.window_margin > radius && peak.window_margin + radius < peak.window_size);
            let partial = Locator {
                progress: 0.25,
                ..locator
            }
            .geometry(base);
            assert_eq!(partial.window_size, peak.window_size);
            assert_eq!(partial.window_margin, peak.window_margin);
            assert!(partial.cursor_width > width && partial.cursor_width < peak.cursor_width);
        }
    }
}
