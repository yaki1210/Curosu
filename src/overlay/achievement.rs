//! 每枚奖章各自保存标记。只有覆盖层线程可以解锁，设置线程只读快照。
mod gestures;
mod infinity;
mod rhythm;
mod spin;

use crate::log::log;
use crate::settings::{settings_path, AnimationStyle};
use gestures::{Star, Triangle};
use infinity::Infinity;
use rhythm::Rhythm;
use spin::Spin;
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Medal {
    WhereAmI,
    Rhythm,
    PerfectOrbit,
    Cyclone,
    HamsterWheel,
    CourierCatapult,
    Infinity,
    Wysi,
    SevenDays,
    ThirtyDays,
    CenturyClub,
    AroundTheSun,
    GrayThaumaturgy,
    TheStrongest,
    IfFc,
    Bbkkbkk,
    DeconstructionStar,
    IlluminatiOn,
    Flashlight,
    ThereYouAre,
}

impl Medal {
    // 枚举序号同时用作 UI 消息参数和解锁时间索引，须与此展示顺序一致。
    pub(crate) const ALL: [Self; 20] = [
        Self::WhereAmI,
        Self::Rhythm,
        Self::PerfectOrbit,
        Self::Cyclone,
        Self::HamsterWheel,
        Self::CourierCatapult,
        Self::Infinity,
        Self::Wysi,
        Self::SevenDays,
        Self::ThirtyDays,
        Self::CenturyClub,
        Self::AroundTheSun,
        Self::GrayThaumaturgy,
        Self::TheStrongest,
        Self::IfFc,
        Self::Bbkkbkk,
        Self::DeconstructionStar,
        Self::IlluminatiOn,
        Self::Flashlight,
        Self::ThereYouAre,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::WhereAmI => "Where Am I?",
            Self::Rhythm => "Rhythm Is Just a Click Away",
            Self::PerfectOrbit => "Perfect Orbit",
            Self::Cyclone => "Cyclone",
            Self::HamsterWheel => "Hamster Wheel",
            Self::CourierCatapult => "Courier Catapult",
            Self::Infinity => "Infinity",
            Self::Wysi => "WYSI",
            Self::SevenDays => "Seven Days",
            Self::ThirtyDays => "Thirty Days",
            Self::CenturyClub => "Century Club",
            Self::AroundTheSun => "Around the Sun",
            Self::GrayThaumaturgy => "Gray Thaumaturgy",
            Self::TheStrongest => "The Strongest",
            Self::IfFc => "if FC",
            Self::Bbkkbkk => "B.B.K.K.B.K.K.",
            Self::DeconstructionStar => "Deconstruction Star",
            Self::IlluminatiOn => "Illuminati:on",
            Self::Flashlight => "Are You Afraid Of The Dark?",
            Self::ThereYouAre => "There You Are!",
        }
    }

    pub(crate) fn detail(self) -> &'static str {
        match self {
            Self::WhereAmI => "2 秒内快速晃动鼠标 10 次",
            Self::Rhythm => "以稳定的节奏连续点击 16 次",
            Self::PerfectOrbit => "保持半径稳定，同向连续转 10 圈",
            Self::Cyclone => "连续同向转 3 圈，其中一圈达到 477 RPM",
            Self::HamsterWheel => "在 osu!lazer 模式下转满 100 圈",
            Self::CourierCatapult => "将一枚已解锁的奖章向左甩出",
            Self::Infinity => "连续画出 3 个横向八字",
            Self::Wysi => "在设置中搜索 727",
            Self::SevenDays => "累计运行 168 小时（7 天）",
            Self::ThirtyDays => "累计运行 720 小时（30 天）",
            Self::CenturyClub => "累计运行 2400 小时（100 天）",
            Self::AroundTheSun => "累计运行 8760 小时（365 天）",
            Self::GrayThaumaturgy => "按住鼠标，5 秒内一笔画出五芒星",
            Self::TheStrongest => "在成就页绕第 9 枚奖章画一圈",
            Self::IfFc => "转满 99 圈，在第 100 圈完成前松手",
            Self::Bbkkbkk => "在成就标题上以 170 BPM 敲两遍 BBKKBKK，中间空一拍",
            Self::DeconstructionStar => "3 秒内按 2143 顺序悬停同一排奖章",
            Self::IlluminatiOn => "5 秒内沿固定顶点画三圈近似等边三角形",
            Self::Flashlight => "输入 +FL，依次悬停亮起的奖章，达成 12 连击",
            Self::ThereYouAre => "向左甩出 Where Am I?，复位后点击溜出的小光标",
        }
    }

    pub(crate) fn png_height(self) -> u32 {
        if self == Self::Flashlight {
            239
        } else {
            238
        }
    }

    pub(crate) fn png(self) -> &'static [u8] {
        match self {
            Self::WhereAmI => include_bytes!("../../assets/medals/where-am-i.png"),
            Self::Rhythm => include_bytes!("../../assets/medals/rhythm.png"),
            Self::PerfectOrbit => include_bytes!("../../assets/medals/perfect-orbit.png"),
            Self::Cyclone => include_bytes!("../../assets/cyclone.png"),
            Self::HamsterWheel => include_bytes!("../../assets/hamster-wheel.png"),
            Self::CourierCatapult => include_bytes!("../../assets/courier-catapult.png"),
            Self::Infinity => include_bytes!("../../assets/medals/infinity.png"),
            Self::Wysi => include_bytes!("../../assets/medals/wysi.png"),
            Self::SevenDays => include_bytes!("../../assets/medals/seven-days.png"),
            Self::ThirtyDays => include_bytes!("../../assets/medals/thirty-days.png"),
            Self::CenturyClub => include_bytes!("../../assets/medals/century-club.png"),
            Self::AroundTheSun => include_bytes!("../../assets/medals/around-the-sun.png"),
            Self::GrayThaumaturgy => include_bytes!("../../assets/medals/gray-thaumaturgy.png"),
            Self::TheStrongest => include_bytes!("../../assets/medals/the-strongest.png"),
            Self::IfFc => include_bytes!("../../assets/medals/if-fc.png"),
            Self::Bbkkbkk => include_bytes!("../../assets/medals/bbkkbkk.png"),
            Self::DeconstructionStar => {
                include_bytes!("../../assets/medals/deconstruction-star.png")
            }
            Self::IlluminatiOn => include_bytes!("../../assets/medals/illuminati-on.png"),
            Self::Flashlight => include_bytes!("../../assets/medals/flashlight.png"),
            Self::ThereYouAre => include_bytes!("../../assets/medals/there-you-are.png"),
        }
    }

    fn marker(self) -> &'static str {
        match self {
            Self::WhereAmI => "where-am-i.unlocked",
            Self::Rhythm => "rhythm.unlocked",
            Self::PerfectOrbit => "perfect-orbit.unlocked",
            Self::Cyclone => "lazer-cyclone.unlocked",
            Self::HamsterWheel => "lazer-100-turns.unlocked",
            Self::CourierCatapult => "courier-catapult.unlocked",
            Self::Infinity => "infinity.unlocked",
            Self::Wysi => "wysi.unlocked",
            Self::SevenDays => "seven-days.unlocked",
            Self::ThirtyDays => "thirty-days.unlocked",
            Self::CenturyClub => "century-club.unlocked",
            Self::AroundTheSun => "around-the-sun.unlocked",
            Self::GrayThaumaturgy => "gray-thaumaturgy.unlocked",
            Self::TheStrongest => "the-strongest.unlocked",
            Self::IfFc => "if-fc.unlocked",
            Self::Bbkkbkk => "bbkkbkk.unlocked",
            Self::DeconstructionStar => "deconstruction-star.unlocked",
            Self::IlluminatiOn => "illuminati-on.unlocked",
            Self::Flashlight => "flashlight.unlocked",
            Self::ThereYouAre => "there-you-are.unlocked",
        }
    }
}

