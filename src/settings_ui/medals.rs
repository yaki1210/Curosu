//! 只显示和搜索已经获得的奖章。拖动仅限设置窗口，桌面弹窗始终穿透。
mod challenges;
mod spotlight;
#[cfg(test)]
mod tests;

use super::*;
use challenges::{Dwell, Flashlight, Jumps, Orbit, Rhythm};
use egui::{pos2, vec2, Color32, CursorIcon, FontId, PointerButton, Pos2, Rect, Sense, Ui, Vec2};
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

const FLING_OUT: f64 = 0.14;
const FLING_RETURN: f64 = 0.18;
const CURSOR_ESCAPE: f64 = 0.36;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    Replay(Medal),
    Fling(Medal),
    Unlock(Medal),
}

#[derive(Default)]
struct Gestures {
    rhythm: Rhythm,
    orbit: Orbit,
    jumps: Jumps,
    dwell: Dwell,
}

#[derive(Default)]
pub(super) struct Shelf {
    pub(super) action: Option<Action>,
    selected: Option<Medal>,
    origin: Option<(Medal, Pos2)>,
    thrown: Option<(Medal, f64, f32)>,
    cursor_escape_at: Option<f64>,
    textures: [Option<egui::TextureHandle>; Medal::ALL.len()],
    empty_medal: Option<egui::TextureHandle>,
    cursor: Option<egui::TextureHandle>,
    layout: Option<(Rect, usize)>,
    gestures: Gestures,
    flashlight: Option<Flashlight>,
    spotlight: spotlight::Spotlight,
}

fn local_time(ticks: u64) -> Option<String> {
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToSystemTime(&file, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0
        {
            return None;
        }
        Some(format!(
            "{:04}-{:02}-{:02}  {:02}:{:02}",
            local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute
        ))
    }
}

fn matches_query(medal: Medal, query: &str) -> bool {
    let alias = match medal {
        Medal::WhereAmI => "我在哪 寻找光标 晃动鼠标定位",
        Medal::Rhythm => "节奏点击",
        Medal::PerfectOrbit => "完美轨道",
        Medal::HamsterWheel => "仓鼠轮",
        Medal::Cyclone => "飓风 旋风",
        Medal::CourierCatapult => "快递弹射器",
        Medal::Infinity => "无限 无穷 横向八字",
        Medal::Wysi => "727 when you see it",
        Medal::SevenDays => "持之以恒 一周 七天",
        Medal::ThirtyDays => "持之以恒 一个月 三十天",
        Medal::CenturyClub => "持之以恒 百天",
        Medal::AroundTheSun => "持之以恒 一年",
        Medal::GrayThaumaturgy => "灰色奇术 五角星 五芒星 早苗",
        Medal::TheStrongest => "最强 琪露诺 第九枚 ⑨",
        Medal::IfFc => "if fc 99圈",
        Medal::Bbkkbkk => "bbkkbkk 170 bpm 左左右右左右右",
        Medal::DeconstructionStar => "解构星 四连跳 2143",
        Medal::IlluminatiOn => "光明会 等边三角形",
        Medal::Flashlight => "flashlight fl 手电筒 聚光灯 黑暗",
        Medal::ThereYouAre => "原来你在这里 找到你了 小光标",
    };
    "成就 勋章 奖章".contains(query)
        || alias.contains(query)
        || medal.name().to_ascii_lowercase().contains(query)
        || medal.detail().to_ascii_lowercase().contains(query)
}

// 窄窗口中也完整显示长英文名称，避免文字越过侧栏或换行压到解锁条件。
fn centered_line(
    painter: &egui::Painter,
    center: Pos2,
    width: f32,
    text: &str,
    size: f32,
    color: Color32,
) {
    let layout = |size| painter.layout_no_wrap(text.to_owned(), FontId::proportional(size), color);
    let mut line = layout(size);
    if line.size().x > width {
        line = layout(size * (width - 2.0) / line.size().x);
    }
    painter.galley(center - line.size() * 0.5, line, color);
}

fn is_fling(delta: Vec2, velocity: Vec2) -> bool {
    delta.x <= -60.0
        && -delta.x > delta.y.abs() * 1.5
        && velocity.x <= -450.0
        && -velocity.x > velocity.y.abs()
}

