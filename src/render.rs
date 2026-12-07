use crate::fonts::FontLibrary;
use crate::model::{
    BlurSettings, ColorGradeSettings, FrameSettings, MaskBrushStroke, OuterRimMode, OverlayLayer,
    TextAlign, TextLayer, ThumbnailProject,
};
use image::{Rgba, RgbaImage};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f32::consts::PI;

/// Bounding box in normalized canvas coordinates [0..1] for direct canvas hit-testing.
#[derive(Debug, Clone, Copy)]
pub struct LayerBounds {
    pub id: u64,
    pub is_text: bool,
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

#[derive(Debug, Clone, PartialEq)]
struct BgCacheKey {
    w: u32,
    h: u32,
    bg_version: u64,
    blur: BlurSettings,
    grade: ColorGradeSettings,
    frame: FrameSettings,
    strokes: Vec<MaskBrushStroke>,
}

pub struct RenderEngine {
    bg_cache_key: Option<BgCacheKey>,
    bg_cache_img: Option<RgbaImage>,
    overlay_cache: HashMap<String, RgbaImage>,
}

impl RenderEngine {
    pub fn new() -> Self {
        Self {
            bg_cache_key: None,
            bg_cache_img: None,
            overlay_cache: HashMap::new(),
        }
    }

    pub fn invalidate_bg_cache(&mut self) {
        self.bg_cache_key = None;
        self.bg_cache_img = None;
    }

    pub fn preload_overlay(&mut self, path: &str) -> Result<(), String> {
        if !self.overlay_cache.contains_key(path) {
            let img = crate::pdn::load_overlay_image(std::path::Path::new(path))?;
            self.overlay_cache.insert(path.to_string(), img);
        }
        Ok(())
    }

    /// Render the full thumbnail at `(w, h)`.
    /// Uses cached Stage-1 background+blur+frame when `use_cache` is true (fast live preview).
    pub fn render(
        &mut self,
        project: &ThumbnailProject,
        source_bg: Option<&RgbaImage>,
        bg_version: u64,
        fonts: &mut FontLibrary,
        w: u32,
        h: u32,
        use_cache: bool,
    ) -> (RgbaImage, Vec<LayerBounds>) {
        let scale = h as f32 / 1080.0;

        // Stage 1: Background + Grade + Blurs + Sharp Mask + Inset Frame
        let mut canvas = if use_cache {
            let key = BgCacheKey {
                w,
                h,
                bg_version,
                blur: project.blur.clone(),
                grade: project.grade.clone(),
                frame: project.frame.clone(),
                strokes: project.sharp_strokes.clone(),
            };
            if self.bg_cache_key.as_ref() == Some(&key) {
                self.bg_cache_img.clone().unwrap()
            } else {
                let stage1 = build_stage1(project, source_bg, w, h, scale);
                self.bg_cache_key = Some(key);
                self.bg_cache_img = Some(stage1.clone());
                stage1
            }
        } else {
            build_stage1(project, source_bg, w, h, scale)
        };

        let mut bounds = Vec::new();

        // Preload any missing overlays
        for ov in &project.overlays {
            if ov.visible && !ov.path.is_empty() && !self.overlay_cache.contains_key(&ov.path) {
                if let Ok(img) = crate::pdn::load_overlay_image(std::path::Path::new(&ov.path)) {
                    self.overlay_cache.insert(ov.path.clone(), img);
                }
            }
        }

        // Stage 2A: Overlays behind text
        for ov in &project.overlays {
            if ov.visible && !ov.above_text {
                if let Some(src) = self.overlay_cache.get(&ov.path) {
                    if let Some(b) = composite_overlay(&mut canvas, src, ov, scale) {
                        bounds.push(b);
                    }
                }
            }
        }

        // Stage 2B: Text layers
        for text in &project.texts {
            if text.visible && !text.text.trim().is_empty() {
                if let Some(font) = fonts.load_font(&text.font_name) {
                    if let Some(b) = composite_text_layer(&mut canvas, text, &font, scale) {
                        bounds.push(b);
                    }
                }
            }
        }

        // Stage 2C: Overlays above text
        for ov in &project.overlays {
            if ov.visible && ov.above_text {
                if let Some(src) = self.overlay_cache.get(&ov.path) {
                    if let Some(b) = composite_overlay(&mut canvas, src, ov, scale) {
                        bounds.push(b);
                    }
                }
            }
        }

        (canvas, bounds)
    }
}

/// Generate a sleek dark synthetic background when no screenshot is loaded yet.
pub fn make_placeholder_bg(w: u32, h: u32) -> RgbaImage {
    let mut img = RgbaImage::new(w, h);
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;
    img.as_mut()
        .par_chunks_mut((w as usize) * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let ny = y as f32 / hf;
            for x in 0..w as usize {
                let nx = x as f32 / wf;
                let dx = nx - 0.5;
                let dy = ny - 0.48;
                let dist = (dx * dx * 1.4 + dy * dy).sqrt();
                let glow = (1.0 - dist * 1.35).clamp(0.0, 1.0).powf(2.0);
                // Subtle diagonal Minecraft-like grid blocks
                let gx = ((nx * 16.0).floor() as i32 + (ny * 9.0).floor() as i32) & 1;
                let checker = if gx == 0 { 6.0 } else { 0.0 };
                let r = (18.0 + nx * 24.0 + glow * 44.0 + checker).clamp(0.0, 255.0) as u8;
                let g = (22.0 + (1.0 - ny) * 28.0 + glow * 32.0 + checker).clamp(0.0, 255.0) as u8;
                let b = (42.0 + (1.0 - nx) * 46.0 + glow * 72.0 + checker).clamp(0.0, 255.0) as u8;
                let idx = x * 4;
                row[idx] = r;
                row[idx + 1] = g;
                row[idx + 2] = b;
                row[idx + 3] = 255;
            }
        });
    img
}

