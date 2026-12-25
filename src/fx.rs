use crate::model::{
    lerp_rgb, LightingSettings, OverlayLayer, ParticleKind, ParticleSettings, PostFxSettings,
    StickerKind, StickerLayer,
};
use crate::render::{blend_straight, dilate_circle, gaussian_blur_f32_channel};
use image::RgbaImage;
use rayon::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

// =============================================================================
// Small Math & Deterministic PRNG Helpers
// =============================================================================

#[inline(always)]
fn sanitize_f32(v: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback
    }
}

#[inline(always)]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline(always)]
fn hash_u32(mut v: u32) -> u32 {
    v ^= v >> 16;
    v = v.wrapping_mul(0x7FEB_352D);
    v ^= v >> 15;
    v = v.wrapping_mul(0x846C_A68B);
    v ^= v >> 16;
    v
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u32, salt: u64) -> Self {
        let mut s = (seed as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(salt ^ 0xBF58_476D_1CE4_E5B9);
        if s == 0 {
            s = 0xDEAD_BEEF_CAFE_BABE;
        }
        Self(s)
    }

    #[inline(always)]
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline(always)]
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) * (1.0 / 16_777_216.0)
    }

    #[inline(always)]
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

#[inline(always)]
fn sample_channel_bilinear_u8(raw: &[u8], w: usize, h: usize, x: f32, y: f32, ch: usize) -> f32 {
    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;
    let x = x.clamp(0.0, max_x);
    let y = y.clamp(0.0, max_y);
    let x0 = x as usize;
    let y0 = y as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let fx1 = 1.0 - fx;
    let fy1 = 1.0 - fy;

    let row0 = y0 * w;
    let row1 = y1 * w;
    let v00 = raw[(row0 + x0) * 4 + ch] as f32;
    let v10 = raw[(row0 + x1) * 4 + ch] as f32;
    let v01 = raw[(row1 + x0) * 4 + ch] as f32;
    let v11 = raw[(row1 + x1) * 4 + ch] as f32;

    (v00 * fx1 + v10 * fx) * fy1 + (v01 * fx1 + v11 * fx) * fy
}

#[inline(always)]
fn sample_plane_bilinear_f32(buf: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;
    let x = x.clamp(0.0, max_x);
    let y = y.clamp(0.0, max_y);
    let x0 = x as usize;
    let y0 = y as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let fx1 = 1.0 - fx;
    let fy1 = 1.0 - fy;

    let row0 = y0 * w;
    let row1 = y1 * w;
    let v00 = buf[row0 + x0];
    let v10 = buf[row0 + x1];
    let v01 = buf[row1 + x0];
    let v11 = buf[row1 + x1];

    (v00 * fx1 + v10 * fx) * fy1 + (v01 * fx1 + v11 * fx) * fy
}

fn shift_channel_f32(src: &[f32], w: usize, h: usize, ox: f32, oy: f32) -> Vec<f32> {
    let ix = ox.round() as i32;
    let iy = oy.round() as i32;
    let mut out = vec![0.0f32; w * h];
    let wi = w as i32;
    let hi = h as i32;
    for y in 0..h {
        let sy = y as i32 - iy;
        if sy < 0 || sy >= hi {
            continue;
        }
        let srow = &src[(sy as usize) * w..(sy as usize + 1) * w];
        let drow = &mut out[y * w..(y + 1) * w];
        for (x, cell) in drow.iter_mut().enumerate() {
            let sx = x as i32 - ix;
            if sx >= 0 && sx < wi {
                *cell = srow[sx as usize];
            }
        }
    }
    out
}

// =============================================================================
// 1. Cinema-Grade Volumetric Sunbeams & Dual-Color VS Edge Lighting
// =============================================================================

pub fn apply_lighting(canvas: &mut RgbaImage, lighting: &LightingSettings) {
    if !lighting.is_active() || canvas.width() == 0 || canvas.height() == 0 {
        return;
    }

    let w = canvas.width() as usize;
    let h = canvas.height() as usize;
    let wf = w as f32;
    let hf = h as f32;
    let inv_w = 1.0 / wf;
    let inv_h = 1.0 / hf;

    let do_rays = lighting.rays_enabled && lighting.rays_strength > 0.005;
    let rays_str = sanitize_f32(lighting.rays_strength, 0.0, 0.0, 2.0);
    let ox = sanitize_f32(lighting.rays_x, 0.48, -1.0, 2.0) * wf;
    let oy = sanitize_f32(lighting.rays_y, 0.12, -1.0, 2.0) * hf;
    let ray_n = (lighting.rays_count.clamp(2, 36)) as f32;
    let ray_spread = sanitize_f32(lighting.rays_spread, 0.75, 0.15, 2.5);
    let inv_spread_dist = 1.0 / (ray_spread * 1.15);
    let inv_halo_core = 1.0 / (0.048 * ray_spread + 0.016);
    let inv_halo_wide = 1.0 / (0.40 * ray_spread + 0.12);
    let rc_r = lighting.rays_color[0] as f32 / 255.0;
    let rc_g = lighting.rays_color[1] as f32 / 255.0;
    let rc_b = lighting.rays_color[2] as f32 / 255.0;

    // Precompute smooth multi-harmonic angular beam LUT (0..TAU) for razor-fast 1080p/4K lighting
    const LUT_N: usize = 1024;
    let mut ray_lut = [0.0f32; LUT_N + 1];
    if do_rays {
        for (i, slot) in ray_lut.iter_mut().enumerate().take(LUT_N) {
            let angle = (i as f32 / LUT_N as f32) * TAU - PI;
            let b1 = (angle * ray_n + 0.35).cos() * 0.5 + 0.5;
            let b2 = (angle * (ray_n * 1.618_034) - 1.17).cos() * 0.5 + 0.5;
            let b3 = (angle * (ray_n * 0.5) + 0.82).cos() * 0.5 + 0.5;
            let b4 = (angle * (ray_n * 2.5) + 2.05).cos() * 0.5 + 0.5;
            let raw_beam = (b1 * b1 * 0.50 + b2 * b2 * 0.25 + b3 * 0.15 + b4 * b4 * 0.10)
                .clamp(0.0, 1.0);
            *slot = raw_beam.powf(1.42);
        }
        ray_lut[LUT_N] = ray_lut[0];
    }

    let do_edge = lighting.edge_glow_enabled && lighting.edge_glow_strength > 0.005;
    let edge_str = sanitize_f32(lighting.edge_glow_strength, 0.0, 0.0, 2.0);
    let el_r = lighting.edge_left_color[0] as f32 / 255.0;
    let el_g = lighting.edge_left_color[1] as f32 / 255.0;
    let el_b = lighting.edge_left_color[2] as f32 / 255.0;
    let er_r = lighting.edge_right_color[0] as f32 / 255.0;
    let er_g = lighting.edge_right_color[1] as f32 / 255.0;
    let er_b = lighting.edge_right_color[2] as f32 / 255.0;
    let lut_scale = LUT_N as f32 / TAU;

    canvas
        .as_mut()
        .par_chunks_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let py = y as f32 + 0.5;
            let ny = py * inv_h;
            let dy_n = (py - oy) * inv_h;
            let v_weight = 0.65 + 0.35 * smoothstep(0.0, 0.85, ny);
            let corner_y = ((1.0 - ny) / 0.74).powi(2);

            for x in 0..w {
                let px = x as f32 + 0.5;
                let idx = x * 4;
                let mut r = row[idx] as f32 * (1.0 / 255.0);
                let mut g = row[idx + 1] as f32 * (1.0 / 255.0);
                let mut b = row[idx + 2] as f32 * (1.0 / 255.0);

                // Volumetric God Rays + Warm Sunbloom Halo
                if do_rays {
                    let dx_n = (px - ox) * inv_h;
                    let dist2 = dx_n * dx_n + dy_n * dy_n;
                    let dist = dist2.sqrt();
                    let angle = dy_n.atan2(dx_n);

                    // Linear-interpolated lookup from multi-harmonic angular beam LUT
                    let lut_f = ((angle + PI) * lut_scale).clamp(0.0, (LUT_N - 1) as f32);
                    let li = lut_f as usize;
                    let lf = lut_f - li as f32;
                    let shaft = ray_lut[li] * (1.0 - lf) + ray_lut[li + 1] * lf;

                    let dist_falloff = (-dist * inv_spread_dist).exp();
                    let shaft_mask = smoothstep(0.025, 0.18, dist);
                    let sun_core = (-dist2 * inv_halo_core).exp();
                    let sun_wide = (-dist * inv_halo_wide).exp();
                    let sun_halo = sun_core * 0.85 + sun_wide * 0.30;

                    let ray_amt = (shaft * shaft_mask * dist_falloff * 1.08
                        + dist_falloff * 0.17
                        + sun_halo * 0.62)
                        * rays_str;

                    if ray_amt > 0.0005 {
                        // Slightly hotter white-gold tint right at the sun origin
                        let core_white = sun_core * 0.32;
                        let cr = rc_r + (1.0 - rc_r) * core_white;
                        let cg = rc_g + (1.0 - rc_g) * core_white;
                        let cb = rc_b + (1.0 - rc_b) * core_white;

                        r = (r + cr * ray_amt * (1.0 - r * 0.45)).clamp(0.0, 1.0);
                        g = (g + cg * ray_amt * (1.0 - g * 0.45)).clamp(0.0, 1.0);
                        b = (b + cb * ray_amt * (1.0 - b * 0.45)).clamp(0.0, 1.0);
                    }
                }

                // Dual-Color VS / Studio Rim Edge Lighting
                if do_edge {
                    let nx = px * inv_w;

                    // Left side & lower-left corner wash (~44% reach)
                    if nx < 0.50 {
                        let tl = (1.0 - nx * (1.0 / 0.44)).clamp(0.0, 1.0);
                        let sl = tl * tl * (3.0 - 2.0 * tl);
                        let edge_l = sl * (0.28 + 0.72 * sl);
                        let dl = ((nx * (1.0 / 0.48)).powi(2) + corner_y).sqrt();
                        let cl = (1.0 - dl).clamp(0.0, 1.0);
                        let wl = ((edge_l * v_weight * 0.80 + cl * cl * 0.50).min(1.15) * edge_str)
                            .clamp(0.0, 1.25);
                        if wl > 0.0005 {
                            r = (r + el_r * wl * (1.0 - r * 0.66)).clamp(0.0, 1.0);
                            g = (g + el_g * wl * (1.0 - g * 0.66)).clamp(0.0, 1.0);
                            b = (b + el_b * wl * (1.0 - b * 0.66)).clamp(0.0, 1.0);
                        }
                    }

                    // Right side & lower-right corner wash (~44% reach)
                    if nx > 0.50 {
                        let rx = 1.0 - nx;
                        let tr = (1.0 - rx * (1.0 / 0.44)).clamp(0.0, 1.0);
                        let sr = tr * tr * (3.0 - 2.0 * tr);
                        let edge_r = sr * (0.28 + 0.72 * sr);
                        let dr = ((rx * (1.0 / 0.48)).powi(2) + corner_y).sqrt();
                        let cr = (1.0 - dr).clamp(0.0, 1.0);
                        let wr = ((edge_r * v_weight * 0.80 + cr * cr * 0.50).min(1.15) * edge_str)
                            .clamp(0.0, 1.25);
                        if wr > 0.0005 {
                            r = (r + er_r * wr * (1.0 - r * 0.66)).clamp(0.0, 1.0);
                            g = (g + er_g * wr * (1.0 - g * 0.66)).clamp(0.0, 1.0);
                            b = (b + er_b * wr * (1.0 - b * 0.66)).clamp(0.0, 1.0);
                        }
                    }
                }

                row[idx] = (r * 255.0 + 0.5) as u8;
                row[idx + 1] = (g * 255.0 + 0.5) as u8;
                row[idx + 2] = (b * 255.0 + 0.5) as u8;
            }
        });
}

// =============================================================================
// 2. Deterministic Procedural Particles (SpeedLines, Embers, Starbursts, Leaves, Bokeh)
// =============================================================================

