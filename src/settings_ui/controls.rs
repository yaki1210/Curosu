//! 控件按 osu!lazer 的 FormControl、FormSliderBar 和 SwitchButton 排版。
use egui::{
    pos2, vec2, Align2, Color32, Context, FontId, Id, Key, Pos2, Rect, Response, Sense, Stroke, Ui,
};

pub(super) const BG: Color32 = Color32::from_rgb(48, 46, 56);
pub(super) const SIDE: Color32 = Color32::from_rgb(36, 34, 42);
pub(super) const ROW: Color32 = Color32::from_rgb(44, 42, 51);
pub(super) const DIVIDER: Color32 = Color32::from_rgb(24, 23, 28);
pub(super) const TEXT: Color32 = Color32::WHITE;
pub(super) const LABEL: Color32 = Color32::from_rgb(224, 219, 240);
pub(super) const MUTED: Color32 = Color32::from_rgb(163, 148, 209);
pub(super) const ACCENT: Color32 = Color32::from_rgb(140, 102, 255);
pub(super) const BUTTON: Color32 = Color32::from_rgb(89, 51, 204);
const TRACK: Color32 = Color32::from_rgb(102, 76, 178);
const THUMB: Color32 = Color32::from_rgb(127, 93, 232);
const HOVER: Color32 = Color32::from_rgb(60, 57, 70);

pub(super) fn setup_style(ctx: &Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::Vec2::ZERO;
    style.spacing.menu_margin = egui::Margin::same(7.0);
    style.spacing.scroll = egui::style::ScrollStyle::floating();
    let scroll = &mut style.spacing.scroll;
    scroll.bar_width = 6.0;
    scroll.floating_width = 3.0;
    scroll.floating_allocated_width = 0.0;
    scroll.bar_inner_margin = 0.0;
    scroll.dormant_handle_opacity = 0.0;
    style.interaction.tooltip_delay = 0.35;
    style.animation_time = 0.14;
    style.visuals = egui::Visuals::dark();
    let v = &mut style.visuals;
    v.override_text_color = Some(TEXT);
    v.window_fill = SIDE;
    v.panel_fill = BG;
    v.window_stroke = Stroke::new(2.0_f32, ACCENT);
    v.menu_rounding = egui::Rounding::same(5.0);
    v.popup_shadow.blur = 12.0;
    v.popup_shadow.offset = vec2(0.0, 2.0);
    v.selection.bg_fill = TRACK;
    v.selection.stroke.color = TEXT;
    ctx.set_style(style);
}

pub(super) fn text_at(ui: &Ui, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32) {
    ui.painter()
        .text(pos, align, text, FontId::proportional(size), color);
}

fn clipped_text(
    ui: &Ui,
    pos: Pos2,
    max_width: f32,
    text: &str,
    size: f32,
    color: Color32,
) -> (Rect, bool) {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::proportional(size),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width);
    let galley = ui.painter().layout_job(job);
    let rect = Align2::LEFT_CENTER.anchor_size(pos, galley.size());
    let elided = galley.elided;
    ui.painter().galley(rect.min, galley, color);
    (rect, elided)
}

pub(super) fn section_title(ui: &mut Ui, title: &str, height: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect_filled(
        Rect::from_min_size(r.min, vec2(r.width(), 2.0)),
        0.0,
        DIVIDER,
    );
    text_at(
        ui,
        r.left_center() + vec2(12.0, 1.0),
        Align2::LEFT_CENTER,
        title,
        20.0,
        TEXT,
    );
}

pub(super) fn chevron(ui: &Ui, center: Pos2, direction: egui::Vec2, radius: f32, color: Color32) {
    let offset = direction * (radius * 0.43);
    let arm = direction.rot90() * radius;
    ui.painter().add(egui::Shape::line(
        vec![
            center - offset - arm,
            center + offset,
            center - offset + arm,
        ],
        Stroke::new(radius * 0.39, color),
    ));
}