fn build_stage1(
    project: &ThumbnailProject,
    source_bg: Option<&RgbaImage>,
    w: u32,
    h: u32,
    scale: f32,
) -> RgbaImage {
    // 1. Fit base background (both un-darkened raw fit for the bright outer border rim,
    //    and color-graded fit for the inner canvas!)
    let ph_opt = if source_bg.is_none() {
        Some(make_placeholder_bg(w, h))
    } else {
        None
    };
    let src_ref = source_bg.unwrap_or_else(|| ph_opt.as_ref().unwrap());
    let sharp_base = fit_and_grade_bg(src_ref, w, h, &project.grade);

    // 2. Apply Paint.NET-style Zoom Blur, Radial (Spin) Blur, and Gaussian Blur across the WHOLE image!
    let mut blurred = sharp_base.clone();
    let samples = project.blur.quality_samples.clamp(8, 64);

    if project.blur.zoom_blur > 0.25 {
        blurred = apply_zoom_blur(
            &blurred,
            project.blur.zoom_blur,
            project.blur.center_x,
            project.blur.center_y,
            samples,
        );
    }

    if project.blur.radial_blur_deg > 0.05 {
        blurred = apply_radial_blur(
            &blurred,
            project.blur.radial_blur_deg,
            project.blur.center_x,
            project.blur.center_y,
            samples,
        );
    }

    if project.blur.gaussian_blur > 0.1 {
        let radius = (project.blur.gaussian_blur * scale).max(0.5);
        blurred = gaussian_blur_rgba(&blurred, radius);
    }

    // 3. Apply optional Center Focus Safe Zone + Hand-Painted Sharp Cutout Mask
    if project.blur.center_sharp_radius > 0.005 || !project.sharp_strokes.is_empty() {
        apply_sharp_mask(
            &mut blurred,
            &sharp_base,
            &project.blur,
            &project.sharp_strokes,
        );
    }

    // 4. Apply Signature Paint.NET Inset Border Frame (blurred + brightened outer border!)
    if project.frame.enabled {
        let rim_grade = ColorGradeSettings {
            bg_zoom: project.grade.bg_zoom,
            bg_pan_x: project.grade.bg_pan_x,
            bg_pan_y: project.grade.bg_pan_y,
            brightness: project.grade.brightness + project.frame.rim_brightness,
            contrast: project.frame.rim_contrast,
            saturation: project.grade.saturation,
            darken: 0.0,
            vignette_strength: 0.0,
            vignette_softness: 0.5,
        };
        let rim_base = fit_and_grade_bg(src_ref, w, h, &rim_grade);
        apply_inset_frame(&mut blurred, &rim_base, &project.frame, scale);
    }

    blurred
}

fn fit_and_grade_bg(
    src: &RgbaImage,
    dst_w: u32,
    dst_h: u32,
    grade: &ColorGradeSettings,
) -> RgbaImage {
    let sw = src.width().max(1) as f32;
    let sh = src.height().max(1) as f32;
    let dw = dst_w.max(1) as f32;
    let dh = dst_h.max(1) as f32;

    // Cover-fit aspect scaling + user zoom
    let cover = (dw / sw).max(dh / sh);
    let total_scale = cover * grade.bg_zoom.max(0.5);
    let inv_scale = 1.0 / total_scale;

    let src_cx = sw * 0.5 - grade.bg_pan_x * sw;
    let src_cy = sh * 0.5 - grade.bg_pan_y * sh;
    let dst_cx = dw * 0.5;
    let dst_cy = dh * 0.5;

    let src_buf = src.as_raw();
    let sw_i = src.width() as i32;
    let sh_i = src.height() as i32;

    let mut out = RgbaImage::new(dst_w, dst_h);
    let vig_str = grade.vignette_strength.clamp(0.0, 1.0);
    let vig_soft = grade.vignette_softness.clamp(0.15, 1.5);
    let dark_mul = (1.0 - grade.darken.clamp(0.0, 0.85)).max(0.05);

    out.as_mut()
        .par_chunks_mut((dst_w as usize) * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let sy = src_cy + (yf - dst_cy) * inv_scale;
            let ny = (yf / dh - 0.5) * 2.0;

            for x in 0..dst_w as usize {
                let xf = x as f32;
                let sx = src_cx + (xf - dst_cx) * inv_scale;
                let [mut r, mut g, mut b, _] = sample_bilinear_f32(src_buf, sw_i, sh_i, sx, sy);

                // Normalize 0..1
                r /= 255.0;
                g /= 255.0;
                b /= 255.0;

                // Brightness
                r += grade.brightness;
                g += grade.brightness;
                b += grade.brightness;

                // Contrast
                r = (r - 0.5) * grade.contrast + 0.5;
                g = (g - 0.5) * grade.contrast + 0.5;
                b = (b - 0.5) * grade.contrast + 0.5;

                // Saturation
                let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                r = luma + (r - luma) * grade.saturation;
                g = luma + (g - luma) * grade.saturation;
                b = luma + (b - luma) * grade.saturation;

                // Darken
                r *= dark_mul;
                g *= dark_mul;
                b *= dark_mul;

                // Vignette
                if vig_str > 0.001 {
                    let nx = (xf / dw - 0.5) * 2.0;
                    let dist = (nx * nx + ny * ny).sqrt() / 1.4142;
                    let v = smoothstep(1.0 - vig_soft, 1.05, dist) * vig_str;
                    let vm = 1.0 - v;
                    r *= vm;
                    g *= vm;
                    b *= vm;
                }

                let idx = x * 4;
                row[idx] = (r.clamp(0.0, 1.0) * 255.0) as u8;
                row[idx + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
                row[idx + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
                row[idx + 3] = 255;
            }
        });

    out
}

/// Paint.NET-style Zoom Blur (streaks radiating out from `(cx, cy)`).
fn apply_zoom_blur(
    src: &RgbaImage,
    amount: f32,
    center_x: f32,
    center_y: f32,
    samples: u32,
) -> RgbaImage {
    let w = src.width();
    let h = src.height();
    let wi = w as i32;
    let hi = h as i32;
    let cx = center_x * w as f32;
    let cy = center_y * h as f32;

    // Match Paint.NET's feel: amount 30 => ~15% max radial streak toward center
    let strength = (amount / 100.0).clamp(0.0, 1.0) * 0.42;
    let n = samples.max(6) as usize;
    let inv_n = 1.0 / n as f32;
    let src_buf = src.as_raw();

    let mut out = RgbaImage::new(w, h);
    out.as_mut()
        .par_chunks_mut((w as usize) * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let dy = yf - cy;
            for x in 0..w as usize {
                let xf = x as f32;
                let dx = xf - cx;
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;

                for i in 0..n {
                    let t = (i as f32) * inv_n * strength;
                    let sx = xf - dx * t;
                    let sy = yf - dy * t;
                    let [r, g, b, _] = sample_bilinear_f32(src_buf, wi, hi, sx, sy);
                    sr += r;
                    sg += g;
                    sb += b;
                }

                let idx = x * 4;
                row[idx] = (sr * inv_n).clamp(0.0, 255.0) as u8;
                row[idx + 1] = (sg * inv_n).clamp(0.0, 255.0) as u8;
                row[idx + 2] = (sb * inv_n).clamp(0.0, 255.0) as u8;
                row[idx + 3] = 255;
            }
        });
    out
}

/// Paint.NET-style Radial (Spin) Blur (curved rotational streaks around `(cx, cy)`).
fn apply_radial_blur(
    src: &RgbaImage,
    angle_deg: f32,
    center_x: f32,
    center_y: f32,
    samples: u32,
) -> RgbaImage {
    let w = src.width();
    let h = src.height();
    let wi = w as i32;
    let hi = h as i32;
    let cx = center_x * w as f32;
    let cy = center_y * h as f32;

    let total_rad = angle_deg.to_radians();
    let n = samples.max(6) as usize;
    let inv_n = 1.0 / n as f32;

    // Precompute sin/cos table for all sample angles
    let angles: Vec<(f32, f32)> = (0..n)
        .map(|i| {
            let frac = if n > 1 {
                (i as f32 / (n - 1) as f32) - 0.5
            } else {
                0.0
            };
            let a = frac * total_rad;
            (a.cos(), a.sin())
        })
        .collect();

    let src_buf = src.as_raw();
    let mut out = RgbaImage::new(w, h);
    out.as_mut()
        .par_chunks_mut((w as usize) * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let dy = y as f32 - cy;
            for x in 0..w as usize {
                let dx = x as f32 - cx;
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;

                for &(ca, sa) in &angles {
                    let sx = cx + dx * ca - dy * sa;
                    let sy = cy + dx * sa + dy * ca;
                    let [r, g, b, _] = sample_bilinear_f32(src_buf, wi, hi, sx, sy);
                    sr += r;
                    sg += g;
                    sb += b;
                }

                let idx = x * 4;
                row[idx] = (sr * inv_n).clamp(0.0, 255.0) as u8;
                row[idx + 1] = (sg * inv_n).clamp(0.0, 255.0) as u8;
                row[idx + 2] = (sb * inv_n).clamp(0.0, 255.0) as u8;
                row[idx + 3] = 255;
            }
        });
    out
}

