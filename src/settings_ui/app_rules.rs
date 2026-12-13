//! 应用光标规则。窗口标题用于选择和搜索，实际规则始终按程序文件名保存。

use super::*;
use egui::{vec2, Align2, Color32, Rect, Ui};

use super::controls::form_row as row;

fn rule_label(rule: AppCursorRule) -> &'static str {
    match rule {
        AppCursorRule::ShowInFullscreen => "全屏时仍显示",
        AppCursorRule::AlwaysHide => "始终隐藏",
    }
}

fn rule_picker(ui: &mut Ui, rect: Rect, caption: &str, rule: &mut Option<AppCursorRule>) {
    let value = rule.map(rule_label).unwrap_or("选择规则…");
    let mut field = ui.child_ui(rect, *ui.layout(), None);
    form_dropdown(
        &mut field,
        "rule",
        rect.width(),
        caption,
        value,
        None,
        |ui| {
            for option in [AppCursorRule::ShowInFullscreen, AppCursorRule::AlwaysHide] {
                if menu_option(ui, rule_label(option), *rule == Some(option)).clicked() {
                    *rule = Some(option);
                }
            }
        },
    );
}

impl SettingsApp {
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
        section_title(ui, "添加规则", 50.0);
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
        rule_picker(&mut field, picker, "动画光标", &mut self.selected_rule);

        ui.add_space(4.0);
        let note = row(ui, 36.0);
        let hint = match self.selected_rule {
            Some(AppCursorRule::AlwaysHide) => "窗口模式和全屏模式下都隐藏动画光标。",
            Some(AppCursorRule::ShowInFullscreen) => "应用进入全屏后，仍然显示动画光标。",
            None if note.width() < 332.0 => "默认在窗口模式下显示，全屏时隐藏。",
            None => "默认情况下，窗口模式显示动画光标，全屏时隐藏。",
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
        let can_save = self.selected_window_executable.is_some()
            && self.selected_rule.is_some()
            && self.selected_rule != current;
        let label = if current.is_some() {
            "更新规则"
        } else {
            "添加规则"
        };
        let mut save_ui = ui.child_ui(submit, *ui.layout(), None);
        if !can_save {
            save_ui.disable();
        }
        if action_button(&mut save_ui, submit, label, false).clicked() {
            if let Some(exe) = self.selected_window_executable.take() {
                settings.set_app_rule(&exe, self.selected_rule.take());
            }
        }
        ui.add_space(18.0);
    }

    pub(super) fn rule_list_section(&mut self, ui: &mut Ui, settings: &mut Settings, query: &str) {
        section_title(ui, "规则列表", 50.0);
        let query = query.trim().to_lowercase();
        let mut has_results = false;
        let mut edit = None;
        for (exe, rule) in settings.app_rules() {
            if !query.is_empty()
                && !exe.to_lowercase().contains(&query)
                && !self.selectable_windows.iter().any(|w| {
                    w.executable.eq_ignore_ascii_case(exe)
                        && w.label.to_lowercase().contains(&query)
                })
            {
                continue;
            }
            has_results = true;
            let line = row(ui, 52.0);
            let mut line_ui =
                ui.child_ui_with_id_source(line, *ui.layout(), ("app_rule", exe), None);
            let remove = Rect::from_min_max(line.right_top() - vec2(76.0, 0.0), line.max);
            let mut field = line;
            field.max.x = remove.left() - 4.0;
            let mut selected = Some(rule);
            rule_picker(&mut line_ui, field, exe, &mut selected);
            ui.painter().rect_filled(remove, 5.0, ROW);
            if action_button(&mut line_ui, remove.shrink(5.0), "移除", true)
                .on_hover_text("恢复默认行为")
                .clicked()
            {
                selected = None;
            }
            if selected != Some(rule) {
                edit = Some((exe.to_owned(), selected));
            }
            ui.add_space(4.0);
        }
        if let Some((exe, rule)) = edit {
            settings.set_app_rule(&exe, rule);
            if self
                .selected_window_executable
                .as_ref()
                .is_some_and(|name| name.eq_ignore_ascii_case(&exe))
            {
                self.selected_rule = rule;
            }
        }
        let hint = if has_results {
            "移除规则后，应用将恢复默认行为。"
        } else if query.is_empty() {
            "尚未添加应用规则。"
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
