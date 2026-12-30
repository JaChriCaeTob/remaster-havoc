//! Smooth, lightweight animated blurred background for the Main Menu.
//!
//! Combines three low-cost, zero-shader-compile visual layers using bilinearly
//! filtered `egui` textures so startup stays instant across Vulkan, DX12, and Metal:
//! 1. A pre-blurred, slow-drifting scenic crop of the embedded Fairy Council
//!    artwork (`assets/banner.png`, excluding its left-side title text).
//! 2. Large, velvety Gaussian aurora / light-bloom clouds drifting organically
//!    in Fairy Council hues (adapted cleanly for both Dark and Light themes).
//! 3. Multi-depth out-of-focus bokeh motes & glowing Fairy fireflies gently
//!    rising with soft parallax sway behind a readability-preserving scrim.

use std::f32::consts::TAU;
use std::time::Duration;

use egui::{Color32, ColorImage, Mesh, Pos2, Rect, Shape, TextureHandle, TextureOptions, Vec2};

use super::theme::UiPalette;

/// Dimensions of the downsampled scenic backdrop prior to separable Gaussian blur.
const BACKDROP_W: usize = 288;
const BACKDROP_H: usize = 162;

/// Horizontal crop start (fraction of `banner.png` width) so the embedded logo
/// on the left side of `banner.png` is excluded and only the scenic Fairy Council
/// grove, mushroom, glowing windows, crystal arch, and butterflies remain.
const SCENIC_CROP_X0: f32 = 0.34;

/// Size of the smooth radial Gaussian bokeh kernel texture (`128 × 128`).
const BOKEH_SIZE: usize = 128;

/// Animated blurry background renderer owned by [`super::Menu`].
#[derive(Default)]
pub struct AnimatedMenuBackground {
    backdrop_tex: Option<TextureHandle>,
    backdrop_attempted: bool,
    bokeh_tex: Option<TextureHandle>,
}

impl AnimatedMenuBackground {
    pub fn new() -> Self {
        Self::default()
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        if !self.backdrop_attempted {
            self.backdrop_attempted = true;
            if let Some(img) = build_blurred_scenic_backdrop() {
                self.backdrop_tex = Some(ctx.load_texture(
                    "menu_blurred_fairy_council_bg",
                    img,
                    TextureOptions::LINEAR,
                ));
            }
        }
        if self.bokeh_tex.is_none() {
            let img = build_gaussian_bokeh_image(BOKEH_SIZE);
            self.bokeh_tex = Some(ctx.load_texture(
                "menu_gaussian_bokeh_orb",
                img,
                TextureOptions::LINEAR,
            ));
        }
    }