fn apply_sharp_mask(
    blurred: &mut RgbaImage,
    sharp: &RgbaImage,
    blur: &BlurSettings,
    strokes: &[MaskBrushStroke],
) {
    let w = blurred.width();
    let h = blurred.height();
    let wf = w as f32;
    let hf = h as f32;
    let aspect = wf / hf;
    let sharp_raw = sharp.as_raw();

    blurred
        .as_mut()
        .par_chunks_mut((w as usize) * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let ny = y as f32 / hf;
            let row_off = y * (w as usize) * 4;
            for x in 0..w as usize {
                let nx = x as f32 / wf;
                let mut m = 0.0f32;

                if blur.center_sharp_radius > 0.005 {
                    let dx = (nx - blur.center_x) * aspect;
                    let dy = ny - blur.center_y;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let inner = blur.center_sharp_radius;
                    let outer = inner + blur.center_sharp_feather.max(0.02);
                    m = 1.0 - smoothstep(inner, outer, dist);
                }

                for st in strokes {
                    let dx = (nx - st.x) * aspect;
                    let dy = ny - st.y;
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist < st.radius {
                        let inner = st.radius * (1.0 - st.softness.clamp(0.05, 1.0));
                        let w_stroke = 1.0 - smoothstep(inner, st.radius, dist);
                        if st.sharp {
                            m = m.max(w_stroke);
                        } else {
                            m *= 1.0 - w_stroke;
                        }
                    }
                }

                if m > 0.001 {
                    let idx = x * 4;
                    let sidx = row_off + idx;
                    let inv = 1.0 - m;
                    row[idx] = (row[idx] as f32 * inv + sharp_raw[sidx] as f32 * m) as u8;
                    row[idx + 1] =
                        (row[idx + 1] as f32 * inv + sharp_raw[sidx + 1] as f32 * m) as u8;
                    row[idx + 2] =
                        (row[idx + 2] as f32 * inv + sharp_raw[sidx + 2] as f32 * m) as u8;
                }
            }
        });
}

/// Applies the exact Paint.NET thumbnail inset frame:
/// 1. Outer rim (sharp HUD screenshot / lightly blurred / solid color)
/// 2. Soft blurred dark rectangular border line right on the inner cutout edge!
fn apply_inset_frame(
    canvas: &mut RgbaImage,
    sharp_base: &RgbaImage,
    frame: &FrameSettings,
    scale: f32,
) {
    let w = canvas.width();
    let h = canvas.height();
    let mx = ((frame.margin_x * scale).round() as u32).min(w / 3);
    let my = ((frame.margin_y * scale).round() as u32).min(h / 3);
    if mx == 0 && my == 0 {
        return;
    }

    // Step 1: Outer Rim
    let rim_src = match frame.rim_mode {
        OuterRimMode::SharpScreenshot => Some(sharp_base.clone()),
        OuterRimMode::LightlyBlurred => {
            if frame.rim_blur > 0.1 {
                Some(gaussian_blur_rgba(sharp_base, (frame.rim_blur * scale).max(0.5)))
            } else {
                Some(sharp_base.clone())
            }
        }
        OuterRimMode::SolidColor => None,
    };

    let solid = frame.rim_solid_color;
    canvas
        .as_mut()
        .par_chunks_mut((w as usize) * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let y_u = y as u32;
            let in_y_rim = y_u < my || y_u >= h - my;
            for x in 0..w as usize {
                let x_u = x as u32;
                if in_y_rim || x_u < mx || x_u >= w - mx {
                    let idx = x * 4;
                    if let Some(ref src) = rim_src {
                        let p = src.get_pixel(x_u, y_u);
                        row[idx] = p[0];
                        row[idx + 1] = p[1];
                        row[idx + 2] = p[2];
                        row[idx + 3] = 255;
                    } else {
                        row[idx] = solid[0];
                        row[idx + 1] = solid[1];
                        row[idx + 2] = solid[2];
                        row[idx + 3] = 255;
                    }
                }
            }
        });

    // Step 2: Wide Black Inner Bloom bleeding inward from the frame edges!
    if frame.border_bloom_strength > 0.005 && frame.border_bloom_size > 1.0 {
        let bloom_px = (frame.border_bloom_size * scale).max(2.0);
        let strength = frame.border_bloom_strength.clamp(0.0, 1.0);
        let bc = frame.border_color;
        let mx_f = mx as f32;
        let my_f = my as f32;
        let rx_f = (w - mx) as f32;
        let by_f = (h - my) as f32;

        canvas
            .as_mut()
            .par_chunks_mut((w as usize) * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let yf = y as f32 + 0.5;
                if yf < my_f || yf > by_f {
                    return;
                }
                let dy = (yf - my_f).min(by_f - yf);
                for x in (mx as usize)..((w - mx) as usize) {
                    let xf = x as f32 + 0.5;
                    let dx = (xf - mx_f).min(rx_f - xf);
                    // Smooth rounded inner-box distance falloff (combines corners naturally!)
                    let fx = (1.0 - (dx / bloom_px).clamp(0.0, 1.0)).powf(2.1);
                    let fy = (1.0 - (dy / bloom_px).clamp(0.0, 1.0)).powf(2.1);
                    let falloff = (fx + fy - fx * fy).clamp(0.0, 1.0);
                    let a = (falloff * strength).clamp(0.0, 0.96);
                    if a > 0.002 {
                        let idx = x * 4;
                        let inv = 1.0 - a;
                        row[idx] = (row[idx] as f32 * inv + bc[0] as f32 * a) as u8;
                        row[idx + 1] = (row[idx + 1] as f32 * inv + bc[1] as f32 * a) as u8;
                        row[idx + 2] = (row[idx + 2] as f32 * inv + bc[2] as f32 * a) as u8;
                    }
                }
            });
    }

    // Step 3: Crisp blurred black rectangular frame line right on the cutout edge (matches L2/L3!)
    if frame.border_opacity > 0.005 && frame.border_thickness > 0.1 {
        let mut mask = vec![0.0f32; (w as usize) * (h as usize)];
        let half_t = (frame.border_thickness * scale * 0.5).max(0.75);
        let left = mx as f32;
        let right = (w - mx) as f32;
        let top = my as f32;
        let bottom = (h - my) as f32;

        mask.par_chunks_mut(w as usize)
            .enumerate()
            .for_each(|(y, row)| {
                let yf = y as f32 + 0.5;
                let on_h_edge = (yf - top).abs() <= half_t || (yf - bottom).abs() <= half_t;
                let within_y = yf >= top - half_t && yf <= bottom + half_t;
                if !within_y {
                    return;
                }
                for x in 0..w as usize {
                    let xf = x as f32 + 0.5;
                    if xf < left - half_t || xf > right + half_t {
                        continue;
                    }
                    let on_v_edge =
                        (xf - left).abs() <= half_t || (xf - right).abs() <= half_t;
                    if on_h_edge || on_v_edge {
                        row[x] = 1.0;
                    }
                }
            });

        let blur_r = frame.border_shadow_blur * scale;
        if blur_r > 0.4 {
            gaussian_blur_f32_channel(&mut mask, w as usize, h as usize, blur_r);
        }

        // Normalize peak so blurred border hits full target opacity cleanly
        let max_v = mask
            .par_iter()
            .cloned()
            .reduce(|| 0.0f32, f32::max)
            .max(0.001);
        let gain = (1.0 / max_v).min(3.0) * frame.border_opacity.clamp(0.0, 1.0);
        let bc = frame.border_color;

        canvas
            .as_mut()
            .par_chunks_mut((w as usize) * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let mrow = &mask[y * (w as usize)..(y + 1) * (w as usize)];
                for x in 0..w as usize {
                    let a = (mrow[x] * gain).clamp(0.0, 1.0);
                    if a > 0.002 {
                        let idx = x * 4;
                        let inv = 1.0 - a;
                        row[idx] = (row[idx] as f32 * inv + bc[0] as f32 * a) as u8;
                        row[idx + 1] = (row[idx + 1] as f32 * inv + bc[1] as f32 * a) as u8;
                        row[idx + 2] = (row[idx + 2] as f32 * inv + bc[2] as f32 * a) as u8;
                    }
                }
            });
    }
}

