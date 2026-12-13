use super::*;
use egui::{Context, Event, PointerButton::*, RawInput};

struct Panel {
    ctx: Context,
    shelf: Shelf,
    unlocked: Medals,
    viewport: Vec2,
}

impl Panel {
    fn new(medals: &[Medal]) -> Self {
        let ctx = Context::default();
        setup_style(&ctx);
        Self {
            ctx,
            shelf: Shelf::default(),
            unlocked: Medals::for_test(medals),
            viewport: vec2(400.0, 620.0),
        }
    }

    fn render(&mut self, time: f64, events: Vec<Event>) -> egui::FullOutput {
        self.ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.viewport)),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        self.shelf.show(ui, "成就", self.unlocked, "");
                    });
            },
        )
    }

    fn draw(&mut self, time: f64, events: Vec<Event>) -> Option<Action> {
        let _ = self.render(time, events);
        self.shelf.action.take()
    }

    fn tap(&mut self, time: f64, key: PointerButton) -> Option<Action> {
        let pos = pos2(32.0, 21.0);
        let result = self.draw(time, vec![button(pos, key, true)]);
        assert!(self
            .draw(time + 0.02, vec![button(pos, key, false)])
            .is_none());
        result
    }

    // 直接检查绘制出的方块顺序和透明度，避免只测判定器而漏掉空心格或裁切。
    fn squares(&mut self, time: f64, lit: usize) -> [u8; 2] {
        let mut blocks = Vec::new();
        for item in self.render(time, vec![]).shapes {
            let egui::Shape::Rect(r) = item.shape else {
                continue;
            };
            if r.rect.left() >= 72.0
                && (r.rect.center().y - 21.0).abs() < 4.0
                && (8.0..=15.0).contains(&r.rect.width())
                && r.rect.is_positive()
            {
                assert!(item.clip_rect.contains_rect(r.rect));
                assert!((r.rect.width() - r.rect.height()).abs() < 1.0);
                let alpha = r.fill.a().max(r.stroke.color.a());
                if alpha != 0 {
                    blocks.push((r.rect.left(), r.fill.a() > 0, alpha));
                }
            }
        }
        blocks.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(blocks.len(), if lit == 0 { 0 } else { 14 }, "t={time}");
        let mut opacity = [0; 2];
        for (i, (_, solid, alpha)) in blocks.into_iter().enumerate() {
            assert_eq!(solid, i < lit, "t={time}, square {i}");
            opacity[usize::from(solid)] = alpha;
        }
        opacity
    }

    fn cell(&self, index: usize) -> Pos2 {
        let width = (self.viewport.x - 34.0) * 0.25;
        pos2(
            12.0 + width * (0.5 + (index % 4) as f32),
            89.0 + (index / 4) as f32 * 92.0,
        )
    }

    fn click(&mut self, pos: Pos2, time: f64) -> Option<Action> {
        self.draw(time, vec![Event::PointerMoved(pos)]);
        self.draw(time + 0.01, vec![button(pos, Primary, true)]);
        self.draw(time + 0.02, vec![button(pos, Primary, false)])
    }
}

#[test]
fn title_squares_fade_on_a_miss_or_timeout_and_allow_an_immediate_retry() {
    let mut panel = Panel::new(&[Medal::WhereAmI]);
    panel.viewport.x = 320.0;
    assert!(panel.tap(0.0, Secondary).is_none());
    panel.squares(0.15, 0);
    assert!(panel.tap(1.0, Primary).is_none());
    let entering = panel.squares(1.06, 1);
    let full = panel.squares(1.20, 1);
    assert!(entering[0] < full[0] && entering[1] < full[1]);

    let beat = 60.0 / 170.0;
    for (i, key) in [Primary, Secondary, Secondary].into_iter().enumerate() {
        let time = 1.0 + (i + 1) as f64 * beat;
        assert!(panel.tap(time, key).is_none());
        panel.squares(time + 0.15, i + 2);
    }
    let miss = 1.0 + 4.0 * beat;
    assert!(panel.tap(miss, Secondary).is_none()); // 第五拍应敲左键。
    let fading = panel.squares(miss + 0.09, 4);
    assert!(fading[0] < full[0] && fading[1] < full[1]);
    let retry = miss + 0.13;
    assert!(panel.tap(retry, Primary).is_none());
    panel.squares(retry + 0.20, 1);
    panel.squares(retry + 0.43, 1);
    let idle = panel.squares(retry + 0.53, 1);
    assert!(idle[0] < full[0] && idle[1] < full[1]);
    panel.squares(retry + 0.75, 0);
}

