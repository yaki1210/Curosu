//! 光标动画状态机。经典动画与 osu!lazer 动画共用悬停、缩放和发光逻辑。

use crate::log::log;
use crate::settings::AnimationStyle;

/// 基础尺寸常量（与 C# 一致）。
pub const BASE_CURSOR_WIDTH: f64 = 30.0;
pub const BASE_CURSOR_HEIGHT: f64 = 42.5;
pub const POINTER_ANGLE: f64 = 24.3;
pub const BASE_WINDOW_SIZE: f64 = 160.0;
pub const BASE_WINDOW_MARGIN: f64 = 64.0;
pub const MIN_CURSOR_WIDTH: f64 = 16.0;
pub const MAX_CURSOR_WIDTH: f64 = 64.0;
const SETTLE_POSITION_EPSILON: f64 = 0.0008;
const SETTLE_VELOCITY_EPSILON: f64 = 0.01;
// Rotation behaviour adapted from ppy/osu and ppy/osu-framework (MIT).
// Copyright (c) ppy Pty Ltd <contact@ppy.sh>. See THIRD_PARTY_NOTICES.md.
const DRAG_DURATION: f64 = 0.120;
const LAZER_DRAG_THRESHOLD: f64 = 80.0;
const LAZER_ORIGIN_RADIUS: f64 = 60.0;
// 以 60 Hz 屏幕、双线程 Limit2x 的 240 Hz 逻辑更新作为固定参照。
// 只换算旋转中心的位移，不改变桌面绘制频率。
const LAZER_REFERENCE_HZ: f64 = 240.0;
const LAZER_ORIGIN_STEP: f64 = 0.04 / (1000.0 / LAZER_REFERENCE_HZ);
const CLASSIC_DRAG_FOLLOW_RATE: f64 = 16.0;
const CLASSIC_SPIN_DURATION: f64 = 0.5;
const CLASSIC_SPIN_ANGLE: f64 = 3.0 * 360.0;

/// 由光标宽度推导的几何尺寸。
#[derive(Debug, Clone, Copy)]
pub struct CursorGeometry {
    pub cursor_width: f64,
    pub cursor_height: f64,
    pub window_size: f64,
    pub window_margin: f64,
}

pub fn geometry_for_width(width: f64) -> CursorGeometry {
    let w = width.clamp(MIN_CURSOR_WIDTH, MAX_CURSOR_WIDTH);
    CursorGeometry {
        cursor_width: w,
        cursor_height: w * (BASE_CURSOR_HEIGHT / BASE_CURSOR_WIDTH),
        window_size: w * (BASE_WINDOW_SIZE / BASE_CURSOR_WIDTH),
        window_margin: w * (BASE_WINDOW_MARGIN / BASE_CURSOR_WIDTH),
    }
}

/// osu-framework DefaultEasingFunction.OutElasticQuarter。
fn elastic_out(t: f64) -> f64 {
    let c = 2.0 * std::f64::consts::PI / 0.3;
    let offset = 2.0f64.powf(-10.0) * ((0.25 - 0.075) * c).sin();
    2.0f64.powf(-10.0 * t) * ((0.25 * t - 0.075) * c).sin() + 1.0 - offset * t
}

fn classic_elastic_out(t: f64) -> f64 {
    2.0f64.powf(-10.0 * t) * ((0.5 * t - 0.075) * 20.943951023931955).sin() + 1.0
        - 0.0004882812499999998 * t
}

/// 将角度归一化到 [-180, 180]。
pub fn normalize_angle(degrees: f64) -> f64 {
    let mut d = degrees % 360.0;
    if d > 180.0 {
        d -= 360.0;
    } else if d < -180.0 {
        d += 360.0;
    }
    d
}

/// 拖动时的目标角度。
pub fn drag_angle(dx: f64, dy: f64) -> f64 {
    (-dx).atan2(dy).to_degrees() + POINTER_ANGLE
}

/// 按下点固定用于启动拖动，浮动中心只影响箭头朝向。两者都用屏幕物理坐标。
pub(super) struct DragOrigin {
    pressed_at: (f64, f64),
    center: (f64, f64),
    last_position: (i32, i32),
    offset_at_move: (f64, f64),
}

impl DragOrigin {
    pub(super) fn new(position: (i32, i32)) -> Self {
        let pressed_at = (f64::from(position.0), f64::from(position.1));
        Self {
            pressed_at,
            center: pressed_at,
            last_position: position,
            offset_at_move: (0.0, 0.0),
        }
    }

