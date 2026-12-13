//! 进程存活期间累计使用时长。基准值只在启动时读取，界面刷新无需访问磁盘。
use std::fs;
use std::io;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

static SESSION: OnceLock<Session> = OnceLock::new();

struct Session {
    // 读取失败时仍显示本次运行时间，但不覆盖无法读取的历史记录。
    previous_ms: Option<u64>,
    started_ms: u64,
}

// 单调时钟以 100 ns 为单位，排除系统睡眠和休眠，不受手动校时影响。
fn awake_ms() -> u64 {
    let mut ticks = 0;
    unsafe { QueryUnbiasedInterruptTime(&mut ticks) };
    ticks / 10_000
}

impl Session {
    fn load(path: &Path, started_ms: u64) -> Self {
        let previous_ms = match fs::read_to_string(path) {
            Ok(value) => value.trim().parse().ok(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(0),
            Err(_) => None,
        };
        Self {
            previous_ms,
            started_ms,
        }
    }

    fn total_ms(&self, now_ms: u64) -> u64 {
        self.previous_ms
            .unwrap_or_default()
            .saturating_add(now_ms.saturating_sub(self.started_ms))
    }

    fn save(&self, path: &Path, now_ms: u64) -> io::Result<()> {
        if self.previous_ms.is_none() {
            return Err(io::Error::other("previous usage unavailable"));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, self.total_ms(now_ms).to_string())?;
        fs::rename(tmp, path)
    }
}

fn path() -> std::path::PathBuf {
    crate::settings::settings_path().with_file_name("usage-ms")
}

pub(crate) fn start() {
    SESSION.get_or_init(|| Session::load(&path(), awake_ms()));
}

pub(crate) fn save() {
    if let Some(session) = SESSION.get() {
        if let Err(e) = session.save(&path(), awake_ms()) {
            crate::log::log(&format!("usage: save failed: {e}"));
        }
    }
}

pub(crate) fn total() -> Duration {
    let ms = SESSION.get().map_or(0, |s| s.total_ms(awake_ms()));
    Duration::from_millis(ms)
}

pub(crate) fn display(time: Duration) -> String {
    let minutes = time.as_secs() / 60;
    let (days, hours, mins) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_whole_minutes_and_rolls_days_at_24_hours() {
        for (seconds, text) in [
            (0, "0m"),
            (59, "0m"),
            (60, "1m"),
            (3600, "1h 0m"),
            (86_399, "23h 59m"),
            (86_400, "1d 0h 0m"),
            (41 * 86_400 + 19 * 3600 + 38 * 60 + 59, "41d 19h 38m"),
        ] {
            assert_eq!(display(Duration::from_secs(seconds)), text);
        }
    }

    #[test]
    fn repeated_saves_and_restarts_only_count_time_running() {
        let path = std::env::temp_dir().join(format!("curosu-usage-{}", std::process::id()));
        let first = Session::load(&path, 10_000);
        assert_eq!(first.total_ms(10_000), 0);
        first.save(&path, 35_000).unwrap();
        first.save(&path, 40_125).unwrap();
        let second = Session::load(&path, 900_000);
        assert_eq!(second.total_ms(929_875), 60_000);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn unreadable_history_is_preserved_while_current_session_keeps_counting() {
        let path = std::env::temp_dir().join(format!("curosu-bad-usage-{}", std::process::id()));
        fs::write(&path, "invalid data").unwrap();
        let session = Session::load(&path, 10_000);
        assert_eq!(session.total_ms(80_000), 70_000);
        assert!(session.save(&path, 80_000).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "invalid data");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn milestones_require_full_elapsed_hours() {
        for (days, hours) in [(7, 168), (30, 720), (100, 2400), (365, 8760)] {
            let session = Session {
                previous_ms: Some(hours * 3_600_000 - 1),
                started_ms: 100,
            };
            assert_eq!(session.total_ms(100) / 86_400_000, days - 1);
            assert_eq!(session.total_ms(101) / 86_400_000, days);
        }
    }
}
