//! 应用光标规则。窗口标题用于选择和搜索，实际规则始终按程序文件名保存。

use super::*;
use crate::settings::{same_executable, AppProfile};
use egui::{vec2, Align2, Color32, Rect, Ui};
use std::collections::BTreeMap;

use super::controls::form_row as row;
mod profile;

fn rule_label(rule: AppCursorRule) -> &'static str {
    match rule {
        AppCursorRule::ShowInFullscreen => "全屏时仍显示",
        AppCursorRule::AlwaysHide => "始终隐藏",
    }
}

fn rule_picker(
    ui: &mut Ui,
    rect: Rect,
    caption: &str,
    rule: &mut Option<AppCursorRule>,
    adding: bool,
) {
    let value = rule.map(rule_label).unwrap_or(if adding {
        "选择规则…"
    } else {
        "默认显示规则"
    });
    let mut field = ui.child_ui(rect, *ui.layout(), None);
    form_dropdown(
        &mut field,
        "rule",
        rect.width(),
        caption,
        value,
        None,
        |ui| {
            if menu_option(ui, "默认显示规则", rule.is_none()).clicked() {
                *rule = None;
            }
            for option in [AppCursorRule::ShowInFullscreen, AppCursorRule::AlwaysHide] {
                if menu_option(ui, rule_label(option), *rule == Some(option)).clicked() {
                    *rule = Some(option);
                }
            }
        },
    );
}

impl SettingsApp {
    // 展开条目时再滚动，列表中可能有多个应用，且展开前后的行高不同。
    fn edit_app(&mut self, ui: &Ui, exe: String) {
        self.view.editing_app = Some(exe);
        let scroll = ui.make_persistent_id("scroll_to_profile");
        ui.data_mut(|d| d.insert_temp(scroll, true));
        ui.ctx().request_repaint();
    }

    fn window_picker(&mut self, ui: &mut Ui, settings: &Settings) {
        let rect = row(ui, 52.0);
        let mut field = ui.child_ui(rect, *ui.layout(), None);
        let selected = self.selected_window_executable.as_deref();
        let value = self
            .selectable_windows
            .iter()
            .find(|window| selected == Some(window.executable.as_str()))
            .map_or("选择窗口…", |window| window.label.as_str());
        let mut choice = None;
        form_dropdown(
            &mut field,
            "app_window",
            rect.width(),
            "正在运行的窗口",
            value,
            None,
            |ui| {
                if self.selectable_windows.is_empty() {
                    ui.label("未找到窗口，请先打开应用再刷新。");
                }
                for window in &self.selectable_windows {
                    let active = selected == Some(window.executable.as_str());
                    if menu_option(ui, &window.label, active).clicked() {
                        choice = Some(window.executable.clone());
                    }
                }
            },
        );
        if let Some(exe) = choice {
            self.selected_rule = settings.app_rule(&exe);
            self.selected_window_executable = Some(exe);
        }
    }

    pub(super) fn add_rule_section(&mut self, ui: &mut Ui, settings: &mut Settings) {
        section_title(ui, "添加应用", 50.0);
        self.window_picker(ui, settings);
        ui.add_space(4.0);
        let refresh = row(ui, 40.0);
        ui.painter().rect_filled(refresh, 5.0, ROW);
        text_at(
            ui,
            refresh.left_center() + vec2(9.0, 0.0),
            Align2::LEFT_CENTER,
            "找不到窗口？",
            14.0,
            TEXT,
        );
        let button = Rect::from_min_max(
            refresh.right_top() + vec2(-163.0, 5.0),
            refresh.right_bottom() - vec2(5.0, 5.0),
        );
        if action_button(ui, button, "刷新列表", false).clicked() {
            self.refresh_selectable_windows();
        }

        ui.add_space(4.0);
        let picker = row(ui, 52.0);
        let mut field = ui.child_ui_with_id_source(picker, *ui.layout(), "new_rule", None);
        if self.selected_window_executable.is_none() {
            field.disable();
        }
        rule_picker(
            &mut field,
            picker,
            "动画光标 · 可选",
            &mut self.selected_rule,
            true,
        );

        ui.add_space(4.0);
        let note = row(ui, 36.0);
        let hint = match self.selected_rule {
            Some(AppCursorRule::AlwaysHide) => "窗口模式和全屏模式下都隐藏动画光标。",
            Some(AppCursorRule::ShowInFullscreen) => "应用进入全屏后，仍然显示动画光标。",
            None => "保留默认显示规则也能单独配置光标和音效。",
        };
        ui.painter()
            .rect_filled(note, 5.0, Color32::from_rgb(70, 61, 92));
        text_at(
            ui,
            note.left_center() + vec2(9.0, 0.0),
            Align2::LEFT_CENTER,
            hint,
            13.5,
            LABEL,
        );

        ui.add_space(8.0);
        let submit = row(ui, 52.0);
        let current = self
            .selected_window_executable
            .as_deref()
            .and_then(|exe| settings.app_rule(exe));
        let label = if self.selected_rule == current {
            "独立配置"
        } else if current.is_some() {
            "更新规则"
        } else {
            "添加规则"
        };
        let mut save_ui = ui.child_ui(submit, *ui.layout(), None);
        if self.selected_window_executable.is_none() {
            save_ui.disable();
        }
        if action_button(&mut save_ui, submit, label, false).clicked() {
            if let Some(exe) = self.selected_window_executable.take() {
                let rule = self.selected_rule.take();
                if rule == current {
                    self.edit_app(ui, exe);
                } else {
                    settings.set_app_rule(&exe, rule);
                }
            }
        }
        ui.add_space(18.0);
    }

