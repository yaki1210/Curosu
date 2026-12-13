//! 鼠标统计只落盘汇总值。采样线程独占轨迹的上一个点，设置窗口读取定期发布的快照。
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

pub(crate) const COLS: usize = 16;
pub(crate) const ROWS: usize = 9;
const DAYS: usize = 7;
const DAY_TICKS: u64 = 86400 * 10_000_000;

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub(crate) struct Totals {
    pub clicks: u64,
    pub distance_px: u64,
    pub laps: u64,
    pub peak_rpm: u32,
}

impl Totals {
    fn add(&mut self, delta: Self) {
        self.clicks = self.clicks.saturating_add(delta.clicks);
        self.distance_px = self.distance_px.saturating_add(delta.distance_px);
        self.laps = self.laps.saturating_add(delta.laps);
        self.peak_rpm = self.peak_rpm.max(delta.peak_rpm);
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct Daily {
    day: u32,
    totals: Totals,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub(crate) struct Snapshot {
    pub total: Totals,
    pub heat: [[u64; COLS]; ROWS],
    recent: [Daily; DAYS],
    #[serde(skip)]
    pub storage_error: bool,
}

// 将本地日历日期按 FILETIME 编号。直接对日期做加减，不会因夏令时重复或跳过一天。
fn local_day() -> u32 {
    unsafe {
        let mut date: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut date);
        let mut time: FILETIME = std::mem::zeroed();
        SystemTimeToFileTime(&date, &mut time);
        let ticks = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        (ticks / DAY_TICKS) as u32
    }
}

fn day_label(day: u32) -> String {
    let ticks = u64::from(day) * DAY_TICKS;
    let time = FILETIME {
        dwHighDateTime: (ticks >> 32) as u32,
        dwLowDateTime: ticks as u32,
    };
    unsafe {
        let mut date: SYSTEMTIME = std::mem::zeroed();
        FileTimeToSystemTime(&time, &mut date);
        format!("{}/{}", date.wMonth, date.wDay)
    }
}

impl Snapshot {
    fn add(&mut self, day: u32, delta: Totals) {
        self.total.add(delta);
        let entry = &mut self.recent[day as usize % DAYS];
        if entry.day != day {
            *entry = Daily {
                day,
                totals: Totals::default(),
            };
        }
        entry.totals.add(delta);
    }

    pub(crate) fn week(&self) -> [(String, Totals); DAYS] {
        self.week_ending(local_day())
    }

    fn week_ending(&self, today: u32) -> [(String, Totals); DAYS] {
        std::array::from_fn(|i| {
            let day = today.saturating_sub((DAYS - 1 - i) as u32);
            let entry = self.recent[day as usize % DAYS];
            let totals = if entry.day == day {
                entry.totals
            } else {
                Totals::default()
            };
            (day_label(day), totals)
        })
    }
}

// 多屏统一投影到虚拟桌面。只在点击时查询当前边界，兼容负坐标和热插拔。
fn bin(pos: i32, start: i32, length: i32, count: usize) -> usize {
    let relative = i64::from(pos) - i64::from(start);
    let length = i64::from(length.max(1));
    (relative.clamp(0, length - 1) * count as i64 / length) as usize
}

fn click_bin((x, y): (i32, i32)) -> (usize, usize) {
    unsafe {
        (
            bin(
                x,
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                COLS,
            ),
            bin(
                y,
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
                ROWS,
            ),
        )
    }
}

#[derive(Default)]
struct Tracker {
    data: Snapshot,
    previous: Option<((i32, i32), Instant)>,
    remainder: f64,
    publish_at: Option<Instant>,
    dirty: bool,
    read_only: bool,
}

impl Tracker {
    fn load(path: &Path) -> Self {
        match fs::read(path).and_then(|bytes| serde_json::from_slice(&bytes).map_err(Into::into)) {
            Ok(data) => Self {
                data,
                ..Self::default()
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                crate::log::log(&format!("stats: keeping unreadable history: {error}"));
                Self {
                    data: Snapshot {
                        storage_error: true,
                        ..Snapshot::default()
                    },
                    read_only: true,
                    ..Self::default()
                }
            }
        }
    }

    fn save(&mut self, path: &Path) -> io::Result<()> {
        if !self.dirty || self.read_only {
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(&self.data)?)?;
        fs::rename(tmp, path)?;
        self.dirty = false;
        Ok(())
    }

    fn travel(&mut self, pos: (i32, i32), now: Instant) -> u64 {
        let Some(((x, y), then)) = self.previous.replace((pos, now)) else {
            return 0;
        };
        if pos == (x, y) || now.duration_since(then) > Duration::from_millis(250) {
            return 0;
        }
        let dx = f64::from(pos.0) - f64::from(x);
        let dy = f64::from(pos.1) - f64::from(y);
        let length = (dx * dx + dy * dy).sqrt();
        if length > 1024.0 {
            return 0;
        }
        let distance = length + self.remainder;
        self.remainder = distance.fract();
        distance as u64
    }

    fn record(&mut self, delta: Totals) {
        self.data.add(local_day(), delta);
        self.dirty = true;
        self.publish_at
            .get_or_insert_with(|| Instant::now() + Duration::from_millis(200));
    }

    fn publish(&mut self) {
        *PUBLISHED.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.data);
        self.publish_at = None;
    }
}

thread_local! {
    static SESSION: RefCell<Tracker> = RefCell::new(Tracker::default());
}
static PUBLISHED: Mutex<Option<Snapshot>> = Mutex::new(None);

fn path() -> PathBuf {
    crate::settings::settings_path().with_file_name("stats.json")
}

pub(crate) fn start() {
    let mut tracker = Tracker::load(&path());
    tracker.publish();
    SESSION.replace(tracker);
}

pub(crate) fn save() {
    SESSION.with_borrow_mut(|tracker| {
        let result = tracker.save(&path());
        let storage_error = tracker.read_only || result.is_err();
        if tracker.publish_at.is_some() || tracker.data.storage_error != storage_error {
            tracker.data.storage_error = storage_error;
            tracker.publish();
        }
        if let Err(error) = result {
            crate::log::log(&format!("stats: save failed: {error}"));
        }
    });
}

pub(crate) fn snapshot() -> Snapshot {
    PUBLISHED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or_default()
}

pub(crate) fn sample(pos: (i32, i32), presses: &[(i32, i32)]) {
    SESSION.with_borrow_mut(|tracker| {
        let now = Instant::now();
        let distance_px = tracker.travel(pos, now);
        let clicks = presses.len() as u64;
        for &point in presses {
            let (x, y) = click_bin(point);
            let cell = &mut tracker.data.heat[y][x];
            *cell = cell.saturating_add(1);
        }
        if distance_px > 0 || clicks > 0 {
            tracker.record(Totals {
                clicks,
                distance_px,
                ..Totals::default()
            });
        }
        if tracker.publish_at.is_some_and(|deadline| now >= deadline) {
            tracker.publish();
        }
    });
}

pub(crate) fn spin(new_laps: u32, rpm: f64) {
    let peak_rpm = if rpm.is_finite() {
        rpm.round() as u32
    } else {
        0
    };
    if new_laps > 0 || peak_rpm > 0 {
        SESSION.with_borrow_mut(|tracker| {
            tracker.record(Totals {
                laps: u64::from(new_laps),
                peak_rpm,
                ..Totals::default()
            });
        });
    }
}

pub(crate) fn pause() {
    SESSION.with_borrow_mut(|tracker| {
        tracker.previous = None;
        if tracker.publish_at.is_some() {
            tracker.publish();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_accumulates_fractions_and_ignores_jumps_and_time_gaps() {
        let mut t = Tracker::default();
        let now = Instant::now();
        assert_eq!(t.travel((0, 0), now), 0);
        assert_eq!(t.travel((3, 4), now), 5);
        assert_eq!(t.travel((4, 5), now), 1);
        assert_eq!(t.travel((5, 6), now), 1);
        assert_eq!(t.travel((6, 7), now), 2);
        assert_eq!(t.travel((-2400, 0), now), 0);
        let later = now + Duration::from_secs(2);
        assert_eq!(t.travel((-2300, 0), later), 0);
        assert_eq!(t.travel((-2290, 0), later), 10);
    }

    #[test]
    fn same_frame_clicks_update_separate_bins_and_pause_breaks_distance() {
        SESSION.replace(Tracker::default());
        let a = (i32::MIN, i32::MIN);
        let b = (i32::MAX, i32::MAX);
        sample((0, 0), &[a, b, b]);
        pause();
        sample((100, 0), &[]);
        let data = SESSION.take().data;
        assert_eq!(data.heat[0][0], 1);
        assert_eq!(data.heat[ROWS - 1][COLS - 1], 2);
        assert_eq!(data.total.clicks, 3);
        assert_eq!(data.total.distance_px, 0);
    }

    #[test]
    fn desktop_bins_clamp_and_support_monitors_to_the_left() {
        assert_eq!(bin(-1920, -1920, 3840, COLS), 0);
        assert_eq!(bin(0, -1920, 3840, COLS), COLS / 2);
        assert_eq!(bin(1919, -1920, 3840, COLS), COLS - 1);
        assert_eq!(bin(i32::MAX, i32::MIN, 3840, COLS), COLS - 1);
        assert_eq!(bin(-50, 0, 0, ROWS), 0);
    }

    #[test]
    fn week_ends_today_and_older_data_only_contributes_to_lifetime_totals() {
        let mut data = Snapshot::default();
        let clicks = |n| Totals {
            clicks: n,
            ..Totals::default()
        };
        data.add(357, clicks(3));
        data.add(364, clicks(7));
        data.add(364, clicks(1));
        data.add(365, clicks(5));
        let week = data.week_ending(365);
        assert_eq!(week[5].0, "12/31");
        assert_eq!(week[6].0, "1/1");
        assert_eq!(week.map(|(_, d)| d.clicks), [0, 0, 0, 0, 0, 8, 5]);
        assert_eq!(data.total.clicks, 16);
        assert_eq!(day_label(1154), "2/29");
        assert!(data.week_ending(372).iter().all(|(_, d)| d.clicks == 0));
    }

    #[test]
    fn saves_only_aggregates_and_preserves_unreadable_history() {
        let path = std::env::temp_dir().join(format!("curosu-stats-{}.json", std::process::id()));
        let mut t = Tracker::default();
        t.travel((1221, -810), Instant::now());
        t.record(Totals {
            clicks: 2,
            distance_px: 40,
            laps: 13,
            peak_rpm: 478,
        });
        t.data.heat[2][5] = 2;
        t.save(&path).unwrap();
        let mut next = Tracker::load(&path);
        next.record(Totals {
            laps: 1,
            peak_rpm: 151,
            ..Totals::default()
        });
        next.save(&path).unwrap();
        let data = Tracker::load(&path).data;
        assert_eq!(data.total.laps, 14);
        assert_eq!(data.total.peak_rpm, 478);
        assert_eq!(data.total.distance_px, 40);
        assert_eq!(data.heat[2][5], 2);
        let saved = fs::read_to_string(&path).unwrap();
        assert!(!saved.contains("previous") && !saved.contains("-810"));
        fs::write(&path, "[invalid").unwrap();
        let mut broken = Tracker::load(&path);
        assert!(broken.data.storage_error);
        broken.record(Totals {
            clicks: 1,
            ..Totals::default()
        });
        broken.save(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "[invalid");
        fs::remove_file(path).unwrap();
    }
}
