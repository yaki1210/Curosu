//! 个人统计。窗口只消费内存快照，悬停查看明细不需要重新读取磁盘。
use super::controls::*;
use crate::overlay::Medals;
use crate::stats::{self, Snapshot, Totals, COLS, ROWS};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke, Ui};

const PINK: Color32 = Color32::from_rgb(255, 118, 171);

pub(super) fn draw(ui: &mut Ui, unlocked: Medals) {
    let snapshot = stats::snapshot();
    if snapshot.storage_error {
        let notice = form_row(ui, 30.0);
        text_at(
            ui,
            notice.left_center(),
            Align2::LEFT_CENTER,
            "统计文件读写异常，当前数据未保存",
            13.0,
            PINK,
        );
    }
    play_time(ui, unlocked);
    overview(ui, snapshot.total);
    ui.add_space(10.0);
    week_chart(ui, &snapshot);
    ui.add_space(10.0);
    heatmap(ui, &snapshot);
    ui.add_space(12.0);
}

fn play_time(ui: &mut Ui, unlocked: Medals) {
    let r = form_row(ui, 78.0);
    let painter = ui.painter();
    painter.rect_filled(r, 6.0, SIDE);
    // 只展示已经获得的奖章，避免通过进度或占位符透露隐藏成就。
    let count = unlocked.unlocked_count();
    if count != 0 {
        text_at(
            ui,
            r.right_top() + vec2(-12.0, 20.0),
            Align2::RIGHT_CENTER,
            "已解锁成就",
            13.0,
            MUTED,
        );
        text_at(
            ui,
            r.right_top() + vec2(-12.0, 49.0),
            Align2::RIGHT_CENTER,
            &format!("{count} 枚"),
            24.0,
            PINK,
        );
    }
    let duration = crate::usage::display(crate::usage::total());
    text_at(
        ui,
        r.min + vec2(12.0, 20.0),
        Align2::LEFT_CENTER,
        "已使用时间",
        13.0,
        MUTED,
    );
    text_at(
        ui,
        r.min + vec2(12.0, 49.0),
        Align2::LEFT_CENTER,
        &duration,
        24.0,
        TEXT,
    );
}

fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i != 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn compact(n: u64) -> String {
    match n {
        0..=999_999 => number(n),
        1_000_000..=999_999_999 => format!("{:.2}M", n as f64 / 1e6),
        1_000_000_000..=999_999_999_999 => format!("{:.2}B", n as f64 / 1e9),
        _ => format!("{n:.2e}"),
    }
}

fn overview(ui: &mut Ui, totals: Totals) {
    for pair in [
        [
            ("鼠标点击", totals.clicks, "次"),
            ("移动距离", totals.distance_px, "px"),
        ],
        [
            ("累计转圈", totals.laps, "圈"),
            ("最高转速", totals.peak_rpm as u64, "RPM"),
        ],
    ] {
        ui.add_space(3.0);
        let row = form_row(ui, 57.0);
        for (i, (label, count, unit)) in pair.into_iter().enumerate() {
            let width = (row.width() - 3.0) * 0.5;
            let r = Rect::from_min_size(
                row.min + vec2((width + 3.0) * i as f32, 0.0),
                vec2(width, row.height()),
            );
            ui.painter().rect_filled(r, 5.0, ROW);
            text_at(
                ui,
                r.min + vec2(12.0, 15.0),
                Align2::LEFT_CENTER,
                label,
                13.0,
                MUTED,
            );
            let value = ui.painter().text(
                r.min + vec2(12.0, 37.0),
                Align2::LEFT_CENTER,
                compact(count),
                egui::FontId::proportional(19.0),
                TEXT,
            );
            text_at(
                ui,
                value.right_center() + vec2(5.0, 2.0),
                Align2::LEFT_CENTER,
                unit,
                12.5,
                LABEL,
            );
            ui.interact(r, ui.make_persistent_id(label), Sense::hover())
                .on_hover_text(format!("{} {}", number(count), unit));
        }
    }
}