/// Renders an overlay image (e.g. ClickGUI / Logo / Cutout) with true 3D perspective tilt + shadow.
fn composite_overlay(
    canvas: &mut RgbaImage,
    src: &RgbaImage,
    ov: &OverlayLayer,
    scale: f32,
) -> Option<LayerBounds> {
    let cw = canvas.width() as f32;
    let ch = canvas.height() as f32;
    let sw = src.width().max(1) as f32;
    let sh = src.height().max(1) as f32;

    let target_h = ch * ov.scale.clamp(0.03, 3.0);
    let target_w = target_h * (sw / sh);
    let half_w = target_w * 0.5;
    let half_h = target_h * 0.5;
    let cx = ov.x * cw;
    let cy = ov.y * ch;

    // Project the 4 corners of the overlay quad with 3D yaw, pitch, and 2D roll!
    let yaw = ov.tilt_yaw_deg.to_radians();
    let pitch = ov.tilt_pitch_deg.to_radians();
    let roll = ov.rotation_deg.to_radians();
    let focal = (target_w.max(target_h) * 2.4).max(300.0);

    let (cyaw, syaw) = (yaw.cos(), yaw.sin());
    let (cpit, spit) = (pitch.cos(), pitch.sin());
    let (crol, srol) = (roll.cos(), roll.sin());

    let project = |lx: f32, ly: f32| -> (f32, f32) {
        // 1. Roll around Z
        let x1 = lx * crol - ly * srol;
        let y1 = lx * srol + ly * crol;
        let z1 = 0.0f32;
        // 2. Yaw around Y
        let x2 = x1 * cyaw + z1 * syaw;
        let y2 = y1;
        let z2 = -x1 * syaw + z1 * cyaw;
        // 3. Pitch around X
        let x3 = x2;
        let y3 = y2 * cpit - z2 * spit;
        let z3 = y2 * spit + z2 * cpit;
        // Perspective projection
        let p = focal / (focal + z3).max(40.0);
        (cx + x3 * p, cy + y3 * p)
    };

    let dst_quad = [
        project(-half_w, -half_h), // TL -> (0, 0)
        project(half_w, -half_h),  // TR -> (1, 0)
        project(half_w, half_h),   // BR -> (1, 1)
        project(-half_w, half_h),  // BL -> (0, 1)
    ];

    let min_xf = dst_quad.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let max_xf = dst_quad
        .iter()
        .map(|p| p.0)
        .fold(f32::NEG_INFINITY, f32::max);
    let min_yf = dst_quad.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let max_yf = dst_quad
        .iter()
        .map(|p| p.1)
        .fold(f32::NEG_INFINITY, f32::max);

    let pad = if ov.shadow_enabled {
        (ov.shadow_blur * scale * 2.5 + 16.0 * scale).ceil() as i32
    } else {
        4
    };

    let bx0 = ((min_xf.floor() as i32) - pad).max(0);
    let by0 = ((min_yf.floor() as i32) - pad).max(0);
    let bx1 = ((max_xf.ceil() as i32) + pad).min(canvas.width() as i32);
    let by1 = ((max_yf.ceil() as i32) + pad).min(canvas.height() as i32);
    if bx1 <= bx0 || by1 <= by0 {
        return None;
    }

    let bw = (bx1 - bx0) as usize;
    let bh = (by1 - by0) as usize;

    // Solve homography from dst screen quad -> unit square [0..1]^2
    let h_inv = quad_to_unit_homography(dst_quad)?;

    let src_raw = src.as_raw();
    let sw_i = src.width() as i32;
    let sh_i = src.height() as i32;

    let mut warped = vec![0u8; bw * bh * 4];
    warped
        .par_chunks_mut(bw * 4)
        .enumerate()
        .for_each(|(ly, row)| {
            let py = (by0 + ly as i32) as f32 + 0.5;
            for lx in 0..bw {
                let px = (bx0 + lx as i32) as f32 + 0.5;
                let denom = h_inv[6] * px + h_inv[7] * py + h_inv[8];
                if denom.abs() < 1e-6 {
                    continue;
                }
                let u = (h_inv[0] * px + h_inv[1] * py + h_inv[2]) / denom;
                let v = (h_inv[3] * px + h_inv[4] * py + h_inv[5]) / denom;
                if u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0 {
                    continue;
                }
                // Soft 1px edge antialiasing
                let edge_u = (u * target_w).min((1.0 - u) * target_w).clamp(0.0, 1.0);
                let edge_v = (v * target_h).min((1.0 - v) * target_h).clamp(0.0, 1.0);
                let edge_aa = edge_u.min(edge_v);

                let sx = u * (sw - 1.0);
                let sy = v * (sh - 1.0);
                let [r, g, b, a] = sample_bilinear_f32(src_raw, sw_i, sh_i, sx, sy);
                let idx = lx * 4;
                row[idx] = r.clamp(0.0, 255.0) as u8;
                row[idx + 1] = g.clamp(0.0, 255.0) as u8;
                row[idx + 2] = b.clamp(0.0, 255.0) as u8;
                row[idx + 3] = (a * edge_aa * ov.opacity.clamp(0.0, 1.0)).clamp(0.0, 255.0) as u8;
            }
        });

    // Optional soft drop shadow behind tilted overlay
    if ov.shadow_enabled && ov.shadow_opacity > 0.005 {
        let mut sh_alpha: Vec<f32> = warped
            .chunks_exact(4)
            .map(|px| px[3] as f32 / 255.0)
            .collect();
        let br = ov.shadow_blur * scale;
        if br > 0.4 {
            gaussian_blur_f32_channel(&mut sh_alpha, bw, bh, br);
        }
        let s_off_y = (8.0 * scale).round() as i32;
        for ly in 0..bh {
            let cy_i = by0 + ly as i32 + s_off_y;
            if cy_i < 0 || cy_i >= canvas.height() as i32 {
                continue;
            }
            for lx in 0..bw {
                let cx_i = bx0 + lx as i32;
                let a = (sh_alpha[ly * bw + lx] * ov.shadow_opacity).clamp(0.0, 1.0);
                if a > 0.002 {
                    let dst = canvas.get_pixel_mut(cx_i as u32, cy_i as u32);
                    let inv = 1.0 - a;
                    dst[0] = (dst[0] as f32 * inv) as u8;
                    dst[1] = (dst[1] as f32 * inv) as u8;
                    dst[2] = (dst[2] as f32 * inv) as u8;
                }
            }
        }
    }

    // Composite warped overlay onto canvas
    for ly in 0..bh {
        let cy_u = (by0 + ly as i32) as u32;
        for lx in 0..bw {
            let idx = (ly * bw + lx) * 4;
            let sa = warped[idx + 3];
            if sa == 0 {
                continue;
            }
            let a = sa as f32 / 255.0;
            let inv = 1.0 - a;
            let dst = canvas.get_pixel_mut((bx0 + lx as i32) as u32, cy_u);
            dst[0] = (dst[0] as f32 * inv + warped[idx] as f32 * a) as u8;
            dst[1] = (dst[1] as f32 * inv + warped[idx + 1] as f32 * a) as u8;
            dst[2] = (dst[2] as f32 * inv + warped[idx + 2] as f32 * a) as u8;
        }
    }

    Some(LayerBounds {
        id: ov.id,
        is_text: false,
        min_x: (min_xf / cw).clamp(0.0, 1.0),
        min_y: (min_yf / ch).clamp(0.0, 1.0),
        max_x: (max_xf / cw).clamp(0.0, 1.0),
        max_y: (max_yf / ch).clamp(0.0, 1.0),
    })
}