    /// Paints the animated blurred Fairy Council background behind the Main Menu.
    ///
    /// Designed to stay subtle, calm, and visually pleasing while preserving strong
    /// text/card legibility in both Dark and Light themes.
    pub fn paint(&mut self, ui: &egui::Ui, screen: Rect, p: UiPalette, time: f32) {
        self.ensure_textures(ui.ctx());
        let painter = ui.painter();

        // 1. Base vertical atmospheric canvas matching the active Light / Dark palette.
        paint_vertical_gradient(painter, screen, p.bg, p.bg_deep);

        // 2. Softly Gaussian-blurred scenic Fairy Council backdrop with gentle breathing
        //    zoom and slow Lissajous drift.
        if let Some(tex) = &self.backdrop_tex {
            let uv = animated_cover_uv(
                screen.width() / screen.height().max(1.0),
                BACKDROP_W as f32 / BACKDROP_H as f32,
                time,
            );
            let tint = if p.dark {
                Color32::from_rgba_unmultiplied(228, 224, 255, 118)
            } else {
                Color32::from_rgba_unmultiplied(245, 240, 255, 58)
            };
            painter.image(tex.id(), screen, uv, tint);
        }

        // 3. Large velvety drifting aurora / light-bloom clouds using smooth Gaussian orbs.
        if let Some(bokeh) = &self.bokeh_tex {
            let full_uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let min_dim = screen.width().min(screen.height());
            let max_dim = screen.width().max(screen.height());

            // (base_x, base_y, drift_x, drift_y, speed_x, speed_y, phase, scale, dark_rgba, light_rgba)
            let clouds: [(f32, f32, f32, f32, f32, f32, f32, f32, [u8; 4], [u8; 4]); 5] = [
                // Warm Fairy Council golden sunlight drift (upper-right)
                (
                    0.78, 0.24, 0.08, 0.06, 0.13, 0.10, 0.4, 0.68,
                    [255, 198, 88, 46], [248, 186, 72, 48],
                ),
                // Ethereal crystal-arch cyan/aqua glow (right-center)
                (
                    0.66, 0.62, 0.09, 0.07, 0.11, 0.14, 1.9, 0.62,
                    [64, 206, 248, 42], [72, 198, 232, 44],
                ),
                // Deep twilight violet bloom (center-left)
                (
                    0.34, 0.48, 0.07, 0.08, 0.09, 0.12, 3.3, 0.72,
                    [146, 98, 255, 44], [176, 140, 248, 46],
                ),
                // Glade emerald-teal mist (lower-center)
                (
                    0.50, 0.84, 0.10, 0.05, 0.12, 0.08, 4.7, 0.58,
                    [45, 212, 178, 34], [74, 214, 176, 38],
                ),
                // Soft rose-lavender accent (upper-center)
                (
                    0.46, 0.16, 0.09, 0.05, 0.10, 0.13, 5.5, 0.54,
                    [210, 122, 248, 30], [234, 166, 238, 36],
                ),
            ];

            for (bx, by, dx, dy, sx, sy, phase, scale, dark_c, light_c) in clouds {
                let cx = screen.min.x + screen.width() * (bx + dx * (time * sx + phase).sin());
                let cy = screen.min.y + screen.height() * (by + dy * (time * sy + phase * 1.3).cos());
                let breathe = 1.0 + 0.07 * (time * (sx * 1.6) + phase).sin();
                let diameter = max_dim * scale * breathe;
                let rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(diameter, diameter * 0.78));
                let [r, g, b, a] = if p.dark { dark_c } else { light_c };
                let tint = Color32::from_rgba_unmultiplied(r, g, b, a);
                painter.image(bokeh.id(), rect, full_uv, tint);
            }

            // 4. Subtle readability scrim: keeps left navigation rail + outer edges
            //    calm and high-contrast while letting the blurred scene breathe across center-right.
            paint_readability_scrim(painter, screen, p);

            // 5. Multi-depth floating out-of-focus bokeh motes & glowing Fairy Council fireflies.
            const MOTES: usize = 22;
            for i in 0..MOTES {
                let fi = i as f32;
                // Quasi-random golden-ratio distribution across the viewport
                let seed_x = (fi * 0.618_034 + 0.13).fract();
                let seed_y = (fi * 0.381_966 + 0.27).fract();
                let seed_p = fi * 1.73 + 0.5;

                // Three depth planes: 0 = deep hazy bokeh, 1 = mid soft orb, 2 = foreground Fairy lum
                let plane = i % 3;
                let rise_speed = match plane {
                    0 => 0.008 + 0.004 * (fi * 0.29).sin().abs(),
                    1 => 0.015 + 0.007 * (fi * 0.43).cos().abs(),
                    _ => 0.024 + 0.009 * (fi * 0.61).sin().abs(),
                };
                let sway_amp = match plane {
                    0 => 0.018,
                    1 => 0.024,
                    _ => 0.030,
                };
                let sway_freq = 0.24 + (i % 5) as f32 * 0.09;

                // Continuous wrap-around upward drift with smooth edge fade at top & bottom
                let y_norm = 1.08 - (seed_y + time * rise_speed).rem_euclid(1.16);
                let x_norm = seed_x + sway_amp * (time * sway_freq + seed_p).sin();
                let edge_fade = (y_norm / 0.14).clamp(0.0, 1.0) * ((1.0 - y_norm) / 0.14).clamp(0.0, 1.0);
                if edge_fade <= 0.01 {
                    continue;
                }

                let twinkle = 0.62 + 0.38 * (time * (0.85 + (i % 4) as f32 * 0.35) + seed_p).sin();
                let pos = Pos2::new(
                    screen.min.x + screen.width() * x_norm,
                    screen.min.y + screen.height() * y_norm,
                );
                let base_size = match plane {
                    0 => min_dim * (0.065 + 0.045 * (fi * 0.71).sin().abs()),
                    1 => min_dim * (0.026 + 0.020 * (fi * 0.53).cos().abs()),
                    _ => min_dim * (0.012 + 0.010 * (fi * 0.83).sin().abs()),
                };

                // Alternate warm golden lum, Fairy cyan, and soft lilac tones
                let (rgb, base_alpha) = match (i % 4, p.dark, plane) {
                    (0, true, 0) => ([255, 206, 98], 0.11),
                    (0, true, 1) => ([255, 214, 108], 0.22),
                    (0, true, _) => ([255, 224, 130], 0.42),
                    (1, true, 0) => ([92, 220, 255], 0.11),
                    (1, true, 1) => ([106, 228, 255], 0.22),
                    (1, true, _) => ([140, 238, 255], 0.40),
                    (2, true, 0) => ([188, 146, 255], 0.10),
                    (2, true, 1) => ([202, 166, 255], 0.19),
                    (2, true, _) => ([226, 202, 255], 0.34),
                    (_, true, 0) => ([90, 232, 198], 0.09),
                    (_, true, 1) => ([110, 240, 206], 0.18),
                    (_, true, _) => ([158, 248, 220], 0.34),

                    (0, false, 0) => ([236, 166, 42], 0.14),
                    (0, false, 1) => ([232, 158, 36], 0.20),
                    (0, false, _) => ([224, 146, 28], 0.30),
                    (1, false, 0) => ([56, 174, 214], 0.13),
                    (1, false, 1) => ([44, 164, 208], 0.19),
                    (1, false, _) => ([38, 152, 198], 0.28),
                    (2, false, 0) => ([148, 108, 224], 0.12),
                    (2, false, 1) => ([136, 96, 216], 0.17),
                    (2, false, _) => ([124, 86, 204], 0.25),
                    (_, false, 0) => ([48, 182, 146], 0.11),
                    (_, false, 1) => ([40, 170, 136], 0.16),
                    (_, false, _) => ([36, 158, 126], 0.24),
                };

                let alpha = (base_alpha * edge_fade * twinkle * 255.0).round().clamp(0.0, 255.0) as u8;
                let orb_rect = Rect::from_center_size(pos, Vec2::splat(base_size));
                painter.image(
                    bokeh.id(),
                    orb_rect,
                    full_uv,
                    Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], alpha),
                );
                // Foreground Fairy fireflies get a subtle warm glowing inner pinpoint
                if plane == 2 {
                    let core_a = (alpha as f32 * 0.85).round().clamp(0.0, 255.0) as u8;
                    let core_col = if p.dark {
                        Color32::from_rgba_unmultiplied(255, 248, 232, core_a)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, core_a)
                    };
                    painter.image(
                        bokeh.id(),
                        Rect::from_center_size(pos, Vec2::splat(base_size * 0.36)),
                        full_uv,
                        core_col,
                    );
                }
            }
        }

        // Smooth 60 fps menu ambiance animation (only called while menu is visible)
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }
}

