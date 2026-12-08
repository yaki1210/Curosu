use crate::overlay::render::{decode_png, Texture};
use std::f32::consts::TAU;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GdiFlush,
    SelectObject, SetBkMode, SetTextColor, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, HDC, HGDIOBJ, OUT_DEFAULT_PRECIS, TRANSPARENT,
};

pub(super) const REVEAL_MS: f32 = 3400.0;
const MEDAL_PNG: &[u8] = include_bytes!("../../../assets/hamster-wheel.png");
const SCRIM: u32 = 0x09101a;
const RING: u32 = 0xc8f1ff;
const GLOW: u32 = 0x539fe3;

struct Surface {
    dc: HDC,
    bitmap: HGDIOBJ,
    previous: HGDIOBJ,
    bits: *mut u32,
    w: i32,
    h: i32,
}

impl Surface {
    unsafe fn new(w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            return None;
        }
        let previous = SelectObject(dc, bitmap);
        if previous.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return None;
        }
        Some(Self {
            dc,
            bitmap,
            previous,
            bits: bits.cast(),
            w,
            h,
        })
    }

    fn pixels(&mut self) -> &mut [u32] {
        // The selected top-down, 32-bit DIB is valid until this surface is dropped.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

struct Label {
    mask: Vec<u8>,
    w: i32,
    h: i32,
    color: u32,
}

impl Label {
    unsafe fn new(text: &str, w: i32, size: i32, weight: i32, color: u32) -> Option<Self> {
        let h = (size * 3 / 2).max(1);
        let mut surface = Surface::new(w, h)?;
        surface.pixels().fill(0);
        let dc = surface.dc;
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            OUT_DEFAULT_PRECIS.into(),
            CLIP_DEFAULT_PRECIS.into(),
            ANTIALIASED_QUALITY.into(),
            DEFAULT_PITCH.into(),
            windows_sys::w!("Microsoft YaHei UI"),
        );
        if font.is_null() {
            return None;
        }
        let previous = SelectObject(dc, font);
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00ffffff);
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut rect,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        GdiFlush();
        SelectObject(dc, previous);
        DeleteObject(font);
        let mask = surface.pixels().iter().map(|p| (p >> 8) as u8).collect();
        Some(Self { mask, w, h, color })
    }

    fn draw(&self, raster: &mut Raster, x: i32, y: i32, opacity: f32) {
        let (left, top) = (x - self.w / 2, y - self.h / 2);
        if opacity <= 0.0
            || left < 0
            || top < 0
            || left + self.w > raster.w
            || top + self.h > raster.h
        {
            return;
        }
        for row in 0..self.h {
            let start = (top + row) as usize * raster.w as usize + left as usize;
            let source = row as usize * self.w as usize;
            for (pixel, &mask) in raster.buf[start..start + self.w as usize]
                .iter_mut()
                .zip(&self.mask[source..source + self.w as usize])
            {
                if mask != 0 {
                    over(pixel, self.color, f32::from(mask) * opacity / 255.0);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Reveal {
    disc: f32,
    beams: f32,
    medal: f32,
    medal_rise: f32,
    heading: f32,
    name: f32,
    detail: f32,
    elapsed: f32,
}

impl Reveal {
    fn at(ms: f32, reduce_motion: bool) -> Self {
        let elapsed = if reduce_motion { REVEAL_MS } else { ms };
        let phase = |delay, duration| ease((elapsed - delay) / duration);
        Self {
            disc: phase(160.0, 650.0),
            beams: phase(650.0, 1050.0),
            medal: phase(800.0, 650.0),
            medal_rise: phase(1650.0, 850.0),
            heading: phase(1650.0, 700.0),
            name: phase(2300.0, 550.0),
            detail: phase(2520.0, 880.0),
            elapsed,
        }
    }
}

// Native approximation of cubic-bezier(0.23, 1, 0.32, 1).
pub(super) fn ease(progress: f32) -> f32 {
    if progress <= 0.0 {
        return 0.0;
    }
    if progress >= 1.0 {
        return 1.0;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..13 {
        let t = (low + high) * 0.5;
        let u = 1.0 - t;
        let x = 3.0 * u * u * t * 0.23 + 3.0 * u * t * t * 0.32 + t * t * t;
        if x < progress {
            low = t;
        } else {
            high = t;
        }
    }
    1.0 - (1.0_f32 - (low + high) * 0.5).powi(3)
}

pub(super) struct Scene {
    surface: Surface,
    medal: Texture,
    radius: f32,
    heading: Label,
    name: Label,
    detail: Label,
}

impl Scene {
    pub(super) unsafe fn new(w: i32, h: i32, laps: u32, caption: &str) -> Option<Self> {
        let radius = (h as f32 * 0.205).min(w as f32 * 0.31);
        let text_width = (radius * 1.7).round() as i32;
        let label = |text: &str, ratio: f32, weight, color| {
            Label::new(
                text,
                text_width,
                (radius * ratio).round() as i32,
                weight,
                color,
            )
        };
        Some(Self {
            surface: Surface::new(w, h)?,
            medal: decode_png(MEDAL_PNG)?,
            radius,
            heading: label(caption, 0.087, 300, 0xd7eafa)?,
            name: label("Hamster Wheel", 0.119, 700, 0xf2f8ff)?,
            detail: label(
                &format!("在 osu!lazer 模式下转满 {laps} 圈"),
                0.061,
                400,
                0xaacde0,
            )?,
        })
    }

    pub(super) fn dc(&self) -> HDC {
        self.surface.dc
    }

    pub(super) fn draw(&mut self, age: f32, reduce_motion: bool) {
        let frame = Reveal::at(age, reduce_motion);
        let (w, h) = (self.surface.w, self.surface.h);
        let mut raster = Raster {
            buf: self.surface.pixels(),
            w,
            h,
        };
        let scrim_strength = 0.53 + 0.04 * frame.disc;
        raster
            .buf
            .fill(premultiply(SCRIM, alpha_byte(scrim_strength)));
        let (x, y) = (w / 2, h / 2);
        let expansion = frame.disc;
        let radius = self.radius * (0.85 + 0.15 * expansion);
        if frame.beams > 0.0 {
            raster.beams(x, y, radius, frame.beams);
        }
        if expansion > 0.0 {
            raster.particles(x, y, self.radius, frame);
            raster.disc(x, y, radius, frame);
        }
        if frame.medal > 0.0 {
            let medal_y = y - (self.radius * 0.40 * frame.medal_rise).round() as i32;
            let size = self.radius * (0.85 + 0.09 * frame.medal - 0.20 * frame.medal_rise);
            raster.medal(&self.medal, x, medal_y, size, frame.medal);
        }
        self.heading.draw(
            &mut raster,
            x,
            y + (self.radius * 0.16).round() as i32,
            frame.heading,
        );
        self.name.draw(
            &mut raster,
            x,
            y + (self.radius * 0.42).round() as i32,
            frame.name,
        );
        self.detail.draw(
            &mut raster,
            x,
            y + (self.radius * 0.62).round() as i32,
            frame.detail,
        );
    }

    #[cfg(test)]
    fn pixels(&mut self) -> &[u32] {
        self.surface.pixels()
    }
}

struct Raster<'a> {
    buf: &'a mut [u32],
    w: i32,
    h: i32,
}

impl Raster<'_> {
    fn area(&mut self, rect: (i32, i32, i32, i32), mut paint: impl FnMut(i32, i32, &mut u32)) {
        let (left, top, right, bottom) = rect;
        let left = left.clamp(0, self.w) as usize;
        let right = right.clamp(0, self.w) as usize;
        if left >= right {
            return;
        }
        for y in top.max(0)..bottom.min(self.h) {
            let offset = y as usize * self.w as usize;
            let pixels = &mut self.buf[offset + left..offset + right];
            for (x, pixel) in (left..right).zip(pixels) {
                paint(x as i32, y, pixel);
            }
        }
    }

    fn beams(&mut self, x: i32, y: i32, radius: f32, progress: f32) {
        let half_height = radius * 0.20;
        let inner = radius - 1.0;
        let reach = (x as f32 - inner).max(1.0) * progress;
        self.area(
            (
                0,
                y - half_height.ceil() as i32,
                self.w,
                y + half_height.ceil() as i32 + 1,
            ),
            |px, py, pixel| {
                let along = (px - x).abs() as f32 - inner;
                if along < 0.0 || along > reach {
                    return;
                }
                let taper = (1.0 - along / reach).sqrt() * progress;
                let center = (py - y).abs() as f32;
                let soft = (1.0 - center / half_height).clamp(0.0, 1.0);
                let core = (radius * 0.012 + 0.65 - center).clamp(0.0, 1.0);
                over(pixel, GLOW, 0.5 * soft.powi(3) * taper);
                over(pixel, RING, 0.90 * core * taper);
            },
        );
    }

    fn disc(&mut self, x: i32, y: i32, radius: f32, frame: Reveal) {
        let spread = radius * 0.32;
        let rim = (radius * 0.016).max(1.2);
        let extent = (radius + spread).ceil() as i32;
        let rotation = frame.elapsed * 0.00023;
        let (sin, cos) = rotation.sin_cos();
        self.area(
            (x - extent, y - extent, x + extent + 1, y + extent + 1),
            |px, py, pixel| {
                let dx = (px - x) as f32 + 0.5;
                let dy = (py - y) as f32 + 0.5;
                let distance = (dx * dx + dy * dy).sqrt();
                let edge = distance - radius;
                let fill = (0.5 - edge).clamp(0.0, 1.0);
                if fill > 0.0 {
                    let ux = (dx * cos - dy * sin) / radius;
                    let uy = (dx * sin + dy * cos) / radius;
                    let angular =
                        (ux * 3.6 + uy * 2.2).floor() as i32 ^ (uy * 4.6 - ux * 1.2).floor() as i32;
                    let lighting = ((1.0 - distance / radius) * 0.42
                        + uy * -0.20
                        + (angular.rem_euclid(5) as f32 - 2.0) * 0.065)
                        .clamp(0.0, 1.0);
                    let shade = tint(0x102539, 0x17526a, lighting);
                    over(pixel, shade, fill * frame.disc * 0.985);
                } else if edge < spread {
                    let falloff = 1.0 - edge / spread;
                    over(pixel, GLOW, 0.70 * falloff.powi(4) * frame.disc);
                }
                let rim_alpha = (rim + 0.65 - edge.abs()).clamp(0.0, 1.0);
                if rim_alpha > 0.0 {
                    over(pixel, RING, rim_alpha * frame.disc * 0.96);
                }
            },
        );
    }

    fn particles(&mut self, x: i32, y: i32, radius: f32, frame: Reveal) {
        for i in 0..41 {
            let angle = 2.399_963 * i as f32 + 0.22 * frame.disc;
            let spread = ((i * 29) % 37) as f32 / 37.0;
            let age = (frame.elapsed * 0.00025 + spread).fract();
            let distance = radius * (1.08 + spread * 0.76 + age * 0.27);
            let (sin, cos) = (angle % TAU).sin_cos();
            let cx = x + (distance * cos) as i32;
            let cy = y + (distance * sin * 0.78) as i32;
            let size = (radius * (0.009 + spread * 0.009)).max(1.0);
            let reach = (size * 2.0).ceil() as i32;
            let opacity = frame.disc * (1.0 - age) * (0.23 + spread * 0.27);
            self.area(
                (cx - reach, cy - reach, cx + reach + 1, cy + reach + 1),
                |px, py, pixel| {
                    let d2 = ((px - cx) as f32).powi(2) + ((py - cy) as f32).powi(2);
                    let soft = (1.0 - d2 / (4.0 * size * size)).max(0.0);
                    over(pixel, RING, soft * soft * opacity);
                },
            );
        }
    }

    fn medal(&mut self, medal: &Texture, x: i32, y: i32, size: f32, opacity: f32) {
        let longest = medal.w.max(medal.h) as f32;
        let size = size.min(longest);
        let w = (medal.w as f32 / longest * size).round().max(1.0) as i32;
        let h = (medal.h as f32 / longest * size).round().max(1.0) as i32;
        let (left, top) = (x - w / 2, y - h / 2);
        let sample_x = medal.w as f32 / w as f32;
        let sample_y = medal.h as f32 / h as f32;
        self.area((left, top, left + w, top + h), |px, py, pixel| {
            let fx = (((px - left) as f32 + 0.5) * sample_x - 0.5).clamp(0.0, (medal.w - 1) as f32);
            let fy = (((py - top) as f32 + 0.5) * sample_y - 0.5).clamp(0.0, (medal.h - 1) as f32);
            let (r, g, b, a) = medal.sample(fx, fy);
            let rgb = (alpha_byte(r) << 16) | (alpha_byte(g) << 8) | alpha_byte(b);
            over(pixel, rgb, opacity * a);
        });
    }
}

fn tint(from: u32, to: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let a = ((from >> shift) & 255) as f32;
        let b = ((to >> shift) & 255) as f32;
        (((a + (b - a) * amount).round()) as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

fn alpha_byte(value: f32) -> u32 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u32
}

fn premultiply(rgb: u32, alpha: u32) -> u32 {
    let red_blue = ((rgb & 0x00ff00ff) * alpha + 0x00800080) >> 8;
    let green = ((rgb & 0x0000ff00) * alpha + 0x00008000) >> 8;
    (alpha << 24) | (red_blue & 0x00ff00ff) | (green & 0x0000ff00)
}

fn over(pixel: &mut u32, rgb: u32, opacity: f32) {
    let alpha = alpha_byte(opacity);
    if alpha == 0 {
        return;
    }
    let dest_alpha = ((*pixel >> 24) * (255 - alpha) + 127) / 255;
    let dest = premultiply(*pixel & 0x00ffffff, 255 - alpha) & 0x00ffffff;
    *pixel = premultiply(rgb, alpha) + dest + (dest_alpha << 24);
}

#[cfg(test)]
mod tests {
    use super::{decode_png, premultiply, Reveal, Scene, MEDAL_PNG, REVEAL_MS};

    #[test]
    fn embedded_medal_decodes_with_transparency() {
        let medal = decode_png(MEDAL_PNG).expect("embedded medal should be an RGBA PNG");
        assert_eq!((medal.w, medal.h), (222, 238));
        assert!(medal.data.chunks_exact(4).any(|pixel| pixel[3] == 0));
        assert!(medal.data.chunks_exact(4).any(|pixel| pixel[3] == 255));
    }

    #[test]
    fn reveal_stages_disc_then_medal_then_text() {
        let disc = Reveal::at(400.0, false);
        assert!(disc.disc > 0.0 && disc.medal == 0.0);
        let badge = Reveal::at(1450.0, false);
        assert!(badge.beams > 0.0 && badge.medal == 1.0 && badge.heading == 0.0);
        let heading = Reveal::at(2050.0, false);
        assert!(heading.medal_rise > 0.0 && heading.heading > 0.0 && heading.name == 0.0);
        let reduced = Reveal::at(0.0, true);
        assert_eq!(reduced.detail, Reveal::at(REVEAL_MS, false).detail);
    }

    #[test]
    fn renders_a_monitor_wide_scrim_with_light_reaching_toward_the_edges() {
        let mut scene = unsafe { Scene::new(800, 450, 3, "MEDAL UNLOCKED") }.unwrap();
        scene.draw(REVEAL_MS, false);
        let pixels = scene.pixels();
        let corner = pixels[0];
        assert!((120..180).contains(&(corner >> 24)));
        assert!((pixels[225 * 800 + 30] >> 24) > (corner >> 24));
        assert!((pixels[225 * 800 + 400] >> 24) >= 250);
        assert_eq!(premultiply(0, 255), 0xff000000);
    }
}