#[test]
fn early_late_and_off_title_clicks_fade_without_advancing() {
    for (time, x) in [(0.06, 32.0), (0.47, 32.0), (0.35, 150.0)] {
        let mut panel = Panel::new(&[Medal::WhereAmI]);
        assert!(panel.tap(0.0, Primary).is_none());
        let pos = pos2(x, 21.0);
        assert!(panel.draw(time, vec![button(pos, Primary, true)]).is_none());
        let initial = panel.squares(time + 0.01, 1);
        let fading = panel.squares(time + 0.09, 1);
        assert!(fading[0] < initial[0] && fading[1] < initial[1]);
        panel.squares(time + 0.20, 0);
    }
}

const BBKKBKK: [PointerButton; 7] = [
    Primary, Primary, Secondary, Secondary, Primary, Secondary, Secondary,
];
const BEATS: [u8; 14] = [0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14];

#[test]
fn phrase_break_keeps_seven_squares_bright_but_missing_or_overrunning_it_fades() {
    let beat = 60.0 / 170.0;
    for early in [true, false] {
        let mut panel = Panel::new(&[Medal::WhereAmI]);
        for (i, key) in BBKKBKK.into_iter().enumerate() {
            assert!(panel.tap(i as f64 * beat, key).is_none());
        }
        let full = panel.squares(6.0 * beat + 0.16, 7);
        let fade = if early {
            assert!(panel.tap(7.0 * beat, Primary).is_none());
            7.0 * beat
        } else {
            assert_eq!(panel.squares(7.0 * beat, 7), full);
            assert_eq!(panel.squares(8.0 * beat + 0.06, 7), full);
            8.0 * beat + 0.09
        };
        let fading = panel.squares(fade + 0.09, 7);
        assert!(fading[0] < full[0] && fading[1] < full[1]);
        panel.squares(fade + 0.21, 0);
    }
}

#[test]
fn final_square_requires_the_whole_phrase_to_be_in_time() {
    // 两种速度每个间隔都在 ±90 ms 内。算上休止，整段慢 6.25% 通过，慢 10.5% 失败。
    for (period, passes) in [(0.375, true), (0.390, false)] {
        let mut panel = Panel::new(&[Medal::WhereAmI]);
        for (i, beat) in BEATS.into_iter().enumerate() {
            assert_eq!(
                panel.tap(f64::from(beat) * period, BBKKBKK[i % 7]),
                (passes && i == 13).then_some(Action::Unlock(Medal::Bbkkbkk))
            );
        }
        let last = 14.0 * period;
        panel.squares(last + 0.09, if passes { 14 } else { 13 });
        panel.squares(last + 0.20, if passes { 14 } else { 0 });
    }
}

#[test]
fn completed_title_row_survives_unlock_then_retires() {
    let mut panel = Panel::new(&[Medal::WhereAmI]);
    // 原谱相对毫秒数，第七次到第八次敲击相隔两拍。
    let times = [
        0, 352, 705, 1058, 1411, 1764, 2117, 2823, 3176, 3529, 3882, 4235, 4588, 4941,
    ];
    for (i, ms) in times.into_iter().enumerate() {
        let time = f64::from(ms) / 1000.0;
        assert_eq!(
            panel.tap(time, BBKKBKK[i % 7]),
            (i == 13).then_some(Action::Unlock(Medal::Bbkkbkk))
        );
        if i < 13 {
            panel.squares(time + 0.16, i + 1);
        }
    }
    let time = f64::from(times[13]) / 1000.0;
    panel.unlocked = Medals::for_test(&[Medal::WhereAmI, Medal::Bbkkbkk]);
    let full = panel.squares(time + 0.16, 14);
    assert!(panel.squares(time + 0.34, 14)[1] < full[1]);
    panel.squares(time + 0.55, 0);
    assert!(panel.tap(time + 1.0, Primary).is_none());
    panel.squares(time + 1.16, 0);
}

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Default::default(),
    }
}