fn hint_icon(ui: &Ui, center: Pos2, hint: &str) {
    ui.painter().circle_filled(center, 5.6, LABEL);
    text_at(ui, center, Align2::CENTER_CENTER, "?", 11.0, SIDE);
    let r = Rect::from_center_size(center, vec2(17.0, 17.0));
    ui.interact(r, ui.make_persistent_id(("hint", hint)), Sense::hover())
        .on_hover_text(hint);
}

fn control_background(ui: &Ui, rect: Rect, response: &Response, active: bool) {
    let over = response.hovered() || response.has_focus() || active;
    let amount = ui
        .ctx()
        .animate_bool_with_time(response.id.with("highlight"), over, 0.12);
    ui.painter()
        .rect_filled(rect, 5.0, ROW.lerp_to_gamma(HOVER, amount * 0.7));
    if amount > 0.001 {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            4.0,
            Stroke::new(2.0_f32, ACCENT.gamma_multiply(amount)),
        );
    }
}

pub(super) fn form_dropdown(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    width: f32,
    caption: &str,
    value: &str,
    hint: Option<&str>,
    menu: impl FnOnce(&mut Ui),
) -> Response {
    let id = ui.make_persistent_id(id);
    let popup = id.with("options");
    let (_, r) = ui.allocate_space(vec2(width, 52.0));
    let response = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup));
    }
    let open = ui.memory(|m| m.is_popup_open(popup));
    control_background(ui, r, &response, open);
    let (label, short_caption) = clipped_text(
        ui,
        r.min + vec2(9.0, 16.0),
        width - 62.0,
        caption,
        13.0,
        LABEL,
    );
    if let Some(hint) = hint {
        hint_icon(ui, label.right_center() + vec2(11.0, 0.0), hint);
    }
    let (_, short_value) =
        clipped_text(ui, r.min + vec2(9.0, 35.0), width - 46.0, value, 16.0, TEXT);
    if short_caption || short_value {
        response
            .clone()
            .on_hover_text(format!("{caption}\n{value}"));
    }
    chevron(
        ui,
        r.right_center() - vec2(22.0, 0.0),
        vec2(0.0, if open { -1.0 } else { 1.0 }),
        6.8,
        TEXT,
    );
    if open {
        let above = ui.ctx().screen_rect().bottom() - r.bottom() < 225.0 && r.top() > 225.0;
        let mut anchor = response.clone();
        anchor.rect = r.expand2(vec2(0.0, 5.0));
        egui::popup_above_or_below_widget(
            ui,
            popup,
            &anchor,
            if above {
                egui::AboveOrBelow::Above
            } else {
                egui::AboveOrBelow::Below
            },
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_max_width((width - 18.0).max(60.0));
                egui::ScrollArea::vertical()
                    .max_height(196.0)
                    .auto_shrink([false, true])
                    .show(ui, menu);
            },
        );
    }
    response
}

