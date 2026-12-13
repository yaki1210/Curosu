//! 设置面板的侧栏、固定搜索栏与分区滚动。
use super::*;
use crate::settings::{ClickEffect, LocatorEffect};
use egui::{pos2, vec2, Align2, Color32, Context, FontId, Key, Layout, Rect, Sense, Stroke, Ui};

const HEADER: f32 = 145.0;
const COMPACT_HEADER: f32 = 59.0;
const ROW_GAP: f32 = 3.0;
const DROPDOWN_ROW: f32 = 52.0;
const USAGE_ROW: f32 = 36.0;
const SECTIONS: [&str; 4] = ["光标", "音效", "系统", "成就"];
const APP_SECTIONS: [&str; 2] = ["添加应用", "应用列表"];
pub(super) const CLICK_EFFECTS: [(&str, ClickEffect); 4] = [
    ("关闭", ClickEffect::Off),
    ("波纹", ClickEffect::Ripple),
    ("粒子", ClickEffect::Particles),
    ("波纹与粒子", ClickEffect::Both),
];
const LOCATOR_EFFECTS: [(&str, LocatorEffect); 5] = [
    ("光标放大", LocatorEffect::Magnify),
    ("聚光灯", LocatorEffect::Spotlight),
    ("十字准星", LocatorEffect::Crosshair),
    ("鼠标拖尾", LocatorEffect::Trail),
    ("白色直箭头", LocatorEffect::Arrow),
];

fn section_tops(s: &Settings, usage_row: bool) -> [f32; 4] {
    // 点击效果下拉框和四个开关在定位选项后面。
    let mut audio = 394.0 + DROPDOWN_ROW + ROW_GAP + 4.0 * (34.0 + ROW_GAP);
    if s.shake_to_locate {
        audio += ROW_GAP + DROPDOWN_ROW;
    }
    if s.cursor_trail {
        audio += 2.0 * (ROW_GAP + 52.0);
    }
    let system = audio + 264.0;
    let medals =
        system + 122.0 + 34.0 + ROW_GAP + if usage_row { ROW_GAP + USAGE_ROW } else { 0.0 };
    [0.0, audio, system, medals]
}

#[derive(Default)]
struct Navigation {
    query: String,
    active: usize,
    scroll_to: Option<usize>,
    max_scroll: f32,
}

#[derive(Default)]
pub(super) struct View {
    main: Navigation,
    rules: Navigation,
    in_rules: bool,
    in_profile: bool,
    pub(super) editing_app: Option<String>,
    images: Option<Images>,
    pub(super) shelf: medals::Shelf,
    pub(super) wysi_requested: bool,
}

struct Images {
    icon_size: u32,
    icons: Vec<egui::TextureHandle>,
}

pub(super) fn texture(
    ctx: &Context,
    name: &str,
    data: &[u8],
    width: u32,
    height: u32,
) -> egui::TextureHandle {
    let png = image::load_from_memory_with_format(data, image::ImageFormat::Png)
        .expect("embedded settings icon");
    let resized = png
        .resize_exact(width, height, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    let pixels =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &resized);
    ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR)
}

impl Images {
    fn new(ctx: &Context, icon_size: u32) -> Self {
        let raw: [&[u8]; 6] = [
            include_bytes!("../../assets/settings/select.png"),
            include_bytes!("../../assets/settings/audio.png"),
            include_bytes!("../../assets/settings/settings.png"),
            include_bytes!("../../assets/settings/crown.png"),
            include_bytes!("../../assets/settings/user-interface.png"),
            include_bytes!("../../assets/settings/graphics.png"),
        ];
        let icons = raw
            .iter()
            .enumerate()
            .map(|(i, bytes)| texture(ctx, &format!("sidebar-{i}"), bytes, icon_size, icon_size))
            .collect();
        Self { icon_size, icons }
    }
}

