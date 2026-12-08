use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResolutionPreset {
    Hd1080,
    Uhd4k,
    Hd720,
    MatchSource,
}

impl ResolutionPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hd1080 => "1920 × 1080 (YouTube HD)",
            Self::Uhd4k => "3840 × 2160 (4K UHD)",
            Self::Hd720 => "1280 × 720 (HD)",
            Self::MatchSource => "Match Background Size",
        }
    }

    pub fn dimensions(self, src_w: u32, src_h: u32) -> (u32, u32) {
        match self {
            Self::Hd1080 => (1920, 1080),
            Self::Uhd4k => (3840, 2160),
            Self::Hd720 => (1280, 720),
            Self::MatchSource => (src_w.max(64), src_h.max(64)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlurSettings {
    /// Paint.NET-style Zoom Blur amount (0..100). Default ~28.
    pub zoom_blur: f32,
    /// Paint.NET-style Radial (Spin) Blur angle in degrees (0..25). Default ~3.5.
    pub radial_blur_deg: f32,
    /// Gaussian blur radius in pixels (at 1080p reference). Default 0.0.
    pub gaussian_blur: f32,
    /// Blur center X normalized (0.0..1.0). Default 0.5.
    pub center_x: f32,
    /// Blur center Y normalized (0.0..1.0). Default 0.5.
    pub center_y: f32,
    /// Keep center subject sharper inside this normalized radius (0.0 = off).
    pub center_sharp_radius: f32,
    /// Feather softness of the center sharp mask (0.05..0.6).
    pub center_sharp_feather: f32,
    /// Sample quality multiplier (12..48).
    pub quality_samples: u32,
}

impl Default for BlurSettings {
    fn default() -> Self {
        Self {
            zoom_blur: 32.0,
            radial_blur_deg: 0.0,
            gaussian_blur: 3.0,
            center_x: 0.5,
            center_y: 0.5,
            center_sharp_radius: 0.0,
            center_sharp_feather: 0.22,
            quality_samples: 24,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorGradeSettings {
    /// Background zoom factor (1.0..2.5).
    pub bg_zoom: f32,
    /// Background pan X normalized (-0.5..0.5).
    pub bg_pan_x: f32,
    /// Background pan Y normalized (-0.5..0.5).
    pub bg_pan_y: f32,
    /// Brightness adjustment (-0.5..0.5).
    pub brightness: f32,
    /// Contrast multiplier (0.5..1.8).
    pub contrast: f32,
    /// Saturation multiplier (0.0..2.0).
    pub saturation: f32,
    /// Darken background behind text (0.0..0.7).
    pub darken: f32,
    /// Vignette intensity (0.0..1.0).
    pub vignette_strength: f32,
    /// Vignette softness (0.2..1.0).
    pub vignette_softness: f32,
}

impl Default for ColorGradeSettings {
    fn default() -> Self {
        Self {
            bg_zoom: 1.0,
            bg_pan_x: 0.0,
            bg_pan_y: 0.0,
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
            darken: 0.0,
            vignette_strength: 0.0,
            vignette_softness: 0.55,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OuterRimMode {
    /// Exact Paint.NET style: keeps the unblurred outer screenshot rim (HUD/ArrayList/Hotbar).
    SharpScreenshot,
    /// Keeps the outer screenshot rim with light Gaussian blur.
    LightlyBlurred,
    /// Solid color border outside the frame.
    SolidColor,
}

impl OuterRimMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::LightlyBlurred => "Blurred & Brightened Border (Paint.NET Style)",
            Self::SharpScreenshot => "Sharp Screenshot Border",
            Self::SolidColor => "Solid Color Border",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameSettings {
    pub enabled: bool,
    pub rim_mode: OuterRimMode,
    /// Horizontal margin in px at 1920x1080 reference.
    pub margin_x: f32,
    /// Vertical margin in px at 1920x1080 reference.
    pub margin_y: f32,
    pub lock_margin: bool,
    /// Gaussian blur applied to the outer border rim (px at 1080p).
    pub rim_blur: f32,
    /// Brightness boost applied to the outer border rim (-0.5..0.6, default +0.20 like Paint.NET samples!).
    #[serde(default = "default_rim_brightness")]
    pub rim_brightness: f32,
    /// Contrast boost applied to the outer border rim (0.5..1.8).
    #[serde(default = "default_rim_contrast")]
    pub rim_contrast: f32,
    pub rim_solid_color: [u8; 3],
    /// Inner black border line thickness in px at 1080p.
    pub border_thickness: f32,
    /// Gaussian blur on the inner frame line (exact match to Paint.NET drop shadow/glow on frame).
    pub border_shadow_blur: f32,
    /// Opacity of the inner frame line/shadow (0.0..1.0).
    pub border_opacity: f32,
    /// Wide black bloom bleeding inward from the frame border (px at 1080p).
    #[serde(default = "default_bloom_size")]
    pub border_bloom_size: f32,
    /// Strength of the black inner bloom (0.0..1.0).
    #[serde(default = "default_bloom_strength")]
    pub border_bloom_strength: f32,
    pub border_color: [u8; 3],
}

fn default_rim_brightness() -> f32 {
    0.08
}

fn default_rim_contrast() -> f32 {
    1.04
}

fn default_bloom_size() -> f32 {
    45.0
}

fn default_bloom_strength() -> f32 {
    0.27
}

impl Default for FrameSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            rim_mode: OuterRimMode::LightlyBlurred,
            margin_x: 36.0,
            margin_y: 34.0,
            lock_margin: false,
            rim_blur: 5.0,
            rim_brightness: 0.08,
            rim_contrast: 1.04,
            rim_solid_color: [10, 10, 14],
            border_thickness: 5.0,
            border_shadow_blur: 10.0,
            border_opacity: 0.50,
            border_bloom_size: 45.0,
            border_bloom_strength: 0.27,
            border_color: [0, 0, 0],
        }
    }
}

/// All 14 official Paint.NET LayerBlendMode values (matching PaintDotNet.LayerBlendMode).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlendMode {
    Normal,
    Multiply,
    Additive,
    ColorBurn,
    ColorDodge,
    Reflect,
    Glow,
    Overlay,
    Difference,
    Negation,
    Lighten,
    Darken,
    Screen,
    Xor,
}

impl Default for BlendMode {
    fn default() -> Self {
        Self::Normal
    }
}

impl BlendMode {
    pub const ALL: &'static [BlendMode] = &[
        Self::Normal,
        Self::Multiply,
        Self::Additive,
        Self::ColorBurn,
        Self::ColorDodge,
        Self::Reflect,
        Self::Glow,
        Self::Overlay,
        Self::Difference,
        Self::Negation,
        Self::Lighten,
        Self::Darken,
        Self::Screen,
        Self::Xor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiply => "Multiply",
            Self::Additive => "Additive",
            Self::ColorBurn => "Color Burn",
            Self::ColorDodge => "Color Dodge",
            Self::Reflect => "Reflect",
            Self::Glow => "Glow",
            Self::Overlay => "Overlay",
            Self::Difference => "Difference",
            Self::Negation => "Negation",
            Self::Lighten => "Lighten",
            Self::Darken => "Darken",
            Self::Screen => "Screen",
            Self::Xor => "Xor",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayerRef {
    Text(u64),
    Overlay(u64),
    BorderFrame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GradientFill {
    pub use_gradient: bool,
    pub color_start: [u8; 3],
    pub color_mid: Option<[u8; 3]>,
    pub color_end: [u8; 3],
    /// Angle in degrees: 0 = left-to-right, 45 = diagonal, 90 = top-to-bottom.
    pub angle_deg: f32,
}

impl Default for GradientFill {
    fn default() -> Self {
        Self {
            use_gradient: true,
            color_start: [238, 148, 255],
            color_mid: None,
            color_end: [96, 176, 255],
            angle_deg: 0.0,
        }
    }
}

impl GradientFill {
    pub fn sample(&self, t: f32) -> [u8; 3] {
        let t = t.clamp(0.0, 1.0);
        if !self.use_gradient {
            return self.color_start;
        }
        match self.color_mid {
            Some(mid) => {
                if t < 0.5 {
                    lerp_rgb(self.color_start, mid, t * 2.0)
                } else {
                    lerp_rgb(mid, self.color_end, (t - 0.5) * 2.0)
                }
            }
            None => lerp_rgb(self.color_start, self.color_end, t),
        }
    }
}

pub fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLayer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub text: String,
    pub font_name: String,
    /// Font size in px at 1920x1080 reference.
    pub font_size: f32,
    /// Normalized anchor X (0.0..1.0).
    pub x: f32,
    /// Normalized anchor Y (0.0..1.0).
    pub y: f32,
    pub align: TextAlign,
    /// Extra letter spacing in px at 1080p.
    pub letter_spacing: f32,
    /// Line height multiplier for multi-line text.
    pub line_height: f32,
    /// Rotation angle in degrees (-45..45).
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default)]
    pub fill: GradientFill,
    pub opacity: f32,
    #[serde(default)]
    pub blend_mode: BlendMode,
    // Drop shadow (Paint.NET Drop Shadow plugin equivalent)
    pub shadow_enabled: bool,
    pub shadow_color: [u8; 3],
    pub shadow_offset_x: f32,
    pub shadow_offset_y: f32,
    pub shadow_blur: f32,
    pub shadow_opacity: f32,
    // Colored Glow (neon thumbnail glow)
    pub glow_enabled: bool,
    pub glow_match_text: bool,
    pub glow_color: [u8; 3],
    pub glow_radius: f32,
    pub glow_intensity: f32,
    // Outline / Stroke
    #[serde(default)]
    pub outline_enabled: bool,
    #[serde(default)]
    pub outline_color: [u8; 3],
    #[serde(default)]
    pub outline_width: f32,
}

impl TextLayer {
    pub fn default_title(id: u64, font_name: String) -> Self {
        Self {
            id,
            name: "Title".to_string(),
            visible: true,
            text: "Title".to_string(),
            font_name,
            font_size: 245.0,
            x: 0.5,
            y: 0.50,
            align: TextAlign::Center,
            letter_spacing: -2.0,
            line_height: 1.02,
            rotation_deg: 0.0,
            fill: GradientFill {
                use_gradient: true,
                color_start: [168, 66, 255],
                color_mid: None,
                color_end: [94, 236, 255],
                angle_deg: 0.0,
            },
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            shadow_enabled: true,
            shadow_color: [0, 0, 0],
            shadow_offset_x: 0.0,
            shadow_offset_y: 3.0,
            shadow_blur: 8.0,
            shadow_opacity: 0.28,
            glow_enabled: true,
            glow_match_text: true,
            glow_color: [168, 66, 255],
            glow_radius: 5.0,
            glow_intensity: 1.40,
            outline_enabled: false,
            outline_color: [0, 0, 0],
            outline_width: 6.0,
        }
    }

    pub fn default_subtitle(id: u64, font_name: String) -> Self {
        Self {
            id,
            name: "Subtitle".to_string(),
            visible: false,
            text: String::new(),
            font_name,
            font_size: 112.0,
            x: 0.5,
            y: 0.66,
            align: TextAlign::Center,
            letter_spacing: -1.0,
            line_height: 1.08,
            rotation_deg: 0.0,
            fill: GradientFill {
                use_gradient: true,
                color_start: [168, 66, 255],
                color_mid: None,
                color_end: [94, 236, 255],
                angle_deg: 0.0,
            },
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            shadow_enabled: true,
            shadow_color: [0, 0, 0],
            shadow_offset_x: 0.0,
            shadow_offset_y: 3.0,
            shadow_blur: 7.0,
            shadow_opacity: 0.28,
            glow_enabled: true,
            glow_match_text: true,
            glow_color: [168, 66, 255],
            glow_radius: 5.0,
            glow_intensity: 1.40,
            outline_enabled: false,
            outline_color: [0, 0, 0],
            outline_width: 4.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayLayer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub path: String,
    /// Normalized center X (0.0..1.0).
    pub x: f32,
    /// Normalized center Y (0.0..1.0).
    pub y: f32,
    /// Scale relative to canvas height (0.05..2.0).
    pub scale: f32,
    pub opacity: f32,
    #[serde(default)]
    pub blend_mode: BlendMode,
    #[serde(default)]
    pub rotation_deg: f32,
    /// 3D perspective horizontal tilt (-45..45 deg).
    #[serde(default)]
    pub tilt_yaw_deg: f32,
    /// 3D perspective vertical tilt (-45..45 deg).
    #[serde(default)]
    pub tilt_pitch_deg: f32,
    /// Place overlay in front of text (true) or behind text (false).
    #[serde(default)]
    pub above_text: bool,
    pub shadow_enabled: bool,
    pub shadow_blur: f32,
    pub shadow_opacity: f32,
}

impl OverlayLayer {
    pub fn new(id: u64, name: String, path: String) -> Self {
        Self {
            id,
            name,
            visible: true,
            path,
            x: 0.24,
            y: 0.54,
            scale: 0.68,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            rotation_deg: 0.0,
            tilt_yaw_deg: 22.0,
            tilt_pitch_deg: 0.0,
            above_text: false,
            shadow_enabled: true,
            shadow_blur: 18.0,
            shadow_opacity: 0.55,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaskBrushStroke {
    /// Normalized center X (0..1)
    pub x: f32,
    /// Normalized center Y (0..1)
    pub y: f32,
    /// Radius normalized to canvas height (0.01..0.35)
    pub radius: f32,
    /// Softness (0.1..1.0)
    pub softness: f32,
    /// true = paint sharp original background, false = erase back to blurred
    pub sharp: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThumbnailProject {
    pub resolution: ResolutionPreset,
    #[serde(default = "default_true")]
    pub bg_visible: bool,
    #[serde(default = "default_bg_solid")]
    pub bg_solid_color: [u8; 3],
    #[serde(default)]
    pub blur: BlurSettings,
    #[serde(default)]
    pub grade: ColorGradeSettings,
    #[serde(default)]
    pub frame: FrameSettings,
    #[serde(default)]
    pub texts: Vec<TextLayer>,
    #[serde(default)]
    pub overlays: Vec<OverlayLayer>,
    /// True bottom-to-top compositing order (displayed top-to-bottom in the Layers panel).
    #[serde(default)]
    pub layer_order: Vec<LayerRef>,
    /// Hand-painted sharp cutout strokes (lets you keep sword/player sharp over blurred BG).
    #[serde(default)]
    pub sharp_strokes: Vec<MaskBrushStroke>,
    #[serde(default = "default_next_id")]
    pub next_id: u64,
}

fn default_true() -> bool {
    true
}

fn default_bg_solid() -> [u8; 3] {
    [18, 20, 26]
}

fn default_next_id() -> u64 {
    10
}

impl ThumbnailProject {
    pub fn new_default(default_font: String) -> Self {
        Self {
            resolution: ResolutionPreset::Hd1080,
            bg_visible: true,
            bg_solid_color: default_bg_solid(),
            blur: BlurSettings::default(),
            grade: ColorGradeSettings::default(),
            frame: FrameSettings::default(),
            texts: vec![
                TextLayer::default_title(1, default_font.clone()),
                TextLayer::default_subtitle(2, default_font),
            ],
            overlays: Vec::new(),
            layer_order: vec![LayerRef::BorderFrame, LayerRef::Text(2), LayerRef::Text(1)],
            sharp_strokes: Vec::new(),
            next_id: 3,
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let max_existing = self
            .texts
            .iter()
            .map(|t| t.id)
            .chain(self.overlays.iter().map(|o| o.id))
            .max()
            .unwrap_or(0);
        if self.next_id <= max_existing {
            self.next_id = max_existing + 1;
        }
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Returns a clean, deduplicated bottom-to-top layer order.
    /// Automatically migrates legacy projects (whose `layer_order` is empty) in exact legacy z-order.
    pub fn resolved_layer_order(&self) -> Vec<LayerRef> {
        let mut out: Vec<LayerRef> = Vec::with_capacity(self.texts.len() + self.overlays.len() + 1);
        let push_unique = |vec: &mut Vec<LayerRef>, r: LayerRef| {
            if !vec.contains(&r) {
                vec.push(r);
            }
        };

        if self.layer_order.is_empty() {
            // Exact legacy order: BorderFrame -> overlays behind text -> texts (subtitle below title) -> overlays above text
            push_unique(&mut out, LayerRef::BorderFrame);
            for ov in &self.overlays {
                if !ov.above_text {
                    push_unique(&mut out, LayerRef::Overlay(ov.id));
                }
            }
            for t in self.texts.iter().rev() {
                push_unique(&mut out, LayerRef::Text(t.id));
            }
            for ov in &self.overlays {
                if ov.above_text {
                    push_unique(&mut out, LayerRef::Overlay(ov.id));
                }
            }
            return out;
        }

        // Keep existing valid entries in order
        for &r in &self.layer_order {
            let valid = match r {
                LayerRef::BorderFrame => true,
                LayerRef::Text(id) => self.texts.iter().any(|t| t.id == id),
                LayerRef::Overlay(id) => self.overlays.iter().any(|o| o.id == id),
            };
            if valid {
                push_unique(&mut out, r);
            }
        }

        // Ensure BorderFrame and any newly added texts/overlays are always present
        if !out.contains(&LayerRef::BorderFrame) {
            out.insert(0, LayerRef::BorderFrame);
        }
        for ov in &self.overlays {
            push_unique(&mut out, LayerRef::Overlay(ov.id));
        }
        for t in &self.texts {
            push_unique(&mut out, LayerRef::Text(t.id));
        }
        out
    }

    pub fn sync_layer_order(&mut self) {
        self.layer_order = self.resolved_layer_order();
    }

    pub fn insert_layer_above(&mut self, new_ref: LayerRef, after: Option<LayerRef>) {
        self.sync_layer_order();
        self.layer_order.retain(|&r| r != new_ref);
        if let Some(target) = after {
            if let Some(pos) = self.layer_order.iter().position(|&r| r == target) {
                self.layer_order.insert(pos + 1, new_ref);
                return;
            }
        }
        self.layer_order.push(new_ref);
    }

    pub fn add_text_layer(&mut self, font_name: String, after: Option<LayerRef>) -> u64 {
        let id = self.alloc_id();
        let num = self.texts.len() + 1;
        let mut layer = TextLayer::default_title(id, font_name);
        if let Some(base) = self.texts.first() {
            layer.font_name = base.font_name.clone();
            layer.fill = base.fill.clone();
            layer.glow_enabled = base.glow_enabled;
            layer.glow_match_text = base.glow_match_text;
            layer.glow_color = base.glow_color;
            layer.glow_radius = base.glow_radius;
            layer.glow_intensity = base.glow_intensity;
            layer.shadow_enabled = base.shadow_enabled;
            layer.shadow_opacity = base.shadow_opacity;
            layer.outline_enabled = base.outline_enabled;
            layer.outline_width = base.outline_width;
            layer.outline_color = base.outline_color;
        }
        layer.name = format!("Text {num}");
        layer.text = format!("Text {num}");
        layer.font_size = 140.0;
        layer.y = (0.30 + ((num % 4) as f32) * 0.14).clamp(0.18, 0.84);
        self.texts.push(layer);
        self.insert_layer_above(LayerRef::Text(id), after);
        id
    }

    pub fn duplicate_layer(&mut self, target: LayerRef) -> Option<LayerRef> {
        match target {
            LayerRef::Text(id) => {
                let src = self.texts.iter().find(|t| t.id == id)?.clone();
                let new_id = self.alloc_id();
                let mut copy = src;
                copy.id = new_id;
                copy.name = format!("{} Copy", copy.name);
                copy.visible = true;
                copy.x = (copy.x + 0.03).clamp(0.05, 0.95);
                copy.y = (copy.y + 0.04).clamp(0.05, 0.95);
                self.texts.push(copy);
                let new_ref = LayerRef::Text(new_id);
                self.insert_layer_above(new_ref, Some(target));
                Some(new_ref)
            }
            LayerRef::Overlay(id) => {
                let src = self.overlays.iter().find(|o| o.id == id)?.clone();
                let new_id = self.alloc_id();
                let mut copy = src;
                copy.id = new_id;
                copy.name = format!("{} Copy", copy.name);
                copy.visible = true;
                copy.x = (copy.x + 0.04).clamp(0.05, 0.95);
                copy.y = (copy.y + 0.04).clamp(0.05, 0.95);
                self.overlays.push(copy);
                let new_ref = LayerRef::Overlay(new_id);
                self.insert_layer_above(new_ref, Some(target));
                Some(new_ref)
            }
            LayerRef::BorderFrame => None,
        }
    }

    pub fn delete_layer(&mut self, target: LayerRef) -> bool {
        match target {
            LayerRef::Text(id) => {
                let before = self.texts.len();
                self.texts.retain(|t| t.id != id);
                if self.texts.len() != before {
                    self.layer_order.retain(|&r| r != target);
                    return true;
                }
                false
            }
            LayerRef::Overlay(id) => {
                let before = self.overlays.len();
                self.overlays.retain(|o| o.id != id);
                if self.overlays.len() != before {
                    self.layer_order.retain(|&r| r != target);
                    return true;
                }
                false
            }
            LayerRef::BorderFrame => false,
        }
    }

    pub fn move_layer_up(&mut self, target: LayerRef) -> bool {
        self.sync_layer_order();
        if let Some(pos) = self.layer_order.iter().position(|&r| r == target) {
            if pos + 1 < self.layer_order.len() {
                self.layer_order.swap(pos, pos + 1);
                return true;
            }
        }
        false
    }

    pub fn move_layer_down(&mut self, target: LayerRef) -> bool {
        self.sync_layer_order();
        if let Some(pos) = self.layer_order.iter().position(|&r| r == target) {
            if pos > 0 {
                self.layer_order.swap(pos, pos - 1);
                return true;
            }
        }
        false
    }

    pub fn move_layer_to_top(&mut self, target: LayerRef) -> bool {
        self.sync_layer_order();
        if let Some(pos) = self.layer_order.iter().position(|&r| r == target) {
            if pos + 1 < self.layer_order.len() {
                let item = self.layer_order.remove(pos);
                self.layer_order.push(item);
                return true;
            }
        }
        false
    }

    pub fn move_layer_to_bottom(&mut self, target: LayerRef) -> bool {
        self.sync_layer_order();
        if let Some(pos) = self.layer_order.iter().position(|&r| r == target) {
            if pos > 0 {
                let item = self.layer_order.remove(pos);
                self.layer_order.insert(0, item);
                return true;
            }
        }
        false
    }

    /// Reorders `src` to land at `dst_display_idx` (where 0 = topmost displayed layer, len-1 = bottommost).
    pub fn reorder_layer_display(&mut self, src: LayerRef, dst_display_idx: usize) -> bool {
        self.sync_layer_order();
        let len = self.layer_order.len();
        if len < 2 {
            return false;
        }
        let Some(src_pos) = self.layer_order.iter().position(|&r| r == src) else {
            return false;
        };
        let target_pos = (len - 1).saturating_sub(dst_display_idx.min(len - 1));
        if src_pos == target_pos {
            return false;
        }
        let item = self.layer_order.remove(src_pos);
        let clamped = target_pos.min(self.layer_order.len());
        self.layer_order.insert(clamped, item);
        true
    }

    pub fn can_move_up(&self, target: LayerRef) -> bool {
        let order = self.resolved_layer_order();
        order
            .iter()
            .position(|&r| r == target)
            .map_or(false, |pos| pos + 1 < order.len())
    }

    pub fn can_move_down(&self, target: LayerRef) -> bool {
        let order = self.resolved_layer_order();
        order
            .iter()
            .position(|&r| r == target)
            .map_or(false, |pos| pos > 0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientCategory {
    Neon,
    Pastel,
    FireGold,
    IceOcean,
    MintToxic,
    PurplePink,
    ChromeDark,
    TriColor,
}

impl GradientCategory {
    pub const ALL: &'static [GradientCategory] = &[
        Self::Neon,
        Self::Pastel,
        Self::FireGold,
        Self::IceOcean,
        Self::MintToxic,
        Self::PurplePink,
        Self::ChromeDark,
        Self::TriColor,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Neon => "Neon",
            Self::Pastel => "Pastel",
            Self::FireGold => "Fire & Gold",
            Self::IceOcean => "Ice & Ocean",
            Self::MintToxic => "Mint & Lime",
            Self::PurplePink => "Purple & Pink",
            Self::ChromeDark => "Chrome & Mono",
            Self::TriColor => "3-Stop",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GradientPreset {
    pub name: &'static str,
    pub category: GradientCategory,
    pub start: [u8; 3],
    pub mid: Option<[u8; 3]>,
    pub end: [u8; 3],
    pub angle_deg: f32,
}

/// 72 curated high-contrast YouTube thumbnail gradient presets across 8 categories.
/// Indices 0..12 preserve the original core combos so existing styles stay identical.
pub const GRADIENT_PRESETS: &[GradientPreset] = &[
    // ── Original 12 core favorites (indices 0..12) ─────────────────────────────────
    GradientPreset { name: "Pastel Blossom", category: GradientCategory::Pastel, start: [244, 214, 255], mid: None, end: [255, 144, 232], angle_deg: 0.0 },
    GradientPreset { name: "Pink Sky", category: GradientCategory::Neon, start: [236, 146, 255], mid: None, end: [94, 174, 255], angle_deg: 0.0 },
    GradientPreset { name: "Cyan Violet", category: GradientCategory::Neon, start: [141, 240, 255], mid: None, end: [126, 96, 255], angle_deg: 0.0 },
    GradientPreset { name: "Cyber Tri-Glow", category: GradientCategory::TriColor, start: [72, 232, 255], mid: Some([255, 146, 240]), end: [72, 232, 255], angle_deg: 0.0 },
    GradientPreset { name: "Hyper Flame", category: GradientCategory::Neon, start: [255, 92, 46], mid: None, end: [255, 42, 224], angle_deg: 0.0 },
    GradientPreset { name: "Indigo Mint", category: GradientCategory::MintToxic, start: [90, 98, 255], mid: None, end: [176, 255, 190], angle_deg: 0.0 },
    GradientPreset { name: "Diag Neon Pink", category: GradientCategory::Neon, start: [106, 212, 255], mid: None, end: [248, 132, 255], angle_deg: 45.0 },
    GradientPreset { name: "Ultraviolet Cyan", category: GradientCategory::Neon, start: [168, 66, 255], mid: None, end: [94, 236, 255], angle_deg: 0.0 },
    GradientPreset { name: "Electric Magenta", category: GradientCategory::PurplePink, start: [118, 98, 255], mid: None, end: [255, 48, 196], angle_deg: 0.0 },
    GradientPreset { name: "Plasma Pulse", category: GradientCategory::Neon, start: [242, 70, 255], mid: None, end: [43, 139, 255], angle_deg: 0.0 },
    GradientPreset { name: "Liquid Chrome", category: GradientCategory::ChromeDark, start: [152, 152, 158], mid: Some([232, 232, 236]), end: [255, 255, 255], angle_deg: 90.0 },
    GradientPreset { name: "Solar Gold", category: GradientCategory::FireGold, start: [255, 232, 110], mid: None, end: [255, 128, 32], angle_deg: 90.0 },

    // ── Neon (indices 12..15) ──────────────────────────────────────────────────────
    GradientPreset { name: "Synthwave Beam", category: GradientCategory::Neon, start: [255, 36, 152], mid: None, end: [0, 234, 255], angle_deg: 0.0 },
    GradientPreset { name: "Laser Lime-Cyan", category: GradientCategory::Neon, start: [190, 255, 42], mid: None, end: [0, 240, 255], angle_deg: 0.0 },
    GradientPreset { name: "Volt Overdrive", category: GradientCategory::Neon, start: [255, 240, 56], mid: None, end: [255, 48, 178], angle_deg: 45.0 },

    // ── Pastel (indices 15..23) ────────────────────────────────────────────────────
    GradientPreset { name: "Sakura Cream", category: GradientCategory::Pastel, start: [255, 168, 198], mid: None, end: [255, 232, 244], angle_deg: 0.0 },
    GradientPreset { name: "Cotton Candy", category: GradientCategory::Pastel, start: [255, 178, 230], mid: None, end: [154, 224, 255], angle_deg: 0.0 },
    GradientPreset { name: "Peach Sorbet", category: GradientCategory::Pastel, start: [255, 166, 146], mid: None, end: [255, 226, 174], angle_deg: 0.0 },
    GradientPreset { name: "Lavender Mist", category: GradientCategory::Pastel, start: [206, 176, 255], mid: None, end: [168, 226, 255], angle_deg: 45.0 },
    GradientPreset { name: "Matcha Milk", category: GradientCategory::Pastel, start: [182, 248, 198], mid: None, end: [236, 255, 212], angle_deg: 90.0 },
    GradientPreset { name: "Baby Blue Cloud", category: GradientCategory::Pastel, start: [164, 214, 255], mid: None, end: [232, 246, 255], angle_deg: 90.0 },
    GradientPreset { name: "Rose Quartz", category: GradientCategory::Pastel, start: [255, 184, 196], mid: None, end: [224, 188, 255], angle_deg: 0.0 },
    GradientPreset { name: "Lemon Cream", category: GradientCategory::Pastel, start: [255, 246, 164], mid: None, end: [255, 192, 206], angle_deg: 45.0 },

    // ── Fire & Gold (indices 23..31) ───────────────────────────────────────────────
    GradientPreset { name: "Sunset Fire", category: GradientCategory::FireGold, start: [255, 65, 108], mid: None, end: [255, 148, 36], angle_deg: 0.0 },
    GradientPreset { name: "Crimson Inferno", category: GradientCategory::FireGold, start: [255, 42, 74], mid: None, end: [255, 118, 32], angle_deg: 90.0 },
    GradientPreset { name: "Molten Gold", category: GradientCategory::FireGold, start: [255, 245, 158], mid: None, end: [232, 142, 18], angle_deg: 90.0 },
    GradientPreset { name: "Amber Blaze", category: GradientCategory::FireGold, start: [255, 210, 0], mid: None, end: [247, 126, 24], angle_deg: 45.0 },
    GradientPreset { name: "Rose Gold", category: GradientCategory::FireGold, start: [255, 222, 204], mid: None, end: [234, 134, 148], angle_deg: 90.0 },
    GradientPreset { name: "Tangerine Rush", category: GradientCategory::FireGold, start: [255, 126, 78], mid: None, end: [255, 208, 96], angle_deg: 0.0 },
    GradientPreset { name: "Phoenix Flare", category: GradientCategory::FireGold, start: [255, 244, 128], mid: None, end: [255, 52, 82], angle_deg: 90.0 },
    GradientPreset { name: "Royal Champagne", category: GradientCategory::FireGold, start: [255, 248, 214], mid: None, end: [224, 174, 92], angle_deg: 90.0 },

    // ── Ice & Ocean (indices 31..40) ───────────────────────────────────────────────
    GradientPreset { name: "Glacier White", category: GradientCategory::IceOcean, start: [236, 250, 255], mid: None, end: [82, 178, 255], angle_deg: 90.0 },
    GradientPreset { name: "Arctic Cyan", category: GradientCategory::IceOcean, start: [112, 248, 255], mid: None, end: [46, 132, 255], angle_deg: 0.0 },
    GradientPreset { name: "Electric Ocean", category: GradientCategory::IceOcean, start: [0, 210, 255], mid: None, end: [58, 123, 213], angle_deg: 0.0 },
    GradientPreset { name: "Aqua Surge", category: GradientCategory::IceOcean, start: [79, 172, 254], mid: None, end: [0, 242, 254], angle_deg: 0.0 },
    GradientPreset { name: "Frost Diamond", category: GradientCategory::IceOcean, start: [255, 255, 255], mid: None, end: [118, 208, 255], angle_deg: 90.0 },
    GradientPreset { name: "Cobalt Frost", category: GradientCategory::IceOcean, start: [164, 214, 255], mid: None, end: [74, 98, 255], angle_deg: 45.0 },
    GradientPreset { name: "Deep Lagoon", category: GradientCategory::IceOcean, start: [64, 224, 208], mid: None, end: [44, 114, 226], angle_deg: 0.0 },
    GradientPreset { name: "Crystal Sky", category: GradientCategory::IceOcean, start: [184, 236, 255], mid: None, end: [116, 158, 255], angle_deg: 90.0 },
    GradientPreset { name: "Sapphire Ice", category: GradientCategory::IceOcean, start: [104, 232, 255], mid: None, end: [36, 86, 238], angle_deg: 90.0 },

    // ── Mint & Lime (indices 40..48) ───────────────────────────────────────────────
    GradientPreset { name: "Emerald Ice", category: GradientCategory::MintToxic, start: [46, 246, 148], mid: None, end: [76, 236, 255], angle_deg: 0.0 },
    GradientPreset { name: "Lime Glow", category: GradientCategory::MintToxic, start: [168, 255, 120], mid: None, end: [120, 255, 214], angle_deg: 0.0 },
    GradientPreset { name: "Toxic Neon", category: GradientCategory::MintToxic, start: [186, 255, 46], mid: None, end: [28, 232, 116], angle_deg: 90.0 },
    GradientPreset { name: "Emerald Surge", category: GradientCategory::MintToxic, start: [0, 242, 96], mid: None, end: [5, 148, 238], angle_deg: 0.0 },
    GradientPreset { name: "Mint Breeze", category: GradientCategory::MintToxic, start: [126, 255, 198], mid: None, end: [196, 255, 240], angle_deg: 90.0 },
    GradientPreset { name: "Venom Acid", category: GradientCategory::MintToxic, start: [224, 255, 72], mid: None, end: [48, 216, 134], angle_deg: 45.0 },
    GradientPreset { name: "Jade Frost", category: GradientCategory::MintToxic, start: [67, 233, 123], mid: None, end: [56, 249, 215], angle_deg: 0.0 },
    GradientPreset { name: "Spring Citrus", category: GradientCategory::MintToxic, start: [212, 252, 121], mid: None, end: [112, 238, 152], angle_deg: 90.0 },

    // ── Purple & Pink (indices 48..56) ─────────────────────────────────────────────
    GradientPreset { name: "Orchid Pop", category: GradientCategory::PurplePink, start: [196, 113, 245], mid: None, end: [250, 113, 205], angle_deg: 0.0 },
    GradientPreset { name: "Hot Berry", category: GradientCategory::PurplePink, start: [255, 72, 168], mid: None, end: [255, 126, 126], angle_deg: 0.0 },
    GradientPreset { name: "Amethyst Glow", category: GradientCategory::PurplePink, start: [186, 126, 255], mid: None, end: [112, 68, 236], angle_deg: 90.0 },
    GradientPreset { name: "Bubblegum Neon", category: GradientCategory::PurplePink, start: [255, 132, 224], mid: None, end: [255, 58, 156], angle_deg: 90.0 },
    GradientPreset { name: "Royal Violet", category: GradientCategory::PurplePink, start: [134, 154, 255], mid: None, end: [154, 72, 236], angle_deg: 0.0 },
    GradientPreset { name: "Fuchsia Flash", category: GradientCategory::PurplePink, start: [255, 96, 238], mid: None, end: [144, 62, 255], angle_deg: 45.0 },
    GradientPreset { name: "Crimson Orchid", category: GradientCategory::PurplePink, start: [248, 87, 166], mid: None, end: [255, 88, 88], angle_deg: 0.0 },
    GradientPreset { name: "Velvet Grape", category: GradientCategory::PurplePink, start: [218, 146, 255], mid: None, end: [126, 78, 212], angle_deg: 90.0 },

    // ── Chrome & Mono (indices 56..64) ─────────────────────────────────────────────
    GradientPreset { name: "Pure Silver", category: GradientCategory::ChromeDark, start: [255, 255, 255], mid: None, end: [168, 174, 188], angle_deg: 90.0 },
    GradientPreset { name: "Obsidian Silver", category: GradientCategory::ChromeDark, start: [242, 244, 250], mid: Some([152, 158, 174]), end: [64, 68, 82], angle_deg: 90.0 },
    GradientPreset { name: "Steel Chrome", category: GradientCategory::ChromeDark, start: [224, 236, 250], mid: Some([156, 172, 194]), end: [246, 250, 255], angle_deg: 90.0 },
    GradientPreset { name: "Titanium Ice", category: GradientCategory::ChromeDark, start: [255, 255, 255], mid: None, end: [168, 198, 232], angle_deg: 90.0 },
    GradientPreset { name: "Platinum Shine", category: GradientCategory::ChromeDark, start: [255, 255, 255], mid: Some([216, 220, 230]), end: [158, 164, 178], angle_deg: 45.0 },
    GradientPreset { name: "Pearl White", category: GradientCategory::ChromeDark, start: [255, 255, 255], mid: None, end: [224, 228, 238], angle_deg: 90.0 },
    GradientPreset { name: "Carbon Slate", category: GradientCategory::ChromeDark, start: [198, 206, 220], mid: None, end: [92, 98, 114], angle_deg: 90.0 },
    GradientPreset { name: "Graphite Mirror", category: GradientCategory::ChromeDark, start: [124, 130, 146], mid: Some([246, 248, 255]), end: [136, 142, 158], angle_deg: 90.0 },

    // ── 3-Stop Multi-Color (indices 64..72) ────────────────────────────────────────
    GradientPreset { name: "Vaporwave", category: GradientCategory::TriColor, start: [255, 110, 196], mid: Some([120, 115, 245]), end: [74, 222, 255], angle_deg: 0.0 },
    GradientPreset { name: "Holographic", category: GradientCategory::TriColor, start: [132, 246, 255], mid: Some([255, 176, 244]), end: [255, 244, 152], angle_deg: 45.0 },
    GradientPreset { name: "Hyper Rainbow", category: GradientCategory::TriColor, start: [255, 76, 132], mid: Some([255, 224, 72]), end: [56, 236, 255], angle_deg: 0.0 },
    GradientPreset { name: "Aurora Borealis", category: GradientCategory::TriColor, start: [62, 255, 168], mid: Some([72, 216, 255]), end: [178, 96, 255], angle_deg: 0.0 },
    GradientPreset { name: "Sunset Prism", category: GradientCategory::TriColor, start: [18, 194, 233], mid: Some([196, 113, 237]), end: [246, 79, 89], angle_deg: 0.0 },
    GradientPreset { name: "Pastel Rainbow", category: GradientCategory::TriColor, start: [255, 238, 147], mid: Some([255, 148, 210]), end: [130, 180, 255], angle_deg: 0.0 },
    GradientPreset { name: "Plasma Storm", category: GradientCategory::TriColor, start: [255, 58, 138], mid: Some([164, 72, 255]), end: [42, 234, 255], angle_deg: 0.0 },
    GradientPreset { name: "Diamond Ice Tri", category: GradientCategory::TriColor, start: [255, 255, 255], mid: Some([188, 226, 255]), end: [108, 168, 255], angle_deg: 90.0 },
];

pub fn apply_style_preset(project: &mut ThumbnailProject, preset_key: &str) {
    project.grade = ColorGradeSettings::default();
    project.frame = FrameSettings::default();

    match preset_key {
        "pink_blue" => {
            project.blur = BlurSettings {
                zoom_blur: 26.0,
                radial_blur_deg: 4.5,
                gaussian_blur: 3.0,
                center_x: 0.5,
                center_y: 0.5,
                center_sharp_radius: 0.0,
                center_sharp_feather: 0.22,
                quality_samples: 24,
            };
            apply_gradient_to_all(project, &GRADIENT_PRESETS[1], true);
        }
        "cyan_purple" => {
            project.blur = BlurSettings {
                zoom_blur: 34.0,
                radial_blur_deg: 1.0,
                gaussian_blur: 3.0,
                center_x: 0.5,
                center_y: 0.5,
                center_sharp_radius: 0.0,
                center_sharp_feather: 0.20,
                quality_samples: 24,
            };
            apply_gradient_to_all(project, &GRADIENT_PRESETS[2], true);
        }
        "pastel_pink" => {
            project.blur = BlurSettings {
                zoom_blur: 32.0,
                radial_blur_deg: 0.0,
                gaussian_blur: 3.0,
                center_x: 0.5,
                center_y: 0.5,
                center_sharp_radius: 0.0,
                center_sharp_feather: 0.22,
                quality_samples: 24,
            };
            apply_gradient_to_all(project, &GRADIENT_PRESETS[0], true);
        }
        "neon_tri" => {
            project.blur = BlurSettings {
                zoom_blur: 36.0,
                radial_blur_deg: 1.5,
                gaussian_blur: 3.5,
                center_x: 0.5,
                center_y: 0.5,
                center_sharp_radius: 0.0,
                center_sharp_feather: 0.24,
                quality_samples: 24,
            };
            apply_gradient_to_all(project, &GRADIENT_PRESETS[3], true);
        }
        "diag_cyan_pink" => {
            project.blur = BlurSettings {
                zoom_blur: 30.0,
                radial_blur_deg: 1.5,
                gaussian_blur: 3.0,
                center_x: 0.5,
                center_y: 0.5,
                center_sharp_radius: 0.0,
                center_sharp_feather: 0.20,
                quality_samples: 24,
            };
            apply_gradient_to_all(project, &GRADIENT_PRESETS[6], true);
        }
        "indigo_mint" => {
            project.blur = BlurSettings {
                zoom_blur: 28.0,
                radial_blur_deg: 2.5,
                gaussian_blur: 3.0,
                center_x: 0.5,
                center_y: 0.5,
                center_sharp_radius: 0.0,
                center_sharp_feather: 0.20,
                quality_samples: 24,
            };
            apply_gradient_to_all(project, &GRADIENT_PRESETS[5], true);
        }
        "purple_cyan" => {
            project.blur = BlurSettings {
                zoom_blur: 36.0,
                radial_blur_deg: 0.0,
                gaussian_blur: 3.0,
                center_x: 0.5,
                center_y: 0.5,
                center_sharp_radius: 0.0,
                center_sharp_feather: 0.22,
                quality_samples: 24,
            };
            apply_gradient_to_all(project, &GRADIENT_PRESETS[7], true);
        }
        "chrome_right" => {
            project.blur = BlurSettings {
                zoom_blur: 34.0,
                radial_blur_deg: 3.0,
                gaussian_blur: 3.5,
                center_x: 0.5,
                center_y: 0.5,
                center_sharp_radius: 0.0,
                center_sharp_feather: 0.20,
                quality_samples: 24,
            };
            apply_gradient_to_all(project, &GRADIENT_PRESETS[10], false);
            if let Some(t) = project.texts.get_mut(0) {
                t.x = 0.64;
                t.y = 0.46;
                t.align = TextAlign::Center;
            }
            if let Some(s) = project.texts.get_mut(1) {
                s.x = 0.64;
                s.y = 0.63;
                s.align = TextAlign::Center;
            }
        }
        "sunset_fire" => {
            project.blur = BlurSettings {
                zoom_blur: 32.0,
                radial_blur_deg: 2.0,
                gaussian_blur: 3.0,
                center_x: 0.5,
                center_y: 0.5,
                center_sharp_radius: 0.0,
                center_sharp_feather: 0.22,
                quality_samples: 24,
            };
            apply_gradient_to_all(project, &GRADIENT_PRESETS[23], true);
        }
        "emerald_ice" => {
            project.blur = BlurSettings {
                zoom_blur: 30.0,
                radial_blur_deg: 1.5,
                gaussian_blur: 3.0,
                center_x: 0.5,
                center_y: 0.5,
                center_sharp_radius: 0.0,
                center_sharp_feather: 0.22,
                quality_samples: 24,
            };
            apply_gradient_to_all(project, &GRADIENT_PRESETS[40], true);
        }
        _ => {}
    }
}

fn apply_gradient_to_all(project: &mut ThumbnailProject, preset: &GradientPreset, enable_glow: bool) {
    for t in &mut project.texts {
        t.fill.use_gradient = true;
        t.fill.color_start = preset.start;
        t.fill.color_mid = preset.mid;
        t.fill.color_end = preset.end;
        t.fill.angle_deg = preset.angle_deg;
        t.glow_enabled = enable_glow;
        t.glow_match_text = true;
    }
}
