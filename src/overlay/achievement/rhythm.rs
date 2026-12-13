//! 连续 16 次点击的 15 个时间间隔。滑动窗口让失拍后的下一段节奏可立即开始。
#[derive(Default)]
pub(super) struct Rhythm {
    previous: Option<u32>,
    intervals: [u32; 15],
}

impl Rhythm {
    pub(super) fn tap(&mut self, time_ms: u32) -> bool {
        let Some(previous) = self.previous.replace(time_ms) else {
            return false;
        };
        // 鼠标事件的毫秒计数约每 49.7 天回绕一次。过密的组合键和长停顿都断开节拍。
        let interval = time_ms.wrapping_sub(previous);
        if !(80..=1_200).contains(&interval) {
            self.intervals.fill(0);
            return false;
        }
        self.intervals.rotate_left(1);
        *self.intervals.last_mut().unwrap() = interval;
        if self.intervals[0] == 0 {
            return false;
        }
        let mean = self.intervals.iter().sum::<u32>() / self.intervals.len() as u32;
        let tolerance = (mean * 18 / 100).max(30);
        self.intervals
            .iter()
            .all(|&gap| gap.abs_diff(mean) <= tolerance)
    }
}

#[cfg(test)]
mod tests {
    use super::Rhythm;

    #[test]
    fn sixteen_clicks_allow_human_jitter_and_clock_rollover() {
        for beat in [125, 250, 500, 1_000] {
            let mut rhythm = Rhythm::default();
            let mut now = u32::MAX - 500;
            assert!(!rhythm.tap(now));
            for i in 1..=15 {
                now = now.wrapping_add(beat + [0, 19, 36, 24, 11][i % 5] - 18);
                assert_eq!(rhythm.tap(now), i == 15);
            }
        }
    }

    #[test]
    fn bursts_pauses_and_missed_beats_require_a_fresh_run() {
        for gap in [0, 25, 100, 800, 2_000] {
            let mut rhythm = Rhythm::default();
            for i in 0..15 {
                assert!(!rhythm.tap(i * 300));
            }
            for i in 0..16 {
                assert_eq!(rhythm.tap(4_200 + gap + i * 300), i == 15);
            }
        }
    }

    #[test]
    fn irregular_clicks_and_simultaneous_buttons_do_not_qualify() {
        for gaps in [[130, 250], [0, 300], [50, 50], [1_500, 1_500]] {
            let mut rhythm = Rhythm::default();
            let mut now = 0;
            for i in 0..80 {
                now += gaps[i % 2];
                assert!(!rhythm.tap(now));
            }
        }
    }
}
