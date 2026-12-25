use crate::fonts::FontLibrary;
use crate::model::{
    BlendMode, BlurSettings, ColorGradeSettings, FrameSettings, LayerRef, LightingSettings,
    MaskBrushStroke, OuterRimMode, OverlayLayer, ParticleSettings, PostFxSettings, TextAlign,
    TextLayer, ThumbnailProject,
};
use image::RgbaImage;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundKind {
    Text,
    Overlay,
    Sticker,
}

/// Bounding box in normalized canvas coordinates [0..1] for direct canvas hit-testing.
#[derive(Debug, Clone, Copy)]
pub struct LayerBounds {
    pub id: u64,
    pub kind: BoundKind,
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

#[inline]
fn f32_bits(v: f32) -> u32 {
    if v == 0.0 {
        0.0f32.to_bits()
    } else {
        v.to_bits()
    }
}

#[inline]
fn align_tag(a: TextAlign) -> u8 {
    match a {
        TextAlign::Left => 0,
        TextAlign::Center => 1,
        TextAlign::Right => 2,
    }
}

#[derive(Debug, Clone, PartialEq)]
struct BgCacheKey {
    w: u32,
    h: u32,
    bg_version: u64,
    has_source_bg: bool,
    bg_visible: bool,
    bg_solid_color: [u8; 3],
    include_frame: bool,
    blur: BlurSettings,
    grade: ColorGradeSettings,
    frame: FrameSettings,
    lighting: LightingSettings,
    back_particles: Option<ParticleSettings>,
    post_fx: PostFxSettings,
    interactive: bool,
    strokes: Vec<MaskBrushStroke>,
    effective_samples: u32,
}

#[derive(Debug, Clone, PartialEq)]
struct SharpBaseKey {
    w: u32,
    h: u32,
    bg_version: u64,
    has_source_bg: bool,
    grade: ColorGradeSettings,
}

#[derive(Debug, Clone, PartialEq)]
struct ZoomBlurKey {
    base: SharpBaseKey,
    zoom_blur_bits: u32,
    center_x_bits: u32,
    center_y_bits: u32,
    effective_samples: u32,
}

#[derive(Debug, Clone, PartialEq)]
struct RadialBlurKey {
    zoom: ZoomBlurKey,
    radial_blur_deg_bits: u32,
    center_x_bits: u32,
    center_y_bits: u32,
    effective_samples: u32,
}

#[derive(Debug, Clone, PartialEq)]
struct Stage1BlurKey {
    radial: RadialBlurKey,
    gaussian_blur_bits: u32,
    center_sharp_radius_bits: u32,
    center_sharp_feather_bits: u32,
    center_x_bits: u32,
    center_y_bits: u32,
    strokes: Vec<MaskBrushStroke>,
}

#[derive(Debug, Clone, PartialEq)]
struct Stage1FxKey {
    w: u32,
    h: u32,
    bg_visible: bool,
    bg_solid_color: [u8; 3],
    blur: Option<Stage1BlurKey>,
    lighting: Option<LightingSettings>,
    back_particles: Option<ParticleSettings>,
    post_fx: Option<PostFxSettings>,
    interactive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OverlayProcessKey {
    path: String,
    flip_x: bool,
    remove_bg_enabled: bool,
    remove_bg_tolerance_bits: u32,
    remove_bg_feather_bits: u32,
    stroke_enabled: bool,
    stroke_color: [u8; 3],
    stroke_width_bits: u32,
    ov_scale_bits: u32,
    brightness_bits: u32,
    contrast_bits: u32,
    saturation_bits: u32,
    scale_bits: u32,
}

#[derive(Debug, Clone, PartialEq)]
struct RimCacheKey {
    w: u32,
    h: u32,
    bg_version: u64,
    has_source_bg: bool,
    rim_grade: ColorGradeSettings,
    rim_mode: OuterRimMode,
    rim_blur_bits: u32,
}

#[derive(Debug, Clone, PartialEq)]
struct BorderMaskKey {
    w: u32,
    h: u32,
    mx: u32,
    my: u32,
    border_thickness_bits: u32,
    border_shadow_blur_bits: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TextCacheKey {
    text_id: u64,
    text: String,
    font_name: String,
    font_size_bits: u32,
    align: u8,
    letter_spacing_bits: u32,
    line_height_bits: u32,
    use_gradient: bool,
    color_start: [u8; 3],
    color_mid: Option<[u8; 3]>,
    color_end: [u8; 3],
    angle_deg_bits: u32,
    shadow_enabled: bool,
    shadow_color: [u8; 3],
    shadow_offset_x_bits: u32,
    shadow_offset_y_bits: u32,
    shadow_blur_bits: u32,
    shadow_opacity_bits: u32,
    glow_enabled: bool,
    glow_match_text: bool,
    glow_color: [u8; 3],
    glow_radius_bits: u32,
    glow_intensity_bits: u32,
    outline_enabled: bool,
    outline_color: [u8; 3],
    outline_width_bits: u32,
    extrude_enabled: bool,
    extrude_depth_bits: u32,
    extrude_angle_deg_bits: u32,
    extrude_auto_color: bool,
    extrude_color_top: [u8; 3],
    extrude_color_bottom: [u8; 3],
    bevel_enabled: bool,
    bevel_strength_bits: u32,
    bg_box_enabled: bool,
    bg_box_color: [u8; 3],
    bg_box_opacity_bits: u32,
    bg_box_pad_x_bits: u32,
    bg_box_pad_y_bits: u32,
    bg_box_radius_bits: u32,
    uppercase: bool,
    arc_bend_bits: u32,
    skew_deg_bits: u32,
    metallic_sheen_bits: u32,
    outer_stroke_enabled: bool,
    outer_stroke_color: [u8; 3],
    outer_stroke_width_bits: u32,
    scale_bits: u32,
}

struct CachedTextSprite {
    buf_w: usize,
    buf_h: usize,
    ink_w: usize,
    ink_h: usize,
    pad: usize,
    extra_pad_x: f32,
    extra_pad_y: f32,
    out_rgba: Vec<f32>,
}

pub struct RenderEngine {
    // Full Stage-1 final cache (instant hit when dragging text/overlays)
    bg_cache_key: Option<BgCacheKey>,
    bg_cache_img: Option<RgbaImage>,

    // Granular Stage-1 sub-caches
    placeholder_cache: Option<((u32, u32), Arc<RgbaImage>)>,
    sharp_base_cache: Option<(SharpBaseKey, Arc<RgbaImage>)>,
    zoom_blur_cache: Option<(ZoomBlurKey, Arc<RgbaImage>)>,
    radial_blur_cache: Option<(RadialBlurKey, Arc<RgbaImage>)>,
    stage1_blur_cache: Option<(Stage1BlurKey, Arc<RgbaImage>)>,
    stage1_fx_cache: Option<(Stage1FxKey, Arc<RgbaImage>)>,
    rim_cache: Option<(RimCacheKey, Option<Arc<RgbaImage>>)>,
    border_mask_cache: Option<(BorderMaskKey, Arc<(Vec<f32>, f32)>)>,

    // Stage-2 caches
    text_raster_cache: HashMap<TextCacheKey, CachedTextSprite>,
    overlay_cache: HashMap<String, RgbaImage>,
    overlay_processed_cache: HashMap<OverlayProcessKey, Arc<RgbaImage>>,
}

impl RenderEngine {
    pub fn new() -> Self {
        Self {
            bg_cache_key: None,
            bg_cache_img: None,
            placeholder_cache: None,
            sharp_base_cache: None,
            zoom_blur_cache: None,
            radial_blur_cache: None,
            stage1_blur_cache: None,
            stage1_fx_cache: None,
            rim_cache: None,
            border_mask_cache: None,
            text_raster_cache: HashMap::new(),
            overlay_cache: HashMap::new(),
            overlay_processed_cache: HashMap::new(),
        }
    }

    pub fn invalidate_bg_cache(&mut self) {
        self.bg_cache_key = None;
        self.bg_cache_img = None;
        self.placeholder_cache = None;
        self.sharp_base_cache = None;
        self.zoom_blur_cache = None;
        self.radial_blur_cache = None;
        self.stage1_blur_cache = None;
        self.stage1_fx_cache = None;
        self.rim_cache = None;
        self.border_mask_cache = None;
    }

    pub fn overlay_image(&self, path: &str) -> Option<&RgbaImage> {
        self.overlay_cache.get(path)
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
        self.render_ex(project, source_bg, bg_version, fonts, w, h, use_cache, false)
    }