fn week_chart(ui: &mut Ui, data: &Snapshot) {
    let id = ui.make_persistent_id("profile-metric");
    let mut metric = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or_default();
    section_title(ui, "近 7 天", 40.0);
    let right = ui.cursor().right_top() - vec2(22.0, 20.0);
    for (i, caption) in ["点击", "距离", "转圈"].into_iter().enumerate() {
        let r = Rect::from_center_size(
            right - vec2(25.0 + (2 - i) as f32 * 52.0, 0.0),
            vec2(50.0, 25.0),
        );
        let resp = ui
            .interact(r, id.with(i), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            metric = i;
            ui.data_mut(|d| d.insert_temp(id, metric));
        }
        let color = if metric == i {
            BUTTON
        } else if resp.hovered() {
            ROW
        } else {
            SIDE
        };
        ui.painter().rect_filled(r, 5.0, color);
        text_at(
            ui,
            r.center(),
            Align2::CENTER_CENTER,
            caption,
            13.0,
            if metric == i { TEXT } else { LABEL },
        );
    }
    let unit = ["次", "px", "圈"][metric];
    let week = data.week();
    let values = week
        .each_ref()
        .map(|(_, t)| [t.clicks, t.distance_px, t.laps][metric]);
    let max = *values.iter().max().unwrap();
    let total = values.iter().copied().fold(0_u64, u64::saturating_add);
    let panel = form_row(ui, 118.0);
    ui.painter().rect_filled(panel, 5.0, SIDE);
    let plot = Rect::from_min_max(panel.min + vec2(7.0, 31.0), panel.max - vec2(7.0, 26.0));
    let width = plot.width() / 7.0;
    let mut detail = format!("合计    {} {}", number(total), unit);
    for (i, (date, _)) in week.iter().enumerate() {
        let x = plot.left() + width * (i as f32 + 0.5);
        let lane = Rect::from_center_size(
            pos2(x, plot.center().y + 12.0),
            vec2(width, plot.height() + 24.0),
        );
        let hover = ui
            .interact(lane, id.with(("day", i)), Sense::hover())
            .hovered();
        if hover {
            detail = format!("{date}    {} {unit}", number(values[i]));
        }
        let height = (values[i] as f32 / max.max(1) as f32 * plot.height()).max(3.0);
        let color = if values[i] == 0 {
            BG
        } else if hover {
            TEXT
        } else if i == 6 {
            PINK
        } else {
            ACCENT
        };
        let bar = Rect::from_center_size(
            pos2(x, plot.bottom() - height * 0.5),
            vec2((width * 0.56).min(42.0), height),
        );
        ui.painter().rect_filled(bar, 3.0, color);
        text_at(
            ui,
            pos2(x, panel.bottom() - 13.0),
            Align2::CENTER_CENTER,
            if i == 6 { "今天" } else { date },
            12.0,
            if hover {
                TEXT
            } else if i == 6 {
                PINK
            } else {
                LABEL
            },
        );
    }
    text_at(
        ui,
        panel.min + vec2(12.0, 16.0),
        Align2::LEFT_CENTER,
        &detail,
        14.0,
        LABEL,
    );
    if max == 0 {
        text_at(
            ui,
            plot.center(),
            Align2::CENTER_CENTER,
            "近 7 天暂无记录",
            13.0,
            MUTED,
        );
    }
}

fn heat_color(intensity: f32) -> Color32 {
    if intensity == 0.0 {
        BG
    } else if intensity < 0.5 {
        Color32::from_rgb(64, 54, 88).lerp_to_gamma(ACCENT, intensity * 2.0)
    } else {
        ACCENT.lerp_to_gamma(PINK, intensity * 2.0 - 1.0)
    }
}