pub fn apply_particles(canvas: &mut RgbaImage, particles: &ParticleSettings, scale: f32) {
    if !particles.is_active() || canvas.width() == 0 || canvas.height() == 0 {
        return;
    }

    let scale = sanitize_f32(scale, 1.0, 0.05, 8.0);
    let density = sanitize_f32(particles.density, 0.45, 0.0, 1.5);
    let intensity = sanitize_f32(particles.intensity, 0.65, 0.0, 1.5);
    let user_scale = sanitize_f32(particles.scale, 1.0, 0.25, 3.5);
    let p_scale = scale * user_scale;

    match particles.kind {
        ParticleKind::None => {}
        ParticleKind::SpeedLines => {
            render_speed_lines(canvas, particles, density, intensity, user_scale);
        }
        ParticleKind::Embers => {
            render_embers(canvas, particles, density, intensity, p_scale);
        }
        ParticleKind::Starbursts => {
            render_starbursts(canvas, particles, density, intensity, p_scale);
        }
        ParticleKind::Leaves => {
            render_leaves(canvas, particles, density, intensity, p_scale);
        }
        ParticleKind::Bokeh => {
            render_bokeh(canvas, particles, density, intensity, p_scale);
        }
    }
}

struct SpeedWedge {
    angle: f32,
    inner_r: f32,
    half_ang: f32,
    alpha: f32,
    color: [f32; 3],
}

fn render_speed_lines(
    canvas: &mut RgbaImage,
    particles: &ParticleSettings,
    density: f32,
    intensity: f32,
    user_scale: f32,
) {
    let w = canvas.width() as usize;
    let h = canvas.height() as usize;
    let wf = w as f32;
    let hf = h as f32;
    let cx = wf * 0.5;
    let cy = hf * 0.5;
    let inv_hx = 2.0 / wf;
    let inv_hy = 2.0 / hf;

    let mut rng = SplitMix64::new(particles.seed, 0x517C_C1B7_2722_0A95);
    let count = (28.0 + density * 96.0).round().clamp(16.0, 160.0) as usize;
    let step = TAU / count as f32;

    const BINS: usize = 128;
    let mut wedges = Vec::with_capacity(count);
    let mut bins: Vec<Vec<usize>> = vec![Vec::new(); BINS];

    for i in 0..count {
        let base_ang = (i as f32 + 0.5) * step;
        let jitter = rng.range(-0.42, 0.42) * step;
        let angle = (base_ang + jitter).rem_euclid(TAU);

        let is_hero = rng.next_f32() < 0.38;
        let inner_r = if is_hero {
            rng.range(0.48, 0.62)
        } else {
            rng.range(0.56, 0.74)
        };
        let half_ang = if is_hero {
            rng.range(0.0065, 0.0165) * user_scale
        } else {
            rng.range(0.0025, 0.0070) * user_scale
        };
        let alpha = if is_hero {
            rng.range(0.68, 1.0) * intensity
        } else {
            rng.range(0.35, 0.75) * intensity
        };
        let c_t = if rng.next_f32() < 0.35 {
            1.0
        } else {
            rng.range(0.0, 0.45)
        };
        let rgb = lerp_rgb(particles.color, particles.color_alt, c_t);
        let color = [
            rgb[0] as f32 / 255.0,
            rgb[1] as f32 / 255.0,
            rgb[2] as f32 / 255.0,
        ];

        let idx = wedges.len();
        wedges.push(SpeedWedge {
            angle,
            inner_r,
            half_ang,
            alpha,
            color,
        });

        // Register wedge in every angular bin it can reach (max spread at corner r=1.42)
        let max_span = (half_ang * 1.65 + 0.015).min(FRAC_PI_4);
        let a0 = (angle - max_span).rem_euclid(TAU);
        let a1 = (angle + max_span).rem_euclid(TAU);
        let b0 = ((a0 / TAU) * BINS as f32).floor() as usize % BINS;
        let b1 = ((a1 / TAU) * BINS as f32).floor() as usize % BINS;
        let mut b = b0;
        for _ in 0..BINS {
            bins[b].push(idx);
            if b == b1 {
                break;
            }
            b = (b + 1) % BINS;
        }
    }

    let min_clear_r = 0.46f32;
    let min_dim = wf.min(hf).max(64.0);

    canvas
        .as_mut()
        .par_chunks_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let ey = (y as f32 + 0.5 - cy) * inv_hy;
            let ey2 = ey * ey;
            for x in 0..w {
                let ex = (x as f32 + 0.5 - cx) * inv_hx;
                let r2 = ex * ex + ey2;
                if r2 < min_clear_r * min_clear_r {
                    continue;
                }
                let r = r2.sqrt();
                let mut ang = ey.atan2(ex);
                if ang < 0.0 {
                    ang += TAU;
                }
                let bin = ((ang * (BINS as f32 / TAU)) as usize).min(BINS - 1);
                let bucket = &bins[bin];
                if bucket.is_empty() {
                    continue;
                }

                let aa_ang = 1.6 / (r * min_dim * 0.5).max(16.0);
                let mut acc_r = 0.0f32;
                let mut acc_g = 0.0f32;
                let mut acc_b = 0.0f32;
                let mut acc_a = 0.0f32;

                for &wi in bucket {
                    let wedge = &wedges[wi];
                    if r <= wedge.inner_r {
                        continue;
                    }
                    let mut d_ang = (ang - wedge.angle).abs();
                    if d_ang > PI {
                        d_ang = TAU - d_ang;
                    }
                    let t_r = ((r - wedge.inner_r) / (1.05 - wedge.inner_r).max(0.12))
                        .clamp(0.0, 1.55);
                    let half_w = wedge.half_ang * t_r.powf(1.18);
                    if d_ang >= half_w + aa_ang {
                        continue;
                    }
                    let cov = (1.0 - smoothstep(half_w - aa_ang, half_w + aa_ang, d_ang))
                        * smoothstep(0.0, 0.22, t_r);
                    let a = (cov * wedge.alpha).clamp(0.0, 1.0);
                    if a > 0.002 {
                        let rem = 1.0 - acc_a;
                        let contrib = a * rem;
                        // Slightly hotter bright core inside each speed spike
                        let core_hot = (1.0 - (d_ang / half_w.max(1e-4)).clamp(0.0, 1.0)) * 0.30;
                        acc_r += (wedge.color[0] + (1.0 - wedge.color[0]) * core_hot) * contrib;
                        acc_g += (wedge.color[1] + (1.0 - wedge.color[1]) * core_hot) * contrib;
                        acc_b += (wedge.color[2] + (1.0 - wedge.color[2]) * core_hot) * contrib;
                        acc_a += contrib;
                        if acc_a >= 0.995 {
                            break;
                        }
                    }
                }

                if acc_a > 0.002 {
                    let idx = x * 4;
                    let dr = row[idx] as f32 * (1.0 / 255.0);
                    let dg = row[idx + 1] as f32 * (1.0 / 255.0);
                    let db = row[idx + 2] as f32 * (1.0 / 255.0);
                    let inv = 1.0 - acc_a;
                    // Vibrant hybrid alpha + screen pop so lines gleam over both dark & bright skies
                    let sr = (acc_r / acc_a).clamp(0.0, 1.0);
                    let sg = (acc_g / acc_a).clamp(0.0, 1.0);
                    let sb = (acc_b / acc_a).clamp(0.0, 1.0);
                    let nr = (dr * inv + sr * acc_a * (0.68 + 0.32 * (1.0 - dr)) + dr * sr * acc_a * 0.32)
                        .clamp(0.0, 1.0);
                    let ng = (dg * inv + sg * acc_a * (0.68 + 0.32 * (1.0 - dg)) + dg * sg * acc_a * 0.32)
                        .clamp(0.0, 1.0);
                    let nb = (db * inv + sb * acc_a * (0.68 + 0.32 * (1.0 - db)) + db * sb * acc_a * 0.32)
                        .clamp(0.0, 1.0);
                    row[idx] = (nr * 255.0 + 0.5) as u8;
                    row[idx + 1] = (ng * 255.0 + 0.5) as u8;
                    row[idx + 2] = (nb * 255.0 + 0.5) as u8;
                }
            }
        });
}

struct EmberParticle {
    cx: f32,
    cy: f32,
    radius: f32,
    streak: f32,
    cos_a: f32,
    sin_a: f32,
    alpha: f32,
    soft_bokeh: bool,
    color: [f32; 3],
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
}

fn render_embers(
    canvas: &mut RgbaImage,
    particles: &ParticleSettings,
    density: f32,
    intensity: f32,
    p_scale: f32,
) {
    let w = canvas.width() as usize;
    let h = canvas.height() as usize;
    let wf = w as f32;
    let hf = h as f32;

    let mut rng = SplitMix64::new(particles.seed, 0xE3B7_A911_6642_0F1D);
    let count = (26.0 + density * 116.0).round().clamp(12.0, 180.0) as usize;
    let mut items = Vec::with_capacity(count);

    for _ in 0..count {
        let nx = rng.range(-0.02, 1.02);
        // Biased denser toward the lower 70% of the canvas
        let ny = 1.03 - rng.next_f32().powf(1.58) * 0.96;
        let cx = nx * wf;
        let cy = ny * hf;

        let soft_bokeh = rng.next_f32() < 0.18;
        let radius = if soft_bokeh {
            rng.range(7.0, 16.0) * p_scale
        } else {
            rng.range(2.0, 6.2) * p_scale
        };
        let streak = if soft_bokeh {
            rng.range(1.15, 1.75)
        } else {
            rng.range(1.6, 4.4)
        };
        // Slight upward diagonal drift
        let angle = -FRAC_PI_2 + rng.range(-0.46, 0.38);
        let alpha = if soft_bokeh {
            rng.range(0.32, 0.65) * intensity
        } else {
            rng.range(0.55, 1.0) * intensity
        };
        let rgb = lerp_rgb(particles.color, particles.color_alt, rng.next_f32());
        let color = [
            rgb[0] as f32 / 255.0,
            rgb[1] as f32 / 255.0,
            rgb[2] as f32 / 255.0,
        ];

        let max_r = (radius * streak * 2.5).max(radius * 3.4) + 2.0;
        let bx0 = (cx - max_r).floor() as i32;
        let bx1 = (cx + max_r).ceil() as i32;
        let by0 = (cy - max_r).floor() as i32;
        let by1 = (cy + max_r).ceil() as i32;
        if bx1 < 0 || by1 < 0 || bx0 >= w as i32 || by0 >= h as i32 {
            continue;
        }

        items.push(EmberParticle {
            cx,
            cy,
            radius: radius.max(0.8),
            streak,
            cos_a: angle.cos(),
            sin_a: angle.sin(),
            alpha,
            soft_bokeh,
            color,
            min_x: bx0.max(0) as usize,
            max_x: (bx1.min(w as i32 - 1)) as usize,
            min_y: by0.max(0) as usize,
            max_y: (by1.min(h as i32 - 1)) as usize,
        });
    }

    canvas
        .as_mut()
        .par_chunks_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            for p in &items {
                if y < p.min_y || y > p.max_y {
                    continue;
                }
                let dy = y as f32 + 0.5 - p.cy;
                let inv_rx = 1.0 / (p.radius * p.streak);
                let inv_ry = 1.0 / p.radius;
                let inv_hx = 1.0 / (p.radius * p.streak * 2.35);
                let inv_hy = 1.0 / (p.radius * 3.1);

                for x in p.min_x..=p.max_x {
                    let dx = x as f32 + 0.5 - p.cx;
                    let lx = dx * p.cos_a + dy * p.sin_a;
                    let ly = -dx * p.sin_a + dy * p.cos_a;

                    let dh2 = (lx * inv_hx).powi(2) + (ly * inv_hy).powi(2);
                    if dh2 > 1.55 {
                        continue;
                    }
                    let dc = ((lx * inv_rx).powi(2) + (ly * inv_ry).powi(2)).sqrt();
                    let core = if p.soft_bokeh {
                        (1.0 - smoothstep(0.0, 1.15, dc)).powf(1.6) * 0.65
                    } else {
                        1.0 - smoothstep(0.18, 1.05, dc)
                    };
                    let halo = (-dh2 * 3.1).exp() * (1.0 - smoothstep(0.75, 1.24, dh2.sqrt()));
                    let glow_w = (halo * 0.55 + core * 0.85) * p.alpha;
                    if glow_w <= 0.002 {
                        continue;
                    }

                    let hot = (core * core * if p.soft_bokeh { 0.25 } else { 0.78 }) * p.alpha;
                    let cr = (p.color[0] * glow_w + hot).min(1.5);
                    let cg = (p.color[1] * glow_w + hot * 0.96).min(1.5);
                    let cb = (p.color[2] * glow_w + hot * 0.82).min(1.5);

                    let idx = x * 4;
                    let dr = row[idx] as f32 * (1.0 / 255.0);
                    let dg = row[idx + 1] as f32 * (1.0 / 255.0);
                    let db = row[idx + 2] as f32 * (1.0 / 255.0);

                    let nr = (dr + cr * (1.0 - dr * 0.38)).clamp(0.0, 1.0);
                    let ng = (dg + cg * (1.0 - dg * 0.38)).clamp(0.0, 1.0);
                    let nb = (db + cb * (1.0 - db * 0.38)).clamp(0.0, 1.0);

                    row[idx] = (nr * 255.0 + 0.5) as u8;
                    row[idx + 1] = (ng * 255.0 + 0.5) as u8;
                    row[idx + 2] = (nb * 255.0 + 0.5) as u8;
                }
            }
        });
}