fn paint_vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(rect.left_top(), top);
    m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.right_bottom(), bottom);
    m.colored_vertex(rect.left_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(m));
}

fn paint_readability_scrim(painter: &egui::Painter, screen: Rect, p: UiPalette) {
    let base = p.bg_deep;
    let (left_a, mid_a, right_a) = if p.dark {
        (165u8, 84u8, 118u8)
    } else {
        (178u8, 126u8, 148u8)
    };
    let c_left = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), left_a);
    let c_mid = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), mid_a);
    let c_right = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), right_a);

    let split_x = screen.min.x + screen.width() * 0.34;
    let mut m = Mesh::default();
    // Left panel gradient (split_x is soft boundary between nav rail and content area)
    m.colored_vertex(screen.left_top(), c_left);
    m.colored_vertex(Pos2::new(split_x, screen.min.y), c_mid);
    m.colored_vertex(Pos2::new(split_x, screen.max.y), c_mid);
    m.colored_vertex(screen.left_bottom(), c_left);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    // Right subtle edge vignette
    m.colored_vertex(Pos2::new(split_x, screen.min.y), c_mid);
    m.colored_vertex(screen.right_top(), c_right);
    m.colored_vertex(screen.right_bottom(), c_right);
    m.colored_vertex(Pos2::new(split_x, screen.max.y), c_mid);
    m.add_triangle(4, 5, 6);
    m.add_triangle(4, 6, 7);
    painter.add(Shape::mesh(m));

    // Gentle bottom footer bar backing gradient so footer credits stay crisp
    let footer_h = 74.0f32.min(screen.height() * 0.14);
    let footer_rect = Rect::from_min_max(
        Pos2::new(screen.min.x, screen.max.y - footer_h),
        screen.max,
    );
    let f_top = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 0);
    let f_bot = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), if p.dark { 175 } else { 185 });
    paint_vertical_gradient(painter, footer_rect, f_top, f_bot);
}