#[test]
fn only_two_correct_phrases_at_170_bpm_on_the_title_unlock() {
    let mut panel = Panel::new(&[Medal::WhereAmI]);
    for (run, bpm, x, wrong) in [
        (0, 130., 30., false),
        (1, 170., 91., false),
        (2, 170., 30., true),
        (3, 170., 30., false),
    ] {
        let pos = pos2(x, 23.0);
        for (i, beat) in BEATS.into_iter().enumerate() {
            let time = f64::from(run) * 10.0 + f64::from(beat) * 60.0 / bpm;
            let key = if wrong && i == 3 {
                Primary
            } else {
                BBKKBKK[i % 7]
            };
            let action = panel.draw(time, vec![button(pos, key, true)]);
            assert_eq!(
                action,
                (run == 3 && i == 13).then_some(Action::Unlock(Medal::Bbkkbkk))
            );
            assert!(panel
                .draw(time + 0.05, vec![button(pos, key, false)])
                .is_none());
        }
    }
}

#[test]
fn dwell_ignores_pass_through_and_jumps_require_a_single_row_within_three_seconds() {
    let mut panel = Panel::new(&Medal::ALL[..8]);
    for (run, route, step) in [
        (0, [1, 0, 7, 6], 0.3),
        (1, [1, 0, 3, 2], 1.1),
        (2, [5, 4, 7, 6], 0.3),
    ] {
        for (i, index) in route.into_iter().enumerate() {
            let time = f64::from(run) * 5.0 + i as f64 * step;
            let pos = panel.cell(index);
            if i == 2 {
                let across = panel.cell(index - 1);
                assert!(panel
                    .draw(time - 0.05, vec![Event::PointerMoved(across)])
                    .is_none());
            }
            assert!(panel.draw(time, vec![Event::PointerMoved(pos)]).is_none());
            assert!(!panel.shelf.cancel_flashlight());
            let result = panel.draw(time + 0.115, vec![]);
            assert_eq!(
                result,
                (i == 3 && run == 2).then_some(Action::Unlock(Medal::DeconstructionStar))
            );
            assert!(panel.draw(time + 0.15, vec![]).is_none());
        }
    }
}

#[test]
fn clockwise_and_counterclockwise_around_the_ninth_displayed_medal() {
    // 无时长奖章时，Gray Thaumaturgy 是第九枚。
    let medals = [&Medal::ALL[..8], &[Medal::GrayThaumaturgy]].concat();
    for direction in [1.0, -1.0] {
        let mut panel = Panel::new(&medals);
        for index in [7, 8] {
            let center = panel.cell(index);
            let events = (0..=48)
                .map(|i| {
                    let theta = direction * i as f32 * std::f32::consts::TAU / 48.0;
                    Event::PointerMoved(center + Vec2::angled(theta) * 42.0)
                })
                .collect();
            assert_eq!(
                panel.draw(index as f64, events),
                (index == 8).then_some(Action::Unlock(Medal::TheStrongest))
            );
        }
    }
    let mut orbit = Orbit::default();
    for i in 0..100 {
        let p = Vec2::angled(if i % 2 == 0 { 1.0 } else { 0.0 }) * 40.0;
        assert!(!orbit.sample(p, 60.0));
    }
}

