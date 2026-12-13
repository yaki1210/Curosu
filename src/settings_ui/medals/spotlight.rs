//! +FL 的局部光照，只在设置窗口绘制，不启动桌面定位效果。
use super::challenges::Flashlight;
use egui::{
    pos2, vec2, Color32, ColorImage, Painter, Pos2, Rect, Stroke, TextureHandle, TextureOptions,
};

#[derive(Default)]
pub(super) struct Spotlight {
    mask: Option<TextureHandle>,
}

impl Spotlight {
    const START_RADIUS: f32 = 100.0;
    const MIN_RADIUS: f32 = 50.0;
    const FEATHER: f32 = 26.0;
    const EXTENT: f32 = Self::START_RADIUS + Self::FEATHER;

    fn radius(painter: &Painter, fl: &Flashlight) -> f32 {
        let id = painter.layer_id().id.with("radius");
        if fl.combo == 0 && !fl.missed {
            // 新挑战直接使用初始半径，清掉上次退出时仍在播放的过渡。
            painter
                .ctx()
                .animate_value_with_time(id, Self::START_RADIUS, 0.0);
            return Self::START_RADIUS;
        }
        // 最后一击立即结束挑战，找最后一枚奖章时应已达到最小半径。
        let target = egui::emath::remap_clamp(
            fl.combo as f32,
            0.0..=(Flashlight::GOAL - 1) as f32,
            Self::START_RADIUS..=Self::MIN_RADIUS,
        );
        painter.ctx().animate_value_with_time(id, target, 0.15)
    }

    fn mask_image() -> ColorImage {
        const SIDE: usize = 256;
        let mut image = ColorImage::new([SIDE, SIDE], Color32::TRANSPARENT);
        for (i, pixel) in image.pixels.iter_mut().enumerate() {
            let offset = vec2((i % SIDE) as f32 + 0.5, (i / SIDE) as f32 + 0.5)
                * (2.0 / SIDE as f32)
                - vec2(1.0, 1.0);
            let distance = offset.length() * Self::EXTENT;
            let t = (0.5 + (distance - Self::START_RADIUS) / (2.0 * Self::FEATHER)).clamp(0.0, 1.0);
            let alpha = (192.0 * t * t * (3.0 - 2.0 * t)).round() as u8;
            *pixel = Color32::from_rgba_unmultiplied(16, 13, 29, alpha);
        }
        image
    }

    pub(super) fn paint(&mut self, painter: &Painter, pointer: Pos2, fl: &Flashlight) {
        let bounds = painter.clip_rect();
        if !bounds.contains(pointer) {
            return;
        }
        // 用同一个半径缩放光圈和羽化遮罩，移动和缩放都复用原纹理。
        let radius = Self::radius(painter, fl);
        let extent = Self::EXTENT * (radius / Self::START_RADIUS);
        let mask = self.mask.get_or_insert_with(|| {
            painter.ctx().load_texture(
                "flashlight-mask",
                Self::mask_image(),
                TextureOptions::LINEAR,
            )
        });
        let uv = |p: Pos2| pos2(0.5, 0.5) + (p - pointer) / (2.0 * extent);
        painter.image(
            mask.id(),
            bounds,
            Rect::from_min_max(uv(bounds.min), uv(bounds.max)),
            Color32::WHITE,
        );
        painter.circle_stroke(
            pointer,
            radius,
            Stroke::new(
                1.25_f32,
                Color32::from_rgba_unmultiplied(216, 198, 255, 160),
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_has_a_clear_center_and_fades_to_uniform_edges() {
        let mask = Spotlight::mask_image();
        let [w, h] = mask.size;
        let alpha = |x, y| mask[(x, y)].a();
        assert_eq!(alpha(w / 2, h / 2), 0);
        let dark = alpha(0, 0);
        assert!(dark > 150);
        assert!((0..w).all(|x| alpha(x, 0) == dark && alpha(x, h - 1) == dark));
        assert!((0..h).all(|y| alpha(0, y) == dark && alpha(w - 1, y) == dark));
        for x in w / 2 + 1..w {
            let step = alpha(x, h / 2) as i16 - alpha(x - 1, h / 2) as i16;
            assert!((0..=8).contains(&step));
        }
    }
}