// 保留旧版空标记文件，以最后写入时间（Windows FILETIME）作为解锁时间。
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct Medals([Option<u64>; Medal::ALL.len()]);

static UNLOCKED: Mutex<Medals> = Mutex::new(Medals([None; Medal::ALL.len()]));

impl Medals {
    pub(crate) fn current() -> Self {
        *UNLOCKED.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn contains(&self, medal: Medal) -> bool {
        self.0[medal as usize].is_some()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    pub(crate) fn unlocked_count(&self) -> usize {
        self.0.iter().flatten().count()
    }

    pub(crate) fn cursor_ready(&self) -> bool {
        !self.contains(Medal::ThereYouAre)
            && Medal::ALL.into_iter().all(|m| {
                m == Medal::ThereYouAre
                    || MILESTONES.iter().any(|&(_, timed)| m == timed)
                    || self.contains(m)
            })
    }

    // UI 只报告面板交互，不能用窗口消息绕过时长、轨迹或终章的前置条件。
    pub(crate) fn can_earn_on_shelf(&self, medal: Medal) -> bool {
        if self.contains(medal) {
            return false;
        }
        let needed = match medal {
            Medal::TheStrongest => 9,
            Medal::DeconstructionStar => 4,
            Medal::Flashlight => 2,
            Medal::Bbkkbkk => 1,
            Medal::ThereYouAre => return self.cursor_ready(),
            _ => return false,
        };
        self.unlocked_count() >= needed
    }

    pub(crate) fn unlocked_at(&self, medal: Medal) -> Option<u64> {
        self.0[medal as usize].filter(|&time| time != 0)
    }

    fn read(dir: &Path) -> Self {
        Self(Medal::ALL.map(|medal| {
            fs::metadata(dir.join(medal.marker()))
                .ok()
                .filter(|meta| meta.is_file())
                .map(|meta| meta.last_write_time())
        }))
    }

    fn record(&mut self, dir: &Path, medal: Medal) -> bool {
        if self.contains(medal) {
            return false;
        }
        let marker = dir.join(medal.marker());
        let result = fs::create_dir_all(dir).and_then(|_| {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&marker)
        });
        let new = match result {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => false,
            Err(error) => {
                log(&format!("could not save {}: {error}", medal.name()));
                true // 只读目录也能在本次运行中解锁一次。
            }
            Ok(_) => true,
        };
        self.0[medal as usize] = Some(
            fs::metadata(marker)
                .map(|m| m.last_write_time())
                .unwrap_or(0),
        );
        new
    }

    #[cfg(test)]
    pub(crate) fn for_test(medals: &[Medal]) -> Self {
        const SAMPLE_TIME: u64 = 134_415_841_000_000_000;
        Self(Medal::ALL.map(|m| medals.contains(&m).then_some(SAMPLE_TIME)))
    }
}

const MILESTONES: [(u64, Medal); 4] = [
    (168, Medal::SevenDays),
    (720, Medal::ThirtyDays),
    (2400, Medal::CenturyClub),
    (8760, Medal::AroundTheSun),
];

struct Press {
    spin: Spin,
    star: Option<Star>,
    start: Instant,
    dpi: f64,
}

#[derive(Clone, Copy)]
pub(super) struct SpinReading {
    pub center: (i32, i32),
    pub laps: u32,
    pub new_lap: bool,
    pub rpm: f64,
    pub winding: f64,
}

#[derive(Default)]
pub(super) struct Achievements {
    dir: PathBuf,
    unlocked: Medals,
    tracking: Option<Press>,
    rhythm: Rhythm,
    infinity: Infinity,
    triangle: Triangle,
    next_milestone: usize,
    pending: Vec<Medal>,
}

impl Achievements {
    pub(super) fn load() -> Self {
        let dir = settings_path()
            .parent()
            .expect("settings directory")
            .to_owned();
        let unlocked = Medals::read(&dir);
        *UNLOCKED.lock().unwrap_or_else(|e| e.into_inner()) = unlocked;
        let mut state = Self {
            dir,
            unlocked,
            ..Self::default()
        };
        // 从已有的累计时长补齐历史记录，启动时不连续弹出旧奖章。
        state.check_runtime(crate::usage::total(), None);
        state
    }

