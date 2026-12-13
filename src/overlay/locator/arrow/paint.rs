//! 组合方案的局部坐标与 Pen 稿一致。只有箭杆、速度线和网点覆盖的长度会变。
use super::Frame;
use crate::overlay::surface::alpha_byte;
use tiny_skia::{FillRule, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform};

const INK: u32 = 0x191722;
const WHITE: u32 = 0xffffff;
const SHADE: u32 = 0xdad8e3;

fn polygon(points: &[(f32, f32)]) -> Path {
    let mut path = PathBuilder::new();
    path.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        path.line_to(x, y);
    }
    path.close();
    path.finish().unwrap()
}

struct Pen<'a, 'b> {
    target: &'a mut PixmapMut<'b>,
    transform: Transform,
    alpha: u8,
}

impl Pen<'_, '_> {
    fn paint(&self, rgb: u32) -> Paint<'static> {
        let mut paint = Paint::default();
        paint.set_color_rgba8(rgb as u8, (rgb >> 8) as u8, (rgb >> 16) as u8, self.alpha);
        paint
    }

    fn fill(&mut self, path: &Path, color: u32) {
        self.target.fill_path(
            path,
            &self.paint(color),
            FillRule::Winding,
            self.transform,
            None,
        );
    }

    fn stroke(&mut self, path: &Path, color: u32, width: f32) {
        let stroke = Stroke {
            width,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.target
            .stroke_path(path, &self.paint(color), &stroke, self.transform, None);
    }

    fn body(&mut self, extension: f32) {
        let end = 218.0 + extension;
        let shaft = |x: f32| x + (x - 121.0) * extension / 97.0;
        for points in [
            [(132.0, -33.0), (222.0, -36.0), (205.0, -32.0)],
            [(128.0, 35.0), (234.0, 31.0), (208.0, 36.0)],
            [(150.0, 45.0), (205.0, 41.0), (185.0, 45.0)],
        ] {
            let streak = polygon(&points.map(|(x, y)| (shaft(x), y)));
            self.stroke(&streak, INK, 2.6);
            self.fill(&streak, WHITE);
        }
        let silhouette = |offset: f32| {
            polygon(&[
                (22.0, 0.0),
                (121.0, -61.0),
                (121.0, -22.0),
                (end, -22.0),
                (end, 22.0 + offset),
                (121.0, 22.0 + offset),
                (121.0, 61.0 + offset),
            ])
        };
        let shadow = silhouette(5.0);
        self.stroke(&shadow, WHITE, 9.0);
        self.fill(&shadow, INK);
        self.stroke(&shadow, INK, 5.0);
        let front = silhouette(0.0);
        self.fill(&front, WHITE);
        self.fill(
            &polygon(&[(22.0, 0.0), (121.0, 46.0), (121.0, 61.0)]),
            SHADE,
        );
        self.fill(
            &polygon(&[
                (112.0, 11.0),
                (end - 7.0, 11.0),
                (end, -22.0),
                (end, 22.0),
                (121.0, 22.0),
                (121.0, 36.0),
            ]),
            SHADE,
        );
        self.dots(end);
        self.stroke(&front, INK, 4.8);
        self.fill(&polygon(&[(end, 0.0), (end, 6.0), (end - 31.0, 0.0)]), INK);
        self.fill(
            &polygon(&[(end, -10.0), (end, -6.0), (end - 20.0, -11.0)]),
            INK,
        );
    }

    fn dots(&mut self, end: f32) {
        let mut dots = PathBuilder::new();
        for row in 2..18 {
            let y = -5.0 + row as f32 * 3.6;
            let mut x = 48.0 + (row % 2) as f32 * 1.8;
            while x < end - 2.0 {
                let edge = if x < 119.0 { (x - 22.0) * 0.608 } else { 21.0 };
                let r = 1.34_f32
                    .min((y - edge + 20.0) * 0.084)
                    .min((x - 46.0) * 0.025)
                    .min((edge - y - 1.0) * 0.5)
                    .min((end - 3.0 - x) * 0.15);
                if r >= 0.35 {
                    dots.push_circle(x, y, r);
                }
                x += 3.6;
            }
        }
        if let Some(dots) = dots.finish() {
            self.fill(&dots, 0x858192);
        }
    }
}

pub(super) fn arrow(target: &mut PixmapMut<'_>, frame: Frame, point: (i32, i32)) {
    let (x, y) = (point.0 as f32, point.1 as f32);
    let (dx, dy) = frame.direction;
    if frame.rays > 0.0 {
        let s = frame.ray_scale;
        let mut pen = Pen {
            target,
            transform: Transform::from_row(s, 0.0, 0.0, s, x, y),
            alpha: alpha_byte(frame.rays) as u8,
        };
        let rays = if dx < -0.23 {
            [
                [(14.0, -21.0), (26.0, -56.0), (40.0, -47.0)],
                [(26.0, -11.0), (56.0, -30.0), (62.0, -16.0)],
                [(26.0, 3.0), (54.0, 0.0), (53.0, 14.0)],
            ]
        } else {
            [
                [(-20.0, -16.0), (-55.0, -33.0), (-46.0, -45.0)],
                [(-26.0, -1.0), (-67.0, 7.0), (-67.0, -7.0)],
                [(-21.0, 13.0), (-43.0, 33.0), (-49.0, 24.0)],
            ]
        };
        for points in rays {
            let ray = polygon(&points);
            pen.stroke(&ray, WHITE, 5.4);
            pen.fill(&ray, WHITE);
            pen.stroke(&ray, INK, 2.5);
        }
    }
    let offset = frame.gap - 22.0 * frame.scale;
    let (a, b) = (dx * frame.scale, dy * frame.scale);
    Pen {
        target,
        transform: Transform::from_row(a, b, -b, a, x + dx * offset, y + dy * offset),
        alpha: 255,
    }
    .body(frame.extension);
}