fn sidebar(
    ui: &mut Ui,
    rect: Rect,
    nav: &mut Navigation,
    icons: &[egui::TextureHandle],
    titles: &[&str],
    rules: bool,
) -> bool {
    let narrow = rect.width() < 100.0;
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, SIDE);
    let top = rect.center().y - 23.0 * titles.len() as f32;
    for (idx, title) in titles.iter().enumerate() {
        let row = Rect::from_min_size(
            pos2(rect.left(), top + idx as f32 * 46.0),
            vec2(rect.width(), 46.0),
        );
        let response = ui
            .interact(
                row,
                ui.make_persistent_id(("sidebar", title)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            nav.active = idx;
            nav.query.clear();
            nav.scroll_to = Some(idx);
            ui.memory_mut(|m| m.close_popup());
        }
        let active = nav.active == idx;
        let l = ui.ctx().animate_bool_with_time(
            response.id,
            active || response.hovered() || response.has_focus(),
            0.13,
        );
        let tint = MUTED.lerp_to_gamma(TEXT, l);
        if active {
            painter.rect_filled(
                Rect::from_center_size(
                    row.left_center() + vec2(if narrow { 9.0 } else { 16.0 }, 0.0),
                    vec2(4.0, 18.0),
                ),
                2.0,
                ACCENT,
            );
        }
        let icon_rect = Rect::from_center_size(
            row.left_center() + vec2(if narrow { 31.0 } else { 37.0 }, 0.0),
            vec2(20.0, 20.0),
        );
        painter.image(
            icons[idx].id(),
            icon_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            tint,
        );
        if narrow {
            response.on_hover_text(*title);
        } else {
            text_at(
                ui,
                row.left_center() + vec2(55.0, 0.0),
                Align2::LEFT_CENTER,
                title,
                15.0,
                tint,
            );
        }
    }
    let mut back = false;
    let bottom = if rules {
        let r = Rect::from_min_size(
            rect.left_bottom() - vec2(0.0, 150.0),
            vec2(rect.width(), 130.0),
        );
        let resp = ui
            .interact(r, ui.make_persistent_id("back"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let color = if resp.hovered() || resp.has_focus() {
            TEXT
        } else {
            MUTED
        };
        chevron(
            ui,
            r.center() - vec2(0.0, 11.0),
            vec2(-1.0, 0.0),
            11.5,
            color,
        );
        text_at(
            ui,
            r.center() + vec2(0.0, 17.0),
            Align2::CENTER_CENTER,
            "返回",
            14.0,
            color,
        );
        back = resp.clicked();
        r.top()
    } else {
        rect.bottom() - if narrow { 70.0 } else { 130.0 }
    };
    for (a, b) in [
        (rect.top(), top),
        (top + titles.len() as f32 * 46.0, bottom),
    ] {
        if b > a {
            let r = Rect::from_min_max(pos2(rect.left(), a), pos2(rect.right(), b));
            drag_window(ui, r);
        }
    }
    back
}

fn profile_link(ui: &mut Ui, side: Rect) -> bool {
    let narrow = side.width() < 100.0;
    let top = side.bottom() - if narrow { 70.0 } else { 130.0 };
    let r = Rect::from_min_max(pos2(side.left(), top), side.max).shrink(8.0);
    let link = ui
        .interact(r, ui.make_persistent_id("profile"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let tint = if link.hovered() || link.has_focus() {
        ui.painter().rect_filled(r, 6.0, BG);
        TEXT
    } else {
        MUTED
    };
    let p = if narrow {
        r.center()
    } else {
        r.min + vec2(22.0, 22.0)
    };
    for (i, h) in [10.0, 17.0, 13.0].into_iter().enumerate() {
        ui.painter().rect_filled(
            Rect::from_min_size(p + vec2(i as f32 * 6.0 - 8.0, 8.0 - h), vec2(4.0, h)),
            1.5,
            tint,
        );
    }
    if !narrow {
        text_at(
            ui,
            p + vec2(20.0, 0.0),
            Align2::LEFT_CENTER,
            "个人统计",
            15.0,
            tint,
        );
        chevron(
            ui,
            r.right_top() + vec2(-16.0, 22.0),
            vec2(1.0, 0.0),
            5.0,
            tint,
        );
    }
    link.on_hover_text("查看个人统计").clicked()
}

fn profile_page(ui: &mut Ui, side: Rect, body: Rect, s: &mut Settings, unlocked: Medals) -> bool {
    let back = sidebar(ui, side, &mut Navigation::default(), &[], &[], true);
    let (header, content) = body.split_top_bottom_at_y(body.top() + 66.0);
    drag_window(
        ui,
        Rect::from_min_max(header.min, header.max - vec2(86.0, 0.0)),
    );
    text_at(
        ui,
        header.left_center() + vec2(12.0, 0.0),
        Align2::LEFT_CENTER,
        "个人统计",
        29.0,
        TEXT,
    );
    for (offset, close) in [(63.0, false), (23.0, true)] {
        chrome_button(
            ui,
            Rect::from_center_size(header.right_top() + vec2(-offset, 22.0), vec2(38.0, 32.0)),
            close,
        );
    }
    let mut panel = ui.child_ui_with_id_source(
        content,
        Layout::top_down(egui::Align::Min),
        "profile-page",
        None,
    );
    panel.set_clip_rect(content);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .drag_to_scroll(false)
        .show(&mut panel, |ui| {
            switch(
                ui,
                "记录鼠标统计",
                &mut s.collect_stats,
                true,
                Some("仅在本机保存汇总数据。关闭后暂停更新，保留历史记录。使用时间仍会累计。"),
            );
            ui.add_space(8.0);
            profile::draw(ui, unlocked);
        });
    back || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
}

fn drag_window(ui: &Ui, r: Rect) {
    if ui
        .interact(
            r,
            ui.make_persistent_id(("drag", r.min.x as i32, r.min.y as i32)),
            Sense::drag(),
        )
        .drag_started()
    {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

fn chrome_button(ui: &Ui, r: Rect, close: bool) {
    let resp = ui.interact(r, ui.make_persistent_id(("window", close)), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            r,
            4.0,
            if close {
                Color32::from_rgb(185, 55, 89)
            } else {
                ROW
            },
        );
    }
    let p = r.center();
    let stroke = Stroke::new(2.0_f32, LABEL);
    if close {
        for dy in [-4.5, 4.5] {
            let d = vec2(4.5, dy);
            ui.painter().line_segment([p - d, p + d], stroke);
        }
    } else {
        ui.painter()
            .line_segment([p - vec2(5.5, 0.0), p + vec2(5.5, 0.0)], stroke);
    }
    if resp.clicked() {
        ui.ctx().send_viewport_cmd(if close {
            egui::ViewportCommand::Close
        } else {
            egui::ViewportCommand::Minimized(true)
        });
    }
    resp.on_hover_text(if close {
        "隐藏到托盘"
    } else {
        "最小化"
    });
}

/// 只有用户在主设置的搜索框实际编辑到 727 时，才向覆盖层发出一次解锁请求。
fn header(ui: &mut Ui, body: Rect, offset: f32, nav: &mut Navigation, rules: bool) -> bool {
    let slide = offset.clamp(0.0, HEADER - COMPACT_HEADER);
    let t = slide / (HEADER - COMPACT_HEADER);
    let r = Rect::from_min_size(body.min, vec2(body.width(), HEADER - slide));
    let mut header =
        ui.child_ui_with_id_source(r, Layout::top_down(egui::Align::Min), "header", None);
    header.set_clip_rect(r);
    let u = &mut header;
    let bg = BG.lerp_to_gamma(SIDE, t);
    u.painter().rect_filled(r, 0.0, bg);
    let (title, subtitle, placeholder) = if rules {
        (
            "应用独立配置",
            "仅当对应应用在前台时生效",
            "搜索已添加的应用",
        )
    } else {
        ("设置", "自定义 Curosu 的外观和行为", "输入以搜索")
    };
    let search = Rect::from_min_size(
        r.min + vec2(12.0, 104.0 - t * 92.0),
        vec2(r.width() - 34.0 - 68.0 * t, 35.0),
    );
    drag_window(
        u,
        Rect::from_min_max(r.min, pos2(r.right() - 80.0, search.top())),
    );
    if slide < 84.0 {
        text_at(
            u,
            r.min + vec2(12.0, 38.0 - slide),
            Align2::LEFT_CENTER,
            title,
            if r.width() < 355.0 { 29.0 } else { 34.0 },
            TEXT,
        );
        text_at(
            u,
            r.min + vec2(13.0, 72.0 - slide),
            Align2::LEFT_CENTER,
            subtitle,
            15.0,
            LABEL,
        );
    }
    for (offset, close) in [(63.0, false), (23.0, true)] {
        let button = Rect::from_center_size(
            r.right_top() + vec2(-offset, 22.0 + 7.0 * t),
            vec2(38.0, 32.0),
        );
        chrome_button(u, button, close);
    }
    let id = u.make_persistent_id(("search", rules));
    let input = search.shrink2(vec2(10.0, 5.0));
    u.painter()
        .rect_filled(search, 5.0, SIDE.lerp_to_gamma(BG, t));
    let edit = u.put(
        Rect::from_min_max(input.min, input.max - vec2(26.0, 0.0)),
        egui::TextEdit::singleline(&mut nav.query)
            .id(id)
            .frame(false)
            .font(FontId::proportional(15.0))
            .hint_text(egui::RichText::new(placeholder).color(Color32::from_rgb(162, 154, 174)))
            .vertical_align(egui::Align::Center),
    );
    if u.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
        edit.request_focus();
    }
    if edit.has_focus() {
        u.painter()
            .rect_stroke(search.shrink(1.0), 4.0, Stroke::new(1.5_f32, ACCENT));
    }
    let icon = search.right_center() - vec2(20.0, 0.0);
    let action = u
        .interact(
            Rect::from_center_size(icon, vec2(31.0, 31.0)),
            id.with("clear"),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let mut changed = edit.changed();
    if nav.query.is_empty() {
        u.painter()
            .circle_stroke(icon - vec2(2.0, 2.0), 6.8, Stroke::new(3.0_f32, TEXT));
        u.painter().line_segment(
            [icon + vec2(3.0, 3.0), icon + vec2(9.0, 9.0)],
            Stroke::new(3.5_f32, TEXT),
        );
    } else {
        for y in [-5.4, 5.4] {
            let d = vec2(5.4, y);
            u.painter()
                .line_segment([icon - d, icon + d], Stroke::new(2.0_f32, TEXT));
        }
        if action.clicked() {
            nav.query.clear();
            changed = true;
        }
    }
    if action.clicked() {
        edit.request_focus();
    }
    if changed {
        nav.scroll_to = Some(0);
        u.ctx().request_repaint();
    }
    !rules && edit.changed()
}

impl SettingsApp {
    pub(super) fn draw_settings(&mut self, ui: &mut Ui, s: &mut Settings, unlocked: Medals) {
        let screen = ui.max_rect();
        let width = if screen.width() >= 550.0 { 170.0 } else { 60.0 };
        let (side, body) = screen.split_left_right_at_x(screen.min.x + width);
        if self.view.in_profile {
            if profile_page(ui, side, body, s, unlocked) {
                self.view.in_profile = false;
                ui.ctx().request_repaint();
            }
            return;
        }
        let px = (20.0 * ui.ctx().pixels_per_point()).round() as u32;
        if self
            .view
            .images
            .as_ref()
            .is_none_or(|textures| textures.icon_size != px)
        {
            self.view.images = Some(Images::new(ui.ctx(), px));
        }
        let rules = self.view.in_rules;
        let nav = if rules {
            &mut self.view.rules
        } else {
            &mut self.view.main
        };
        let images = self.view.images.as_ref().unwrap();
        let (titles, icons) = if rules {
            (&APP_SECTIONS[..], &images.icons[4..])
        } else {
            (
                &SECTIONS[..if unlocked.is_empty() { 3 } else { 4 }],
                &images.icons[..4],
            )
        };
        let popup_open = ui.memory(|m| m.any_popup_open());
        let esc =
            !popup_open && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        let back = sidebar(ui, side, nav, icons, titles, rules);
        let mut open_profile = !rules && profile_link(ui, side);
        // 退出 +FL 的这一帧就恢复设置内容，避免只剩侧栏闪一下。
        let esc = esc && !self.view.shelf.cancel_flashlight();
        if rules || !nav.query.is_empty() || nav.scroll_to.is_some_and(|idx| idx != 3) {
            self.view.shelf.cancel_flashlight();
        }
        if esc && !nav.query.is_empty() {
            nav.query.clear();
            nav.scroll_to = Some(0);
        } else if back || esc {
            if rules {
                self.view.in_rules = false;
                self.view.editing_app = None;
                self.view.rules = Navigation::default();
            } else {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ui.memory_mut(|m| m.close_popup());
            ui.ctx().request_repaint();
            return;
        }

        let query = nav.query.trim().to_lowercase();
        // 窄侧栏只能容纳图标。窄窗口和搜索命中时把时长放进系统分区。
        let usage_row = if query.is_empty() {
            width < 100.0
        } else {
            "系统 已使用时间 累计时间 使用时长 运行时间 运行时长 total play time".contains(&query)
        };
        if !rules && width >= 100.0 && !usage_row {
            let origin = side.left_bottom() + vec2(22.0, -60.0);
            text_at(ui, origin, Align2::LEFT_CENTER, "已使用时间", 13.0, MUTED);
            text_at(
                ui,
                origin + vec2(0.0, 24.0),
                Align2::LEFT_CENTER,
                &crate::usage::display(crate::usage::total()),
                20.0,
                TEXT,
            );
        }
        let tops = section_tops(s, usage_row);
        let mut area = egui::ScrollArea::vertical()
            .id_source(("settings-scroll", rules))
            .auto_shrink([false, false])
            .drag_to_scroll(false);
        let jump = nav.scroll_to.take();
        if let Some(section) = jump {
            let target = if rules {
                [0.0, 465.0][section]
            } else {
                tops[section]
            };
            area =
                area.vertical_scroll_offset((target - COMPACT_HEADER).clamp(0.0, nav.max_scroll));
        }
        let mut panel = ui.child_ui_with_id_source(
            body,
            Layout::top_down(egui::Align::Min),
            ("panel", rules),
            None,
        );
        panel.set_clip_rect(body);
        let mut open_rules = false;
        let result = area.show_viewport(&mut panel, |content, viewport| {
            let mut clip = body;
            clip.min.y += (HEADER - viewport.min.y).max(COMPACT_HEADER);
            content.set_clip_rect(clip);
            content.add_space(HEADER);
            if rules {
                if query.is_empty() {
                    self.add_rule_section(content, s);
                }
                self.rule_list_section(content, s, &query);
            } else {
                let action = main_sections(
                    content,
                    s,
                    &query,
                    unlocked,
                    &mut self.view.shelf,
                    usage_row,
                );
                open_rules = action == Some(Page::Apps);
                open_profile |= action == Some(Page::Profile);
            }
            viewport.min.y
        });
        let nav = if rules {
            &mut self.view.rules
        } else {
            &mut self.view.main
        };
        let off = result.state.offset.y;
        let overflow = result.content_size.y - result.inner_rect.height();
        if nav.query.is_empty() {
            nav.max_scroll = overflow.max(0.0);
        }
        if jump.is_none()
            && nav.query.is_empty()
            && overflow > 0.0
            && (off - result.inner).abs() > 0.1
        {
            nav.active = if off <= 0.0 {
                0
            } else if off >= overflow - 1.0 {
                titles.len() - 1
            } else if rules {
                usize::from(off > 365.0)
            } else if off >= tops[2] - COMPACT_HEADER - 24.0 {
                2
            } else {
                usize::from(off > tops[1] - COMPACT_HEADER - 24.0)
            };
        }
        if header(ui, body, result.inner, nav, rules) {
            if nav.query == "727" && !unlocked.contains(Medal::Wysi) {
                self.view.wysi_requested = true;
            } else if nav.query.eq_ignore_ascii_case("+FL")
                && unlocked.can_earn_on_shelf(Medal::Flashlight)
            {
                nav.query.clear();
                nav.active = 3;
                nav.scroll_to = Some(3);
                self.view.shelf.start_flashlight();
                ui.ctx().request_repaint();
            }
        }
        if open_profile {
            self.view.shelf.cancel_flashlight();
            self.view.in_profile = true;
            ui.memory_mut(|m| m.close_popup());
            ui.ctx().request_repaint();
        } else if open_rules {
            self.refresh_selectable_windows();
            self.view.in_rules = true;
            self.view.rules = Navigation {
                scroll_to: Some(0),
                ..Default::default()
            };
            ui.ctx().request_repaint();
        }
    }
}

fn choice_row<T: Copy + Eq>(
    ui: &mut Ui,
    caption: &str,
    selected: &mut T,
    default: T,
    options: &[(&str, T)],
    hint: Option<&str>,
) {
    let r = form_row(ui, DROPDOWN_ROW);
    if *selected != default && revert(ui, ui.make_persistent_id(caption), r) {
        *selected = default;
    }
    let value = options
        .iter()
        .find(|(_, mode)| *mode == *selected)
        .map_or("", |(label, _)| *label);
    let mut child = ui.child_ui(r, *ui.layout(), None);
    form_dropdown(&mut child, caption, r.width(), caption, value, hint, |ui| {
        for &(label, mode) in options {
            if menu_option(ui, label, *selected == mode).clicked() {
                *selected = mode;
            }
        }
    });
}

#[derive(PartialEq)]
enum Page {
    Apps,
    Profile,
}

fn main_sections(
    ui: &mut Ui,
    s: &mut Settings,
    query: &str,
    unlocked: Medals,
    shelf: &mut medals::Shelf,
    usage_row: bool,
) -> Option<Page> {
    let mut found = false;
    let mut open = None;
    let hit = |title: &str| title.contains(query);
    let default = Settings::default();
    let cursor = hit("光标");
    let size = cursor || hit("光标大小 尺寸 宽度 px");
    let opacity = cursor || hit("光标不透明度 透明度");
    let animation = cursor || hit("松手动画 osu!lazer 经典 回弹 旋转");
    let locate = cursor
        || hit("晃动鼠标定位 快速晃动 查找鼠标 找到鼠标 寻找光标 放大指针 摇动 定位效果 光标拖尾")
        || hit("惯性追踪 弹簧伸缩 漫画箭头")
        || LOCATOR_EFFECTS.iter().any(|(label, _)| hit(label));
    let click = cursor || hit("点击效果 点击波纹 粒子 特效 ripple particles");
    let trail = cursor || hit("常驻拖尾 鼠标拖尾 光标拖尾 轨迹 拖尾长度 拖尾粗细 拖尾宽度 trail");
    let spinner = cursor || hit("转盘效果 转圈 圈数 转速 spinner rpm");
    let typing = cursor || hit("打字时隐藏光标 键盘输入 typing");
    let seasonal = cursor || hit("节日与日期彩蛋 特效 seasonal");
    if size || opacity || animation || locate || click || trail || spinner || typing || seasonal {
        found = true;
        section_title(ui, SECTIONS[0], 42.0);
        if size {
            slider(
                ui,
                "光标大小",
                &mut s.cursor_width,
                default.cursor_width,
                crate::settings::MIN_CURSOR_WIDTH,
                crate::settings::MAX_CURSOR_WIDTH,
                false,
            );
            ui.add_space(ROW_GAP);
        }
        if opacity {
            slider(
                ui,
                "不透明度",
                &mut s.cursor_opacity,
                default.cursor_opacity,
                crate::settings::MIN_CURSOR_OPACITY,
                crate::settings::MAX_CURSOR_OPACITY,
                true,
            );
            ui.add_space(ROW_GAP);
        }
        if animation {
            choice_row(
                ui,
                "松手动画",
                &mut s.animation_style,
                default.animation_style,
                &[
                    ("osu!lazer", AnimationStyle::Lazer),
                    ("经典", AnimationStyle::Classic),
                ],
                Some("osu!lazer 会弹性回正。经典模式在拖动松手后旋转三圈再回正。"),
            );
        }
        if locate {
            if animation {
                ui.add_space(ROW_GAP);
            }
            let was_enabled = s.shake_to_locate;
            switch(
                ui,
                "晃动鼠标定位",
                &mut s.shake_to_locate,
                default.shake_to_locate,
                Some("快速左右或上下晃动鼠标来寻找光标。拖动或全屏时不触发。"),
            );
            if s.shake_to_locate {
                ui.add_space(ROW_GAP);
                choice_row(
                    ui,
                    "定位效果",
                    &mut s.locator_effect,
                    default.locator_effect,
                    &LOCATOR_EFFECTS,
                    None,
                );
            } else if was_enabled {
                // 下拉框随开关消失后，egui 不再替它处理外部点击。
                ui.memory_mut(|m| m.close_popup());
            }
        }
        if click {
            ui.add_space(ROW_GAP);
            choice_row(
                ui,
                "点击效果",
                &mut s.click_effect,
                default.click_effect,
                &CLICK_EFFECTS,
                Some("按下鼠标时在点击处显示，进入全屏后暂停。"),
            );
        }
        if trail {
            ui.add_space(ROW_GAP);
            switch(
                ui,
                "常驻拖尾",
                &mut s.cursor_trail,
                default.cursor_trail,
                Some("移动时留下逐渐消退的光带。长度和粗细仅影响常驻拖尾。"),
            );
            if s.cursor_trail {
                ui.add_space(ROW_GAP);
                slider(
                    ui,
                    "拖尾长度",
                    &mut s.trail_length,
                    default.trail_length,
                    crate::settings::MIN_TRAIL_LENGTH,
                    crate::settings::MAX_TRAIL_LENGTH,
                    false,
                );
                ui.add_space(ROW_GAP);
                slider(
                    ui,
                    "拖尾粗细",
                    &mut s.trail_width,
                    default.trail_width,
                    crate::settings::MIN_TRAIL_WIDTH,
                    crate::settings::MAX_TRAIL_WIDTH,
                    false,
                );
            }
        }
        for (show, title, value, hint) in [
            (
                spinner,
                "转盘效果",
                &mut s.spinner,
                "按住鼠标绕按下点转满一圈，显示圈数和每分钟转速。",
            ),
            (
                seasonal,
                "节日与日期彩蛋",
                &mut s.seasonal,
                "在特定日期点击时显示限定特效，按本地日期切换。",
            ),
            (
                typing,
                "打字时隐藏光标",
                &mut s.hide_while_typing,
                "输入文字时暂时隐藏，移动、点击或滚动鼠标即可恢复。拖动和全屏时不隐藏。",
            ),
        ] {
            if show {
                ui.add_space(ROW_GAP);
                switch(ui, title, value, false, Some(hint));
            }
        }
        ui.add_space(8.0);
    }
    let audio = hit("音效 声音 音量");
    let tap = audio || hit("敲击音效 敲击音量 点击");
    let hover = audio || hit("悬停音效 悬停音量");
    let resize = audio || hit("仅在窗口边缘播放悬停音效 窗口拉伸时播放 调整大小");
    if tap || hover || resize {
        found = true;
        section_title(ui, SECTIONS[1], 38.0);
        if tap {
            switch(
                ui,
                "敲击音效",
                &mut s.tap_sound_enabled,
                default.tap_sound_enabled,
                None,
            );
            ui.add_space(ROW_GAP);
            ui.add_enabled_ui(s.tap_sound_enabled, |ui| {
                slider(
                    ui,
                    "敲击音量",
                    &mut s.tap_sound_volume,
                    default.tap_sound_volume,
                    0.0,
                    1.0,
                    true,
                )
            });
            ui.add_space(ROW_GAP);
        }
        if hover {
            switch(
                ui,
                "悬停音效",
                &mut s.hover_sound_enabled,
                default.hover_sound_enabled,
                None,
            );
            ui.add_space(ROW_GAP);
            ui.add_enabled_ui(s.hover_sound_enabled, |ui| {
                slider(
                    ui,
                    "悬停音量",
                    &mut s.hover_sound_volume,
                    default.hover_sound_volume,
                    0.0,
                    1.0,
                    true,
                )
            });
            ui.add_space(ROW_GAP);
        }
        if resize {
            switch(
                ui,
                "仅在窗口边缘播放悬停音效",
                &mut s.hover_sound_as_resize_prompt,
                default.hover_sound_as_resize_prompt,
                Some("开启后，仅当光标移到可调整大小的窗口边缘时播放悬停音效。"),
            );
        }
        ui.add_space(8.0);
    }
    let system = hit("系统");
    let auto = system || hit("开机自启 开机启动");
    let power = system || hit("低功耗模式 省电 节能 性能 帧率");
    let apps =
        system || hit("应用独立配置 应用光标规则 管理应用 全屏例外 始终隐藏 全屏时仍显示 游戏");
    let stats = !query.is_empty() && hit("个人统计 记录鼠标统计 热力图 点击次数 移动距离 profile");
    if auto || apps || usage_row || power || stats {
        found = true;
        section_title(ui, SECTIONS[2], 38.0);
        if auto {
            switch(ui, "开机自启", &mut s.auto_start, default.auto_start, None);
            ui.add_space(ROW_GAP);
        }
        if power {
            switch(
                ui,
                "低功耗模式",
                &mut s.low_power,
                false,
                Some("降低刷新频率和特效开销，停用高精度计时请求。"),
            );
            ui.add_space(ROW_GAP);
        }
        for (show, title, label, page) in [
            (apps, "应用独立配置", "管理应用", Page::Apps),
            (stats, "个人统计", "查看统计", Page::Profile),
        ] {
            if !show {
                continue;
            }
            let r = form_row(ui, 40.0);
            ui.painter().rect_filled(r, 5.0, ROW);
            text_at(
                ui,
                r.left_center() + vec2(9.0, 0.0),
                Align2::LEFT_CENTER,
                title,
                14.0,
                TEXT,
            );
            let button =
                Rect::from_min_max(r.right_top() + vec2(-163.0, 5.0), r.max - vec2(5.0, 5.0));
            if action_button(ui, button, label, false).clicked() {
                open = Some(page);
            }
        }
        if usage_row {
            if apps {
                ui.add_space(ROW_GAP);
            }
            let r = form_row(ui, USAGE_ROW).shrink2(vec2(9.0, 0.0));
            text_at(
                ui,
                r.left_center(),
                Align2::LEFT_CENTER,
                "已使用时间",
                14.0,
                LABEL,
            );
            text_at(
                ui,
                r.right_center(),
                Align2::RIGHT_CENTER,
                &crate::usage::display(crate::usage::total()),
                17.0,
                TEXT,
            );
        }
        ui.add_space(7.0);
    }
    if shelf.show(ui, SECTIONS[3], unlocked, query) {
        found = true;
    }
    if !found {
        let r = form_row(ui, 86.0);
        text_at(
            ui,
            r.center(),
            Align2::CENTER_CENTER,
            "没有找到匹配的设置",
            15.0,
            LABEL,
        );
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, Pos2, RawInput};

    fn app() -> SettingsApp {
        SettingsApp {
            view: View::default(),
            settings: Arc::new(Mutex::new(Settings::default())),
            hwnd: std::ptr::null_mut(),
            rx: channel().1,
            settings_hwnd_found: true,
            selectable_windows: vec![],
            selected_window_executable: None,
            selected_rule: None,
        }
    }

    fn hamster() -> Medals {
        Medals::for_test(&[Medal::HamsterWheel])
    }

    fn run_frame(
        ctx: &Context,
        app: &mut SettingsApp,
        s: &mut Settings,
        unlocked: Medals,
        events: Vec<Event>,
    ) -> egui::FullOutput {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(570.0, 780.0))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| app.draw_settings(ui, s, unlocked));
            },
        )
    }

    fn frame(
        ctx: &Context,
        app: &mut SettingsApp,
        s: &mut Settings,
        unlocked: bool,
        events: Vec<Event>,
    ) -> Vec<String> {
        let medals = if unlocked {
            hamster()
        } else {
            Medals::default()
        };
        run_frame(ctx, app, s, medals, events)
            .shapes
            .into_iter()
            .filter_map(|sh| match sh.shape {
                egui::Shape::Text(t) if sh.clip_rect.intersects(t.visual_bounding_rect()) => {
                    Some(t.galley.text().to_owned())
                }
                _ => None,
            })
            .collect()
    }

    fn slider_tip(out: &egui::FullOutput) -> Option<&egui::epaint::TextShape> {
        // 左侧是常驻数值，只检查右侧滑条区域的浮动提示。
        let mut tips = out.shapes.iter().filter_map(|sh| match &sh.shape {
            egui::Shape::Text(t) if t.pos.x > 330.0 => {
                let text = t.galley.text();
                (text.ends_with(" px") || text.ends_with('%')).then_some(t)
            }
            _ => None,
        });
        let tip = tips.next();
        assert!(tips.next().is_none());
        tip
    }

    fn label_pos(out: &egui::FullOutput, label: &str) -> Pos2 {
        // 搜索词可能和控件文字完全相同，排除固定搜索栏。
        out.shapes
            .iter()
            .rev()
            .find_map(|item| match &item.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    let p = t.visual_bounding_rect().center();
                    (item.clip_rect.contains(p) && item.clip_rect.bottom() > HEADER).then_some(p)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing visible control {label}"))
    }

    fn click_label(ctx: &Context, app: &mut SettingsApp, s: &mut Settings, label: &str) {
        run_frame(ctx, app, s, hamster(), vec![]);
        let out = run_frame(ctx, app, s, hamster(), vec![]);
        click_at(ctx, app, s, label_pos(&out, label));
    }

    fn click_at(ctx: &Context, app: &mut SettingsApp, s: &mut Settings, pos: Pos2) {
        run_frame(ctx, app, s, hamster(), vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            run_frame(
                ctx,
                app,
                s,
                hamster(),
                vec![Event::PointerButton {
                    pos,
                    pressed,
                    button: PointerButton::Primary,
                    modifiers: Default::default(),
                }],
            );
        }
    }

    #[test]
    fn slider_hover_keeps_one_opaque_line_and_a_steady_cursor() {
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        let mut s = Settings::default();
        run_frame(&ctx, &mut app, &mut s, hamster(), vec![]);
        for (x, title, value) in [
            (420.0, "光标大小", "30 px"),
            (530.0, "不透明度", "100%"),
            (538.0, "敲击音量", "100%"),
            (538.0, "悬停音量", "100%"),
        ] {
            app.view.main.query = title.to_owned();
            let layout = run_frame(&ctx, &mut app, &mut s, hamster(), vec![]);
            let y = label_pos(&layout, title).y + 10.;
            let mut events = vec![Event::PointerMoved(pos2(x, y))];
            for _ in 0..30 {
                let out = run_frame(
                    &ctx,
                    &mut app,
                    &mut s,
                    hamster(),
                    std::mem::take(&mut events),
                );
                assert_eq!(
                    out.platform_output.cursor_icon,
                    egui::CursorIcon::PointingHand
                );
                let tip = slider_tip(&out).expect("missing slider value");
                assert_eq!(tip.galley.text(), value);
                assert_eq!(tip.galley.rows.len(), 1);
                assert_eq!(tip.opacity_factor, 1.0);
                let bounds = tip.visual_bounding_rect();
                assert!(bounds.bottom() < y - 23.0 && bounds.right() < 570.0);
            }
        }
    }

    #[test]
    fn slider_value_follows_drag_until_release_and_skips_disabled_controls() {
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        let mut s = Settings {
            hover_sound_enabled: false,
            ..Default::default()
        };
        app.view.main.query = "音效".into();
        let layout = run_frame(&ctx, &mut app, &mut s, hamster(), vec![]);
        let y = label_pos(&layout, "悬停音量").y + 10.;
        let disabled = run_frame(
            &ctx,
            &mut app,
            &mut s,
            hamster(),
            vec![Event::PointerMoved(pos2(538., y))],
        );
        app.view.main.query.clear();
        let mut draw = |events| run_frame(&ctx, &mut app, &mut s, hamster(), events);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Default::default(),
        };
        draw(vec![]);
        assert!(slider_tip(&disabled).is_none());
        assert_eq!(
            disabled.platform_output.cursor_icon,
            egui::CursorIcon::Default
        );
        let start = pos2(420.0, 213.0);
        draw(vec![Event::PointerMoved(start), button(start, true)]);
        for (x, value) in [(330.0, "16 px"), (560.0, "64 px")] {
            let out = draw(vec![Event::PointerMoved(pos2(x, 354.0))]);
            assert_eq!(slider_tip(&out).unwrap().galley.text(), value);
            assert_eq!(
                out.platform_output.cursor_icon,
                egui::CursorIcon::PointingHand
            );
        }
        let released = draw(vec![button(pos2(560.0, 354.0), false)]);
        assert!(slider_tip(&released).is_none());
        assert_eq!(
            released.platform_output.cursor_icon,
            egui::CursorIcon::Default
        );
    }

    #[test]
    fn locked_medals_do_not_leak_through_search() {
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        let mut s = Settings::default();
        for (query, medal) in [
            ("cyclone", Medal::Cyclone),
            ("477", Medal::Cyclone),
            ("飓风", Medal::Cyclone),
            ("courier", Medal::CourierCatapult),
            ("快递弹射器", Medal::CourierCatapult),
            ("where am i", Medal::WhereAmI),
            ("rhythm", Medal::Rhythm),
            ("完美轨道", Medal::PerfectOrbit),
            ("infinity", Medal::Infinity),
            ("727", Medal::Wysi),
            ("seven days", Medal::SevenDays),
            ("thirty days", Medal::ThirtyDays),
            ("century club", Medal::CenturyClub),
            ("around the sun", Medal::AroundTheSun),
            ("gray thaumaturgy", Medal::GrayThaumaturgy),
            ("the strongest", Medal::TheStrongest),
            ("if fc", Medal::IfFc),
            ("b.b.k.k.b.k.k.", Medal::Bbkkbkk),
            ("2143", Medal::DeconstructionStar),
            ("illuminati:on", Medal::IlluminatiOn),
            ("are you afraid", Medal::Flashlight),
            ("there you are", Medal::ThereYouAre),
        ] {
            app.view.main.query = query.into();
            for unlocked in [hamster(), Medals::for_test(&Medal::ALL)] {
                let output = run_frame(&ctx, &mut app, &mut s, unlocked, vec![]);
                let has = |label: &str| {
                    output.shapes.iter().any(
                        |sh| matches!(&sh.shape, egui::Shape::Text(t) if t.galley.text() == label),
                    )
                };
                assert_eq!(has(medal.name()), unlocked.contains(medal));
                assert_eq!(has(medal.detail()), unlocked.contains(medal));
                assert_eq!(has("没有找到匹配的设置"), !unlocked.contains(medal));
                assert!(!has("Hamster Wheel"));
                assert!(!app.view.wysi_requested);
            }
        }
    }

    #[test]
    fn wysi_requires_an_actual_edit_of_the_main_search_and_only_fires_once() {
        for (rules, input, already_earned, trigger) in [
            (false, Event::Text("727".into()), false, true),
            (false, Event::Paste("727".into()), false, true),
            (false, Event::Paste("0727".into()), false, false),
            (false, Event::Text("727 ".into()), false, false),
            (false, Event::Text("727".into()), true, false),
            (true, Event::Text("727".into()), false, false),
        ] {
            let ctx = Context::default();
            let mut app = app();
            app.view.in_rules = rules;
            let unlocked = if already_earned {
                Medals::for_test(&[Medal::Wysi])
            } else {
                Medals::default()
            };
            let mut s = Settings::default();
            let pos = pos2(220., 122.);
            run_frame(&ctx, &mut app, &mut s, unlocked, vec![]);
            for pressed in [true, false] {
                run_frame(
                    &ctx,
                    &mut app,
                    &mut s,
                    unlocked,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            pressed,
                            button: PointerButton::Primary,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
            run_frame(&ctx, &mut app, &mut s, unlocked, vec![input]);
            assert_eq!(std::mem::take(&mut app.view.wysi_requested), trigger);
            run_frame(&ctx, &mut app, &mut s, unlocked, vec![]);
            assert!(!app.view.wysi_requested);
        }
    }

    #[test]
    fn flashlight_search_reveals_the_shelf_and_escape_cancels_the_challenge() {
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        let mut settings = Settings::default();
        let unlocked = Medals::for_test(&Medal::ALL[..12]);
        let mut draw =
            |app: &mut SettingsApp, events| run_frame(&ctx, app, &mut settings, unlocked, events);
        draw(&mut app, vec![]);
        let pos = pos2(220., 122.);
        for pressed in [true, false] {
            draw(
                &mut app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        pressed,
                        button: PointerButton::Primary,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
        for key in ["+", "f", "l"] {
            draw(&mut app, vec![Event::Text(key.into())]);
        }
        assert!(app.view.main.query.is_empty());
        assert_eq!(app.view.main.scroll_to, Some(3));
        let out = draw(&mut app, vec![]);
        assert!(out.shapes.iter().any(|item| matches!(
            &item.shape, egui::Shape::Text(t) if t.galley.text().contains("+FL")
                && item.clip_rect.contains_rect(t.visual_bounding_rect())
        )));
        // 搜索框、奖章区和侧栏共用窗口坐标。遮罩不随奖章网格的滚动偏移。
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(570.0, 780.0));
        let mask = |out: &egui::FullOutput| {
            out.shapes.iter().position(|item| {
                matches!(
                    &item.shape, egui::Shape::Mesh(m) if m.calc_bounds() == screen
                )
            })
        };
        let index = mask(&out).expect("进入 +FL 时搜索框处也应有聚光灯");
        assert!(out.shapes[index + 1..].iter().any(|item| matches!(
            &item.shape, egui::Shape::Text(t) if t.galley.text().contains("+FL")
        )));
        assert!(out.shapes[index + 1..].iter().any(|item| matches!(
            &item.shape, egui::Shape::Mesh(m) if m.calc_bounds().width() > 50.0
        )));
        let mut previous_texture = None;
        for pointer in [pos2(303.0, 29.0), pos2(228.0, 525.0), pos2(1.0, 779.0)] {
            let out = draw(&mut app, vec![Event::PointerMoved(pointer)]);
            let item = &out.shapes[mask(&out).unwrap()];
            assert!(item.clip_rect.contains_rect(screen));
            let egui::Shape::Mesh(m) = &item.shape else {
                unreachable!()
            };
            if let Some(id) = previous_texture.replace(m.texture_id) {
                assert_eq!(id, m.texture_id);
                assert!(!out.textures_delta.set.iter().any(|(tex, _)| *tex == id));
            }
            let mut uv = Rect::NOTHING;
            for vertex in &m.vertices {
                uv.extend_with(vertex.uv);
            }
            let center = screen.min + (pos2(0.5, 0.5) - uv.min) / uv.size() * screen.size();
            assert!(center.distance(pointer) < 0.1);
        }
        assert!(mask(&draw(&mut app, vec![Event::PointerGone])).is_none());
        assert!(mask(&draw(&mut app, vec![Event::PointerMoved(pos)])).is_some());
        assert!(app.view.shelf.action.is_none());
        let out = draw(
            &mut app,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        assert!(!app.view.shelf.cancel_flashlight());
        assert!(mask(&out).is_none());
        assert!(out.shapes.iter().any(|item| matches!(
            &item.shape, egui::Shape::Text(t) if t.galley.text() == "成就"
                && t.visual_bounding_rect().left() > 170.0
        )));
        assert!(!out.viewport_output.values().any(|v| v
            .commands
            .iter()
            .any(|c| matches!(c, egui::ViewportCommand::Close))));
    }

    #[test]
    fn full_shelf_is_four_columns_and_selects_the_correct_medal_after_filtering() {
        for width in [380., 570.] {
            let ctx = Context::default();
            setup_style(&ctx);
            let mut app = app();
            let mut s = Settings::default();
            let unlocked = Medals::for_test(&Medal::ALL);
            let mut draw = |app: &mut SettingsApp, events| {
                ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 780.))),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::none())
                            .show(ctx, |ui| app.draw_settings(ui, &mut s, unlocked));
                    },
                )
            };
            app.view.main.query = "成就".into();
            let out = draw(&mut app, vec![]);
            let icons: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|item| match &item.shape {
                    egui::Shape::Mesh(mesh) if mesh.calc_bounds().width() > 40. => {
                        Some(mesh.calc_bounds())
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(icons.len(), 20);
            for (index, rect) in icons.iter().enumerate() {
                assert!(rect.width() >= 58. && rect.width() <= 72.);
                assert_eq!(rect.center().x, icons[index % 4].center().x);
                assert_eq!(
                    rect.center().y,
                    icons[0].center().y + 92. * (index / 4) as f32
                );
            }
            for (i, medal) in Medal::ALL.into_iter().enumerate() {
                let out = draw(&mut app, vec![Event::PointerMoved(icons[i].center())]);
                for text in [medal.name(), medal.detail()] {
                    let line = out
                        .shapes
                        .iter()
                        .find_map(|item| match &item.shape {
                            egui::Shape::Text(t) if t.galley.text() == text => Some(t),
                            _ => None,
                        })
                        .unwrap();
                    assert_eq!(line.galley.rows.len(), 1);
                    assert!(
                        line.visual_bounding_rect().width()
                            <= icons[3].right() - icons[0].left() + 20.
                    );
                }
            }
            let last = icons.last().unwrap().center();
            for pressed in [true, false] {
                draw(
                    &mut app,
                    vec![Event::PointerButton {
                        pos: last,
                        pressed,
                        button: PointerButton::Primary,
                        modifiers: Default::default(),
                    }],
                );
            }
            assert_eq!(
                app.view.shelf.action.take(),
                Some(medals::Action::Replay(Medal::ThereYouAre))
            );
            app.view.main.query = "727".into();
            let out = draw(&mut app, vec![Event::PointerGone]);
            assert!(out.shapes.iter().any(|item| matches!(
                &item.shape, egui::Shape::Text(t) if t.galley.text() == Medal::Wysi.name()
            )));
            app.view.main.query.clear();
            draw(&mut app, vec![]);
            app.view.main.scroll_to = Some(3);
            let last_page = draw(&mut app, vec![]);
            assert!(last_page.shapes.iter().any(|item| matches!(
                &item.shape, egui::Shape::Text(t)
                    if t.galley.text().contains("点击重播") && item.clip_rect.contains_rect(t.visual_bounding_rect())
            )));
        }
    }

    #[test]
    fn medal_click_replays_and_only_a_fast_left_throw_earns_courier() {
        use medals::Action;
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        let mut s = Settings::default();
        app.view.main.query = "成就".into();
        let unlocked = Medals::for_test(&[Medal::Cyclone]);
        let mut draw = |events| {
            run_frame(&ctx, &mut app, &mut s, unlocked, events);
            app.view.shelf.action.take()
        };
        draw(vec![]);
        let start = pos2(365.0, 268.0);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Default::default(),
        };
        for (dx, dy, frames, expected) in [
            (0., 0., 1, Some(Action::Replay(Medal::Cyclone))),
            (100., 0., 3, None),
            (-80., 100., 3, None),
            (-25., 0., 2, None),
            (-100., 0., 30, None),
            (-100., 0., 3, Some(Action::Fling(Medal::Cyclone))),
        ] {
            draw(vec![Event::PointerMoved(start)]);
            assert_eq!(draw(vec![button(start, true)]), None);
            let distance = vec2(dx, dy);
            for i in 1..=frames {
                let p = start + distance * (i as f32 / frames as f32);
                assert_eq!(draw(vec![Event::PointerMoved(p)]), None);
            }
            assert_eq!(draw(vec![button(start + distance, false)]), expected);
            assert_eq!(draw(vec![]), None);
        }
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn hidden_medal_only_appears_after_unlock_even_in_search() {
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        let mut s = Settings::default();
        for query in ["", "hamster", "成就"] {
            app.view.main.query = query.to_owned();
            let labels = frame(&ctx, &mut app, &mut s, false, vec![]);
            assert!(!labels.iter().any(|t| t == "Hamster Wheel"));
            if query.is_empty() {
                assert!(!labels.iter().any(|t| t == "成就"));
            } else {
                assert!(labels.iter().any(|t| t == "没有找到匹配的设置"));
            }
        }
        let labels = frame(&ctx, &mut app, &mut s, true, vec![]);
        assert!(labels.iter().any(|t| t == "Hamster Wheel"));
    }

    #[test]
    fn usage_is_visible_before_any_unlock_and_searchable_at_both_widths() {
        for (width, query, in_sidebar) in [
            (570.0, "", true),
            (570.0, "已使用时间", false),
            (380.0, "total play time", false),
            (460.0, "系统", false),
        ] {
            let ctx = Context::default();
            setup_style(&ctx);
            let mut app = app();
            app.view.main.query = query.into();
            let mut s = Settings::default();
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 780.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::none())
                        .show(ctx, |ui| app.draw_settings(ui, &mut s, Medals::default()));
                },
            );
            let mut values = 0;
            for item in out.shapes {
                if let egui::Shape::Text(t) = item.shape {
                    let value = t.galley.text();
                    assert!(!matches!(value, "成就" | "没有找到匹配的设置"));
                    if value == "0m" {
                        values += 1;
                        assert_eq!(t.pos.x < 170.0, in_sidebar);
                        assert!(item.clip_rect.contains_rect(t.visual_bounding_rect()));
                    }
                }
            }
            assert_eq!(values, 1);
            assert_eq!(s, Settings::default());
        }
    }

    #[test]
    fn shake_locator_is_searchable_and_can_be_reset_to_off() {
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        let mut s = Settings::default();
        for query in [
            "快速晃动",
            "定位效果",
            "光标放大",
            "聚光灯",
            "十字准星",
            "鼠标拖尾",
            "白色直箭头",
            "箭头",
            "追踪",
            "伸缩",
        ] {
            app.view.main.query = query.to_owned();
            let labels = frame(&ctx, &mut app, &mut s, false, vec![]);
            assert!(labels.iter().any(|t| t == "晃动鼠标定位"));
            assert!(!labels.iter().any(|t| t == "光标大小" || t == "成就"));
        }
        for (x, enabled) in [(510.0, true), (557.0, false)] {
            let pos = pos2(x, 204.0);
            frame(
                &ctx,
                &mut app,
                &mut s,
                false,
                vec![Event::PointerMoved(pos)],
            );
            for pressed in [true, false] {
                frame(
                    &ctx,
                    &mut app,
                    &mut s,
                    false,
                    vec![Event::PointerButton {
                        pos,
                        pressed,
                        button: PointerButton::Primary,
                        modifiers: Default::default(),
                    }],
                );
            }
            assert_eq!(s.shake_to_locate, enabled);
            let labels = frame(&ctx, &mut app, &mut s, false, vec![]);
            assert_eq!(labels.iter().any(|t| t == "定位效果"), enabled);
            assert_eq!(labels.iter().any(|t| t == "光标放大"), enabled);
        }
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn locator_effect_menu_selects_every_mode_and_resets_independently() {
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        app.view.main.query = "定位".to_owned();
        let mut s = Settings {
            shake_to_locate: true,
            locator_effect: LocatorEffect::Spotlight,
            ..Settings::default()
        };
        let mut click = |s: &mut Settings, pos: Pos2| {
            frame(&ctx, &mut app, s, false, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    &ctx,
                    &mut app,
                    s,
                    false,
                    vec![Event::PointerButton {
                        pos,
                        pressed,
                        button: PointerButton::Primary,
                        modifiers: Default::default(),
                    }],
                );
            }
            run_frame(&ctx, &mut app, s, Medals::default(), vec![])
        };
        for (label, effect) in LOCATOR_EFFECTS {
            let out = click(&mut s, pos2(500.0, 245.0));
            let item = out.shapes.iter().find_map(|sh| match &sh.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            });
            click(&mut s, item.expect("missing locator menu option"));
            assert_eq!(s.locator_effect, effect);
            assert!(!ctx.memory(|m| m.any_popup_open()));
        }
        click(&mut s, pos2(500.0, 245.0));
        click(&mut s, pos2(510.0, 204.0));
        assert!(!s.shake_to_locate);
        assert!(!ctx.memory(|m| m.any_popup_open()));
        click(&mut s, pos2(510.0, 204.0));
        assert_eq!(s.locator_effect, LocatorEffect::Arrow);
        click(&mut s, pos2(557.0, 245.0));
        assert_eq!(s.locator_effect, LocatorEffect::Magnify);
        assert!(s.shake_to_locate);
    }

    #[test]
    fn expanded_cursor_controls_keep_section_links_aligned() {
        for (width, shake_to_locate, cursor_trail) in [
            (570.0, true, false),
            (460.0, true, false),
            (570.0, true, true),
            (380.0, false, true),
        ] {
            let ctx = Context::default();
            setup_style(&ctx);
            let mut app = app();
            let mut s = Settings {
                shake_to_locate,
                cursor_trail,
                ..Settings::default()
            };
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 1320.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::none())
                        .show(ctx, |ui| app.draw_settings(ui, &mut s, hamster()));
                },
            );
            let tops = section_tops(&s, width < 550.0);
            for idx in 1..SECTIONS.len() {
                let title = out.shapes.iter().find_map(|sh| match &sh.shape {
                    egui::Shape::Text(t)
                        if t.pos.x > width - 400.0 && t.galley.text() == SECTIONS[idx] =>
                    {
                        Some(t.pos.y + t.galley.size().y * 0.5)
                    }
                    _ => None,
                });
                let expected = tops[idx] + if idx == 3 { 22.0 } else { 20.0 };
                assert!(
                    (title.unwrap() - expected).abs() < 1.0,
                    "{idx} {title:?} {expected}"
                );
            }
        }
    }

    #[test]
    fn trail_sliders_keep_custom_values_and_reset_independently() {
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        let mut s = Settings {
            shake_to_locate: true,
            locator_effect: LocatorEffect::Trail,
            ..Settings::default()
        };
        app.view.main.query = "粗细".into();
        click_label(&ctx, &mut app, &mut s, "常驻拖尾");
        let out = run_frame(&ctx, &mut app, &mut s, hamster(), vec![]);
        let length_y = label_pos(&out, "拖尾长度").y + 10.0;
        let width_y = label_pos(&out, "拖尾粗细").y + 10.0;
        click_at(&ctx, &mut app, &mut s, pos2(542.0, length_y));
        click_at(&ctx, &mut app, &mut s, pos2(370.0, width_y));
        assert_eq!((s.trail_length, s.trail_width), (500.0, 4.0));

        click_label(&ctx, &mut app, &mut s, "常驻拖尾");
        let hidden = frame(&ctx, &mut app, &mut s, true, vec![]);
        assert!(!hidden.iter().any(|t| t == "拖尾长度" || t == "拖尾粗细"));
        click_label(&ctx, &mut app, &mut s, "常驻拖尾");
        assert_eq!((s.trail_length, s.trail_width), (500.0, 4.0));
        click_at(&ctx, &mut app, &mut s, pos2(557.0, length_y));
        assert_eq!((s.trail_length, s.trail_width), (180.0, 4.0));
        click_at(&ctx, &mut app, &mut s, pos2(557.0, width_y));
        assert_eq!((s.trail_length, s.trail_width), (180.0, 14.0));
        assert!(s.shake_to_locate && s.locator_effect == LocatorEffect::Trail);
    }

    #[test]
    fn new_controls_are_searchable_and_profile_can_pause_collection_and_return() {
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        let mut s = Settings::default();
        for label in [
            "常驻拖尾",
            "转盘效果",
            "节日与日期彩蛋",
            "打字时隐藏光标",
            "低功耗模式",
        ] {
            app.view.main.query = label.to_owned();
            click_label(&ctx, &mut app, &mut s, label);
        }
        assert!(s.cursor_trail && s.spinner && s.seasonal && s.hide_while_typing && s.low_power);
        app.view.main.query = "粒子".into();
        for (label, effect) in CLICK_EFFECTS.into_iter().rev() {
            click_label(&ctx, &mut app, &mut s, "点击效果");
            click_label(&ctx, &mut app, &mut s, label);
            assert_eq!(s.click_effect, effect);
        }
        app.view.main.query.clear();
        click_label(&ctx, &mut app, &mut s, "个人统计");
        assert!(app.view.in_profile && s.collect_stats);
        click_label(&ctx, &mut app, &mut s, "记录鼠标统计");
        assert!(!s.collect_stats);
        click_label(&ctx, &mut app, &mut s, "返回");
        assert!(!app.view.in_profile);
        app.view.main.query = "热力图".into();
        click_label(&ctx, &mut app, &mut s, "查看统计");
        assert!(app.view.in_profile);
    }

    #[test]
    fn setting_controls_and_section_links_are_clickable() {
        let ctx = Context::default();
        setup_style(&ctx);
        let mut app = app();
        let mut s = Settings::default();
        let mut click = |x, y| {
            let pos = pos2(x, y);
            frame(&ctx, &mut app, &mut s, true, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    &ctx,
                    &mut app,
                    &mut s,
                    true,
                    vec![Event::PointerButton {
                        pos,
                        pressed,
                        button: PointerButton::Primary,
                        modifiers: Default::default(),
                    }],
                );
            }
            frame(&ctx, &mut app, &mut s, true, vec![])
        };
        assert!(click(455.0, 214.0).iter().any(|t| t == "40 px"));
        assert!(click(557.0, 214.0).iter().any(|t| t == "30 px"));
        let labels = click(50.0, 459.0);
        assert!(labels.iter().any(|t| t == "Hamster Wheel"));
        assert!(click(50.0, 320.0).iter().any(|t| t == "光标大小"));
        click(50.0, 413.0);
        click_label(&ctx, &mut app, &mut s, "管理应用");
        assert!(app.view.in_rules);
        click_label(&ctx, &mut app, &mut s, "返回");
        click_label(&ctx, &mut app, &mut s, "音效");
        click_label(&ctx, &mut app, &mut s, "悬停音效");
        click_label(&ctx, &mut app, &mut s, "光标");
        click_label(&ctx, &mut app, &mut s, "晃动鼠标定位");
        assert!(s.shake_to_locate);
        assert!(!s.hover_sound_enabled);
        assert_eq!(s.cursor_width, 30.0);
    }
}