    pub(super) fn check_runtime(&mut self, elapsed: Duration, position: Option<(i32, i32)>) {
        while let Some(&(hours, medal)) = MILESTONES.get(self.next_milestone) {
            if elapsed.as_secs() < hours * 3600 {
                break;
            }
            self.unlock(medal, position);
            self.next_milestone += 1;
        }
    }

    fn queue(&mut self, medal: Medal) {
        if !self.unlocked.contains(medal) && !self.pending.contains(&medal) {
            self.pending.push(medal);
        }
    }

    pub(super) fn tap(&mut self, time_ms: u32) {
        if !self.unlocked.contains(Medal::Rhythm) && self.rhythm.tap(time_ms) {
            self.queue(Medal::Rhythm);
        }
    }

    pub(super) fn motion(&mut self, position: (i32, i32), dpi: f64, now: f64, rapid_shake: bool) {
        if rapid_shake {
            self.queue(Medal::WhereAmI);
        }
        if !self.unlocked.contains(Medal::Infinity) && self.infinity.sample(position, dpi, now) {
            self.queue(Medal::Infinity);
        }
        if !self.unlocked.contains(Medal::IlluminatiOn) && self.triangle.sample(position, dpi, now)
        {
            self.queue(Medal::IlluminatiOn);
        }
    }