    pub(super) fn update(
        &mut self,
        anim: &mut CursorAnim,
        dt: f64,
        position: (i32, i32),
        dpi: f64,
        cursor_width: f64,
    ) {
        if !anim.mouse_down {
            anim.update(dt, 0.0, 0.0);
            return;
        }
        let (x, y) = (f64::from(position.0), f64::from(position.1));
        if !anim.drag_active {
            let threshold = match anim.style() {
                AnimationStyle::Lazer => LAZER_DRAG_THRESHOLD,
                AnimationStyle::Classic => cursor_width,
            };
            // 慢拖时中心也在追赶，不能让它把启动门槛一起往前推。
            anim.drag_active =
                (x - self.pressed_at.0).hypot(y - self.pressed_at.1) > threshold * dpi;
        }
        let (dx, dy) = (x - self.center.0, y - self.center.1);
        // 对应 OnMouseMove。停住时继续上次的 120 ms 转向，不随中心漂移反复重启。
        if position != self.last_position {
            self.last_position = position;
            self.offset_at_move = (dx, dy);
        }
        anim.update(dt, self.offset_at_move.0, self.offset_at_move.1);

        if anim.style() == AnimationStyle::Lazer {
            let distance = dx.hypot(dy);
            let radius = LAZER_ORIGIN_RADIUS * dpi;
            if distance > radius {
                // 将参考步长按实际经过时间复合，避免低帧率下追赶变慢或越过停止半径。
                let follow = 1.0 - (1.0 - LAZER_ORIGIN_STEP).powf(dt * LAZER_REFERENCE_HZ);
                let amount = follow.min(1.0 - radius / distance);
                self.center.0 += dx * amount;
                self.center.1 += dy * amount;
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ClassicSpin {
    start_angle: f64,
    elapsed: f64,
}

/// 光标动画状态。
#[derive(Debug, Clone, Copy)]
pub struct CursorAnim {
    pub angle: f64,
    pub angle_velocity: f64,
    pub scale_value: f64,
    pub scale_velocity: f64,
    pub additive_opacity: f64,
    pub opacity_velocity: f64,

    pub mouse_down: bool,
    pub drag_active: bool,
    pub pointer_hover: bool,
    /// 鼠标停在可调整大小的窗口边框时的静止朝向；按下后立即清空，
    /// 让现有拖动/回弹旋转逻辑接管。
    pub resize_angle: Option<f64>,
    style: AnimationStyle,
    classic_spin: Option<ClassicSpin>,
    pub elastic_returning: bool,
    elastic_start_angle: f64,
    elastic_duration: f64,
    elastic_elapsed: f64,
    drag_target_angle: f64,
    drag_start_angle: f64,
    drag_elapsed: f64,
    last_drag_offset: Option<(f64, f64)>,
    last_classic_drag_angle: Option<f64>,
}

impl Default for CursorAnim {
    fn default() -> Self {
        Self {
            angle: 0.0,
            angle_velocity: 0.0,
            scale_value: 1.0,
            scale_velocity: 0.0,
            additive_opacity: 0.0,
            opacity_velocity: 0.0,
            mouse_down: false,
            drag_active: false,
            pointer_hover: false,
            resize_angle: None,
            style: AnimationStyle::default(),
            classic_spin: None,
            elastic_returning: false,
            elastic_start_angle: 0.0,
            elastic_duration: 0.2,
            elastic_elapsed: 0.0,
            drag_target_angle: 0.0,
            drag_start_angle: 0.0,
            drag_elapsed: 0.0,
            last_drag_offset: None,
            last_classic_drag_angle: None,
        }
    }
}

impl CursorAnim {
    /// 判断这一帧是否真的需要重新栅格化。光标移动时只移动分层窗口，
    /// 不重复绘制相同位图，避免空闲状态持续占用 CPU。
    pub fn visual_changed_from(&self, previous: &Self) -> bool {
        (self.angle - previous.angle).abs() > 0.0001
            || (self.scale_value - previous.scale_value).abs() > 0.0001
            || (self.additive_opacity - previous.additive_opacity).abs() > 0.0001
    }

    /// 按下：开始缩放/发光，准备拖动。
    pub fn begin_press(&mut self, style: AnimationStyle) {
        // 锁定本次手势的模式，切换设置不会中断进行中的拖动或回弹。
        self.style = style;
        self.classic_spin = None;
        self.elastic_returning = false;
        // resize_angle 在按下期间保持（角度逻辑按下/未按下共用，仅叠粉与缩放）。
        self.mouse_down = true;
        self.drag_active = false;
        self.drag_target_angle = self.angle;
        self.drag_start_angle = self.angle;
        self.drag_elapsed = 0.0;
        self.last_drag_offset = None;
        self.last_classic_drag_angle = None;
    }

    pub fn style(&self) -> AnimationStyle {
        self.style
    }

    pub fn is_idle(&self) -> bool {
        !self.mouse_down && self.classic_spin.is_none() && !self.elastic_returning
            && self.scale_value == 1.0 && self.additive_opacity == 0.0
    }

    /// 全部按钮抬起后按本次手势的模式回正。
    pub fn end_press(&mut self) {
        if !self.mouse_down {
            return;
        }
        match self.style {
            AnimationStyle::Lazer => self.start_elastic_return_from(self.angle),
            AnimationStyle::Classic if self.drag_active && self.angle.abs() >= 0.5 => {
                self.classic_spin = Some(ClassicSpin {
                    start_angle: self.angle,
                    elapsed: 0.0,
                });
                self.angle_velocity = 0.0;
            }
            AnimationStyle::Classic => {}
        }
        self.mouse_down = false;
        self.drag_active = false;
    }

    fn start_elastic_return_from(&mut self, start_angle: f64) {
        self.elastic_start_angle = start_angle;
        self.elastic_duration = match self.style {
            AnimationStyle::Lazer => 0.4 * (0.5 + (start_angle / 960.0).abs()),
            AnimationStyle::Classic => 0.42 * (1.0 + (start_angle / 720.0).abs()),
        };
        self.elastic_elapsed = 0.0;
        self.elastic_returning = true;
        self.angle_velocity = 0.0;
        log(&format!(
            "elastic release: start_angle={:.1} duration={:.2}s",
            self.elastic_start_angle, self.elastic_duration
        ));
    }

    fn update_elastic_return(&mut self, dt: f64) {
        self.elastic_elapsed += dt;
        let t = (self.elastic_elapsed / self.elastic_duration).min(1.0);
        let progress = match self.style {
            AnimationStyle::Lazer => elastic_out(t),
            AnimationStyle::Classic => classic_elastic_out(t),
        };
        self.angle = self.elastic_start_angle * (1.0 - progress);
        if t >= 1.0 {
            self.angle = 0.0;
            self.elastic_returning = false;
            self.angle_velocity = 0.0;
        }
    }

    fn update_classic_spin(&mut self, mut spin: ClassicSpin, dt: f64) {
        spin.elapsed += dt;
        let t = (spin.elapsed / CLASSIC_SPIN_DURATION).min(1.0);
        self.angle = spin.start_angle + CLASSIC_SPIN_ANGLE * (1.0 - (1.0 - t).powi(2));
        if spin.elapsed < CLASSIC_SPIN_DURATION {
            self.classic_spin = Some(spin);
        } else {
            self.classic_spin = None;
            self.angle = normalize_angle(self.angle);
            if self.angle.abs() >= 0.5 {
                self.start_elastic_return_from(self.angle);
            }
        }
    }

    fn settle(value: &mut f64, velocity: &mut f64, target: f64) {
        if (*value - target).abs() < SETTLE_POSITION_EPSILON
            && velocity.abs() < SETTLE_VELOCITY_EPSILON
        {
            *value = target;
            *velocity = 0.0;
        }
    }

    /// 对齐 lazer OnMouseMove：相对于当前显示角度选择最短路径，120ms OutQuint。
    fn update_lazer_drag(&mut self, dt: f64, dx: f64, dy: f64) -> f64 {
        // At the centre lazer skips a new rotation, but the previous transform continues.
        if (dx != 0.0 || dy != 0.0) && self.last_drag_offset != Some((dx, dy)) {
            self.drag_start_angle = self.angle;
            self.drag_target_angle = self.angle + normalize_angle(drag_angle(dx, dy) - self.angle);
            self.drag_elapsed = 0.0;
            self.last_drag_offset = Some((dx, dy));
        }
        self.drag_elapsed += dt;
        let t = (self.drag_elapsed / DRAG_DURATION).min(1.0);
        self.drag_start_angle
            + (self.drag_target_angle - self.drag_start_angle) * (1.0 - (1.0 - t).powi(5))
    }

    fn update_classic_drag(&mut self, dt: f64, dx: f64, dy: f64) -> f64 {
        let raw_angle = drag_angle(dx, dy);
        // 连续展开角度，跨过 ±180° 时保留绕圈累计量。
        self.drag_target_angle = match self.last_classic_drag_angle.replace(raw_angle) {
            Some(previous) => self.drag_target_angle + normalize_angle(raw_angle - previous),
            None => self.angle + normalize_angle(raw_angle - self.angle),
        };
        let follow = (dt * CLASSIC_DRAG_FOLLOW_RATE).clamp(0.0, 1.0);
        self.angle + (self.drag_target_angle - self.angle) * follow
    }

    /// 更新一帧（dt 秒）。
    pub fn update(&mut self, dt: f64, drag_dx: f64, drag_dy: f64) {
        let (target_scale, target_additive, new_angle) = if self.mouse_down {
            if self.drag_active {
                let a = match self.style {
                    AnimationStyle::Lazer => self.update_lazer_drag(dt, drag_dx, drag_dy),
                    AnimationStyle::Classic => self.update_classic_drag(dt, drag_dx, drag_dy),
                };
                (0.9, 1.0, a)
            } else {
                // 按下未拖动：角度不因按下而改变——仍由独立逻辑
                // （边框方向 > 悬停竖直 > 默认 0°）收敛，仅叠加粉色与缩放。
                let target_angle = self.resize_angle.unwrap_or_else(|| {
                    if self.pointer_hover {
                        POINTER_ANGLE
                    } else {
                        0.0
                    }
                });
                let delta = normalize_angle(target_angle - self.angle);
                self.angle_velocity += (240.0 * delta - 20.0 * self.angle_velocity) * dt;
                let a = self.angle + self.angle_velocity * dt;
                (0.9, 1.0, a)
            }
        } else if let Some(spin) = self.classic_spin {
            self.update_classic_spin(spin, dt);
            (1.0, 0.0, self.angle)
        } else if self.elastic_returning {
            self.update_elastic_return(dt);
            (1.0, 0.0, self.angle)
        } else {
            // 边框方向优先于普通链接悬停；没有边框方向时保留原版手型角度。
            // 悬停只改为竖直朝向、不发光（默认颜色），粉色仅在按下时出现。
            let target_angle = self.resize_angle.unwrap_or_else(|| {
                if self.pointer_hover {
                    POINTER_ANGLE
                } else {
                    0.0
                }
            });
            let delta = normalize_angle(target_angle - self.angle);
            self.angle_velocity += (240.0 * delta - 20.0 * self.angle_velocity) * dt;
            let a = self.angle + self.angle_velocity * dt;
            (1.0, 0.0, a)
        };
        self.angle = new_angle;

        self.scale_velocity +=
            (240.0 * (target_scale - self.scale_value) - 20.0 * self.scale_velocity) * dt;
        self.scale_value += self.scale_velocity * dt;
        self.opacity_velocity +=
            (160.0 * (target_additive - self.additive_opacity) - 18.0 * self.opacity_velocity) * dt;
        self.additive_opacity += self.opacity_velocity * dt;

        self.scale_value = self.scale_value.clamp(0.8, 1.1);
        self.additive_opacity = self.additive_opacity.clamp(0.0, 1.0);

        let target_angle = if self.mouse_down {
            if self.drag_active {
                self.drag_target_angle
            } else {
                // 按下未拖动：与非按下一致（边框 > 悬停 > 默认 0°）
                self.resize_angle.unwrap_or_else(|| {
                    if self.pointer_hover {
                        POINTER_ANGLE
                    } else {
                        0.0
                    }
                })
            }
        } else if !self.elastic_returning && self.classic_spin.is_none() {
            self.resize_angle.unwrap_or_else(|| {
                if self.pointer_hover {
                    POINTER_ANGLE
                } else {
                    0.0
                }
            })
        } else {
            self.angle
        };
        if !self.elastic_returning && self.classic_spin.is_none() {
            Self::settle(&mut self.angle, &mut self.angle_velocity, target_angle);
        }
        Self::settle(
            &mut self.scale_value,
            &mut self.scale_velocity,
            target_scale,
        );
        Self::settle(
            &mut self.additive_opacity,
            &mut self.opacity_velocity,
            target_additive,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{AnimationStyle, CursorAnim, DragOrigin};

    #[test]
    fn slow_circles_aim_back_along_the_path_at_both_timer_intervals() {
        for direction in [-1.0, 1.0] {
            let mut angles = Vec::new();
            for (dt, steps) in [(0.010, 400), (0.016, 250), (1.0 / 240.0, 960)] {
                let mut anim = CursorAnim::default();
                let mut origin = DragOrigin::new((0, 0));
                anim.begin_press(AnimationStyle::Lazer);
                for i in 0..=3 * steps {
                    let t = direction * std::f64::consts::TAU * i as f64 / steps as f64;
                    let pos = (
                        (120.0 * t.cos()).round() as i32,
                        (120.0 * t.sin()).round() as i32,
                    );
                    origin.update(&mut anim, dt, pos, 1.0, 30.0);
                }
                // 光标在圆的最右端。顺时针时参考点应落在左上方，逆时针时在左下方。
                assert!(origin.center.0 > 60.0 && origin.center.1 * direction < -40.0);
                let inward = super::drag_angle(120.0, 0.0);
                let angle = direction * super::normalize_angle(anim.angle - inward);
                assert!((50.0..60.0).contains(&angle), "dt={dt}, angle={angle}");
                angles.push(angle);
            }
            assert!((angles[0] - angles[1]).abs() < 2.0, "{angles:?}");
            assert!((angles[0] - angles[2]).abs() < 2.0, "{angles:?}");
        }
    }

    #[test]
    fn slow_drag_starts_from_press_and_settles_without_restarting_rotation() {
        for scale in [1, 2] {
            let mut anim = CursorAnim::default();
            let mut origin = DragOrigin::new((-500, 70));
            anim.begin_press(AnimationStyle::Lazer);
            let pos = |x| (-500 + x * scale, 70);
            for x in 1..=80 {
                origin.update(&mut anim, 0.05, pos(x), scale as f64, 30.0);
                assert!(!anim.drag_active);
                if x <= 60 {
                    assert_eq!(origin.center, (-500.0, 70.0));
                }
            }
            assert!(origin.center.0 > -500.0);
            origin.update(&mut anim, 0.01, pos(81), scale as f64, 30.0);
            assert!(anim.drag_active);
            for _ in 0..12 {
                origin.update(&mut anim, 0.01, pos(240), scale as f64, 30.0);
            }
            assert!((anim.angle - super::drag_angle(1.0, 0.0)).abs() < 1e-8);
            for _ in 0..100 {
                origin.update(&mut anim, 0.016, pos(240), scale as f64, 30.0);
            }
            assert!((origin.center.0 - f64::from(pos(180).0)).abs() < 1e-8);
        }
    }

    #[test]
    fn classic_drag_keeps_the_original_center_and_width_threshold() {
        let mut anim = CursorAnim::default();
        let mut origin = DragOrigin::new((100, 20));
        anim.begin_press(AnimationStyle::Classic);
        origin.update(&mut anim, 0.01, (160, 20), 2.0, 30.0);
        assert!(!anim.drag_active);
        origin.update(&mut anim, 0.01, (161, 20), 2.0, 30.0);
        assert!(anim.drag_active);
        for _ in 0..100 {
            origin.update(&mut anim, 0.016, (600, 120), 2.0, 30.0);
        }
        assert_eq!(origin.center, (100.0, 20.0));
    }

    #[test]
    fn classic_drag_accumulates_rotation_then_spins_three_turns() {
        let mut anim = CursorAnim::default();
        anim.begin_press(AnimationStyle::Classic);
        anim.drag_active = true;
        for (dx, dy) in [(0.0, -100.0), (100.0, 0.0), (0.0, 100.0), (-100.0, 0.0), (0.0, -100.0)] {
            for _ in 0..30 {
                anim.update(1.0 / 60.0, dx, dy);
            }
        }
        assert!(anim.angle > 180.0);
        let start_angle = anim.angle;
        anim.end_press();
        anim.update(0.25, 0.0, 0.0);
        assert!((anim.angle - (start_angle + 810.0)).abs() < 1e-8);
        anim.update(0.25, 0.0, 0.0);
        assert!((anim.angle - super::normalize_angle(start_angle + 1080.0)).abs() < 1e-8);
        assert!(anim.classic_spin.is_none());
        assert!(anim.elastic_returning);
        for _ in 0..120 {
            anim.update(1.0 / 60.0, 0.0, 0.0);
        }
        assert_eq!(anim.angle, 0.0);
    }

    #[test]
    fn a_new_press_switches_styles_without_carrying_the_previous_spin() {
        let mut anim = CursorAnim::default();
        anim.begin_press(AnimationStyle::Classic);
        anim.angle = 200.0;
        anim.end_press();
        assert!(anim.classic_spin.is_none(), "a click must not spin");

        anim.begin_press(AnimationStyle::Classic);
        anim.drag_active = true;
        anim.end_press();
        assert!(anim.classic_spin.is_some());
        anim.update(0.1, 0.0, 0.0);

        let angle = anim.angle;
        anim.begin_press(AnimationStyle::Lazer);
        assert_eq!(anim.angle, angle);
        assert!(anim.classic_spin.is_none());
        anim.end_press();
        assert!(anim.elastic_returning);
        assert_eq!(anim.elastic_start_angle, angle);
    }

    #[test]
    fn idle_animation_settles_without_perpetual_drift() {
        let mut anim = CursorAnim::default();
        for _ in 0..120 {
            anim.update(1.0 / 60.0, 0.0, 0.0);
        }
        let settled = anim;
        anim.update(1.0 / 60.0, 0.0, 0.0);
        assert_eq!(anim.angle, 0.0);
        assert_eq!(anim.scale_value, 1.0);
        assert_eq!(anim.additive_opacity, 0.0);
        assert!(!anim.visual_changed_from(&settled));
    }

    #[test]
    fn hand_hover_keeps_vertical_angle_without_glow() {
        let mut anim = CursorAnim::default();
        anim.pointer_hover = true;
        for _ in 0..120 {
            anim.update(1.0 / 60.0, 0.0, 0.0);
        }
        // 悬停：保持竖直角度、不加粉光（默认颜色）
        assert_eq!(anim.angle, super::POINTER_ANGLE);
        assert_eq!(anim.additive_opacity, 0.0);

        let settled = anim;
        anim.update(1.0 / 60.0, 0.0, 0.0);
        assert!(!anim.visual_changed_from(&settled));
    }

    #[test]
    fn press_keeps_angle_logic_with_glow() {
        let mut anim = CursorAnim::default();
        anim.pointer_hover = true;
        anim.resize_angle = Some(180.0);
        for _ in 0..120 {
            anim.update(1.0 / 60.0, 0.0, 0.0);
        }
        assert!((anim.angle - 180.0).abs() < 0.1, "边框角度未收敛: {}", anim.angle);

        // 按下不改变角度：仍向边框方向收敛，仅叠加粉色与缩放。
        anim.begin_press(AnimationStyle::Lazer);
        anim.drag_active = false;
        for _ in 0..60 {
            anim.update(1.0 / 60.0, 0.0, 0.0);
        }
        assert!(
            (anim.angle - 180.0).abs() < 0.1,
            "按下后角度未保持边框方向: {}",
            anim.angle
        );
        assert!(anim.additive_opacity > 0.0, "按下应显示粉色发光");
        assert!(anim.scale_value < 1.0, "按下应缩小");

        // 开始拖动后由拖动方向接管。
        anim.drag_active = true;
        for _ in 0..30 {
            anim.update(1.0 / 60.0, 40.0, 20.0);
        }
        assert!(
            (anim.angle - 180.0).abs() > 0.5,
            "拖动应接管角度: {}",
            anim.angle
        );
    }

    #[test]
    fn press_drag_and_release_follow_original_sequence() {
        let mut anim = CursorAnim::default();
        anim.begin_press(AnimationStyle::Lazer);
        anim.update(1.0 / 60.0, 0.0, 0.0);
        assert!(anim.mouse_down);
        assert!(anim.additive_opacity > 0.0);
        assert!(anim.scale_value < 1.0);

        anim.drag_active = true;
        for _ in 0..30 {
            anim.update(1.0 / 60.0, 40.0, 20.0);
        }
        assert!(anim.angle.abs() > 0.5);

        anim.end_press();
        assert!(anim.elastic_returning);
        for _ in 0..120 {
            anim.update(1.0 / 60.0, 40.0, 20.0);
        }
        assert!(!anim.mouse_down);
        assert!(!anim.elastic_returning);
        assert_eq!(anim.angle, 0.0);
        assert_eq!(anim.scale_value, 1.0);
        assert_eq!(anim.additive_opacity, 0.0);
    }

    #[test]
    fn drag_angle_accumulates_across_atan2_branch() {
        let mut anim = CursorAnim::default();
        anim.begin_press(AnimationStyle::Lazer);
        anim.drag_active = true;

        // 顺着按下点周围转一圈。每个方向保持若干帧，模拟真实拖动
        // 时动画追随目标角度，而不是测试瞬间跳转。
        for (dx, dy) in [
            (0.0, -100.0),
            (100.0, 0.0),
            (0.0, 100.0),
            (-100.0, 0.0),
            (0.0, -100.0),
        ] {
            for _ in 0..30 {
                anim.update(1.0 / 60.0, dx, dy);
            }
        }

        // 如果把 atan2 的主值直接当作目标，最后会回到约 -155.7°；
        // 最短路径相对于当前角度展开后，应保留完整一圈，角度超过 180°。
        assert!(anim.angle > 180.0, "累计角度未跨过一圈: {}", anim.angle);

        anim.end_press();
        assert!(anim.elastic_returning);
    }

    #[test]
    fn release_preserves_winding_and_uses_lazer_duration() {
        for angle in [200.0, -200.0, 3600.0, -3600.0, 36000.0] {
            let mut anim = CursorAnim::default();
            anim.begin_press(AnimationStyle::Lazer);
            anim.drag_active = true;
            anim.angle = angle;
            anim.end_press();
            let duration = 0.4 * (0.5 + (angle / 960.0).abs());
            assert_eq!(anim.angle, angle, "release must not normalize or add turns");
            assert_eq!(anim.elastic_duration, duration);
            anim.update(duration * 0.1, 0.0, 0.0);
            assert!((anim.angle - angle * (1.0 - super::elastic_out(0.1))).abs() < 1e-8);
            anim.update(duration, 0.0, 0.0);
            assert_eq!(anim.angle, 0.0);
            assert!(!anim.elastic_returning);
        }
    }

    #[test]
    fn drag_uses_shortest_path_and_finishes_in_120ms() {
        let mut anim = CursorAnim::default();
        anim.begin_press(AnimationStyle::Lazer);
        anim.drag_active = true;
        anim.angle = 350.0;
        let target = 350.0 + super::normalize_angle(super::drag_angle(0.0, 100.0) - 350.0);
        anim.update(0.06, 0.0, 100.0);
        assert!((anim.angle - (350.0 + (target - 350.0) * (1.0 - 0.5f64.powi(5)))).abs() < 1e-8);
        // Returning to the origin must not cancel the transform already in flight.
        anim.update(0.06, 0.0, 0.0);
        assert!((anim.angle - target).abs() < 1e-8);
    }

    #[test]
    fn press_interrupts_return_without_angle_jump() {
        let mut anim = CursorAnim::default();
        anim.begin_press(AnimationStyle::Lazer);
        anim.angle = -1080.0;
        anim.end_press();
        anim.update(0.05, 0.0, 0.0);
        let angle = anim.angle;
        anim.begin_press(AnimationStyle::Lazer);
        assert!(!anim.elastic_returning);
        assert_eq!(anim.angle, angle);
    }

    #[test]
    fn return_timing_is_independent_of_frame_rate() {
        for fps in [30.0, 60.0, 144.0] {
            let mut anim = CursorAnim::default();
            anim.begin_press(AnimationStyle::Lazer);
            anim.angle = 3600.0;
            anim.end_press();
            let dt = 1.0 / fps;
            let mut elapsed = 0.0;
            while anim.elastic_returning && elapsed < 2.0 {
                anim.update(dt, 0.0, 0.0);
                elapsed += dt;
            }
            assert!(!anim.elastic_returning);
            assert_eq!(anim.angle, 0.0);
            assert!((elapsed - 1.7).abs() <= dt + 1e-9);
        }
    }

    /// OutElasticQuarter 必须从 0 开始（否则释放瞬间角度跳变），
    /// 且回弹允许小幅越过终点。
    #[test]
    fn elastic_out_starts_at_zero() {
        let v0 = super::elastic_out(0.0);
        assert!(v0.abs() < 0.01, "elastic_out(0)={v0}");
        let mut max_value = 0.0f64;
        let mut t = 0.0f64;
        while t <= 1.0 {
            let v = super::elastic_out(t);
            if v > max_value {
                max_value = v;
            }
            t += 0.001;
        }
        assert!(
            max_value > 1.0,
            "elastic_out 未产生原版回弹过冲: max={max_value}"
        );
    }
}
