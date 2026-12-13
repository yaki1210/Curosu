//! 设置：serde 结构体 + %APPDATA%\Curosu\settings.json 读写。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MIN_CURSOR_WIDTH: f64 = 16.0;
pub const MAX_CURSOR_WIDTH: f64 = 64.0;
pub const MIN_CURSOR_OPACITY: f64 = 0.4;
pub const MAX_CURSOR_OPACITY: f64 = 1.0;

const fn default_cursor_opacity() -> f64 {
    1.0
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationStyle {
    #[default]
    Lazer,
    Classic,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocatorEffect {
    #[default]
    Magnify,
    Spotlight,
    Crosshair,
    Trail,
    Arrow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCursorRule {
    ShowInFullscreen,
    AlwaysHide,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub cursor_width: f64,
    /// 动画覆盖层的全局不透明度；不影响安全桌面或原生系统鼠标。
    #[serde(default = "default_cursor_opacity")]
    pub cursor_opacity: f64,
    #[serde(default)]
    pub animation_style: AnimationStyle,
    /// 快速晃动鼠标时临时突出光标。旧配置和新安装均默认关闭。
    #[serde(default)]
    pub shake_to_locate: bool,
    /// 兼容已开启晃动定位的旧配置，默认继续使用放大效果。
    #[serde(default)]
    pub locator_effect: LocatorEffect,
    pub auto_start: bool,
    pub tap_sound_enabled: bool,
    pub tap_sound_volume: f64,
    pub hover_sound_enabled: bool,
    pub hover_sound_volume: f64,
    pub hover_sound_as_resize_prompt: bool,
    /// 全屏时仍保留动画覆盖层的窗口规则，每行一条。
    #[serde(default)]
    pub fullscreen_overlay_exclusions: String,
    /// 用户从设置窗口选择的程序名；全屏时保留动画覆盖层。
    #[serde(default)]
    pub fullscreen_overlay_exclusion_executables: Vec<String>,
    /// 这些程序位于前台时，窗口和全屏模式都交还光标给程序自身。
    #[serde(default)]
    pub always_hide_overlay_executables: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cursor_width: 30.0,
            cursor_opacity: default_cursor_opacity(),
            animation_style: AnimationStyle::default(),
            shake_to_locate: false,
            locator_effect: LocatorEffect::default(),
            auto_start: false,
            tap_sound_enabled: true,
            tap_sound_volume: 1.0,
            hover_sound_enabled: true,
            hover_sound_volume: 1.0,
            hover_sound_as_resize_prompt: false,
            fullscreen_overlay_exclusions: String::new(),
            fullscreen_overlay_exclusion_executables: Vec::new(),
            always_hide_overlay_executables: Vec::new(),
        }
    }
}

/// 设置文件路径。
pub fn settings_path() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    let mut p = PathBuf::from(base);
    p.push("Curosu");
    p.push("settings.json");
    p
}

fn legacy_settings_path() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    let mut p = PathBuf::from(base);
    p.push("OsuCursorRs");
    p.push("settings.json");
    p
}

/// 设置文件是否存在（首次启动判断）。
pub fn exists() -> bool {
    settings_path().exists() || legacy_settings_path().exists()
}

impl Settings {
    /// 保留原有全屏例外字段。手工编辑产生冲突时，优先使用“始终隐藏”。
    fn normalize_app_rules(&mut self) {
        let mut seen = std::collections::HashSet::new();
        for list in [
            &mut self.always_hide_overlay_executables,
            &mut self.fullscreen_overlay_exclusion_executables,
        ] {
            list.retain_mut(|name| {
                *name = name.trim().to_owned();
                !name.is_empty() && seen.insert(name.to_ascii_lowercase())
            });
        }
    }

    pub fn app_rules(&self) -> impl Iterator<Item = (&str, AppCursorRule)> {
        self.always_hide_overlay_executables
            .iter()
            .map(|name| (name.as_str(), AppCursorRule::AlwaysHide))
            .chain(
                self.fullscreen_overlay_exclusion_executables
                    .iter()
                    .map(|name| (name.as_str(), AppCursorRule::ShowInFullscreen)),
            )
    }

    pub fn app_rule(&self, executable: &str) -> Option<AppCursorRule> {
        self.app_rules()
            .find(|(name, _)| name.eq_ignore_ascii_case(executable))
            .map(|(_, rule)| rule)
    }

    pub fn set_app_rule(&mut self, executable: &str, rule: Option<AppCursorRule>) {
        let executable = executable.trim();
        if executable.is_empty() || self.app_rule(executable) == rule {
            return;
        }
        self.always_hide_overlay_executables
            .retain(|name| !name.eq_ignore_ascii_case(executable));
        self.fullscreen_overlay_exclusion_executables
            .retain(|name| !name.eq_ignore_ascii_case(executable));
        let list = match rule {
            Some(AppCursorRule::AlwaysHide) => &mut self.always_hide_overlay_executables,
            Some(AppCursorRule::ShowInFullscreen) => {
                &mut self.fullscreen_overlay_exclusion_executables
            }
            None => return,
        };
        list.push(executable.to_owned());
    }