/// Computes an aspect-preserving cover UV rectangle with gentle breathing zoom
/// and smooth figure-8 drift, guaranteed to remain strictly inside `[0.0, 1.0]`.
pub(crate) fn animated_cover_uv(viewport_aspect: f32, image_aspect: f32, time: f32) -> Rect {
    let vp = viewport_aspect.max(0.2);
    let img = image_aspect.max(0.2);
    let (base_u, base_v) = if vp > img {
        (1.0, (img / vp).clamp(0.2, 1.0))
    } else {
        ((vp / img).clamp(0.2, 1.0), 1.0)
    };

    // Subtle slow breathing zoom (1.14x .. 1.20x) creates clean room for pan drift
    let zoom = 1.17 + 0.03 * (time * 0.14).sin();
    let span_u = (base_u / zoom).clamp(0.1, 1.0);
    let span_v = (base_v / zoom).clamp(0.1, 1.0);

    let max_off_u = ((1.0 - span_u) * 0.5).max(0.0);
    let max_off_v = ((1.0 - span_v) * 0.5).max(0.0);
    let off_u = max_off_u * 0.72 * (time * 0.11).sin();
    let off_v = max_off_v * 0.72 * (time * 0.085 + TAU * 0.15).cos();

    let u0 = (0.5 - span_u * 0.5 + off_u).clamp(0.0, 1.0 - span_u);
    let v0 = (0.5 - span_v * 0.5 + off_v).clamp(0.0, 1.0 - span_v);
    Rect::from_min_max(Pos2::new(u0, v0), Pos2::new(u0 + span_u, v0 + span_v))
}