#[test]
fn flashlight_spotlight_shrinks_with_hits_and_resets_on_miss_or_restart() {
    let mut panel = Panel::new(&Medal::ALL[..12]);
    let screen = Rect::from_min_size(Pos2::ZERO, panel.viewport);
    let mut original = None;
    let mut radius = |out: egui::FullOutput| {
        let ring = out.shapes.iter().find_map(|item| match &item.shape {
            egui::Shape::Circle(c) if !c.stroke.is_empty() => Some(c.radius),
            _ => None,
        });
        let mask = out.shapes.iter().find_map(|item| match &item.shape {
            egui::Shape::Mesh(m) if m.calc_bounds() == screen => Some(m),
            _ => None,
        });
        assert_eq!(ring.is_some(), mask.is_some());
        let mask = mask?;
        let mut uv = Rect::NOTHING;
        for v in &mask.vertices {
            uv.extend_with(v.uv);
        }
        // 光圈越小，覆盖同一窗口的 UV 范围越大，遮罩纹理保持不变。
        let scaled = uv.size() * ring.unwrap();
        let (id, reference) = *original.get_or_insert((mask.texture_id, scaled));
        assert_eq!(mask.texture_id, id);
        assert!((scaled - reference).length() < 0.01);
        ring
    };

    panel.shelf.start_flashlight();
    let start = panel.render(0.0, vec![Event::PointerMoved(pos2(125.0, 21.0))]);
    assert_eq!(radius(start), Some(100.0));
    let mut previous = 100.0;
    // 首次命中后故意断连，再命中一次后取消，最后一轮连续命中 12 次。
    for step in 1..=15 {
        let next = panel.shelf.flashlight.as_ref().unwrap().target.unwrap();
        let miss = step == 2;
        let pos = panel.cell(if miss { (next + 1) % 12 } else { next });
        let now = f64::from(step);
        panel.draw(now, vec![Event::PointerMoved(pos)]);
        assert_eq!(radius(panel.render(now + 0.119, vec![])), Some(previous));
        let hit = panel.render(now + 0.121, vec![]);
        if step == 15 {
            assert_eq!(radius(hit), None);
            assert_eq!(
                panel.shelf.action.take(),
                Some(Action::Unlock(Medal::Flashlight))
            );
            break;
        }
        let mid = radius(panel.render(now + 0.19, vec![])).unwrap();
        let settled = radius(panel.render(now + 0.37, vec![])).unwrap();
        if miss {
            assert!(previous < mid && mid < settled);
            assert_eq!(settled, 100.0);
        } else {
            assert!(previous > mid && mid > settled);
        }
        previous = settled;
        if step == 3 {
            assert!(panel.shelf.cancel_flashlight());
            assert_eq!(radius(panel.render(now + 0.38, vec![])), None);
            panel.shelf.start_flashlight();
            assert_eq!(radius(panel.render(now + 0.39, vec![])), Some(100.0));
            previous = 100.0;
        }
        if step == 14 {
            assert!((settled - 50.0).abs() < 1.0);
        }
    }
}

#[test]
fn flashlight_only_lights_visible_cells_and_needs_twelve_hits_after_a_miss() {
    let mut panel = Panel::new(&Medal::ALL[..12]);
    panel.viewport = vec2(320.0, 210.0);
    panel.shelf.start_flashlight();
    panel.draw(0.0, vec![]);
    for i in 0..16 {
        let active = panel.shelf.flashlight.as_ref().unwrap();
        let next = active.target.unwrap();
        assert!(next < 4, "second row is clipped");
        let pos = panel.cell(if i == 3 { (next + 1) % 4 } else { next });
        let now = 1.0 + f64::from(i);
        assert!(panel.draw(now, vec![Event::PointerMoved(pos)]).is_none());
        assert!(panel.draw(now + 0.10, vec![]).is_none());
        let action = panel.draw(now + 0.14, vec![]);
        assert_eq!(
            action,
            (i == 15).then_some(Action::Unlock(Medal::Flashlight))
        );
        if i != 15 {
            let expected = if i < 3 { i + 1 } else { i - 3 };
            assert!(panel.draw(now + 0.50, vec![]).is_none());
            assert_eq!(
                panel.shelf.flashlight.as_ref().unwrap().combo,
                expected as usize
            );
        }
    }
    assert!(!panel.shelf.cancel_flashlight());
    panel.shelf.start_flashlight();
    assert!(panel.shelf.cancel_flashlight());
}

#[test]
fn flashlight_with_two_medals_uses_distinct_targets_and_suppresses_click_replays() {
    let mut panel = Panel::new(&Medal::ALL[..2]);
    panel.viewport = vec2(320.0, 210.0);
    panel.shelf.start_flashlight();
    panel.draw(0.0, vec![]);
    let target = |panel: &Panel| panel.shelf.flashlight.as_ref().unwrap().target.unwrap();
    let first = target(&panel);
    let pos = pos2(12.0 + 143.0 * (first as f32 + 0.5), 123.0);
    assert!(panel.click(pos, 0.1).is_none());
    assert_eq!(target(&panel), first);
    assert!(panel.draw(0.3, vec![]).is_none());
    assert_eq!(target(&panel), 1 - first);
    assert!(panel.draw(10.0, vec![]).is_none());
    assert_eq!(panel.shelf.flashlight.as_ref().unwrap().combo, 1);
    assert!(panel.click(pos2(170.0, 21.0), 11.0).is_none());
    assert!(!panel.shelf.cancel_flashlight());
}

