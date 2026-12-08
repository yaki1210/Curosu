use crate::log::log;
use crate::settings::settings_path;
use std::f64::consts::TAU;
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;

const TARGET_LAPS: u32 = 100;
const MARKER: &str = "lazer-100-turns.unlocked";

pub(super) enum HundredTurns {
    Locked,
    Tracking(Turns),
    WaitingForReturn,
    Unlocked,
}

impl HundredTurns {
    pub fn load() -> Self {
        if settings_path().with_file_name(MARKER).is_file() {
            Self::Unlocked
        } else {
            Self::Locked
        }
    }

    pub fn begin(&mut self, center: (i32, i32), dpi_scale: f64) {
        if matches!(self, Self::Locked | Self::Tracking(_)) {
            *self = Self::Tracking(Turns {
                center,
                min_radius: 12.0 * dpi_scale,
                previous: None,
                winding: 0.0,
                laps: 0,
            });
        }
    }

    pub fn sample(&mut self, position: (i32, i32)) {
        if let Self::Tracking(turns) = self {
            turns.sample(position);
        }
    }

    pub fn release(&mut self) {
        if let Self::Tracking(turns) = self {
            *self = if turns.laps >= TARGET_LAPS {
                Self::WaitingForReturn
            } else {
                Self::Locked
            };
        }
    }

    pub fn cancel_tracking(&mut self) {
        if matches!(self, Self::Tracking(_)) {
            *self = Self::Locked;
        }
    }

    pub fn finish_return(&mut self, animation_finished: bool) -> bool {
        if animation_finished && matches!(self, Self::WaitingForReturn) {
            *self = Self::Unlocked;
            true
        } else {
            false
        }
    }
}

pub(super) struct Turns {
    center: (i32, i32),
    min_radius: f64,
    previous: Option<(f64, f64)>,
    winding: f64,
    laps: u32,
}

impl Turns {
    fn sample(&mut self, position: (i32, i32)) {
        if self.laps >= TARGET_LAPS {
            return;
        }
        let x = f64::from(position.0) - f64::from(self.center.0);
        let y = f64::from(position.1) - f64::from(self.center.1);
        let min_radius_sq = self.min_radius * self.min_radius;
        if x * x + y * y < min_radius_sq {
            self.previous = None;
            self.winding = 0.0;
            return;
        }
        let Some((px, py)) = self.previous.replace((x, y)) else {
            return;
        };
        let (dx, dy) = (x - px, y - py);
        let length_sq = dx * dx + dy * dy;
        if length_sq == 0.0 {
            return;
        }
        // Discard partial turns when the path cuts across the centre between samples.
        let t = (-(px * dx + py * dy) / length_sq).clamp(0.0, 1.0);
        if (px + t * dx).powi(2) + (py + t * dy).powi(2) < min_radius_sq {
            self.winding = 0.0;
            return;
        }

        self.winding += (px * y - py * x).atan2(px * x + py * y);
        if self.winding.abs() >= TAU - 1e-9 {
            self.laps += 1;
            self.winding -= TAU.copysign(self.winding);
        }
    }
}

pub(super) fn present(position: (i32, i32)) {
    let marker = settings_path().with_file_name(MARKER);
    let result = fs::create_dir_all(marker.parent().expect("settings directory"))
        .and_then(|_| OpenOptions::new().write(true).create_new(true).open(marker));
    match result {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => return,
        Err(error) => log(&format!(
            "could not save the hundred-turn achievement: {error}"
        )),
        Ok(_) => {}
    }
    super::achievement_popup::show(position, TARGET_LAPS, "MEDAL UNLOCKED");
}

#[cfg(test)]
mod tests {
    use super::{HundredTurns, TARGET_LAPS};
    use crate::overlay::anim::CursorAnim;
    use crate::settings::AnimationStyle;

    const CENTRE: (i32, i32) = (-500, 700);

    fn trace_laps(achievement: &mut HundredTurns, laps: u32, direction: i32) {
        let (x, y) = CENTRE;
        achievement.sample((x + 100, y));
        for _ in 0..laps {
            for position in [
                (x, y + 100 * direction),
                (x - 100, y),
                (x, y - 100 * direction),
                (x + 100, y),
            ] {
                achievement.sample(position);
            }
        }
    }

    #[test]
    fn unlock_waits_for_release_and_animation_in_either_direction() {
        for direction in [-1, 1] {
            let mut achievement = HundredTurns::Locked;
            let mut anim = CursorAnim::default();
            anim.begin_press(AnimationStyle::Lazer);
            achievement.begin(CENTRE, 1.5);
            trace_laps(&mut achievement, TARGET_LAPS, direction);
            assert!(!achievement.finish_return(anim.is_idle()));
            anim.angle = 360.0 * f64::from(direction);
            achievement.release();
            anim.end_press();
            assert!(!achievement.finish_return(anim.is_idle()));
            for _ in 0..120 {
                anim.update(1.0 / 60.0, 0.0, 0.0);
            }
            assert!(achievement.finish_return(anim.is_idle()));
            assert!(!achievement.finish_return(true));
            achievement.begin(CENTRE, 1.0);
            assert!(matches!(achievement, HundredTurns::Unlocked));
        }
    }

    #[test]
    fn separate_presses_and_incomplete_laps_do_not_unlock() {
        let mut achievement = HundredTurns::Locked;
        achievement.begin(CENTRE, 1.0);
        trace_laps(&mut achievement, TARGET_LAPS - 1, 1);
        achievement.release();
        assert!(!achievement.finish_return(true));
        achievement.begin(CENTRE, 1.0);
        trace_laps(&mut achievement, 1, -1);
        achievement.release();
        assert!(!achievement.finish_return(true));
    }

    #[test]
    fn back_and_forth_motion_and_shortcuts_through_the_centre_do_not_count() {
        let mut achievement = HundredTurns::Locked;
        achievement.begin(CENTRE, 1.0);
        let (x, y) = CENTRE;
        for _ in 0..(TARGET_LAPS * 4) {
            for position in [(x + 100, y), (x, y + 100), (x + 100, y), (x - 100, y)] {
                achievement.sample(position);
            }
        }
        achievement.release();
        assert!(!achievement.finish_return(true));
    }

    #[test]
    fn leaving_the_overlay_interrupts_tracking() {
        let mut achievement = HundredTurns::Locked;
        achievement.begin(CENTRE, 1.0);
        trace_laps(&mut achievement, TARGET_LAPS, 1);
        achievement.cancel_tracking();
        achievement.release();
        assert!(!achievement.finish_return(true));
    }
}