    pub fn load() -> Self {
        let contents = std::fs::read_to_string(settings_path())
            .or_else(|_| std::fs::read_to_string(legacy_settings_path()))
            .ok();
        match contents.and_then(|s| serde_json::from_str::<Settings>(&s).ok()) {
            Some(mut s) => {
                s.normalize_app_rules();
                s.cursor_width = s.cursor_width.clamp(MIN_CURSOR_WIDTH, MAX_CURSOR_WIDTH);
                s.cursor_opacity = s
                    .cursor_opacity
                    .clamp(MIN_CURSOR_OPACITY, MAX_CURSOR_OPACITY);
                s
            }
            None => Settings::default(),
        }
    }

    pub fn save(&self) {
        let path = settings_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AnimationStyle, AppCursorRule, LocatorEffect, Settings};

    #[test]
    fn legacy_settings_default_the_fullscreen_exclusions() {
        let settings: Settings = serde_json::from_str(
            r#"{
                "cursor_width": 30.0,
                "auto_start": false,
                "tap_sound_enabled": true,
                "tap_sound_volume": 1.0,
                "hover_sound_enabled": true,
                "hover_sound_volume": 1.0,
                "hover_sound_as_resize_prompt": false
            }"#,
        )
        .expect("legacy settings should deserialize");

        assert!(settings.fullscreen_overlay_exclusions.is_empty());
        assert!(settings.fullscreen_overlay_exclusion_executables.is_empty());
        assert!(settings.always_hide_overlay_executables.is_empty());
        assert_eq!(settings.cursor_opacity, 1.0);
        assert_eq!(settings.animation_style, AnimationStyle::Lazer);
        assert!(!settings.shake_to_locate);
        assert_eq!(settings.locator_effect, LocatorEffect::Magnify);
    }

    #[test]
    fn shake_to_locate_is_opt_in_and_survives_restart() {
        let mut settings = Settings::default();
        assert!(!settings.shake_to_locate);
        settings.shake_to_locate = true;
        let mut old = serde_json::to_value(&settings).unwrap();
        old.as_object_mut().unwrap().remove("locator_effect");
        assert_eq!(serde_json::from_value::<Settings>(old).unwrap(), settings);
        for (effect, key) in [
            (LocatorEffect::Magnify, "magnify"),
            (LocatorEffect::Spotlight, "spotlight"),
            (LocatorEffect::Crosshair, "crosshair"),
            (LocatorEffect::Trail, "trail"),
            (LocatorEffect::Arrow, "arrow"),
        ] {
            settings.locator_effect = effect;
            let saved = serde_json::to_value(&settings).unwrap();
            assert_eq!(saved["locator_effect"], key);
            assert_eq!(serde_json::from_value::<Settings>(saved).unwrap(), settings);
        }
    }

    #[test]
    fn app_rules_are_exclusive_and_persist_across_restarts() {
        use AppCursorRule::*;
        let mut s = Settings::default();
        s.set_app_rule("vlc.exe", Some(ShowInFullscreen));
        s.set_app_rule("Heroes3.exe", Some(ShowInFullscreen));
        s.set_app_rule(" heroes3.EXE ", Some(AlwaysHide));
        s.set_app_rule("Heroes3.exe", Some(AlwaysHide));
        assert_eq!(s.app_rules().count(), 2);
        let saved = serde_json::to_string(&s).unwrap();
        let mut loaded: Settings = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded.app_rule("Heroes3.exe"), Some(AlwaysHide));
        assert_eq!(loaded.app_rule("VLC.EXE"), Some(ShowInFullscreen));
        loaded.set_app_rule("Heroes3.exe", Some(ShowInFullscreen));
        assert!(loaded.always_hide_overlay_executables.is_empty());
        loaded.set_app_rule("HEROES3.EXE", None);
        assert_eq!(loaded.app_rule("Heroes3.exe"), None);
        assert_eq!(loaded.app_rules().count(), 1);
    }

    #[test]
    fn manually_conflicting_rules_prefer_hiding_and_ignore_empty_names() {
        let mut s = Settings {
            fullscreen_overlay_exclusion_executables: vec!["game.exe".into(), "vlc.exe".into()],
            always_hide_overlay_executables: vec![
                " Game.exe ".into(),
                "GAME.EXE".into(),
                " ".into(),
            ],
            ..Settings::default()
        };
        s.normalize_app_rules();
        assert_eq!(s.app_rule("game.exe"), Some(AppCursorRule::AlwaysHide));
        assert_eq!(s.app_rule(""), None);
        assert_eq!(s.app_rules().count(), 2);
        s.set_app_rule("game.exe", None);
        assert_eq!(s.app_rule("game.exe"), None);
    }

    #[test]
    fn animation_style_round_trips() {
        for style in [AnimationStyle::Classic, AnimationStyle::Lazer] {
            let settings = Settings {
                animation_style: style,
                ..Settings::default()
            };
            let saved = serde_json::to_string(&settings).unwrap();
            let loaded: Settings = serde_json::from_str(&saved).unwrap();
            assert_eq!(loaded, settings);
        }
    }
}