fn fling_left(panel: &mut Panel, index: usize, release: f64, medal: Medal) {
    // 从格子偏右处起拖，最窄的窗口中也能向左移动 66 px 后在窗口内松手。
    let start = panel.cell(index) + vec2(23.0, 0.0);
    let movement = |step: f32| start - vec2(step * 22.0, 0.0);
    assert!(panel
        .draw(release - 0.09, vec![Event::PointerMoved(start)])
        .is_none());
    assert!(panel
        .draw(release - 0.075, vec![button(start, Primary, true)])
        .is_none());
    for i in 1..=3 {
        let time = release - 0.075 + f64::from(i) * 0.020;
        assert!(panel
            .draw(time, vec![Event::PointerMoved(movement(i as f32))])
            .is_none());
    }
    assert_eq!(
        panel.draw(release, vec![button(movement(3.0), Primary, false)]),
        Some(Action::Fling(medal))
    );
}

#[test]
fn only_flinging_where_am_i_after_all_fifteen_prerequisites_releases_the_cursor() {
    let medals = [&Medal::ALL[..8], &Medal::ALL[12..19]].concat();
    let before: Vec<_> = medals
        .iter()
        .copied()
        .filter(|&m| m != Medal::CourierCatapult)
        .collect();
    let mut panel = Panel::new(&before);
    let exit = panel.cell(0) + vec2(26.0, 22.0);
    panel.draw(0.0, vec![]);

    // 这一甩本身刚好得到第十五枚，也不能追溯触发终章。
    fling_left(&mut panel, 0, 1.0, Medal::WhereAmI);
    panel.unlocked = Medals::for_test(&medals);
    panel.draw(1.33, vec![]);
    assert_eq!(
        panel.click(exit, 2.0),
        Some(Action::Replay(Medal::WhereAmI))
    );

    fling_left(&mut panel, 1, 3.0, Medal::Rhythm);
    panel.draw(3.33, vec![]);
    assert_eq!(
        panel.click(exit, 4.0),
        Some(Action::Replay(Medal::WhereAmI))
    );
}

#[test]
fn escaped_cursor_only_accepts_clicks_after_return_and_exit_with_no_time_limit() {
    // 奖章是竖向六边形，独立指针是正方形图层。只检查本帧实际画出的图形。
    let cursor = |frame: egui::FullOutput| {
        frame.shapes.iter().find_map(|item| {
            let egui::Shape::Mesh(mesh) = &item.shape else {
                return None;
            };
            let rect = mesh.calc_bounds();
            ((rect.width() - rect.height()).abs() < 0.5).then(|| rect.center())
        })
    };
    let medals = [&Medal::ALL[..8], &Medal::ALL[12..19]].concat();
    for width in [320., 400.] {
        let mut panel = Panel::new(&medals);
        panel.viewport.x = width;
        let center = panel.cell(0);
        let exit = center + vec2(26.0, 22.0);
        panel.draw(0.0, vec![]);
        assert_eq!(
            panel.click(center, 0.1),
            Some(Action::Replay(Medal::WhereAmI))
        );
        assert_eq!(
            panel.click(exit, 0.3),
            Some(Action::Replay(Medal::WhereAmI))
        );
        fling_left(&mut panel, 0, 1.0, Medal::WhereAmI);
        // 前 320 ms 奖章复位，接下来 360 ms 小光标移出，期间点击均不解锁。
        assert!(cursor(panel.render(1.19, vec![])).is_none());
        assert_ne!(
            panel.click(exit, 1.22),
            Some(Action::Unlock(Medal::ThereYouAre))
        );
        let moving = cursor(panel.render(1.42, vec![])).expect("奖章复位后指针开始移动");
        assert_ne!(
            panel.click(exit, 1.54),
            Some(Action::Unlock(Medal::ThereYouAre))
        );
        let stopped = cursor(panel.render(1.72, vec![])).expect("指针应留在奖章右下角");
        assert!(moving.distance(center) < stopped.distance(center));
        assert!(stopped.distance(exit) < 6.0);
        assert_eq!(
            panel.click(exit, 600.0),
            Some(Action::Unlock(Medal::ThereYouAre))
        );
        let mut complete = medals.clone();
        complete.push(Medal::ThereYouAre);
        panel.unlocked = Medals::for_test(&complete);
        assert!(cursor(panel.render(601.0, vec![])).is_none());
        assert_eq!(
            panel.click(exit, 602.0),
            Some(Action::Replay(Medal::WhereAmI))
        );
    }
}