struct StarburstParticle {
    cx: f32,
    cy: f32,
    radius: f32,
    rot: f32,
    ten_point: bool,
    alpha: f32,
    color: [f32; 3],
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
}

fn render_starbursts(
    canvas: &mut RgbaImage,
    particles: &ParticleSettings,
    density: f32,
    intensity: f32,
    p_scale: f32,
) {
    let w = canvas.width() as usize;
    let h = canvas.height() as usize;
    let wf = w as f32;
    let hf = h as f32;

    let mut rng = SplitMix64::new(particles.seed, 0xA91F_55C3_8120_44BE);
    let count = (8.0 + density * 28.0).round().clamp(5.0, 52.0) as usize;
    let mut items = Vec::with_capacity(count);

    for i in 0..count {
        // Scatter around left, right, and upper thirds, keeping dead-center text readable
        let mut nx = rng.range(0.04, 0.96);
        let mut ny = rng.range(0.06, 0.90);
        for _ in 0..7 {
            let in_center_text = nx > 0.27 && nx < 0.73 && ny > 0.44 && ny < 0.88;
            if !in_center_text {
                break;
            }
            nx = rng.range(0.04, 0.96);
            ny = rng.range(0.06, 0.90);
        }

        let cx = nx * wf;
        let cy = ny * hf;
        let is_hero = i % 3 == 0;
        let radius = if is_hero {
            rng.range(34.0, 68.0) * p_scale
        } else {
            rng.range(15.0, 34.0) * p_scale
        };
        let rot = rng.range(0.0, TAU);
        let ten_point = (i & 1) == 1;
        let alpha = if is_hero {
            rng.range(0.75, 1.0) * intensity
        } else {
            rng.range(0.50, 0.88) * intensity
        };
        let rgb = if (i & 1) == 0 {
            lerp_rgb(particles.color, particles.color_alt, rng.range(0.0, 0.28))
        } else {
            lerp_rgb(particles.color_alt, particles.color, rng.range(0.0, 0.35))
        };
        let color = [
            rgb[0] as f32 / 255.0,
            rgb[1] as f32 / 255.0,
            rgb[2] as f32 / 255.0,
        ];

        let bound = radius * 1.38 + 2.0;
        let bx0 = (cx - bound).floor() as i32;
        let bx1 = (cx + bound).ceil() as i32;
        let by0 = (cy - bound).floor() as i32;
        let by1 = (cy + bound).ceil() as i32;
        if bx1 < 0 || by1 < 0 || bx0 >= w as i32 || by0 >= h as i32 {
            continue;
        }

        items.push(StarburstParticle {
            cx,
            cy,
            radius: radius.max(3.0),
            rot,
            ten_point,
            alpha,
            color,
            min_x: bx0.max(0) as usize,
            max_x: (bx1.min(w as i32 - 1)) as usize,
            min_y: by0.max(0) as usize,
            max_y: (by1.min(h as i32 - 1)) as usize,
        });
    }

    canvas
        .as_mut()
        .par_chunks_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            for p in &items {
                if y < p.min_y || y > p.max_y {
                    continue;
                }
                let dy = y as f32 + 0.5 - p.cy;
                let inv_r = 1.0 / p.radius;

                for x in p.min_x..=p.max_x {
                    let dx = x as f32 + 0.5 - p.cx;
                    let dist = dx.hypot(dy);
                    let rn = dist * inv_r;
                    if rn > 1.36 {
                        continue;
                    }
                    let theta = dy.atan2(dx) - p.rot;

                    // Crisp multi-ray tapered petals (8-point or 10-point, strictly 2*PI periodic)
                    let petal_reach = if p.ten_point {
                        let c5 = (theta * 5.0).cos();
                        let major = (0.5 + 0.5 * c5).powf(6.5);
                        let minor = (0.5 - 0.5 * c5).powf(5.5) * 0.64;
                        0.14 + major.max(minor) * 0.86
                    } else {
                        let major = (theta * 2.0).cos().abs().powf(8.5);
                        let minor = (theta * 2.0 + FRAC_PI_4).cos().abs().powf(7.5) * 0.62;
                        0.13 + major.max(minor) * 0.87
                    };

                    let edge_px = (rn - petal_reach) * p.radius * 0.85;
                    let petal_cov = (1.0 - smoothstep(-0.7, 1.3, edge_px))
                        * (1.0 - smoothstep(0.72, 1.04, rn));
                    let core = (-rn * rn * 20.0).exp();
                    let halo = (-rn * rn * 3.6).exp() * 0.45 * (1.0 - smoothstep(0.90, 1.36, rn));

                    let total = (petal_cov * 0.92 + halo) * p.alpha;
                    let hot_core = (core * 0.95 + petal_cov * (1.0 - rn).clamp(0.0, 1.0) * 0.35)
                        * p.alpha;
                    if total <= 0.002 && hot_core <= 0.002 {
                        continue;
                    }

                    let ar = (p.color[0] * total + hot_core).min(1.5);
                    let ag = (p.color[1] * total + hot_core).min(1.5);
                    let ab = (p.color[2] * total + hot_core * 0.94).min(1.5);

                    let idx = x * 4;
                    let dr = row[idx] as f32 * (1.0 / 255.0);
                    let dg = row[idx + 1] as f32 * (1.0 / 255.0);
                    let db = row[idx + 2] as f32 * (1.0 / 255.0);

                    let nr = (dr + ar * (1.0 - dr * 0.35)).clamp(0.0, 1.0);
                    let ng = (dg + ag * (1.0 - dg * 0.35)).clamp(0.0, 1.0);
                    let nb = (db + ab * (1.0 - db * 0.35)).clamp(0.0, 1.0);

                    row[idx] = (nr * 255.0 + 0.5) as u8;
                    row[idx + 1] = (ng * 255.0 + 0.5) as u8;
                    row[idx + 2] = (nb * 255.0 + 0.5) as u8;
                }
            }
        });
}

struct LeafParticle {
    cx: f32,
    cy: f32,
    half_len: f32,
    half_w: f32,
    cos_a: f32,
    sin_a: f32,
    bend: f32,
    alpha: f32,
    color: [f32; 3],
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
}

#[inline(always)]
fn eval_leaf_sdf(lx: f32, ly: f32, half_len: f32, half_w: f32, bend: f32) -> (f32, f32, f32) {
    let u = lx / half_len;
    let u_clamped = u.clamp(-1.0, 1.0);
    let arch = 1.0 - u_clamped * u_clamped;
    let v = (ly / half_w) - bend * arch;
    let profile = arch.max(0.0).powf(0.72);
    let sdf = if u.abs() <= 1.0 {
        (v.abs() - profile) * half_w
    } else {
        let tip_d = (u.abs() - 1.0) * half_len;
        tip_d.hypot(v.abs() * half_w)
    };
    (sdf, u, v)
}

