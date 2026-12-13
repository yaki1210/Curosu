//! 分层窗口的软件光效。射线由三角形扫描线生成，每帧只在可见范围内混合。
use super::{over, Raster, Reveal, BLUE, WHITE};
use std::f32::consts::TAU;

impl Raster<'_> {
    /// 在高分屏上只缩放光效，保留前景奖章与文字的原生分辨率。
    /// 预乘的 ARGB 可直接按通道插值，奇数尺寸的最后一行/列延用边缘像素。
    pub(super) fn expand_background(&mut self, source: &[u32]) {
        let w = self.w as usize;
        let half_w = w.div_ceil(2);
        let average = |a: u32, b: u32| (a & b) + (((a ^ b) & 0xfefefefe) >> 1);
        for (y, row) in source.chunks_exact(half_w).enumerate() {
            let start = 2 * y * w;
            let dest = &mut self.buf[start..start + w];
            for (pair, input) in dest.as_chunks_mut::<2>().0.iter_mut().zip(row.windows(2)) {
                pair[0] = input[0];
                pair[1] = average(input[0], input[1]);
            }
            dest[(half_w - 1) * 2..].fill(row[half_w - 1]);
            if y > 0 {
                let (above, below) = self.buf.split_at_mut(start);
                let (top, gap) = above[start - 2 * w..].split_at_mut(w);
                for ((pixel, &a), &b) in gap.iter_mut().zip(top.iter()).zip(below.iter()) {
                    *pixel = average(a, b);
                }
            }
        }
        let len = self.buf.len();
        if self.h % 2 == 0 {
            self.buf.copy_within(len - 2 * w..len - w, len - w);
        }
    }

    pub(super) fn backdrop(&mut self, x: i32, y: i32, r: f32, frame: Reveal) {
        // 内外两层按不同的角速度顺时针旋转，光条和粒子始终在盘后。
        self.rays(x, y, r * 2.25, frame.elapsed / 40_000.0, 0.10 * frame.disc);
        if frame.beams > 0.0 {
            self.strips(x, y, r, frame.beams);
        }
        self.particles(x, y, r, frame);
        self.disc(x, y, r, frame);
        self.rays(x, y, r * 0.98, frame.elapsed / 20_000.0, 0.25 * frame.disc);
    }

    fn strips(&mut self, x: i32, y: i32, r: f32, progress: f32) {
        let width = (x as f32 - r).max(1.0) * (1.0 - (1.0 - progress).powi(5));
        let half = (r * 0.0125).max(0.7);
        let reach = (r * 0.25).ceil() as i32;
        self.area((0, y - reach, self.w, y + reach), |px, py, pixel| {
            let dx = ((px - x) as f32 + 0.5).abs() - r + 1.0;
            if dx < 0.0 || dx > width {
                return;
            }
            let fade = progress * (1.0 - dx / width);
            let dy = ((py - y) as f32 + 0.5).abs();
            let glow = 1.0 - dy / reach as f32;
            over(pixel, BLUE, 0.50 * fade * glow.powi(4));
            over(pixel, WHITE, fade * (half + 0.5 - dy).clamp(0.0, 1.0));
        });
    }

    fn disc(&mut self, x: i32, y: i32, r: f32, frame: Reveal) {
        let glow = r * 0.25;
        let rim = (r * 0.025).max(1.5);
        let extent = (r + glow).ceil() as i32;
        let inv_side = 1.0 / (r * 0.48);
        let scroll = frame.elapsed * 0.00012 * r;
        self.area(
            (x - extent, y - extent, x + extent, y + extent),
            |px, py, pixel| {
                let dx = (px - x) as f32 + 0.5;
                let dy = (py - y) as f32 + 0.5;
                let edge = (dx * dx + dy * dy).sqrt() - r;
                // 白边的抗锯齿像素也要叠在辉光上，避免出现一圈深色锯齿。
                if edge > -0.5 && edge < glow {
                    over(pixel, BLUE, frame.disc * 0.50 * (1.0 - edge / glow).powi(3));
                }
                if edge >= 0.5 {
                    return;
                }
                if edge > -rim + 0.5 {
                    over(pixel, WHITE, (0.5 - edge).min(1.0) * frame.disc);
                } else {
                    // 斜坐标系中的一个单元由两枚等边三角形组成，底纹随时间向上移动。
                    let v = (dy + scroll) * inv_side * 1.1547 + 4.0;
                    let u = dx * inv_side + 8.0 - v * 0.5;
                    let col = u.floor();
                    let row = v.floor();
                    let lower = i32::from((u - col) + (v - row) >= 1.0);
                    let index = ((col as i32 * 13) ^ (row as i32 * 7) ^ (lower * 11)) & 7;
                    let colour = [
                        0x04222b, 0x052831, 0x05262f, 0x04242e, 0x052933, 0x05252f, 0x04232c,
                        0x052732,
                    ][index as usize];
                    if frame.disc == 1.0 {
                        *pixel = 0xff000000 | colour;
                    } else {
                        over(pixel, colour, frame.disc);
                    }
                    if edge > -rim - 0.5 {
                        over(pixel, WHITE, (edge + rim + 0.5) * frame.disc);
                    }
                }
            },
        );
    }

    // 一束光由 3 个顶点界定。按扫描线裁切后，用半径衰减透明度，
    // 避免逐像素计算极角，超宽屏边缘也无需建立额外的全屏位图。
    fn rays(&mut self, x: i32, y: i32, r: f32, rotation: f32, alpha: f32) {
        let center = (x as f32, y as f32);
        let inv = 1.0 / (r * r);
        for i in 0..36 {
            let variation = (i * 17 % 31) as f32 / 31.0;
            let angle = TAU * (rotation + (i as f32 + variation * 0.24) / 36.0);
            let width = 0.014 + 0.12 * variation.powi(2);
            let strength = alpha * (0.25 + 0.75 * (i * 13 % 23) as f32 / 23.0);
            let tip = |a: f32| {
                let (s, c) = a.sin_cos();
                (center.0 + c * r, center.1 + s * r)
            };
            let mut points = [center, tip(angle), tip(angle + width)];
            points.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
            let [a, b, c] = points;
            let intersection = |u: (f32, f32), v: (f32, f32), scan: f32| {
                u.0 + (v.0 - u.0) * (scan - u.1) / (v.1 - u.1)
            };
            for py in (a.1.round() as i32).max(0)..(c.1.round() as i32).min(self.h) {
                let scan = py as f32 + 0.5;
                let first = intersection(a, c, scan);
                let other = if scan < b.1 {
                    intersection(a, b, scan)
                } else {
                    intersection(b, c, scan)
                };
                let dy = scan - center.1;
                let start = first.min(other).floor().max(0.0) as i32;
                let end = (first.max(other).ceil() as i32).min(self.w);
                for px in start..end {
                    let dx = px as f32 + 0.5 - center.0;
                    let distance_sq = (dx * dx + dy * dy) * inv;
                    // 留出中心的文字区，避免旋转时细线在字形间闪烁。
                    let falloff =
                        (1.0 - distance_sq).max(0.0).powi(2) * (distance_sq * 12.0).min(1.0);
                    let coverage = (first.max(other) - px as f32).min(1.0)
                        - (first.min(other) - px as f32).max(0.0);
                    let pixel = &mut self.buf[(py * self.w + px) as usize];
                    over(pixel, 0xb9ecff, strength * falloff * coverage);
                }
            }
        }
    }

    fn particles(&mut self, x: i32, y: i32, r: f32, frame: Reveal) {
        let size = (r * 0.027).max(2.0);
        let reach = size.ceil() as i32;
        for i in 0..48 {
            let t = frame.elapsed / 500.0 + i as f32 / 48.0;
            let age = t.fract();
            let angle = 2.399_963 * (t.floor() * 48.0 - i as f32);
            let (s, c) = angle.sin_cos();
            let distance = r * (1.0 + age);
            let cx = x + (distance * c).round() as i32;
            let cy = y + (distance * s).round() as i32;
            let opacity = frame.disc * (1.0 - age);
            self.area(
                (cx - reach, cy - reach, cx + reach + 1, cy + reach + 1),
                |px, py, pixel| {
                    let d = ((px - cx).pow(2) + (py - cy).pow(2)) as f32 / (size * size);
                    let soft = (1.0 - d).max(0.0);
                    over(pixel, BLUE, 0.55 * opacity * soft.powi(3));
                    over(pixel, WHITE, opacity * (1.0 - d * 12.0).max(0.0));
                },
            );
        }
    }

    pub(super) fn halo(&mut self, x: i32, y: i32, size: f32, alpha: f32) {
        let radius = size * 0.83;
        let extent = radius.ceil() as i32;
        self.area(
            (x - extent, y - extent, x + extent, y + extent),
            |px, py, pixel| {
                let d = ((px - x).pow(2) + (py - y).pow(2)) as f32 / (radius * radius);
                if d < 1.0 {
                    over(pixel, BLUE, alpha * 0.65 * (1.0 - d).powi(3));
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upscaling_blends_argb_and_covers_odd_monitor_edges() {
        for (w, h) in [(3, 3), (4, 3), (3, 4), (4, 4)] {
            let mut pixels = vec![0; (w * h) as usize];
            let mut raster = Raster {
                w,
                h,
                buf: &mut pixels,
            };
            raster.expand_background(&[0x40080000, 0x80100000, 0x60100000, 0xa0180000]);
            assert_eq!(pixels[0], 0x40080000);
            assert_eq!(pixels[w as usize + 1], 0x70100000);
            assert_eq!(*pixels.last().unwrap(), 0xa0180000);
            assert!(!pixels.contains(&0));
        }
    }
}
