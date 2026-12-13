//! 成就面板的输入判定。只跟踪面板里的指针和按键，不读取全局钩子。
use egui::PointerButton::{self, Primary, Secondary};
use egui::Vec2;
use std::ops::Range;
use std::time::Duration;

#[derive(Default)]
pub(super) struct Rhythm {
    filled: usize,
    first: f64,
    last: f64,
    missed_at: Option<f64>,
}

impl Rhythm {
    const PATTERN: [PointerButton; 7] = [
        Primary, Primary, Secondary, Secondary, Primary, Secondary, Secondary,
    ];
    pub(super) const GOAL: usize = Self::PATTERN.len() * 2;
    const BEAT: f64 = 60.0 / 170.0;
    const REST_BEATS: usize = 1;
    const SPAN: f64 = (Self::GOAL - 1 + Self::REST_BEATS) as f64 * Self::BEAT;
    const WINDOW: f64 = 0.090;
    const FADE_IN: f64 = 0.120;
    const FADE_OUT: f64 = 0.180;

    // BBKKBKK · BBKKBKK。第八拍休止，不占进度格，判定和超时共用下一击的时间。
    fn next_hit_at(&self) -> f64 {
        let beats = if self.filled == Self::PATTERN.len() {
            1 + Self::REST_BEATS
        } else {
            1
        };
        self.last + beats as f64 * Self::BEAT
    }

    fn fade_at(&self) -> f64 {
        if self.filled == Self::GOAL {
            self.last + 0.250
        } else {
            self.missed_at.unwrap_or(self.next_hit_at() + Self::WINDOW)
        }
    }

    pub(super) fn miss(&mut self, now: f64) {
        // 留住已点亮的格子，重复点错不能延长淡出。
        if self.filled > 0 && self.filled < Self::GOAL {
            self.missed_at = Some(now.min(self.fade_at()));
        }
    }

    pub(super) fn tap(&mut self, button: PointerButton, now: f64) -> bool {
        if self.filled == Self::GOAL {
            return false;
        }
        if self.filled == 0 || self.missed_at.is_some() || now >= self.fade_at() + Self::FADE_OUT {
            if button == Primary {
                *self = Self {
                    filled: 1,
                    first: now,
                    last: now,
                    missed_at: None,
                };
            }
            return false;
        }
        // 最后一格还须满足整段时长，避免亮满却没有解锁。
        if button != Self::PATTERN[self.filled % Self::PATTERN.len()]
            || (now - self.next_hit_at()).abs() > Self::WINDOW
            || (self.filled + 1 == Self::GOAL
                && (now - self.first - Self::SPAN).abs() > Self::SPAN * 0.08)
        {
            self.miss(now);
            return false;
        }
        self.filled += 1;
        self.last = now;
        self.filled == Self::GOAL
    }

    // 已亮格数、整排透明度、下次重绘间隔。等待下一拍时无需持续刷新。
    pub(super) fn progress(&mut self, now: f64) -> Option<(usize, f32, Duration)> {
        if self.filled == 0 {
            return None;
        }
        let fade = self.fade_at();
        if now >= fade + Self::FADE_OUT {
            *self = Self::default();
            return None;
        }
        // 淡入中途出错时，从当时的亮度开始淡出。
        let entered = ((now.min(fade) - self.first) / Self::FADE_IN).clamp(0.0, 1.0);
        let opacity = entered * (1.0 - (now - fade).max(0.0) / Self::FADE_OUT);
        let wait = if entered == 1.0 && now < fade {
            Duration::from_secs_f64(fade - now)
        } else {
            Duration::ZERO
        };
        Some((self.filled, opacity as f32, wait))
    }
}

#[derive(Default)]
pub(super) struct Orbit {
    last: Option<Vec2>,
    angle: f32,
}

impl Orbit {
    pub(super) fn sample(&mut self, offset: Vec2, size: f32) -> bool {
        // 第九枚在最左列，绕行时允许短暂越过侧栏边界。
        if !(size * 0.30..=size * 1.05).contains(&offset.length()) {
            *self = Self::default();
            return false;
        }
        let Some(last) = self.last.replace(offset) else {
            return false;
        };
        let step = (last.x * offset.y - last.y * offset.x).atan2(last.dot(offset));
        if step.abs() > std::f32::consts::FRAC_PI_2 {
            self.angle = 0.0;
            return false;
        }
        // 反向移动会抵消已有进度，来回摆动不能累计成一圈。
        self.angle += step;
        if self.angle.abs() >= std::f32::consts::TAU - 0.01 {
            *self = Self::default();
            return true;
        }
        false
    }
}

#[derive(Default)]
pub(super) struct Dwell {
    cell: Option<usize>,
    since: f64,
    consumed: bool,
}

impl Dwell {
    // 只在格子内稳定停留时发送一次事件。穿过中间两格不会打断 2143。
    pub(super) fn hit(&mut self, cell: Option<usize>, now: f64, delay: f64) -> Option<usize> {
        if self.cell != cell {
            self.cell = cell;
            self.since = now;
            self.consumed = false;
        }
        if self.consumed || now - self.since < delay {
            return None;
        }
        self.consumed = true;
        cell
    }

    pub(super) fn remaining(&self, now: f64, delay: f64) -> Option<Duration> {
        (self.cell.is_some() && !self.consumed)
            .then(|| Duration::from_secs_f64(delay - (now - self.since)))
    }
}

#[derive(Default)]
pub(super) struct Jumps {
    row: usize,
    progress: usize,
    since: f64,
}

impl Jumps {
    pub(super) fn hit(&mut self, index: usize, now: f64) -> bool {
        const ORDER: [usize; 4] = [1, 0, 3, 2];
        let (row, column) = (index / 4, index % 4);
        if row != self.row || now - self.since > 3.0 || column != ORDER[self.progress] {
            self.progress = 0;
        }
        if column == ORDER[self.progress] {
            if self.progress == 0 {
                self.row = row;
                self.since = now;
            }
            self.progress += 1;
            if self.progress == ORDER.len() {
                self.progress = 0;
                return true;
            }
        }
        false
    }
}

#[derive(Default)]
pub(super) struct Flashlight {
    pub(super) target: Option<usize>,
    pub(super) combo: usize,
    pub(super) missed: bool,
}

impl Flashlight {
    pub(super) const GOAL: usize = 12;

    pub(super) fn update(
        &mut self,
        visible: Range<usize>,
        hovered: Option<usize>,
        hit: Option<usize>,
    ) -> bool {
        if visible.len() < 2 {
            self.target = None;
            self.combo = 0;
            return false;
        }
        if self.target.is_some_and(|i| visible.contains(&i)) {
            let Some(index) = hit.filter(|i| visible.contains(i)) else {
                return false;
            };
            self.missed = Some(index) != self.target;
            if self.missed {
                self.combo = 0;
            } else {
                self.combo += 1;
                if self.combo == Self::GOAL {
                    return true;
                }
            }
        }

        // 每次只点亮一个完整可见的目标，不在当前光标下连续得分。
        const STEPS: [usize; Flashlight::GOAL] = [2, 5, 1, 7, 4, 9, 2, 6, 3, 8, 1, 4];
        let from = hovered
            .filter(|i| visible.contains(i))
            .unwrap_or(visible.start);
        let step = 1 + (STEPS[self.combo] - 1) % (visible.len() - 1);
        self.target = Some(visible.start + (from - visible.start + step) % visible.len());
        false
    }
}