/// Decodes the embedded Fairy Council banner, crops its scenic right portion,
/// area-downsamples to `BACKDROP_W × BACKDROP_H`, and applies a 2-pass separable
/// blur for a silky out-of-focus depth-of-field look.
fn build_blurred_scenic_backdrop() -> Option<ColorImage> {
    const BANNER_PNG: &[u8] = include_bytes!("../../assets/banner.png");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(BANNER_PNG));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let src_w = info.width as usize;
    let src_h = info.height as usize;
    if src_w == 0 || src_h == 0 {
        return None;
    }

    let stride = match info.color_type {
        png::ColorType::Rgba => 4usize,
        png::ColorType::Rgb => 3usize,
        _ => return None,
    };
    let raw = &buf[..info.buffer_size()];

    // Area-average downsample from the scenic right crop (`SCENIC_CROP_X0..1.0`)
    let crop_x0 = ((src_w as f32) * SCENIC_CROP_X0) as usize;
    let crop_w = (src_w - crop_x0).max(1);
    let mut img = vec![[0.0f32; 3]; BACKDROP_W * BACKDROP_H];

    for y in 0..BACKDROP_H {
        let sy0 = y * src_h / BACKDROP_H;
        let sy1 = ((y + 1) * src_h / BACKDROP_H).max(sy0 + 1).min(src_h);
        for x in 0..BACKDROP_W {
            let sx0 = crop_x0 + x * crop_w / BACKDROP_W;
            let sx1 = (crop_x0 + (x + 1) * crop_w / BACKDROP_W)
                .max(sx0 + 1)
                .min(src_w);
            let mut acc = [0.0f32; 3];
            let mut count = 0.0f32;
            for sy in sy0..sy1 {
                let row_off = sy * src_w * stride;
                for sx in sx0..sx1 {
                    let p = row_off + sx * stride;
                    acc[0] += raw[p] as f32;
                    acc[1] += raw[p + 1] as f32;
                    acc[2] += raw[p + 2] as f32;
                    count += 1.0;
                }
            }
            let inv = 1.0 / count.max(1.0);
            img[y * BACKDROP_W + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
        }
    }

    // Two separable box-blur passes (radius 10 + radius 9) approximate a wide,
    // silky true Gaussian blur with zero ringing and take < 10 ms in release.
    let mut scratch = vec![[0.0f32; 3]; BACKDROP_W * BACKDROP_H];
    for radius in [10usize, 9usize] {
        blur_horizontal(&img, &mut scratch, BACKDROP_W, BACKDROP_H, radius);
        blur_vertical(&scratch, &mut img, BACKDROP_W, BACKDROP_H, radius);
    }

    let mut rgba = Vec::with_capacity(BACKDROP_W * BACKDROP_H * 4);
    for px in &img {
        rgba.push(px[0].round().clamp(0.0, 255.0) as u8);
        rgba.push(px[1].round().clamp(0.0, 255.0) as u8);
        rgba.push(px[2].round().clamp(0.0, 255.0) as u8);
        rgba.push(255);
    }
    Some(ColorImage::from_rgba_unmultiplied([BACKDROP_W, BACKDROP_H], &rgba))
}

