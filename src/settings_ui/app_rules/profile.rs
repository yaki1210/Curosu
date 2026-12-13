//! 前台程序的独立设置。选项明确区分继承和固定为当前值，修改即生效。

use super::*;
use crate::settings::{
    MAX_CURSOR_OPACITY, MAX_CURSOR_WIDTH, MAX_TRAIL_LENGTH, MAX_TRAIL_WIDTH, MIN_CURSOR_OPACITY,
    MIN_CURSOR_WIDTH, MIN_TRAIL_LENGTH, MIN_TRAIL_WIDTH,
};

fn choice<T: Copy + Eq>(
    ui: &mut Ui,
    title: &str,
    value: &mut Option<T>,
    global: T,
    options: &[(&str, T)],
) {
    let label = |v: T| {
        options
            .iter()
            .find(|(_, mode)| *mode == v)
            .map_or("", |(s, _)| *s)
    };
    let inherited = format!("跟随全局 · {}", label(global));
    let r = row(ui, 52.0);
    if value.is_some() && revert(ui, ui.make_persistent_id(title), r) {
        *value = None;
    }
    let selected = value.map_or(inherited.as_str(), label);
    let mut child = ui.child_ui(r, *ui.layout(), None);
    form_dropdown(&mut child, title, r.width(), title, selected, None, |ui| {
        if menu_option(ui, &inherited, value.is_none()).clicked() {
            *value = None;
        }
        for &(name, mode) in options {
            if menu_option(ui, name, *value == Some(mode)).clicked() {
                *value = Some(mode);
            }
        }
    });
    ui.add_space(3.0);
}

fn size_control(
    ui: &mut Ui,
    title: &str,
    value: &mut Option<f64>,
    global: f64,
    min: f64,
    max: f64,
    percent: bool,
) {
    let display = if percent {
        format!("{:.0}%", global * 100.0)
    } else {
        format!("{global:.0} px")
    };
    let caption = format!("自定义{title} · 全局 {display}");
    let mut enabled = value.is_some();
    switch(ui, &caption, &mut enabled, false, None);
    ui.add_space(3.0);
    if enabled {
        slider(
            ui,
            title,
            value.get_or_insert(global),
            global,
            min,
            max,
            percent,
        );
        ui.add_space(3.0);
    } else {
        *value = None;
    }
}

pub(super) fn editor(ui: &mut Ui, s: &Settings, rule: Option<AppCursorRule>, p: &mut AppProfile) {
    let note = row(ui, 34.0);
    let hint = if rule == Some(AppCursorRule::AlwaysHide) {
        "已设为始终隐藏，更改显示规则后生效。"
    } else {
        "自动保存。未单独设置的项目跟随全局。"
    };
    text_at(
        ui,
        note.left_center() + vec2(9.0, 0.0),
        Align2::LEFT_CENTER,
        hint,
        13.5,
        MUTED,
    );
    size_control(
        ui,
        "光标大小",
        &mut p.cursor_width,
        s.cursor_width,
        MIN_CURSOR_WIDTH,
        MAX_CURSOR_WIDTH,
        false,
    );
    size_control(
        ui,
        "不透明度",
        &mut p.cursor_opacity,
        s.cursor_opacity,
        MIN_CURSOR_OPACITY,
        MAX_CURSOR_OPACITY,
        true,
    );
    choice(
        ui,
        "点击效果",
        &mut p.click_effect,
        s.click_effect,
        &layout::CLICK_EFFECTS,
    );
    let toggles = &[("开启", true), ("关闭", false)];
    choice(ui, "常驻拖尾", &mut p.cursor_trail, s.cursor_trail, toggles);
    if p.cursor_trail.unwrap_or(s.cursor_trail) {
        size_control(
            ui,
            "拖尾长度",
            &mut p.trail_length,
            s.trail_length,
            MIN_TRAIL_LENGTH,
            MAX_TRAIL_LENGTH,
            false,
        );
        size_control(
            ui,
            "拖尾粗细",
            &mut p.trail_width,
            s.trail_width,
            MIN_TRAIL_WIDTH,
            MAX_TRAIL_WIDTH,
            false,
        );
    }
    for (caption, value, global) in [
        ("转盘效果", &mut p.spinner, s.spinner),
        (
            "打字时隐藏光标",
            &mut p.hide_while_typing,
            s.hide_while_typing,
        ),
        ("敲击音效", &mut p.tap_sound_enabled, s.tap_sound_enabled),
        (
            "悬停音效",
            &mut p.hover_sound_enabled,
            s.hover_sound_enabled,
        ),
    ] {
        choice(ui, caption, value, global, toggles);
    }
    if *p != AppProfile::default() {
        let reset = row(ui, 36.0);
        if action_button(ui, reset, "全部跟随全局", true)
            .on_hover_text("清除独立配置，保留显示规则")
            .clicked()
        {
            *p = AppProfile::default();
        }
    }
    ui.add_space(12.0);
}