    pub(super) fn begin(&mut self, center: (i32, i32), dpi_scale: f64, measure: bool) {
        let star = (!self.unlocked.contains(Medal::GrayThaumaturgy)).then(|| {
            let mut star = Star::default();
            star.sample(center, dpi_scale, 0.0);
            star
        });
        if measure
            || star.is_some()
            || [
                Medal::HamsterWheel,
                Medal::Cyclone,
                Medal::PerfectOrbit,
                Medal::IfFc,
            ]
            .into_iter()
            .any(|m| !self.unlocked.contains(m))
        {
            self.tracking = Some(Press {
                spin: Spin::new(center, dpi_scale),
                star,
                start: Instant::now(),
                dpi: dpi_scale,
            });
        }
    }

    pub(super) fn sample(&mut self, position: (i32, i32), dpi: f64) -> Option<SpinReading> {
        let mut reading = None;
        if let Some(press) = &mut self.tracking {
            let now = press.start.elapsed().as_secs_f64();
            press.spin.sample(position, now);
            reading = Some(press.spin.reading(now));
            if press.dpi != dpi {
                // 五芒星以按下点起笔，跨不同缩放比例的显示器后不能中途重新起笔。
                press.star = None;
            } else if press
                .star
                .as_mut()
                .is_some_and(|star| star.sample(position, dpi, now))
            {
                press.star = None;
                self.queue(Medal::GrayThaumaturgy);
            }
        }
        reading
    }

    pub(super) fn cancel_press(&mut self) {
        self.tracking = None;
    }

    pub(super) fn cancel_tracking(&mut self) {
        self.cancel_press();
        self.rhythm = Rhythm::default();
        self.infinity = Infinity::default();
        self.triangle = Triangle::default();
        // 进入全屏等情况会中断回弹。已经松手的奖章照常保存，恢复时不补播。
        self.finish_pending(false, None);
    }

    pub(super) fn release(&mut self, style: AnimationStyle) {
        if let Some(Press { spin, .. }) = self.tracking.take() {
            let lazer = style == AnimationStyle::Lazer;
            for (medal, earned) in [
                (Medal::HamsterWheel, lazer && spin.hundred_turns()),
                (Medal::Cyclone, lazer && spin.cyclone()),
                (Medal::PerfectOrbit, spin.perfect_orbit()),
                (Medal::IfFc, spin.if_fc()),
            ] {
                if earned {
                    self.queue(medal);
                }
            }
        }
    }

    fn take_ready(&mut self, idle: bool) -> Vec<Medal> {
        if idle {
            std::mem::take(&mut self.pending)
        } else {
            Vec::new()
        }
    }

    pub(super) fn finish_return(&mut self, idle: bool, position: (i32, i32)) {
        if self.pending.is_empty() {
            return;
        }
        // 即使应用允许全屏显示光标，也不要把通知延迟到用户切回桌面。
        let notify = !super::achievement_popup::foreground_fullscreen();
        self.finish_pending(idle, notify.then_some(position));
    }

    fn finish_pending(&mut self, idle: bool, position: Option<(i32, i32)>) {
        for medal in self.take_ready(idle || position.is_none()) {
            self.unlock(medal, position);
        }
    }