fn render_leaves(
    canvas: &mut RgbaImage,
    particles: &ParticleSettings,
    density: f32,
    intensity: f32,
    p_scale: f32,
) {
    let w = canvas.width() as usize;
    let h = canvas.height() as usize;
    let wf = w as f32;
    let hf = h as f32;

    let mut rng = SplitMix64::new(particles.seed, 0x3D62_7844_B9E1_12A7);
    let count = (14.0 + density * 46.0).round().clamp(8.0, 84.0) as usize;
    let mut items = Vec::with_capacity(count);

    let sh_ox = 4.0 * p_scale;
    let sh_oy = 5.0 * p_scale;
    let sh_blur = (5.5 * p_scale).max(2.5);

    for _ in 0..count {
        let mut nx = rng.range(0.02, 0.98);
        let mut ny = rng.range(0.02, 0.96);
        // Slightly favor framing edges/upper sky so title reads super cleanly
        if nx > 0.30 && nx < 0.70 && ny > 0.56 && ny < 0.88 && rng.next_f32() < 0.65 {
            nx = if rng.next_f32() < 0.5 {
                rng.range(0.02, 0.28)
            } else {
                rng.range(0.72, 0.98)
            };
            ny = rng.range(0.04, 0.92);
        }

        let cx = nx * wf;
        let cy = ny * hf;
        let half_len = rng.range(10.0, 26.0) * p_scale;
        let half_w = half_len * rng.range(0.38, 0.54);
        let rot = rng.range(0.0, TAU);
        let bend = rng.range(-0.20, 0.20);
        let alpha = rng.range(0.70, 0.98) * intensity;

        let rgb = lerp_rgb(particles.color, particles.color_alt, rng.next_f32());
        let shade = rng.range(0.84, 1.12);
        let color = [
            ((rgb[0] as f32 / 255.0) * shade).clamp(0.0, 1.0),
            ((rgb[1] as f32 / 255.0) * shade).clamp(0.0, 1.0),
            ((rgb[2] as f32 / 255.0) * shade).clamp(0.0, 1.0),
        ];

        let bound = half_len * 1.25 + sh_ox.abs().max(sh_oy.abs()) + sh_blur + 3.0;
        let bx0 = (cx - bound).floor() as i32;
        let bx1 = (cx + bound).ceil() as i32;
        let by0 = (cy - bound).floor() as i32;
        let by1 = (cy + bound).ceil() as i32;
        if bx1 < 0 || by1 < 0 || bx0 >= w as i32 || by0 >= h as i32 {
            continue;
        }

        items.push(LeafParticle {
            cx,
            cy,
            half_len: half_len.max(2.0),
            half_w: half_w.max(1.2),
            cos_a: rot.cos(),
            sin_a: rot.sin(),
            bend,
            alpha,
            color,
            min_x: bx0.max(0) as usize,
            max_x: (bx1.min(w as i32 - 1)) as usize,
            min_y: by0.max(0) as usize,
            max_y: (by1.min(h as i32 - 1)) as usize,
        });
    }

    let vein_w = (1.35 * p_scale).max(0.7);

    canvas
        .as_mut()
        .par_chunks_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            for p in &items {
                if y < p.min_y || y > p.max_y {
                    continue;
                }
                let py = y as f32 + 0.5;
                let dy = py - p.cy;
                let sdy = py - (p.cy + sh_oy);

                for x in p.min_x..=p.max_x {
                    let px = x as f32 + 0.5;
                    let dx = px - p.cx;
                    let sdx = px - (p.cx + sh_ox);

                    // Subtle soft drop shadow behind leaf
                    let slx = sdx * p.cos_a + sdy * p.sin_a;
                    let sly = -sdx * p.sin_a + sdy * p.cos_a;
                    let (sh_sdf, _, _) = eval_leaf_sdf(slx, sly, p.half_len, p.half_w, p.bend);
                    let sh_a = (1.0 - smoothstep(-1.0, sh_blur, sh_sdf)) * 0.32 * p.alpha;

                    // Leaf body SDF
                    let lx = dx * p.cos_a + dy * p.sin_a;
                    let ly = -dx * p.sin_a + dy * p.cos_a;
                    let (sdf, u, v) = eval_leaf_sdf(lx, ly, p.half_len, p.half_w, p.bend);
                    let cov = (0.5 - sdf).clamp(0.0, 1.0);
                    let leaf_a = cov * p.alpha;

                    if sh_a <= 0.002 && leaf_a <= 0.002 {
                        continue;
                    }

                    let idx = x * 4;
                    let mut dr = row[idx] as f32 * (1.0 / 255.0);
                    let mut dg = row[idx + 1] as f32 * (1.0 / 255.0);
                    let mut db = row[idx + 2] as f32 * (1.0 / 255.0);

                    if sh_a > 0.002 {
                        let inv_s = 1.0 - sh_a;
                        dr *= inv_s;
                        dg *= inv_s;
                        db *= inv_s;
                    }

                    if leaf_a > 0.002 {
                        // Two-sided leaf fold + crisp glowing center vein highlight
                        let fold = if v < 0.0 { 1.08 } else { 0.88 };
                        let tip_sun = 1.0 + u.clamp(-1.0, 1.0) * 0.08;
                        let vein = (1.0 - (v.abs() * p.half_w / vein_w).clamp(0.0, 1.0))
                            * (1.0 - u.abs()).clamp(0.0, 1.0)
                            * 0.32;
                        let lr = (p.color[0] * fold * tip_sun + vein * 0.72).clamp(0.0, 1.0);
                        let lg = (p.color[1] * fold * tip_sun + vein * 0.90).clamp(0.0, 1.0);
                        let lb = (p.color[2] * fold * tip_sun + vein * 0.45).clamp(0.0, 1.0);

                        let inv = 1.0 - leaf_a;
                        dr = dr * inv + lr * leaf_a;
                        dg = dg * inv + lg * leaf_a;
                        db = db * inv + lb * leaf_a;
                    }

                    row[idx] = (dr.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    row[idx + 1] = (dg.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    row[idx + 2] = (db.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
            }
        });
}

struct BokehParticle {
    cx: f32,
    cy: f32,
    radius: f32,
    softness: f32,
    alpha: f32,
    color: [f32; 3],
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
}

fn render_bokeh(
    canvas: &mut RgbaImage,
    particles: &ParticleSettings,
    density: f32,
    intensity: f32,
    p_scale: f32,
) {
    let w = canvas.width() as usize;
    let h = canvas.height() as usize;
    let wf = w as f32;
    let hf = h as f32;

    let mut rng = SplitMix64::new(particles.seed, 0x7712_9AC5_D44B_0911);
    let count = (12.0 + density * 44.0).round().clamp(8.0, 72.0) as usize;
    let mut items = Vec::with_capacity(count);

    for _ in 0..count {
        let cx = rng.range(-0.04, 1.04) * wf;
        let cy = rng.range(-0.04, 1.04) * hf;
        let size_u = rng.next_f32().powf(1.55);
        let radius = (18.0 + size_u * 82.0) * p_scale;
        let softness = rng.range(0.12, 0.28);
        // Larger out-of-focus foreground orbs are airier & more translucent
        let alpha = (rng.range(0.22, 0.48) * (1.0 - size_u * 0.42)) * intensity;
        let rgb = lerp_rgb(particles.color, particles.color_alt, rng.next_f32());
        let color = [
            rgb[0] as f32 / 255.0,
            rgb[1] as f32 / 255.0,
            rgb[2] as f32 / 255.0,
        ];

        let bound = radius * (1.0 + softness * 0.6) + 2.0;
        let bx0 = (cx - bound).floor() as i32;
        let bx1 = (cx + bound).ceil() as i32;
        let by0 = (cy - bound).floor() as i32;
        let by1 = (cy + bound).ceil() as i32;
        if bx1 < 0 || by1 < 0 || bx0 >= w as i32 || by0 >= h as i32 {
            continue;
        }

        items.push(BokehParticle {
            cx,
            cy,
            radius: radius.max(3.0),
            softness,
            alpha,
            color,
            min_x: bx0.max(0) as usize,
            max_x: (bx1.min(w as i32 - 1)) as usize,
            min_y: by0.max(0) as usize,
            max_y: (by1.min(h as i32 - 1)) as usize,
        });
    }

    canvas
        .as_mut()
        .par_chunks_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            for p in &items {
                if y < p.min_y || y > p.max_y {
                    continue;
                }
                let dy = y as f32 + 0.5 - p.cy;
                let inv_r = 1.0 / p.radius;
                let edge_lo = (1.0 - p.softness).max(0.1);
                let edge_hi = 1.0 + p.softness * 0.55;
                let rim_inv_w = 1.0 / (0.11 + p.softness * 0.25);

                for x in p.min_x..=p.max_x {
                    let dx = x as f32 + 0.5 - p.cx;
                    let rn = dx.hypot(dy) * inv_r;
                    if rn >= edge_hi {
                        continue;
                    }
                    let body = 1.0 - smoothstep(edge_lo, edge_hi, rn);
                    let rim = (-((rn - 0.86) * rim_inv_w).powi(2)).exp() * 0.44 * body;
                    let val = ((body * (0.68 + 0.16 * rn * rn) + rim) * p.alpha).clamp(0.0, 1.0);
                    if val <= 0.002 {
                        continue;
                    }

                    let idx = x * 4;
                    let dr = row[idx] as f32 * (1.0 / 255.0);
                    let dg = row[idx + 1] as f32 * (1.0 / 255.0);
                    let db = row[idx + 2] as f32 * (1.0 / 255.0);

                    // Screen-blended optical lens bokeh
                    let nr = (dr + p.color[0] * val * (1.0 - dr)).clamp(0.0, 1.0);
                    let ng = (dg + p.color[1] * val * (1.0 - dg)).clamp(0.0, 1.0);
                    let nb = (db + p.color[2] * val * (1.0 - db)).clamp(0.0, 1.0);

                    row[idx] = (nr * 255.0 + 0.5) as u8;
                    row[idx + 1] = (ng * 255.0 + 0.5) as u8;
                    row[idx + 2] = (nb * 255.0 + 0.5) as u8;
                }
            }
        });
}

// =============================================================================
// 3. Cinema Post-FX Chain (Temp/Vibrance, Clarity, Bloom, Chromatic Aberration, Grain)
// =============================================================================

pub fn apply_post_fx(
    canvas: &mut RgbaImage,
    post_fx: &PostFxSettings,
    scale: f32,
    interactive: bool,
) {
    if !post_fx.is_active() || canvas.width() == 0 || canvas.height() == 0 {
        return;
    }

    let w = canvas.width() as usize;
    let h = canvas.height() as usize;
    let scale = sanitize_f32(scale, 1.0, 0.05, 8.0);

    // 1. Temperature & Vibrance (single parallel pass)
    let temp = sanitize_f32(post_fx.temperature, 0.0, -1.0, 1.0);
    let vib = sanitize_f32(post_fx.vibrance, 0.0, -1.0, 1.5);
    if temp.abs() > 0.005 || vib.abs() > 0.005 {
        let do_temp = temp.abs() > 0.005;
        let do_vib = vib.abs() > 0.005;
        canvas
            .as_mut()
            .par_chunks_mut(w * 4)
            .for_each(|row| {
                for px in row.chunks_exact_mut(4) {
                    let mut r = px[0] as f32 * (1.0 / 255.0);
                    let mut g = px[1] as f32 * (1.0 / 255.0);
                    let mut b = px[2] as f32 * (1.0 / 255.0);

                    if do_temp {
                        let luma0 = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                        let r1 = (r * (1.0 + temp * 0.26) + temp.max(0.0) * 0.04).clamp(0.0, 1.0);
                        let g1 = (g * (1.0 + temp * 0.04)).clamp(0.0, 1.0);
                        let b1 =
                            (b * (1.0 - temp * 0.28) + (-temp).max(0.0) * 0.04).clamp(0.0, 1.0);
                        let luma1 = 0.2126 * r1 + 0.7152 * g1 + 0.0722 * b1;
                        if luma1 > 1e-4 {
                            let corr = (luma0 / luma1).clamp(0.75, 1.30);
                            r = (r1 * corr).clamp(0.0, 1.0);
                            g = (g1 * corr).clamp(0.0, 1.0);
                            b = (b1 * corr).clamp(0.0, 1.0);
                        } else {
                            r = r1;
                            g = g1;
                            b = b1;
                        }
                    }

                    if do_vib {
                        let max_c = r.max(g).max(b);
                        let min_c = r.min(g).min(b);
                        let sat = if max_c > 1e-4 {
                            (max_c - min_c) / max_c
                        } else {
                            0.0
                        };
                        let inv_s = 1.0 - sat;
                        let boost = if vib >= 0.0 {
                            1.0 + vib * inv_s * (0.85 + 0.15 * inv_s) * 1.15
                        } else {
                            (1.0 + vib * (0.40 + 0.60 * sat)).clamp(0.0, 1.0)
                        };
                        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                        r = (luma + (r - luma) * boost).clamp(0.0, 1.0);
                        g = (luma + (g - luma) * boost).clamp(0.0, 1.0);
                        b = (luma + (b - luma) * boost).clamp(0.0, 1.0);
                    }

                    px[0] = (r * 255.0 + 0.5) as u8;
                    px[1] = (g * 255.0 + 0.5) as u8;
                    px[2] = (b * 255.0 + 0.5) as u8;
                }
            });
    }

    // 2. Clarity / Local Sharpen (Unsharp Mask on Luminance)
    let clarity = sanitize_f32(post_fx.clarity, 0.0, 0.0, 2.0);
    if clarity > 0.005 {
        let raw = canvas.as_raw();
        let mut luma = vec![0.0f32; w * h];
        luma.par_chunks_mut(w)
            .zip(raw.par_chunks_exact(w * 4))
            .for_each(|(lrow, srow)| {
                for x in 0..w {
                    let i = x * 4;
                    lrow[x] = 0.2126 * srow[i] as f32
                        + 0.7152 * srow[i + 1] as f32
                        + 0.0722 * srow[i + 2] as f32;
                }
            });

        let mut blurred = luma.clone();
        let sigma = (2.2 * scale).max(0.8);
        gaussian_blur_f32_channel(&mut blurred, w, h, sigma);

        let gain = clarity * 1.15;
        canvas
            .as_mut()
            .par_chunks_mut(w * 4)
            .zip(luma.par_chunks_exact(w))
            .zip(blurred.par_chunks_exact(w))
            .for_each(|((row, lrow), brow)| {
                for x in 0..w {
                    let detail = (lrow[x] - brow[x]) * gain;
                    let i = x * 4;
                    row[i] = (row[i] as f32 + detail).clamp(0.0, 255.0) as u8;
                    row[i + 1] = (row[i + 1] as f32 + detail).clamp(0.0, 255.0) as u8;
                    row[i + 2] = (row[i + 2] as f32 + detail).clamp(0.0, 255.0) as u8;
                }
            });
    }

    // 3. Cinematographic Bloom / Halation (2x downsample -> threshold -> blur -> bilinear screen blend)
    let bloom_str = sanitize_f32(post_fx.bloom_strength, 0.0, 0.0, 2.0);
    if bloom_str > 0.005 {
        let thresh = sanitize_f32(post_fx.bloom_threshold, 0.68, 0.05, 0.98);
        let inv_span = 1.0 / (1.0 - thresh).max(0.05);

        let dw = (w / 2).max(1);
        let dh = (h / 2).max(1);
        let dn = dw * dh;
        let mut br = vec![0.0f32; dn];
        let mut bg = vec![0.0f32; dn];
        let mut bb = vec![0.0f32; dn];

        let raw = canvas.as_raw();
        br.par_chunks_mut(dw)
            .zip(bg.par_chunks_mut(dw))
            .zip(bb.par_chunks_mut(dw))
            .enumerate()
            .for_each(|(dy, ((rr, gg), b_row))| {
                let sy0 = (dy * 2).min(h - 1);
                let sy1 = (sy0 + 1).min(h - 1);
                let row0 = sy0 * w * 4;
                let row1 = sy1 * w * 4;
                for dx in 0..dw {
                    let sx0 = (dx * 2).min(w - 1);
                    let sx1 = (sx0 + 1).min(w - 1);
                    let i00 = row0 + sx0 * 4;
                    let i10 = row0 + sx1 * 4;
                    let i01 = row1 + sx0 * 4;
                    let i11 = row1 + sx1 * 4;

                    let r = (raw[i00] as f32
                        + raw[i10] as f32
                        + raw[i01] as f32
                        + raw[i11] as f32)
                        * 0.25;
                    let g = (raw[i00 + 1] as f32
                        + raw[i10 + 1] as f32
                        + raw[i01 + 1] as f32
                        + raw[i11 + 1] as f32)
                        * 0.25;
                    let b = (raw[i00 + 2] as f32
                        + raw[i10 + 2] as f32
                        + raw[i01 + 2] as f32
                        + raw[i11 + 2] as f32)
                        * 0.25;

                    let luma = (0.2126 * r + 0.7152 * g + 0.0722 * b) * (1.0 / 255.0);
                    let t = ((luma - thresh) * inv_span).clamp(0.0, 1.0);
                    if t > 0.0 {
                        let knee = t * (0.40 + 0.60 * t);
                        rr[dx] = r * knee;
                        gg[dx] = g * knee;
                        b_row[dx] = b * knee;
                    }
                }
            });

        let half_sigma = ((18.0 * scale).max(2.0) * 0.5).max(1.0);
        gaussian_blur_f32_channel(&mut br, dw, dh, half_sigma);
        gaussian_blur_f32_channel(&mut bg, dw, dh, half_sigma);
        gaussian_blur_f32_channel(&mut bb, dw, dh, half_sigma);

        let sx_scale = (dw as f32) / (w as f32);
        let sy_scale = (dh as f32) / (h as f32);

        canvas
            .as_mut()
            .par_chunks_mut(w * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let fy = (y as f32 + 0.5) * sy_scale - 0.5;
                for x in 0..w {
                    let fx = (x as f32 + 0.5) * sx_scale - 0.5;
                    let sr = (sample_plane_bilinear_f32(&br, dw, dh, fx, fy) * bloom_str)
                        .clamp(0.0, 255.0);
                    let sg = (sample_plane_bilinear_f32(&bg, dw, dh, fx, fy) * bloom_str)
                        .clamp(0.0, 255.0);
                    let sb = (sample_plane_bilinear_f32(&bb, dw, dh, fx, fy) * bloom_str)
                        .clamp(0.0, 255.0);

                    let i = x * 4;
                    let dr = row[i] as f32;
                    let dg = row[i + 1] as f32;
                    let db = row[i + 2] as f32;

                    // Screen blend onto canvas
                    let or = dr + sr - (dr * sr) * (1.0 / 255.0);
                    let og = dg + sg - (dg * sg) * (1.0 / 255.0);
                    let ob = db + sb - (db * sb) * (1.0 / 255.0);

                    row[i] = or.clamp(0.0, 255.0) as u8;
                    row[i + 1] = og.clamp(0.0, 255.0) as u8;
                    row[i + 2] = ob.clamp(0.0, 255.0) as u8;
                }
            });
    }

    // 4. Chromatic Aberration (Edge-Weighted Radial RGB Split)
    let chroma = sanitize_f32(post_fx.chromatic_aberration, 0.0, 0.0, 32.0);
    if chroma > 0.1 {
        let src_raw = canvas.as_raw().to_vec();
        let max_shift = chroma * scale;
        let wf = w as f32;
        let hf = h as f32;
        let cx = wf * 0.5;
        let cy = hf * 0.5;
        let inv_hx = 2.0 / wf;
        let inv_hy = 2.0 / hf;

        canvas
            .as_mut()
            .par_chunks_mut(w * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let fy = y as f32;
                let ny = (fy + 0.5 - cy) * inv_hy;
                let ny2 = ny * ny;
                for x in 0..w {
                    let fx = x as f32;
                    let nx = (fx + 0.5 - cx) * inv_hx;
                    let dist = (nx * nx + ny2).sqrt();
                    if dist < 0.01 {
                        continue;
                    }
                    let factor = (dist * 0.72).min(1.30) * max_shift;
                    let ox = nx * factor;
                    let oy = ny * factor;

                    // R shifted outward (sample inward), B shifted inward (sample outward), G anchored
                    let r = sample_channel_bilinear_u8(&src_raw, w, h, fx - ox, fy - oy, 0);
                    let b = sample_channel_bilinear_u8(&src_raw, w, h, fx + ox, fy + oy, 2);

                    let i = x * 4;
                    row[i] = r.clamp(0.0, 255.0) as u8;
                    row[i + 2] = b.clamp(0.0, 255.0) as u8;
                }
            });
    }

    // 5. Subtle Film Grain (Deterministic Monochromatic Dither)
    let grain = sanitize_f32(post_fx.film_grain, 0.0, 0.0, 1.0);
    if grain > 0.005 {
        let amp = grain * 38.0 * if interactive { 0.55 } else { 1.0 };
        canvas
            .as_mut()
            .par_chunks_mut(w * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let y_hash = (y as u32).wrapping_mul(668_265_263);
                for x in 0..w {
                    let hval = hash_u32((x as u32).wrapping_mul(374_761_393).wrapping_add(y_hash));
                    let u1 = (hval & 0xFFFF) as f32 * (1.0 / 65535.0);
                    let u2 = (hval >> 16) as f32 * (1.0 / 65535.0);
                    let n = (u1 + u2 - 1.0) * amp;

                    let i = x * 4;
                    row[i] = (row[i] as f32 + n).clamp(0.0, 255.0) as u8;
                    row[i + 1] = (row[i + 1] as f32 + n).clamp(0.0, 255.0) as u8;
                    row[i + 2] = (row[i + 2] as f32 + n).clamp(0.0, 255.0) as u8;
                }
            });
    }
}