    pub(super) fn rule_list_section(&mut self, ui: &mut Ui, settings: &mut Settings, query: &str) {
        section_title(ui, "应用列表", 50.0);
        let query = query.trim().to_lowercase();
        let mut has_results = false;
        // 规则、独立配置和首次展开但尚未编辑的应用在列表里共用一个条目。
        let mut apps = BTreeMap::new();
        for exe in settings
            .app_rules()
            .map(|(exe, _)| exe)
            .chain(settings.app_profiles.keys().map(String::as_str))
            .chain(self.view.editing_app.as_deref())
        {
            apps.entry(exe.to_lowercase())
                .or_insert_with(|| exe.to_owned());
        }
        let scroll = ui.make_persistent_id("scroll_to_profile");
        // 在列表开头读取一次，点击列表中靠后的应用时等前一个编辑器收起后再定位。
        let scroll_requested = ui.data_mut(|d| d.remove_temp::<bool>(scroll)).is_some();
        for name in apps.into_values() {
            let exe = name.as_str();
            if !query.is_empty()
                && !exe.to_lowercase().contains(&query)
                && !self.selectable_windows.iter().any(|w| {
                    same_executable(&w.executable, exe) && w.label.to_lowercase().contains(&query)
                })
            {
                continue;
            }
            has_results = true;
            let line = row(ui, 52.0);
            let mut line_ui =
                ui.child_ui_with_id_source(line, *ui.layout(), ("app_rule", exe), None);
            let remove = Rect::from_min_max(line.right_top() - vec2(56.0, 0.0), line.max);
            let config = remove.translate(vec2(-60.0, 0.0));
            let mut field = line;
            field.max.x = config.left() - 4.0;
            let rule = settings.app_rule(exe);
            let mut selected = rule;
            rule_picker(&mut line_ui, field, exe, &mut selected, false);
            let mut expanded = self
                .view
                .editing_app
                .as_deref()
                .is_some_and(|app| same_executable(app, exe));
            let profile = settings.app_profile(exe);
            let label = if expanded { "收起" } else { "配置" };
            if action_button(
                &mut line_ui,
                config.shrink2(vec2(0.0, 5.0)),
                label,
                !expanded && profile == AppProfile::default(),
            )
            .on_hover_text("单独设置光标、动效和音效")
            .clicked()
            {
                expanded = !expanded;
                if expanded {
                    self.edit_app(ui, name.clone());
                } else {
                    self.view.editing_app = None;
                }
            }
            if action_button(&mut line_ui, remove.shrink2(vec2(0.0, 5.0)), "移除", true)
                .on_hover_text("移除显示规则和独立配置")
                .clicked()
            {
                if expanded {
                    self.view.editing_app = None;
                    expanded = false;
                }
                settings.set_app_profile(exe, AppProfile::default());
                selected = None;
            }
            if selected != rule {
                settings.set_app_rule(exe, selected);
                if self
                    .selected_window_executable
                    .as_deref()
                    .is_some_and(|app| same_executable(app, exe))
                {
                    self.selected_rule = selected;
                }
            }
            ui.add_space(4.0);
            if expanded {
                if scroll_requested {
                    let mut anchor = line;
                    anchor.min.y -= 62.0; // 为固定搜索栏留出高度。
                    ui.scroll_to_rect(anchor, Some(egui::Align::TOP));
                }
                let mut edited = profile;
                ui.push_id(("profile", exe), |ui| {
                    profile::editor(ui, settings, selected, &mut edited)
                });
                if edited != profile {
                    settings.set_app_profile(exe, edited);
                }
            }
        }
        let hint = if has_results {
            "移除应用会一并清除显示规则和独立配置。"
        } else if query.is_empty() {
            "尚未添加应用。"
        } else {
            "未找到匹配的应用。"
        };
        let footer = row(ui, 26.0);
        text_at(
            ui,
            footer.left_center(),
            Align2::LEFT_CENTER,
            hint,
            13.5,
            MUTED,
        );
        ui.add_space(10.0);
    }
}
