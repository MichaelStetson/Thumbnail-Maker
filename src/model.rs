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
    /// Smooth dark gradient rising from the bottom edge (0.0..0.95) to make lower-third 3D titles pop.
    #[serde(default)]
    pub bottom_fade: f32,
    /// Normalized height of the bottom fade gradient (0.15..0.85).
    #[serde(default = "default_bottom_fade_height")]
    pub bottom_fade_height: f32,
}

fn default_bottom_fade_height() -> f32 {
    0.42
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
            bottom_fade: 0.0,
            bottom_fade_height: default_bottom_fade_height(),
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
    Sticker(u64),
    BorderFrame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StickerKind {
    CurvedArrow,
    StraightArrow,
    HighlightCircle,
    Starburst,
    LightningBolt,
    WindSwoosh,
    Exclamation,
    Question,
    Checkmark,
    Cross,
}

impl Default for StickerKind {
    fn default() -> Self {
        Self::CurvedArrow
    }
}

impl StickerKind {
    pub const ALL: &'static [StickerKind] = &[
        Self::CurvedArrow,
        Self::StraightArrow,
        Self::HighlightCircle,
        Self::Starburst,
        Self::LightningBolt,
        Self::WindSwoosh,
        Self::Exclamation,
        Self::Question,
        Self::Checkmark,
        Self::Cross,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CurvedArrow => "Curved Arrow",
            Self::StraightArrow => "Straight Arrow",
            Self::HighlightCircle => "Highlight Circle",
            Self::Starburst => "Starburst",
            Self::LightningBolt => "Lightning Bolt",
            Self::WindSwoosh => "Wind Swoosh",
            Self::Exclamation => "Exclamation (!)",
            Self::Question => "Question (?)",
            Self::Checkmark => "Checkmark",
            Self::Cross => "Cross (X)",
        }
    }

    pub fn default_color(self) -> [u8; 3] {
        match self {
            Self::CurvedArrow => [255, 42, 54],
            Self::StraightArrow => [255, 56, 56],
            Self::HighlightCircle => [255, 224, 36],
            Self::Starburst => [255, 236, 128],
            Self::LightningBolt => [255, 234, 86],
            Self::WindSwoosh => [255, 255, 255],
            Self::Exclamation => [255, 52, 64],
            Self::Question => [255, 224, 48],
            Self::Checkmark => [62, 242, 120],
            Self::Cross => [255, 54, 68],
        }
    }

    pub fn default_color_end(self) -> [u8; 3] {
        match self {
            Self::CurvedArrow => [255, 138, 36],
            Self::StraightArrow => [255, 140, 42],
            Self::HighlightCircle => [255, 132, 24],
            Self::Starburst => [255, 162, 36],
            Self::LightningBolt => [255, 128, 18],
            Self::WindSwoosh => [186, 232, 255],
            Self::Exclamation => [255, 174, 36],
            Self::Question => [255, 128, 24],
            Self::Checkmark => [16, 184, 96],
            Self::Cross => [196, 20, 38],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StickerLayer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub kind: StickerKind,
    /// Normalized center X (0.0..1.0).
    pub x: f32,
    /// Normalized center Y (0.0..1.0).
    pub y: f32,
    /// Scale relative to canvas height (e.g. 0.22).
    pub scale: f32,
    /// Rotation angle in degrees (-180..180).
    pub rotation_deg: f32,
    pub flip_x: bool,
    pub color: [u8; 3],
    pub color_end: [u8; 3],
    pub use_gradient: bool,
    pub opacity: f32,
    pub blend_mode: BlendMode,
    pub outline_enabled: bool,
    pub outline_color: [u8; 3],
    pub outline_width: f32,
    pub shadow_enabled: bool,
    pub shadow_blur: f32,
    pub shadow_opacity: f32,
    pub glow_enabled: bool,
    pub glow_color: [u8; 3],
    pub glow_radius: f32,
    pub glow_intensity: f32,
    /// Stroke/arrow thickness or starburst rays density (0.3..2.0).
    pub thickness: f32,
    /// Curve bend for CurvedArrow / WindSwoosh (-1.0..1.0).
    pub curve: f32,
}

impl Default for StickerLayer {
    fn default() -> Self {
        Self::new(0, StickerKind::CurvedArrow)
    }
}

impl StickerLayer {
    pub fn new(id: u64, kind: StickerKind) -> Self {
        let color = kind.default_color();
        let color_end = kind.default_color_end();
        match kind {
            StickerKind::CurvedArrow => Self {
                id,
                name: kind.label().to_string(),
                visible: true,
                locked: false,
                kind,
                x: 0.45,
                y: 0.48,
                scale: 0.26,
                rotation_deg: -12.0,
                flip_x: false,
                color,
                color_end,
                use_gradient: true,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                outline_enabled: true,
                outline_color: [255, 255, 255],
                outline_width: 6.0,
                shadow_enabled: true,
                shadow_blur: 14.0,
                shadow_opacity: 0.65,
                glow_enabled: true,
                glow_color: [255, 64, 48],
                glow_radius: 14.0,
                glow_intensity: 0.45,
                thickness: 1.0,
                curve: 0.48,
            },
            StickerKind::StraightArrow => Self {
                id,
                name: kind.label().to_string(),
                visible: true,
                locked: false,
                kind,
                x: 0.45,
                y: 0.50,
                scale: 0.24,
                rotation_deg: 0.0,
                flip_x: false,
                color,
                color_end,
                use_gradient: true,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                outline_enabled: true,
                outline_color: [255, 255, 255],
                outline_width: 6.0,
                shadow_enabled: true,
                shadow_blur: 14.0,
                shadow_opacity: 0.65,
                glow_enabled: true,
                glow_color: [255, 72, 48],
                glow_radius: 12.0,
                glow_intensity: 0.40,
                thickness: 1.0,
                curve: 0.0,
            },
            StickerKind::HighlightCircle => Self {
                id,
                name: kind.label().to_string(),
                visible: true,
                locked: false,
                kind,
                x: 0.68,
                y: 0.48,
                scale: 0.28,
                rotation_deg: 0.0,
                flip_x: false,
                color,
                color_end,
                use_gradient: false,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                outline_enabled: true,
                outline_color: [16, 12, 10],
                outline_width: 4.0,
                shadow_enabled: true,
                shadow_blur: 12.0,
                shadow_opacity: 0.55,
                glow_enabled: true,
                glow_color: [255, 214, 42],
                glow_radius: 18.0,
                glow_intensity: 0.72,
                thickness: 1.0,
                curve: 0.0,
            },
            StickerKind::Starburst => Self {
                id,
                name: kind.label().to_string(),
                visible: true,
                locked: false,
                kind,
                x: 0.30,
                y: 0.32,
                scale: 0.16,
                rotation_deg: 0.0,
                flip_x: false,
                color,
                color_end,
                use_gradient: true,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                outline_enabled: false,
                outline_color: [0, 0, 0],
                outline_width: 3.0,
                shadow_enabled: false,
                shadow_blur: 8.0,
                shadow_opacity: 0.35,
                glow_enabled: true,
                glow_color: [255, 212, 86],
                glow_radius: 22.0,
                glow_intensity: 0.85,
                thickness: 1.0,
                curve: 0.0,
            },
            StickerKind::LightningBolt => Self {
                id,
                name: kind.label().to_string(),
                visible: true,
                locked: false,
                kind,
                x: 0.50,
                y: 0.46,
                scale: 0.36,
                rotation_deg: 6.0,
                flip_x: false,
                color,
                color_end,
                use_gradient: true,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                outline_enabled: true,
                outline_color: [20, 14, 8],
                outline_width: 6.0,
                shadow_enabled: true,
                shadow_blur: 16.0,
                shadow_opacity: 0.68,
                glow_enabled: true,
                glow_color: [255, 200, 48],
                glow_radius: 24.0,
                glow_intensity: 0.88,
                thickness: 1.0,
                curve: 0.0,
            },
            StickerKind::WindSwoosh => Self {
                id,
                name: kind.label().to_string(),
                visible: true,
                locked: false,
                kind,
                x: 0.50,
                y: 0.42,
                scale: 0.30,
                rotation_deg: -8.0,
                flip_x: false,
                color,
                color_end,
                use_gradient: true,
                opacity: 0.92,
                blend_mode: BlendMode::Normal,
                outline_enabled: false,
                outline_color: [0, 0, 0],
                outline_width: 3.0,
                shadow_enabled: false,
                shadow_blur: 8.0,
                shadow_opacity: 0.30,
                glow_enabled: true,
                glow_color: [220, 244, 255],
                glow_radius: 14.0,
                glow_intensity: 0.55,
                thickness: 0.9,
                curve: 0.45,
            },
            StickerKind::Exclamation => Self {
                id,
                name: kind.label().to_string(),
                visible: true,
                locked: false,
                kind,
                x: 0.72,
                y: 0.28,
                scale: 0.24,
                rotation_deg: 10.0,
                flip_x: false,
                color,
                color_end,
                use_gradient: true,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                outline_enabled: true,
                outline_color: [255, 255, 255],
                outline_width: 6.0,
                shadow_enabled: true,
                shadow_blur: 14.0,
                shadow_opacity: 0.65,
                glow_enabled: true,
                glow_color: [255, 72, 64],
                glow_radius: 16.0,
                glow_intensity: 0.55,
                thickness: 1.0,
                curve: 0.0,
            },
            StickerKind::Question => Self {
                id,
                name: kind.label().to_string(),
                visible: true,
                locked: false,
                kind,
                x: 0.72,
                y: 0.28,
                scale: 0.24,
                rotation_deg: 8.0,
                flip_x: false,
                color,
                color_end,
                use_gradient: true,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                outline_enabled: true,
                outline_color: [20, 16, 12],
                outline_width: 6.0,
                shadow_enabled: true,
                shadow_blur: 14.0,
                shadow_opacity: 0.65,
                glow_enabled: true,
                glow_color: [255, 210, 56],
                glow_radius: 16.0,
                glow_intensity: 0.55,
                thickness: 1.0,
                curve: 0.0,
            },
            StickerKind::Checkmark => Self {
                id,
                name: kind.label().to_string(),
                visible: true,
                locked: false,
                kind,
                x: 0.74,
                y: 0.30,
                scale: 0.22,
                rotation_deg: 0.0,
                flip_x: false,
                color,
                color_end,
                use_gradient: true,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                outline_enabled: true,
                outline_color: [255, 255, 255],
                outline_width: 6.0,
                shadow_enabled: true,
                shadow_blur: 14.0,
                shadow_opacity: 0.62,
                glow_enabled: true,
                glow_color: [64, 240, 124],
                glow_radius: 16.0,
                glow_intensity: 0.55,
                thickness: 1.0,
                curve: 0.0,
            },
            StickerKind::Cross => Self {
                id,
                name: kind.label().to_string(),
                visible: true,
                locked: false,
                kind,
                x: 0.74,
                y: 0.30,
                scale: 0.22,
                rotation_deg: 0.0,
                flip_x: false,
                color,
                color_end,
                use_gradient: true,
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                outline_enabled: true,
                outline_color: [255, 255, 255],
                outline_width: 6.0,
                shadow_enabled: true,
                shadow_blur: 14.0,
                shadow_opacity: 0.62,
                glow_enabled: true,
                glow_color: [255, 56, 72],
                glow_radius: 16.0,
                glow_intensity: 0.55,
                thickness: 1.0,
                curve: 0.0,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightingSettings {
    /// Volumetric sunbeams / god rays.
    pub rays_enabled: bool,
    /// Normalized ray origin X (0.0..1.0). Default 0.48.
    pub rays_x: f32,
    /// Normalized ray origin Y (-0.2..1.0). Default 0.12.
    pub rays_y: f32,
    pub rays_color: [u8; 3],
    /// Ray intensity (0.0..1.0). Default 0.0.
    pub rays_strength: f32,
    /// Number of volumetric beams (4..24). Default 10.
    pub rays_count: u32,
    /// Spread / width of beams (0.2..1.5). Default 0.75.
    pub rays_spread: f32,
    /// Dual-color VS / cinematic side rim lighting.
    pub edge_glow_enabled: bool,
    pub edge_left_color: [u8; 3],
    pub edge_right_color: [u8; 3],
    /// Dual-color rim intensity (0.0..1.0). Default 0.0.
    pub edge_glow_strength: f32,
}

impl Default for LightingSettings {
    fn default() -> Self {
        Self {
            rays_enabled: false,
            rays_x: 0.48,
            rays_y: 0.12,
            rays_color: [255, 224, 130],
            rays_strength: 0.0,
            rays_count: 10,
            rays_spread: 0.75,
            edge_glow_enabled: false,
            edge_left_color: [65, 135, 255],
            edge_right_color: [255, 115, 32],
            edge_glow_strength: 0.0,
        }
    }
}

impl LightingSettings {
    pub fn is_active(&self) -> bool {
        (self.rays_enabled && self.rays_strength > 0.005)
            || (self.edge_glow_enabled && self.edge_glow_strength > 0.005)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ParticleKind {
    None,
    SpeedLines,
    Embers,
    Starbursts,
    Leaves,
    Bokeh,
}

impl Default for ParticleKind {
    fn default() -> Self {
        Self::None
    }
}

impl ParticleKind {
    pub const ALL: &'static [ParticleKind] = &[
        Self::None,
        Self::SpeedLines,
        Self::Embers,
        Self::Starbursts,
        Self::Leaves,
        Self::Bokeh,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::SpeedLines => "Speed Lines",
            Self::Embers => "Embers",
            Self::Starbursts => "Starbursts",
            Self::Leaves => "Leaves",
            Self::Bokeh => "Bokeh",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParticleSettings {
    pub kind: ParticleKind,
    /// Particle density (0.0..1.0). Default 0.45.
    pub density: f32,
    /// Particle brightness/opacity (0.0..1.0). Default 0.65.
    pub intensity: f32,
    /// Particle scale multiplier (0.4..2.0). Default 1.0.
    pub scale: f32,
    pub color: [u8; 3],
    pub color_alt: [u8; 3],
    pub seed: u32,
    pub in_front_of_text: bool,
}

impl Default for ParticleSettings {
    fn default() -> Self {
        Self {
            kind: ParticleKind::None,
            density: 0.45,
            intensity: 0.65,
            scale: 1.0,
            color: [255, 210, 95],
            color_alt: [255, 255, 255],
            seed: 42,
            in_front_of_text: false,
        }
    }
}

impl ParticleSettings {
    pub fn is_active(&self) -> bool {
        self.kind != ParticleKind::None && self.density > 0.005 && self.intensity > 0.005
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PostFxSettings {
    /// Warm/cool white balance shift (-0.5..0.5). Default 0.0.
    pub temperature: f32,
    /// Smart saturation boost (-0.5..1.0). Default 0.0.
    pub vibrance: f32,
    /// Crisp unsharp mask detail pop (0.0..1.0). Default 0.0.
    pub clarity: f32,
    /// Highlight halation/bloom strength (0.0..1.0). Default 0.0.
    pub bloom_strength: f32,
    /// Bloom luminance threshold (0.3..0.95). Default 0.68.
    pub bloom_threshold: f32,
    /// Edge RGB chromatic split in px at 1080p (0.0..16.0). Default 0.0.
    pub chromatic_aberration: f32,
    /// Subtle film grain to prevent YouTube banding (0.0..0.35). Default 0.0.
    pub film_grain: f32,
}

impl Default for PostFxSettings {
    fn default() -> Self {
        Self {
            temperature: 0.0,
            vibrance: 0.0,
            clarity: 0.0,
            bloom_strength: 0.0,
            bloom_threshold: 0.68,
            chromatic_aberration: 0.0,
            film_grain: 0.0,
        }
    }
}

impl PostFxSettings {
    pub fn is_active(&self) -> bool {
        self.temperature.abs() > 0.005
            || self.vibrance.abs() > 0.005
            || self.clarity > 0.005
            || self.bloom_strength > 0.005
            || self.chromatic_aberration > 0.05
            || self.film_grain > 0.002
    }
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
    #[serde(default)]
    pub locked: bool,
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
    // 3D Block Extrusion (modern SMP / storytelling 3D typography like "AI CHEATER?")
    #[serde(default)]
    pub extrude_enabled: bool,
    #[serde(default = "default_extrude_depth")]
    pub extrude_depth: f32,
    #[serde(default = "default_extrude_angle")]
    pub extrude_angle_deg: f32,
    #[serde(default = "default_true")]
    pub extrude_auto_color: bool,
    #[serde(default = "default_extrude_color_top")]
    pub extrude_color_top: [u8; 3],
    #[serde(default = "default_extrude_color_bottom")]
    pub extrude_color_bottom: [u8; 3],
    // Glossy 3D top specular bevel / rim highlight
    #[serde(default)]
    pub bevel_enabled: bool,
    #[serde(default = "default_bevel_strength")]
    pub bevel_strength: f32,
    // Optional 3D perspective tilt on text (-35..35 deg)
    #[serde(default)]
    pub tilt_yaw_deg: f32,
    #[serde(default)]
    pub tilt_pitch_deg: f32,
    // Optional Nametag / Badge background plate behind text (e.g. Minecraft "Opus 5.6" nametag)
    #[serde(default)]
    pub bg_box_enabled: bool,
    #[serde(default)]
    pub bg_box_color: [u8; 3],
    #[serde(default = "default_bg_box_opacity")]
    pub bg_box_opacity: f32,
    #[serde(default = "default_bg_box_pad_x")]
    pub bg_box_pad_x: f32,
    #[serde(default = "default_bg_box_pad_y")]
    pub bg_box_pad_y: f32,
    #[serde(default = "default_bg_box_radius")]
    pub bg_box_radius: f32,
    // v2.0 Pro Typography upgrades
    /// Arch/curve text bend (-1.0..1.0). Default 0.0.
    #[serde(default)]
    pub arc_bend: f32,
    /// Faux bold italic slant in degrees (-25.0..25.0). Default 0.0.
    #[serde(default)]
    pub skew_deg: f32,
    /// Auto-uppercase display toggle. Default false.
    #[serde(default)]
    pub uppercase: bool,
    /// Glossy diagonal specular sheen across text face (0.0..1.0). Default 0.0.
    #[serde(default)]
    pub metallic_sheen: f32,
    /// Second outer stroke around inner outline for classic double-stroke YouTube text.
    #[serde(default)]
    pub outer_stroke_enabled: bool,
    #[serde(default)]
    pub outer_stroke_color: [u8; 3],
    #[serde(default = "default_outer_stroke_width")]
    pub outer_stroke_width: f32,
}

fn default_outer_stroke_width() -> f32 {
    12.0
}

fn default_extrude_depth() -> f32 {
    18.0
}

fn default_extrude_angle() -> f32 {
    90.0
}

fn default_extrude_color_top() -> [u8; 3] {
    [160, 166, 178]
}

fn default_extrude_color_bottom() -> [u8; 3] {
    [58, 62, 72]
}

fn default_bevel_strength() -> f32 {
    0.55
}

fn default_bg_box_opacity() -> f32 {
    0.56
}

fn default_bg_box_pad_x() -> f32 {
    20.0
}

fn default_bg_box_pad_y() -> f32 {
    10.0
}

fn default_bg_box_radius() -> f32 {
    4.0
}

impl TextLayer {
    pub fn display_text(&self) -> std::borrow::Cow<'_, str> {
        if self.uppercase {
            std::borrow::Cow::Owned(self.text.to_uppercase())
        } else {
            std::borrow::Cow::Borrowed(&self.text)
        }
    }

    pub fn default_title(id: u64, font_name: String) -> Self {
        Self {
            id,
            name: "Title".to_string(),
            visible: true,
            locked: false,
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
            extrude_enabled: false,
            extrude_depth: default_extrude_depth(),
            extrude_angle_deg: default_extrude_angle(),
            extrude_auto_color: true,
            extrude_color_top: default_extrude_color_top(),
            extrude_color_bottom: default_extrude_color_bottom(),
            bevel_enabled: false,
            bevel_strength: default_bevel_strength(),
            tilt_yaw_deg: 0.0,
            tilt_pitch_deg: 0.0,
            bg_box_enabled: false,
            bg_box_color: [0, 0, 0],
            bg_box_opacity: default_bg_box_opacity(),
            bg_box_pad_x: default_bg_box_pad_x(),
            bg_box_pad_y: default_bg_box_pad_y(),
            bg_box_radius: default_bg_box_radius(),
            arc_bend: 0.0,
            skew_deg: 0.0,
            uppercase: false,
            metallic_sheen: 0.0,
            outer_stroke_enabled: false,
            outer_stroke_color: [0, 0, 0],
            outer_stroke_width: default_outer_stroke_width(),
        }
    }

    pub fn default_subtitle(id: u64, font_name: String) -> Self {
        Self {
            id,
            name: "Subtitle".to_string(),
            visible: false,
            locked: false,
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
            extrude_enabled: false,
            extrude_depth: default_extrude_depth(),
            extrude_angle_deg: default_extrude_angle(),
            extrude_auto_color: true,
            extrude_color_top: default_extrude_color_top(),
            extrude_color_bottom: default_extrude_color_bottom(),
            bevel_enabled: false,
            bevel_strength: default_bevel_strength(),
            tilt_yaw_deg: 0.0,
            tilt_pitch_deg: 0.0,
            bg_box_enabled: false,
            bg_box_color: [0, 0, 0],
            bg_box_opacity: default_bg_box_opacity(),
            bg_box_pad_x: default_bg_box_pad_x(),
            bg_box_pad_y: default_bg_box_pad_y(),
            bg_box_radius: default_bg_box_radius(),
            arc_bend: 0.0,
            skew_deg: 0.0,
            uppercase: false,
            metallic_sheen: 0.0,
            outer_stroke_enabled: false,
            outer_stroke_color: [0, 0, 0],
            outer_stroke_width: default_outer_stroke_width(),
        }
    }

    pub fn default_nametag(id: u64, mc_font: String, label: &str) -> Self {
        Self {
            id,
            name: "Nametag".to_string(),
            visible: true,
            locked: false,
            text: label.to_string(),
            font_name: mc_font,
            font_size: 56.0,
            x: 0.74,
            y: 0.12,
            align: TextAlign::Center,
            letter_spacing: 1.0,
            line_height: 1.0,
            rotation_deg: 0.0,
            fill: GradientFill {
                use_gradient: false,
                color_start: [255, 255, 255],
                color_mid: None,
                color_end: [255, 255, 255],
                angle_deg: 90.0,
            },
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            shadow_enabled: true,
            shadow_color: [0, 0, 0],
            shadow_offset_x: 2.0,
            shadow_offset_y: 3.0,
            shadow_blur: 0.0,
            shadow_opacity: 0.65,
            glow_enabled: false,
            glow_match_text: false,
            glow_color: [255, 255, 255],
            glow_radius: 4.0,
            glow_intensity: 0.5,
            outline_enabled: false,
            outline_color: [0, 0, 0],
            outline_width: 3.0,
            extrude_enabled: false,
            extrude_depth: 12.0,
            extrude_angle_deg: 90.0,
            extrude_auto_color: true,
            extrude_color_top: default_extrude_color_top(),
            extrude_color_bottom: default_extrude_color_bottom(),
            bevel_enabled: false,
            bevel_strength: 0.0,
            tilt_yaw_deg: 0.0,
            tilt_pitch_deg: 0.0,
            bg_box_enabled: true,
            bg_box_color: [0, 0, 0],
            bg_box_opacity: 0.56,
            bg_box_pad_x: 22.0,
            bg_box_pad_y: 11.0,
            bg_box_radius: 3.0,
            arc_bend: 0.0,
            skew_deg: 0.0,
            uppercase: false,
            metallic_sheen: 0.0,
            outer_stroke_enabled: false,
            outer_stroke_color: [0, 0, 0],
            outer_stroke_width: default_outer_stroke_width(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayLayer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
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
    // Optional outer rim glow around character cutouts / icons / swords
    #[serde(default)]
    pub glow_enabled: bool,
    #[serde(default = "default_overlay_glow_color")]
    pub glow_color: [u8; 3],
    #[serde(default = "default_overlay_glow_radius")]
    pub glow_radius: f32,
    #[serde(default = "default_overlay_glow_intensity")]
    pub glow_intensity: f32,
    // v2.0 Pro Cutout & Color Grading upgrades
    #[serde(default)]
    pub flip_x: bool,
    /// Classic white/colored YouTube cutout border around PNG subjects.
    #[serde(default)]
    pub stroke_enabled: bool,
    #[serde(default = "default_overlay_stroke_color")]
    pub stroke_color: [u8; 3],
    #[serde(default = "default_overlay_stroke_width")]
    pub stroke_width: f32,
    /// Magic corner flood-fill background remover.
    #[serde(default)]
    pub remove_bg_enabled: bool,
    /// Background remover color tolerance (0.02..0.60). Default 0.18.
    #[serde(default = "default_remove_bg_tolerance")]
    pub remove_bg_tolerance: f32,
    /// Background remover edge feather (0.0..0.35). Default 0.08.
    #[serde(default = "default_remove_bg_feather")]
    pub remove_bg_feather: f32,
    #[serde(default)]
    pub brightness: f32,
    #[serde(default = "default_one")]
    pub contrast: f32,
    #[serde(default = "default_one")]
    pub saturation: f32,
}

fn default_overlay_stroke_color() -> [u8; 3] {
    [255, 255, 255]
}

fn default_overlay_stroke_width() -> f32 {
    8.0
}

fn default_remove_bg_tolerance() -> f32 {
    0.18
}

fn default_remove_bg_feather() -> f32 {
    0.08
}

fn default_one() -> f32 {
    1.0
}

fn default_overlay_glow_color() -> [u8; 3] {
    [255, 196, 64]
}

fn default_overlay_glow_radius() -> f32 {
    18.0
}

fn default_overlay_glow_intensity() -> f32 {
    0.85
}

impl OverlayLayer {
    pub fn new(id: u64, name: String, path: String) -> Self {
        Self {
            id,
            name,
            visible: true,
            locked: false,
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
            glow_enabled: false,
            glow_color: default_overlay_glow_color(),
            glow_radius: default_overlay_glow_radius(),
            glow_intensity: default_overlay_glow_intensity(),
            flip_x: false,
            stroke_enabled: false,
            stroke_color: default_overlay_stroke_color(),
            stroke_width: default_overlay_stroke_width(),
            remove_bg_enabled: false,
            remove_bg_tolerance: default_remove_bg_tolerance(),
            remove_bg_feather: default_remove_bg_feather(),
            brightness: 0.0,
            contrast: 1.0,
            saturation: 1.0,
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
    #[serde(default)]
    pub stickers: Vec<StickerLayer>,
    #[serde(default)]
    pub lighting: LightingSettings,
    #[serde(default)]
    pub particles: ParticleSettings,
    #[serde(default)]
    pub post_fx: PostFxSettings,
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
            stickers: Vec::new(),
            lighting: LightingSettings::default(),
            particles: ParticleSettings::default(),
            post_fx: PostFxSettings::default(),
            layer_order: vec![LayerRef::BorderFrame, LayerRef::Text(2), LayerRef::Text(1)],
            sharp_strokes: Vec::new(),
            next_id: 3,
        }
    }

    /// One-click pro color & detail boost for dull screenshots.
    pub fn apply_auto_enhance(&mut self) {
        self.grade.brightness = 0.03;
        self.grade.contrast = 1.10;
        self.grade.saturation = 1.18;
        self.grade.vignette_strength = 0.25;
        self.post_fx.vibrance = 0.22;
        self.post_fx.clarity = 0.28;
        self.post_fx.bloom_strength = 0.16;
        self.post_fx.temperature = 0.04;
    }

    pub fn alloc_id(&mut self) -> u64 {
        let max_existing = self
            .texts
            .iter()
            .map(|t| t.id)
            .chain(self.overlays.iter().map(|o| o.id))
            .chain(self.stickers.iter().map(|s| s.id))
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
        let mut out: Vec<LayerRef> =
            Vec::with_capacity(self.texts.len() + self.overlays.len() + self.stickers.len() + 1);
        let push_unique = |vec: &mut Vec<LayerRef>, r: LayerRef| {
            if !vec.contains(&r) {
                vec.push(r);
            }
        };

        if self.layer_order.is_empty() {
            // Exact legacy order: BorderFrame -> overlays behind text -> texts (subtitle below title) -> overlays above text -> stickers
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
            for st in &self.stickers {
                push_unique(&mut out, LayerRef::Sticker(st.id));
            }
            return out;
        }

        // Keep existing valid entries in order
        for &r in &self.layer_order {
            let valid = match r {
                LayerRef::BorderFrame => true,
                LayerRef::Text(id) => self.texts.iter().any(|t| t.id == id),
                LayerRef::Overlay(id) => self.overlays.iter().any(|o| o.id == id),
                LayerRef::Sticker(id) => self.stickers.iter().any(|s| s.id == id),
            };
            if valid {
                push_unique(&mut out, r);
            }
        }

        // Ensure BorderFrame and any newly added texts/overlays/stickers are always present
        if !out.contains(&LayerRef::BorderFrame) {
            out.insert(0, LayerRef::BorderFrame);
        }
        for ov in &self.overlays {
            push_unique(&mut out, LayerRef::Overlay(ov.id));
        }
        for t in &self.texts {
            push_unique(&mut out, LayerRef::Text(t.id));
        }
        for st in &self.stickers {
            push_unique(&mut out, LayerRef::Sticker(st.id));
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
            layer.outer_stroke_enabled = base.outer_stroke_enabled;
            layer.outer_stroke_color = base.outer_stroke_color;
            layer.outer_stroke_width = base.outer_stroke_width;
            layer.extrude_enabled = base.extrude_enabled;
            layer.extrude_depth = base.extrude_depth;
            layer.extrude_angle_deg = base.extrude_angle_deg;
            layer.extrude_auto_color = base.extrude_auto_color;
            layer.bevel_enabled = base.bevel_enabled;
            layer.bevel_strength = base.bevel_strength;
        }
        layer.name = format!("Text {num}");
        layer.text = format!("Text {num}");
        layer.font_size = 140.0;
        layer.y = (0.30 + ((num % 4) as f32) * 0.14).clamp(0.18, 0.84);
        self.texts.push(layer);
        self.insert_layer_above(LayerRef::Text(id), after);
        id
    }

    pub fn add_3d_text_layer(
        &mut self,
        chunky_font: String,
        text: &str,
        after: Option<LayerRef>,
    ) -> u64 {
        let id = self.alloc_id();
        let num = self.texts.len() + 1;
        let mut layer = TextLayer::default_title(id, chunky_font);
        layer.name = format!("3D Text {num}");
        layer.text = if text.is_empty() {
            format!("3D TEXT {num}")
        } else {
            text.to_string()
        };
        layer.font_size = 200.0;
        layer.x = 0.50;
        layer.y = (0.46 + (((num - 1) % 3) as f32) * 0.12).clamp(0.22, 0.82);
        layer.letter_spacing = -2.0;
        layer.fill = GradientFill {
            use_gradient: true,
            color_start: [255, 244, 128],
            color_mid: Some([255, 196, 28]),
            color_end: [255, 118, 12],
            angle_deg: 90.0,
        };
        layer.extrude_enabled = true;
        layer.extrude_depth = 20.0;
        layer.extrude_angle_deg = 90.0;
        layer.extrude_auto_color = true;
        layer.bevel_enabled = true;
        layer.bevel_strength = 0.60;
        layer.outline_enabled = true;
        layer.outline_color = [14, 10, 12];
        layer.outline_width = 7.0;
        layer.glow_enabled = true;
        layer.glow_match_text = true;
        layer.glow_radius = 16.0;
        layer.glow_intensity = 0.68;
        layer.shadow_enabled = true;
        layer.shadow_offset_y = 14.0;
        layer.shadow_blur = 18.0;
        layer.shadow_opacity = 0.72;
        self.texts.push(layer);
        self.insert_layer_above(LayerRef::Text(id), after);
        id
    }

    pub fn add_nametag_layer(
        &mut self,
        mc_font: String,
        label: &str,
        after: Option<LayerRef>,
    ) -> u64 {
        let id = self.alloc_id();
        let existing_tags = self
            .texts
            .iter()
            .filter(|t| t.bg_box_enabled)
            .count();
        let mut layer = TextLayer::default_nametag(id, mc_font, label);
        if existing_tags > 0 {
            layer.name = format!("Nametag {}", existing_tags + 1);
            layer.y = (layer.y + (existing_tags as f32) * 0.08).clamp(0.08, 0.88);
        }
        self.texts.push(layer);
        self.insert_layer_above(LayerRef::Text(id), after);
        id
    }

    pub fn add_sticker_layer(&mut self, kind: StickerKind, after: Option<LayerRef>) -> u64 {
        let id = self.alloc_id();
        let same_kind_count = self.stickers.iter().filter(|s| s.kind == kind).count();
        let mut layer = StickerLayer::new(id, kind);
        if same_kind_count > 0 {
            layer.name = format!("{} {}", kind.label(), same_kind_count + 1);
            let offset = (same_kind_count as f32) * 0.04;
            layer.x = (layer.x + offset).clamp(0.12, 0.88);
            layer.y = (layer.y + offset * 0.75).clamp(0.12, 0.88);
        }
        self.stickers.push(layer);
        self.insert_layer_above(LayerRef::Sticker(id), after);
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
                copy.locked = false;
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
                copy.locked = false;
                copy.x = (copy.x + 0.04).clamp(0.05, 0.95);
                copy.y = (copy.y + 0.04).clamp(0.05, 0.95);
                self.overlays.push(copy);
                let new_ref = LayerRef::Overlay(new_id);
                self.insert_layer_above(new_ref, Some(target));
                Some(new_ref)
            }
            LayerRef::Sticker(id) => {
                let src = self.stickers.iter().find(|s| s.id == id)?.clone();
                let new_id = self.alloc_id();
                let mut copy = src;
                copy.id = new_id;
                copy.name = format!("{} Copy", copy.name);
                copy.visible = true;
                copy.locked = false;
                copy.x = (copy.x + 0.04).clamp(0.05, 0.95);
                copy.y = (copy.y + 0.04).clamp(0.05, 0.95);
                self.stickers.push(copy);
                let new_ref = LayerRef::Sticker(new_id);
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
            LayerRef::Sticker(id) => {
                let before = self.stickers.len();
                self.stickers.retain(|s| s.id != id);
                if self.stickers.len() != before {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StyleCategory {
    Smp3d,
    PaintNet,
    PvpNeon,
    Clean,
    Clickbait,
}

impl StyleCategory {
    pub const ALL: &'static [StyleCategory] = &[
        Self::Smp3d,
        Self::PaintNet,
        Self::PvpNeon,
        Self::Clean,
        Self::Clickbait,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Smp3d => "3D SMP",
            Self::PaintNet => "Paint.NET",
            Self::PvpNeon => "PvP & Action",
            Self::Clean => "Clean",
            Self::Clickbait => "Viral & Review",
        }
    }
}

/// Built-in multi-style thumbnail templates shown when creating a new thumbnail!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThumbnailStyle {
    PaintNetClassic,
    Smp3dStory,
    Neon3dClash,
    VsBattleSplit,
    ViralArrowClickbait,
    CleanCinematic,
    Spotlight3d,
    ChromeShowcase,
    GlitchMontage,
    EmeraldHardcore,
    TierListReview,
    BlankCanvas,
}

impl ThumbnailStyle {
    pub const ALL: &'static [ThumbnailStyle] = &[
        Self::Smp3dStory,
        Self::PaintNetClassic,
        Self::ViralArrowClickbait,
        Self::VsBattleSplit,
        Self::Neon3dClash,
        Self::GlitchMontage,
        Self::EmeraldHardcore,
        Self::TierListReview,
        Self::CleanCinematic,
        Self::Spotlight3d,
        Self::ChromeShowcase,
        Self::BlankCanvas,
    ];

    pub fn category(self) -> StyleCategory {
        match self {
            Self::Smp3dStory | Self::Spotlight3d | Self::EmeraldHardcore => StyleCategory::Smp3d,
            Self::PaintNetClassic | Self::ChromeShowcase => StyleCategory::PaintNet,
            Self::Neon3dClash | Self::VsBattleSplit | Self::GlitchMontage => StyleCategory::PvpNeon,
            Self::CleanCinematic | Self::BlankCanvas => StyleCategory::Clean,
            Self::ViralArrowClickbait | Self::TierListReview => StyleCategory::Clickbait,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::PaintNetClassic => "paintnet_classic",
            Self::Smp3dStory => "smp_3d",
            Self::Neon3dClash => "neon_3d",
            Self::VsBattleSplit => "vs_battle",
            Self::ViralArrowClickbait => "viral_arrow",
            Self::CleanCinematic => "clean_cinematic",
            Self::Spotlight3d => "spotlight_3d",
            Self::ChromeShowcase => "chrome_showcase",
            Self::GlitchMontage => "glitch_montage",
            Self::EmeraldHardcore => "emerald_hardcore",
            Self::TierListReview => "tier_list",
            Self::BlankCanvas => "blank",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        let low = s.trim().to_ascii_lowercase();
        match low.as_str() {
            "paintnet" | "paintnet_classic" | "classic" => Some(Self::PaintNetClassic),
            "smp" | "smp_3d" | "story" | "3d" | "donut" | "ai_cheater" => Some(Self::Smp3dStory),
            "neon" | "neon_3d" | "clash" | "pvp" => Some(Self::Neon3dClash),
            "vs" | "vs_battle" | "vs_split" | "battle" | "split" | "duel" => {
                Some(Self::VsBattleSplit)
            }
            "viral" | "viral_arrow" | "arrow" | "clickbait" | "secret" => {
                Some(Self::ViralArrowClickbait)
            }
            "clean" | "clean_cinematic" | "cinematic" | "minimal" => Some(Self::CleanCinematic),
            "spotlight" | "spotlight_3d" | "focus" | "banned" => Some(Self::Spotlight3d),
            "chrome" | "chrome_showcase" | "showcase" => Some(Self::ChromeShowcase),
            "glitch" | "glitch_montage" | "montage" | "insane" => Some(Self::GlitchMontage),
            "emerald" | "emerald_hardcore" | "hardcore" | "survival" => {
                Some(Self::EmeraldHardcore)
            }
            "tier" | "tier_list" | "tier_list_review" | "review" | "ranking" => {
                Some(Self::TierListReview)
            }
            "blank" | "blank_canvas" | "empty" | "scratch" => Some(Self::BlankCanvas),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Smp3dStory => "3D SMP / Story",
            Self::PaintNetClassic => "Paint.NET Classic",
            Self::Neon3dClash => "3D Neon Clash",
            Self::VsBattleSplit => "VS Battle Split",
            Self::ViralArrowClickbait => "Viral Arrow Pop",
            Self::CleanCinematic => "Clean Cinematic",
            Self::Spotlight3d => "3D Spotlight",
            Self::ChromeShowcase => "Chrome Showcase",
            Self::GlitchMontage => "Glitch Montage",
            Self::EmeraldHardcore => "Emerald Hardcore",
            Self::TierListReview => "Tier List / Review",
            Self::BlankCanvas => "Blank Canvas",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Smp3dStory => "Gold + silver 3D text, warm god rays, starbursts & MC nametag",
            Self::PaintNetClassic => "Zoom blur, brightened border frame, purple-cyan glow",
            Self::Neon3dClash => "Tilted 3D neon title, speed lines, sharp center & corner badge",
            Self::VsBattleSplit => "Dual blue/orange edge glow, lightning bolt, gold VS & embers",
            Self::ViralArrowClickbait => "Red curved arrow, yellow highlight circle & arched fiery 3D",
            Self::CleanCinematic => "Crisp shader scene, clarity + bloom pop, bold silver title",
            Self::Spotlight3d => "Sharp center subject, outer zoom blur, embers & fiery 3D title",
            Self::ChromeShowcase => "Right-aligned glossy 3D chrome + inset frame for left overlay",
            Self::GlitchMontage => "Radial + zoom blur, RGB split, speed lines & slanted neon 3D",
            Self::EmeraldHardcore => "Green-gold sunbeams, floating leaves, arched 3D & DAY 1 tag",
            Self::TierListReview => "Paint.NET frame, yellow badge & huge 3D gold-white S+ TIER",
            Self::BlankCanvas => "Crisp 16:9 canvas with one clean white title — start fresh",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::Smp3dStory => "3D + RAYS",
            Self::PaintNetClassic => "BLUR + FRAME",
            Self::Neon3dClash => "3D NEON",
            Self::VsBattleSplit => "VS SPLIT",
            Self::ViralArrowClickbait => "VIRAL ARROW",
            Self::CleanCinematic => "CINEMATIC",
            Self::Spotlight3d => "SHARP CENTER",
            Self::ChromeShowcase => "CHROME SHEEN",
            Self::GlitchMontage => "RGB GLITCH",
            Self::EmeraldHardcore => "HARDCORE",
            Self::TierListReview => "TIER / REVIEW",
            Self::BlankCanvas => "SCRATCH",
        }
    }

    /// Whether multi-layer text colors should stay synced by default in this style.
    pub fn default_sync_all_text(self) -> bool {
        matches!(self, Self::PaintNetClassic | Self::ChromeShowcase)
    }

    /// Build a complete pre-styled `ThumbnailProject` for this template.
    pub fn build_project(
        self,
        default_font: String,
        chunky_font: String,
        mc_font: String,
    ) -> ThumbnailProject {
        match self {
            Self::PaintNetClassic => ThumbnailProject::new_default(default_font),

            // 1. Modern Minecraft SMP / Story style ("AI CHEATER?" + "Opus 5.6" nametag + warm God Rays + Starbursts)
            Self::Smp3dStory => {
                let mut top_accent = TextLayer::default_title(1, chunky_font.clone());
                top_accent.name = "Top Word".to_string();
                top_accent.text = "AI".to_string();
                top_accent.font_size = 310.0;
                top_accent.x = 0.50;
                top_accent.y = 0.57;
                top_accent.letter_spacing = 4.0;
                top_accent.fill = GradientFill {
                    use_gradient: true,
                    color_start: [255, 246, 118],
                    color_mid: Some([255, 198, 18]),
                    color_end: [255, 126, 0],
                    angle_deg: 90.0,
                };
                top_accent.extrude_enabled = true;
                top_accent.extrude_depth = 24.0;
                top_accent.extrude_angle_deg = 90.0;
                top_accent.extrude_auto_color = false;
                top_accent.extrude_color_top = [228, 96, 8];
                top_accent.extrude_color_bottom = [132, 34, 0];
                top_accent.bevel_enabled = true;
                top_accent.bevel_strength = 0.68;
                top_accent.glow_enabled = true;
                top_accent.glow_match_text = false;
                top_accent.glow_color = [255, 186, 36];
                top_accent.glow_radius = 20.0;
                top_accent.glow_intensity = 0.78;
                top_accent.shadow_enabled = true;
                top_accent.shadow_offset_x = 0.0;
                top_accent.shadow_offset_y = 14.0;
                top_accent.shadow_blur = 18.0;
                top_accent.shadow_opacity = 0.62;
                top_accent.outline_enabled = false;

                let mut bottom_title = TextLayer::default_title(2, chunky_font);
                bottom_title.name = "Main Title".to_string();
                bottom_title.text = "CHEATER?".to_string();
                bottom_title.font_size = 232.0;
                bottom_title.x = 0.50;
                bottom_title.y = 0.78;
                bottom_title.letter_spacing = -4.0;
                bottom_title.fill = GradientFill {
                    use_gradient: true,
                    color_start: [255, 255, 255],
                    color_mid: Some([240, 244, 250]),
                    color_end: [192, 200, 212],
                    angle_deg: 90.0,
                };
                bottom_title.extrude_enabled = true;
                bottom_title.extrude_depth = 20.0;
                bottom_title.extrude_angle_deg = 90.0;
                bottom_title.extrude_auto_color = false;
                bottom_title.extrude_color_top = [138, 144, 156];
                bottom_title.extrude_color_bottom = [48, 52, 62];
                bottom_title.bevel_enabled = true;
                bottom_title.bevel_strength = 0.55;
                bottom_title.glow_enabled = true;
                bottom_title.glow_match_text = false;
                bottom_title.glow_color = [255, 255, 255];
                bottom_title.glow_radius = 12.0;
                bottom_title.glow_intensity = 0.32;
                bottom_title.shadow_enabled = true;
                bottom_title.shadow_offset_x = 0.0;
                bottom_title.shadow_offset_y = 14.0;
                bottom_title.shadow_blur = 20.0;
                bottom_title.shadow_opacity = 0.75;
                bottom_title.outline_enabled = false;

                let nametag = TextLayer::default_nametag(3, mc_font, "Opus 5.6");

                ThumbnailProject {
                    resolution: ResolutionPreset::Hd1080,
                    bg_visible: true,
                    bg_solid_color: default_bg_solid(),
                    blur: BlurSettings {
                        zoom_blur: 0.0,
                        radial_blur_deg: 0.0,
                        gaussian_blur: 0.0,
                        center_x: 0.5,
                        center_y: 0.5,
                        center_sharp_radius: 0.0,
                        center_sharp_feather: 0.22,
                        quality_samples: 24,
                    },
                    grade: ColorGradeSettings {
                        bg_zoom: 1.0,
                        bg_pan_x: 0.0,
                        bg_pan_y: 0.0,
                        brightness: 0.02,
                        contrast: 1.10,
                        saturation: 1.22,
                        darken: 0.0,
                        vignette_strength: 0.34,
                        vignette_softness: 0.58,
                        bottom_fade: 0.42,
                        bottom_fade_height: 0.40,
                    },
                    frame: FrameSettings {
                        enabled: false,
                        ..FrameSettings::default()
                    },
                    texts: vec![top_accent, bottom_title, nametag],
                    overlays: Vec::new(),
                    stickers: Vec::new(),
                    lighting: LightingSettings {
                        rays_enabled: true,
                        rays_x: 0.48,
                        rays_y: 0.14,
                        rays_color: [255, 224, 130],
                        rays_strength: 0.22,
                        rays_count: 10,
                        rays_spread: 0.72,
                        ..LightingSettings::default()
                    },
                    particles: ParticleSettings {
                        kind: ParticleKind::Starbursts,
                        density: 0.26,
                        intensity: 0.52,
                        scale: 0.65,
                        color: [255, 168, 108],
                        color_alt: [255, 245, 224],
                        seed: 73,
                        in_front_of_text: false,
                    },
                    post_fx: PostFxSettings {
                        temperature: 0.04,
                        vibrance: 0.12,
                        clarity: 0.22,
                        bloom_strength: 0.18,
                        ..PostFxSettings::default()
                    },
                    // Main Title on top so "CHEATER?" overlaps cleanly over the bottom of "AI"
                    layer_order: vec![
                        LayerRef::BorderFrame,
                        LayerRef::Text(3),
                        LayerRef::Text(1),
                        LayerRef::Text(2),
                    ],
                    sharp_strokes: Vec::new(),
                    next_id: 4,
                }
            }

            // 3. High-energy 3D Neon PvP / Clash thumbnail + Speed Lines
            Self::Neon3dClash => {
                let mut main = TextLayer::default_title(1, chunky_font.clone());
                main.name = "Main Title".to_string();
                main.text = "UNSTOPPABLE".to_string();
                main.font_size = 185.0;
                main.x = 0.50;
                main.y = 0.74;
                main.rotation_deg = -3.0;
                main.letter_spacing = -3.0;
                main.fill = GradientFill {
                    use_gradient: true,
                    color_start: [94, 244, 255],
                    color_mid: Some([178, 130, 255]),
                    color_end: [255, 76, 212],
                    angle_deg: 0.0,
                };
                main.extrude_enabled = true;
                main.extrude_depth = 18.0;
                main.extrude_angle_deg = 95.0;
                main.extrude_auto_color = true;
                main.bevel_enabled = true;
                main.bevel_strength = 0.52;
                main.outline_enabled = true;
                main.outline_color = [10, 10, 18];
                main.outline_width = 7.0;
                main.glow_enabled = true;
                main.glow_match_text = true;
                main.glow_radius = 16.0;
                main.glow_intensity = 0.95;
                main.shadow_enabled = true;
                main.shadow_offset_y = 14.0;
                main.shadow_blur = 18.0;
                main.shadow_opacity = 0.75;

                let mut badge = TextLayer::default_nametag(2, chunky_font, "NEW META");
                badge.name = "Badge".to_string();
                badge.font_size = 54.0;
                badge.x = 0.17;
                badge.y = 0.13;
                badge.rotation_deg = -4.0;
                badge.bg_box_color = [235, 34, 72];
                badge.bg_box_opacity = 0.94;
                badge.bg_box_pad_x = 24.0;
                badge.bg_box_pad_y = 10.0;
                badge.bg_box_radius = 12.0;

                ThumbnailProject {
                    resolution: ResolutionPreset::Hd1080,
                    bg_visible: true,
                    bg_solid_color: default_bg_solid(),
                    blur: BlurSettings {
                        zoom_blur: 14.0,
                        radial_blur_deg: 0.0,
                        gaussian_blur: 0.0,
                        center_x: 0.5,
                        center_y: 0.45,
                        center_sharp_radius: 0.24,
                        center_sharp_feather: 0.20,
                        quality_samples: 24,
                    },
                    grade: ColorGradeSettings {
                        contrast: 1.12,
                        saturation: 1.24,
                        vignette_strength: 0.36,
                        vignette_softness: 0.55,
                        bottom_fade: 0.48,
                        bottom_fade_height: 0.42,
                        ..ColorGradeSettings::default()
                    },
                    frame: FrameSettings {
                        enabled: false,
                        ..FrameSettings::default()
                    },
                    texts: vec![main, badge],
                    overlays: Vec::new(),
                    stickers: Vec::new(),
                    lighting: LightingSettings::default(),
                    particles: ParticleSettings {
                        kind: ParticleKind::SpeedLines,
                        density: 0.50,
                        intensity: 0.55,
                        scale: 1.0,
                        color: [120, 236, 255],
                        color_alt: [255, 96, 224],
                        seed: 17,
                        in_front_of_text: false,
                    },
                    post_fx: PostFxSettings {
                        vibrance: 0.16,
                        clarity: 0.20,
                        bloom_strength: 0.18,
                        ..PostFxSettings::default()
                    },
                    layer_order: vec![LayerRef::BorderFrame, LayerRef::Text(2), LayerRef::Text(1)],
                    sharp_strokes: Vec::new(),
                    next_id: 3,
                }
            }

            // 4. VS Battle Split (dual blue/orange edge glow, center lightning bolt, gold VS, WHO WINS?, embers)
            Self::VsBattleSplit => {
                let mut vs = TextLayer::default_title(1, chunky_font.clone());
                vs.name = "VS Title".to_string();
                vs.text = "VS".to_string();
                vs.font_size = 274.0;
                vs.x = 0.50;
                vs.y = 0.45;
                vs.skew_deg = -6.0;
                vs.letter_spacing = 2.0;
                vs.fill = GradientFill {
                    use_gradient: true,
                    color_start: [255, 248, 138],
                    color_mid: Some([255, 198, 28]),
                    color_end: [255, 108, 12],
                    angle_deg: 90.0,
                };
                vs.extrude_enabled = true;
                vs.extrude_depth = 22.0;
                vs.extrude_angle_deg = 95.0;
                vs.extrude_auto_color = false;
                vs.extrude_color_top = [212, 96, 12];
                vs.extrude_color_bottom = [108, 26, 4];
                vs.bevel_enabled = true;
                vs.bevel_strength = 0.65;
                vs.metallic_sheen = 0.35;
                vs.outline_enabled = true;
                vs.outline_color = [18, 10, 12];
                vs.outline_width = 8.0;
                vs.outer_stroke_enabled = true;
                vs.outer_stroke_color = [255, 255, 255];
                vs.outer_stroke_width = 4.0;
                vs.glow_enabled = true;
                vs.glow_match_text = false;
                vs.glow_color = [255, 182, 32];
                vs.glow_radius = 22.0;
                vs.glow_intensity = 0.85;
                vs.shadow_enabled = true;
                vs.shadow_offset_y = 14.0;
                vs.shadow_blur = 20.0;
                vs.shadow_opacity = 0.78;

                let mut bottom = TextLayer::default_title(2, chunky_font);
                bottom.name = "Bottom Title".to_string();
                bottom.text = "WHO WINS?".to_string();
                bottom.font_size = 166.0;
                bottom.x = 0.50;
                bottom.y = 0.81;
                bottom.letter_spacing = -2.0;
                bottom.fill = GradientFill {
                    use_gradient: true,
                    color_start: [255, 255, 255],
                    color_mid: Some([238, 244, 255]),
                    color_end: [188, 198, 218],
                    angle_deg: 90.0,
                };
                bottom.extrude_enabled = true;
                bottom.extrude_depth = 16.0;
                bottom.extrude_angle_deg = 90.0;
                bottom.extrude_auto_color = false;
                bottom.extrude_color_top = [132, 140, 158];
                bottom.extrude_color_bottom = [42, 46, 58];
                bottom.bevel_enabled = true;
                bottom.bevel_strength = 0.50;
                bottom.outline_enabled = true;
                bottom.outline_color = [10, 12, 18];
                bottom.outline_width = 7.0;
                bottom.glow_enabled = true;
                bottom.glow_match_text = false;
                bottom.glow_color = [255, 255, 255];
                bottom.glow_radius = 12.0;
                bottom.glow_intensity = 0.35;
                bottom.shadow_enabled = true;
                bottom.shadow_offset_y = 12.0;
                bottom.shadow_blur = 18.0;
                bottom.shadow_opacity = 0.76;

                let mut bolt = StickerLayer::new(3, StickerKind::LightningBolt);
                bolt.x = 0.50;
                bolt.y = 0.45;
                bolt.scale = 0.54;
                bolt.rotation_deg = 6.0;
                bolt.glow_radius = 28.0;
                bolt.glow_intensity = 0.92;

                ThumbnailProject {
                    resolution: ResolutionPreset::Hd1080,
                    bg_visible: true,
                    bg_solid_color: default_bg_solid(),
                    blur: BlurSettings {
                        zoom_blur: 0.0,
                        radial_blur_deg: 0.0,
                        gaussian_blur: 0.0,
                        ..BlurSettings::default()
                    },
                    grade: ColorGradeSettings {
                        contrast: 1.12,
                        saturation: 1.20,
                        vignette_strength: 0.32,
                        vignette_softness: 0.55,
                        bottom_fade: 0.44,
                        bottom_fade_height: 0.38,
                        ..ColorGradeSettings::default()
                    },
                    frame: FrameSettings {
                        enabled: false,
                        ..FrameSettings::default()
                    },
                    texts: vec![vs, bottom],
                    overlays: Vec::new(),
                    stickers: vec![bolt],
                    lighting: LightingSettings {
                        edge_glow_enabled: true,
                        edge_left_color: [56, 136, 255],
                        edge_right_color: [255, 110, 28],
                        edge_glow_strength: 0.55,
                        ..LightingSettings::default()
                    },
                    particles: ParticleSettings {
                        kind: ParticleKind::Embers,
                        density: 0.48,
                        intensity: 0.72,
                        scale: 1.0,
                        color: [255, 168, 48],
                        color_alt: [96, 188, 255],
                        seed: 99,
                        in_front_of_text: false,
                    },
                    post_fx: PostFxSettings {
                        vibrance: 0.18,
                        clarity: 0.24,
                        bloom_strength: 0.22,
                        ..PostFxSettings::default()
                    },
                    layer_order: vec![
                        LayerRef::BorderFrame,
                        LayerRef::Sticker(3),
                        LayerRef::Text(1),
                        LayerRef::Text(2),
                    ],
                    sharp_strokes: Vec::new(),
                    next_id: 4,
                }
            }

            // 5. Viral Arrow Pop (boosted scene + big red CurvedArrow + yellow HighlightCircle + arched fiery 3D SECRET?!)
            Self::ViralArrowClickbait => {
                let mut title = TextLayer::default_title(1, chunky_font);
                title.name = "Main Title".to_string();
                title.text = "SECRET?!".to_string();
                title.font_size = 220.0;
                title.x = 0.36;
                title.y = 0.77;
                title.rotation_deg = -4.0;
                title.arc_bend = 0.20;
                title.skew_deg = -5.0;
                title.letter_spacing = -2.0;
                title.fill = GradientFill {
                    use_gradient: true,
                    color_start: [255, 246, 116],
                    color_mid: Some([255, 152, 24]),
                    color_end: [255, 38, 52],
                    angle_deg: 90.0,
                };
                title.extrude_enabled = true;
                title.extrude_depth = 20.0;
                title.extrude_angle_deg = 92.0;
                title.extrude_auto_color = true;
                title.bevel_enabled = true;
                title.bevel_strength = 0.62;
                title.outline_enabled = true;
                title.outline_color = [18, 8, 8];
                title.outline_width = 8.0;
                title.outer_stroke_enabled = true;
                title.outer_stroke_color = [255, 255, 255];
                title.outer_stroke_width = 5.0;
                title.glow_enabled = true;
                title.glow_match_text = false;
                title.glow_color = [255, 92, 28];
                title.glow_radius = 18.0;
                title.glow_intensity = 0.72;
                title.shadow_enabled = true;
                title.shadow_offset_y = 14.0;
                title.shadow_blur = 20.0;
                title.shadow_opacity = 0.78;

                let mut arrow = StickerLayer::new(2, StickerKind::CurvedArrow);
                arrow.x = 0.50;
                arrow.y = 0.43;
                arrow.scale = 0.29;
                arrow.rotation_deg = 2.0;
                arrow.thickness = 1.15;
                arrow.curve = 0.48;

                let mut circle = StickerLayer::new(3, StickerKind::HighlightCircle);
                circle.x = 0.72;
                circle.y = 0.44;
                circle.scale = 0.30;
                circle.thickness = 1.10;

                ThumbnailProject {
                    resolution: ResolutionPreset::Hd1080,
                    bg_visible: true,
                    bg_solid_color: default_bg_solid(),
                    blur: BlurSettings {
                        zoom_blur: 0.0,
                        radial_blur_deg: 0.0,
                        gaussian_blur: 0.0,
                        ..BlurSettings::default()
                    },
                    grade: ColorGradeSettings {
                        brightness: 0.03,
                        contrast: 1.12,
                        saturation: 1.24,
                        vignette_strength: 0.24,
                        vignette_softness: 0.60,
                        bottom_fade: 0.34,
                        bottom_fade_height: 0.34,
                        ..ColorGradeSettings::default()
                    },
                    frame: FrameSettings {
                        enabled: false,
                        ..FrameSettings::default()
                    },
                    texts: vec![title],
                    overlays: Vec::new(),
                    stickers: vec![arrow, circle],
                    lighting: LightingSettings::default(),
                    particles: ParticleSettings::default(),
                    post_fx: PostFxSettings {
                        temperature: 0.04,
                        vibrance: 0.24,
                        clarity: 0.30,
                        bloom_strength: 0.14,
                        ..PostFxSettings::default()
                    },
                    layer_order: vec![
                        LayerRef::BorderFrame,
                        LayerRef::Sticker(3),
                        LayerRef::Sticker(2),
                        LayerRef::Text(1),
                    ],
                    sharp_strokes: Vec::new(),
                    next_id: 4,
                }
            }

            // 6. Ultra-clean unblurred SMP / Challenge showcase
            Self::CleanCinematic => {
                let mut title = TextLayer::default_title(1, chunky_font);
                title.name = "Main Title".to_string();
                title.text = "DAY 100".to_string();
                title.font_size = 240.0;
                title.x = 0.50;
                title.y = 0.77;
                title.letter_spacing = -2.0;
                title.fill = GradientFill {
                    use_gradient: true,
                    color_start: [255, 255, 255],
                    color_mid: None,
                    color_end: [208, 216, 232],
                    angle_deg: 90.0,
                };
                title.extrude_enabled = false;
                title.bevel_enabled = true;
                title.bevel_strength = 0.40;
                title.outline_enabled = true;
                title.outline_color = [10, 12, 18];
                title.outline_width = 9.0;
                title.glow_enabled = false;
                title.shadow_enabled = true;
                title.shadow_offset_y = 14.0;
                title.shadow_blur = 22.0;
                title.shadow_opacity = 0.78;

                let mut tag = TextLayer::default_nametag(2, mc_font, "EPISODE 1");
                tag.name = "Tag".to_string();
                tag.font_size = 52.0;
                tag.x = 0.16;
                tag.y = 0.12;
                tag.bg_box_color = [0, 0, 0];
                tag.bg_box_opacity = 0.62;
                tag.bg_box_pad_x = 20.0;
                tag.bg_box_pad_y = 10.0;
                tag.bg_box_radius = 6.0;

                ThumbnailProject {
                    resolution: ResolutionPreset::Hd1080,
                    bg_visible: true,
                    bg_solid_color: default_bg_solid(),
                    blur: BlurSettings {
                        zoom_blur: 0.0,
                        radial_blur_deg: 0.0,
                        gaussian_blur: 0.0,
                        ..BlurSettings::default()
                    },
                    grade: ColorGradeSettings {
                        contrast: 1.08,
                        saturation: 1.15,
                        vignette_strength: 0.28,
                        vignette_softness: 0.60,
                        bottom_fade: 0.45,
                        bottom_fade_height: 0.38,
                        ..ColorGradeSettings::default()
                    },
                    frame: FrameSettings {
                        enabled: false,
                        ..FrameSettings::default()
                    },
                    texts: vec![title, tag],
                    overlays: Vec::new(),
                    stickers: Vec::new(),
                    lighting: LightingSettings::default(),
                    particles: ParticleSettings::default(),
                    post_fx: PostFxSettings {
                        vibrance: 0.10,
                        clarity: 0.25,
                        bloom_strength: 0.20,
                        ..PostFxSettings::default()
                    },
                    layer_order: vec![LayerRef::BorderFrame, LayerRef::Text(2), LayerRef::Text(1)],
                    sharp_strokes: Vec::new(),
                    next_id: 3,
                }
            }

            // 7. Sharp Center Character + Heavy Outer Zoom Blur + Embers + Fiery 3D Lower-Third Title
            Self::Spotlight3d => {
                let mut title = TextLayer::default_title(1, chunky_font.clone());
                title.name = "Main Title".to_string();
                title.text = "BANNED?!".to_string();
                title.font_size = 248.0;
                title.x = 0.50;
                title.y = 0.76;
                title.letter_spacing = -3.0;
                title.fill = GradientFill {
                    use_gradient: true,
                    color_start: [255, 232, 92],
                    color_mid: Some([255, 128, 32]),
                    color_end: [255, 42, 68],
                    angle_deg: 90.0,
                };
                title.extrude_enabled = true;
                title.extrude_depth = 22.0;
                title.extrude_angle_deg = 90.0;
                title.extrude_auto_color = true;
                title.bevel_enabled = true;
                title.bevel_strength = 0.60;
                title.outline_enabled = true;
                title.outline_color = [18, 6, 8];
                title.outline_width = 7.0;
                title.glow_enabled = true;
                title.glow_match_text = false;
                title.glow_color = [255, 96, 36];
                title.glow_radius = 18.0;
                title.glow_intensity = 0.80;
                title.shadow_enabled = true;
                title.shadow_offset_y = 14.0;
                title.shadow_blur = 20.0;
                title.shadow_opacity = 0.78;

                let mut sub = TextLayer::default_subtitle(2, chunky_font);
                sub.visible = false;
                sub.text.clear();

                ThumbnailProject {
                    resolution: ResolutionPreset::Hd1080,
                    bg_visible: true,
                    bg_solid_color: default_bg_solid(),
                    blur: BlurSettings {
                        zoom_blur: 42.0,
                        radial_blur_deg: 0.0,
                        gaussian_blur: 1.5,
                        center_x: 0.5,
                        center_y: 0.44,
                        center_sharp_radius: 0.25,
                        center_sharp_feather: 0.18,
                        quality_samples: 24,
                    },
                    grade: ColorGradeSettings {
                        contrast: 1.12,
                        saturation: 1.18,
                        vignette_strength: 0.35,
                        vignette_softness: 0.55,
                        bottom_fade: 0.42,
                        bottom_fade_height: 0.40,
                        ..ColorGradeSettings::default()
                    },
                    frame: FrameSettings {
                        enabled: false,
                        ..FrameSettings::default()
                    },
                    texts: vec![title, sub],
                    overlays: Vec::new(),
                    stickers: Vec::new(),
                    lighting: LightingSettings::default(),
                    particles: ParticleSettings {
                        kind: ParticleKind::Embers,
                        density: 0.45,
                        intensity: 0.70,
                        scale: 1.0,
                        color: [255, 138, 36],
                        color_alt: [255, 224, 96],
                        seed: 24,
                        in_front_of_text: false,
                    },
                    post_fx: PostFxSettings {
                        vibrance: 0.14,
                        clarity: 0.20,
                        bloom_strength: 0.18,
                        ..PostFxSettings::default()
                    },
                    layer_order: vec![LayerRef::BorderFrame, LayerRef::Text(2), LayerRef::Text(1)],
                    sharp_strokes: Vec::new(),
                    next_id: 3,
                }
            }

            // 8. Right-Aligned 3D Metallic Chrome Title + Sheen + Inset Frame (ready for left overlay)
            Self::ChromeShowcase => {
                let mut proj = ThumbnailProject::new_default(default_font);
                apply_style_preset(&mut proj, "chrome_right");
                if let Some(t) = proj.texts.get_mut(0) {
                    t.text = "UPDATE".to_string();
                    t.font_size = 220.0;
                    t.x = 0.64;
                    t.y = 0.44;
                    t.extrude_enabled = true;
                    t.extrude_depth = 16.0;
                    t.extrude_angle_deg = 90.0;
                    t.extrude_auto_color = true;
                    t.bevel_enabled = true;
                    t.bevel_strength = 0.55;
                    t.metallic_sheen = 0.55;
                    t.shadow_offset_y = 12.0;
                    t.shadow_blur = 16.0;
                    t.shadow_opacity = 0.65;
                }
                if let Some(s) = proj.texts.get_mut(1) {
                    s.visible = true;
                    s.text = "v2.0 REVIEW".to_string();
                    s.font_size = 104.0;
                    s.x = 0.64;
                    s.y = 0.64;
                    s.extrude_enabled = true;
                    s.extrude_depth = 10.0;
                    s.extrude_angle_deg = 90.0;
                    s.extrude_auto_color = true;
                    s.bevel_enabled = true;
                    s.bevel_strength = 0.45;
                    s.metallic_sheen = 0.55;
                }
                proj.post_fx.clarity = 0.16;
                proj.post_fx.bloom_strength = 0.12;
                proj
            }

            // 9. Glitch Montage (radial + zoom blur, chromatic aberration 4.5, speed lines, slanted cyan-magenta 3D INSANE)
            Self::GlitchMontage => {
                let mut title = TextLayer::default_title(1, chunky_font);
                title.name = "Main Title".to_string();
                title.text = "INSANE".to_string();
                title.font_size = 256.0;
                title.x = 0.50;
                title.y = 0.54;
                title.rotation_deg = -5.0;
                title.skew_deg = -14.0;
                title.letter_spacing = -2.0;
                title.fill = GradientFill {
                    use_gradient: true,
                    color_start: [0, 244, 255],
                    color_mid: Some([168, 108, 255]),
                    color_end: [255, 42, 206],
                    angle_deg: 0.0,
                };
                title.extrude_enabled = true;
                title.extrude_depth = 22.0;
                title.extrude_angle_deg = 108.0;
                title.extrude_auto_color = true;
                title.bevel_enabled = true;
                title.bevel_strength = 0.60;
                title.metallic_sheen = 0.35;
                title.outline_enabled = true;
                title.outline_color = [10, 8, 22];
                title.outline_width = 8.0;
                title.glow_enabled = true;
                title.glow_match_text = true;
                title.glow_radius = 22.0;
                title.glow_intensity = 1.05;
                title.shadow_enabled = true;
                title.shadow_offset_y = 14.0;
                title.shadow_blur = 20.0;
                title.shadow_opacity = 0.80;

                ThumbnailProject {
                    resolution: ResolutionPreset::Hd1080,
                    bg_visible: true,
                    bg_solid_color: default_bg_solid(),
                    blur: BlurSettings {
                        zoom_blur: 28.0,
                        radial_blur_deg: 3.2,
                        gaussian_blur: 0.5,
                        center_x: 0.5,
                        center_y: 0.5,
                        center_sharp_radius: 0.22,
                        center_sharp_feather: 0.18,
                        quality_samples: 24,
                    },
                    grade: ColorGradeSettings {
                        contrast: 1.15,
                        saturation: 1.26,
                        vignette_strength: 0.42,
                        vignette_softness: 0.52,
                        bottom_fade: 0.34,
                        bottom_fade_height: 0.36,
                        ..ColorGradeSettings::default()
                    },
                    frame: FrameSettings {
                        enabled: false,
                        ..FrameSettings::default()
                    },
                    texts: vec![title],
                    overlays: Vec::new(),
                    stickers: Vec::new(),
                    lighting: LightingSettings {
                        edge_glow_enabled: true,
                        edge_left_color: [0, 228, 255],
                        edge_right_color: [255, 36, 188],
                        edge_glow_strength: 0.36,
                        ..LightingSettings::default()
                    },
                    particles: ParticleSettings {
                        kind: ParticleKind::SpeedLines,
                        density: 0.62,
                        intensity: 0.72,
                        scale: 1.1,
                        color: [0, 240, 255],
                        color_alt: [255, 42, 200],
                        seed: 77,
                        in_front_of_text: false,
                    },
                    post_fx: PostFxSettings {
                        vibrance: 0.20,
                        clarity: 0.26,
                        bloom_strength: 0.22,
                        chromatic_aberration: 4.5,
                        film_grain: 0.05,
                        ..PostFxSettings::default()
                    },
                    layer_order: vec![LayerRef::BorderFrame, LayerRef::Text(1)],
                    sharp_strokes: Vec::new(),
                    next_id: 2,
                }
            }

            // 10. Emerald Hardcore (green-gold lighting, floating leaves, arched 3D emerald-gold HARDCORE + DAY 1 nametag)
            Self::EmeraldHardcore => {
                let mut title = TextLayer::default_title(1, chunky_font);
                title.name = "Main Title".to_string();
                title.text = "HARDCORE".to_string();
                title.font_size = 208.0;
                title.x = 0.50;
                title.y = 0.76;
                title.arc_bend = 0.18;
                title.letter_spacing = -2.0;
                title.fill = GradientFill {
                    use_gradient: true,
                    color_start: [244, 255, 112],
                    color_mid: Some([82, 246, 132]),
                    color_end: [18, 178, 92],
                    angle_deg: 90.0,
                };
                title.extrude_enabled = true;
                title.extrude_depth = 22.0;
                title.extrude_angle_deg = 90.0;
                title.extrude_auto_color = false;
                title.extrude_color_top = [26, 132, 68];
                title.extrude_color_bottom = [8, 56, 30];
                title.bevel_enabled = true;
                title.bevel_strength = 0.62;
                title.outline_enabled = true;
                title.outline_color = [8, 22, 12];
                title.outline_width = 7.0;
                title.glow_enabled = true;
                title.glow_match_text = false;
                title.glow_color = [72, 244, 128];
                title.glow_radius = 18.0;
                title.glow_intensity = 0.62;
                title.shadow_enabled = true;
                title.shadow_offset_y = 14.0;
                title.shadow_blur = 20.0;
                title.shadow_opacity = 0.76;

                let mut tag = TextLayer::default_nametag(2, mc_font, "DAY 1");
                tag.name = "Day Tag".to_string();
                tag.font_size = 56.0;
                tag.x = 0.50;
                tag.y = 0.12;
                tag.bg_box_color = [10, 28, 16];
                tag.bg_box_opacity = 0.72;
                tag.bg_box_pad_x = 24.0;
                tag.bg_box_pad_y = 10.0;
                tag.bg_box_radius = 5.0;

                ThumbnailProject {
                    resolution: ResolutionPreset::Hd1080,
                    bg_visible: true,
                    bg_solid_color: default_bg_solid(),
                    blur: BlurSettings {
                        zoom_blur: 0.0,
                        radial_blur_deg: 0.0,
                        gaussian_blur: 0.0,
                        ..BlurSettings::default()
                    },
                    grade: ColorGradeSettings {
                        brightness: 0.02,
                        contrast: 1.10,
                        saturation: 1.20,
                        vignette_strength: 0.30,
                        vignette_softness: 0.58,
                        bottom_fade: 0.44,
                        bottom_fade_height: 0.40,
                        ..ColorGradeSettings::default()
                    },
                    frame: FrameSettings {
                        enabled: false,
                        ..FrameSettings::default()
                    },
                    texts: vec![title, tag],
                    overlays: Vec::new(),
                    stickers: Vec::new(),
                    lighting: LightingSettings {
                        rays_enabled: true,
                        rays_x: 0.50,
                        rays_y: 0.08,
                        rays_color: [176, 255, 138],
                        rays_strength: 0.36,
                        rays_count: 10,
                        rays_spread: 0.85,
                        ..LightingSettings::default()
                    },
                    particles: ParticleSettings {
                        kind: ParticleKind::Leaves,
                        density: 0.50,
                        intensity: 0.72,
                        scale: 1.05,
                        color: [78, 232, 114],
                        color_alt: [242, 212, 74],
                        seed: 108,
                        in_front_of_text: false,
                    },
                    post_fx: PostFxSettings {
                        temperature: 0.05,
                        vibrance: 0.22,
                        clarity: 0.24,
                        bloom_strength: 0.18,
                        ..PostFxSettings::default()
                    },
                    layer_order: vec![LayerRef::BorderFrame, LayerRef::Text(2), LayerRef::Text(1)],
                    sharp_strokes: Vec::new(),
                    next_id: 3,
                }
            }

            // 11. Tier List / Review (Paint.NET inset frame + top yellow badge BEST CLIENT? + huge 3D gold-white S+ TIER)
            Self::TierListReview => {
                let mut title = TextLayer::default_title(1, chunky_font.clone());
                title.name = "Main Title".to_string();
                title.text = "S+ TIER".to_string();
                title.font_size = 256.0;
                title.x = 0.50;
                title.y = 0.58;
                title.letter_spacing = -2.0;
                title.fill = GradientFill {
                    use_gradient: true,
                    color_start: [255, 252, 210],
                    color_mid: Some([255, 216, 68]),
                    color_end: [255, 136, 18],
                    angle_deg: 90.0,
                };
                title.extrude_enabled = true;
                title.extrude_depth = 22.0;
                title.extrude_angle_deg = 90.0;
                title.extrude_auto_color = false;
                title.extrude_color_top = [210, 118, 14];
                title.extrude_color_bottom = [112, 42, 4];
                title.bevel_enabled = true;
                title.bevel_strength = 0.64;
                title.metallic_sheen = 0.42;
                title.outline_enabled = true;
                title.outline_color = [16, 12, 8];
                title.outline_width = 8.0;
                title.glow_enabled = true;
                title.glow_match_text = false;
                title.glow_color = [255, 200, 48];
                title.glow_radius = 18.0;
                title.glow_intensity = 0.72;
                title.shadow_enabled = true;
                title.shadow_offset_y = 14.0;
                title.shadow_blur = 20.0;
                title.shadow_opacity = 0.76;

                let mut badge = TextLayer::default_nametag(2, chunky_font, "BEST CLIENT?");
                badge.name = "Top Badge".to_string();
                badge.font_size = 56.0;
                badge.x = 0.50;
                badge.y = 0.16;
                badge.fill = GradientFill {
                    use_gradient: false,
                    color_start: [18, 16, 12],
                    color_mid: None,
                    color_end: [18, 16, 12],
                    angle_deg: 90.0,
                };
                badge.shadow_enabled = false;
                badge.bg_box_color = [255, 216, 36];
                badge.bg_box_opacity = 0.96;
                badge.bg_box_pad_x = 28.0;
                badge.bg_box_pad_y = 12.0;
                badge.bg_box_radius = 12.0;

                ThumbnailProject {
                    resolution: ResolutionPreset::Hd1080,
                    bg_visible: true,
                    bg_solid_color: default_bg_solid(),
                    blur: BlurSettings {
                        zoom_blur: 18.0,
                        radial_blur_deg: 0.0,
                        gaussian_blur: 1.8,
                        center_x: 0.5,
                        center_y: 0.5,
                        center_sharp_radius: 0.0,
                        center_sharp_feather: 0.22,
                        quality_samples: 24,
                    },
                    grade: ColorGradeSettings {
                        contrast: 1.08,
                        saturation: 1.14,
                        vignette_strength: 0.24,
                        vignette_softness: 0.58,
                        bottom_fade: 0.30,
                        bottom_fade_height: 0.36,
                        ..ColorGradeSettings::default()
                    },
                    frame: FrameSettings::default(),
                    texts: vec![title, badge],
                    overlays: Vec::new(),
                    stickers: Vec::new(),
                    lighting: LightingSettings::default(),
                    particles: ParticleSettings::default(),
                    post_fx: PostFxSettings {
                        vibrance: 0.16,
                        clarity: 0.22,
                        bloom_strength: 0.16,
                        ..PostFxSettings::default()
                    },
                    layer_order: vec![LayerRef::BorderFrame, LayerRef::Text(2), LayerRef::Text(1)],
                    sharp_strokes: Vec::new(),
                    next_id: 3,
                }
            }

            // 12. Blank Canvas (crisp clean 16:9 canvas with one centered white bold title, zero blur, zero frame)
            Self::BlankCanvas => {
                let mut title = TextLayer::default_title(1, chunky_font);
                title.name = "Title".to_string();
                title.text = "TITLE".to_string();
                title.font_size = 210.0;
                title.x = 0.50;
                title.y = 0.50;
                title.letter_spacing = 0.0;
                title.fill = GradientFill {
                    use_gradient: false,
                    color_start: [255, 255, 255],
                    color_mid: None,
                    color_end: [255, 255, 255],
                    angle_deg: 90.0,
                };
                title.glow_enabled = false;
                title.outline_enabled = false;
                title.shadow_enabled = true;
                title.shadow_offset_x = 0.0;
                title.shadow_offset_y = 6.0;
                title.shadow_blur = 14.0;
                title.shadow_opacity = 0.50;

                ThumbnailProject {
                    resolution: ResolutionPreset::Hd1080,
                    bg_visible: true,
                    bg_solid_color: default_bg_solid(),
                    blur: BlurSettings {
                        zoom_blur: 0.0,
                        radial_blur_deg: 0.0,
                        gaussian_blur: 0.0,
                        ..BlurSettings::default()
                    },
                    grade: ColorGradeSettings::default(),
                    frame: FrameSettings {
                        enabled: false,
                        ..FrameSettings::default()
                    },
                    texts: vec![title],
                    overlays: Vec::new(),
                    stickers: Vec::new(),
                    lighting: LightingSettings::default(),
                    particles: ParticleSettings::default(),
                    post_fx: PostFxSettings::default(),
                    layer_order: vec![LayerRef::BorderFrame, LayerRef::Text(1)],
                    sharp_strokes: Vec::new(),
                    next_id: 2,
                }
            }
        }
    }
}