fn heatmap(ui: &mut Ui, data: &Snapshot) {
    section_title(ui, "点击热力图", 40.0);
    let right = ui.cursor().right_top() - vec2(22.0, 20.0);
    text_at(
        ui,
        right - vec2(101.0, 0.0),
        Align2::RIGHT_CENTER,
        "少",
        12.0,
        LABEL,
    );
    text_at(ui, right, Align2::RIGHT_CENTER, "多", 12.0, LABEL);
    for i in 0..6 {
        let p = right - vec2(90.0 - 14.0 * i as f32, 0.0);
        ui.painter().rect_filled(
            Rect::from_center_size(p, vec2(11.0, 11.0)),
            2.0,
            heat_color(i as f32 / 5.0),
        );
    }
    let panel = form_row(ui, (ui.available_width() * 0.43).clamp(136.0, 202.0));
    ui.painter().rect_filled(panel, 5.0, SIDE);
    let plot = panel.shrink(6.0);
    let cell = vec2(plot.width() / COLS as f32, plot.height() / ROWS as f32);
    let max = *data.heat.iter().flatten().max().unwrap();
    let cursor = ui
        .interact(plot, ui.make_persistent_id("heatmap"), Sense::hover())
        .hover_pos();
    let mut caption = "按屏幕区域汇总，仅保存在本机".to_owned();
    for (y, row) in data.heat.iter().enumerate() {
        for (x, &count) in row.iter().enumerate() {
            let r =
                Rect::from_min_size(plot.min + vec2(x as f32 * cell.x, y as f32 * cell.y), cell);
            let intensity = (count as f32 / max.max(1) as f32).sqrt();
            ui.painter()
                .rect_filled(r.shrink(1.0), 2.0, heat_color(intensity));
            if cursor.is_some_and(|p| r.contains(p)) && max > 0 {
                ui.painter()
                    .rect_stroke(r.shrink(1.0), 2.0, Stroke::new(1.5_f32, TEXT));
                let percent = 100.0 * count as f64 / data.total.clicks.max(1) as f64;
                caption = format!("本区点击   {} 次    ·    {percent:.1}%", number(count));
            }
        }
    }
    if max == 0 {
        text_at(
            ui,
            plot.center(),
            Align2::CENTER_CENTER,
            "暂无点击记录",
            13.0,
            LABEL,
        );
    }
    let footer = form_row(ui, 28.0);
    text_at(
        ui,
        footer.left_center(),
        Align2::LEFT_CENTER,
        &caption,
        12.0,
        MUTED,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::Medal;
    use egui::{Event, PointerButton, Pos2, RawInput};

    #[test]
    fn narrow_and_wide_profiles_keep_medals_hidden_and_switch_chart_units() {
        for width in [320.0, 400.0] {
            let ctx = egui::Context::default();
            super::super::setup_fonts(&ctx);
            setup_style(&ctx);
            let run = |events: Vec<Event>, medals| {
                let output = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 750.0))),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::none())
                            .show(ctx, |ui| {
                                egui::ScrollArea::vertical().show(ui, |ui| draw(ui, medals));
                            });
                    },
                );
                output
                    .shapes
                    .into_iter()
                    .filter_map(|c| {
                        let egui::Shape::Text(t) = c.shape else {
                            return None;
                        };
                        let rect = Rect::from_min_size(t.pos, t.galley.size());
                        assert!(
                            rect.left() >= 0.0 && rect.right() <= width,
                            "{:?} {:?}",
                            t.galley.text(),
                            rect
                        );
                        Some((t.galley.text().to_owned(), rect.center()))
                    })
                    .collect::<Vec<_>>()
            };
            let labels = run(vec![], Medals::default());
            assert!(!labels
                .iter()
                .any(|(name, _)| name.contains("成就") || name.ends_with(" 枚")));
            assert!(labels.iter().any(|(name, _)| name == "点击热力图"));
            let pos = labels.iter().find(|(name, _)| name == "距离").unwrap().1;
            let unlocked = Medals::for_test(&[Medal::Rhythm]);
            run(vec![Event::PointerMoved(pos)], unlocked);
            for pressed in [true, false] {
                run(
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }],
                    unlocked,
                );
            }
            let labels = run(vec![], unlocked);
            assert!(labels
                .iter()
                .any(|(name, _)| name.starts_with("合计") && name.ends_with("px")));
            for count in [1, 2, Medal::ALL.len()] {
                let labels = run(vec![], Medals::for_test(&Medal::ALL[..count]));
                let summary: Vec<_> = labels
                    .iter()
                    .filter(|(_, p)| p.y < 78.0 && p.x > width / 2.0)
                    .map(|(name, _)| name.as_str())
                    .collect();
                assert_eq!(summary, ["已解锁成就", &format!("{count} 枚")]);
            }
        }
    }
}
