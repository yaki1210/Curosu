//! 设置：serde 结构体 + %APPDATA%\Curosu\settings.json 读写。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const MIN_CURSOR_WIDTH: f64 = 16.0;
pub const MAX_CURSOR_WIDTH: f64 = 64.0;
pub const MIN_CURSOR_OPACITY: f64 = 0.4;
pub const MAX_CURSOR_OPACITY: f64 = 1.0;
pub const MIN_TRAIL_LENGTH: f64 = 40.0;
pub const MAX_TRAIL_LENGTH: f64 = 500.0;
pub const DEFAULT_TRAIL_LENGTH: f64 = 180.0;
pub const MIN_TRAIL_WIDTH: f64 = 4.0;
pub const MAX_TRAIL_WIDTH: f64 = 32.0;
pub const DEFAULT_TRAIL_WIDTH: f64 = 14.0;

const fn default_cursor_opacity() -> f64 {
    1.0
}

const fn default_trail_length() -> f64 {
    DEFAULT_TRAIL_LENGTH
}

const fn default_trail_width() -> f64 {
    DEFAULT_TRAIL_WIDTH
}

const fn default_collect_stats() -> bool {
    true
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

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickEffect {
    #[default]
    Off,
    Ripple,
    Particles,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCursorRule {
    ShowInFullscreen,
    AlwaysHide,
}

/// 只保存用户明确指定的值，None 表示继续跟随全局设置。
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AppProfile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor_opacity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap_sound_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_sound_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub click_effect: Option<ClickEffect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor_trail: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trail_length: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trail_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spinner: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_while_typing: Option<bool>,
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
    #[serde(default)]
    pub click_effect: ClickEffect,
    #[serde(default)]
    pub cursor_trail: bool,
    #[serde(default = "default_trail_length")]
    pub trail_length: f64,
    #[serde(default = "default_trail_width")]
    pub trail_width: f64,
    #[serde(default)]
    pub spinner: bool,
    #[serde(default)]
    pub hide_while_typing: bool,
    #[serde(default)]
    pub low_power: bool,
    #[serde(default)]
    pub seasonal: bool,
    #[serde(default = "default_collect_stats")]
    pub collect_stats: bool,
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
    /// 与“始终隐藏”和全屏例外独立，按前台进程文件名匹配。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub app_profiles: BTreeMap<String, AppProfile>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cursor_width: 30.0,
            cursor_opacity: default_cursor_opacity(),
            animation_style: AnimationStyle::default(),
            shake_to_locate: false,
            locator_effect: LocatorEffect::default(),
            click_effect: ClickEffect::default(),
            cursor_trail: false,
            trail_length: DEFAULT_TRAIL_LENGTH,
            trail_width: DEFAULT_TRAIL_WIDTH,
            spinner: false,
            hide_while_typing: false,
            low_power: false,
            seasonal: false,
            collect_stats: default_collect_stats(),
            auto_start: false,
            tap_sound_enabled: true,
            tap_sound_volume: 1.0,
            hover_sound_enabled: true,
            hover_sound_volume: 1.0,
            hover_sound_as_resize_prompt: false,
            fullscreen_overlay_exclusions: String::new(),
            fullscreen_overlay_exclusion_executables: Vec::new(),
            always_hide_overlay_executables: Vec::new(),
            app_profiles: BTreeMap::new(),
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

pub(crate) fn same_executable(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(b)
    } else {
        a.to_lowercase() == b.to_lowercase()
    }
}

impl Settings {
    fn normalize(&mut self) {
        self.cursor_width = self.cursor_width.clamp(MIN_CURSOR_WIDTH, MAX_CURSOR_WIDTH);
        self.cursor_opacity = self
            .cursor_opacity
            .clamp(MIN_CURSOR_OPACITY, MAX_CURSOR_OPACITY);
        self.trail_length = self.trail_length.clamp(MIN_TRAIL_LENGTH, MAX_TRAIL_LENGTH);
        self.trail_width = self.trail_width.clamp(MIN_TRAIL_WIDTH, MAX_TRAIL_WIDTH);

        // 保留原有全屏例外字段。手工编辑产生冲突时，优先使用“始终隐藏”。
        let mut seen = std::collections::HashSet::new();
        for list in [
            &mut self.always_hide_overlay_executables,
            &mut self.fullscreen_overlay_exclusion_executables,
        ] {
            list.retain_mut(|name| {
                *name = name.trim().to_owned();
                !name.is_empty() && seen.insert(name.to_lowercase())
            });
        }
        for (exe, profile) in std::mem::take(&mut self.app_profiles) {
            self.set_app_profile(&exe, profile);
        }
    }

    pub fn app_profile(&self, executable: &str) -> AppProfile {
        self.app_profiles
            .iter()
            .find(|(name, _)| same_executable(name, executable))
            .map(|(_, p)| *p)
            .unwrap_or_default()
    }

    pub fn set_app_profile(&mut self, executable: &str, mut profile: AppProfile) {
        let executable = executable.trim();
        if executable.is_empty() {
            return;
        }
        self.app_profiles
            .retain(|name, _| !same_executable(name, executable));
        if profile != AppProfile::default() {
            profile.cursor_width = profile
                .cursor_width
                .map(|v| v.clamp(MIN_CURSOR_WIDTH, MAX_CURSOR_WIDTH));
            profile.cursor_opacity = profile
                .cursor_opacity
                .map(|v| v.clamp(MIN_CURSOR_OPACITY, MAX_CURSOR_OPACITY));
            profile.trail_length = profile
                .trail_length
                .map(|v| v.clamp(MIN_TRAIL_LENGTH, MAX_TRAIL_LENGTH));
            profile.trail_width = profile
                .trail_width
                .map(|v| v.clamp(MIN_TRAIL_WIDTH, MAX_TRAIL_WIDTH));
            self.app_profiles.insert(executable.to_owned(), profile);
        }
    }

    /// 为前台程序计算快照。切换窗口时重新以全局配置为基准，避免改写用户设置。
    pub fn effective_for(&self, executable: &str) -> Self {
        let mut effective = self.clone();
        if executable.is_empty() {
            return effective;
        }
        let p = self.app_profile(executable);
        effective.cursor_width = p.cursor_width.unwrap_or(self.cursor_width);
        effective.cursor_opacity = p.cursor_opacity.unwrap_or(self.cursor_opacity);
        effective.tap_sound_enabled = p.tap_sound_enabled.unwrap_or(self.tap_sound_enabled);
        effective.hover_sound_enabled = p.hover_sound_enabled.unwrap_or(self.hover_sound_enabled);
        effective.click_effect = p.click_effect.unwrap_or(self.click_effect);
        effective.cursor_trail = p.cursor_trail.unwrap_or(self.cursor_trail);
        effective.trail_length = p.trail_length.unwrap_or(self.trail_length);
        effective.trail_width = p.trail_width.unwrap_or(self.trail_width);
        effective.spinner = p.spinner.unwrap_or(self.spinner);
        effective.hide_while_typing = p.hide_while_typing.unwrap_or(self.hide_while_typing);
        effective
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
            .find(|(name, _)| same_executable(name, executable))
            .map(|(_, rule)| rule)
    }

    pub fn set_app_rule(&mut self, executable: &str, rule: Option<AppCursorRule>) {
        let executable = executable.trim();
        if executable.is_empty() || self.app_rule(executable) == rule {
            return;
        }
        self.always_hide_overlay_executables
            .retain(|name| !same_executable(name, executable));
        self.fullscreen_overlay_exclusion_executables
            .retain(|name| !same_executable(name, executable));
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
                s.normalize();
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
    use super::{AnimationStyle, AppCursorRule, AppProfile, ClickEffect, LocatorEffect, Settings};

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
        assert_eq!(settings, Settings::default());
        assert_eq!(settings.click_effect, ClickEffect::Off);
        assert_eq!(settings.trail_length, 180.0);
        assert_eq!(settings.trail_width, 14.0);
        assert!(!settings.spinner && !settings.cursor_trail && !settings.hide_while_typing);
        assert!(!settings.seasonal && !settings.low_power && settings.collect_stats);
        assert!(settings.app_profiles.is_empty());
    }

    #[test]
    fn trail_overrides_inherit_independently_and_survive_disabling() {
        let mut settings = Settings::default();
        let mut profile: AppProfile = serde_json::from_str(r#"{"cursor_trail":true}"#).unwrap();
        settings.set_app_profile("game.exe", profile);
        let legacy = settings.effective_for("game.exe");
        assert!(legacy.cursor_trail);
        assert_eq!(legacy.trail_length, settings.trail_length);
        assert_eq!(legacy.trail_width, settings.trail_width);

        profile.trail_length = Some(280.0);
        settings.set_app_profile("game.exe", profile);
        settings.trail_length = 96.0;
        settings.trail_width = 20.0;
        let effective = settings.effective_for("game.exe");
        assert_eq!(effective.trail_length, 280.0);
        assert_eq!(effective.trail_width, 20.0);

        profile.trail_length = None;
        profile.trail_width = Some(10.0);
        profile.cursor_trail = Some(false);
        settings.set_app_profile("game.exe", profile);
        let mut loaded: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(loaded, settings);
        loaded.cursor_trail = true;
        let mut restored = loaded.app_profile("game.exe");
        assert!(!loaded.effective_for("game.exe").cursor_trail);
        restored.cursor_trail = None;
        loaded.set_app_profile("game.exe", restored);
        let effective = loaded.effective_for("game.exe");
        assert!(effective.cursor_trail);
        assert_eq!(effective.trail_length, 96.0);
        assert_eq!(effective.trail_width, 10.0);
        assert_eq!(loaded.effective_for("other.exe"), loaded);
    }

    #[test]
    fn independent_profile_inherits_live_defaults_and_only_overrides_its_own_app() {
        let mut settings = Settings::default();
        let mut profile = AppProfile {
            cursor_width: Some(24.0),
            click_effect: Some(ClickEffect::Particles),
            cursor_trail: Some(true),
            hide_while_typing: Some(true),
            tap_sound_enabled: Some(false),
            ..Default::default()
        };
        settings.set_app_profile("  Éditeur.exe ", profile);
        assert_eq!(settings.app_rule("éditeur.EXE"), None);
        settings.click_effect = ClickEffect::Both;
        settings.cursor_opacity = 0.75;
        settings.spinner = true;
        let effective = settings.effective_for("éditeur.EXE");
        assert_eq!(effective.cursor_width, 24.0);
        assert_eq!(effective.cursor_opacity, 0.75);
        assert_eq!(effective.click_effect, ClickEffect::Particles);
        assert!(effective.cursor_trail && effective.hide_while_typing && effective.spinner);
        assert!(effective.hover_sound_enabled && !effective.tap_sound_enabled);
        assert_eq!(settings.effective_for(""), settings);
        assert_eq!(settings.effective_for("Éditeur2.exe"), settings);
        assert_eq!(settings.cursor_width, 30.0);
        profile.click_effect = None;
        settings.set_app_profile("éditeur.EXE", profile);
        assert_eq!(settings.app_profiles.len(), 1);
        assert_eq!(
            settings.effective_for("Éditeur.exe").click_effect,
            ClickEffect::Both
        );
        assert_eq!(settings.effective_for("Éditeur.exe").cursor_width, 24.0);
    }

    #[test]
    fn profiles_round_trip_independently_from_visibility_and_reset_without_empty_entries() {
        let mut settings = Settings {
            collect_stats: false,
            seasonal: true,
            low_power: true,
            click_effect: ClickEffect::Ripple,
            ..Default::default()
        };
        settings.set_app_rule("game.exe", Some(AppCursorRule::ShowInFullscreen));
        let profile = AppProfile {
            click_effect: Some(ClickEffect::Off),
            spinner: Some(false),
            hover_sound_enabled: Some(false),
            cursor_opacity: Some(0.8),
            ..Default::default()
        };
        settings.set_app_profile("Game.exe", profile);
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(saved["app_profiles"]["Game.exe"]["click_effect"], "off");
        assert!(saved["app_profiles"]["Game.exe"]
            .get("tap_sound_enabled")
            .is_none());
        let mut loaded: Settings = serde_json::from_value(saved).unwrap();
        assert_eq!(loaded, settings);
        assert!(!loaded.effective_for("game.exe").hover_sound_enabled);
        assert_eq!(
            loaded.effective_for("game.exe").click_effect,
            ClickEffect::Off
        );
        loaded.set_app_rule("GAME.EXE", None);
        assert_eq!(loaded.app_profile("game.exe"), profile);
        loaded.set_app_rule("game.exe", Some(AppCursorRule::AlwaysHide));
        loaded.set_app_profile("GAME.EXE", AppProfile::default());
        assert_eq!(loaded.app_rule("game.exe"), Some(AppCursorRule::AlwaysHide));
        assert!(loaded.app_profiles.is_empty());
        assert_eq!(loaded.effective_for("game.exe"), loaded);
    }

    #[test]
    fn manually_edited_profile_bounds_are_clamped_and_empty_profiles_are_ignored() {
        let mut settings = Settings {
            trail_length: 0.0,
            trail_width: 120.0,
            app_profiles: serde_json::from_str(
                r#"{
                    "   ": {"spinner":true},
                    " test.exe ": {"cursor_width":999,"cursor_opacity":0.1,"trail_length":999,"trail_width":-1},
                    "empty.exe":{}
                }"#,
            ).unwrap(),
            ..Default::default()
        };
        settings.normalize();
        assert_eq!(settings.trail_length, super::MIN_TRAIL_LENGTH);
        assert_eq!(settings.trail_width, super::MAX_TRAIL_WIDTH);
        assert_eq!(settings.app_profiles.len(), 1);
        let effective = settings.effective_for("TEST.exe");
        assert_eq!(effective.cursor_width, super::MAX_CURSOR_WIDTH);
        assert_eq!(effective.cursor_opacity, super::MIN_CURSOR_OPACITY);
        assert_eq!(effective.trail_length, super::MAX_TRAIL_LENGTH);
        assert_eq!(effective.trail_width, super::MIN_TRAIL_WIDTH);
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
        s.normalize();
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