impl Shelf {
    pub(super) fn start_flashlight(&mut self) {
        self.origin = None;
        self.thrown = None;
        self.gestures = Gestures::default();
        self.flashlight = Some(Flashlight::default());
    }

    pub(super) fn cancel_flashlight(&mut self) -> bool {
        if self.flashlight.take().is_none() {
            return false;
        }
        self.gestures = Gestures::default();
        true
    }

    fn tap_title(&mut self, ui: &Ui, header: Rect) {
        // 用按下事件而非 egui 的双击判定，右键与左键的节拍一致。
        let title = Rect::from_min_size(header.min, vec2(60.0, header.height()));
        let hitbox = title.intersect(ui.clip_rect());
        ui.interact(title, ui.make_persistent_id("medal_rhythm"), Sense::click());
        ui.input(|input| {
            for event in &input.events {
                if let egui::Event::PointerButton {
                    pos,
                    pressed: true,
                    button,
                    ..
                } = event
                {
                    if !hitbox.contains(*pos) {
                        self.gestures.rhythm.miss(input.time);
                    } else if self.gestures.rhythm.tap(*button, input.time) {
                        self.action = Some(Action::Unlock(Medal::Bbkkbkk));
                    }
                }
            }
        });
    }

    fn rhythm_progress(&mut self, ui: &Ui, header: Rect, now: f64) {
        let Some((filled, opacity, wait)) = self.gestures.rhythm.progress(now) else {
            return;
        };
        ui.ctx().request_repaint_after(wait);
        // 给标题留出点击区域。两组七拍之间多留一个间距，窄版仍排在同一行。
        let count = Rhythm::GOAL;
        let gap = 4.0;
        let side = ((header.width() - 68.0) / count as f32 - gap)
            .floor()
            .min(12.0);
        if side <= 0.0 {
            return;
        }
        let start = header.right() - 1.0 - count as f32 * (side + gap);
        for i in 0..count {
            let x = start + i as f32 * (side + gap) + if i >= count / 2 { gap } else { 0.0 };
            let rect =
                Rect::from_min_size(pos2(x, header.center().y - side * 0.5), Vec2::splat(side));
            if i < filled {
                ui.painter()
                    .rect_filled(rect, 1.5, ACCENT.gamma_multiply(opacity));
            } else {
                let outline = egui::Stroke::new(1.5_f32, MUTED.gamma_multiply(opacity));
                ui.painter()
                    .rect_stroke(rect.shrink(outline.width * 0.5), 1.5, outline);
            }
        }
    }

    fn escaped_cursor(&mut self, ui: &Ui, center: Pos2, size: f32, progress: f32) {
        // 从原图箭头的位置起步，沿小弧线滑到右下角。
        let t = progress * progress * (3.0 - 2.0 * progress);
        let scale = size / 72.0;
        let offset = vec2(2.0 + 26.0 * t, -1.5 + 26.5 * t - 20.0 * t * (1.0 - t));
        let side = egui::lerp(29.0 * scale..=44.0, t);
        let rect = Rect::from_center_size(center + offset * scale, Vec2::splat(side));
        if !ui.is_rect_visible(rect) {
            return;
        }
        let texture = self.cursor.get_or_insert_with(|| {
            layout::texture(
                ui.ctx(),
                "escaped-cursor",
                include_bytes!("../../assets/medals/escaped-cursor.png"),
                132,
                132,
            )
        });
        ui.painter().image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            TEXT,
        );
        if progress < 1.0 {
            ui.ctx().request_repaint();
            return;
        }
        if ui
            .interact(
                rect,
                ui.make_persistent_id("escaped_cursor"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            self.cursor_escape_at = None;
            self.action = Some(Action::Unlock(Medal::ThereYouAre));
        }
    }