/// Renders a gradient text layer with optional outline, drop shadow, neon glow, and rotation!
fn composite_text_layer(
    canvas: &mut RgbaImage,
    layer: &TextLayer,
    font: &fontdue::Font,
    scale: f32,
) -> Option<LayerBounds> {
    let px_size = (layer.font_size * scale).max(6.0);
    let letter_sp = layer.letter_spacing * scale;

    struct PlacedGlyph {
        x: f32,
        y: f32,
        w: usize,
        h: usize,
        bitmap: Vec<u8>,
    }

    let lines: Vec<&str> = layer.text.split('\n').collect();
    let line_metrics = font.horizontal_line_metrics(px_size);
    let line_adv = line_metrics
        .map(|m| m.new_line_size)
        .unwrap_or(px_size * 1.15)
        * layer.line_height.max(0.6);

    // First pass: layout each line to measure widths & tight ink bounds
    let mut line_glyphs: Vec<(f32, Vec<PlacedGlyph>)> = Vec::with_capacity(lines.len());
    for (li, line) in lines.iter().enumerate() {
        let mut cursor_x = 0.0f32;
        let baseline_y = li as f32 * line_adv;
        let mut prev_ch: Option<char> = None;
        let mut glyphs = Vec::new();

        for ch in line.chars() {
            if let Some(p) = prev_ch {
                if let Some(k) = font.horizontal_kern(p, ch, px_size) {
                    cursor_x += k;
                }
            }
            let (metrics, bitmap) = font.rasterize(ch, px_size);
            if metrics.width > 0 && metrics.height > 0 {
                let gx = cursor_x + metrics.xmin as f32;
                let gy = baseline_y - (metrics.ymin as f32 + metrics.height as f32);
                glyphs.push(PlacedGlyph {
                    x: gx,
                    y: gy,
                    w: metrics.width,
                    h: metrics.height,
                    bitmap,
                });
            }
            cursor_x += metrics.advance_width + letter_sp;
            prev_ch = Some(ch);
        }
        // Remove trailing letter_spacing
        let line_w = (cursor_x - letter_sp).max(0.0);
        line_glyphs.push((line_w, glyphs));
    }

    let max_line_w = line_glyphs
        .iter()
        .map(|(w, _)| *w)
        .fold(0.0f32, f32::max);

    // Align lines horizontally & collect all glyphs
    let mut all_glyphs = Vec::new();
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for (line_w, glyphs) in line_glyphs {
        let shift_x = match layer.align {
            TextAlign::Left => 0.0,
            TextAlign::Center => (max_line_w - line_w) * 0.5,
            TextAlign::Right => max_line_w - line_w,
        };
        for mut g in glyphs {
            g.x += shift_x;
            min_x = min_x.min(g.x);
            min_y = min_y.min(g.y);
            max_x = max_x.max(g.x + g.w as f32);
            max_y = max_y.max(g.y + g.h as f32);
            all_glyphs.push(g);
        }
    }

    if all_glyphs.is_empty() || !min_x.is_finite() {
        return None;
    }

    let ink_w = (max_x - min_x).ceil().max(1.0) as usize;
    let ink_h = (max_y - min_y).ceil().max(1.0) as usize;

    let outline_r = if layer.outline_enabled {
        (layer.outline_width * scale).max(0.5)
    } else {
        0.0
    };
    let shadow_r = if layer.shadow_enabled {
        (layer.shadow_blur * scale).max(0.0)
    } else {
        0.0
    };
    let shadow_ox = if layer.shadow_enabled {
        layer.shadow_offset_x * scale
    } else {
        0.0
    };
    let shadow_oy = if layer.shadow_enabled {
        layer.shadow_offset_y * scale
    } else {
        0.0
    };
    let glow_r = if layer.glow_enabled {
        (layer.glow_radius * scale).max(1.0)
    } else {
        0.0
    };

    let pad = (outline_r.ceil()
        + (shadow_r * 2.5 + shadow_ox.abs().max(shadow_oy.abs()))
            .max(glow_r * 2.8)
        + 6.0)
        .ceil() as usize;

    let buf_w = ink_w + pad * 2;
    let buf_h = ink_h + pad * 2;

    // 1. Rasterize clean text alpha coverage into buf
    let mut text_alpha = vec![0.0f32; buf_w * buf_h];
    for g in &all_glyphs {
        let ox = (g.x - min_x).round() as i32 + pad as i32;
        let oy = (g.y - min_y).round() as i32 + pad as i32;
        for gy in 0..g.h {
            let dy = oy + gy as i32;
            if dy < 0 || dy >= buf_h as i32 {
                continue;
            }
            let row_off = (dy as usize) * buf_w;
            for gx in 0..g.w {
                let dx = ox + gx as i32;
                if dx < 0 || dx >= buf_w as i32 {
                    continue;
                }
                let cov = g.bitmap[gy * g.w + gx] as f32 / 255.0;
                let dst = &mut text_alpha[row_off + dx as usize];
                *dst = (*dst + cov).min(1.0);
            }
        }
    }

    // 2. Optional Outline / Stroke (round Euclidean dilation)
    let outline_alpha = if layer.outline_enabled && outline_r >= 0.5 {
        Some(dilate_circle(&text_alpha, buf_w, buf_h, outline_r))
    } else {
        None
    };

    // 3. Build gradient-colored text layer (premultiplied or straight RGBA in f32 [0..1])
    let angle = layer.fill.angle_deg.to_radians();
    let dir_x = angle.cos();
    let dir_y = angle.sin();

    // Project ink corners onto gradient direction so t spans [0..1] cleanly across the text!
    let corners = [
        (0.0f32, 0.0f32),
        (ink_w as f32, 0.0f32),
        (0.0f32, ink_h as f32),
        (ink_w as f32, ink_h as f32),
    ];
    let mut g_min = f32::INFINITY;
    let mut g_max = f32::NEG_INFINITY;
    for (cx, cy) in corners {
        let p = cx * dir_x + cy * dir_y;
        g_min = g_min.min(p);
        g_max = g_max.max(p);
    }
    let g_span = (g_max - g_min).max(1.0);

    // Output local RGBA buffer (valid premultiplied f32: rgb in [0..255*a], a in [0..1])
    let mut out_rgba = vec![0.0f32; buf_w * buf_h * 4];

    // 3A. Soft Colored Outer Glow FIRST (matches Paint.NET L3: blurred duplicate of gradient text!)
    if layer.glow_enabled && layer.glow_intensity > 0.005 {
        let mut gr = vec![0.0f32; buf_w * buf_h];
        let mut gg = vec![0.0f32; buf_w * buf_h];
        let mut gb = vec![0.0f32; buf_w * buf_h];
        let mut ga = vec![0.0f32; buf_w * buf_h];

        for y in 0..buf_h {
            let iy = y as f32 - pad as f32;
            for x in 0..buf_w {
                let i = y * buf_w + x;
                let a = text_alpha[i];
                if a <= 0.001 {
                    continue;
                }
                let rgb = if layer.glow_match_text {
                    let ix = x as f32 - pad as f32;
                    let t = ((ix * dir_x + iy * dir_y) - g_min) / g_span;
                    layer.fill.sample(t)
                } else {
                    layer.glow_color
                };
                gr[i] = rgb[0] as f32 * a;
                gg[i] = rgb[1] as f32 * a;
                gb[i] = rgb[2] as f32 * a;
                ga[i] = a;
            }
        }
        gaussian_blur_f32_channel(&mut gr, buf_w, buf_h, glow_r);
        gaussian_blur_f32_channel(&mut gg, buf_w, buf_h, glow_r);
        gaussian_blur_f32_channel(&mut gb, buf_w, buf_h, glow_r);
        gaussian_blur_f32_channel(&mut ga, buf_w, buf_h, glow_r);

        // Clean Paint.NET normal-alpha compositing (never overexposes RGB > 255*alpha!)
        let op = layer.glow_intensity.clamp(0.0, 1.5);
        for i in 0..(buf_w * buf_h) {
            let base_a = ga[i];
            if base_a <= 0.0005 {
                continue;
            }
            // Recover true unpremultiplied color of the blurred text so color stays pure & soft
            let sr = (gr[i] / base_a).clamp(0.0, 255.0);
            let sg = (gg[i] / base_a).clamp(0.0, 255.0);
            let sb = (gb[i] / base_a).clamp(0.0, 255.0);
            let a = (1.0 - (1.0 - base_a.clamp(0.0, 1.0)).powf(op)).clamp(0.0, 1.0);
            let idx = i * 4;
            out_rgba[idx] = sr * a;
            out_rgba[idx + 1] = sg * a;
            out_rgba[idx + 2] = sb * a;
            out_rgba[idx + 3] = a;
        }
    }

    // 3B. Crisp Subtle Drop Shadow OVER the outer glow (matches Paint.NET L4!)
    if layer.shadow_enabled && layer.shadow_opacity > 0.005 {
        let base_mask = outline_alpha.as_ref().unwrap_or(&text_alpha);
        let mut sh = shift_channel(base_mask, buf_w, buf_h, shadow_ox, shadow_oy);
        if shadow_r > 0.4 {
            gaussian_blur_f32_channel(&mut sh, buf_w, buf_h, shadow_r);
        }
        let sc = layer.shadow_color;
        let sop = layer.shadow_opacity.clamp(0.0, 1.0);
        for i in 0..(buf_w * buf_h) {
            let a = (sh[i] * sop).clamp(0.0, 1.0);
            if a > 0.001 {
                let idx = i * 4;
                let inv = 1.0 - a;
                out_rgba[idx] = sc[0] as f32 * a + out_rgba[idx] * inv;
                out_rgba[idx + 1] = sc[1] as f32 * a + out_rgba[idx + 1] * inv;
                out_rgba[idx + 2] = sc[2] as f32 * a + out_rgba[idx + 2] * inv;
                out_rgba[idx + 3] = (a + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
            }
        }
    }

    // 3C. Outline on top of shadow/glow
    if let Some(ref oa) = outline_alpha {
        let oc = layer.outline_color;
        for i in 0..(buf_w * buf_h) {
            let a = oa[i];
            if a > 0.001 {
                let idx = i * 4;
                let inv = 1.0 - a;
                out_rgba[idx] = oc[0] as f32 * a + out_rgba[idx] * inv;
                out_rgba[idx + 1] = oc[1] as f32 * a + out_rgba[idx + 1] * inv;
                out_rgba[idx + 2] = oc[2] as f32 * a + out_rgba[idx + 2] * inv;
                out_rgba[idx + 3] = (a + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
            }
        }
    }

    // 3D. Crisp Gradient Text Fill on top!
    for y in 0..buf_h {
        let iy = y as f32 - pad as f32;
        for x in 0..buf_w {
            let i = y * buf_w + x;
            let a = text_alpha[i];
            if a > 0.001 {
                let ix = x as f32 - pad as f32;
                let t = ((ix * dir_x + iy * dir_y) - g_min) / g_span;
                let rgb = layer.fill.sample(t);
                let idx = i * 4;
                let inv = 1.0 - a;
                out_rgba[idx] = rgb[0] as f32 * a + out_rgba[idx] * inv;
                out_rgba[idx + 1] = rgb[1] as f32 * a + out_rgba[idx + 1] * inv;
                out_rgba[idx + 2] = rgb[2] as f32 * a + out_rgba[idx + 2] * inv;
                out_rgba[idx + 3] = (a + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
            }
        }
    }

    // 4. Composite onto main canvas (with optional rotation around anchor!)
    let cw = canvas.width() as f32;
    let ch = canvas.height() as f32;
    let anchor_x = layer.x * cw;
    let anchor_y = layer.y * ch;
    let opacity = layer.opacity.clamp(0.0, 1.0);

    // Anchor point in local `out_rgba` coords:
    let local_ax = match layer.align {
        TextAlign::Left => pad as f32,
        TextAlign::Center => pad as f32 + ink_w as f32 * 0.5,
        TextAlign::Right => pad as f32 + ink_w as f32,
    };
    let local_ay = pad as f32 + ink_h as f32 * 0.5;

    if layer.rotation_deg.abs() < 0.05 {
        let start_x = (anchor_x - local_ax).round() as i32;
        let start_y = (anchor_y - local_ay).round() as i32;

        for ly in 0..buf_h {
            let cy = start_y + ly as i32;
            if cy < 0 || cy >= canvas.height() as i32 {
                continue;
            }
            for lx in 0..buf_w {
                let cx = start_x + lx as i32;
                if cx < 0 || cx >= canvas.width() as i32 {
                    continue;
                }
                let idx = (ly * buf_w + lx) * 4;
                let a = out_rgba[idx + 3] * opacity;
                if a <= 0.001 {
                    continue;
                }
                let inv = 1.0 - a;
                let dst = canvas.get_pixel_mut(cx as u32, cy as u32);
                dst[0] = (out_rgba[idx] * opacity + dst[0] as f32 * inv).clamp(0.0, 255.0) as u8;
                dst[1] =
                    (out_rgba[idx + 1] * opacity + dst[1] as f32 * inv).clamp(0.0, 255.0) as u8;
                dst[2] =
                    (out_rgba[idx + 2] * opacity + dst[2] as f32 * inv).clamp(0.0, 255.0) as u8;
            }
        }
    } else {
        let rad = layer.rotation_deg.to_radians();
        let (cr, sr) = (rad.cos(), rad.sin());
        let diag = ((buf_w as f32).hypot(buf_h as f32) * 0.5).ceil() as i32 + 2;
        let bx0 = ((anchor_x.floor() as i32) - diag).max(0);
        let by0 = ((anchor_y.floor() as i32) - diag).max(0);
        let bx1 = ((anchor_x.ceil() as i32) + diag).min(canvas.width() as i32);
        let by1 = ((anchor_y.ceil() as i32) + diag).min(canvas.height() as i32);

        for cy in by0..by1 {
            let dy = cy as f32 - anchor_y;
            for cx in bx0..bx1 {
                let dx = cx as f32 - anchor_x;
                let lx = dx * cr + dy * sr + local_ax;
                let ly = -dx * sr + dy * cr + local_ay;
                if lx < 0.0 || ly < 0.0 || lx >= (buf_w - 1) as f32 || ly >= (buf_h - 1) as f32 {
                    continue;
                }
                let [r, g, b, a0] = sample_bilinear_premul(&out_rgba, buf_w, buf_h, lx, ly);
                let a = a0 * opacity;
                if a <= 0.001 {
                    continue;
                }
                let inv = 1.0 - a;
                let dst = canvas.get_pixel_mut(cx as u32, cy as u32);
                dst[0] = (r * opacity + dst[0] as f32 * inv).clamp(0.0, 255.0) as u8;
                dst[1] = (g * opacity + dst[1] as f32 * inv).clamp(0.0, 255.0) as u8;
                dst[2] = (b * opacity + dst[2] as f32 * inv).clamp(0.0, 255.0) as u8;
            }
        }
    }

    let ink_left = anchor_x - (local_ax - pad as f32);
    let ink_top = anchor_y - ink_h as f32 * 0.5;
    Some(LayerBounds {
        id: layer.id,
        is_text: true,
        min_x: (ink_left / cw).clamp(0.0, 1.0),
        min_y: (ink_top / ch).clamp(0.0, 1.0),
        max_x: ((ink_left + ink_w as f32) / cw).clamp(0.0, 1.0),
        max_y: ((ink_top + ink_h as f32) / ch).clamp(0.0, 1.0),
    })
}

/// Fast circular morphological dilation for crisp rounded text strokes/outlines.
fn dilate_circle(src: &[f32], w: usize, h: usize, radius: f32) -> Vec<f32> {
    let ri = radius.ceil() as i32;
    let mut offsets = Vec::new();
    let r_sq = (radius + 0.5) * (radius + 0.5);
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            let d2 = (dx * dx + dy * dy) as f32;
            if d2 <= r_sq {
                let d = d2.sqrt();
                let weight = (radius + 0.5 - d).clamp(0.0, 1.0);
                offsets.push((dx, dy, weight));
            }
        }
    }

    let mut out = vec![0.0f32; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let yi = y as i32;
        for x in 0..w {
            let xi = x as i32;
            let mut best = 0.0f32;
            for &(dx, dy, wt) in &offsets {
                let sx = xi + dx;
                let sy = yi + dy;
                if sx >= 0 && sx < w as i32 && sy >= 0 && sy < h as i32 {
                    let v = src[(sy as usize) * w + (sx as usize)] * wt;
                    if v > best {
                        best = v;
                        if best >= 0.999 {
                            break;
                        }
                    }
                }
            }
            row[x] = best;
        }
    });
    out
}