// =============================================================================
// 4. Overlay Preprocessing (Flip X, Magic Auto-Cutout, Color Grade, Cutout Stroke)
// =============================================================================

#[inline(always)]
fn rgb_dist_norm(px: &[u8], bg: [f32; 3]) -> f32 {
    let dr = px[0] as f32 * (1.0 / 255.0) - bg[0];
    let dg = px[1] as f32 * (1.0 / 255.0) - bg[1];
    let db = px[2] as f32 * (1.0 / 255.0) - bg[2];
    ((dr * dr + dg * dg + db * db) * (1.0 / 3.0)).sqrt()
}

pub fn preprocess_overlay(src: &RgbaImage, ov: &OverlayLayer, scale: f32) -> RgbaImage {
    let w = src.width() as usize;
    let h = src.height() as usize;
    if w == 0 || h == 0 {
        return src.clone();
    }

    let do_stroke = ov.stroke_enabled && ov.stroke_width > 0.5;
    let do_grade = ov.brightness.abs() >= 0.002
        || (ov.contrast - 1.0).abs() >= 0.002
        || (ov.saturation - 1.0).abs() >= 0.002;

    // Fast path: zero processing needed
    if !ov.remove_bg_enabled && !ov.flip_x && !do_stroke && !do_grade {
        return src.clone();
    }

    let scale = sanitize_f32(scale, 1.0, 0.05, 8.0);

    // 1. Optional Horizontal Flip
    let mut img = if ov.flip_x {
        let mut flipped = RgbaImage::new(src.width(), src.height());
        let src_raw = src.as_raw();
        flipped
            .as_mut()
            .par_chunks_mut(w * 4)
            .enumerate()
            .for_each(|(y, drow)| {
                let srow = &src_raw[y * w * 4..(y + 1) * w * 4];
                for x in 0..w {
                    let sx = (w - 1 - x) * 4;
                    let dx = x * 4;
                    drow[dx] = srow[sx];
                    drow[dx + 1] = srow[sx + 1];
                    drow[dx + 2] = srow[sx + 2];
                    drow[dx + 3] = srow[sx + 3];
                }
            });
        flipped
    } else {
        src.clone()
    };

    // 2. Magic Auto-Cutout Background Removal (Corner-sampled Edge Flood-Fill + Feather + Anti-Fringe)
    if ov.remove_bg_enabled {
        let tol = sanitize_f32(ov.remove_bg_tolerance, 0.18, 0.005, 0.95);
        let feather = sanitize_f32(ov.remove_bg_feather, 0.08, 0.0, 0.50);
        let max_dist = tol + feather;

        // Sample average opaque RGB from the 4 corner patches
        let patch_w = w.min(4);
        let patch_h = h.min(4);
        let corners = [
            (0usize, 0usize),
            (w - patch_w, 0usize),
            (0usize, h - patch_h),
            (w - patch_w, h - patch_h),
        ];

        let raw_ro = img.as_raw();
        let mut bg_colors: Vec<[f32; 3]> = Vec::with_capacity(4);
        for &(cx0, cy0) in &corners {
            let mut sr = 0.0f32;
            let mut sg = 0.0f32;
            let mut sb = 0.0f32;
            let mut cnt = 0.0f32;
            for py in cy0..(cy0 + patch_h) {
                for px in cx0..(cx0 + patch_w) {
                    let i = (py * w + px) * 4;
                    if raw_ro[i + 3] >= 16 {
                        sr += raw_ro[i] as f32 * (1.0 / 255.0);
                        sg += raw_ro[i + 1] as f32 * (1.0 / 255.0);
                        sb += raw_ro[i + 2] as f32 * (1.0 / 255.0);
                        cnt += 1.0;
                    }
                }
            }
            if cnt > 0.0 {
                let col = [sr / cnt, sg / cnt, sb / cnt];
                // Merge very similar corner colors to keep the palette crisp
                let mut merged = false;
                for existing in &mut bg_colors {
                    let d = (((col[0] - existing[0]).powi(2)
                        + (col[1] - existing[1]).powi(2)
                        + (col[2] - existing[2]).powi(2))
                        * (1.0 / 3.0))
                        .sqrt();
                    if d < 0.055 {
                        existing[0] = (existing[0] + col[0]) * 0.5;
                        existing[1] = (existing[1] + col[1]) * 0.5;
                        existing[2] = (existing[2] + col[2]) * 0.5;
                        merged = true;
                        break;
                    }
                }
                if !merged {
                    bg_colors.push(col);
                }
            }
        }

        if !bg_colors.is_empty() {
            // Refine each corner color with border pixels close to it
            let mut ref_sum = vec![[0.0f32; 4]; bg_colors.len()];
            let refine_tol = (tol * 0.75).clamp(0.03, 0.25);
            {
                let mut sample_border = |x: usize, y: usize| {
                    let i = (y * w + x) * 4;
                    if raw_ro[i + 3] < 16 {
                        return;
                    }
                    let px = &raw_ro[i..i + 4];
                    let mut best_k = None;
                    let mut best_d = refine_tol;
                    for (k, &bc) in bg_colors.iter().enumerate() {
                        let d = rgb_dist_norm(px, bc);
                        if d < best_d {
                            best_d = d;
                            best_k = Some(k);
                        }
                    }
                    if let Some(k) = best_k {
                        ref_sum[k][0] += px[0] as f32 * (1.0 / 255.0);
                        ref_sum[k][1] += px[1] as f32 * (1.0 / 255.0);
                        ref_sum[k][2] += px[2] as f32 * (1.0 / 255.0);
                        ref_sum[k][3] += 1.0;
                    }
                };
                for x in 0..w {
                    sample_border(x, 0);
                    if h > 1 {
                        sample_border(x, h - 1);
                    }
                }
                for y in 1..h.saturating_sub(1) {
                    sample_border(0, y);
                    if w > 1 {
                        sample_border(w - 1, y);
                    }
                }
            }
            for (k, bc) in bg_colors.iter_mut().enumerate() {
                if ref_sum[k][3] > 0.0 {
                    let inv = 1.0 / ref_sum[k][3];
                    bc[0] = bc[0] * 0.4 + ref_sum[k][0] * inv * 0.6;
                    bc[1] = bc[1] * 0.4 + ref_sum[k][1] * inv * 0.6;
                    bc[2] = bc[2] * 0.4 + ref_sum[k][2] * inv * 0.6;
                }
            }

            let min_bg_dist = |px: &[u8]| -> f32 {
                let mut best = f32::INFINITY;
                for &bc in &bg_colors {
                    let d = rgb_dist_norm(px, bc);
                    if d < best {
                        best = d;
                    }
                }
                best
            };

            let n = w * h;
            // 0 = unvisited, 1 = definite bg (propagates), 2 = feathered edge (stops)
            let mut state = vec![0u8; n];
            let mut alpha_mul = vec![1.0f32; n];
            let mut queue: VecDeque<usize> = VecDeque::with_capacity((w + h) * 4);

            {
                let mut try_seed = |x: usize, y: usize| {
                    let idx = y * w + x;
                    if state[idx] != 0 {
                        return;
                    }
                    let px = &raw_ro[idx * 4..idx * 4 + 4];
                    if px[3] < 16 {
                        state[idx] = 1;
                        alpha_mul[idx] = 0.0;
                        queue.push_back(idx);
                        return;
                    }
                    let d = min_bg_dist(px);
                    if d <= tol {
                        state[idx] = 1;
                        alpha_mul[idx] = 0.0;
                        queue.push_back(idx);
                    } else if d <= max_dist && feather > 1e-5 {
                        state[idx] = 2;
                        let ramp = ((d - tol) / feather).clamp(0.0, 1.0);
                        alpha_mul[idx] = ramp * ramp * (3.0 - 2.0 * ramp);
                    }
                };

                for x in 0..w {
                    try_seed(x, 0);
                    if h > 1 {
                        try_seed(x, h - 1);
                    }
                }
                for y in 1..h.saturating_sub(1) {
                    try_seed(0, y);
                    if w > 1 {
                        try_seed(w - 1, y);
                    }
                }
            }

            // BFS flood-fill from all 4 image edges
            while let Some(idx) = queue.pop_front() {
                let x = idx % w;
                let y = idx / w;
                let mut neighbors = [usize::MAX; 4];
                let mut n_cnt = 0usize;
                if x > 0 {
                    neighbors[n_cnt] = idx - 1;
                    n_cnt += 1;
                }
                if x + 1 < w {
                    neighbors[n_cnt] = idx + 1;
                    n_cnt += 1;
                }
                if y > 0 {
                    neighbors[n_cnt] = idx - w;
                    n_cnt += 1;
                }
                if y + 1 < h {
                    neighbors[n_cnt] = idx + w;
                    n_cnt += 1;
                }

                for &nidx in &neighbors[..n_cnt] {
                    if state[nidx] != 0 {
                        continue;
                    }
                    let px = &raw_ro[nidx * 4..nidx * 4 + 4];
                    if px[3] < 16 {
                        state[nidx] = 1;
                        alpha_mul[nidx] = 0.0;
                        queue.push_back(nidx);
                        continue;
                    }
                    let d = min_bg_dist(px);
                    if d <= tol {
                        state[nidx] = 1;
                        alpha_mul[nidx] = 0.0;
                        queue.push_back(nidx);
                    } else if d <= max_dist && feather > 1e-5 {
                        state[nidx] = 2;
                        let ramp = ((d - tol) / feather).clamp(0.0, 1.0);
                        alpha_mul[nidx] = ramp * ramp * (3.0 - 2.0 * ramp);
                    }
                }
            }

            // Apply initial cutout alpha
            let raw_mut = img.as_mut();
            for i in 0..n {
                if state[i] != 0 {
                    let a = (raw_mut[i * 4 + 3] as f32 * alpha_mul[i]).clamp(0.0, 255.0) as u8;
                    raw_mut[i * 4 + 3] = a;
                }
            }

            // Light 1px anti-fringe edge alpha smooth on foreground boundary pixels touching cutout
            let alpha_snap: Vec<f32> = img.as_raw().chunks_exact(4).map(|p| p[3] as f32).collect();
            let raw_final = img.as_mut();
            let fringe_max = max_dist + 0.09;
            for y in 0..h {
                for x in 0..w {
                    let idx = y * w + x;
                    if state[idx] == 1 || alpha_snap[idx] < 1.0 {
                        continue;
                    }
                    let touches_cut = (x > 0 && state[idx - 1] == 1)
                        || (x + 1 < w && state[idx + 1] == 1)
                        || (y > 0 && state[idx - w] == 1)
                        || (y + 1 < h && state[idx + w] == 1);
                    if !touches_cut {
                        continue;
                    }

                    // 3x3 weighted neighbor alpha smooth to melt jagged single-pixel fringes
                    let mut acc = alpha_snap[idx] * 4.0;
                    let mut wsum = 4.0f32;
                    let x0 = x.saturating_sub(1);
                    let x1 = (x + 1).min(w - 1);
                    let y0 = y.saturating_sub(1);
                    let y1 = (y + 1).min(h - 1);
                    for ny in y0..=y1 {
                        for nx in x0..=x1 {
                            if nx == x && ny == y {
                                continue;
                            }
                            let wt = if nx == x || ny == y { 1.25 } else { 0.75 };
                            acc += alpha_snap[ny * w + nx] * wt;
                            wsum += wt;
                        }
                    }
                    let smooth_a = acc / wsum;
                    let d = min_bg_dist(&raw_final[idx * 4..idx * 4 + 4]);
                    let mut final_a = alpha_snap[idx] * 0.62 + smooth_a * 0.38;
                    if d < fringe_max {
                        let fringe_t = smoothstep(tol, fringe_max, d);
                        final_a = final_a.min(alpha_snap[idx] * (0.35 + 0.65 * fringe_t));
                    }
                    raw_final[idx * 4 + 3] = final_a.clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    // 3. Per-Overlay Color Grade (Brightness, Contrast, Saturation)
    if do_grade {
        let brightness = sanitize_f32(ov.brightness, 0.0, -1.0, 1.0);
        let contrast = sanitize_f32(ov.contrast, 1.0, 0.0, 3.0);
        let saturation = sanitize_f32(ov.saturation, 1.0, 0.0, 3.0);

        img.as_mut()
            .par_chunks_mut(w * 4)
            .for_each(|row| {
                for px in row.chunks_exact_mut(4) {
                    if px[3] == 0 {
                        continue;
                    }
                    let mut r = px[0] as f32 * (1.0 / 255.0);
                    let mut g = px[1] as f32 * (1.0 / 255.0);
                    let mut b = px[2] as f32 * (1.0 / 255.0);

                    r = (r - 0.5) * contrast + 0.5 + brightness;
                    g = (g - 0.5) * contrast + 0.5 + brightness;
                    b = (b - 0.5) * contrast + 0.5 + brightness;

                    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    r = (luma + (r - luma) * saturation).clamp(0.0, 1.0);
                    g = (luma + (g - luma) * saturation).clamp(0.0, 1.0);
                    b = (luma + (b - luma) * saturation).clamp(0.0, 1.0);

                    px[0] = (r * 255.0 + 0.5) as u8;
                    px[1] = (g * 255.0 + 0.5) as u8;
                    px[2] = (b * 255.0 + 0.5) as u8;
                }
            });
    }

    // 4. YouTube Cutout Sticker Border Stroke (padded canvas so border NEVER clips)
    if do_stroke {
        let stroke_r = (sanitize_f32(ov.stroke_width, 8.0, 0.5, 96.0) * scale).clamp(0.5, 96.0);
        let pad = stroke_r.ceil() as usize + 3;
        let nw = w + pad * 2;
        let nh = h + pad * 2;

        let mut alpha = vec![0.0f32; nw * nh];
        let src_raw = img.as_raw();
        for y in 0..h {
            let dst_row = (y + pad) * nw + pad;
            let src_row = y * w * 4;
            for x in 0..w {
                alpha[dst_row + x] = src_raw[src_row + x * 4 + 3] as f32 * (1.0 / 255.0);
            }
        }

        let dilated = dilate_circle(&alpha, nw, nh, stroke_r);
        let sc0 = ov.stroke_color[0] as f32;
        let sc1 = ov.stroke_color[1] as f32;
        let sc2 = ov.stroke_color[2] as f32;

        let mut out = RgbaImage::new(nw as u32, nh as u32);
        out.as_mut()
            .par_chunks_mut(nw * 4)
            .enumerate()
            .for_each(|(y, drow)| {
                let in_y = y >= pad && y < pad + h;
                let srow_off = if in_y { (y - pad) * w * 4 } else { 0 };
                let dil_row = &dilated[y * nw..(y + 1) * nw];
                for x in 0..nw {
                    let sa = dil_row[x].clamp(0.0, 1.0);
                    let (fr, fg, fb, fa) = if in_y && x >= pad && x < pad + w {
                        let si = srow_off + (x - pad) * 4;
                        (
                            src_raw[si] as f32,
                            src_raw[si + 1] as f32,
                            src_raw[si + 2] as f32,
                            src_raw[si + 3] as f32 * (1.0 / 255.0),
                        )
                    } else {
                        (0.0, 0.0, 0.0, 0.0)
                    };

                    let out_a = fa + sa * (1.0 - fa);
                    if out_a > 1e-4 {
                        let inv_f = 1.0 - fa;
                        let pr = fr * fa + sc0 * sa * inv_f;
                        let pg = fg * fa + sc1 * sa * inv_f;
                        let pb = fb * fa + sc2 * sa * inv_f;
                        let di = x * 4;
                        drow[di] = (pr / out_a).clamp(0.0, 255.0) as u8;
                        drow[di + 1] = (pg / out_a).clamp(0.0, 255.0) as u8;
                        drow[di + 2] = (pb / out_a).clamp(0.0, 255.0) as u8;
                        drow[di + 3] = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
                    }
                }
            });
        return out;
    }

    img
}

// =============================================================================
// 5. Crisp Procedural Anti-Aliased SDF Vector Stickers (All 10 StickerKinds)
// =============================================================================

#[inline(always)]
fn sd_uneven_capsule(
    px: f32,
    py: f32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    r1: f32,
    r2: f32,
) -> f32 {
    let bax = bx - ax;
    let bay = by - ay;
    let l2 = bax * bax + bay * bay;
    if l2 < 1e-10 {
        return (px - ax).hypot(py - ay) - r1.max(r2);
    }
    let len = l2.sqrt();
    let inv_l = 1.0 / len;
    let ux = bax * inv_l;
    let uy = bay * inv_l;

    let rx = px - ax;
    let ry = py - ay;
    let y = rx * ux + ry * uy;
    let x = (-rx * uy + ry * ux).abs();

    let b = (r1 - r2) * inv_l;
    let a = (1.0 - b * b).max(0.0).sqrt();
    let k = -x * b + y * a;
    if k < 0.0 {
        return x.hypot(y) - r1;
    }
    if k > a * len {
        return x.hypot(y - len) - r2;
    }
    x * a + y * b - r1
}

#[inline(always)]
fn sd_capsule(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 1e-10 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (pax - bax * h).hypot(pay - bay * h) - r
}

fn sd_polygon(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let n = pts.len();
    if n < 3 {
        return 1e6;
    }
    let mut d2 = (px - pts[0].0).powi(2) + (py - pts[0].1).powi(2);
    let mut s = 1.0f32;
    let mut j = n - 1;
    for i in 0..n {
        let (vx, vy) = pts[i];
        let (wx, wy) = pts[j];
        let ex = wx - vx;
        let ey = wy - vy;
        let pxv = px - vx;
        let pyv = py - vy;
        let t = ((pxv * ex + pyv * ey) / (ex * ex + ey * ey).max(1e-10)).clamp(0.0, 1.0);
        let bx = pxv - ex * t;
        let by = pyv - ey * t;
        d2 = d2.min(bx * bx + by * by);

        let c1 = py >= vy;
        let c2 = py < wy;
        let c3 = ex * pyv > ey * pxv;
        if (c1 && c2 && c3) || (!c1 && !c2 && !c3) {
            s = -s;
        }
        j = i;
    }
    s * d2.sqrt()
}

#[inline(always)]
fn eval_quad_bezier(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let uu = u * u;
    let two_ut = 2.0 * u * t;
    let tt = t * t;
    (
        uu * p0.0 + two_ut * p1.0 + tt * p2.0,
        uu * p0.1 + two_ut * p1.1 + tt * p2.1,
    )
}

enum PreparedSticker {
    CurvedArrow {
        shaft: [[f32; 3]; 17],
        head: [(f32, f32); 4],
    },
    StraightArrow {
        r0: f32,
        r1: f32,
        head: [(f32, f32); 4],
    },
    HighlightCircle {
        radius: f32,
        half_w: f32,
    },
    Starburst {
        verts: [(f32, f32); 20],
    },
    LightningBolt {
        verts: [(f32, f32); 6],
    },
    WindSwoosh {
        ribbons: [[[f32; 3]; 15]; 3],
    },
    Exclamation {
        r_top: f32,
        r_bot: f32,
        r_dot: f32,
    },
    Question {
        pts: [(f32, f32); 19],
        r_stroke: f32,
        r_dot: f32,
    },
    Checkmark {
        r: f32,
    },
    Cross {
        r: f32,
    },
}

impl PreparedSticker {
    fn build(kind: StickerKind, thickness: f32, curve: f32) -> (Self, f32, f32) {
        let th = sanitize_f32(thickness, 1.0, 0.3, 2.2);
        let bend = sanitize_f32(curve, 0.45, -1.0, 1.0);

        match kind {
            StickerKind::CurvedArrow => {
                let p0 = (-0.46, 0.18 * bend);
                let p1 = (-0.06, -0.52 * bend);
                let p2 = (0.20, 0.04 * bend);

                let r0 = (0.022 * th).clamp(0.008, 0.065);
                let r1 = (0.066 * th).clamp(0.020, 0.135);
                let mut shaft = [[0.0f32; 3]; 17];
                for (i, pt) in shaft.iter_mut().enumerate() {
                    let t = i as f32 / 16.0;
                    let (x, y) = eval_quad_bezier(p0, p1, p2, t);
                    let r = r0 + (r1 - r0) * t.powf(0.82);
                    *pt = [x, y, r];
                }

                // End tangent along P1 -> P2
                let tx = p2.0 - p1.0;
                let ty = p2.1 - p1.1;
                let tlen = tx.hypot(ty).max(1e-5);
                let dx = tx / tlen;
                let dy = ty / tlen;
                let px = -dy;
                let py = dx;

                let head_len = 0.25 * (0.72 + 0.28 * th);
                let head_hw = 0.16 * (0.68 + 0.32 * th);
                let back = -head_len * 0.16;
                let notch = head_len * 0.05;

                let head = [
                    (p2.0 + dx * head_len, p2.1 + dy * head_len),
                    (p2.0 + dx * back + px * head_hw, p2.1 + dy * back + py * head_hw),
                    (p2.0 + dx * notch, p2.1 + dy * notch),
                    (p2.0 + dx * back - px * head_hw, p2.1 + dy * back - py * head_hw),
                ];

                (Self::CurvedArrow { shaft, head }, 0.68, 0.64)
            }

            StickerKind::StraightArrow => {
                let r0 = (0.044 * th).clamp(0.015, 0.11);
                let r1 = (0.072 * th).clamp(0.024, 0.145);
                let head_hw = 0.18 * (0.68 + 0.32 * th);
                let head = [
                    (0.48, 0.0),
                    (0.12, -head_hw),
                    (0.19, 0.0),
                    (0.12, head_hw),
                ];
                (Self::StraightArrow { r0, r1, head }, 0.60, 0.44)
            }

            StickerKind::HighlightCircle => {
                let half_w = (0.036 * th).clamp(0.012, 0.095);
                (
                    Self::HighlightCircle {
                        radius: 0.40,
                        half_w,
                    },
                    0.56,
                    0.56,
                )
            }

            StickerKind::Starburst => {
                let inner_r = (0.155 + 0.055 * th).clamp(0.10, 0.30);
                let mut verts = [(0.0f32, 0.0f32); 20];
                for (k, v) in verts.iter_mut().enumerate() {
                    let ang = k as f32 * (PI / 10.0) - FRAC_PI_2;
                    let r = if k % 2 == 0 {
                        if (k / 2) % 2 == 0 {
                            0.49
                        } else {
                            0.41
                        }
                    } else {
                        inner_r
                    };
                    *v = (ang.cos() * r, ang.sin() * r);
                }
                (Self::Starburst { verts }, 0.56, 0.56)
            }

            StickerKind::LightningBolt => {
                let w = (0.72 + 0.28 * th).clamp(0.45, 1.45);
                let verts = [
                    (0.16 * w, -0.52),
                    (-0.24 * w, 0.03),
                    (0.01 * w, 0.03),
                    (-0.18 * w, 0.52),
                    (0.28 * w, -0.06),
                    (0.03 * w, -0.06),
                ];
                (Self::LightningBolt { verts }, 0.50, 0.60)
            }

            StickerKind::WindSwoosh => {
                let specs = [
                    (
                        (-0.52, 0.10 * bend),
                        (0.00, -0.46 * bend),
                        (0.52, 0.07 * bend),
                        0.032 * th,
                    ),
                    (
                        (-0.34, -0.15 + 0.08 * bend),
                        (0.08, -0.15 - 0.38 * bend),
                        (0.48, -0.13 + 0.06 * bend),
                        0.021 * th,
                    ),
                    (
                        (-0.48, 0.16 + 0.08 * bend),
                        (-0.06, 0.16 - 0.36 * bend),
                        (0.34, 0.14 + 0.06 * bend),
                        0.019 * th,
                    ),
                ];
                let mut ribbons = [[[0.0f32; 3]; 15]; 3];
                for (ri, &(p0, p1, p2, r_max)) in specs.iter().enumerate() {
                    let r_max = r_max.clamp(0.006, 0.065);
                    for (i, pt) in ribbons[ri].iter_mut().enumerate() {
                        let t = i as f32 / 14.0;
                        let (x, y) = eval_quad_bezier(p0, p1, p2, t);
                        let taper = (t * PI).sin().max(0.0).powf(1.22);
                        let r = 0.002 + (r_max - 0.002) * taper;
                        *pt = [x, y, r];
                    }
                }
                (Self::WindSwoosh { ribbons }, 0.68, 0.62)
            }

            StickerKind::Exclamation => {
                let r_top = (0.095 * th).clamp(0.032, 0.16);
                let r_bot = (0.056 * th).clamp(0.020, 0.105);
                let r_dot = (0.082 * th).clamp(0.028, 0.135);
                (
                    Self::Exclamation {
                        r_top,
                        r_bot,
                        r_dot,
                    },
                    0.34,
                    0.58,
                )
            }

            StickerKind::Question => {
                let r_stroke = (0.066 * th).clamp(0.022, 0.115);
                let r_dot = (0.076 * th).clamp(0.026, 0.125);
                let mut pts = [(0.0f32, 0.0f32); 19];
                // Top hook arc (13 points, 12 segments)
                let arc_cx = 0.0f32;
                let arc_cy = -0.23f32;
                let arc_r = 0.185f32;
                let ang0 = -PI * 0.92;
                let ang1 = PI * 0.18;
                for i in 0..=12 {
                    let t = i as f32 / 12.0;
                    let ang = ang0 + (ang1 - ang0) * t;
                    pts[i] = (arc_cx + ang.cos() * arc_r, arc_cy + ang.sin() * arc_r);
                }
                // Smooth neck curving down to stem (6 segments)
                let s0 = pts[12];
                let s1 = (0.0, -0.045);
                let s2 = (0.0, 0.11);
                for j in 1..=6 {
                    let t = j as f32 / 6.0;
                    pts[12 + j] = eval_quad_bezier(s0, s1, s2, t);
                }
                (
                    Self::Question {
                        pts,
                        r_stroke,
                        r_dot,
                    },
                    0.44,
                    0.58,
                )
            }

            StickerKind::Checkmark => {
                let r = (0.082 * th).clamp(0.025, 0.145);
                (Self::Checkmark { r }, 0.56, 0.54)
            }

            StickerKind::Cross => {
                let r = (0.084 * th).clamp(0.025, 0.145);
                (Self::Cross { r }, 0.52, 0.52)
            }
        }
    }

    /// Returns `(signed_distance_in_norm_units, gradient_t_0_to_1)`.
    #[inline]
    fn eval(&self, u: f32, v: f32) -> (f32, f32) {
        match self {
            Self::CurvedArrow { shaft, head } => {
                let mut d = 1e6f32;
                for i in 0..16 {
                    let a = shaft[i];
                    let b = shaft[i + 1];
                    d = d.min(sd_uneven_capsule(u, v, a[0], a[1], b[0], b[1], a[2], b[2]));
                }
                let d_head = sd_polygon(u, v, head) - 0.008;
                (d.min(d_head), ((u + 0.48) * 1.05).clamp(0.0, 1.0))
            }

            Self::StraightArrow { r0, r1, head } => {
                let d_shaft = sd_uneven_capsule(u, v, -0.46, 0.0, 0.22, 0.0, *r0, *r1);
                let d_head = sd_polygon(u, v, head) - 0.008;
                (d_shaft.min(d_head), ((u + 0.46) / 0.94).clamp(0.0, 1.0))
            }

            Self::HighlightCircle { radius, half_w } => {
                let r = u.hypot(v);
                let ang = v.atan2(u);
                let dyn_hw = *half_w * (1.0 + 0.10 * (ang * 2.0 + 0.7).cos());
                let d = (r - *radius).abs() - dyn_hw;
                (d, ((v + 0.45) / 0.90).clamp(0.0, 1.0))
            }

            Self::Starburst { verts } => {
                let d = sd_polygon(u, v, verts);
                let grad_t = (u.hypot(v) / 0.48).clamp(0.0, 1.0);
                (d, grad_t)
            }

            Self::LightningBolt { verts } => {
                let d = sd_polygon(u, v, verts) - 0.005;
                (d, ((v + 0.52) / 1.04).clamp(0.0, 1.0))
            }

            Self::WindSwoosh { ribbons } => {
                let mut d = 1e6f32;
                for rib in ribbons {
                    for i in 0..14 {
                        let a = rib[i];
                        let b = rib[i + 1];
                        d = d.min(sd_uneven_capsule(u, v, a[0], a[1], b[0], b[1], a[2], b[2]));
                    }
                }
                (d, ((u + 0.52) / 1.04).clamp(0.0, 1.0))
            }

            Self::Exclamation {
                r_top,
                r_bot,
                r_dot,
            } => {
                let d_bar = sd_uneven_capsule(u, v, 0.0, -0.37, 0.0, 0.10, *r_top, *r_bot);
                let d_dot = u.hypot(v - 0.34) - *r_dot;
                (d_bar.min(d_dot), ((v + 0.48) / 0.96).clamp(0.0, 1.0))
            }

            Self::Question {
                pts,
                r_stroke,
                r_dot,
            } => {
                let mut d = 1e6f32;
                for i in 0..18 {
                    let a = pts[i];
                    let b = pts[i + 1];
                    d = d.min(sd_capsule(u, v, a.0, a.1, b.0, b.1, *r_stroke));
                }
                let d_dot = u.hypot(v - 0.34) - *r_dot;
                (d.min(d_dot), ((v + 0.46) / 0.92).clamp(0.0, 1.0))
            }

            Self::Checkmark { r } => {
                let d1 = sd_uneven_capsule(u, v, -0.36, 0.02, -0.08, 0.30, *r * 0.92, *r);
                let d2 = sd_uneven_capsule(u, v, -0.08, 0.30, 0.38, -0.28, *r, *r * 0.95);
                (d1.min(d2), ((v + 0.36) / 0.74).clamp(0.0, 1.0))
            }

            Self::Cross { r } => {
                let d1 = sd_capsule(u, v, -0.32, -0.32, 0.32, 0.32, *r);
                let d2 = sd_capsule(u, v, 0.32, -0.32, -0.32, 0.32, *r);
                (d1.min(d2), ((v + 0.40) / 0.80).clamp(0.0, 1.0))
            }
        }
    }
}

pub fn composite_sticker(
    canvas: &mut RgbaImage,
    sticker: &StickerLayer,
    scale: f32,
) -> Option<[f32; 4]> {
    if !sticker.visible
        || sticker.opacity <= 0.002
        || canvas.width() == 0
        || canvas.height() == 0
    {
        return None;
    }

    let scale = sanitize_f32(scale, 1.0, 0.05, 8.0);
    let cw = canvas.width() as f32;
    let ch = canvas.height() as f32;
    let cw_i = canvas.width() as i32;
    let ch_i = canvas.height() as i32;

    let size_px = (ch * sanitize_f32(sticker.scale, 0.24, 0.02, 2.5)).max(8.0);
    let cx = sanitize_f32(sticker.x, 0.5, -2.0, 3.0) * cw;
    let cy = sanitize_f32(sticker.y, 0.5, -2.0, 3.0) * ch;
    let rad = sanitize_f32(sticker.rotation_deg, 0.0, -3600.0, 3600.0).to_radians();
    let cos_r = rad.cos();
    let sin_r = rad.sin();
    let opacity = sanitize_f32(sticker.opacity, 1.0, 0.0, 1.0);

    let (prepared, hx, hy) =
        PreparedSticker::build(sticker.kind, sticker.thickness, sticker.curve);

    let outline_r = if sticker.outline_enabled {
        (sanitize_f32(sticker.outline_width, 5.0, 0.0, 64.0) * scale).clamp(0.0, 64.0)
    } else {
        0.0
    };
    let glow_r = if sticker.glow_enabled && sticker.glow_intensity > 0.005 {
        (sanitize_f32(sticker.glow_radius, 14.0, 0.0, 96.0) * scale).clamp(0.0, 96.0)
    } else {
        0.0
    };
    let shadow_r = if sticker.shadow_enabled && sticker.shadow_opacity > 0.005 {
        (sanitize_f32(sticker.shadow_blur, 14.0, 0.0, 96.0) * scale).clamp(0.0, 96.0)
    } else {
        0.0
    };
    let shadow_oy = if sticker.shadow_enabled && sticker.shadow_opacity > 0.005 {
        (8.0 * scale).round()
    } else {
        0.0
    };

    let effect_pad = (outline_r.ceil()
        + (glow_r * 2.8).max(shadow_r * 2.6 + shadow_oy.abs())
        + 6.0)
        .ceil();

    let rx_half = (hx * size_px) * cos_r.abs() + (hy * size_px) * sin_r.abs();
    let ry_half = (hx * size_px) * sin_r.abs() + (hy * size_px) * cos_r.abs();

    let bx0 = ((cx - rx_half - effect_pad).floor() as i32).max(0);
    let by0 = ((cy - ry_half - effect_pad).floor() as i32).max(0);
    let bx1 = ((cx + rx_half + effect_pad).ceil() as i32).min(cw_i);
    let by1 = ((cy + ry_half + effect_pad).ceil() as i32).min(ch_i);
    if bx1 <= bx0 || by1 <= by0 {
        return None;
    }

    let bw = (bx1 - bx0) as usize;
    let bh = (by1 - by0) as usize;
    let n = bw * bh;

    // 1. Rasterize razor-sharp anti-aliased SDF directly in screen-space rotated coords
    let mut shape_alpha = vec![0.0f32; n];
    let mut shape_grad = vec![0.0f32; n];
    let mut shape_inner = vec![0.0f32; n];
    let inv_size = 1.0 / size_px;
    let flip_x = sticker.flip_x;

    let reject_hx = hx + 2.0 * inv_size;
    let reject_hy = hy + 2.0 * inv_size;

    shape_alpha
        .par_chunks_mut(bw)
        .zip(shape_grad.par_chunks_mut(bw))
        .zip(shape_inner.par_chunks_mut(bw))
        .enumerate()
        .for_each(|(ly, ((arow, grow), irow))| {
            let py = (by0 + ly as i32) as f32 + 0.5;
            let dy = py - cy;
            for lx in 0..bw {
                let px = (bx0 + lx as i32) as f32 + 0.5;
                let dx = px - cx;
                let rx = dx * cos_r + dy * sin_r;
                let ry = -dx * sin_r + dy * cos_r;
                let ux = if flip_x { -rx } else { rx } * inv_size;
                let uy = ry * inv_size;
                if ux.abs() > reject_hx || uy.abs() > reject_hy {
                    continue;
                }

                let (sdf_norm, gt) = prepared.eval(ux, uy);
                let dist_px = sdf_norm * size_px;
                let cov = (0.55 - dist_px).clamp(0.0, 1.0);
                arow[lx] = cov;
                grow[lx] = gt;
                // Normalized inner depth for subtle studio highlight sheen
                irow[lx] = (-dist_px / (size_px * 0.08).max(2.0)).clamp(0.0, 1.0);
            }
        });

    // Compute tight normalized bounding box of actual ink for canvas hit-testing
    let mut ink_min_x = bw;
    let mut ink_max_x = 0usize;
    let mut ink_min_y = bh;
    let mut ink_max_y = 0usize;
    for ly in 0..bh {
        let row = &shape_alpha[ly * bw..(ly + 1) * bw];
        for (lx, &a) in row.iter().enumerate() {
            if a > 0.12 {
                if lx < ink_min_x {
                    ink_min_x = lx;
                }
                if lx > ink_max_x {
                    ink_max_x = lx;
                }
                if ly < ink_min_y {
                    ink_min_y = ly;
                }
                if ly > ink_max_y {
                    ink_max_y = ly;
                }
            }
        }
    }

    let bounds = if ink_min_x <= ink_max_x && ink_min_y <= ink_max_y {
        let out_pad = outline_r;
        [
            (((bx0 + ink_min_x as i32) as f32 - out_pad) / cw).clamp(0.0, 1.0),
            (((by0 + ink_min_y as i32) as f32 - out_pad) / ch).clamp(0.0, 1.0),
            (((bx0 + ink_max_x as i32 + 1) as f32 + out_pad) / cw).clamp(0.0, 1.0),
            (((by0 + ink_max_y as i32 + 1) as f32 + out_pad) / ch).clamp(0.0, 1.0),
        ]
    } else {
        [
            ((cx - rx_half) / cw).clamp(0.0, 1.0),
            ((cy - ry_half) / ch).clamp(0.0, 1.0),
            ((cx + rx_half) / cw).clamp(0.0, 1.0),
            ((cy + ry_half) / ch).clamp(0.0, 1.0),
        ]
    };

    // 2. Optional crisp rounded outline via circular dilation
    let outline_alpha = if sticker.outline_enabled && outline_r >= 0.4 {
        Some(dilate_circle(&shape_alpha, bw, bh, outline_r))
    } else {
        None
    };

    let union_mask = outline_alpha.as_ref().unwrap_or(&shape_alpha);

    // Local premultiplied RGBA buffer (rgb in 0..255*a, a in 0..1)
    let mut out_rgba = vec![0.0f32; n * 4];

    // 3A. Optional Outer Glow
    if sticker.glow_enabled && sticker.glow_intensity > 0.005 {
        let mut glow_buf = union_mask.clone();
        gaussian_blur_f32_channel(&mut glow_buf, bw, bh, glow_r.max(0.8));
        let gc0 = sticker.glow_color[0] as f32;
        let gc1 = sticker.glow_color[1] as f32;
        let gc2 = sticker.glow_color[2] as f32;
        let g_pow = sanitize_f32(sticker.glow_intensity, 0.6, 0.0, 2.0);
        for i in 0..n {
            let g0 = glow_buf[i];
            if g0 <= 0.001 {
                continue;
            }
            let a = (1.0 - (1.0 - g0.clamp(0.0, 1.0)).powf(g_pow)).clamp(0.0, 1.0);
            if a > 0.001 {
                let idx = i * 4;
                let inv = 1.0 - a;
                out_rgba[idx] = gc0 * a + out_rgba[idx] * inv;
                out_rgba[idx + 1] = gc1 * a + out_rgba[idx + 1] * inv;
                out_rgba[idx + 2] = gc2 * a + out_rgba[idx + 2] * inv;
                out_rgba[idx + 3] = (a + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
            }
        }
    }

    // 3B. Optional Soft Drop Shadow
    if sticker.shadow_enabled && sticker.shadow_opacity > 0.005 {
        let mut sh_buf = shift_channel_f32(union_mask, bw, bh, 0.0, shadow_oy);
        if shadow_r > 0.4 {
            gaussian_blur_f32_channel(&mut sh_buf, bw, bh, shadow_r);
        }
        let sop = sanitize_f32(sticker.shadow_opacity, 0.6, 0.0, 1.0);
        for i in 0..n {
            let a = (sh_buf[i] * sop).clamp(0.0, 1.0);
            if a > 0.001 {
                let idx = i * 4;
                let inv = 1.0 - a;
                out_rgba[idx] *= inv;
                out_rgba[idx + 1] *= inv;
                out_rgba[idx + 2] *= inv;
                out_rgba[idx + 3] = (a + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
            }
        }
    }

    // 3C. Optional Outline Layer
    if let Some(ref oa) = outline_alpha {
        let oc0 = sticker.outline_color[0] as f32;
        let oc1 = sticker.outline_color[1] as f32;
        let oc2 = sticker.outline_color[2] as f32;
        for i in 0..n {
            let a = oa[i];
            if a > 0.001 {
                let idx = i * 4;
                let inv = 1.0 - a;
                out_rgba[idx] = oc0 * a + out_rgba[idx] * inv;
                out_rgba[idx + 1] = oc1 * a + out_rgba[idx + 1] * inv;
                out_rgba[idx + 2] = oc2 * a + out_rgba[idx + 2] * inv;
                out_rgba[idx + 3] = (a + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
            }
        }
    }

    // 3D. Crisp Gradient / Solid Fill with subtle inner sheen
    let c0 = sticker.color;
    let c1 = sticker.color_end;
    let use_grad = sticker.use_gradient;
    for i in 0..n {
        let a = shape_alpha[i];
        if a <= 0.001 {
            continue;
        }
        let rgb = if use_grad {
            lerp_rgb(c0, c1, shape_grad[i])
        } else {
            c0
        };
        let sheen = shape_inner[i] * (1.0 - shape_grad[i] * 0.5) * 0.14;
        let fr = (rgb[0] as f32 + (255.0 - rgb[0] as f32) * sheen).clamp(0.0, 255.0);
        let fg = (rgb[1] as f32 + (255.0 - rgb[1] as f32) * sheen).clamp(0.0, 255.0);
        let fb = (rgb[2] as f32 + (255.0 - rgb[2] as f32) * sheen).clamp(0.0, 255.0);

        let idx = i * 4;
        let inv = 1.0 - a;
        out_rgba[idx] = fr * a + out_rgba[idx] * inv;
        out_rgba[idx + 1] = fg * a + out_rgba[idx + 1] * inv;
        out_rgba[idx + 2] = fb * a + out_rgba[idx + 2] * inv;
        out_rgba[idx + 3] = (a + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
    }

    // 4. Composite onto canvas with exact Paint.NET BlendMode & Opacity
    let cw_u = canvas.width() as usize;
    let blend = sticker.blend_mode;
    let dst_slice = &mut canvas.as_mut()[(by0 as usize) * cw_u * 4..(by1 as usize) * cw_u * 4];

    dst_slice
        .par_chunks_mut(cw_u * 4)
        .enumerate()
        .for_each(|(ly, dst_row)| {
            let src_row_off = ly * bw;
            for lx in 0..bw {
                let si = (src_row_off + lx) * 4;
                let a0 = out_rgba[si + 3];
                let a = a0 * opacity;
                if a <= 0.001 {
                    continue;
                }
                let inv_a0 = 1.0 / a0.max(1e-4);
                let sr = (out_rgba[si] * inv_a0).clamp(0.0, 255.0);
                let sg = (out_rgba[si + 1] * inv_a0).clamp(0.0, 255.0);
                let sb = (out_rgba[si + 2] * inv_a0).clamp(0.0, 255.0);

                let di = (bx0 as usize + lx) * 4;
                let (or, og, ob) = blend_straight(
                    sr,
                    sg,
                    sb,
                    a,
                    dst_row[di] as f32,
                    dst_row[di + 1] as f32,
                    dst_row[di + 2] as f32,
                    blend,
                );
                dst_row[di] = or.clamp(0.0, 255.0) as u8;
                dst_row[di + 1] = og.clamp(0.0, 255.0) as u8;
                dst_row[di + 2] = ob.clamp(0.0, 255.0) as u8;
            }
        });

    Some(bounds)
}