pub(super) fn menu_option(ui: &mut Ui, text: &str, selected: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let over = resp.hovered() || resp.has_focus();
    if over || selected {
        ui.painter()
            .rect_filled(r, 5.0, if over { TRACK } else { HOVER });
    }
    if over {
        chevron(
            ui,
            r.left_center() + vec2(9.0, 0.0),
            vec2(1.0, 0.0),
            3.8,
            SIDE,
        );
    }
    let (_, truncated) = clipped_text(
        ui,
        r.left_center() + vec2(17.0, 0.0),
        r.width() - 25.0,
        text,
        15.0,
        TEXT,
    );
    if truncated {
        resp.clone().on_hover_text(text);
    }
    if resp.clicked() {
        ui.memory_mut(|m| m.close_popup());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn action_button(ui: &mut Ui, rect: Rect, label: &str, muted: bool) -> Response {
    let resp = ui
        .interact(rect, ui.next_auto_id().with(label), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = ui.ctx().animate_bool_with_time(
        resp.id.with("hover"),
        resp.hovered() || resp.has_focus(),
        0.14,
    );
    let color = if muted {
        Color32::from_rgb(69, 61, 92)
    } else {
        BUTTON
    };
    let paint = ui.painter().with_clip_rect(rect);
    paint.rect_filled(
        rect,
        if rect.height() > 45.0 { 9.0 } else { 4.0 },
        color.lerp_to_gamma(ACCENT, hover * 0.63),
    );
    // lazer 按钮上的三角纹理。用局部裁剪，避免图案延伸到相邻控件。
    let w = rect.width();
    let h = rect.height();
    for (x, y, size, opacity) in [
        (0.11, 0.45, 0.94, 0.24),
        (0.29, 0.89, 0.7, 0.18),
        (0.72, 0.57, 1.34, 0.37),
        (0.86, 0.09, 1.7, 0.55),
        (0.94, 0.98, 0.94, 0.35),
    ] {
        if muted && x > 0.5 {
            continue;
        }
        let c = rect.min + vec2(w * x + hover * 3.0, h * y);
        let d = h * size * 0.5;
        paint.add(egui::Shape::closed_line(
            vec![
                c - vec2(0.0, d * 0.866),
                c + vec2(d, d * 0.866),
                c + vec2(-d, d * 0.866),
            ],
            Stroke::new(1.35_f32, ACCENT.gamma_multiply(opacity)),
        ));
    }
    text_at(
        ui,
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        if h > 45.0 { 15.0 } else { 13.5 },
        if muted { LABEL } else { TEXT },
    );
    resp
}

pub(super) fn revert(ui: &mut Ui, id: Id, r: Rect) -> bool {
    let rect = Rect::from_min_max(r.right_top(), r.right_bottom() + vec2(18.0, 0.0));
    let response = ui
        .interact(rect, id.with("reset"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("还原默认值");
    ui.painter().rect_filled(
        rect.expand2(vec2(6.0, 0.0)).translate(vec2(-6.0, 0.0)),
        5.0,
        if response.hovered() || response.has_focus() {
            TRACK
        } else {
            HOVER
        },
    );
    let center = rect.center();
    let arc = (0..=18)
        .map(|i| center + egui::Vec2::angled(-2.62 + i as f32 * 0.29) * 4.6)
        .collect();
    ui.painter()
        .add(egui::Shape::line(arc, Stroke::new(1.5_f32, LABEL)));
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            center + vec2(-5.5, -0.6),
            center + vec2(-5.5, -5.8),
            center + vec2(-0.3, -0.6),
        ],
        LABEL,
        Stroke::NONE,
    ));
    response.clicked()
}

pub(super) fn form_row(ui: &mut Ui, height: f32) -> Rect {
    let (_, outer) = ui.allocate_space(vec2(ui.available_width(), height));
    Rect::from_min_max(outer.min + vec2(12.0, 0.0), outer.max - vec2(22.0, 0.0))
}

pub(super) fn switch(
    ui: &mut Ui,
    title: &str,
    checked: &mut bool,
    default: bool,
    hint: Option<&str>,
) {
    let r = form_row(ui, 34.0);
    let id = ui.make_persistent_id(title);
    let response = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        *checked = !*checked;
    }
    if *checked != default && revert(ui, id, r) {
        *checked = default;
    }
    control_background(ui, r, &response, false);
    let text_rect = ui.painter().text(
        r.left_center() + vec2(9.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.5),
        LABEL,
    );
    if let Some(hint) = hint {
        hint_icon(ui, text_rect.right_center() + vec2(11.0, 0.0), hint);
    }
    let t = ui
        .ctx()
        .animate_bool_with_time(id.with("on"), *checked, 0.14);
    let pill = Rect::from_center_size(
        r.right_center() - vec2(37.0, 0.0),
        vec2(42.0 + 14.0 * t, 16.0),
    );
    let color = TRACK.lerp_to_gamma(THUMB, t);
    ui.painter().rect_filled(pill, 8.0, color);
    if t < 1.0 {
        ui.painter()
            .rect_filled(pill.shrink(3.2 + t * 4.8), 5.0, ROW);
    }
}

pub(super) fn slider(
    ui: &mut Ui,
    title: &str,
    value: &mut f64,
    default: f64,
    min: f64,
    max: f64,
    percent: bool,
) {
    let r = form_row(ui, 52.0);
    let id = ui.make_persistent_id(title);
    let rail = Rect::from_min_size(
        r.right_top() + vec2(-r.width() * 0.48 - 5.0, 6.0),
        vec2(r.width() * 0.48, 40.0),
    );
    let response = ui.interact(rail.expand(3.0), id, Sense::click_and_drag());
    let active = response.is_pointer_button_down_on() || response.dragged();
    let scale = if percent { 100.0 } else { 1.0 };
    let left = rail.left() + 5.0;
    let span = rail.width() - 10.0;
    if let Some(p) = response.interact_pointer_pos() {
        let progress = ((p.x - left) / span).clamp(0.0, 1.0) as f64;
        *value = ((min + progress * (max - min)) * scale).round() / scale;
        response.request_focus();
    }
    if response.has_focus() {
        let step = ui.input(|i| {
            i.num_presses(Key::ArrowRight) as i32 - i.num_presses(Key::ArrowLeft) as i32
        });
        if step != 0 {
            *value =
                ((*value * scale).round() + step as f64).clamp(min * scale, max * scale) / scale;
        }
    }
    if ui.is_enabled() && (*value - default).abs() > 1e-6 && revert(ui, id, r) {
        *value = default;
    }
    let format_value = if percent {
        format!("{:.0}%", *value * 100.0)
    } else {
        format!("{:.0} px", *value)
    };
    control_background(ui, r, &response, active);
    text_at(
        ui,
        r.min + vec2(9.0, 16.0),
        Align2::LEFT_CENTER,
        title,
        13.0,
        LABEL,
    );
    text_at(
        ui,
        r.min + vec2(9.0, 35.0),
        Align2::LEFT_CENTER,
        &format_value,
        17.0,
        TEXT,
    );
    let x = |v: f64| left + span * ((v - min) / (max - min)).clamp(0.0, 1.0) as f32;
    let thumb = x(*value);
    ui.painter().rect_filled(rail, 5.0, SIDE);
    ui.painter().rect_filled(
        Rect::from_min_max(rail.min, pos2(thumb, rail.bottom())),
        egui::Rounding {
            nw: 5.0,
            sw: 5.0,
            ..Default::default()
        },
        TRACK,
    );
    ui.painter().rect_filled(
        Rect::from_center_size(pos2(thumb, rail.center().y), vec2(10.0, 40.0)),
        5.0,
        if active { ACCENT } else { THUMB },
    );
    let at_default = (thumb - x(default)).abs() < 1.0;
    let marker = Rect::from_center_size(
        pos2(x(default), rail.center().y),
        vec2(4.0, if at_default { 28.0 } else { 6.0 }),
    );
    ui.painter().rect_filled(
        marker,
        2.0,
        if at_default {
            Color32::from_rgb(172, 149, 236)
        } else {
            Color32::from_rgb(132, 115, 160)
        },
    );
    if ui.is_enabled() && (active || response.hovered()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        paint_slider_value(ui, id, rail, thumb, format_value);
    }
}

fn paint_slider_value(ui: &Ui, id: Id, rail: Rect, thumb: f32, value: String) {
    // 只绘制数值，不创建参与鼠标命中测试的浮窗，否则会反复打断滑条悬停。
    let painter = ui
        .ctx()
        .layer_painter(egui::LayerId::new(egui::Order::Tooltip, id.with("value")));
    let galley = painter.layout_no_wrap(value, FontId::proportional(15.0), TEXT);
    let size = (galley.size() + vec2(18.0, 8.0)).max(vec2(56.0, 28.0));
    let bounds = ui.clip_rect().intersect(ui.ctx().screen_rect()).shrink(6.0);
    if bounds.width() < size.x || !ui.is_rect_visible(rail) {
        return;
    }
    let left = (thumb - size.x * 0.5).clamp(bounds.left(), bounds.right() - size.x);
    let mut top = rail.top() - 10.0 - size.y;
    if top < bounds.top() {
        top = rail.bottom() + 10.0;
    }
    if top + size.y > bounds.bottom() {
        return;
    }
    let rect = Rect::from_min_size(pos2(left, top), size);
    painter.add(ui.visuals().popup_shadow.as_shape(rect, 5.0));
    painter.rect_filled(rect, 5.0, Color32::from_rgb(50, 49, 53));
    painter.galley(rect.center() - galley.size() * 0.5, galley, TEXT);
}