    /// Extended render supporting `interactive` mode (lower blur sample cap while dragging sliders).
    pub fn render_ex(
        &mut self,
        project: &ThumbnailProject,
        source_bg: Option<&RgbaImage>,
        bg_version: u64,
        fonts: &mut FontLibrary,
        w: u32,
        h: u32,
        use_cache: bool,
        interactive: bool,
    ) -> (RgbaImage, Vec<LayerBounds>) {
        if w == 0 || h == 0 {
            return (RgbaImage::new(w, h), Vec::new());
        }

        let scale = h as f32 / 1080.0;
        let effective_samples = if interactive {
            project.blur.quality_samples.min(8).clamp(6, 8)
        } else {
            project.blur.quality_samples.clamp(8, 64)
        };

        let order = project.resolved_layer_order();
        let frame_at_bottom =
            project.frame.enabled && order.first() == Some(&LayerRef::BorderFrame);

        // Stage 1: Background + Grade + Blurs + Sharp Mask + Lighting/Back Particles/Post-FX (+ Inset Frame when BorderFrame sits at bottom)
        let mut canvas = if use_cache {
            self.build_stage1_cached(
                project,
                source_bg,
                bg_version,
                w,
                h,
                scale,
                effective_samples,
                frame_at_bottom,
                interactive,
            )
        } else {
            build_stage1_uncached(
                project,
                source_bg,
                w,
                h,
                scale,
                effective_samples,
                frame_at_bottom,
                interactive,
            )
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

        // Stage 2: Composite every layer in exact bottom-to-top `layer_order`
        for &lref in &order {
            match lref {
                LayerRef::BorderFrame => {
                    if project.frame.enabled && !frame_at_bottom {
                        if use_cache {
                            self.apply_frame_cached(
                                &mut canvas,
                                project,
                                source_bg,
                                bg_version,
                                w,
                                h,
                                scale,
                            );
                        } else {
                            apply_frame_uncached(&mut canvas, project, source_bg, w, h, scale);
                        }
                    }
                }
                LayerRef::Overlay(id) => {
                    if let Some(ov) = project.overlays.iter().find(|o| o.id == id) {
                        if ov.visible {
                            if let Some(raw_src) = self.overlay_cache.get(&ov.path) {
                                let processed_arc: Option<Arc<RgbaImage>> =
                                    if overlay_needs_preprocess(ov) {
                                        if use_cache {
                                            let pkey = make_overlay_process_key(ov, scale);
                                            if !self.overlay_processed_cache.contains_key(&pkey) {
                                                let processed = Arc::new(
                                                    crate::fx::preprocess_overlay(
                                                        raw_src, ov, scale,
                                                    ),
                                                );
                                                if self.overlay_processed_cache.len() >= 16 {
                                                    self.overlay_processed_cache.clear();
                                                }
                                                self.overlay_processed_cache
                                                    .insert(pkey.clone(), processed);
                                            }
                                            self.overlay_processed_cache
                                                .get(&pkey)
                                                .map(Arc::clone)
                                        } else {
                                            Some(Arc::new(crate::fx::preprocess_overlay(
                                                raw_src, ov, scale,
                                            )))
                                        }
                                    } else {
                                        None
                                    };
                                let src_ref = processed_arc.as_deref().unwrap_or(raw_src);
                                if let Some(b) = composite_overlay(&mut canvas, src_ref, ov, scale)
                                {
                                    bounds.push(b);
                                }
                            }
                        }
                    }
                }
                LayerRef::Sticker(id) => {
                    if let Some(st) = project.stickers.iter().find(|s| s.id == id) {
                        if st.visible {
                            if let Some([min_x, min_y, max_x, max_y]) =
                                crate::fx::composite_sticker(&mut canvas, st, scale)
                            {
                                bounds.push(LayerBounds {
                                    id: st.id,
                                    kind: BoundKind::Sticker,
                                    min_x: min_x.clamp(0.0, 1.0),
                                    min_y: min_y.clamp(0.0, 1.0),
                                    max_x: max_x.clamp(0.0, 1.0),
                                    max_y: max_y.clamp(0.0, 1.0),
                                });
                            }
                        }
                    }
                }
                LayerRef::Text(id) => {
                    if let Some(text) = project.texts.iter().find(|t| t.id == id) {
                        if text.visible && !text.text.trim().is_empty() {
                            if use_cache {
                                let key = make_text_cache_key(text, scale);
                                if !self.text_raster_cache.contains_key(&key) {
                                    if let Some(font) = fonts.load_font(&text.font_name) {
                                        if let Some(sprite) =
                                            rasterize_text_sprite(text, &font, scale)
                                        {
                                            if self.text_raster_cache.len() >= 24 {
                                                self.text_raster_cache.clear();
                                            }
                                            self.text_raster_cache.insert(key.clone(), sprite);
                                        }
                                    }
                                }
                                if let Some(sprite) = self.text_raster_cache.get(&key) {
                                    bounds.push(composite_text_sprite(&mut canvas, text, sprite));
                                }
                            } else if let Some(font) = fonts.load_font(&text.font_name) {
                                if let Some(sprite) = rasterize_text_sprite(text, &font, scale) {
                                    bounds.push(composite_text_sprite(&mut canvas, text, &sprite));
                                }
                            }
                        }
                    }
                }
            }
        }

        // Front Particles (rendered in front of all text/overlays/stickers)
        if project.particles.is_active() && project.particles.in_front_of_text {
            crate::fx::apply_particles(&mut canvas, &project.particles, scale);
        }

        (canvas, bounds)
    }

    fn get_placeholder(&mut self, w: u32, h: u32) -> Arc<RgbaImage> {
        if let Some(((cw, ch), ref img)) = self.placeholder_cache {
            if cw == w && ch == h {
                return Arc::clone(img);
            }
        }
        let img = Arc::new(make_placeholder_bg(w, h));
        self.placeholder_cache = Some(((w, h), Arc::clone(&img)));
        img
    }

    #[allow(clippy::too_many_arguments)]
    fn build_stage1_cached(
        &mut self,
        project: &ThumbnailProject,
        source_bg: Option<&RgbaImage>,
        bg_version: u64,
        w: u32,
        h: u32,
        scale: f32,
        effective_samples: u32,
        include_frame: bool,
        interactive: bool,
    ) -> RgbaImage {
        let has_source_bg = source_bg.is_some();
        let back_particles = if project.particles.is_active() && !project.particles.in_front_of_text
        {
            Some(project.particles.clone())
        } else {
            None
        };

        // Fast path: full Stage-1 cache hit (e.g. dragging text, stickers, or overlays)
        let full_key = BgCacheKey {
            w,
            h,
            bg_version,
            has_source_bg,
            bg_visible: project.bg_visible,
            bg_solid_color: project.bg_solid_color,
            include_frame,
            blur: project.blur.clone(),
            grade: project.grade.clone(),
            frame: project.frame.clone(),
            lighting: project.lighting.clone(),
            back_particles: back_particles.clone(),
            post_fx: project.post_fx.clone(),
            interactive,
            strokes: project.sharp_strokes.clone(),
            effective_samples,
        };
        if self.bg_cache_key.as_ref() == Some(&full_key) {
            if let Some(ref img) = self.bg_cache_img {
                return img.clone();
            }
        }

        let (base_img, stage1_blur_key_opt): (Arc<RgbaImage>, Option<Stage1BlurKey>) =
            if !project.bg_visible {
                (Arc::new(make_solid_bg(w, h, project.bg_solid_color)), None)
            } else {
                // Stage 1A: sharp_base_cache (w, h, bg_version, grade)
                let sharp_key = SharpBaseKey {
                    w,
                    h,
                    bg_version,
                    has_source_bg,
                    grade: project.grade.clone(),
                };
                let sharp_base: Arc<RgbaImage> = match self.sharp_base_cache {
                    Some((ref k, ref img)) if *k == sharp_key => Arc::clone(img),
                    _ => {
                        let ph;
                        let src_ref = match source_bg {
                            Some(s) => s,
                            None => {
                                ph = self.get_placeholder(w, h);
                                ph.as_ref()
                            }
                        };
                        let img = Arc::new(fit_and_grade_bg(src_ref, w, h, &project.grade));
                        self.sharp_base_cache = Some((sharp_key.clone(), Arc::clone(&img)));
                        img
                    }
                };

                // Stage 1B: zoom_blur_cache
                let zoom_active = project.blur.zoom_blur > 0.25;
                let zoom_key = ZoomBlurKey {
                    base: sharp_key,
                    zoom_blur_bits: if zoom_active {
                        f32_bits(project.blur.zoom_blur)
                    } else {
                        0
                    },
                    center_x_bits: if zoom_active {
                        f32_bits(project.blur.center_x)
                    } else {
                        0
                    },
                    center_y_bits: if zoom_active {
                        f32_bits(project.blur.center_y)
                    } else {
                        0
                    },
                    effective_samples: if zoom_active { effective_samples } else { 0 },
                };
                let after_zoom: Arc<RgbaImage> = if !zoom_active {
                    Arc::clone(&sharp_base)
                } else {
                    match self.zoom_blur_cache {
                        Some((ref k, ref img)) if *k == zoom_key => Arc::clone(img),
                        _ => {
                            let img = Arc::new(apply_zoom_blur(
                                &sharp_base,
                                project.blur.zoom_blur,
                                project.blur.center_x,
                                project.blur.center_y,
                                effective_samples,
                            ));
                            self.zoom_blur_cache = Some((zoom_key.clone(), Arc::clone(&img)));
                            img
                        }
                    }
                };

                // Stage 1C: radial_blur_cache
                let radial_active = project.blur.radial_blur_deg > 0.05;
                let radial_key = RadialBlurKey {
                    zoom: zoom_key,
                    radial_blur_deg_bits: if radial_active {
                        f32_bits(project.blur.radial_blur_deg)
                    } else {
                        0
                    },
                    center_x_bits: if radial_active {
                        f32_bits(project.blur.center_x)
                    } else {
                        0
                    },
                    center_y_bits: if radial_active {
                        f32_bits(project.blur.center_y)
                    } else {
                        0
                    },
                    effective_samples: if radial_active { effective_samples } else { 0 },
                };
                let after_radial: Arc<RgbaImage> = if !radial_active {
                    Arc::clone(&after_zoom)
                } else {
                    match self.radial_blur_cache {
                        Some((ref k, ref img)) if *k == radial_key => Arc::clone(img),
                        _ => {
                            let img = Arc::new(apply_radial_blur(
                                &after_zoom,
                                project.blur.radial_blur_deg,
                                project.blur.center_x,
                                project.blur.center_y,
                                effective_samples,
                            ));
                            self.radial_blur_cache = Some((radial_key.clone(), Arc::clone(&img)));
                            img
                        }
                    }
                };

                // Stage 1D: stage1_blur_cache (Gaussian blur + sharp center/strokes cutout)
                let gauss_active = project.blur.gaussian_blur > 0.1;
                let center_mask_active = project.blur.center_sharp_radius > 0.005;
                let sharp_mask_active = center_mask_active || !project.sharp_strokes.is_empty();
                let stage1_blur_key = Stage1BlurKey {
                    radial: radial_key,
                    gaussian_blur_bits: if gauss_active {
                        f32_bits(project.blur.gaussian_blur)
                    } else {
                        0
                    },
                    center_sharp_radius_bits: if center_mask_active {
                        f32_bits(project.blur.center_sharp_radius)
                    } else {
                        0
                    },
                    center_sharp_feather_bits: if center_mask_active {
                        f32_bits(project.blur.center_sharp_feather)
                    } else {
                        0
                    },
                    center_x_bits: if center_mask_active {
                        f32_bits(project.blur.center_x)
                    } else {
                        0
                    },
                    center_y_bits: if center_mask_active {
                        f32_bits(project.blur.center_y)
                    } else {
                        0
                    },
                    strokes: project.sharp_strokes.clone(),
                };
                let stage1_blur: Arc<RgbaImage> = if !gauss_active && !sharp_mask_active {
                    Arc::clone(&after_radial)
                } else {
                    match self.stage1_blur_cache {
                        Some((ref k, ref img)) if *k == stage1_blur_key => Arc::clone(img),
                        _ => {
                            let mut blurred = if gauss_active {
                                let radius = (project.blur.gaussian_blur * scale).max(0.5);
                                gaussian_blur_rgba(&after_radial, radius)
                            } else {
                                (*after_radial).clone()
                            };
                            if sharp_mask_active {
                                apply_sharp_mask(
                                    &mut blurred,
                                    &sharp_base,
                                    &project.blur,
                                    &project.sharp_strokes,
                                );
                            }
                            let img = Arc::new(blurred);
                            self.stage1_blur_cache =
                                Some((stage1_blur_key.clone(), Arc::clone(&img)));
                            img
                        }
                    }
                };
                (stage1_blur, Some(stage1_blur_key))
            };

        // Stage 1D2: Cinema Lighting + Back Particles + Post-FX (before BorderFrame so frame stays crisp)
        let lighting_active = project.lighting.is_active();
        let back_particles_active = back_particles.is_some();
        let post_fx_active = project.post_fx.is_active();

        let mut canvas = if !lighting_active && !back_particles_active && !post_fx_active {
            Arc::try_unwrap(base_img).unwrap_or_else(|a| (*a).clone())
        } else {
            let fx_key = Stage1FxKey {
                w,
                h,
                bg_visible: project.bg_visible,
                bg_solid_color: if project.bg_visible {
                    [0, 0, 0]
                } else {
                    project.bg_solid_color
                },
                blur: stage1_blur_key_opt,
                lighting: if lighting_active {
                    Some(project.lighting.clone())
                } else {
                    None
                },
                back_particles: back_particles.clone(),
                post_fx: if post_fx_active {
                    Some(project.post_fx.clone())
                } else {
                    None
                },
                interactive: post_fx_active && interactive,
            };
            let after_fx: Arc<RgbaImage> = match self.stage1_fx_cache {
                Some((ref k, ref img)) if *k == fx_key => Arc::clone(img),
                _ => {
                    let mut img = Arc::try_unwrap(base_img).unwrap_or_else(|a| (*a).clone());
                    if lighting_active {
                        crate::fx::apply_lighting(&mut img, &project.lighting);
                    }
                    if let Some(ref bp) = back_particles {
                        crate::fx::apply_particles(&mut img, bp, scale);
                    }
                    if post_fx_active {
                        crate::fx::apply_post_fx(&mut img, &project.post_fx, scale, interactive);
                    }
                    let arc = Arc::new(img);
                    self.stage1_fx_cache = Some((fx_key, Arc::clone(&arc)));
                    arc
                }
            };
            (*after_fx).clone()
        };

        // Stage 1E & 1F: Signature Inset Frame (only baked into Stage-1 cache when BorderFrame is at bottom)
        if include_frame && project.frame.enabled {
            self.apply_frame_cached(&mut canvas, project, source_bg, bg_version, w, h, scale);
        }

        self.bg_cache_key = Some(full_key);
        self.bg_cache_img = Some(canvas.clone());
        canvas
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_frame_cached(
        &mut self,
        canvas: &mut RgbaImage,
        project: &ThumbnailProject,
        source_bg: Option<&RgbaImage>,
        bg_version: u64,
        w: u32,
        h: u32,
        scale: f32,
    ) {
        let has_source_bg = source_bg.is_some();
        let mx = ((project.frame.margin_x * scale).round() as u32).min(w / 3);
        let my = ((project.frame.margin_y * scale).round() as u32).min(h / 3);
        if mx == 0 && my == 0 {
            return;
        }
        let rim_grade = make_rim_grade(&project.grade, &project.frame);
        let rim_blur_bits = if project.frame.rim_mode == OuterRimMode::LightlyBlurred {
            f32_bits(project.frame.rim_blur)
        } else {
            0
        };
        let rim_key = RimCacheKey {
            w,
            h,
            bg_version,
            has_source_bg,
            rim_grade: rim_grade.clone(),
            rim_mode: project.frame.rim_mode,
            rim_blur_bits,
        };
        let rim_opt: Option<Arc<RgbaImage>> = if !project.bg_visible {
            None
        } else {
            match self.rim_cache {
                Some((ref k, ref opt)) if *k == rim_key => opt.as_ref().map(Arc::clone),
                _ => {
                    let computed = if project.frame.rim_mode == OuterRimMode::SolidColor {
                        None
                    } else {
                        let ph;
                        let src_ref = match source_bg {
                            Some(s) => s,
                            None => {
                                ph = self.get_placeholder(w, h);
                                ph.as_ref()
                            }
                        };
                        compute_rim_image(src_ref, w, h, &rim_grade, &project.frame, scale)
                            .map(Arc::new)
                    };
                    self.rim_cache = Some((rim_key, computed.as_ref().map(Arc::clone)));
                    computed
                }
            }
        };

        let border_active =
            project.frame.border_opacity > 0.005 && project.frame.border_thickness > 0.1;
        let border_mask_arc: Option<Arc<(Vec<f32>, f32)>> = if border_active {
            let bkey = BorderMaskKey {
                w,
                h,
                mx,
                my,
                border_thickness_bits: f32_bits(project.frame.border_thickness),
                border_shadow_blur_bits: f32_bits(project.frame.border_shadow_blur),
            };
            match self.border_mask_cache {
                Some((ref k, ref arc)) if *k == bkey => Some(Arc::clone(arc)),
                _ => {
                    let computed = Arc::new(compute_border_mask(
                        w,
                        h,
                        mx,
                        my,
                        project.frame.border_thickness,
                        project.frame.border_shadow_blur,
                        scale,
                    ));
                    self.border_mask_cache = Some((bkey, Arc::clone(&computed)));
                    Some(computed)
                }
            }
        } else {
            None
        };

        let border_mask_ref = border_mask_arc
            .as_ref()
            .map(|arc| (arc.0.as_slice(), arc.1));
        apply_inset_frame_with_caches(
            canvas,
            rim_opt.as_deref(),
            border_mask_ref,
            &project.frame,
            mx,
            my,
            scale,
        );
    }
}

fn make_solid_bg(w: u32, h: u32, rgb: [u8; 3]) -> RgbaImage {
    let mut img = RgbaImage::new(w, h);
    for px in img.as_mut().chunks_exact_mut(4) {
        px[0] = rgb[0];
        px[1] = rgb[1];
        px[2] = rgb[2];
        px[3] = 255;
    }
    img
}

/// Generate a sleek dark synthetic background when no screenshot is loaded yet.
pub fn make_placeholder_bg(w: u32, h: u32) -> RgbaImage {
    let mut img = RgbaImage::new(w, h);
    if w == 0 || h == 0 {
        return img;
    }
    let wf = w as f32;
    let hf = h as f32;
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

fn make_rim_grade(grade: &ColorGradeSettings, frame: &FrameSettings) -> ColorGradeSettings {
    ColorGradeSettings {
        bg_zoom: grade.bg_zoom,
        bg_pan_x: grade.bg_pan_x,
        bg_pan_y: grade.bg_pan_y,
        brightness: grade.brightness + frame.rim_brightness,
        contrast: frame.rim_contrast,
        saturation: grade.saturation,
        darken: 0.0,
        vignette_strength: 0.0,
        vignette_softness: 0.5,
        bottom_fade: 0.0,
        bottom_fade_height: 0.42,
    }
}

fn compute_rim_image(
    src_ref: &RgbaImage,
    w: u32,
    h: u32,
    rim_grade: &ColorGradeSettings,
    frame: &FrameSettings,
    scale: f32,
) -> Option<RgbaImage> {
    match frame.rim_mode {
        OuterRimMode::SharpScreenshot => Some(fit_and_grade_bg(src_ref, w, h, rim_grade)),
        OuterRimMode::LightlyBlurred => {
            let rim_base = fit_and_grade_bg(src_ref, w, h, rim_grade);
            if frame.rim_blur > 0.1 {
                Some(gaussian_blur_rgba(&rim_base, (frame.rim_blur * scale).max(0.5)))
            } else {
                Some(rim_base)
            }
        }
        OuterRimMode::SolidColor => None,
    }
}

fn compute_border_mask(
    w: u32,
    h: u32,
    mx: u32,
    my: u32,
    border_thickness: f32,
    border_shadow_blur: f32,
    scale: f32,
) -> (Vec<f32>, f32) {
    let wu = w as usize;
    let hu = h as usize;
    let mut mask = vec![0.0f32; wu * hu];
    let half_t = (border_thickness * scale * 0.5).max(0.75);
    let left = mx as f32;
    let right = (w - mx) as f32;
    let top = my as f32;
    let bottom = (h - my) as f32;

    mask.par_chunks_mut(wu).enumerate().for_each(|(y, row)| {
        let yf = y as f32 + 0.5;
        let on_h_edge = (yf - top).abs() <= half_t || (yf - bottom).abs() <= half_t;
        let within_y = yf >= top - half_t && yf <= bottom + half_t;
        if !within_y {
            return;
        }
        for (x, cell) in row.iter_mut().enumerate() {
            let xf = x as f32 + 0.5;
            if xf < left - half_t || xf > right + half_t {
                continue;
            }
            let on_v_edge = (xf - left).abs() <= half_t || (xf - right).abs() <= half_t;
            if on_h_edge || on_v_edge {
                *cell = 1.0;
            }
        }
    });

    let blur_r = border_shadow_blur * scale;
    if blur_r > 0.4 {
        gaussian_blur_f32_channel(&mut mask, wu, hu, blur_r);
    }

    let max_v = mask
        .par_iter()
        .cloned()
        .reduce(|| 0.0f32, f32::max)
        .max(0.001);
    (mask, max_v)
}

#[allow(clippy::too_many_arguments)]
fn build_stage1_uncached(
    project: &ThumbnailProject,
    source_bg: Option<&RgbaImage>,
    w: u32,
    h: u32,
    scale: f32,
    samples: u32,
    include_frame: bool,
    interactive: bool,
) -> RgbaImage {
    let mut blurred = if !project.bg_visible {
        make_solid_bg(w, h, project.bg_solid_color)
    } else {
        let ph_opt = if source_bg.is_none() {
            Some(make_placeholder_bg(w, h))
        } else {
            None
        };
        let src_ref = source_bg.unwrap_or_else(|| ph_opt.as_ref().unwrap());
        let sharp_base = fit_and_grade_bg(src_ref, w, h, &project.grade);

        let mut b = sharp_base.clone();

        if project.blur.zoom_blur > 0.25 {
            b = apply_zoom_blur(
                &b,
                project.blur.zoom_blur,
                project.blur.center_x,
                project.blur.center_y,
                samples,
            );
        }

        if project.blur.radial_blur_deg > 0.05 {
            b = apply_radial_blur(
                &b,
                project.blur.radial_blur_deg,
                project.blur.center_x,
                project.blur.center_y,
                samples,
            );
        }

        if project.blur.gaussian_blur > 0.1 {
            let radius = (project.blur.gaussian_blur * scale).max(0.5);
            b = gaussian_blur_rgba(&b, radius);
        }

        if project.blur.center_sharp_radius > 0.005 || !project.sharp_strokes.is_empty() {
            apply_sharp_mask(&mut b, &sharp_base, &project.blur, &project.sharp_strokes);
        }
        b
    };

    if project.lighting.is_active() {
        crate::fx::apply_lighting(&mut blurred, &project.lighting);
    }
    if project.particles.is_active() && !project.particles.in_front_of_text {
        crate::fx::apply_particles(&mut blurred, &project.particles, scale);
    }
    if project.post_fx.is_active() {
        crate::fx::apply_post_fx(&mut blurred, &project.post_fx, scale, interactive);
    }

    if include_frame && project.frame.enabled {
        apply_frame_uncached(&mut blurred, project, source_bg, w, h, scale);
    }

    blurred
}

fn apply_frame_uncached(
    canvas: &mut RgbaImage,
    project: &ThumbnailProject,
    source_bg: Option<&RgbaImage>,
    w: u32,
    h: u32,
    scale: f32,
) {
    let mx = ((project.frame.margin_x * scale).round() as u32).min(w / 3);
    let my = ((project.frame.margin_y * scale).round() as u32).min(h / 3);
    if mx == 0 && my == 0 {
        return;
    }
    let rim_src = if !project.bg_visible {
        None
    } else {
        let ph_opt = if source_bg.is_none() {
            Some(make_placeholder_bg(w, h))
        } else {
            None
        };
        let src_ref = source_bg.unwrap_or_else(|| ph_opt.as_ref().unwrap());
        let rim_grade = make_rim_grade(&project.grade, &project.frame);
        compute_rim_image(src_ref, w, h, &rim_grade, &project.frame, scale)
    };
    let border_mask =
        if project.frame.border_opacity > 0.005 && project.frame.border_thickness > 0.1 {
            Some(compute_border_mask(
                w,
                h,
                mx,
                my,
                project.frame.border_thickness,
                project.frame.border_shadow_blur,
                scale,
            ))
        } else {
            None
        };
    let border_mask_ref = border_mask.as_ref().map(|(m, mv)| (m.as_slice(), *mv));
    apply_inset_frame_with_caches(
        canvas,
        rim_src.as_ref(),
        border_mask_ref,
        &project.frame,
        mx,
        my,
        scale,
    );
}

fn fit_and_grade_bg(
    src: &RgbaImage,
    dst_w: u32,
    dst_h: u32,
    grade: &ColorGradeSettings,
) -> RgbaImage {
    let mut out = RgbaImage::new(dst_w, dst_h);
    if dst_w == 0 || dst_h == 0 || src.width() == 0 || src.height() == 0 {
        return out;
    }

    let sw = src.width() as f32;
    let sh = src.height() as f32;
    let dw = dst_w as f32;
    let dh = dst_h as f32;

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

    let vig_str = grade.vignette_strength.clamp(0.0, 1.0);
    let vig_soft = grade.vignette_softness.clamp(0.15, 1.5);
    let bottom_fade = grade.bottom_fade.clamp(0.0, 0.95);
    let bottom_fade_start = (1.0 - grade.bottom_fade_height.clamp(0.15, 0.90)).clamp(0.0, 0.95);
    let dark_mul = (1.0 - grade.darken.clamp(0.0, 0.85)).max(0.05);
    let inv_255 = 1.0 / 255.0;

    out.as_mut()
        .par_chunks_mut((dst_w as usize) * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let sy = src_cy + (yf - dst_cy) * inv_scale;
            let y_norm = yf / dh;
            let ny = (y_norm - 0.5) * 2.0;
            let bf_mul = if bottom_fade > 0.001 {
                1.0 - smoothstep(bottom_fade_start, 1.0, y_norm) * bottom_fade
            } else {
                1.0
            };

            for x in 0..dst_w as usize {
                let xf = x as f32;
                let sx = src_cx + (xf - dst_cx) * inv_scale;
                let [mut r, mut g, mut b] = sample_bilinear_rgb(src_buf, sw_i, sh_i, sx, sy);

                // Normalize 0..1
                r *= inv_255;
                g *= inv_255;
                b *= inv_255;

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

                // Darken + Bottom Scrim Fade
                let dm = dark_mul * bf_mul;
                r *= dm;
                g *= dm;
                b *= dm;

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
    let mut out = RgbaImage::new(w, h);
    if w == 0 || h == 0 {
        return out;
    }

    let wi = w as i32;
    let hi = h as i32;
    let cx = center_x * w as f32;
    let cy = center_y * h as f32;

    // Match Paint.NET's feel: amount 30 => ~15% max radial streak toward center
    let strength = (amount / 100.0).clamp(0.0, 1.0) * 0.42;
    let n = samples.max(6) as usize;
    let inv_n = 1.0 / n as f32;
    let step_t = inv_n * strength;
    let src_buf = src.as_raw();
    let row_bytes = (w as usize) * 4;

    out.as_mut()
        .par_chunks_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            let yf = y as f32;
            let dy = yf - cy;
            let dy_small = (dy * strength).abs() < 0.35;
            let row_off = y * row_bytes;

            for x in 0..w as usize {
                let xf = x as f32;
                let dx = xf - cx;
                let idx = x * 4;

                if dy_small && (dx * strength).abs() < 0.35 {
                    let sidx = row_off + idx;
                    row[idx] = src_buf[sidx];
                    row[idx + 1] = src_buf[sidx + 1];
                    row[idx + 2] = src_buf[sidx + 2];
                    row[idx + 3] = 255;
                    continue;
                }

                let step_x = dx * step_t;
                let step_y = dy * step_t;
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;

                for i in 0..n {
                    let fi = i as f32;
                    let sx = xf - step_x * fi;
                    let sy = yf - step_y * fi;
                    let [r, g, b] = sample_bilinear_rgb(src_buf, wi, hi, sx, sy);
                    sr += r;
                    sg += g;
                    sb += b;
                }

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
    let mut out = RgbaImage::new(w, h);
    if w == 0 || h == 0 {
        return out;
    }

    let wi = w as i32;
    let hi = h as i32;
    let cx = center_x * w as f32;
    let cy = center_y * h as f32;

    let total_rad = angle_deg.to_radians();
    let total_rad_sq = total_rad * total_rad;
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
    let row_bytes = (w as usize) * 4;
    out.as_mut()
        .par_chunks_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            let dy = y as f32 - cy;
            let dy_sq = dy * dy;
            let row_off = y * row_bytes;

            for x in 0..w as usize {
                let dx = x as f32 - cx;
                let idx = x * 4;

                if (dx * dx + dy_sq) * total_rad_sq < 0.16 {
                    let sidx = row_off + idx;
                    row[idx] = src_buf[sidx];
                    row[idx + 1] = src_buf[sidx + 1];
                    row[idx + 2] = src_buf[sidx + 2];
                    row[idx + 3] = 255;
                    continue;
                }

                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;

                for &(ca, sa) in &angles {
                    let sx = cx + dx * ca - dy * sa;
                    let sy = cy + dx * sa + dy * ca;
                    let [r, g, b] = sample_bilinear_rgb(src_buf, wi, hi, sx, sy);
                    sr += r;
                    sg += g;
                    sb += b;
                }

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
    if w == 0 || h == 0 {
        return;
    }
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

/// Applies the exact Paint.NET thumbnail inset frame using pre-cached rim image & border mask:
/// 1. Outer rim (sharp HUD screenshot / lightly blurred / solid color)
/// 2. Wide inner black bloom bleeding inward from frame edges
/// 3. Soft blurred dark rectangular border line right on the inner cutout edge
fn apply_inset_frame_with_caches(
    canvas: &mut RgbaImage,
    rim_src: Option<&RgbaImage>,
    border_mask: Option<(&[f32], f32)>,
    frame: &FrameSettings,
    mx: u32,
    my: u32,
    scale: f32,
) {
    let w = canvas.width();
    let h = canvas.height();
    if w == 0 || h == 0 || (mx == 0 && my == 0) {
        return;
    }

    let wu = w as usize;
    let mx_u = mx as usize;
    let rx_u = (w - mx) as usize;
    let row_bytes = wu * 4;

    // Step 1: Outer Rim
    let solid = frame.rim_solid_color;
    let rim_raw = rim_src.map(|s| s.as_raw());
    canvas
        .as_mut()
        .par_chunks_mut(row_bytes)
        .enumerate()
        .for_each(|(y, row)| {
            let y_u = y as u32;
            let in_y_rim = y_u < my || y_u >= h - my;
            if let Some(src_raw) = rim_raw {
                let row_off = y * row_bytes;
                if in_y_rim {
                    row.copy_from_slice(&src_raw[row_off..row_off + row_bytes]);
                } else if mx_u > 0 {
                    let left_bytes = mx_u * 4;
                    row[..left_bytes].copy_from_slice(&src_raw[row_off..row_off + left_bytes]);
                    let right_off = rx_u * 4;
                    row[right_off..row_bytes]
                        .copy_from_slice(&src_raw[row_off + right_off..row_off + row_bytes]);
                }
            } else if in_y_rim {
                for px in row.chunks_exact_mut(4) {
                    px[0] = solid[0];
                    px[1] = solid[1];
                    px[2] = solid[2];
                    px[3] = 255;
                }
            } else if mx_u > 0 {
                for px in row[..mx_u * 4].chunks_exact_mut(4) {
                    px[0] = solid[0];
                    px[1] = solid[1];
                    px[2] = solid[2];
                    px[3] = 255;
                }
                for px in row[rx_u * 4..row_bytes].chunks_exact_mut(4) {
                    px[0] = solid[0];
                    px[1] = solid[1];
                    px[2] = solid[2];
                    px[3] = 255;
                }
            }
        });

    // Step 2: Wide Black Inner Bloom bleeding inward from the frame edges!
    if frame.border_bloom_strength > 0.005 && frame.border_bloom_size > 1.0 {
        let bloom_px = (frame.border_bloom_size * scale).max(2.0);
        let inv_bloom = 1.0 / bloom_px;
        let strength = frame.border_bloom_strength.clamp(0.0, 1.0);
        let bc = frame.border_color;
        let bc0 = bc[0] as f32;
        let bc1 = bc[1] as f32;
        let bc2 = bc[2] as f32;
        let mx_f = mx as f32;
        let my_f = my as f32;
        let rx_f = (w - mx) as f32;
        let by_f = (h - my) as f32;

        canvas
            .as_mut()
            .par_chunks_mut(row_bytes)
            .enumerate()
            .for_each(|(y, row)| {
                let yf = y as f32 + 0.5;
                if yf < my_f || yf > by_f {
                    return;
                }
                let dy = (yf - my_f).min(by_f - yf);
                let fy = if dy < bloom_px {
                    (1.0 - dy * inv_bloom).powf(2.1)
                } else {
                    0.0
                };
                for x in mx_u..rx_u {
                    let xf = x as f32 + 0.5;
                    let dx = (xf - mx_f).min(rx_f - xf);
                    if fy == 0.0 && dx >= bloom_px {
                        continue;
                    }
                    let fx = if dx < bloom_px {
                        (1.0 - dx * inv_bloom).powf(2.1)
                    } else {
                        0.0
                    };
                    let falloff = (fx + fy - fx * fy).clamp(0.0, 1.0);
                    let a = (falloff * strength).clamp(0.0, 0.96);
                    if a > 0.002 {
                        let idx = x * 4;
                        let inv = 1.0 - a;
                        row[idx] = (row[idx] as f32 * inv + bc0 * a) as u8;
                        row[idx + 1] = (row[idx + 1] as f32 * inv + bc1 * a) as u8;
                        row[idx + 2] = (row[idx + 2] as f32 * inv + bc2 * a) as u8;
                    }
                }
            });
    }

    // Step 3: Crisp blurred black rectangular frame line right on the cutout edge
    if let Some((mask, max_v)) = border_mask {
        let gain = (1.0 / max_v).min(3.0) * frame.border_opacity.clamp(0.0, 1.0);
        let bc = frame.border_color;
        let bc0 = bc[0] as f32;
        let bc1 = bc[1] as f32;
        let bc2 = bc[2] as f32;

        canvas
            .as_mut()
            .par_chunks_mut(row_bytes)
            .enumerate()
            .for_each(|(y, row)| {
                let mrow = &mask[y * wu..(y + 1) * wu];
                for x in 0..wu {
                    let a = (mrow[x] * gain).clamp(0.0, 1.0);
                    if a > 0.002 {
                        let idx = x * 4;
                        let inv = 1.0 - a;
                        row[idx] = (row[idx] as f32 * inv + bc0 * a) as u8;
                        row[idx + 1] = (row[idx + 1] as f32 * inv + bc1 * a) as u8;
                        row[idx + 2] = (row[idx + 2] as f32 * inv + bc2 * a) as u8;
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
    if canvas.width() == 0 || canvas.height() == 0 || src.width() == 0 || src.height() == 0 {
        return None;
    }

    let cw = canvas.width() as f32;
    let ch = canvas.height() as f32;
    let sw = src.width() as f32;
    let sh = src.height() as f32;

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

    let sh_pad = if ov.shadow_enabled {
        (ov.shadow_blur * scale * 2.5 + 16.0 * scale).ceil() as i32
    } else {
        4
    };
    let gl_pad = if ov.glow_enabled && ov.glow_intensity > 0.005 {
        (ov.glow_radius * scale * 2.8 + 8.0).ceil() as i32
    } else {
        0
    };
    let pad = sh_pad.max(gl_pad);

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
                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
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

    // Optional outer rim glow around character / sword / logo overlays
    if ov.glow_enabled && ov.glow_intensity > 0.005 {
        let mut gl_alpha: Vec<f32> = warped
            .chunks_exact(4)
            .map(|px| px[3] as f32 / 255.0)
            .collect();
        let gr = (ov.glow_radius * scale).max(0.8);
        gaussian_blur_f32_channel(&mut gl_alpha, bw, bh, gr);
        let gc = ov.glow_color;
        let op = ov.glow_intensity.clamp(0.0, 2.0);
        for ly in 0..bh {
            let cy_u = (by0 + ly as i32) as u32;
            for lx in 0..bw {
                let base_a = gl_alpha[ly * bw + lx];
                if base_a <= 0.001 {
                    continue;
                }
                let a = (1.0 - (1.0 - base_a.clamp(0.0, 1.0)).powf(op)).clamp(0.0, 1.0);
                if a > 0.002 {
                    let dst = canvas.get_pixel_mut((bx0 + lx as i32) as u32, cy_u);
                    let inv = 1.0 - a;
                    dst[0] = (dst[0] as f32 * inv + gc[0] as f32 * a).clamp(0.0, 255.0) as u8;
                    dst[1] = (dst[1] as f32 * inv + gc[1] as f32 * a).clamp(0.0, 255.0) as u8;
                    dst[2] = (dst[2] as f32 * inv + gc[2] as f32 * a).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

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

    // Composite warped overlay onto canvas with blend mode
    let blend = ov.blend_mode;
    for ly in 0..bh {
        let cy_u = (by0 + ly as i32) as u32;
        for lx in 0..bw {
            let idx = (ly * bw + lx) * 4;
            let sa = warped[idx + 3];
            if sa == 0 {
                continue;
            }
            let a = sa as f32 / 255.0;
            let sr = warped[idx] as f32;
            let sg = warped[idx + 1] as f32;
            let sb = warped[idx + 2] as f32;
            let dst = canvas.get_pixel_mut((bx0 + lx as i32) as u32, cy_u);
            let (out_r, out_g, out_b) = blend_straight(
                sr,
                sg,
                sb,
                a,
                dst[0] as f32,
                dst[1] as f32,
                dst[2] as f32,
                blend,
            );
            dst[0] = out_r.clamp(0.0, 255.0) as u8;
            dst[1] = out_g.clamp(0.0, 255.0) as u8;
            dst[2] = out_b.clamp(0.0, 255.0) as u8;
        }
    }

    Some(LayerBounds {
        id: ov.id,
        kind: BoundKind::Overlay,
        min_x: (min_xf / cw).clamp(0.0, 1.0),
        min_y: (min_yf / ch).clamp(0.0, 1.0),
        max_x: (max_xf / cw).clamp(0.0, 1.0),
        max_y: (max_yf / ch).clamp(0.0, 1.0),
    })
}

#[inline]
fn overlay_needs_preprocess(ov: &OverlayLayer) -> bool {
    ov.flip_x
        || ov.remove_bg_enabled
        || (ov.stroke_enabled && ov.stroke_width > 0.25)
        || ov.brightness.abs() > 0.003
        || (ov.contrast - 1.0).abs() > 0.003
        || (ov.saturation - 1.0).abs() > 0.003
}

fn make_overlay_process_key(ov: &OverlayLayer, scale: f32) -> OverlayProcessKey {
    OverlayProcessKey {
        path: ov.path.clone(),
        flip_x: ov.flip_x,
        remove_bg_enabled: ov.remove_bg_enabled,
        remove_bg_tolerance_bits: if ov.remove_bg_enabled {
            f32_bits(ov.remove_bg_tolerance)
        } else {
            0
        },
        remove_bg_feather_bits: if ov.remove_bg_enabled {
            f32_bits(ov.remove_bg_feather)
        } else {
            0
        },
        stroke_enabled: ov.stroke_enabled,
        stroke_color: if ov.stroke_enabled {
            ov.stroke_color
        } else {
            [0, 0, 0]
        },
        stroke_width_bits: if ov.stroke_enabled {
            f32_bits(ov.stroke_width)
        } else {
            0
        },
        ov_scale_bits: if ov.stroke_enabled {
            f32_bits(ov.scale)
        } else {
            0
        },
        brightness_bits: f32_bits(ov.brightness),
        contrast_bits: f32_bits(ov.contrast),
        saturation_bits: f32_bits(ov.saturation),
        scale_bits: f32_bits(scale),
    }
}

fn make_text_cache_key(layer: &TextLayer, scale: f32) -> TextCacheKey {
    TextCacheKey {
        text_id: layer.id,
        text: layer.text.clone(),
        font_name: layer.font_name.clone(),
        font_size_bits: f32_bits(layer.font_size),
        align: align_tag(layer.align),
        letter_spacing_bits: f32_bits(layer.letter_spacing),
        line_height_bits: f32_bits(layer.line_height),
        use_gradient: layer.fill.use_gradient,
        color_start: layer.fill.color_start,
        color_mid: layer.fill.color_mid,
        color_end: layer.fill.color_end,
        angle_deg_bits: f32_bits(layer.fill.angle_deg),
        shadow_enabled: layer.shadow_enabled,
        shadow_color: layer.shadow_color,
        shadow_offset_x_bits: f32_bits(layer.shadow_offset_x),
        shadow_offset_y_bits: f32_bits(layer.shadow_offset_y),
        shadow_blur_bits: f32_bits(layer.shadow_blur),
        shadow_opacity_bits: f32_bits(layer.shadow_opacity),
        glow_enabled: layer.glow_enabled,
        glow_match_text: layer.glow_match_text,
        glow_color: layer.glow_color,
        glow_radius_bits: f32_bits(layer.glow_radius),
        glow_intensity_bits: f32_bits(layer.glow_intensity),
        outline_enabled: layer.outline_enabled,
        outline_color: layer.outline_color,
        outline_width_bits: f32_bits(layer.outline_width),
        extrude_enabled: layer.extrude_enabled,
        extrude_depth_bits: if layer.extrude_enabled {
            f32_bits(layer.extrude_depth)
        } else {
            0
        },
        extrude_angle_deg_bits: if layer.extrude_enabled {
            f32_bits(layer.extrude_angle_deg)
        } else {
            0
        },
        extrude_auto_color: layer.extrude_enabled && layer.extrude_auto_color,
        extrude_color_top: if layer.extrude_enabled && !layer.extrude_auto_color {
            layer.extrude_color_top
        } else {
            [0, 0, 0]
        },
        extrude_color_bottom: if layer.extrude_enabled && !layer.extrude_auto_color {
            layer.extrude_color_bottom
        } else {
            [0, 0, 0]
        },
        bevel_enabled: layer.bevel_enabled,
        bevel_strength_bits: if layer.bevel_enabled {
            f32_bits(layer.bevel_strength)
        } else {
            0
        },
        bg_box_enabled: layer.bg_box_enabled,
        bg_box_color: if layer.bg_box_enabled {
            layer.bg_box_color
        } else {
            [0, 0, 0]
        },
        bg_box_opacity_bits: if layer.bg_box_enabled {
            f32_bits(layer.bg_box_opacity)
        } else {
            0
        },
        bg_box_pad_x_bits: if layer.bg_box_enabled {
            f32_bits(layer.bg_box_pad_x)
        } else {
            0
        },
        bg_box_pad_y_bits: if layer.bg_box_enabled {
            f32_bits(layer.bg_box_pad_y)
        } else {
            0
        },
        bg_box_radius_bits: if layer.bg_box_enabled {
            f32_bits(layer.bg_box_radius)
        } else {
            0
        },
        uppercase: layer.uppercase,
        arc_bend_bits: f32_bits(layer.arc_bend),
        skew_deg_bits: f32_bits(layer.skew_deg),
        metallic_sheen_bits: f32_bits(layer.metallic_sheen),
        outer_stroke_enabled: layer.outer_stroke_enabled,
        outer_stroke_color: if layer.outer_stroke_enabled {
            layer.outer_stroke_color
        } else {
            [0, 0, 0]
        },
        outer_stroke_width_bits: if layer.outer_stroke_enabled {
            f32_bits(layer.outer_stroke_width)
        } else {
            0
        },
        scale_bits: f32_bits(scale),
    }
}

/// Bilinearly samples a glyph's u8 coverage bitmap with 0.0 outside the bitmap bounds.
#[inline]
fn sample_glyph_u8_bilinear(bitmap: &[u8], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let sx = x - 0.5;
    let sy = y - 0.5;
    let x0 = sx.floor() as i32;
    let y0 = sy.floor() as i32;
    let fx = sx - x0 as f32;
    let fy = sy - y0 as f32;
    let get = |ix: i32, iy: i32| -> f32 {
        if ix >= 0 && ix < w as i32 && iy >= 0 && iy < h as i32 {
            bitmap[(iy as usize) * w + (ix as usize)] as f32 / 255.0
        } else {
            0.0
        }
    };
    let v00 = get(x0, y0);
    let v10 = get(x0 + 1, y0);
    let v01 = get(x0, y0 + 1);
    let v11 = get(x0 + 1, y0 + 1);
    (v00 * (1.0 - fx) + v10 * fx) * (1.0 - fy) + (v01 * (1.0 - fx) + v11 * fx) * fy
}

/// Rasterizes a text layer (glyphs, arc bend, faux-italic skew, glow, shadow, 3D extrude, double outline, metallic sheen, gradient fill) into a reusable premultiplied RGBA sprite.
/// Independent of `(x, y, rotation_deg, opacity)` so dragging/rotating text never re-rasterizes!
fn rasterize_text_sprite(
    layer: &TextLayer,
    font: &fontdue::Font,
    scale: f32,
) -> Option<CachedTextSprite> {
    let px_size = (layer.font_size * scale).max(6.0);
    let letter_sp = layer.letter_spacing * scale;

    struct PlacedGlyph {
        x: f32,
        y: f32,
        w: usize,
        h: usize,
        rot_rad: f32,
        bitmap: Vec<u8>,
    }

    let display_text = layer.display_text();
    let lines: Vec<&str> = display_text.split('\n').collect();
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
                    rot_rad: 0.0,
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

    // Optional Arc / Curve Bend (Photoshop Warp Arc style)
    if layer.arc_bend.abs() > 0.005 {
        let arc = layer.arc_bend.clamp(-1.0, 1.0);
        let mid_x = (min_x + max_x) * 0.5;
        let half_w = ((max_x - min_x) * 0.5).max(1.0);
        let ink_h_est = (max_y - min_y).max(px_size * 0.75);

        let mut b_min_x = f32::INFINITY;
        let mut b_min_y = f32::INFINITY;
        let mut b_max_x = f32::NEG_INFINITY;
        let mut b_max_y = f32::NEG_INFINITY;

        for g in &mut all_glyphs {
            let gcx = g.x + g.w as f32 * 0.5;
            let norm_x = ((gcx - mid_x) / half_w).clamp(-1.0, 1.0);
            let dy_arc = arc * (norm_x * norm_x) * (ink_h_est * 0.55);
            g.y += dy_arc;
            g.rot_rad = (2.0 * arc * norm_x * 0.38).atan();

            let gcy = g.y + g.h as f32 * 0.5;
            let hw = g.w as f32 * 0.5;
            let hh = g.h as f32 * 0.5;
            let (ca, sa) = (g.rot_rad.cos().abs(), g.rot_rad.sin().abs());
            let rw = hw * ca + hh * sa + 1.0;
            let rh = hw * sa + hh * ca + 1.0;
            b_min_x = b_min_x.min(gcx - rw);
            b_max_x = b_max_x.max(gcx + rw);
            b_min_y = b_min_y.min(gcy - rh);
            b_max_y = b_max_y.max(gcy + rh);
        }

        min_x = b_min_x;
        min_y = b_min_y;
        max_x = b_max_x;
        max_y = b_max_y;
    }

    let ink_w = (max_x - min_x).ceil().max(1.0) as usize;
    let ink_h = (max_y - min_y).ceil().max(1.0) as usize;

    let outline_r = if layer.outline_enabled {
        (layer.outline_width * scale).max(0.5)
    } else {
        0.0
    };
    let outer_r = if layer.outer_stroke_enabled && layer.outer_stroke_width > 0.5 {
        (layer.outer_stroke_width * scale).max(0.5)
    } else {
        0.0
    };
    let skew_clamped = layer.skew_deg.clamp(-30.0, 30.0);
    let skew_active = skew_clamped.abs() > 0.05;
    let skew_pad_x = if skew_active {
        (ink_h as f32 * 0.5 * skew_clamped.to_radians().tan().abs()).ceil() + 2.0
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
    let extrude_px = if layer.extrude_enabled {
        (layer.extrude_depth * scale).clamp(0.0, 96.0)
    } else {
        0.0
    };
    let box_pad_x = if layer.bg_box_enabled {
        (layer.bg_box_pad_x * scale).clamp(0.0, 140.0)
    } else {
        0.0
    };
    let box_pad_y = if layer.bg_box_enabled {
        (layer.bg_box_pad_y * scale).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let box_radius = if layer.bg_box_enabled {
        (layer.bg_box_radius * scale).clamp(0.0, 80.0)
    } else {
        0.0
    };

    let pad = (outline_r.ceil()
        + outer_r.ceil()
        + skew_pad_x.ceil()
        + extrude_px.ceil()
        + box_pad_x.max(box_pad_y).ceil()
        + (shadow_r * 2.5 + shadow_ox.abs().max(shadow_oy.abs())).max(glow_r * 2.8)
        + 6.0)
        .ceil() as usize;

    let buf_w = ink_w + pad * 2;
    let buf_h = ink_h + pad * 2;

    // 1. Rasterize clean text alpha coverage into buf (with bilinear tangent rotation for arced glyphs)
    let mut text_alpha = vec![0.0f32; buf_w * buf_h];
    for g in &all_glyphs {
        if g.rot_rad.abs() <= 0.01 {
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
        } else {
            let hw = g.w as f32 * 0.5;
            let hh = g.h as f32 * 0.5;
            let dst_cx = (g.x - min_x) + pad as f32 + hw;
            let dst_cy = (g.y - min_y) + pad as f32 + hh;
            let (c, s) = (g.rot_rad.cos(), g.rot_rad.sin());
            let half_rw = hw * c.abs() + hh * s.abs() + 1.5;
            let half_rh = hw * s.abs() + hh * c.abs() + 1.5;

            let y0 = ((dst_cy - half_rh).floor() as i32).max(0) as usize;
            let y1 = ((dst_cy + half_rh).ceil() as i32).min(buf_h as i32).max(0) as usize;
            let x0 = ((dst_cx - half_rw).floor() as i32).max(0) as usize;
            let x1 = ((dst_cx + half_rw).ceil() as i32).min(buf_w as i32).max(0) as usize;
            let gw_f = g.w as f32;
            let gh_f = g.h as f32;

            for dy in y0..y1 {
                let dy_rel = (dy as f32 + 0.5) - dst_cy;
                let row_off = dy * buf_w;
                for dx in x0..x1 {
                    let dx_rel = (dx as f32 + 0.5) - dst_cx;
                    let src_x = dx_rel * c + dy_rel * s + hw;
                    let src_y = -dx_rel * s + dy_rel * c + hh;
                    if src_x < -0.5 || src_y < -0.5 || src_x > gw_f + 0.5 || src_y > gh_f + 0.5 {
                        continue;
                    }
                    let cov = sample_glyph_u8_bilinear(&g.bitmap, g.w, g.h, src_x, src_y);
                    if cov > 0.001 {
                        let dst = &mut text_alpha[row_off + dx];
                        *dst = (*dst + cov).min(1.0);
                    }
                }
            }
        }
    }

    // 1B. Optional Faux-Italic Horizontal Shear Pass (clean bilinear AA around vertical center)
    if skew_active {
        let shear = -skew_clamped.to_radians().tan();
        let cy = buf_h as f32 * 0.5;
        let max_x_f = (buf_w - 1) as f32;
        let mut sheared = vec![0.0f32; buf_w * buf_h];
        sheared
            .par_chunks_mut(buf_w)
            .enumerate()
            .for_each(|(y, row)| {
                let dx_shift = shear * (y as f32 + 0.5 - cy);
                let srow = &text_alpha[y * buf_w..(y + 1) * buf_w];
                for (x, cell) in row.iter_mut().enumerate() {
                    let sx = x as f32 + dx_shift;
                    if sx >= 0.0 && sx <= max_x_f {
                        let x0 = sx as usize;
                        let x1 = (x0 + 1).min(buf_w - 1);
                        let fx = sx - x0 as f32;
                        *cell = srow[x0] * (1.0 - fx) + srow[x1] * fx;
                    }
                }
            });
        text_alpha = sheared;
    }

    // 2. Optional Inner Outline / Stroke (round Euclidean dilation)
    let outline_alpha = if layer.outline_enabled && outline_r >= 0.5 {
        Some(dilate_circle(&text_alpha, buf_w, buf_h, outline_r))
    } else {
        None
    };

    // 2B. Optional Outer Second Stroke (double-stroke YouTube typography, rendered behind inner outline)
    let outer_stroke_alpha = if outer_r >= 0.5 {
        let base = outline_alpha.as_ref().unwrap_or(&text_alpha);
        Some(dilate_circle(base, buf_w, buf_h, outer_r))
    } else {
        None
    };

    let outermost_mask: &Vec<f32> = outer_stroke_alpha
        .as_ref()
        .or(outline_alpha.as_ref())
        .unwrap_or(&text_alpha);

    // 3. Build gradient-colored text layer (premultiplied f32: rgb in [0..255*a], a in [0..1])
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

    // Precompute 3D block extrusion buffer if enabled (extrudes outer stroke + outline + text cleanly)
    let extrude_buf: Option<(Vec<f32>, Vec<f32>)> = if layer.extrude_enabled && extrude_px >= 0.8 {
        let base_mask = outermost_mask;
        let e_rad = layer.extrude_angle_deg.to_radians();
        let ex = e_rad.cos();
        let ey = e_rad.sin();
        let steps = (extrude_px.ceil() as usize).clamp(1, 96);
        let step_len = extrude_px / steps as f32;
        let auto_col = layer.extrude_auto_color;
        let col_top = layer.extrude_color_top;
        let col_bot = layer.extrude_color_bottom;
        let fill = &layer.fill;
        let pad_f = pad as f32;

        let mut ext_rgba = vec![0.0f32; buf_w * buf_h * 4];
        let mut ext_alpha = vec![0.0f32; buf_w * buf_h];

        ext_rgba
            .par_chunks_mut(buf_w * 4)
            .zip(ext_alpha.par_chunks_mut(buf_w))
            .enumerate()
            .for_each(|(y, (rgba_row, alpha_row))| {
                let yf = y as f32;
                for x in 0..buf_w {
                    let xf = x as f32;
                    let mut acc_r = 0.0f32;
                    let mut acc_g = 0.0f32;
                    let mut acc_b = 0.0f32;
                    let mut acc_a = 0.0f32;

                    // Front-to-back march along extrusion direction: nearest slice occludes deeper slices!
                    for s in 1..=steps {
                        let dist = s as f32 * step_len;
                        let sx = xf - ex * dist;
                        let sy = yf - ey * dist;
                        if sx < 0.0 || sy < 0.0 || sx >= (buf_w - 1) as f32 || sy >= (buf_h - 1) as f32 {
                            continue;
                        }
                        let a = sample_alpha_bilinear(base_mask, buf_w, buf_h, sx, sy);
                        if a <= 0.002 {
                            continue;
                        }
                        let t_depth = (s as f32 - 1.0) / (steps.max(2) as f32 - 1.0);
                        let [sr, sg, sb] = if auto_col {
                            let ix = sx - pad_f;
                            let iy = sy - pad_f;
                            let gt = ((ix * dir_x + iy * dir_y) - g_min) / g_span;
                            let base_rgb = fill.sample(gt);
                            // Rich physically-inspired 3D wall darkening (warm/saturated tones deepen cleanly)
                            let shade = 0.66 - 0.38 * t_depth;
                            let r0 = (base_rgb[0] as f32 / 255.0).powf(1.22) * shade * 255.0;
                            let g0 = (base_rgb[1] as f32 / 255.0).powf(1.32) * shade * 255.0;
                            let b0 = (base_rgb[2] as f32 / 255.0).powf(1.30) * shade * 255.0;
                            [r0, g0, b0]
                        } else {
                            let c = crate::model::lerp_rgb(col_top, col_bot, t_depth);
                            [c[0] as f32, c[1] as f32, c[2] as f32]
                        };
                        let rem = 1.0 - acc_a;
                        let contrib = a * rem;
                        acc_r += sr * contrib;
                        acc_g += sg * contrib;
                        acc_b += sb * contrib;
                        acc_a += contrib;
                        if acc_a >= 0.996 {
                            break;
                        }
                    }

                    if acc_a > 0.001 {
                        let idx = x * 4;
                        rgba_row[idx] = acc_r;
                        rgba_row[idx + 1] = acc_g;
                        rgba_row[idx + 2] = acc_b;
                        rgba_row[idx + 3] = acc_a.clamp(0.0, 1.0);
                        alpha_row[x] = acc_a.clamp(0.0, 1.0);
                    }
                }
            });

        Some((ext_rgba, ext_alpha))
    } else {
        None
    };

    let mut out_rgba = vec![0.0f32; buf_w * buf_h * 4];

    // 3.0 Optional Nametag / Badge Background Plate behind text (e.g. Minecraft "Opus 5.6")
    if layer.bg_box_enabled && layer.bg_box_opacity > 0.005 {
        let bx0 = pad as f32 - box_pad_x - skew_pad_x;
        let by0 = pad as f32 - box_pad_y;
        let bx1 = pad as f32 + ink_w as f32 + box_pad_x + skew_pad_x;
        let by1 = pad as f32 + ink_h as f32 + box_pad_y;
        let half_w = (bx1 - bx0) * 0.5;
        let half_h = (by1 - by0) * 0.5;
        let cx = (bx0 + bx1) * 0.5;
        let cy = (by0 + by1) * 0.5;
        let rr = box_radius.min(half_w).min(half_h);
        let bc = layer.bg_box_color;
        let bop = layer.bg_box_opacity.clamp(0.0, 1.0);

        let y_min = (by0.floor() as i32 - 2).max(0) as usize;
        let y_max = (by1.ceil() as i32 + 2).min(buf_h as i32) as usize;
        let x_min = (bx0.floor() as i32 - 2).max(0) as usize;
        let x_max = (bx1.ceil() as i32 + 2).min(buf_w as i32) as usize;

        for y in y_min..y_max {
            let py = (y as f32 + 0.5 - cy).abs() - (half_h - rr);
            let row_off = y * buf_w;
            for x in x_min..x_max {
                let px = (x as f32 + 0.5 - cx).abs() - (half_w - rr);
                let sdf = px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0) - rr;
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                let a = cov * bop;
                if a > 0.001 {
                    let idx = (row_off + x) * 4;
                    out_rgba[idx] = bc[0] as f32 * a;
                    out_rgba[idx + 1] = bc[1] as f32 * a;
                    out_rgba[idx + 2] = bc[2] as f32 * a;
                    out_rgba[idx + 3] = a;
                }
            }
        }
    }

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

        // Blur all 4 glow channels in parallel (each channel runs sequentially to avoid nested Rayon contention)
        let mut glow_channels = [&mut gr, &mut gg, &mut gb, &mut ga];
        glow_channels.par_iter_mut().for_each(|ch| {
            gaussian_blur_f32_channel_inner(ch, buf_w, buf_h, glow_r, false);
        });

        // Clean Paint.NET normal-alpha compositing (never overexposes RGB > 255*alpha!)
        let op = layer.glow_intensity.clamp(0.0, 1.5);
        for i in 0..(buf_w * buf_h) {
            let base_a = ga[i];
            if base_a <= 0.0005 {
                continue;
            }
            let sr = (gr[i] / base_a).clamp(0.0, 255.0);
            let sg = (gg[i] / base_a).clamp(0.0, 255.0);
            let sb = (gb[i] / base_a).clamp(0.0, 255.0);
            let a = (1.0 - (1.0 - base_a.clamp(0.0, 1.0)).powf(op)).clamp(0.0, 1.0);
            let idx = i * 4;
            let inv = 1.0 - a;
            out_rgba[idx] = sr * a + out_rgba[idx] * inv;
            out_rgba[idx + 1] = sg * a + out_rgba[idx + 1] * inv;
            out_rgba[idx + 2] = sb * a + out_rgba[idx + 2] * inv;
            out_rgba[idx + 3] = (a + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
        }
    }

    // 3B. Crisp Subtle Drop Shadow OVER the outer glow (cast from outermost stroke + 3D extrusion union!)
    if layer.shadow_enabled && layer.shadow_opacity > 0.005 {
        let base_mask = outermost_mask;
        let union_mask: Option<Vec<f32>> = extrude_buf.as_ref().map(|(_, ext_a)| {
            base_mask
                .iter()
                .zip(ext_a.iter())
                .map(|(&a, &b)| a.max(b))
                .collect()
        });
        let shadow_src = union_mask.as_deref().unwrap_or(base_mask);
        let mut sh = shift_channel(shadow_src, buf_w, buf_h, shadow_ox, shadow_oy);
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

    // 3B2. 3D Extruded Block Depth behind Outline & Front Text
    if let Some((ref ext_rgba, _)) = extrude_buf {
        for i in 0..(buf_w * buf_h) {
            let idx = i * 4;
            let ea = ext_rgba[idx + 3];
            if ea > 0.001 {
                let inv = 1.0 - ea;
                out_rgba[idx] = ext_rgba[idx] + out_rgba[idx] * inv;
                out_rgba[idx + 1] = ext_rgba[idx + 1] + out_rgba[idx + 1] * inv;
                out_rgba[idx + 2] = ext_rgba[idx + 2] + out_rgba[idx + 2] * inv;
                out_rgba[idx + 3] = (ea + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
            }
        }
    }

    // 3C0. Outer Second Stroke behind Inner Outline (classic double-stroke YouTube look)
    if let Some(ref osa) = outer_stroke_alpha {
        let osc = layer.outer_stroke_color;
        for i in 0..(buf_w * buf_h) {
            let a = osa[i];
            if a > 0.001 {
                let idx = i * 4;
                let inv = 1.0 - a;
                out_rgba[idx] = osc[0] as f32 * a + out_rgba[idx] * inv;
                out_rgba[idx + 1] = osc[1] as f32 * a + out_rgba[idx + 1] * inv;
                out_rgba[idx + 2] = osc[2] as f32 * a + out_rgba[idx + 2] * inv;
                out_rgba[idx + 3] = (a + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
            }
        }
    }

    // 3C1. Inner Outline on top of outer stroke/shadow/glow/extrusion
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

    // 3D. Crisp Gradient Text Fill + Optional Diagonal Metallic Sheen + Glossy 3D Bevel Specular Rim!
    let do_bevel = layer.bevel_enabled && layer.bevel_strength > 0.005;
    let bevel_str = layer.bevel_strength.clamp(0.0, 1.0);
    let bevel_px = (px_size * 0.026).clamp(1.2, 6.5);
    let do_sheen = layer.metallic_sheen > 0.005;
    let sheen_str = layer.metallic_sheen.clamp(0.0, 1.0);
    let inv_ink_w = 1.0 / (ink_w.max(1) as f32);
    let inv_ink_h = 1.0 / (ink_h.max(1) as f32);

    for y in 0..buf_h {
        let iy = y as f32 - pad as f32;
        let top_sheen = if do_bevel {
            (1.0 - (iy * inv_ink_h).clamp(0.0, 1.0)).powf(2.2) * bevel_str * 22.0
        } else {
            0.0
        };
        let diag_y = (iy * inv_ink_h) * 0.55;
        for x in 0..buf_w {
            let i = y * buf_w + x;
            let a = text_alpha[i];
            if a > 0.001 {
                let ix = x as f32 - pad as f32;
                let t = ((ix * dir_x + iy * dir_y) - g_min) / g_span;
                let rgb = layer.fill.sample(t);
                let mut fr = rgb[0] as f32;
                let mut fg = rgb[1] as f32;
                let mut fb = rgb[2] as f32;

                if do_sheen {
                    let diag = (ix * inv_ink_w) * 0.72 + diag_y;
                    let d1 = (diag - 0.38) / 0.075;
                    let band1 = (-d1 * d1).exp();
                    let d2 = (diag - 0.62) / 0.11;
                    let band2 = (-d2 * d2).exp() * 0.42;
                    let d_dark = (diag - 0.50) / 0.09;
                    let dip = (-d_dark * d_dark).exp() * 0.14 * sheen_str;

                    let spec = ((band1 + band2) * sheen_str * 0.78).clamp(0.0, 0.92);
                    let warmth = ((fr - fb) / 255.0).clamp(0.0, 1.0);
                    let sr = 255.0;
                    let sg = 255.0 - warmth * 6.0;
                    let sb = 255.0 - warmth * 26.0;

                    let dark_mul = 1.0 - dip;
                    fr = (fr * dark_mul * (1.0 - spec) + sr * spec).clamp(0.0, 255.0);
                    fg = (fg * dark_mul * (1.0 - spec) + sg * spec).clamp(0.0, 255.0);
                    fb = (fb * dark_mul * (1.0 - spec) + sb * spec).clamp(0.0, 255.0);
                }

                if do_bevel {
                    let xf = x as f32;
                    let yf = y as f32;
                    let a_up = sample_alpha_bilinear(&text_alpha, buf_w, buf_h, xf, yf - bevel_px);
                    let a_ul = sample_alpha_bilinear(
                        &text_alpha,
                        buf_w,
                        buf_h,
                        xf - bevel_px * 0.55,
                        yf - bevel_px * 0.85,
                    );
                    let a_dn = sample_alpha_bilinear(&text_alpha, buf_w, buf_h, xf, yf + bevel_px);

                    // Glossy bright top/upper-left inner specular edge
                    let top_rim = (a - a_up.min(a_ul)).clamp(0.0, 1.0) * bevel_str * 0.88;
                    // Subtle dark chiseled bottom lip where front face meets 3D wall
                    let bot_lip = (a - a_dn).clamp(0.0, 1.0) * bevel_str * 0.24;

                    let dim = 1.0 - bot_lip;
                    fr = (fr * dim + top_sheen) * (1.0 - top_rim) + 255.0 * top_rim;
                    fg = (fg * dim + top_sheen) * (1.0 - top_rim) + 255.0 * top_rim;
                    fb = (fb * dim + top_sheen) * (1.0 - top_rim) + 248.0 * top_rim;
                    fr = fr.clamp(0.0, 255.0);
                    fg = fg.clamp(0.0, 255.0);
                    fb = fb.clamp(0.0, 255.0);
                }

                let idx = i * 4;
                let inv = 1.0 - a;
                out_rgba[idx] = fr * a + out_rgba[idx] * inv;
                out_rgba[idx + 1] = fg * a + out_rgba[idx + 1] * inv;
                out_rgba[idx + 2] = fb * a + out_rgba[idx + 2] * inv;
                out_rgba[idx + 3] = (a + out_rgba[idx + 3] * inv).clamp(0.0, 1.0);
            }
        }
    }

    Some(CachedTextSprite {
        buf_w,
        buf_h,
        ink_w,
        ink_h,
        pad,
        extra_pad_x: box_pad_x + skew_pad_x,
        extra_pad_y: box_pad_y.max(extrude_px * 0.5),
        out_rgba,
    })
}

/// Exact Paint.NET 5 per-channel blend component matching `PaintDotNet.Rendering.CompositionOps`.
#[inline(always)]
fn pdn_blend_channel(dst: f32, src: f32, mode: BlendMode) -> f32 {
    match mode {
        BlendMode::Normal => src,
        BlendMode::Multiply => (dst * src) * (1.0 / 255.0),
        BlendMode::Additive => (dst + src).min(255.0),
        BlendMode::ColorBurn => {
            if src <= 0.5 {
                0.0
            } else {
                (255.0 - ((255.0 - dst) * 255.0) / src).max(0.0)
            }
        }
        BlendMode::ColorDodge => {
            if src >= 254.5 {
                255.0
            } else {
                ((dst * 255.0) / (255.0 - src)).min(255.0)
            }
        }
        BlendMode::Reflect => {
            if src >= 254.5 {
                255.0
            } else {
                ((dst * dst) / (255.0 - src)).min(255.0)
            }
        }
        BlendMode::Glow => {
            if dst >= 254.5 {
                255.0
            } else {
                ((src * src) / (255.0 - dst)).min(255.0)
            }
        }
        BlendMode::Overlay => {
            if dst < 128.0 {
                (2.0 * dst * src) * (1.0 / 255.0)
            } else {
                255.0 - (2.0 * (255.0 - dst) * (255.0 - src)) * (1.0 / 255.0)
            }
        }
        BlendMode::Difference => (src - dst).abs(),
        BlendMode::Negation => 255.0 - (255.0 - dst - src).abs(),
        BlendMode::Lighten => dst.max(src),
        BlendMode::Darken => dst.min(src),
        BlendMode::Screen => src + dst - (src * dst) * (1.0 / 255.0),
        BlendMode::Xor => ((dst.clamp(0.0, 255.0) as u8) ^ (src.clamp(0.0, 255.0) as u8)) as f32,
    }
}

/// Blends straight RGB `[0..255]` with alpha `a` onto destination RGB `[0..255]` using exact Paint.NET `mode`.
#[inline(always)]
pub(crate) fn blend_straight(
    sr: f32,
    sg: f32,
    sb: f32,
    a: f32,
    dr: f32,
    dg: f32,
    db: f32,
    mode: BlendMode,
) -> (f32, f32, f32) {
    let inv = 1.0 - a;
    if matches!(mode, BlendMode::Normal) {
        return (dr * inv + sr * a, dg * inv + sg * a, db * inv + sb * a);
    }
    let br = pdn_blend_channel(dr, sr, mode);
    let bg = pdn_blend_channel(dg, sg, mode);
    let bb = pdn_blend_channel(db, sb, mode);
    (dr * inv + br * a, dg * inv + bg * a, db * inv + bb * a)
}

/// Blends premultiplied RGB `(pr, pg, pb)` (with alpha `a0`) scaled by `opacity` onto destination RGB.
#[inline(always)]
fn blend_premul(
    pr: f32,
    pg: f32,
    pb: f32,
    a0: f32,
    opacity: f32,
    dr: f32,
    dg: f32,
    db: f32,
    mode: BlendMode,
) -> (f32, f32, f32) {
    let a = a0 * opacity;
    if matches!(mode, BlendMode::Normal) {
        let inv = 1.0 - a;
        return (
            pr * opacity + dr * inv,
            pg * opacity + dg * inv,
            pb * opacity + db * inv,
        );
    }
    if matches!(mode, BlendMode::Additive) {
        return (dr + pr * opacity, dg + pg * opacity, db + pb * opacity);
    }
    let inv_a0 = 1.0 / a0.max(0.0001);
    let sr = (pr * inv_a0).clamp(0.0, 255.0);
    let sg = (pg * inv_a0).clamp(0.0, 255.0);
    let sb = (pb * inv_a0).clamp(0.0, 255.0);
    blend_straight(sr, sg, sb, a, dr, dg, db, mode)
}

/// Composites a pre-rasterized text sprite onto `canvas` with position, opacity, blend mode, and optional rotation.
fn composite_text_sprite(
    canvas: &mut RgbaImage,
    layer: &TextLayer,
    sprite: &CachedTextSprite,
) -> LayerBounds {
    let cw = canvas.width() as f32;
    let ch = canvas.height() as f32;
    let cw_u = canvas.width() as usize;
    let cw_i = canvas.width() as i32;
    let ch_i = canvas.height() as i32;
    let anchor_x = layer.x * cw;
    let anchor_y = layer.y * ch;
    let opacity = layer.opacity.clamp(0.0, 1.0);
    let blend = layer.blend_mode;

    // Anchor point in local `out_rgba` coords:
    let local_ax = match layer.align {
        TextAlign::Left => sprite.pad as f32,
        TextAlign::Center => sprite.pad as f32 + sprite.ink_w as f32 * 0.5,
        TextAlign::Right => sprite.pad as f32 + sprite.ink_w as f32,
    };
    let local_ay = sprite.pad as f32 + sprite.ink_h as f32 * 0.5;

    let has_3d_tilt = layer.tilt_yaw_deg.abs() > 0.05 || layer.tilt_pitch_deg.abs() > 0.05;

    if opacity > 0.001 && cw_u > 0 && ch_i > 0 {
        if has_3d_tilt && sprite.buf_w >= 2 && sprite.buf_h >= 2 {
            let yaw = layer.tilt_yaw_deg.to_radians();
            let pitch = layer.tilt_pitch_deg.to_radians();
            let roll = layer.rotation_deg.to_radians();
            let bw_f = sprite.buf_w as f32;
            let bh_f = sprite.buf_h as f32;
            let focal = (bw_f.max(bh_f) * 2.2).max(260.0);

            let (cyaw, syaw) = (yaw.cos(), yaw.sin());
            let (cpit, spit) = (pitch.cos(), pitch.sin());
            let (crol, srol) = (roll.cos(), roll.sin());

            let project = |lx: f32, ly: f32| -> (f32, f32) {
                let x0 = lx - local_ax;
                let y0 = ly - local_ay;
                let x1 = x0 * crol - y0 * srol;
                let y1 = x0 * srol + y0 * crol;
                let x2 = x1 * cyaw;
                let y2 = y1;
                let z2 = -x1 * syaw;
                let x3 = x2;
                let y3 = y2 * cpit - z2 * spit;
                let z3 = y2 * spit + z2 * cpit;
                let p = focal / (focal + z3).max(40.0);
                (anchor_x + x3 * p, anchor_y + y3 * p)
            };

            let dst_quad = [
                project(0.0, 0.0),
                project(bw_f, 0.0),
                project(bw_f, bh_f),
                project(0.0, bh_f),
            ];

            if let Some(h_inv) = quad_to_unit_homography(dst_quad) {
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

                let bx0 = (min_xf.floor() as i32).max(0);
                let by0 = (min_yf.floor() as i32).max(0);
                let bx1 = (max_xf.ceil() as i32).min(cw_i);
                let by1 = (max_yf.ceil() as i32).min(ch_i);

                if bx1 > bx0 && by1 > by0 {
                    let max_lx = (sprite.buf_w - 1) as f32;
                    let max_ly = (sprite.buf_h - 1) as f32;
                    let out_rgba = &sprite.out_rgba;
                    let buf_w = sprite.buf_w;
                    let buf_h = sprite.buf_h;
                    let dst_slice =
                        &mut canvas.as_mut()[(by0 as usize) * cw_u * 4..(by1 as usize) * cw_u * 4];

                    dst_slice
                        .par_chunks_mut(cw_u * 4)
                        .enumerate()
                        .for_each(|(row_i, dst_row)| {
                            let py = (by0 + row_i as i32) as f32 + 0.5;
                            for cx in bx0..bx1 {
                                let px = cx as f32 + 0.5;
                                let denom = h_inv[6] * px + h_inv[7] * py + h_inv[8];
                                if denom.abs() < 1e-6 {
                                    continue;
                                }
                                let u = (h_inv[0] * px + h_inv[1] * py + h_inv[2]) / denom;
                                let v = (h_inv[3] * px + h_inv[4] * py + h_inv[5]) / denom;
                                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                                    continue;
                                }
                                let lx = u * max_lx;
                                let ly = v * max_ly;
                                let [r, g, b, a0] =
                                    sample_bilinear_premul(out_rgba, buf_w, buf_h, lx, ly);
                                if a0 * opacity <= 0.001 {
                                    continue;
                                }
                                let didx = (cx as usize) * 4;
                                let (or, og, ob) = blend_premul(
                                    r,
                                    g,
                                    b,
                                    a0,
                                    opacity,
                                    dst_row[didx] as f32,
                                    dst_row[didx + 1] as f32,
                                    dst_row[didx + 2] as f32,
                                    blend,
                                );
                                dst_row[didx] = or.clamp(0.0, 255.0) as u8;
                                dst_row[didx + 1] = og.clamp(0.0, 255.0) as u8;
                                dst_row[didx + 2] = ob.clamp(0.0, 255.0) as u8;
                            }
                        });
                }
            }
        } else if layer.rotation_deg.abs() < 0.05 {
            let start_x = (anchor_x - local_ax).round() as i32;
            let start_y = (anchor_y - local_ay).round() as i32;

            let ly_start = (-start_y).max(0) as usize;
            let ly_end = (ch_i - start_y).clamp(0, sprite.buf_h as i32) as usize;
            let lx_start = (-start_x).max(0) as usize;
            let lx_end = (cw_i - start_x).clamp(0, sprite.buf_w as i32) as usize;

            if ly_start < ly_end && lx_start < lx_end {
                let dst_y0 = (start_y + ly_start as i32) as usize;
                let dst_y1 = (start_y + ly_end as i32) as usize;
                let dst_slice = &mut canvas.as_mut()[dst_y0 * cw_u * 4..dst_y1 * cw_u * 4];
                let out_rgba = &sprite.out_rgba;
                let buf_w = sprite.buf_w;

                dst_slice
                    .par_chunks_mut(cw_u * 4)
                    .enumerate()
                    .for_each(|(dy, dst_row)| {
                        let ly = ly_start + dy;
                        let src_row_off = ly * buf_w;
                        for lx in lx_start..lx_end {
                            let idx = (src_row_off + lx) * 4;
                            let a0 = out_rgba[idx + 3];
                            if a0 * opacity <= 0.001 {
                                continue;
                            }
                            let cx = (start_x + lx as i32) as usize;
                            let didx = cx * 4;
                            let (or, og, ob) = blend_premul(
                                out_rgba[idx],
                                out_rgba[idx + 1],
                                out_rgba[idx + 2],
                                a0,
                                opacity,
                                dst_row[didx] as f32,
                                dst_row[didx + 1] as f32,
                                dst_row[didx + 2] as f32,
                                blend,
                            );
                            dst_row[didx] = or.clamp(0.0, 255.0) as u8;
                            dst_row[didx + 1] = og.clamp(0.0, 255.0) as u8;
                            dst_row[didx + 2] = ob.clamp(0.0, 255.0) as u8;
                        }
                    });
            }
        } else if sprite.buf_w >= 2 && sprite.buf_h >= 2 {
            let rad = layer.rotation_deg.to_radians();
            let (cr, sr) = (rad.cos(), rad.sin());
            let max_dx = local_ax.max(sprite.buf_w as f32 - local_ax);
            let max_dy = local_ay.max(sprite.buf_h as f32 - local_ay);
            let diag = max_dx.hypot(max_dy).ceil() as i32 + 2;
            let bx0 = ((anchor_x.floor() as i32) - diag).max(0);
            let by0 = ((anchor_y.floor() as i32) - diag).max(0);
            let bx1 = ((anchor_x.ceil() as i32) + diag).min(cw_i);
            let by1 = ((anchor_y.ceil() as i32) + diag).min(ch_i);

            if bx1 > bx0 && by1 > by0 {
                let max_lx = (sprite.buf_w - 1) as f32;
                let max_ly = (sprite.buf_h - 1) as f32;
                let out_rgba = &sprite.out_rgba;
                let buf_w = sprite.buf_w;
                let buf_h = sprite.buf_h;
                let dst_slice =
                    &mut canvas.as_mut()[(by0 as usize) * cw_u * 4..(by1 as usize) * cw_u * 4];

                dst_slice
                    .par_chunks_mut(cw_u * 4)
                    .enumerate()
                    .for_each(|(row_i, dst_row)| {
                        let cy = by0 + row_i as i32;
                        let dy = cy as f32 - anchor_y;
                        for cx in bx0..bx1 {
                            let dx = cx as f32 - anchor_x;
                            let lx = dx * cr + dy * sr + local_ax;
                            let ly = -dx * sr + dy * cr + local_ay;
                            if lx < 0.0 || ly < 0.0 || lx >= max_lx || ly >= max_ly {
                                continue;
                            }
                            let [r, g, b, a0] =
                                sample_bilinear_premul(out_rgba, buf_w, buf_h, lx, ly);
                            if a0 * opacity <= 0.001 {
                                continue;
                            }
                            let didx = (cx as usize) * 4;
                            let (or, og, ob) = blend_premul(
                                r,
                                g,
                                b,
                                a0,
                                opacity,
                                dst_row[didx] as f32,
                                dst_row[didx + 1] as f32,
                                dst_row[didx + 2] as f32,
                                blend,
                            );
                            dst_row[didx] = or.clamp(0.0, 255.0) as u8;
                            dst_row[didx + 1] = og.clamp(0.0, 255.0) as u8;
                            dst_row[didx + 2] = ob.clamp(0.0, 255.0) as u8;
                        }
                    });
            }
        }
    }

    let ink_left = anchor_x - (local_ax - sprite.pad as f32) - sprite.extra_pad_x;
    let ink_top = anchor_y - sprite.ink_h as f32 * 0.5 - sprite.extra_pad_y;
    LayerBounds {
        id: layer.id,
        kind: BoundKind::Text,
        min_x: (ink_left / cw).clamp(0.0, 1.0),
        min_y: (ink_top / ch).clamp(0.0, 1.0),
        max_x: ((ink_left + sprite.ink_w as f32 + sprite.extra_pad_x * 2.0) / cw).clamp(0.0, 1.0),
        max_y: ((ink_top + sprite.ink_h as f32 + sprite.extra_pad_y * 2.0) / ch).clamp(0.0, 1.0),
    }
}

#[inline]
fn sample_alpha_bilinear(buf: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    if w == 0 || h == 0 || x < 0.0 || y < 0.0 || x > (w - 1) as f32 || y > (h - 1) as f32 {
        return 0.0;
    }
    let x0 = x as usize;
    let y0 = y as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let r0 = y0 * w;
    let r1 = y1 * w;
    let v00 = buf[r0 + x0];
    let v10 = buf[r0 + x1];
    let v01 = buf[r1 + x0];
    let v11 = buf[r1 + x1];
    (v00 * (1.0 - fx) + v10 * fx) * (1.0 - fy) + (v01 * (1.0 - fx) + v11 * fx) * fy
}

/// Fast circular morphological dilation for crisp rounded text strokes/outlines.
pub(crate) fn dilate_circle(src: &[f32], w: usize, h: usize, radius: f32) -> Vec<f32> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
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
        for (x, cell) in row.iter_mut().enumerate() {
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
            *cell = best;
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
        for (x, cell) in drow.iter_mut().enumerate() {
            let sx = x as i32 - ix;
            if sx >= 0 && sx < w as i32 {
                *cell = srow[sx as usize];
            }
        }
    }
    out
}

/// Fast O(W*H) 3-pass separable box blur approximating a Gaussian with sigma = radius.
pub fn gaussian_blur_rgba(src: &RgbaImage, sigma: f32) -> RgbaImage {
    let w = src.width() as usize;
    let h = src.height() as usize;
    if w == 0 || h == 0 || sigma < 0.3 {
        return src.clone();
    }

    let n = w * h;
    let raw = src.as_raw();

    let mut r = vec![0.0f32; n];
    let mut g = vec![0.0f32; n];
    let mut b = vec![0.0f32; n];

    // Parallel RGBA -> planar unpack
    r.par_chunks_mut(w)
        .zip(g.par_chunks_mut(w))
        .zip(b.par_chunks_mut(w))
        .zip(raw.par_chunks_exact(w * 4))
        .for_each(|(((rr, gg), bb), src_row)| {
            for x in 0..w {
                let idx = x * 4;
                rr[x] = src_row[idx] as f32;
                gg[x] = src_row[idx + 1] as f32;
                bb[x] = src_row[idx + 2] as f32;
            }
        });

    // Blur R, G, B in parallel (each channel runs sequentially to avoid nested Rayon contention)
    let mut channels = [&mut r, &mut g, &mut b];
    channels.par_iter_mut().for_each(|ch| {
        gaussian_blur_f32_channel_inner(ch, w, h, sigma, false);
    });

    // Parallel planar -> RGBA pack
    let mut out = RgbaImage::new(src.width(), src.height());
    out.as_mut()
        .par_chunks_mut(w * 4)
        .zip(raw.par_chunks_exact(w * 4))
        .zip(r.par_chunks_exact(w))
        .zip(g.par_chunks_exact(w))
        .zip(b.par_chunks_exact(w))
        .for_each(|((((dst_row, src_row), rr), gg), bb)| {
            for x in 0..w {
                let idx = x * 4;
                dst_row[idx] = rr[x].clamp(0.0, 255.0) as u8;
                dst_row[idx + 1] = gg[x].clamp(0.0, 255.0) as u8;
                dst_row[idx + 2] = bb[x].clamp(0.0, 255.0) as u8;
                dst_row[idx + 3] = src_row[idx + 3];
            }
        });
    out
}

/// 3-pass sliding-window box blur on a single f32 channel (O(W*H) regardless of sigma).
pub(crate) fn gaussian_blur_f32_channel(buf: &mut [f32], w: usize, h: usize, sigma: f32) {
    gaussian_blur_f32_channel_inner(buf, w, h, sigma, true);
}

fn gaussian_blur_f32_channel_inner(
    buf: &mut [f32],
    w: usize,
    h: usize,
    sigma: f32,
    parallel_rows: bool,
) {
    if w == 0 || h == 0 || sigma < 0.3 {
        return;
    }
    let boxes = boxes_for_gauss(sigma, 3);
    let mut tmp = vec![0.0f32; w * h];
    let mut acc = vec![0.0f32; w];
    for &b in &boxes {
        let r = ((b - 1) / 2) as usize;
        if r == 0 {
            continue;
        }
        if parallel_rows {
            box_blur_h(buf, &mut tmp, w, h, r);
        } else {
            box_blur_h_seq(buf, &mut tmp, w, h, r);
        }
        box_blur_v(&tmp, buf, w, h, r, &mut acc);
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

#[inline(always)]
fn box_blur_h_row(srow: &[f32], drow: &mut [f32], w: usize, r: usize, r_plus_1: f32, iarr: f32) {
    let fv = srow[0];
    if w > 2 * r {
        let lv = srow[w - 1];
        let mut val = r_plus_1 * fv;
        for &v in &srow[1..=r] {
            val += v;
        }
        drow[0] = val * iarr;

        for x in 1..=r {
            val += srow[x + r] - fv;
            drow[x] = val * iarr;
        }
        for x in (r + 1)..(w - r) {
            val += srow[x + r] - srow[x - r - 1];
            drow[x] = val * iarr;
        }
        for x in (w - r)..w {
            val += lv - srow[x - r - 1];
            drow[x] = val * iarr;
        }
    } else {
        let wi = w as isize;
        let ri = r as isize;
        let mut val = r_plus_1 * fv;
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

/// Sequential row-wise horizontal box blur (used when outer channels are already parallelized).
fn box_blur_h_seq(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    if w == 0 || h == 0 {
        return;
    }
    if w == 1 || r == 0 {
        dst[..w * h].copy_from_slice(&src[..w * h]);
        return;
    }
    let iarr = 1.0 / (r + r + 1) as f32;
    let r_plus_1 = r as f32 + 1.0;
    for y in 0..h {
        let off = y * w;
        box_blur_h_row(&src[off..off + w], &mut dst[off..off + w], w, r, r_plus_1, iarr);
    }
}

/// Parallel row-wise horizontal sliding-window box blur.
fn box_blur_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    if w == 0 || h == 0 {
        return;
    }
    if w == 1 || r == 0 {
        dst[..w * h].copy_from_slice(&src[..w * h]);
        return;
    }

    let iarr = 1.0 / (r + r + 1) as f32;
    let r_plus_1 = r as f32 + 1.0;

    dst[..w * h]
        .par_chunks_mut(w)
        .enumerate()
        .for_each(|(y, drow)| {
            let srow = &src[y * w..(y + 1) * w];
            box_blur_h_row(srow, drow, w, r, r_plus_1, iarr);
        });
}

/// Cache-friendly ROW-MAJOR vertical sliding-window box blur (100% sequential L1 access, AVX2 auto-vectorizable).
fn box_blur_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize, acc: &mut [f32]) {
    if w == 0 || h == 0 {
        return;
    }
    if h == 1 || r == 0 {
        dst[..w * h].copy_from_slice(&src[..w * h]);
        return;
    }

    let iarr = 1.0 / (r + r + 1) as f32;
    let r_plus_1 = r as f32 + 1.0;

    let first_row = &src[..w];
    let acc = &mut acc[..w];
    for (a, &fv) in acc.iter_mut().zip(first_row.iter()) {
        *a = fv * r_plus_1;
    }
    for j in 1..=r {
        let row_y = j.min(h - 1);
        let srow = &src[row_y * w..][..w];
        for (a, &v) in acc.iter_mut().zip(srow.iter()) {
            *a += v;
        }
    }

    // Write y = 0
    {
        let drow = &mut dst[..w];
        for (d, &a) in drow.iter_mut().zip(acc.iter()) {
            *d = a * iarr;
        }
    }

    // Sweep y = 1..h sequentially in row-major order
    let hi = h as isize;
    let ri = r as isize;
    for y in 1..h {
        let add_y = (y as isize + ri).clamp(0, hi - 1) as usize;
        let sub_y = (y as isize - ri - 1).clamp(0, hi - 1) as usize;
        let add_row = &src[add_y * w..][..w];
        let sub_row = &src[sub_y * w..][..w];
        let drow = &mut dst[y * w..][..w];
        for (((a, d), &add), &sub) in acc
            .iter_mut()
            .zip(drow.iter_mut())
            .zip(add_row.iter())
            .zip(sub_row.iter())
        {
            let v = *a + add - sub;
            *a = v;
            *d = v * iarr;
        }
    }
}

/// Fast bilinear RGB sampler for opaque RGBA buffers (skips alpha interpolation).
#[inline(always)]
fn sample_bilinear_rgb(buf: &[u8], w: i32, h: i32, x: f32, y: f32) -> [f32; 3] {
    if w <= 0 || h <= 0 {
        return [0.0; 3];
    }
    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;
    let x = x.max(0.0).min(max_x);
    let y = y.max(0.0).min(max_y);
    let x0 = x as i32;
    let y0 = y as i32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;

    let row0 = (y0 * w) as usize;
    let row1 = (y1 * w) as usize;
    let i00 = (row0 + x0 as usize) * 4;
    let i10 = (row0 + x1 as usize) * 4;
    let i01 = (row1 + x0 as usize) * 4;
    let i11 = (row1 + x1 as usize) * 4;

    let fx1 = 1.0 - fx;
    let fy1 = 1.0 - fy;
    let w00 = fx1 * fy1;
    let w10 = fx * fy1;
    let w01 = fx1 * fy;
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
    ]
}

#[inline]
fn sample_bilinear_f32(buf: &[u8], w: i32, h: i32, x: f32, y: f32) -> [f32; 4] {
    if w <= 0 || h <= 0 {
        return [0.0; 4];
    }
    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;
    let x = x.max(0.0).min(max_x);
    let y = y.max(0.0).min(max_y);
    let x0 = x as i32;
    let y0 = y as i32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;

    let row0 = (y0 * w) as usize;
    let row1 = (y1 * w) as usize;
    let i00 = (row0 + x0 as usize) * 4;
    let i10 = (row0 + x1 as usize) * 4;
    let i01 = (row1 + x0 as usize) * 4;
    let i11 = (row1 + x1 as usize) * 4;

    let fx1 = 1.0 - fx;
    let fy1 = 1.0 - fy;
    let w00 = fx1 * fy1;
    let w10 = fx * fy1;
    let w01 = fx1 * fy;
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
    if w == 0 || h == 0 {
        return [0.0; 4];
    }
    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;
    let x = x.max(0.0).min(max_x);
    let y = y.max(0.0).min(max_y);
    let x0 = (x as usize).min(w - 1);
    let y0 = (y as usize).min(h - 1);
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;

    let row0 = y0 * w;
    let row1 = y1 * w;
    let i00 = (row0 + x0) * 4;
    let i10 = (row0 + x1) * 4;
    let i01 = (row1 + x0) * 4;
    let i11 = (row1 + x1) * 4;

    let fx1 = 1.0 - fx;
    let fy1 = 1.0 - fy;
    let w00 = fx1 * fy1;
    let w10 = fx * fy1;
    let w01 = fx1 * fy;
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
    Some(inv)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::FontLibrary;
    use crate::model::{
        apply_style_preset, GradientCategory, OuterRimMode, ThumbnailProject, GRADIENT_PRESETS,
    };
    use std::time::Instant;

    fn make_synthetic_bg(w: u32, h: u32) -> RgbaImage {
        let mut img = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let r = ((x * 255) / w.max(1)) as u8;
                let g = ((y * 255) / h.max(1)) as u8;
                let b = (((x ^ y) * 3) & 255) as u8;
                img.put_pixel(x, y, image::Rgba([r, g, b, 255]));
            }
        }
        img
    }

    #[test]
    fn test_all_72_gradients_and_presets() {
        assert_eq!(GRADIENT_PRESETS.len(), 72, "Expected 72 curated gradients");
        for cat in GradientCategory::ALL {
            let count = GRADIENT_PRESETS.iter().filter(|g| g.category == *cat).count();
            assert_eq!(count, 9, "Category {:?} should have 9 presets", cat);
        }

        let mut fonts = FontLibrary::scan_system();
        let bg = make_synthetic_bg(1280, 720);
        let mut engine = RenderEngine::new();
        let mut proj = ThumbnailProject::new_default(fonts.default_font_name.clone());

        // Test every preset key
        let keys = [
            "pink_blue",
            "cyan_purple",
            "pastel_pink",
            "neon_tri",
            "diag_cyan_pink",
            "indigo_mint",
            "purple_cyan",
            "chrome_right",
            "sunset_fire",
            "emerald_ice",
        ];
        for key in keys {
            apply_style_preset(&mut proj, key);
            let (out, bounds) = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 533, 300, true, true);
            assert_eq!(out.dimensions(), (533, 300));
            assert!(!bounds.is_empty());
        }

        // Test all 72 gradients including 3-stop mid interpolation
        for (idx, preset) in GRADIENT_PRESETS.iter().enumerate() {
            proj.texts[0].fill.color_start = preset.start;
            proj.texts[0].fill.color_mid = preset.mid;
            proj.texts[0].fill.color_end = preset.end;
            proj.texts[0].fill.angle_deg = preset.angle_deg;
            let s0 = proj.texts[0].fill.sample(0.0);
            let s5 = proj.texts[0].fill.sample(0.5);
            let s1 = proj.texts[0].fill.sample(1.0);
            assert_eq!(s0, preset.start, "Preset {} start mismatch", idx);
            assert_eq!(s1, preset.end, "Preset {} end mismatch", idx);
            if let Some(m) = preset.mid {
                assert_eq!(s5, m, "Preset {} mid mismatch", idx);
            }
        }
    }

    #[test]
    fn test_edge_cases_no_panic() {
        let mut fonts = FontLibrary::scan_system();
        let bg = make_synthetic_bg(640, 360);
        let mut engine = RenderEngine::new();
        let mut proj = ThumbnailProject::new_default(fonts.default_font_name.clone());

        // Empty text
        proj.texts[0].text.clear();
        proj.texts[1].text.clear();
        let (out, _) = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 320, 180, true, true);
        assert_eq!(out.dimensions(), (320, 180));

        // Max blur sliders + Outline + Glow + Shadow + SolidColor rim + rotated text
        proj.texts[0].text = "EXTREME".to_string();
        proj.texts[0].outline_enabled = true;
        proj.texts[0].outline_width = 18.0;
        proj.texts[0].glow_enabled = true;
        proj.texts[0].glow_radius = 40.0;
        proj.texts[0].glow_intensity = 1.5;
        proj.texts[0].glow_match_text = false;
        proj.texts[0].rotation_deg = 22.5;
        proj.blur.zoom_blur = 100.0;
        proj.blur.radial_blur_deg = 30.0;
        proj.blur.gaussian_blur = 30.0;
        proj.frame.rim_mode = OuterRimMode::SolidColor;
        proj.frame.border_shadow_blur = 30.0;
        let (out2, bounds2) = engine.render_ex(&proj, Some(&bg), 2, &mut fonts, 640, 360, true, false);
        assert_eq!(out2.dimensions(), (640, 360));
        assert!(!bounds2.is_empty());

        // No background (placeholder mode)
        let (out3, _) = engine.render_ex(&proj, None, 0, &mut fonts, 320, 180, true, true);
        assert_eq!(out3.dimensions(), (320, 180));
    }

    #[test]
    fn bench_blur_sliders_and_caching() {
        let mut fonts = FontLibrary::scan_system();
        let bg = make_synthetic_bg(1920, 1080);
        let mut engine = RenderEngine::new();
        let mut proj = ThumbnailProject::new_default(fonts.default_font_name.clone());
        proj.texts[0].text = "INSANE".to_string();
        proj.texts[1].text = "CONFIG".to_string();
        proj.texts[1].visible = true;
        proj.blur.zoom_blur = 35.0;
        proj.blur.radial_blur_deg = 4.0;
        proj.blur.gaussian_blur = 5.0;
        proj.frame.enabled = true;

        // 1. Cold full preview (960x540, HQ)
        let t0 = Instant::now();
        let _ = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 960, 540, true, false);
        let cold_hq_ms = t0.elapsed().as_secs_f64() * 1000.0;

        // 2. Warm interactive prime (533x300)
        let _ = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 533, 300, true, true);

        // 3. Gaussian Blur slider drag (20 steps, interactive 533x300)
        let t1 = Instant::now();
        for i in 0..20 {
            proj.blur.gaussian_blur = 1.0 + i as f32 * 0.8;
            let _ = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 533, 300, true, true);
        }
        let gauss_drag_avg_ms = t1.elapsed().as_secs_f64() * 1000.0 / 20.0;

        // 4. Zoom Blur slider drag (20 steps, interactive 533x300)
        let t2 = Instant::now();
        for i in 0..20 {
            proj.blur.zoom_blur = 5.0 + i as f32 * 3.0;
            let _ = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 533, 300, true, true);
        }
        let zoom_drag_avg_ms = t2.elapsed().as_secs_f64() * 1000.0 / 20.0;

        // 5. Radial Blur slider drag (20 steps, interactive 533x300)
        let t3 = Instant::now();
        for i in 0..20 {
            proj.blur.radial_blur_deg = 1.0 + i as f32 * 0.6;
            let _ = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 533, 300, true, true);
        }
        let radial_drag_avg_ms = t3.elapsed().as_secs_f64() * 1000.0 / 20.0;

        // 6. Border Size slider drag (20 steps, interactive 533x300)
        let t4 = Instant::now();
        for i in 0..20 {
            proj.frame.margin_x = 12.0 + i as f32 * 2.0;
            proj.frame.margin_y = 12.0 + i as f32 * 2.0;
            let _ = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 533, 300, true, true);
        }
        let border_drag_avg_ms = t4.elapsed().as_secs_f64() * 1000.0 / 20.0;

        // 7. Text Position Dragging (30 steps at FULL 960x540!)
        let _ = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 960, 540, true, false);
        let t5 = Instant::now();
        for i in 0..30 {
            proj.texts[0].x = 0.35 + i as f32 * 0.01;
            proj.texts[0].y = 0.45 + (i % 5) as f32 * 0.01;
            let _ = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 960, 540, true, false);
        }
        let text_drag_hq_avg_ms = t5.elapsed().as_secs_f64() * 1000.0 / 30.0;

        // 8. Full 1280x720 HQ export (no cache)
        let t6 = Instant::now();
        let _ = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 1280, 720, false, false);
        let export_720p_ms = t6.elapsed().as_secs_f64() * 1000.0;

        println!("=== RENDER PERFORMANCE BENCHMARK ===");
        println!("Cold 960x540 HQ (Zoom+Radial+Gauss+Glow+Border): {:.2} ms", cold_hq_ms);
        println!("Gaussian Blur drag (533x300 interactive):         {:.2} ms/frame ({:.0} FPS)", gauss_drag_avg_ms, 1000.0 / gauss_drag_avg_ms.max(0.01));
        println!("Zoom Blur drag     (533x300 interactive):         {:.2} ms/frame ({:.0} FPS)", zoom_drag_avg_ms, 1000.0 / zoom_drag_avg_ms.max(0.01));
        println!("Radial Blur drag   (533x300 interactive):         {:.2} ms/frame ({:.0} FPS)", radial_drag_avg_ms, 1000.0 / radial_drag_avg_ms.max(0.01));
        println!("Border Size drag   (533x300 interactive):         {:.2} ms/frame ({:.0} FPS)", border_drag_avg_ms, 1000.0 / border_drag_avg_ms.max(0.01));
        println!("Text Dragging      (960x540 FULL HQ):             {:.2} ms/frame ({:.0} FPS)", text_drag_hq_avg_ms, 1000.0 / text_drag_hq_avg_ms.max(0.01));
        println!("Full 1280x720 Export (uncached HQ):               {:.2} ms", export_720p_ms);

        assert!(gauss_drag_avg_ms < 25.0, "Gaussian drag too slow: {:.2}ms", gauss_drag_avg_ms);
        assert!(zoom_drag_avg_ms < 35.0, "Zoom drag too slow: {:.2}ms", zoom_drag_avg_ms);
        assert!(radial_drag_avg_ms < 35.0, "Radial drag too slow: {:.2}ms", radial_drag_avg_ms);
        assert!(border_drag_avg_ms < 20.0, "Border drag too slow: {:.2}ms", border_drag_avg_ms);
        assert!(text_drag_hq_avg_ms < 15.0, "Text drag too slow: {:.2}ms", text_drag_hq_avg_ms);
    }

    #[test]
    fn test_real_layer_system_z_order_blend_bg() {
        let mut fonts = FontLibrary::scan_system();
        let bg = make_synthetic_bg(640, 360);
        let mut engine = RenderEngine::new();
        let mut proj = ThumbnailProject::new_default(fonts.default_font_name.clone());

        proj.frame.enabled = false;
        proj.bg_visible = false;
        proj.bg_solid_color = [10, 20, 30];

        proj.texts[0].text = "W".to_string();
        proj.texts[0].font_size = 380.0;
        proj.texts[0].x = 0.5;
        proj.texts[0].y = 0.5;
        proj.texts[0].fill.use_gradient = false;
        proj.texts[0].fill.color_start = [255, 0, 0];
        proj.texts[0].glow_enabled = false;
        proj.texts[0].shadow_enabled = false;

        proj.texts[1].visible = true;
        proj.texts[1].text = "W".to_string();
        proj.texts[1].font_size = 380.0;
        proj.texts[1].x = 0.5;
        proj.texts[1].y = 0.5;
        proj.texts[1].fill.use_gradient = false;
        proj.texts[1].fill.color_start = [0, 0, 255];
        proj.texts[1].glow_enabled = false;
        proj.texts[1].shadow_enabled = false;

        let (img_red_top, bounds1) =
            engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 320, 180, true, false);
        assert_eq!(
            img_red_top.get_pixel(0, 0).0,
            [10, 20, 30, 255],
            "bg_visible=false must render solid color"
        );
        assert_eq!(bounds1.last().unwrap().id, 1, "Topmost bound must be Text(1)");

        assert!(proj.move_layer_up(LayerRef::Text(2)));
        let (img_blue_top, bounds2) =
            engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 320, 180, true, false);
        assert_eq!(
            bounds2.last().unwrap().id,
            2,
            "After move_layer_up, topmost bound must be Text(2)"
        );

        let red_px_1 = img_red_top.pixels().filter(|p| p.0[0] > 200 && p.0[2] < 50).count();
        let blue_px_1 = img_red_top.pixels().filter(|p| p.0[2] > 200 && p.0[0] < 50).count();
        let red_px_2 = img_blue_top.pixels().filter(|p| p.0[0] > 200 && p.0[2] < 50).count();
        let blue_px_2 = img_blue_top.pixels().filter(|p| p.0[2] > 200 && p.0[0] < 50).count();
        assert!(red_px_1 > 500 && blue_px_1 == 0, "Expected red on top before reorder (r={red_px_1}, b={blue_px_1})");
        assert!(blue_px_2 > 500 && red_px_2 == 0, "Expected blue on top after reorder (r={red_px_2}, b={blue_px_2})");

        let new_id = proj.add_text_layer(fonts.default_font_name.clone(), Some(LayerRef::Text(2)));
        assert_eq!(proj.texts.len(), 3);
        let dup_ref = proj.duplicate_layer(LayerRef::Text(new_id)).unwrap();
        assert_eq!(proj.texts.len(), 4);
        assert!(proj.delete_layer(dup_ref));
        assert_eq!(proj.texts.len(), 3);

        proj.frame.enabled = true;
        assert!(proj.move_layer_to_top(LayerRef::BorderFrame));
        assert_eq!(proj.layer_order.last().copied(), Some(LayerRef::BorderFrame));
        assert!(proj.move_layer_to_bottom(LayerRef::BorderFrame));
        assert_eq!(proj.layer_order.first().copied(), Some(LayerRef::BorderFrame));
        assert!(proj.reorder_layer_display(LayerRef::BorderFrame, 0));
        assert_eq!(proj.layer_order.last().copied(), Some(LayerRef::BorderFrame));
        for &mode in BlendMode::ALL {
            proj.texts[0].blend_mode = mode;
            proj.texts[0].opacity = 0.7;
            let (out, _) = engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 320, 180, true, false);
            assert_eq!(out.dimensions(), (320, 180));
        }
    }

    #[test]
    fn test_all_thumbnail_styles_and_3d_text() {
        use crate::model::{OverlayLayer, ParticleKind, StickerKind, ThumbnailStyle};
        let mut fonts = FontLibrary::scan_system();
        let bg = make_synthetic_bg(640, 360);
        let mut engine = RenderEngine::new();
        let def_f = fonts.default_font_name.clone();
        let ch_f = fonts.preferred_chunky_3d_font();
        let mc_f = fonts.preferred_minecraft_font();

        assert_eq!(
            ThumbnailStyle::ALL.len(),
            12,
            "Expected all 12 v2.0 ThumbnailStyle templates"
        );

        for &style in ThumbnailStyle::ALL {
            let proj = style.build_project(def_f.clone(), ch_f.clone(), mc_f.clone());
            assert_eq!(ThumbnailStyle::from_key(style.key()), Some(style));
            let (out, bounds) =
                engine.render_ex(&proj, Some(&bg), 1, &mut fonts, 480, 270, false, false);
            assert_eq!(out.dimensions(), (480, 270));
            assert!(
                bounds.iter().any(|b| b.kind == BoundKind::Text),
                "Style {:?} should render text bounds",
                style
            );
            if !proj.stickers.is_empty() {
                assert!(
                    bounds.iter().any(|b| b.kind == BoundKind::Sticker),
                    "Style {:?} with stickers should render sticker bounds",
                    style
                );
            }
        }

        // Verify 3D extrusion + bevel + nametag plate + 3D text tilt + bottom fade + god rays + starbursts
        let mut smp = ThumbnailStyle::Smp3dStory.build_project(def_f.clone(), ch_f.clone(), mc_f.clone());
        smp.texts[0].tilt_pitch_deg = -12.0;
        smp.texts[0].tilt_yaw_deg = 8.0;
        let (out_tilted, bounds_tilted) =
            engine.render_ex(&smp, Some(&bg), 1, &mut fonts, 640, 360, true, false);
        assert_eq!(out_tilted.dimensions(), (640, 360));
        assert_eq!(
            bounds_tilted
                .iter()
                .filter(|b| b.kind == BoundKind::Text)
                .count(),
            3,
            "SMP 3D style should render 3 text layers"
        );

        // Verify v2.0 typography (arc bend, faux-italic skew, uppercase, metallic sheen, double stroke) + auto enhance
        let mut pro = ThumbnailStyle::ChromeShowcase.build_project(def_f, ch_f, mc_f);
        pro.apply_auto_enhance();
        pro.texts[0].text = "metal arc!".to_string();
        pro.texts[0].uppercase = true;
        pro.texts[0].arc_bend = 0.42;
        pro.texts[0].skew_deg = -14.0;
        pro.texts[0].metallic_sheen = 0.85;
        pro.texts[0].outline_enabled = true;
        pro.texts[0].outline_width = 7.0;
        pro.texts[0].outer_stroke_enabled = true;
        pro.texts[0].outer_stroke_color = [255, 255, 255];
        pro.texts[0].outer_stroke_width = 6.0;
        pro.texts[1].arc_bend = -0.30;
        pro.texts[1].skew_deg = 10.0;

        // Test both back particles and front particles with Stage-1 caching
        pro.particles.kind = ParticleKind::Embers;
        pro.particles.density = 0.55;
        pro.particles.intensity = 0.75;
        pro.particles.in_front_of_text = false;
        let (out_back, bounds_back) =
            engine.render_ex(&pro, Some(&bg), 2, &mut fonts, 640, 360, true, true);
        assert_eq!(out_back.dimensions(), (640, 360));
        assert!(bounds_back.iter().any(|b| b.kind == BoundKind::Text));

        pro.particles.in_front_of_text = true;
        let (out_front, _) =
            engine.render_ex(&pro, Some(&bg), 2, &mut fonts, 640, 360, true, false);
        assert_eq!(out_front.dimensions(), (640, 360));

        // Test every StickerKind produces a Sticker bound
        for &kind in StickerKind::ALL {
            pro.add_sticker_layer(kind, None);
        }
        let (out_stickers, bounds_stickers) =
            engine.render_ex(&pro, Some(&bg), 2, &mut fonts, 480, 270, true, false);
        assert_eq!(out_stickers.dimensions(), (480, 270));
        let sticker_bounds = bounds_stickers
            .iter()
            .filter(|b| b.kind == BoundKind::Sticker)
            .count();
        assert_eq!(
            sticker_bounds,
            StickerKind::ALL.len(),
            "All StickerKind variants should produce BoundKind::Sticker bounds"
        );

        // Test magic cutout + stroked overlay preprocessing cache
        let mut ov_img = RgbaImage::new(96, 96);
        for y in 0..96 {
            for x in 0..96 {
                let inside = (x as i32 - 48).pow(2) + (y as i32 - 48).pow(2) < 28 * 28;
                let px = if inside {
                    image::Rgba([240, 60, 40, 255])
                } else {
                    image::Rgba([20, 220, 40, 255])
                };
                ov_img.put_pixel(x, y, px);
            }
        }
        let ov_path = "__test_synthetic_cutout__".to_string();
        engine.overlay_cache.insert(ov_path.clone(), ov_img);
        let ov_id = pro.alloc_id();
        let mut ov = OverlayLayer::new(ov_id, "Cutout".to_string(), ov_path);
        ov.flip_x = true;
        ov.remove_bg_enabled = true;
        ov.stroke_enabled = true;
        ov.stroke_width = 8.0;
        ov.brightness = 0.05;
        ov.contrast = 1.1;
        ov.saturation = 1.15;
        pro.overlays.push(ov);
        pro.insert_layer_above(LayerRef::Overlay(ov_id), None);

        let (_, bounds_ov1) =
            engine.render_ex(&pro, Some(&bg), 2, &mut fonts, 480, 270, true, false);
        assert!(bounds_ov1.iter().any(|b| b.kind == BoundKind::Overlay));
        let cached_count = engine.overlay_processed_cache.len();
        assert_eq!(cached_count, 1, "Processed overlay should be cached");

        // Dragging overlay position should hit the processed overlay cache without re-inserting
        pro.overlays[0].x = 0.65;
        pro.overlays[0].y = 0.42;
        let (_, bounds_ov2) =
            engine.render_ex(&pro, Some(&bg), 2, &mut fonts, 480, 270, true, false);
        assert!(bounds_ov2.iter().any(|b| b.kind == BoundKind::Overlay));
        assert_eq!(
            engine.overlay_processed_cache.len(),
            1,
            "Dragging overlay must reuse cached preprocessed image"
        );
    }
}