fn shift_channel(src: &[f32], w: usize, h: usize, ox: f32, oy: f32) -> Vec<f32> {
    let ix = ox.round() as i32;
    let iy = oy.round() as i32;
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        let sy = y as i32 - iy;
        if sy < 0 || sy >= h as i32 {
            continue;
        }
        let srow = &src[(sy as usize) * w..(sy as usize + 1) * w];
        let drow = &mut out[y * w..(y + 1) * w];
        for x in 0..w {
            let sx = x as i32 - ix;
            if sx >= 0 && sx < w as i32 {
                drow[x] = srow[sx as usize];
            }
        }
    }
    out
}

/// Fast O(W*H) 3-pass separable box blur approximating a Gaussian with sigma = radius.
pub fn gaussian_blur_rgba(src: &RgbaImage, sigma: f32) -> RgbaImage {
    let w = src.width() as usize;
    let h = src.height() as usize;
    let n = w * h;
    let raw = src.as_raw();

    let mut r = vec![0.0f32; n];
    let mut g = vec![0.0f32; n];
    let mut b = vec![0.0f32; n];
    for i in 0..n {
        let idx = i * 4;
        r[i] = raw[idx] as f32;
        g[i] = raw[idx + 1] as f32;
        b[i] = raw[idx + 2] as f32;
    }

    // Blur R, G, B in parallel!
    let mut channels = [&mut r, &mut g, &mut b];
    channels.par_iter_mut().for_each(|ch| {
        gaussian_blur_f32_channel(ch, w, h, sigma);
    });

    let mut out = RgbaImage::new(src.width(), src.height());
    let dst = out.as_mut();
    for i in 0..n {
        let idx = i * 4;
        dst[idx] = r[i].clamp(0.0, 255.0) as u8;
        dst[idx + 1] = g[i].clamp(0.0, 255.0) as u8;
        dst[idx + 2] = b[i].clamp(0.0, 255.0) as u8;
        dst[idx + 3] = raw[idx + 3];
    }
    out
}