    pub(super) fn unlock(&mut self, medal: Medal, position: Option<(i32, i32)>) {
        if self.unlocked.contains(medal) {
            return;
        }
        let new = self.unlocked.record(&self.dir, medal);
        *UNLOCKED.lock().unwrap_or_else(|e| e.into_inner()) = self.unlocked;
        if let Some(position) = position.filter(|_| new) {
            super::achievement_popup::show(position, medal);
        }
    }

    pub(super) fn shelf_award(&mut self, index: usize, position: (i32, i32)) {
        if let Some(&medal) = Medal::ALL.get(index) {
            if self.unlocked.can_earn_on_shelf(medal) {
                self.unlock(medal, Some(position));
            }
        }
    }

    pub(super) fn interact(&mut self, index: usize, fling: bool, position: (i32, i32)) {
        let Some(&medal) = Medal::ALL.get(index) else {
            return;
        };
        if !self.unlocked.contains(medal) {
            return;
        }
        if fling {
            self.unlock(Medal::CourierCatapult, Some(position));
        } else {
            super::achievement_popup::replay(position, medal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::anim::CursorAnim;
    use crate::settings::AnimationStyle;

    const TARGET_LAPS: u32 = 100;
    const CENTRE: (i32, i32) = (-500, 700);
    // 只有验证持久化的测试会发布设置面板可见的全局快照。
    static SNAPSHOT_TEST: Mutex<()> = Mutex::new(());

    fn locked() -> Achievements {
        Achievements::default()
    }

    fn trace_laps(achievement: &mut Achievements, laps: u32, direction: i32) {
        let (x, y) = CENTRE;
        let spin = &mut achievement.tracking.as_mut().unwrap().spin;
        let mut now = 0.0;
        spin.sample((x + 100, y), now);
        for _ in 0..laps {
            for position in [
                (x, y + 100 * direction),
                (x - 100, y),
                (x, y - 100 * direction),
                (x + 100, y),
            ] {
                now += 0.06;
                spin.sample(position, now);
            }
        }
    }

    #[test]
    fn unlock_waits_for_release_and_animation_in_either_direction() {
        for direction in [-1, 1] {
            let mut achievement = locked();
            let mut anim = CursorAnim::default();
            anim.begin_press(AnimationStyle::Lazer);
            achievement.begin(CENTRE, 1.5, false);
            trace_laps(&mut achievement, TARGET_LAPS, direction);
            assert!(achievement.take_ready(anim.is_idle()).is_empty());
            anim.angle = 360.0 * f64::from(direction);
            achievement.release(AnimationStyle::Lazer);
            anim.end_press();
            assert!(achievement.take_ready(anim.is_idle()).is_empty());
            for _ in 0..120 {
                anim.update(1.0 / 60.0, 0.0, 0.0);
            }
            assert_eq!(
                achievement.take_ready(anim.is_idle()),
                [Medal::HamsterWheel]
            );
            assert!(achievement.take_ready(true).is_empty());
            achievement.unlocked = Medals::for_test(&[Medal::HamsterWheel]);
            achievement.begin(CENTRE, 1.0, false);
            assert!(achievement.tracking.is_some()); // Cyclone 尚未获得
            achievement.unlocked = Medals::for_test(&[
                Medal::HamsterWheel,
                Medal::Cyclone,
                Medal::PerfectOrbit,
                Medal::IfFc,
                Medal::GrayThaumaturgy,
            ]);
            achievement.cancel_tracking();
            achievement.begin(CENTRE, 1.0, false);
            assert!(achievement.tracking.is_none());
            achievement.begin(CENTRE, 1.0, true);
            trace_laps(&mut achievement, 101, direction);
            assert_eq!(
                achievement
                    .tracking
                    .as_ref()
                    .unwrap()
                    .spin
                    .reading(25.0)
                    .laps,
                101
            );
        }
    }

    #[test]
    fn separate_presses_and_incomplete_laps_do_not_unlock() {
        let mut achievement = locked();
        achievement.begin(CENTRE, 1.0, false);
        trace_laps(&mut achievement, TARGET_LAPS - 2, 1);
        achievement.release(AnimationStyle::Lazer);
        assert!(achievement.take_ready(true).is_empty());
        achievement.begin(CENTRE, 1.0, false);
        trace_laps(&mut achievement, 2, -1);
        achievement.release(AnimationStyle::Lazer);
        assert!(achievement.take_ready(true).is_empty());
    }

    #[test]
    fn if_fc_requires_release_at_99_and_is_not_a_hundred_turn_award() {
        for style in [AnimationStyle::Classic, AnimationStyle::Lazer] {
            for laps in [98, 99, 100, 101] {
                let mut state = locked();
                state.begin(CENTRE, 1.0, false);
                trace_laps(&mut state, laps, -1);
                assert!(state.take_ready(true).is_empty());
                state.release(style);
                let earned = state.take_ready(true);
                assert_eq!(earned.contains(&Medal::IfFc), laps == 99);
                assert_eq!(
                    earned.contains(&Medal::HamsterWheel),
                    style == AnimationStyle::Lazer && laps >= 100
                );
            }
        }
    }

    #[test]
    fn pressed_star_and_unpressed_triangle_reach_the_award_queue() {
        let mut state = locked();
        let mut seconds = 0.;
        let mut draw = |state: &mut Achievements, points: &[(i32, i32)], held: bool| {
            for pair in points.windows(2) {
                let ((x, y), (u, v)) = (pair[0], pair[1]);
                for i in 0..=12 {
                    let p = (x + (u - x) * i / 12, y + (v - y) * i / 12);
                    if held {
                        state.sample(p, 1.0);
                    }
                    state.motion(p, 1.0, seconds, false);
                    seconds += 0.025;
                }
            }
        };
        let star = [
            (0, -200),
            (118, 162),
            (-190, -62),
            (190, -62),
            (-118, 162),
            (0, -200),
        ];
        draw(&mut state, &star, false);
        assert!(state.pending.is_empty());
        state.begin(star[0], 1., false);
        state.sample(star[0], 1.5);
        draw(&mut state, &star, true);
        state.release(AnimationStyle::Lazer);
        assert!(state.pending.is_empty());
        state.begin(star[0], 1., false);
        draw(&mut state, &star, true);
        state.release(AnimationStyle::Lazer);
        assert_eq!(state.take_ready(true), [Medal::GrayThaumaturgy]);
        state.cancel_tracking();
        let (a, b, c) = ((-150, 0), (150, 0), (0, 260));
        draw(&mut state, &[a, b, c, a, b, c, a, b, c, a], false);
        assert_eq!(state.take_ready(true), [Medal::IlluminatiOn]);
    }

    #[test]
    fn shelf_checks_do_not_bypass_gestures_or_the_final_prerequisites() {
        let required: Vec<_> = Medal::ALL
            .into_iter()
            .filter(|m| {
                !matches!(
                    m,
                    Medal::SevenDays
                        | Medal::ThirtyDays
                        | Medal::CenturyClub
                        | Medal::AroundTheSun
                        | Medal::ThereYouAre
                )
            })
            .collect();
        assert_eq!(required.len(), 15);
        for missing in &required {
            let mut medals = Medals::for_test(&Medal::ALL);
            medals.0[*missing as usize] = None;
            medals.0[Medal::ThereYouAre as usize] = None;
            assert!(!medals.cursor_ready());
            assert!(!medals.can_earn_on_shelf(Medal::ThereYouAre));
        }
        let ready = Medals::for_test(&required);
        assert!(ready.cursor_ready());
        assert!(ready.can_earn_on_shelf(Medal::ThereYouAre));
        assert!(!Medals::for_test(&Medal::ALL).cursor_ready());
        for medal in Medal::ALL {
            let mut state = Medals::for_test(&Medal::ALL);
            state.0[medal as usize] = None;
            assert_eq!(
                state.can_earn_on_shelf(medal),
                matches!(
                    medal,
                    Medal::TheStrongest
                        | Medal::DeconstructionStar
                        | Medal::Flashlight
                        | Medal::Bbkkbkk
                        | Medal::ThereYouAre
                )
            );
        }
    }

    #[test]
    fn back_and_forth_motion_and_shortcuts_through_the_centre_do_not_count() {
        let mut achievement = locked();
        achievement.begin(CENTRE, 1.0, false);
        let (x, y) = CENTRE;
        for _ in 0..(TARGET_LAPS * 4) {
            for position in [(x + 100, y), (x, y + 100), (x + 100, y), (x - 100, y)] {
                achievement.sample(position, 1.0);
            }
        }
        achievement.release(AnimationStyle::Lazer);
        assert!(achievement.take_ready(true).is_empty());
    }

    #[test]
    fn leaving_the_overlay_interrupts_tracking() {
        let mut achievement = locked();
        achievement.begin(CENTRE, 1.0, false);
        trace_laps(&mut achievement, TARGET_LAPS, 1);
        achievement.cancel_tracking();
        achievement.release(AnimationStyle::Lazer);
        assert!(achievement.take_ready(true).is_empty());
    }

    #[test]
    fn both_spins_wait_for_release_and_do_not_repeat() {
        for earned in [vec![], vec![Medal::HamsterWheel], vec![Medal::Cyclone]] {
            let mut state = locked();
            state.unlocked = Medals::for_test(&earned);
            state.begin((0, 0), 1.0, false);
            let spin = &mut state.tracking.as_mut().unwrap().spin;
            for i in 0..=400 {
                let p = [(100, 0), (0, 100), (-100, 0), (0, -100)][i % 4];
                spin.sample(p, i as f64 * 0.03);
            }
            assert!(state.take_ready(true).is_empty());
            state.release(AnimationStyle::Lazer);
            assert!(state.take_ready(false).is_empty());
            let expected: Vec<_> = [Medal::HamsterWheel, Medal::Cyclone]
                .into_iter()
                .filter(|m| !earned.contains(m))
                .collect();
            assert_eq!(state.take_ready(true), expected);
            assert!(state.take_ready(true).is_empty());
        }
    }

    fn temp_dir() -> PathBuf {
        // Windows 上并行测试可能读到相同时间戳，原子创建目录以隔离解锁记录。
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("curosu-medals-{}-{id}", std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => return dir,
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("无法创建测试目录 {dir:?}: {e}"),
            }
        }
    }

    #[test]
    fn upgrade_preserves_the_first_wave_and_keeps_the_final_click_pending_after_restart() {
        let dir = temp_dir();
        for medal in &Medal::ALL[..12] {
            fs::write(dir.join(medal.marker()), []).unwrap();
        }
        let old = Medals::read(&dir);
        assert!(!old.cursor_ready());
        let mut current = old;
        for &medal in &Medal::ALL[12..19] {
            assert!(current.record(&dir, medal));
        }
        let mut restored = Medals::read(&dir);
        assert!(restored.cursor_ready());
        assert!(!restored.contains(Medal::ThereYouAre));
        for &medal in &Medal::ALL[..12] {
            assert!(old.contains(medal));
            assert_eq!(old.unlocked_at(medal), restored.unlocked_at(medal));
        }
        assert!(restored.record(&dir, Medal::ThereYouAre));
        assert!(!Medals::read(&dir).cursor_ready());
        for medal in Medal::ALL {
            fs::remove_file(dir.join(medal.marker())).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn fullscreen_and_suspension_save_pending_awards_without_later_notifications() {
        let _guard = SNAPSHOT_TEST.lock().unwrap();
        let previous = Medals::current();
        for suspended in [false, true] {
            let mut state = locked();
            state.dir = temp_dir();
            state.pending = vec![Medal::HamsterWheel, Medal::Cyclone];
            if suspended {
                state.cancel_tracking();
            } else {
                state.finish_pending(false, None);
            }
            assert!(state.take_ready(true).is_empty());
            let saved = Medals::read(&state.dir);
            assert_eq!(Medals::current(), saved);
            for medal in [Medal::HamsterWheel, Medal::Cyclone] {
                assert!(saved.contains(medal));
                assert!(!state.unlocked.record(&state.dir, medal));
                fs::remove_file(state.dir.join(medal.marker())).unwrap();
            }
            fs::remove_dir(state.dir).unwrap();
        }
        *UNLOCKED.lock().unwrap() = previous;
    }

    #[test]
    fn time_milestones_are_exact_silent_and_survive_restarts() {
        let _guard = SNAPSHOT_TEST.lock().unwrap();
        let previous = Medals::current();
        let mut state = locked();
        state.dir = temp_dir();
        for (hours, medal) in MILESTONES {
            let threshold = Duration::from_secs(hours * 3600);
            state.check_runtime(threshold - Duration::from_millis(1), None);
            assert!(!state.unlocked.contains(medal));
            state.check_runtime(threshold, None);
            let saved = Medals::read(&state.dir);
            assert!(saved.contains(medal));
            assert_eq!(Medals::current(), saved);
            assert!(state.take_ready(true).is_empty());
            // 重启时从已有记录补齐，既不改动时间也不入队重播。
            state = Achievements {
                dir: state.dir,
                unlocked: saved,
                ..Default::default()
            };
            state.check_runtime(threshold, None);
            assert_eq!(Medals::read(&state.dir), saved);
            assert!(state.take_ready(true).is_empty());
        }
        for (_, medal) in MILESTONES {
            fs::remove_file(state.dir.join(medal.marker())).unwrap();
        }
        fs::remove_dir(&state.dir).unwrap();
        *UNLOCKED.lock().unwrap() = previous;
    }

    #[test]
    fn locating_alone_does_not_unlock_and_ten_reversals_queue_once() {
        let mut locator = crate::overlay::locator::Locator::default();
        let mut state = locked();
        for i in 0..=14 {
            let position = (80 * (i % 2), 0);
            let now = f64::from(i) / 10.0;
            locator.update(true, position, 1.0, now);
            let visible = locator.is_showing();
            state.motion(
                position,
                1.0,
                now,
                visible && locator.rapid_shake_completed(),
            );
            assert!(state.take_ready(!visible).is_empty());
            assert_eq!(state.pending.is_empty(), i < 11);
        }
        assert_eq!(state.take_ready(true), [Medal::WhereAmI]);
        state.unlocked = Medals::for_test(&[Medal::WhereAmI]);
        state.motion((0, 0), 1.0, 1.5, true);
        assert!(state.pending.is_empty());
    }

    #[test]
    fn rhythm_queues_once_and_pauses_break_click_sequences() {
        let mut state = locked();
        for i in 0..15 {
            state.tap(i * 200);
        }
        assert!(state.pending.is_empty());
        state.cancel_tracking();
        for i in 15..30 {
            state.tap(i * 200);
        }
        assert!(state.pending.is_empty());
        for i in 30..50 {
            state.tap(i * 200);
        }
        assert!(state.take_ready(false).is_empty());
        let earned = state.take_ready(true);
        assert_eq!(earned, [Medal::Rhythm]);
        state.unlocked = Medals::for_test(&earned);
        state.tap(10_000);
        assert!(state.pending.is_empty());
    }

    #[test]
    fn perfect_orbit_works_in_both_animations_without_changing_lazer_awards() {
        for style in [AnimationStyle::Classic, AnimationStyle::Lazer] {
            let mut state = locked();
            state.begin((0, 0), 1.0, false);
            let spin = &mut state.tracking.as_mut().unwrap().spin;
            for i in 0..=240 {
                let t = f64::from(i) / 24.0;
                let (y, x) = (std::f64::consts::TAU * t).sin_cos();
                spin.sample(
                    ((x * 90.0).round() as i32, (y * 90.0).round() as i32),
                    t * 0.12,
                );
            }
            state.release(style);
            let medals = state.take_ready(true);
            assert!(medals.contains(&Medal::PerfectOrbit));
            assert_eq!(
                medals.contains(&Medal::Cyclone),
                style == AnimationStyle::Lazer
            );
        }
    }

    #[test]
    fn existing_marker_is_preserved_and_new_medals_are_independent() {
        let dir = temp_dir();
        fs::write(dir.join("lazer-100-turns.unlocked"), []).unwrap();
        let mut medals = Medals::read(&dir);
        assert!(medals.contains(Medal::HamsterWheel));
        assert!(!medals.contains(Medal::Cyclone));
        assert!(!medals.contains(Medal::CourierCatapult));
        for (index, medal) in Medal::ALL.into_iter().enumerate() {
            assert_eq!(index, medal as usize);
            if medal == Medal::HamsterWheel {
                continue;
            }
            assert!(medals.record(&dir, medal));
            assert_eq!(medals, Medals::read(&dir));
        }
        for medal in Medal::ALL {
            assert!(!medals.record(&dir, medal));
            assert!(medals.unlocked_at(medal).is_some());
            fs::remove_file(dir.join(medal.marker())).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
