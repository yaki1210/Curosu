//! 晃动定位之外的常驻特效。每次按下保留独立的小画布，避免拖动时扩大到整屏。
mod burst;
pub(super) mod layer;
mod trail;

use crate::settings::{ClickEffect, Settings};
use burst::{Burst, Holiday};
use std::collections::VecDeque;
use windows_sys::Win32::Foundation::HWND;

#[derive(Default)]
pub(super) struct Effects {
    trail: Option<trail::Trail>,
    bursts: VecDeque<Burst>,
}

impl Effects {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update(
        &mut self,
        cursor: HWND,
        now: f64,
        pos: (i32, i32),
        presses: &[(i32, i32)],
        dpi: f64,
        settings: &Settings,
        locating: bool,
    ) {
        let click = settings.click_effect;
        let low_power = settings.low_power;
        if settings.cursor_trail && !locating {
            self.trail
                .get_or_insert_default()
                .update(cursor, pos, now, dpi, settings);
        } else {
            self.trail = None;
        }

        // 每次点击才读一次本地日期，跨午夜或切换时区无需重启。
        self.bursts
            .retain(|b| b.active(now, click, settings.seasonal));
        if !presses.is_empty() {
            let holiday = settings.seasonal.then(Holiday::today).flatten();
            if click != ClickEffect::Off || holiday.is_some() {
                self.bursts.extend(
                    presses
                        .iter()
                        .map(|&point| Burst::new(point, dpi, now, click, holiday)),
                );
            }
        }
        let limit = if low_power { 2 } else { 5 };
        while self.bursts.len() > limit {
            self.bursts.pop_front();
        }
        for burst in &mut self.bursts {
            burst.present(cursor, now, low_power);
        }
    }
}