/// 3-pass sliding-window box blur on a single f32 channel (O(W*H) regardless of sigma).
fn gaussian_blur_f32_channel(buf: &mut [f32], w: usize, h: usize, sigma: f32) {
    if w == 0 || h == 0 || sigma < 0.3 {
        return;
    }
    let boxes = boxes_for_gauss(sigma, 3);
    let mut tmp = vec![0.0f32; w * h];
    for &b in &boxes {
        let r = ((b - 1) / 2) as usize;
        if r == 0 {
            continue;
        }
        box_blur_h(buf, &mut tmp, w, h, r);
        box_blur_v(&tmp, buf, w, h, r);
    }
}

fn boxes_for_gauss(sigma: f32, n: usize) -> Vec<u32> {
    let w_ideal = ((12.0 * sigma * sigma / n as f32) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as u32;
    if wl % 2 == 0 {
        wl = wl.saturating_sub(1);
    }
    wl = wl.max(1);
    let wu = wl + 2;
    let m_ideal = (12.0 * sigma * sigma
        - (n as f32) * (wl as f32) * (wl as f32)
        - 4.0 * (n as f32) * (wl as f32)
        - 3.0 * (n as f32))
        / (-4.0 * (wl as f32) - 4.0);
    let m = m_ideal.round().clamp(0.0, n as f32) as usize;
    (0..n).map(|i| if i < m { wl } else { wu }).collect()
}

fn box_blur_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let iarr = 1.0 / (r + r + 1) as f32;
    let wi = w as isize;
    let ri = r as isize;
    for y in 0..h {
        let srow = &src[y * w..(y + 1) * w];
        let drow = &mut dst[y * w..(y + 1) * w];
        let fv = srow[0];
        let mut val = (r as f32 + 1.0) * fv;
        for j in 1..=r {
            val += srow[j.min(w - 1)];
        }
        drow[0] = val * iarr;
        for x in 1..w {
            let add_idx = (x as isize + ri).clamp(0, wi - 1) as usize;
            let sub_idx = (x as isize - ri - 1).clamp(0, wi - 1) as usize;
            val += srow[add_idx] - srow[sub_idx];
            drow[x] = val * iarr;
        }
    }
}