    fn flashlight_overlay(&mut self, ui: &Ui, header: Rect) -> Option<egui::Painter> {
        let fl = self.flashlight.as_ref()?;
        let area = Rect::from_min_max(header.min + vec2(56.0, 0.0), header.max);
        if ui
            .interact(
                area,
                ui.make_persistent_id("stop_flashlight"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            self.cancel_flashlight();
            return None;
        }

        // 遮罩覆盖整个设置窗口。提示和目标画在遮罩之上，仍受滚动区域裁切。
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            ui.make_persistent_id("flashlight"),
        ));
        if fl.target.is_some() {
            if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
                self.spotlight.paint(&painter, pos, fl);
            }
        }
        let painter = painter.with_clip_rect(ui.clip_rect());
        let hint = if fl.target.is_none() {
            "请滚动到奖章区域"
        } else if fl.missed {
            "断连，重新开始"
        } else {
            "悬停亮起的奖章"
        };
        let label = format!(
            "+FL   {} / {}    ·    {hint}    ·    Esc 退出",
            fl.combo,
            Flashlight::GOAL
        );
        centered_line(&painter, area.center(), area.width(), &label, 14.0, LABEL);
        Some(painter)
    }

    fn check_gestures(
        &mut self,
        ui: &Ui,
        unlocked: Medals,
        header: Rect,
        center: impl Fn(usize) -> Pos2,
        count: usize,
        size: f32,
    ) {
        let (now, pointer) = ui.input(|i| {
            let pointer = if i.pointer.any_down() {
                None
            } else {
                i.pointer.hover_pos()
            };
            (i.time, pointer)
        });
        let clip = ui.clip_rect();
        let check_jumps = count >= 4 && !unlocked.contains(Medal::DeconstructionStar);
        let hover = pointer
            .filter(|p| (check_jumps || self.flashlight.is_some()) && clip.contains(*p))
            .and_then(|p| (0..count).find(|&i| center(i).distance(p) <= size * 0.50));
        let delay = if self.flashlight.is_some() {
            0.120
        } else {
            0.100
        };
        let hit = self.gestures.dwell.hit(hover, now, delay);
        if let Some(remaining) = self.gestures.dwell.remaining(now, delay) {
            ui.ctx().request_repaint_after(remaining);
        }

        if let Some(fl) = &mut self.flashlight {
            // 窗口可以只露出部分行。只选中心和上下边缘都可见的奖章。
            let mut shown = (0..count).filter(|&i| {
                // 点亮时上移 3 px 并放大至 105%，把这部分也算在可见范围内。
                let lit_size = vec2(size, size * 239.0 / 222.0) * 1.05;
                clip.contains_rect(Rect::from_center_size(center(i) - vec2(0.0, 3.0), lit_size))
            });
            let first = shown.next().unwrap_or(0);
            let end = shown.next_back().map_or(first, |i| i + 1);
            if fl.update(first..end, hover, hit) {
                self.action = Some(Action::Unlock(Medal::Flashlight));
                self.cancel_flashlight();
            }
            return;
        }
        if !unlocked.contains(Medal::Bbkkbkk) {
            self.tap_title(ui, header);
        }
        self.rhythm_progress(ui, header, now);
        if check_jumps && hit.is_some_and(|i| self.gestures.jumps.hit(i, now)) {
            self.action = Some(Action::Unlock(Medal::DeconstructionStar));
        }
        if count >= 9 && !unlocked.contains(Medal::TheStrongest) && clip.contains(center(8)) {
            let orbit = &mut self.gestures.orbit;
            if pointer.is_none() {
                *orbit = Orbit::default();
            } else if ui.input(|input| {
                input.events.iter().any(|event| match event {
                    egui::Event::PointerMoved(p) => orbit.sample(*p - center(8), size),
                    _ => false,
                })
            }) {
                self.action = Some(Action::Unlock(Medal::TheStrongest));
            }
        }
    }

    // 只在原始格子上命中，奖章图像可以拖出格子。
    fn interact(&mut self, ui: &Ui, medal: Medal, cell: Rect, can_escape: bool) -> (f32, f32, f32) {
        let id = ui.make_persistent_id(("medal", medal));
        let now = ui.input(|i| i.time);
        let escaping = can_escape
            && self
                .cursor_escape_at
                .is_some_and(|at| now < at + CURSOR_ESCAPE);
        let response = ui.interact(
            cell,
            id,
            if escaping {
                Sense::hover()
            } else {
                Sense::click_and_drag()
            },
        );
        let dragging = response.dragged_by(PointerButton::Primary);
        if response.hovered() || dragging || response.clicked() {
            self.selected = Some(medal);
            ui.ctx().set_cursor_icon(if dragging {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            });
        }
        if response.clicked() {
            self.action = Some(Action::Replay(medal));
        }
        if response.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            self.origin = ui
                .input(|i| i.pointer.press_origin())
                .map(|pos| (medal, pos));
            self.thrown = None;
        }

        let mut offset = 0.0;
        if let Some((_, start)) = self.origin.filter(|(source, _)| *source == medal) {
            let (delta, velocity) = ui.input(|i| {
                (
                    i.pointer.latest_pos().unwrap_or(start) - start,
                    i.pointer.velocity(),
                )
            });
            if dragging {
                offset = delta.x;
            }
            if response.drag_stopped_by(PointerButton::Primary) && is_fling(delta, velocity) {
                self.action = Some(Action::Fling(medal));
                self.thrown = Some((medal, now, delta.x));
                // 在松手时检查前置条件。这一甩刚解锁的 Courier Catapult 不追溯计入。
                if can_escape {
                    self.cursor_escape_at = Some(now + FLING_OUT + FLING_RETURN);
                }
            }
        }
        let hover =
            ui.ctx()
                .animate_bool_with_time(id.with("hover"), response.hovered() || dragging, 0.13);
        let returning = ui.ctx().animate_value_with_time(
            id.with("drag"),
            offset,
            if dragging { 0.0 } else { 0.18 },
        );
        // 左甩时飞出面板，再淡入原位。只移动图像，不更改已获得的奖章。
        if let Some((_, time, start)) = self.thrown.filter(|(source, _, _)| *source == medal) {
            let elapsed = now - time;
            if elapsed < FLING_OUT + FLING_RETURN {
                ui.ctx().request_repaint();
                if elapsed < FLING_OUT {
                    return (
                        start - ui.clip_rect().width() * (elapsed / FLING_OUT) as f32,
                        hover,
                        1.0,
                    );
                }
                return (0.0, hover, ((elapsed - FLING_OUT) / FLING_RETURN) as f32);
            }
            self.thrown = None;
        }
        (if dragging { offset } else { returning }, hover, 1.0)
    }

    pub(super) fn show(&mut self, ui: &mut Ui, title: &str, unlocked: Medals, query: &str) -> bool {
        let ready = unlocked.cursor_ready();
        if !ready {
            self.cursor_escape_at = None;
        }
        if self.flashlight.is_some() && (!query.is_empty() || unlocked.contains(Medal::Flashlight))
        {
            self.cancel_flashlight();
        }
        let visible = Medal::ALL
            .into_iter()
            .filter(|&m| unlocked.contains(m) && matches_query(m, query));
        let Some(first) = visible.clone().next() else {
            self.gestures = Gestures::default();
            return false;
        };
        let count = visible.clone().count();
        let columns = count.min(4);
        let grid = columns == 4;
        let grid_height = if grid {
            count.div_ceil(columns) as f32 * 92.0
        } else {
            147.0
        };
        section_title(ui, title, 42.0);
        let panel = form_row(ui, grid_height + 118.0);
        let header = Rect::from_min_max(panel.min - vec2(0.0, 42.0), panel.right_top());
        if self.layout != Some((panel, count)) {
            self.layout = Some((panel, count));
            // 奖章增加会重排网格，标题上的满格提示仍需播放完。
            self.gestures = Gestures {
                rhythm: std::mem::take(&mut self.gestures.rhythm),
                ..Gestures::default()
            };
        }
        if !ui.is_rect_visible(panel) {
            self.gestures = Gestures::default();
            return true;
        }
        let width = (panel.width() / columns as f32).min(if grid { 100.0 } else { 158.0 });
        let size = if grid {
            (width - 12.0).min(72.0)
        } else {
            (width - 20.0).min(126.0)
        };
        let center = panel.center_top();
        let cell_center = |index: usize| {
            let x = ((index % columns) as f32 + 0.5 - columns as f32 * 0.5) * width;
            let y = if grid {
                47.0 + (index / columns) as f32 * 92.0
            } else {
                81.0
            };
            center + vec2(x, y)
        };
        // 包括最后一次命中所在帧，挑战中的鼠标操作不能同时触发重播或甩出。
        let playing = self.flashlight.is_some();
        let overlay = if ui.input(|i| i.focused) && !ui.memory(|m| m.any_popup_open()) {
            self.check_gestures(ui, unlocked, header, cell_center, count, size);
            self.flashlight_overlay(ui, header)
        } else {
            self.gestures = Gestures::default();
            None
        };
        let front = overlay.as_ref().unwrap_or(ui.painter());
        let mut escape = None;
        let mut moving = Vec::new();
        for (index, medal) in visible.clone().enumerate() {
            let cell = Rect::from_center_size(
                cell_center(index),
                vec2(width - 6.0, if grid { 88.0 } else { 150.0 }),
            );
            if !ui.is_rect_visible(cell) && !self.origin.is_some_and(|(m, _)| m == medal) {
                continue;
            }
            let target = self
                .flashlight
                .as_ref()
                .is_some_and(|fl| fl.target == Some(index));
            let can_escape = ready && !playing && medal == Medal::WhereAmI;
            let (dx, hover, opacity) = if target {
                self.selected = Some(medal);
                front.circle_filled(cell.center(), size * 0.55, ACCENT.gamma_multiply(0.32));
                (0.0, 1.0, 1.0)
            } else if self.flashlight.is_some() {
                (0.0, 0.0, 0.55)
            } else if playing {
                (0.0, 0.0, 1.0)
            } else {
                self.interact(ui, medal, cell, can_escape)
            };
            let rect = Rect::from_center_size(
                cell.center() + vec2(dx, -hover * 3.0),
                vec2(size, size * medal.png_height() as f32 / 222.0) * (1.0 + 0.05 * hover),
            );
            if can_escape {
                let now = ui.input(|i| i.time);
                escape = self
                    .cursor_escape_at
                    .filter(|&at| now >= at)
                    .map(|at| ((now - at) / CURSOR_ESCAPE).min(1.0) as f32);
            }
            let texture = if medal == Medal::WhereAmI && escape.is_some() {
                self.empty_medal.get_or_insert_with(|| {
                    layout::texture(
                        ui.ctx(),
                        "where-am-i-empty",
                        include_bytes!("../../assets/medals/where-am-i-empty.png"),
                        222,
                        238,
                    )
                })
            } else {
                self.textures[medal as usize].get_or_insert_with(|| {
                    layout::texture(ui.ctx(), medal.name(), medal.png(), 222, medal.png_height())
                })
            };
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            let image = egui::Shape::image(texture.id(), rect, uv, TEXT.gamma_multiply(opacity));
            if target {
                front.add(image);
            } else if dx.abs() > 0.5 {
                moving.push(image);
            } else {
                ui.painter().add(image);
            }
        }
        ui.painter().extend(moving);
        if let Some(progress) = escape {
            self.escaped_cursor(ui, cell_center(0), size, progress);
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.origin = None;
        }
        let (index, selected) = visible
            .enumerate()
            .find(|(_, medal)| Some(*medal) == self.selected)
            .unwrap_or((0, first));
        self.selected = Some(selected);
        if count > 1 {
            let marker = cell_center(index) + vec2(0.0, if grid { 43.5 } else { 70.0 });
            front.rect_filled(Rect::from_center_size(marker, vec2(22.0, 3.0)), 1.5, ACCENT);
        }
        let details = center + vec2(0.0, grid_height);
        centered_line(
            ui.painter(),
            details + vec2(0.0, 27.0),
            panel.width(),
            selected.name(),
            25.0,
            TEXT,
        );
        centered_line(
            ui.painter(),
            details + vec2(0.0, 58.0),
            panel.width(),
            selected.detail(),
            14.0,
            LABEL,
        );
        if playing {
            return true;
        }
        let replay = Rect::from_center_size(details + vec2(0.0, 86.0), vec2(236.0, 26.0));
        let link = ui
            .interact(
                replay,
                ui.make_persistent_id("replay_medal"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if link.clicked() {
            self.action = Some(Action::Replay(selected));
        }
        let foot = unlocked
            .unlocked_at(selected)
            .and_then(local_time)
            .map(|date| format!("{date} 解锁    ·    点击重播"))
            .unwrap_or_else(|| "点击重播".to_owned());
        centered_line(
            ui.painter(),
            replay.center(),
            panel.width(),
            &foot,
            13.0,
            if link.hovered() { TEXT } else { MUTED },
        );
        true
    }
}