fn blur_horizontal(src: &[[f32; 3]], dst: &mut [[f32; 3]], w: usize, h: usize, radius: usize) {
    let win = (radius * 2 + 1) as f32;
    let inv = 1.0 / win;
    for y in 0..h {
        let row = y * w;
        let mut acc = [0.0f32; 3];
        for dx in -(radius as isize)..=(radius as isize) {
            let sx = dx.clamp(0, (w - 1) as isize) as usize;
            let c = src[row + sx];
            acc[0] += c[0];
            acc[1] += c[1];
            acc[2] += c[2];
        }
        for x in 0..w {
            dst[row + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            let sub_x = (x as isize - radius as isize).clamp(0, (w - 1) as isize) as usize;
            let add_x = (x as isize + radius as isize + 1).clamp(0, (w - 1) as isize) as usize;
            let cs = src[row + sub_x];
            let ca = src[row + add_x];
            acc[0] += ca[0] - cs[0];
            acc[1] += ca[1] - cs[1];
            acc[2] += ca[2] - cs[2];
        }
    }
}

fn blur_vertical(src: &[[f32; 3]], dst: &mut [[f32; 3]], w: usize, h: usize, radius: usize) {
    let win = (radius * 2 + 1) as f32;
    let inv = 1.0 / win;
    for x in 0..w {
        let mut acc = [0.0f32; 3];
        for dy in -(radius as isize)..=(radius as isize) {
            let sy = dy.clamp(0, (h - 1) as isize) as usize;
            let c = src[sy * w + x];
            acc[0] += c[0];
            acc[1] += c[1];
            acc[2] += c[2];
        }
        for y in 0..h {
            dst[y * w + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            let sub_y = (y as isize - radius as isize).clamp(0, (h - 1) as isize) as usize;
            let add_y = (y as isize + radius as isize + 1).clamp(0, (h - 1) as isize) as usize;
            let cs = src[sub_y * w + x];
            let ca = src[add_y * w + x];
            acc[0] += ca[0] - cs[0];
            acc[1] += ca[1] - cs[1];
            acc[2] += ca[2] - cs[2];
        }
    }
}

/// Builds a smooth white radial Gaussian bokeh sprite (`size × size`) whose
/// alpha falls off cleanly to exact `0` at the outer boundary (zero quad seams).
pub(crate) fn build_gaussian_bokeh_image(size: usize) -> ColorImage {
    let mut rgba = Vec::with_capacity(size * size * 4);
    let half = (size as f32 - 1.0) * 0.5;
    for y in 0..size {
        let ny = (y as f32 - half) / half.max(1.0);
        for x in 0..size {
            let nx = (x as f32 - half) / half.max(1.0);
            let r2 = nx * nx + ny * ny;
            let alpha = if r2 >= 1.0 {
                0.0
            } else {
                // Smooth radial Gaussian multiplied by a soft edge window so alpha hits 0 at r = 1
                let edge = 1.0 - r2;
                ((-r2 * 3.8).exp() * edge * edge).clamp(0.0, 1.0)
            };
            rgba.push(255);
            rgba.push(255);
            rgba.push(255);
            rgba.push((alpha * 255.0).round() as u8);
        }
    }
    ColorImage::from_rgba_unmultiplied([size, size], &rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blurred_scenic_backdrop_decodes_and_smooths_cleanly() {
        let img = build_blurred_scenic_backdrop().expect("embedded banner.png should decode & blur");
        assert_eq!(img.resolution(), [BACKDROP_W, BACKDROP_H]);
        // Verify non-uniform, richly colored scenic pixels (not blank black/white)
        let mut luma_min = 255.0f32;
        let mut luma_max = 0.0f32;
        for c in img.pixels() {
            let l = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
            luma_min = luma_min.min(l);
            luma_max = luma_max.max(l);
            assert_eq!(c.a(), 255);
        }
        assert!(luma_max - luma_min > 30.0, "blurred backdrop should preserve scenic tonal variety");
    }

    #[test]
    fn gaussian_bokeh_kernel_peaks_at_center_and_vanishes_at_border() {
        let img = build_gaussian_bokeh_image(64);
        assert_eq!(img.resolution(), [64, 64]);
        let px = img.pixels();
        let center = px[32 * 64 + 32];
        let corner = px[0];
        let edge_mid = px[32];
        assert!(center.a() >= 245, "bokeh center should be bright, got {}", center.a());
        assert_eq!(corner.a(), 0, "bokeh corner must be fully transparent");
        assert_eq!(edge_mid.a(), 0, "bokeh edge must taper cleanly to 0");
    }

    #[test]
    fn animated_cover_uv_stays_strictly_inside_unit_square() {
        for aspect in [0.75, 1.33, 1.77, 2.39, 3.55] {
            for step in 0..40 {
                let t = step as f32 * 1.7;
                let uv = animated_cover_uv(aspect, 16.0 / 9.0, t);
                assert!(uv.min.x >= -1e-5 && uv.min.y >= -1e-5, "uv.min out of bounds: {uv:?}");
                assert!(uv.max.x <= 1.0 + 1e-5 && uv.max.y <= 1.0 + 1e-5, "uv.max out of bounds: {uv:?}");
                assert!(uv.width() > 0.1 && uv.height() > 0.1);
            }
        }
    }
}