fn box_blur_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let iarr = 1.0 / (r + r + 1) as f32;
    let hi = h as isize;
    let ri = r as isize;
    for x in 0..w {
        let fv = src[x];
        let mut val = (r as f32 + 1.0) * fv;
        for j in 1..=r {
            val += src[j.min(h - 1) * w + x];
        }
        dst[x] = val * iarr;
        for y in 1..h {
            let add_y = (y as isize + ri).clamp(0, hi - 1) as usize;
            let sub_y = (y as isize - ri - 1).clamp(0, hi - 1) as usize;
            val += src[add_y * w + x] - src[sub_y * w + x];
            dst[y * w + x] = val * iarr;
        }
    }
}

#[inline]
fn sample_bilinear_f32(buf: &[u8], w: i32, h: i32, x: f32, y: f32) -> [f32; 4] {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;

    let i00 = ((y0 * w + x0) as usize) * 4;
    let i10 = ((y0 * w + x1) as usize) * 4;
    let i01 = ((y1 * w + x0) as usize) * 4;
    let i11 = ((y1 * w + x1) as usize) * 4;

    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;

    [
        buf[i00] as f32 * w00
            + buf[i10] as f32 * w10
            + buf[i01] as f32 * w01
            + buf[i11] as f32 * w11,
        buf[i00 + 1] as f32 * w00
            + buf[i10 + 1] as f32 * w10
            + buf[i01 + 1] as f32 * w01
            + buf[i11 + 1] as f32 * w11,
        buf[i00 + 2] as f32 * w00
            + buf[i10 + 2] as f32 * w10
            + buf[i01 + 2] as f32 * w01
            + buf[i11 + 2] as f32 * w11,
        buf[i00 + 3] as f32 * w00
            + buf[i10 + 3] as f32 * w10
            + buf[i01 + 3] as f32 * w01
            + buf[i11 + 3] as f32 * w11,
    ]
}

#[inline]
fn sample_bilinear_premul(buf: &[f32], w: usize, h: usize, x: f32, y: f32) -> [f32; 4] {
    let x0 = (x.floor() as usize).min(w - 1);
    let y0 = (y.floor() as usize).min(h - 1);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let i00 = (y0 * w + x0) * 4;
    let i10 = (y0 * w + x1) * 4;
    let i01 = (y1 * w + x0) * 4;
    let i11 = (y1 * w + x1) * 4;
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    [
        buf[i00] * w00 + buf[i10] * w10 + buf[i01] * w01 + buf[i11] * w11,
        buf[i00 + 1] * w00 + buf[i10 + 1] * w10 + buf[i01 + 1] * w01 + buf[i11 + 1] * w11,
        buf[i00 + 2] * w00 + buf[i10 + 2] * w10 + buf[i01 + 2] * w01 + buf[i11 + 2] * w11,
        buf[i00 + 3] * w00 + buf[i10 + 3] * w10 + buf[i01 + 3] * w01 + buf[i11 + 3] * w11,
    ]
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Computes the 3x3 inverse homography mapping arbitrary screen quad `q[0..4]` -> unit square `(0,0),(1,0),(1,1),(0,1)`.
fn quad_to_unit_homography(q: [(f32, f32); 4]) -> Option<[f32; 9]> {
    let (x0, y0) = q[0];
    let (x1, y1) = q[1];
    let (x2, y2) = q[2];
    let (x3, y3) = q[3];

    // Forward homography: unit square -> quad
    let dx1 = x1 - x2;
    let dx2 = x3 - x2;
    let dx3 = x0 - x1 + x2 - x3;
    let dy1 = y1 - y2;
    let dy2 = y3 - y2;
    let dy3 = y0 - y1 + y2 - y3;

    let det = dx1 * dy2 - dx2 * dy1;
    if det.abs() < 1e-6 {
        return None;
    }
    let g = (dx3 * dy2 - dx2 * dy3) / det;
    let h = (dx1 * dy3 - dx3 * dy1) / det;
    let a = x1 - x0 + g * x1;
    let b = x3 - x0 + h * x3;
    let c = x0;
    let d = y1 - y0 + g * y1;
    let e = y3 - y0 + h * y3;
    let f = y0;

    // Adjugate (inverse up to scale) of [[a,b,c],[d,e,f],[g,h,1]]
    let inv = [
        e - f * h,
        c * h - b,
        b * f - c * e,
        f * g - d,
        a - c * g,
        c * d - a * f,
        d * h - e * g,
        b * g - a * h,
        a * e - b * d,
    ];
    let _ = PI;
    Some(inv)
}

/// Suppress unused import warning on Rgba
#[allow(dead_code)]
fn _keep_rgba(_: Rgba<u8>) {}
