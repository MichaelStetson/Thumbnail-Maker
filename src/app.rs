use crate::fonts::FontLibrary;
use crate::icons::{self, Icon};
use crate::model::{
    apply_style_preset, lerp_rgb, BlendMode, GradientCategory, GradientPreset, LayerRef,
    LightingSettings, MaskBrushStroke, OuterRimMode, OverlayLayer, ParticleKind, ParticleSettings,
    PostFxSettings, ResolutionPreset, StickerKind, StyleCategory, TextAlign, TextLayer,
    ThumbnailProject, ThumbnailStyle, GRADIENT_PRESETS,
};
use crate::pdn::load_background_image;
use crate::projects::{self, ProjectSummary};
use crate::render::{BoundKind, LayerBounds, RenderEngine};
use crate::updater::{self, ReleaseUpdate, UpdateEvent};
use crate::yt_preview::{self, YtPreviewState};
use eframe::egui;
use image::RgbaImage;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppScreen {
    HomeGrid,
    Editor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    Layer,
    SceneFx,
    Stickers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CanvasTool {
    MoveLayers,
    TextTool,
    PaintSharpMask,
    PickBlurCenter,
}

impl CanvasTool {
    fn label(self) -> &'static str {
        match self {
            Self::MoveLayers => "Move",
            Self::TextTool => "Text",
            Self::PaintSharpMask => "Sharp Brush",
            Self::PickBlurCenter => "Blur Center",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectedLayerKind {
    Text(u64),
    Overlay(u64),
    Sticker(u64),
    BorderFrame,
    Background,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragTarget {
    Text(u64),
    Overlay(u64),
    Sticker(u64),
    Background,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GizmoDragMode {
    Move,
    ResizeCorner,
    Rotate,
}

#[derive(Debug, Clone, Copy)]
struct DragState {
    target: DragTarget,
    mode: GizmoDragMode,
    start_mouse_norm: (f32, f32),
    start_pos: (f32, f32),
    start_size: f32,
    start_rot_deg: f32,
    start_mouse_angle: f32,
    start_mouse_dist: f32,
    pivot_screen: egui::Pos2,
}

#[derive(Debug, Clone, Copy)]
struct SnapLine {
    norm_pos: f32,
    is_center: bool,
}

#[derive(Debug, Clone)]
struct LayerPropsModal {
    target: SelectedLayerKind,
    snapshot: ThumbnailProject,
}

#[derive(Debug, Clone)]
struct HistoryEntry {
    label: String,
    project: ThumbnailProject,
}

fn sticker_kind_to_icon(kind: StickerKind) -> Icon {
    match kind {
        StickerKind::CurvedArrow => Icon::StickerCurvedArrow,
        StickerKind::StraightArrow => Icon::StickerStraightArrow,
        StickerKind::HighlightCircle => Icon::StickerCircle,
        StickerKind::Starburst => Icon::StickerStarburst,
        StickerKind::LightningBolt => Icon::StickerLightning,
        StickerKind::WindSwoosh => Icon::StickerSwoosh,
        StickerKind::Exclamation => Icon::StickerExclamation,
        StickerKind::Question => Icon::StickerQuestion,
        StickerKind::Checkmark => Icon::StickerCheck,
        StickerKind::Cross => Icon::StickerCross,
    }
}

pub struct ThumbnailApp {
    project: ThumbnailProject,
    fonts: FontLibrary,
    engine: RenderEngine,

    source_bg: Option<RgbaImage>,
    source_bg_path: Option<PathBuf>,
    last_export_path: Option<PathBuf>,
    bg_version: u64,

    // Paint.NET-style clickable History stack
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    committed_project: ThumbnailProject,
    last_edit_time: Option<Instant>,
    pending_history_label: String,

    preview_tex: Option<egui::TextureHandle>,
    orig_tex: Option<egui::TextureHandle>,
    layer_bounds: Vec<LayerBounds>,
    dirty: bool,
    needs_hq_refine: bool,
    last_render_ms: f32,

    selected_layer: SelectedLayerKind,
    inspector_tab: InspectorTab,
    renaming_layer: Option<LayerRef>,
    layer_rename_buf: String,
    layer_drag_src: Option<LayerRef>,
    layer_props_modal: Option<LayerPropsModal>,
    overlay_thumbs: HashMap<String, egui::TextureHandle>,
    font_search: String,
    gradient_cat_filter: Option<GradientCategory>,
    style_cat_filter: Option<StyleCategory>,
    sync_all_text_style: bool,
    grad_rng_seed: u64,

    canvas_tool: CanvasTool,
    brush_radius: f32,
    brush_softness: f32,
    compare_original: bool,
    split_compare: bool,
    split_compare_pos: f32,
    dragging_split_curtain: bool,
    show_guides: bool,
    high_res_preview: bool,
    show_rulers: bool,
    show_history_panel: bool,
    show_shortcuts_modal: bool,
    show_new_style_modal: bool,
    style_modal_keep_bg: bool,
    style_preview_thumbs: HashMap<ThumbnailStyle, egui::TextureHandle>,
    yt_preview: YtPreviewState,
    jpeg_quality: u8,

    // Built-in Project System / Startup Thumbnail Grid
    screen: AppScreen,
    has_active_session: bool,
    projects_loaded_once: bool,
    current_project_id: Option<String>,
    current_project_name: String,
    project_search: String,
    saved_projects: Vec<ProjectSummary>,
    project_thumbs: HashMap<String, egui::TextureHandle>,
    renaming_project_id: Option<String>,
    rename_buf: String,
    last_preview_img: Option<RgbaImage>,

    // Paint.NET Canvas Zoom & Pan
    zoom_fit: bool,
    zoom_level: f32,
    canvas_pan: egui::Vec2,
    cursor_canvas_px: Option<(i32, i32)>,

    drag_state: Option<DragState>,
    snap_guide_x: Option<SnapLine>,
    snap_guide_y: Option<SnapLine>,
    prev_win_ctrl_v: bool,

    status_msg: String,
    status_is_error: bool,

    // GitHub Auto-Updater state
    update_rx: Option<mpsc::Receiver<UpdateEvent>>,
    available_update: Option<ReleaseUpdate>,
    show_update_modal: bool,
    update_checking: bool,
    update_downloading: bool,
    update_progress: (u64, u64),
    update_error: Option<String>,
    startup_update_checked: bool,
}

impl ThumbnailApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_bg: Option<PathBuf>) -> Self {
        configure_paintnet_dark_theme(&cc.egui_ctx);
        let fonts = FontLibrary::scan_system();
        let default_font = fonts.default_font_name.clone();
        let project = ThumbnailProject::new_default(default_font);
        let committed_project = project.clone();

        let start_in_editor = initial_bg.is_some();
        let mut app = Self {
            project,
            fonts,
            engine: RenderEngine::new(),
            source_bg: None,
            source_bg_path: None,
            last_export_path: None,
            bg_version: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            committed_project,
            last_edit_time: None,
            pending_history_label: "Edit".to_string(),
            preview_tex: None,
            orig_tex: None,
            layer_bounds: Vec::new(),
            dirty: true,
            needs_hq_refine: false,
            last_render_ms: 0.0,
            selected_layer: SelectedLayerKind::Text(1),
            inspector_tab: InspectorTab::Layer,
            renaming_layer: None,
            layer_rename_buf: String::new(),
            layer_drag_src: None,
            layer_props_modal: None,
            overlay_thumbs: HashMap::new(),
            font_search: String::new(),
            gradient_cat_filter: None,
            style_cat_filter: None,
            sync_all_text_style: true,
            grad_rng_seed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64 | 1)
                .unwrap_or(0x9E37_79B9_7F4A_7C15),
            canvas_tool: CanvasTool::MoveLayers,
            brush_radius: 0.09,
            brush_softness: 0.55,
            compare_original: false,
            split_compare: false,
            split_compare_pos: 0.5,
            dragging_split_curtain: false,
            show_guides: false,
            high_res_preview: false,
            show_rulers: true,
            show_history_panel: true,
            show_shortcuts_modal: false,
            show_new_style_modal: false,
            style_modal_keep_bg: false,
            style_preview_thumbs: HashMap::new(),
            yt_preview: YtPreviewState::default(),
            jpeg_quality: 94,
            screen: if start_in_editor {
                AppScreen::Editor
            } else {
                AppScreen::HomeGrid
            },
            has_active_session: start_in_editor,
            projects_loaded_once: false,
            current_project_id: None,
            current_project_name: "Untitled Thumbnail".to_string(),
            project_search: String::new(),
            saved_projects: Vec::new(),
            project_thumbs: HashMap::new(),
            renaming_project_id: None,
            rename_buf: String::new(),
            last_preview_img: None,
            zoom_fit: true,
            zoom_level: 1.0,
            canvas_pan: egui::Vec2::ZERO,
            cursor_canvas_px: None,
            drag_state: None,
            snap_guide_x: None,
            snap_guide_y: None,
            prev_win_ctrl_v: false,
            status_msg: "Ready - Drop a screenshot, Ctrl+O to open, or Ctrl+V to paste".to_string(),
            status_is_error: false,
            update_rx: None,
            available_update: None,
            show_update_modal: false,
            update_checking: false,
            update_downloading: false,
            update_progress: (0, 0),
            update_error: None,
            startup_update_checked: false,
        };

        if let Some(path) = initial_bg {
            app.load_background_path(&path);
        }
        app
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_msg = msg.into();
        self.status_is_error = is_error;
    }

    fn mark_edit(&mut self, label: &str) {
        self.pending_history_label = label.to_string();
        self.dirty = true;
    }

    fn commit_history_now(&mut self, label: Option<&str>) {
        if self.project != self.committed_project {
            let entry_label = label
                .map(|s| s.to_string())
                .unwrap_or_else(|| self.pending_history_label.clone());
            self.undo_stack.push(HistoryEntry {
                label: entry_label,
                project: self.committed_project.clone(),
            });
            if self.undo_stack.len() > 100 {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
            self.committed_project = self.project.clone();
            self.last_edit_time = None;
        }
    }

    fn maybe_commit_history(&mut self, ctx: &egui::Context) {
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        if self.project != self.committed_project {
            if pointer_down {
                self.last_edit_time = Some(Instant::now());
            } else {
                let typing = ctx.wants_keyboard_input();
                let should_commit = if typing {
                    self.last_edit_time
                        .map_or(false, |t| t.elapsed().as_secs_f32() >= 0.45)
                } else {
                    true
                };
                if should_commit {
                    self.commit_history_now(None);
                } else if self.last_edit_time.is_none() {
                    self.last_edit_time = Some(Instant::now());
                }
            }
        }
    }

    fn undo(&mut self) {
        if self.project != self.committed_project {
            self.redo_stack.push(HistoryEntry {
                label: self.pending_history_label.clone(),
                project: self.project.clone(),
            });
            self.project = self.committed_project.clone();
            self.last_edit_time = None;
            self.dirty = true;
            self.set_status("Undo (Ctrl+Z)", false);
            return;
        }
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(HistoryEntry {
                label: prev.label.clone(),
                project: self.project.clone(),
            });
            self.project = prev.project.clone();
            self.committed_project = prev.project;
            self.project.sync_layer_order();
            self.ensure_valid_selection();
            self.last_edit_time = None;
            self.dirty = true;
            self.set_status(format!("Undo: {}", prev.label), false);
        } else {
            self.set_status("Nothing to undo", false);
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(HistoryEntry {
                label: next.label.clone(),
                project: self.committed_project.clone(),
            });
            self.project = next.project.clone();
            self.committed_project = next.project;
            self.project.sync_layer_order();
            self.ensure_valid_selection();
            self.last_edit_time = None;
            self.dirty = true;
            self.set_status(format!("Redo: {}", next.label), false);
        } else {
            self.set_status("Nothing to redo", false);
        }
    }

    fn load_background_path(&mut self, path: &Path) {
        match load_background_image(path) {
            Ok(img) => {
                let (w, h) = img.dimensions();
                self.source_bg = Some(img);
                self.source_bg_path = Some(path.to_path_buf());
                self.bg_version += 1;
                self.orig_tex = None;
                self.engine.invalidate_bg_cache();
                self.dirty = true;
                self.set_status(
                    format!(
                        "Opened: {} ({w}×{h})",
                        path.file_name().and_then(|s| s.to_str()).unwrap_or("image")
                    ),
                    false,
                );
            }
            Err(e) => self.set_status(e, true),
        }
    }

    fn open_background_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter(
                "Images & Paint.NET",
                &["png", "jpg", "jpeg", "webp", "bmp", "pdn"],
            )
            .pick_file()
        {
            self.load_background_path(&p);
        }
    }

    fn open_overlay_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "pdn"])
            .pick_file()
        {
            self.add_overlay_path(&p);
        }
    }

    fn paste_background_from_clipboard(&mut self) {
        match read_image_from_system_clipboard() {
            Ok((rgba, source_desc)) => {
                let (w, h) = rgba.dimensions();
                self.source_bg = Some(rgba);
                self.source_bg_path = None;
                self.bg_version += 1;
                self.orig_tex = None;
                self.engine.invalidate_bg_cache();
                self.dirty = true;
                self.set_status(format!("Pasted {source_desc} ({w}×{h})"), false);
            }
            Err(e) => self.set_status(e, true),
        }
    }

    fn add_overlay_path(&mut self, path: &Path) {
        let path_str = path.to_string_lossy().to_string();
        match self.engine.preload_overlay(&path_str) {
            Ok(()) => {
                self.commit_history_now(None);
                let id = self.project.alloc_id();
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Overlay")
                    .to_string();
                let ov = OverlayLayer::new(id, name.clone(), path_str);
                let after = self.selected_layer_ref();
                self.project.overlays.push(ov);
                self.project.insert_layer_above(LayerRef::Overlay(id), after);
                self.selected_layer = SelectedLayerKind::Overlay(id);
                self.commit_history_now(Some(&format!("Add Overlay ({name})")));
                self.dirty = true;
                self.set_status("Added overlay layer — drag on canvas to move", false);
            }
            Err(e) => self.set_status(e, true),
        }
    }

    fn reset_to_default_style(&mut self) {
        self.commit_history_now(None);
        let font = self.fonts.default_font_name.clone();
        let t0 = self
            .project
            .texts
            .first()
            .map(|t| t.text.clone())
            .unwrap_or_default();
        let t1 = self
            .project
            .texts
            .get(1)
            .map(|t| t.text.clone())
            .unwrap_or_default();
        let t1_vis = self.project.texts.get(1).map(|t| t.visible).unwrap_or(false);
        self.project = ThumbnailProject::new_default(font);
        if !t0.is_empty() {
            self.project.texts[0].text = t0;
        }
        self.project.texts[1].text = t1;
        self.project.texts[1].visible = t1_vis;
        self.project.texts[0].y = if t1_vis { 0.47 } else { 0.50 };
        self.project.sync_layer_order();
        self.selected_layer = SelectedLayerKind::Text(1);
        self.commit_history_now(Some("Reset Style"));
        self.dirty = true;
        self.set_status("Reset to default Paint.NET thumbnail style (Ctrl+R)", false);
    }

    fn target_export_dims(&self) -> (u32, u32) {
        let (sw, sh) = self
            .source_bg
            .as_ref()
            .map(|i| i.dimensions())
            .unwrap_or((1920, 1080));
        self.project.resolution.dimensions(sw, sh)
    }

    fn preview_dims(&self) -> (u32, u32) {
        let (tw, th) = self.target_export_dims();
        let max_h = if self.high_res_preview { 720.0 } else { 540.0 };
        let scale = (max_h / th as f32).min(1.0);
        let pw = ((tw as f32 * scale).round() as u32).max(160);
        let ph = ((th as f32 * scale).round() as u32).max(90);
        (pw, ph)
    }

    fn interactive_preview_dims(&self) -> (u32, u32) {
        let (tw, th) = self.target_export_dims();
        let max_h = 300.0_f32;
        let scale = (max_h / th as f32).min(1.0);
        let pw = ((tw as f32 * scale).round() as u32).max(160);
        let ph = ((th as f32 * scale).round() as u32).max(90);
        (pw, ph)
    }

    fn selected_layer_ref(&self) -> Option<LayerRef> {
        match self.selected_layer {
            SelectedLayerKind::Text(id) => Some(LayerRef::Text(id)),
            SelectedLayerKind::Overlay(id) => Some(LayerRef::Overlay(id)),
            SelectedLayerKind::Sticker(id) => Some(LayerRef::Sticker(id)),
            SelectedLayerKind::BorderFrame => Some(LayerRef::BorderFrame),
            SelectedLayerKind::Background => None,
        }
    }

    fn select_layer_ref(&mut self, lref: LayerRef) {
        self.selected_layer = match lref {
            LayerRef::Text(id) => SelectedLayerKind::Text(id),
            LayerRef::Overlay(id) => SelectedLayerKind::Overlay(id),
            LayerRef::Sticker(id) => SelectedLayerKind::Sticker(id),
            LayerRef::BorderFrame => SelectedLayerKind::BorderFrame,
        };
    }

    fn is_layer_locked(&self, kind: BoundKind, id: u64) -> bool {
        match kind {
            BoundKind::Text => self
                .project
                .texts
                .iter()
                .find(|t| t.id == id)
                .map_or(false, |t| t.locked),
            BoundKind::Overlay => self
                .project
                .overlays
                .iter()
                .find(|o| o.id == id)
                .map_or(false, |o| o.locked),
            BoundKind::Sticker => self
                .project
                .stickers
                .iter()
                .find(|s| s.id == id)
                .map_or(false, |s| s.locked),
        }
    }

    fn is_selected_layer_locked(&self) -> bool {
        match self.selected_layer {
            SelectedLayerKind::Text(id) => self.is_layer_locked(BoundKind::Text, id),
            SelectedLayerKind::Overlay(id) => self.is_layer_locked(BoundKind::Overlay, id),
            SelectedLayerKind::Sticker(id) => self.is_layer_locked(BoundKind::Sticker, id),
            SelectedLayerKind::BorderFrame | SelectedLayerKind::Background => false,
        }
    }

    fn active_text_index(&self) -> Option<usize> {
        if let SelectedLayerKind::Text(id) = self.selected_layer {
            if let Some(pos) = self.project.texts.iter().position(|t| t.id == id) {
                return Some(pos);
            }
        }
        if !self.project.texts.is_empty() {
            Some(0)
        } else {
            None
        }
    }

    fn ensure_valid_selection(&mut self) {
        let valid = match self.selected_layer {
            SelectedLayerKind::Text(id) => self.project.texts.iter().any(|t| t.id == id),
            SelectedLayerKind::Overlay(id) => self.project.overlays.iter().any(|o| o.id == id),
            SelectedLayerKind::Sticker(id) => self.project.stickers.iter().any(|s| s.id == id),
            SelectedLayerKind::BorderFrame | SelectedLayerKind::Background => true,
        };
        if !valid {
            if let Some(t) = self.project.texts.first() {
                self.selected_layer = SelectedLayerKind::Text(t.id);
            } else if let Some(o) = self.project.overlays.first() {
                self.selected_layer = SelectedLayerKind::Overlay(o.id);
            } else if let Some(s) = self.project.stickers.first() {
                self.selected_layer = SelectedLayerKind::Sticker(s.id);
            } else {
                self.selected_layer = SelectedLayerKind::BorderFrame;
            }
        }
    }

    fn add_sticker_and_select(&mut self, kind: StickerKind, switch_to_layer_tab: bool) {
        self.commit_history_now(None);
        let after = self.selected_layer_ref();
        let new_id = self.project.add_sticker_layer(kind, after);
        self.selected_layer = SelectedLayerKind::Sticker(new_id);
        if switch_to_layer_tab {
            self.inspector_tab = InspectorTab::Layer;
        }
        self.commit_history_now(Some(&format!("Add {}", kind.label())));
        self.dirty = true;
        self.set_status(
            format!(
                "Added {} — drag corners to resize, top knob to rotate",
                kind.label()
            ),
            false,
        );
    }

    fn export_youtube_jpg(&mut self) {
        let default_name = self
            .project
            .texts
            .first()
            .map(|t| {
                let clean: String = t
                    .text
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '_' || *c == '-')
                    .collect();
                let clean = clean.trim().replace(' ', "_");
                if clean.is_empty() {
                    "thumbnail_yt".to_string()
                } else {
                    format!("{clean}_yt")
                }
            })
            .unwrap_or_else(|| "thumbnail_yt".to_string());

        if let Some(path) = rfd::FileDialog::new()
            .add_filter("YouTube JPEG (<2MB)", &["jpg", "jpeg"])
            .set_file_name(format!("{default_name}.jpg"))
            .save_file()
        {
            let t0 = Instant::now();
            let img = self.render_full_res();
            let (w, h) = img.dimensions();
            match yt_preview::export_youtube_under_2mb(&img, &path) {
                Ok(res) => {
                    let kb = res.bytes as f64 / 1024.0;
                    self.set_status(
                        format!(
                            "YouTube <2MB JPG saved: {w}×{h} Q{} ({kb:.0} KB, {:.0} ms) -> {}",
                            res.quality,
                            t0.elapsed().as_secs_f32() * 1000.0,
                            path.display()
                        ),
                        false,
                    );
                }
                Err(e) => self.set_status(format!("YT Export failed: {e}"), true),
            }
        }
    }

    fn open_layer_properties(&mut self) {
        self.commit_history_now(None);
        self.layer_props_modal = Some(LayerPropsModal {
            target: self.selected_layer,
            snapshot: self.project.clone(),
        });
    }

    fn center_text_layers(&mut self) {
        if self.project.texts.is_empty() {
            return;
        }
        if self.project.texts.len() == 2 && self.project.texts[1].visible {
            self.project.texts[0].x = 0.5;
            self.project.texts[0].y = 0.47;
            self.project.texts[1].x = 0.5;
            self.project.texts[1].y = 0.65;
        } else if let Some(idx) = self.active_text_index() {
            self.project.texts[idx].x = 0.5;
            self.project.texts[idx].y = 0.50;
        }
    }

    fn render_full_res(&mut self) -> RgbaImage {
        let (w, h) = self.target_export_dims();
        let (img, _) = self.engine.render_ex(
            &self.project,
            self.source_bg.as_ref(),
            self.bg_version,
            &mut self.fonts,
            w,
            h,
            false,
            false,
        );
        img
    }

    fn export_image(&mut self, as_jpeg: bool, force_dialog: bool) {
        let path_opt = if !force_dialog && !as_jpeg {
            self.last_export_path.clone()
        } else {
            None
        };

        let target_path = match path_opt {
            Some(p) => Some(p),
            None => {
                let default_name = self
                    .project
                    .texts
                    .first()
                    .map(|t| {
                        let clean: String = t
                            .text
                            .chars()
                            .filter(|c| {
                                c.is_alphanumeric() || *c == ' ' || *c == '_' || *c == '-'
                            })
                            .collect();
                        let clean = clean.trim().replace(' ', "_");
                        if clean.is_empty() {
                            "thumbnail".to_string()
                        } else {
                            clean
                        }
                    })
                    .unwrap_or_else(|| "thumbnail".to_string());

                let (ext, filter_name) = if as_jpeg {
                    ("jpg", "JPEG Image")
                } else {
                    ("png", "PNG Image")
                };

                rfd::FileDialog::new()
                    .add_filter(filter_name, &[ext])
                    .set_file_name(format!("{default_name}.{ext}"))
                    .save_file()
            }
        };

        if let Some(path) = target_path {
            let t0 = Instant::now();
            let img = self.render_full_res();
            let (w, h) = img.dimensions();
            let is_jpg = as_jpeg
                || path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| matches!(s.to_ascii_lowercase().as_str(), "jpg" | "jpeg"))
                    .unwrap_or(false);

            let res = if is_jpg {
                let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
                let mut file = match std::fs::File::create(&path) {
                    Ok(f) => f,
                    Err(e) => {
                        self.set_status(format!("Export failed: {e}"), true);
                        return;
                    }
                };
                let mut enc =
                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, self.jpeg_quality);
                enc.encode_image(&rgb).map_err(|e| e.to_string())
            } else {
                img.save(&path).map_err(|e| e.to_string())
            };

            match res {
                Ok(()) => {
                    if !is_jpg {
                        self.last_export_path = Some(path.clone());
                    }
                    self.set_status(
                        format!(
                            "Saved {w}×{h} {} ({:.0} ms) → {}",
                            if is_jpg { "JPG" } else { "PNG" },
                            t0.elapsed().as_secs_f32() * 1000.0,
                            path.display()
                        ),
                        false,
                    );
                }
                Err(e) => self.set_status(format!("Export failed: {e}"), true),
            }
        }
    }

    fn copy_full_res_to_clipboard(&mut self) {
        let t0 = Instant::now();
        let img = self.render_full_res();
        let (w, h) = img.dimensions();
        let data = arboard::ImageData {
            width: w as usize,
            height: h as usize,
            bytes: std::borrow::Cow::Owned(img.into_raw()),
        };
        match arboard::Clipboard::new().and_then(|mut cb| cb.set_image(data)) {
            Ok(()) => self.set_status(
                format!(
                    "Copied {w}×{h} thumbnail to clipboard ({:.0} ms)",
                    t0.elapsed().as_secs_f32() * 1000.0
                ),
                false,
            ),
            Err(e) => self.set_status(format!("Clipboard copy failed: {e}"), true),
        }
    }

    fn save_preset_json(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Thumbnail Preset JSON", &["json"])
            .set_file_name("my_thumb_preset.json")
            .save_file()
        {
            match serde_json::to_string_pretty(&self.project)
                .map_err(|e| e.to_string())
                .and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()))
            {
                Ok(()) => self.set_status(format!("Saved preset → {}", path.display()), false),
                Err(e) => self.set_status(format!("Save preset failed: {e}"), true),
            }
        }
    }

    fn load_preset_json(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Thumbnail Preset JSON", &["json"])
            .pick_file()
        {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|s| serde_json::from_str::<ThumbnailProject>(&s).map_err(|e| e.to_string()))
            {
                Ok(proj) => {
                    self.commit_history_now(None);
                    self.project = proj;
                    self.commit_history_now(Some("Load Preset"));
                    self.engine.invalidate_bg_cache();
                    self.dirty = true;
                    self.set_status(format!("Loaded preset: {}", path.display()), false);
                }
                Err(e) => self.set_status(format!("Load preset failed: {e}"), true),
            }
        }
    }

    fn update_preview_if_dirty(&mut self, ctx: &egui::Context) {
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        if !self.dirty && !(self.needs_hq_refine && !pointer_down) && self.preview_tex.is_some() {
            return;
        }

        let is_fast_layer_drag = matches!(
            self.drag_state,
            Some(DragState {
                target: DragTarget::Text(_) | DragTarget::Overlay(_) | DragTarget::Sticker(_),
                ..
            })
        );
        let interactive = pointer_down && self.dirty && !is_fast_layer_drag;
        let t0 = Instant::now();
        let (pw, ph) = if interactive {
            self.interactive_preview_dims()
        } else {
            self.preview_dims()
        };
        let (img, bounds) = self.engine.render_ex(
            &self.project,
            self.source_bg.as_ref(),
            self.bg_version,
            &mut self.fonts,
            pw,
            ph,
            true,
            interactive,
        );
        self.last_render_ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.layer_bounds = bounds;

        if interactive {
            self.needs_hq_refine = true;
            self.dirty = false;
        } else {
            self.needs_hq_refine = false;
            self.dirty = false;
            self.last_preview_img = Some(img.clone());
        }

        let color_img = egui::ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        );
        if let Some(tex) = &mut self.preview_tex {
            tex.set(color_img, egui::TextureOptions::LINEAR);
        } else {
            self.preview_tex = Some(ctx.load_texture(
                "thumb_preview",
                color_img,
                egui::TextureOptions::LINEAR,
            ));
        }

        if !interactive {
            let need_orig = match &self.orig_tex {
                None => true,
                Some(t) => t.size() != [pw as usize, ph as usize],
            };
            if need_orig {
                if let Some(ref bg) = self.source_bg {
                    let small =
                        image::imageops::resize(bg, pw, ph, image::imageops::FilterType::Triangle);
                    let orig_ci = egui::ColorImage::from_rgba_unmultiplied(
                        [small.width() as usize, small.height() as usize],
                        small.as_raw(),
                    );
                    if let Some(tex) = &mut self.orig_tex {
                        tex.set(orig_ci, egui::TextureOptions::LINEAR);
                    } else {
                        self.orig_tex = Some(ctx.load_texture(
                            "orig_preview",
                            orig_ci,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                } else {
                    self.orig_tex = None;
                }
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        let shift_held = ctx.input(|i| i.modifiers.shift);
        for path in dropped {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            if ext.as_deref() == Some("json") {
                if let Ok(s) = std::fs::read_to_string(&path) {
                    if let Ok(proj) = serde_json::from_str::<ThumbnailProject>(&s) {
                        self.commit_history_now(None);
                        self.project = proj;
                        self.commit_history_now(Some("Drop Preset"));
                        self.dirty = true;
                        self.set_status("Loaded dropped preset JSON", false);
                        continue;
                    }
                }
            }
            if shift_held {
                self.add_overlay_path(&path);
            } else {
                self.load_background_path(&path);
            }
        }
    }

    fn refresh_projects_list(&mut self, ctx: &egui::Context) {
        self.saved_projects = projects::list_projects();
        // Drop cached textures for deleted projects
        let valid_ids: std::collections::HashSet<&str> = self
            .saved_projects
            .iter()
            .map(|p| p.meta.id.as_str())
            .collect();
        self.project_thumbs
            .retain(|k, _| valid_ids.contains(k.as_str()));

        // Load thumbnail textures for any newly added/updated project
        for p in &self.saved_projects {
            if !self.project_thumbs.contains_key(&p.meta.id) && p.thumb_path.is_file() {
                if let Ok(img) = image::open(&p.thumb_path) {
                    let rgba = img.to_rgba8();
                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as usize, rgba.height() as usize],
                        rgba.as_raw(),
                    );
                    let tex = ctx.load_texture(
                        format!("proj_thumb_{}", p.meta.id),
                        ci,
                        egui::TextureOptions::LINEAR,
                    );
                    self.project_thumbs.insert(p.meta.id.clone(), tex);
                }
            }
        }
    }

    fn open_projects_gallery(&mut self, ctx: &egui::Context) {
        self.refresh_projects_list(ctx);
        self.screen = AppScreen::HomeGrid;
    }

    fn save_current_project(&mut self, ctx: &egui::Context, save_as_new: bool) {
        // Default project name to the Title text if untitled
        let title_fallback = self
            .project
            .texts
            .first()
            .map(|t| t.text.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Untitled Thumbnail".to_string());

        let name = if self.current_project_id.is_none() || self.current_project_name.trim().is_empty() {
            title_fallback
        } else {
            self.current_project_name.clone()
        };

        let preview = match &self.last_preview_img {
            Some(img) if !self.dirty && !self.needs_hq_refine => img.clone(),
            _ => {
                let (pw, ph) = self.preview_dims();
                let (img, _) = self.engine.render_ex(
                    &self.project,
                    self.source_bg.as_ref(),
                    self.bg_version,
                    &mut self.fonts,
                    pw,
                    ph,
                    true,
                    false,
                );
                img
            }
        };

        let existing_id = if save_as_new {
            None
        } else {
            self.current_project_id.as_deref()
        };

        match projects::save_project(
            existing_id,
            &name,
            &self.project,
            self.source_bg.as_ref(),
            &preview,
        ) {
            Ok(meta) => {
                // Force reload this project's thumbnail preview texture
                self.project_thumbs.remove(&meta.id);
                self.current_project_id = Some(meta.id);
                self.current_project_name = meta.name.clone();
                self.refresh_projects_list(ctx);
                self.set_status(format!("Saved project \"{}\"", meta.name), false);
            }
            Err(e) => self.set_status(e, true),
        }
    }

    fn open_new_style_modal(&mut self, keep_bg: bool) {
        self.style_modal_keep_bg = keep_bg;
        self.show_new_style_modal = true;
    }

    fn new_project_with_style(&mut self, style: ThumbnailStyle, keep_bg: bool) {
        self.commit_history_now(None);
        let def_font = self.fonts.default_font_name.clone();
        let chunky_font = self.fonts.preferred_chunky_3d_font();
        let mc_font = self.fonts.preferred_minecraft_font();
        self.project = style.build_project(def_font, chunky_font, mc_font);
        self.project.sync_layer_order();
        self.sync_all_text_style = style.default_sync_all_text();
        self.selected_layer = self
            .project
            .texts
            .first()
            .map(|t| SelectedLayerKind::Text(t.id))
            .unwrap_or(SelectedLayerKind::BorderFrame);
        self.renaming_layer = None;
        self.show_new_style_modal = false;

        if keep_bg {
            self.commit_history_now(Some(&format!("Style: {}", style.title())));
            self.engine.invalidate_bg_cache();
            self.needs_hq_refine = false;
            self.dirty = true;
            self.set_status(format!("Switched style to {}", style.title()), false);
        } else {
            self.committed_project = self.project.clone();
            self.undo_stack.clear();
            self.redo_stack.clear();
            self.source_bg = None;
            self.source_bg_path = None;
            self.last_export_path = None;
            self.orig_tex = None;
            self.bg_version += 1;
            self.engine.invalidate_bg_cache();
            self.current_project_id = None;
            self.current_project_name = "Untitled Thumbnail".to_string();
            self.screen = AppScreen::Editor;
            self.has_active_session = true;
            self.needs_hq_refine = false;
            self.dirty = true;
            self.set_status(
                format!("New {} project — Drop or Ctrl+V a screenshot", style.title()),
                false,
            );
        }
    }

    fn new_blank_project(&mut self) {
        self.new_project_with_style(ThumbnailStyle::PaintNetClassic, false);
    }

    fn load_saved_project(&mut self, dir: &Path) {
        match projects::load_project(dir) {
            Ok((meta, proj, bg)) => {
                self.project = proj;
                self.project.sync_layer_order();
                self.ensure_valid_selection();
                self.renaming_layer = None;
                self.committed_project = self.project.clone();
                self.undo_stack.clear();
                self.redo_stack.clear();
                self.source_bg = bg;
                self.source_bg_path = None;
                self.last_export_path = None;
                self.orig_tex = None;
                self.bg_version += 1;
                self.engine.invalidate_bg_cache();
                self.current_project_id = Some(meta.id);
                self.current_project_name = meta.name.clone();
                self.screen = AppScreen::Editor;
                self.has_active_session = true;
                self.needs_hq_refine = false;
                self.dirty = true;
                self.set_status(format!("Opened project \"{}\"", meta.name), false);
            }
            Err(e) => self.set_status(e, true),
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let want_kb = ctx.wants_keyboard_input();

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.canvas_tool = CanvasTool::MoveLayers;
            self.show_shortcuts_modal = false;
            self.show_new_style_modal = false;
            self.yt_preview.open = false;
            self.renaming_project_id = None;
            self.renaming_layer = None;
            if let Some(modal) = self.layer_props_modal.take() {
                self.project = modal.snapshot;
                self.dirty = true;
            }
        }

        if !want_kb && ctx.input(|i| i.key_pressed(egui::Key::F4)) {
            self.open_layer_properties();
            return;
        }

        let (ctrl, shift) =
            ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift));

        // Always-active Ctrl commands (even when a TextEdit is focused)
        if ctrl {
            if ctx.input(|i| i.key_pressed(egui::Key::N)) {
                if shift {
                    let font = self.fonts.default_font_name.clone();
                    let after = self.selected_layer_ref();
                    let new_id = self.project.add_text_layer(font, after);
                    self.selected_layer = SelectedLayerKind::Text(new_id);
                    self.commit_history_now(Some("Add Text Layer"));
                    self.dirty = true;
                    self.set_status("Added new Text layer (Ctrl+Shift+N)", false);
                } else {
                    self.open_new_style_modal(false);
                }
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::P)) {
                if shift {
                    self.save_preset_json();
                } else {
                    self.open_projects_gallery(ctx);
                }
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::S)) {
                self.export_image(false, shift);
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::E)) {
                self.export_image(true, true);
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::O)) {
                if shift {
                    self.open_overlay_dialog();
                } else {
                    self.open_background_dialog();
                }
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::L)) {
                self.load_preset_json();
                return;
            }
            // Paint.NET Zoom shortcuts: Ctrl+0 (Fit), Ctrl++ / Ctrl+= (Zoom In), Ctrl+- (Zoom Out)
            if ctx.input(|i| i.key_pressed(egui::Key::Num0)) {
                self.zoom_fit = true;
                self.canvas_pan = egui::Vec2::ZERO;
                self.set_status("Zoom: Fit to Window (Ctrl+0)", false);
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
                self.zoom_fit = false;
                self.zoom_level = (self.zoom_level * 1.25).clamp(0.25, 3.0);
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Minus)) {
                self.zoom_fit = false;
                self.zoom_level = (self.zoom_level / 1.25).clamp(0.25, 3.0);
                return;
            }
        }

        // Detect egui::Event::Copy and egui::Event::Paste (egui-winit consumes Ctrl+C / Ctrl+V
        // before emitting Key events, AND silently drops Ctrl+V when clipboard has an image!)
        let mut saw_copy_event = false;
        let mut pasted_text_path: Option<PathBuf> = None;
        ctx.input(|i| {
            for ev in &i.events {
                match ev {
                    egui::Event::Copy => saw_copy_event = true,
                    egui::Event::Paste(txt) => {
                        let cleaned = txt.trim().trim_matches('"');
                        let p = PathBuf::from(cleaned);
                        if is_supported_image_path(&p) && p.is_file() {
                            pasted_text_path = Some(p);
                        }
                    }
                    _ => {}
                }
            }
        });

        // On Windows, catch Ctrl+V & Win+V Clipboard History even when egui-winit swallows it
        // because the clipboard contains a bitmap/PNG/file instead of plain text!
        let win_ctrl_v_edge = poll_windows_ctrl_v(ctx, &mut self.prev_win_ctrl_v);
        if win_ctrl_v_edge {
            if !want_kb || clipboard_has_image_or_file() {
                self.paste_background_from_clipboard();
                return;
            }
        }

        if let Some(path) = pasted_text_path {
            if !want_kb {
                self.load_background_path(&path);
                return;
            }
        }

        if want_kb {
            return;
        }

        if saw_copy_event {
            self.copy_full_res_to_clipboard();
            return;
        }

        // Single-key Paint.NET tool hotkeys & Pro Studio toggles (when not typing in a text box!)
        if !ctrl && !shift {
            if ctx.input(|i| i.key_pressed(egui::Key::M)) {
                self.canvas_tool = CanvasTool::MoveLayers;
            } else if ctx.input(|i| i.key_pressed(egui::Key::T)) {
                self.canvas_tool = CanvasTool::TextTool;
            } else if ctx.input(|i| i.key_pressed(egui::Key::B)) {
                self.canvas_tool = CanvasTool::PaintSharpMask;
            } else if ctx.input(|i| i.key_pressed(egui::Key::Z)) {
                self.canvas_tool = CanvasTool::PickBlurCenter;
            } else if ctx.input(|i| i.key_pressed(egui::Key::Y)) {
                self.yt_preview.open = !self.yt_preview.open;
                return;
            } else if ctx.input(|i| i.key_pressed(egui::Key::G)) {
                self.show_guides = !self.show_guides;
                self.set_status(
                    if self.show_guides {
                        "Composition Guides & YT Safe Zone: ON (G)"
                    } else {
                        "Composition Guides: OFF (G)"
                    },
                    false,
                );
                return;
            }
        }

        // Keyboard Precision: Arrow nudge & Delete/Backspace for selected unlocked layer
        if !ctrl {
            let step = if shift { 0.015 } else { 0.002 };
            let mut dx = 0.0_f32;
            let mut dy = 0.0_f32;
            ctx.input(|i| {
                if i.key_pressed(egui::Key::ArrowLeft) {
                    dx -= step;
                }
                if i.key_pressed(egui::Key::ArrowRight) {
                    dx += step;
                }
                if i.key_pressed(egui::Key::ArrowUp) {
                    dy -= step;
                }
                if i.key_pressed(egui::Key::ArrowDown) {
                    dy += step;
                }
            });
            if dx != 0.0 || dy != 0.0 {
                if self.is_selected_layer_locked() {
                    self.set_status("Layer is locked — unlock it to move", false);
                } else {
                    match self.selected_layer {
                        SelectedLayerKind::Text(id) => {
                            if let Some(t) = self.project.texts.iter_mut().find(|x| x.id == id) {
                                t.x = (t.x + dx).clamp(0.0, 1.0);
                                t.y = (t.y + dy).clamp(0.0, 1.0);
                                self.mark_edit("Nudge Text");
                            }
                        }
                        SelectedLayerKind::Overlay(id) => {
                            if let Some(o) = self.project.overlays.iter_mut().find(|x| x.id == id) {
                                o.x = (o.x + dx).clamp(0.0, 1.0);
                                o.y = (o.y + dy).clamp(0.0, 1.0);
                                self.mark_edit("Nudge Overlay");
                            }
                        }
                        SelectedLayerKind::Sticker(id) => {
                            if let Some(s) = self.project.stickers.iter_mut().find(|x| x.id == id) {
                                s.x = (s.x + dx).clamp(0.0, 1.0);
                                s.y = (s.y + dy).clamp(0.0, 1.0);
                                self.mark_edit("Nudge Sticker");
                            }
                        }
                        SelectedLayerKind::BorderFrame | SelectedLayerKind::Background => {}
                    }
                }
                return;
            }

            if ctx.input(|i| {
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)
            }) {
                if let Some(lref) = self.selected_layer_ref() {
                    if matches!(
                        lref,
                        LayerRef::Text(_) | LayerRef::Overlay(_) | LayerRef::Sticker(_)
                    ) {
                        if self.is_selected_layer_locked() {
                            self.set_status("Layer is locked — unlock it first to delete", false);
                        } else if self.project.delete_layer(lref) {
                            self.renaming_layer = None;
                            self.ensure_valid_selection();
                            self.commit_history_now(Some("Delete Layer"));
                            self.dirty = true;
                            self.set_status("Deleted layer (Del)", false);
                        }
                    }
                }
                return;
            }
        }

        if ctrl {
            // Undo / Redo: Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y
            if ctx.input(|i| i.key_pressed(egui::Key::Z)) {
                if shift {
                    self.redo();
                } else {
                    self.undo();
                }
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Y)) {
                self.redo();
                return;
            }

            // Clipboard: Ctrl+V (paste BG), Ctrl+C (copy rendered thumbnail)
            if ctx.input(|i| i.key_pressed(egui::Key::V)) {
                self.paste_background_from_clipboard();
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::C)) {
                self.copy_full_res_to_clipboard();
                return;
            }

            // Paint.NET-style quick toggles
            if ctx.input(|i| i.key_pressed(egui::Key::R)) {
                self.reset_to_default_style();
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::B)) {
                self.project.frame.enabled = !self.project.frame.enabled;
                self.commit_history_now(Some("Toggle Border"));
                self.dirty = true;
                self.set_status(
                    if self.project.frame.enabled {
                        "Border Frame: ON (Ctrl+B)"
                    } else {
                        "Border Frame: OFF (Ctrl+B)"
                    },
                    false,
                );
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::G)) {
                if let Some(tidx) = self.active_text_index() {
                    let next = !self.project.texts[tidx].glow_enabled;
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.glow_enabled = next;
                        }
                    } else if let Some(t) = self.project.texts.get_mut(tidx) {
                        t.glow_enabled = next;
                    }
                    self.commit_history_now(Some("Toggle Glow"));
                    self.dirty = true;
                    self.set_status(
                        if next {
                            "Text Glow: ON (Ctrl+G)"
                        } else {
                            "Text Glow: OFF (Ctrl+G)"
                        },
                        false,
                    );
                }
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::D)) {
                self.center_text_layers();
                self.commit_history_now(Some("Center Text"));
                self.dirty = true;
                self.set_status("Centered text (Ctrl+D)", false);
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::J)) {
                if let Some(lref) = self.selected_layer_ref() {
                    if let Some(new_ref) = self.project.duplicate_layer(lref) {
                        self.select_layer_ref(new_ref);
                        self.commit_history_now(Some("Duplicate Layer"));
                        self.dirty = true;
                        self.set_status("Duplicated layer (Ctrl+J)", false);
                    }
                }
                return;
            }

            // Ctrl+1..8 instant style presets
            let preset_keys = [
                (egui::Key::Num1, "pink_blue", "Pink -> Blue"),
                (egui::Key::Num2, "cyan_purple", "Cyan -> Purple"),
                (egui::Key::Num3, "pastel_pink", "Pastel Pink"),
                (egui::Key::Num4, "neon_tri", "Neon Tri-Glow"),
                (egui::Key::Num5, "diag_cyan_pink", "Diag Cyan -> Pink"),
                (egui::Key::Num6, "indigo_mint", "Indigo -> Mint"),
                (egui::Key::Num7, "purple_cyan", "Purple -> Cyan"),
                (egui::Key::Num8, "chrome_right", "Chrome + Right"),
            ];
            for (k, key, label) in preset_keys {
                if ctx.input(|i| i.key_pressed(k)) {
                    apply_style_preset(&mut self.project, key);
                    self.commit_history_now(Some(&format!("Preset: {label}")));
                    self.dirty = true;
                    self.set_status(format!("Preset: {label}"), false);
                    return;
                }
            }
        }
    }

    fn start_update_check(&mut self, ctx: &egui::Context, manual: bool) {
        if self.update_checking || self.update_downloading {
            return;
        }
        self.update_checking = true;
        self.update_error = None;
        if manual {
            self.set_status("Checking GitHub for updates...", false);
        }
        self.update_rx = Some(updater::spawn_check(ctx.clone(), manual));
    }

    fn poll_update_events(&mut self, ctx: &egui::Context) {
        if !self.startup_update_checked {
            self.startup_update_checked = true;
            self.start_update_check(ctx, false);
        }

        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = &self.update_rx {
            loop {
                match rx.try_recv() {
                    Ok(ev) => events.push(ev),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if disconnected {
            self.update_rx = None;
            self.update_checking = false;
        }

        for ev in events {
            match ev {
                UpdateEvent::CheckResult { manual, result } => {
                    self.update_checking = false;
                    self.update_rx = None;
                    match result {
                        Ok(Some(upd)) => {
                            let skipped = updater::read_skipped_version();
                            let is_skipped = !manual
                                && skipped.as_deref().map(|s| s == upd.tag).unwrap_or(false);
                            self.available_update = Some(upd.clone());
                            if !is_skipped {
                                self.show_update_modal = true;
                                self.update_error = None;
                            }
                            if manual {
                                self.set_status(format!("Update available: {}", upd.tag), false);
                            }
                        }
                        Ok(None) => {
                            if manual {
                                self.set_status(
                                    format!("Up to date (v{})", updater::CURRENT_VERSION),
                                    false,
                                );
                            }
                        }
                        Err(e) => {
                            if manual {
                                self.set_status(format!("Update check failed: {e}"), true);
                            }
                        }
                    }
                }
                UpdateEvent::DownloadProgress { downloaded, total } => {
                    self.update_progress = (downloaded, total);
                }
                UpdateEvent::InstallReady => {
                    self.update_downloading = false;
                    self.update_rx = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    std::process::exit(0);
                }
                UpdateEvent::InstallError(err) => {
                    self.update_downloading = false;
                    self.update_rx = None;
                    self.update_error = Some(err.clone());
                    self.set_status(format!("Update failed: {err}"), true);
                }
            }
        }
    }

    fn ui_update_modal(&mut self, ctx: &egui::Context) {
        if !self.show_update_modal {
            return;
        }
        let Some(upd) = self.available_update.clone() else {
            self.show_update_modal = false;
            return;
        };

        let mut open = true;
        let mut start_download = false;
        let mut skip_version = false;
        let mut close_later = false;

        egui::Window::new("Update Available")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fade_in(false)
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(egui::Color32::from_rgb(40, 40, 40))
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_rgb(104, 104, 104),
                    ))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 175),
                    }),
            )
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([420.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&upd.title)
                            .strong()
                            .size(14.0)
                            .color(egui::Color32::WHITE),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let size_str = if upd.asset_size > 0 {
                            format!("  ({})", updater::format_bytes(upd.asset_size))
                        } else {
                            String::new()
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "v{} -> v{}{size_str}",
                                updater::CURRENT_VERSION,
                                upd.version
                            ))
                            .size(11.5)
                            .color(egui::Color32::from_rgb(120, 190, 255)),
                        );
                    });
                });

                ui.add_space(6.0);

                if !upd.notes.is_empty() {
                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgb(30, 30, 30))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(56, 56, 60),
                        ))
                        .corner_radius(2.0)
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("update_notes_scroll")
                                .max_height(150.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(&upd.notes)
                                            .size(11.5)
                                            .color(egui::Color32::from_rgb(218, 222, 230)),
                                    );
                                });
                        });
                    ui.add_space(8.0);
                }

                if self.update_downloading {
                    let (dl, total) = self.update_progress;
                    let frac = if total > 0 {
                        (dl as f32 / total as f32).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let label = if total > 0 {
                        format!(
                            "Downloading {}  ({} / {}, {:.0}%)",
                            upd.asset_name,
                            updater::format_bytes(dl),
                            updater::format_bytes(total),
                            frac * 100.0
                        )
                    } else {
                        format!("Downloading {}...", upd.asset_name)
                    };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .text(label)
                            .animate(true)
                            .desired_width(ui.available_width()),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "The app will automatically replace itself and restart once complete.",
                        )
                        .size(11.0)
                        .weak(),
                    );
                } else {
                    if let Some(err) = &self.update_error {
                        ui.label(
                            egui::RichText::new(err)
                                .size(11.5)
                                .color(egui::Color32::from_rgb(255, 115, 115)),
                        );
                        ui.add_space(6.0);
                    }

                    ui.separator();
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button("Open Release Page")
                            .on_hover_text("Open this release on GitHub in your browser")
                            .clicked()
                        {
                            updater::open_url_in_browser(&upd.html_url);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let primary = egui::Button::new(
                                egui::RichText::new("Update & Restart")
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(45, 123, 214))
                            .min_size(egui::vec2(124.0, 24.0));
                            if ui.add(primary).clicked() {
                                start_download = true;
                            }
                            if ui.button("Later").clicked() {
                                close_later = true;
                            }
                            if ui.button("Skip").on_hover_text("Skip this version").clicked() {
                                skip_version = true;
                            }
                        });
                    });
                }
            });

        if start_download {
            self.update_downloading = true;
            self.update_error = None;
            self.update_progress = (0, upd.asset_size);
            self.update_rx = Some(updater::spawn_download_and_install(ctx.clone(), upd));
        } else if skip_version {
            updater::write_skipped_version(&upd.tag);
            self.show_update_modal = false;
        } else if close_later || (!open && !self.update_downloading) {
            self.show_update_modal = false;
        }
    }

    fn ensure_title_and_subtitle(&mut self) {
        if self.project.texts.is_empty() && self.project.overlays.is_empty() {
            let id = self.project.alloc_id();
            self.project
                .texts
                .push(TextLayer::default_title(id, self.fonts.default_font_name.clone()));
            self.project.sync_layer_order();
        }
    }

    fn ensure_style_preview_thumbs(&mut self, ctx: &egui::Context, visible_styles: &[ThumbnailStyle]) {
        let missing: Vec<ThumbnailStyle> = visible_styles
            .iter()
            .copied()
            .filter(|s| !self.style_preview_thumbs.contains_key(s))
            .collect();
        if missing.is_empty() {
            return;
        }
        let backdrop = make_style_preview_backdrop(320, 180);
        let mut preview_engine = RenderEngine::new();
        let def_font = self.fonts.default_font_name.clone();
        let chunky_font = self.fonts.preferred_chunky_3d_font();
        let mc_font = self.fonts.preferred_minecraft_font();

        // Render up to 3 missing previews per frame so opening the 12-style modal feels instantaneous!
        let batch = 3usize;
        for style in missing.iter().copied().take(batch) {
            let proj = style.build_project(
                def_font.clone(),
                chunky_font.clone(),
                mc_font.clone(),
            );
            let (img, _) = preview_engine.render_ex(
                &proj,
                Some(&backdrop),
                1,
                &mut self.fonts,
                320,
                180,
                false,
                false,
            );
            let ci = egui::ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            let tex = ctx.load_texture(
                format!("style_preview_{}", style.key()),
                ci,
                egui::TextureOptions::LINEAR,
            );
            self.style_preview_thumbs.insert(style, tex);
        }
        if missing.len() > batch {
            ctx.request_repaint();
        }
    }

    fn ui_new_style_modal(&mut self, ctx: &egui::Context) {
        if !self.show_new_style_modal {
            return;
        }

        let visible_styles: Vec<ThumbnailStyle> = ThumbnailStyle::ALL
            .iter()
            .copied()
            .filter(|s| match self.style_cat_filter {
                None => true,
                Some(cat) => s.category() == cat,
            })
            .collect();
        self.ensure_style_preview_thumbs(ctx, &visible_styles);

        let mut open = true;
        let mut cancel_clicked = false;
        let mut picked_style: Option<ThumbnailStyle> = None;
        let keep_bg = self.style_modal_keep_bg;
        let win_title = if keep_bg {
            "Switch Thumbnail Style (12 Templates)"
        } else {
            "New Thumbnail - Choose a Style (12 Templates)"
        };

        let screen = ctx.screen_rect().size();
        let win_w = (screen.x - 40.0).clamp(660.0, 920.0);
        let win_h = (screen.y - 40.0).clamp(460.0, 620.0);

        egui::Window::new(win_title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fade_in(false)
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(egui::Color32::from_rgb(34, 35, 40))
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_rgb(98, 104, 118),
                    ))
                    .corner_radius(7.0)
                    .inner_margin(egui::Margin::same(10))
                    .shadow(egui::Shadow {
                        offset: [0, 10],
                        blur: 28,
                        spread: 0,
                        color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 200),
                    }),
            )
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([win_w, win_h])
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(if keep_bg {
                        "Pick any template to apply directly over your current background:"
                    } else {
                        "Pick a starting thumbnail style — every layer, 3D effect, sticker, lighting & color is 100% editable:"
                    })
                    .size(11.8)
                    .color(egui::Color32::from_rgb(198, 204, 216)),
                );
                ui.add_space(6.0);

                // Category Filter Pills
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                    let all_label = format!("All ({})", ThumbnailStyle::ALL.len());
                    if icons::pill_tab(ui, Icon::Styles, &all_label, self.style_cat_filter.is_none())
                        .clicked()
                    {
                        self.style_cat_filter = None;
                    }
                    for &cat in StyleCategory::ALL {
                        let count = ThumbnailStyle::ALL
                            .iter()
                            .filter(|s| s.category() == cat)
                            .count();
                        let cat_icon = match cat {
                            StyleCategory::Smp3d => Icon::Cube3d,
                            StyleCategory::PaintNet => Icon::Guides,
                            StyleCategory::PvpNeon => Icon::StickerLightning,
                            StyleCategory::Clean => Icon::SunRays,
                            StyleCategory::Clickbait => Icon::StickerCurvedArrow,
                        };
                        let label = format!("{} ({count})", cat.label());
                        if icons::pill_tab(
                            ui,
                            cat_icon,
                            &label,
                            self.style_cat_filter == Some(cat),
                        )
                        .clicked()
                        {
                            self.style_cat_filter = Some(cat);
                        }
                    }
                });

                ui.add_space(8.0);

                let scroll_h = (ui.available_height() - 36.0).max(200.0);
                egui::ScrollArea::vertical()
                    .id_salt("new_style_picker_scroll")
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let cols = 3usize;
                        let gap = 12.0_f32;
                        let avail_w = (ui.available_width() - 8.0).max(600.0);
                        let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                        let img_w = (card_w - 14.0).max(150.0);
                        let img_h = (img_w * 9.0 / 16.0).round();

                        egui::Grid::new("new_style_picker_grid")
                            .num_columns(cols)
                            .spacing([gap, gap])
                            .min_col_width(card_w)
                            .max_col_width(card_w)
                            .show(ui, |ui| {
                                for (idx, &style) in visible_styles.iter().enumerate() {
                                    let is_featured = matches!(
                                        style,
                                        ThumbnailStyle::Smp3dStory
                                            | ThumbnailStyle::ViralArrowClickbait
                                            | ThumbnailStyle::VsBattleSplit
                                    );
                                    let base_border = if is_featured {
                                        egui::Color32::from_rgb(235, 168, 44)
                                    } else {
                                        egui::Color32::from_rgb(66, 68, 78)
                                    };

                                    egui::Frame::NONE
                                        .fill(egui::Color32::from_rgb(44, 45, 51))
                                        .stroke(egui::Stroke::new(
                                            if is_featured { 1.4_f32 } else { 1.0_f32 },
                                            base_border,
                                        ))
                                        .corner_radius(6.0)
                                        .inner_margin(egui::Margin::same(7))
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width(img_w);
                                                let (rect, resp) = ui.allocate_exact_size(
                                                    egui::vec2(img_w, img_h),
                                                    egui::Sense::click(),
                                                );
                                                if resp.hovered() {
                                                    ui.ctx().set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                if let Some(tex) =
                                                    self.style_preview_thumbs.get(&style)
                                                {
                                                    ui.painter().image(
                                                        tex.id(),
                                                        rect,
                                                        egui::Rect::from_min_max(
                                                            egui::pos2(0.0, 0.0),
                                                            egui::pos2(1.0, 1.0),
                                                        ),
                                                        egui::Color32::WHITE,
                                                    );
                                                } else {
                                                    ui.painter().rect_filled(
                                                        rect,
                                                        3.0,
                                                        egui::Color32::from_rgb(26, 28, 34),
                                                    );
                                                    ui.painter().text(
                                                        rect.center(),
                                                        egui::Align2::CENTER_CENTER,
                                                        "Rendering...",
                                                        egui::FontId::proportional(11.0),
                                                        egui::Color32::from_rgb(150, 156, 168),
                                                    );
                                                }

                                                if resp.hovered() {
                                                    ui.painter().rect_stroke(
                                                        rect,
                                                        2.0,
                                                        egui::Stroke::new(
                                                            2.5_f32,
                                                            egui::Color32::from_rgb(90, 178, 255),
                                                        ),
                                                        egui::StrokeKind::Inside,
                                                    );
                                                }

                                                ui.add_space(6.0);
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(style.title())
                                                            .strong()
                                                            .size(12.5)
                                                            .color(egui::Color32::WHITE),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            let pill_col = if is_featured {
                                                                egui::Color32::from_rgb(
                                                                    204, 120, 18,
                                                                )
                                                            } else {
                                                                egui::Color32::from_rgb(
                                                                    52, 92, 152,
                                                                )
                                                            };
                                                            egui::Frame::NONE
                                                                .fill(pill_col)
                                                                .corner_radius(3.0)
                                                                .inner_margin(
                                                                    egui::Margin::symmetric(5, 1),
                                                                )
                                                                .show(ui, |ui| {
                                                                    ui.label(
                                                                        egui::RichText::new(
                                                                            style.badge(),
                                                                        )
                                                                        .size(9.0)
                                                                        .strong()
                                                                        .color(
                                                                            egui::Color32::WHITE,
                                                                        ),
                                                                    );
                                                                });
                                                        },
                                                    );
                                                });
                                                ui.add_space(2.0);
                                                ui.label(
                                                    egui::RichText::new(style.subtitle())
                                                        .size(10.5)
                                                        .color(egui::Color32::from_rgb(
                                                            174, 180, 192,
                                                        )),
                                                );

                                                if resp
                                                    .on_hover_text(format!(
                                                        "Start with {}",
                                                        style.title()
                                                    ))
                                                    .clicked()
                                                {
                                                    picked_style = Some(style);
                                                }
                                            });
                                        });

                                    if (idx + 1) % cols == 0 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });

                ui.add_space(6.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Tip: Switch styles anytime from the top Styles button without losing your screenshot.")
                            .size(11.0)
                            .weak(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            cancel_clicked = true;
                        }
                    });
                });
            });

        if let Some(style) = picked_style {
            self.new_project_with_style(style, keep_bg);
        } else if !open || cancel_clicked {
            self.show_new_style_modal = false;
        }
    }
}

impl eframe::App for ThumbnailApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_update_events(ctx);
        self.ensure_title_and_subtitle();
        if !self.projects_loaded_once {
            self.refresh_projects_list(ctx);
            self.projects_loaded_once = true;
        }

        // Dropping an image on the Home Grid opens it right into a new Editor project!
        let had_bg = self.source_bg.is_some();
        self.handle_dropped_files(ctx);
        if self.screen == AppScreen::HomeGrid && !had_bg && self.source_bg.is_some() {
            self.screen = AppScreen::Editor;
            self.has_active_session = true;
        }

        // === FULL-SCREEN STARTUP HOME / THUMBNAILS GRID ===
        if self.screen == AppScreen::HomeGrid {
            if !ctx.wants_keyboard_input() {
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.show_new_style_modal = false;
                }
                let ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
                if ctrl && ctx.input(|i| i.key_pressed(egui::Key::N)) {
                    self.open_new_style_modal(false);
                    return;
                }
                if poll_windows_ctrl_v(ctx, &mut self.prev_win_ctrl_v) {
                    self.new_blank_project();
                    self.paste_background_from_clipboard();
                    return;
                }
            }
            self.ui_home_projects_screen(ctx);
            self.ui_new_style_modal(ctx);
            self.ui_update_modal(ctx);
            return;
        }

        self.handle_shortcuts(ctx);
        self.update_preview_if_dirty(ctx);

        // ============================================================
        // 1. PAINT.NET CLASSIC TOP MENU BAR + TOOL OPTIONS BAR
        // ============================================================
        egui::TopBottomPanel::top("pdn_menubar")
            .exact_height(26.0)
            .frame(egui::Frame::NONE.fill(egui::Color32::from_rgb(31, 31, 31)).inner_margin(egui::Margin::symmetric(6, 2)))
            .show(ctx, |ui| {
                self.ui_menu_bar(ui);
            });

        egui::TopBottomPanel::top("pdn_toolbar")
            .exact_height(36.0)
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(38, 39, 43))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(56, 58, 64)))
                    .inner_margin(egui::Margin::symmetric(8, 5)),
            )
            .show(ctx, |ui| {
                self.ui_context_toolbar(ui);
            });

        // ============================================================
        // 2. PAINT.NET CLASSIC BOTTOM STATUS BAR + ZOOM SLIDER
        // ============================================================
        egui::TopBottomPanel::bottom("pdn_statusbar")
            .exact_height(26.0)
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(31, 31, 31))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(52, 52, 52)))
                    .inner_margin(egui::Margin::symmetric(8, 3)),
            )
            .show(ctx, |ui| {
                self.ui_status_bar(ui);
            });

        // ============================================================
        // 3. LEFT DOCK — PAINT.NET "TOOLS" + "COLORS" WINDOWS
        // ============================================================
        egui::SidePanel::left("pdn_left_dock")
            .resizable(false)
            .exact_width(226.0)
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(34, 34, 34))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 54, 54)))
                    .inner_margin(egui::Margin::same(6)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.ui_pdn_tools_window(ui);
                        ui.add_space(6.0);
                        self.ui_pdn_colors_window(ui);
                    });
            });

        // ============================================================
        // 4. RIGHT DOCK — PRO 3-TAB INSPECTOR + "LAYERS" + "HISTORY"
        // ============================================================
        egui::SidePanel::right("pdn_right_dock")
            .resizable(true)
            .default_width(322.0)
            .min_width(292.0)
            .max_width(430.0)
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(34, 34, 34))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 54, 54)))
                    .inner_margin(egui::Margin::same(6)),
            )
            .show(ctx, |ui| {
                let dock_h = ui.available_height();
                let layers_reserve = if self.show_history_panel {
                    290.0_f32
                } else {
                    220.0_f32
                };
                let effects_max_h = (dock_h - layers_reserve).max(195.0);

                egui::ScrollArea::vertical()
                    .id_salt("pdn_effects_scroll")
                    .max_height(effects_max_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.ui_pdn_effects_window(ui);
                    });

                ui.add_space(6.0);

                egui::ScrollArea::vertical()
                    .id_salt("pdn_layers_history_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.ui_pdn_layers_window(ui);
                        if self.show_history_panel {
                            ui.add_space(6.0);
                            self.ui_pdn_history_window(ui);
                        }
                    });
            });

        // ============================================================
        // 5. CENTER CANVAS WORKSPACE (PAINT.NET RULERS + LIVE PREVIEW)
        // ============================================================
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::from_rgb(48, 48, 48)))
            .show(ctx, |ui| {
                self.ui_canvas(ui);
            });

        // Modals: Paint.NET F4 Layer Properties, 12-Style Picker, Live YouTube Preview, Auto-Updater
        self.ui_layer_properties_modal(ctx);
        self.ui_new_style_modal(ctx);
        yt_preview::show_yt_preview_modal(ctx, &mut self.yt_preview, self.preview_tex.as_ref());
        self.ui_update_modal(ctx);

        // Keyboard shortcuts reference popup
        if self.show_shortcuts_modal {
            egui::Window::new("Keyboard Shortcuts")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    let rows = [
                        ("Ctrl + P", "Open Projects Gallery"),
                        ("Ctrl + N", "New Thumbnail Project (12 Styles)"),
                        ("Ctrl + Shift + N", "Add New Text Layer"),
                        ("Ctrl + J", "Duplicate Selected Layer"),
                        ("F4", "Layer Properties (Blend Mode, Lock & Opacity)"),
                        ("Ctrl + Z", "Undo"),
                        ("Ctrl + Y / Ctrl + Shift + Z", "Redo"),
                        ("Ctrl + O", "Open Background (PNG / JPG / PDN)"),
                        ("Ctrl + Shift + O", "Add Overlay Image (ClickGUI / Cutout)"),
                        ("Ctrl + V", "Paste Screenshot from Clipboard"),
                        ("Ctrl + C", "Copy Full-Res Thumbnail to Clipboard"),
                        ("Ctrl + S / Ctrl + Shift + S", "Save PNG / Save PNG As..."),
                        ("Ctrl + E", "Export JPG"),
                        ("Y", "Open / Close Live YouTube Feed Preview"),
                        ("G", "Toggle Rule-of-Thirds & YT Timestamp Safe-Zone"),
                        ("Arrows / Shift + Arrows", "Nudge Selected Layer (Fine / Fast)"),
                        ("Delete / Backspace", "Delete Selected Unlocked Layer"),
                        ("Shift + Rotate Knob", "Snap Canvas Rotation to 15°"),
                        ("Ctrl + B", "Toggle Paint.NET Border Frame"),
                        ("Ctrl + G", "Toggle Text Glow"),
                        ("Ctrl + D", "Center Title & Subtitle"),
                        ("Ctrl + R", "Reset to Default Style"),
                        ("Ctrl + 1 .. 8", "Apply Color Style Presets"),
                        ("Ctrl + L / Ctrl + Shift + P", "Load / Save Preset JSON"),
                        ("Ctrl + + / - / 0 / Scroll", "Zoom In / Out / Fit Window"),
                        ("Scroll (over Canvas)", "Resize Selected Layer (Text / Overlay / Sticker)"),
                        ("M / T / B / Z", "Move / Text / Sharp Brush / Blur Center"),
                        ("Hold Space", "Compare Original (Before / After)"),
                        ("Esc", "Close Modals / Exit Text Input / Move Tool"),
                    ];
                    egui::Grid::new("sc_grid").striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                        for (k, desc) in rows {
                            ui.label(egui::RichText::new(k).monospace().strong().color(egui::Color32::from_rgb(130, 195, 255)));
                            ui.label(desc);
                            ui.end_row();
                        }
                    });
                    ui.add_space(8.0);
                    if ui.button("Close").clicked() {
                        self.show_shortcuts_modal = false;
                    }
                });
        }

        self.maybe_commit_history(ctx);

        // Trigger immediate HQ refinement pass as soon as pointer is released
        let pointer_down = ctx.input(|i| i.pointer.any_down());
        if self.needs_hq_refine && !pointer_down {
            ctx.request_repaint();
        }
    }
}

impl ThumbnailApp {
    fn ui_menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if menu_item(ui, "New Project (Choose Style)...", "Ctrl+N") {
                    self.open_new_style_modal(false);
                    ui.close_menu();
                }
                if menu_item(ui, "Projects Gallery...", "Ctrl+P") {
                    let ctx = ui.ctx().clone();
                    self.open_projects_gallery(&ctx);
                    ui.close_menu();
                }
                if menu_item(ui, "Save Project", "") {
                    let ctx = ui.ctx().clone();
                    self.save_current_project(&ctx, false);
                    ui.close_menu();
                }
                if menu_item(ui, "Save Project As New", "") {
                    let ctx = ui.ctx().clone();
                    self.save_current_project(&ctx, true);
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Open Background...", "Ctrl+O") {
                    self.open_background_dialog();
                    ui.close_menu();
                }
                if menu_item(ui, "Add Overlay / ClickGUI...", "Ctrl+Shift+O") {
                    self.open_overlay_dialog();
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Save PNG", "Ctrl+S") {
                    self.export_image(false, false);
                    ui.close_menu();
                }
                if menu_item(ui, "Save PNG As...", "Ctrl+Shift+S") {
                    self.export_image(false, true);
                    ui.close_menu();
                }
                if menu_item(ui, "Export JPG...", "Ctrl+E") {
                    self.export_image(true, true);
                    ui.close_menu();
                }
                if menu_item(ui, "Export YouTube JPG (<2MB)...", "") {
                    self.export_youtube_jpg();
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Save Preset JSON...", "Ctrl+Shift+P") {
                    self.save_preset_json();
                    ui.close_menu();
                }
                if menu_item(ui, "Load Preset JSON...", "Ctrl+L") {
                    self.load_preset_json();
                    ui.close_menu();
                }
            });

            ui.menu_button("Edit", |ui| {
                if menu_item(ui, "Undo", "Ctrl+Z") {
                    self.undo();
                    ui.close_menu();
                }
                if menu_item(ui, "Redo", "Ctrl+Y") {
                    self.redo();
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Copy Rendered Thumbnail", "Ctrl+C") {
                    self.copy_full_res_to_clipboard();
                    ui.close_menu();
                }
                if menu_item(ui, "Paste Background", "Ctrl+V") {
                    self.paste_background_from_clipboard();
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Center Text", "Ctrl+D") {
                    self.center_text_layers();
                    self.commit_history_now(Some("Center Text"));
                    self.dirty = true;
                    ui.close_menu();
                }
                if menu_item(ui, "Reset Style", "Ctrl+R") {
                    self.reset_to_default_style();
                    ui.close_menu();
                }
            });

            ui.menu_button("View", |ui| {
                if menu_item(ui, "Zoom to Window", "Ctrl+0") {
                    self.zoom_fit = true;
                    self.canvas_pan = egui::Vec2::ZERO;
                    ui.close_menu();
                }
                if menu_item(ui, "Zoom In", "Ctrl++") {
                    self.zoom_fit = false;
                    self.zoom_level = (self.zoom_level * 1.25).clamp(0.25, 3.0);
                    ui.close_menu();
                }
                if menu_item(ui, "Zoom Out", "Ctrl+-") {
                    self.zoom_fit = false;
                    self.zoom_level = (self.zoom_level / 1.25).clamp(0.25, 3.0);
                    ui.close_menu();
                }
                ui.separator();
                ui.checkbox(&mut self.show_rulers, "Rulers");
                ui.checkbox(&mut self.show_guides, "Guides & YT Safe Zone (G)");
                ui.checkbox(&mut self.split_compare, "Split Before / After Curtain");
                ui.checkbox(&mut self.show_history_panel, "History Window");
                ui.checkbox(&mut self.compare_original, "Before / After (Hold Space)");
                if ui.checkbox(&mut self.high_res_preview, "HD 720p Preview").changed() {
                    self.orig_tex = None;
                    self.dirty = true;
                }
                ui.separator();
                if menu_item(ui, "YouTube Live Preview...", "Y") {
                    self.yt_preview.open = true;
                    ui.close_menu();
                }
            });

            ui.menu_button("Image", |ui| {
                ui.label(egui::RichText::new("Export Resolution").small().weak());
                for res in [
                    ResolutionPreset::Hd1080,
                    ResolutionPreset::Uhd4k,
                    ResolutionPreset::Hd720,
                    ResolutionPreset::MatchSource,
                ] {
                    if ui
                        .radio_value(&mut self.project.resolution, res, res.label())
                        .changed()
                    {
                        self.commit_history_now(Some("Change Resolution"));
                        self.dirty = true;
                    }
                }
            });

            ui.menu_button("Layers", |ui| {
                let sel_ref = self.selected_layer_ref();
                let can_dup = matches!(
                    sel_ref,
                    Some(LayerRef::Text(_))
                        | Some(LayerRef::Overlay(_))
                        | Some(LayerRef::Sticker(_))
                );
                let can_del = can_dup && !self.is_selected_layer_locked();
                let can_up = sel_ref.map_or(false, |r| self.project.can_move_up(r));
                let can_down = sel_ref.map_or(false, |r| self.project.can_move_down(r));

                if menu_item(ui, "Add New Text Layer", "Ctrl+Shift+N") {
                    let font = self.fonts.default_font_name.clone();
                    let new_id = self.project.add_text_layer(font, sel_ref);
                    self.selected_layer = SelectedLayerKind::Text(new_id);
                    self.inspector_tab = InspectorTab::Layer;
                    self.commit_history_now(Some("Add Text Layer"));
                    self.dirty = true;
                    ui.close_menu();
                }
                if menu_item(ui, "Add 3D Text Layer", "") {
                    let font = self.fonts.preferred_chunky_3d_font();
                    let new_id = self.project.add_3d_text_layer(font, "EPIC!", sel_ref);
                    self.selected_layer = SelectedLayerKind::Text(new_id);
                    self.inspector_tab = InspectorTab::Layer;
                    self.commit_history_now(Some("Add 3D Text"));
                    self.dirty = true;
                    ui.close_menu();
                }
                if menu_item(ui, "Add MC Nametag Layer", "") {
                    let font = self.fonts.preferred_minecraft_font();
                    let new_id = self.project.add_nametag_layer(font, "Player123", sel_ref);
                    self.selected_layer = SelectedLayerKind::Text(new_id);
                    self.inspector_tab = InspectorTab::Layer;
                    self.commit_history_now(Some("Add Nametag"));
                    self.dirty = true;
                    ui.close_menu();
                }
                if menu_item(ui, "Add Vector Sticker...", "") {
                    self.inspector_tab = InspectorTab::Stickers;
                    ui.close_menu();
                }
                if menu_item(ui, "Import From File...", "Ctrl+Shift+O") {
                    self.open_overlay_dialog();
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .add_enabled(
                        can_dup,
                        egui::Button::new("Duplicate Layer").shortcut_text("Ctrl+J"),
                    )
                    .clicked()
                {
                    if let Some(r) = sel_ref {
                        if let Some(new_ref) = self.project.duplicate_layer(r) {
                            self.select_layer_ref(new_ref);
                            self.commit_history_now(Some("Duplicate Layer"));
                            self.dirty = true;
                        }
                    }
                    ui.close_menu();
                }
                if ui
                    .add_enabled(can_del, egui::Button::new("Delete Layer").shortcut_text("Del"))
                    .clicked()
                {
                    if let Some(r) = sel_ref {
                        if self.project.delete_layer(r) {
                            self.renaming_layer = None;
                            self.ensure_valid_selection();
                            self.commit_history_now(Some("Delete Layer"));
                            self.dirty = true;
                        }
                    }
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .add_enabled(can_up, egui::Button::new("Move Layer to Top"))
                    .clicked()
                {
                    if let Some(r) = sel_ref {
                        if self.project.move_layer_to_top(r) {
                            self.commit_history_now(Some("Move Layer to Top"));
                            self.dirty = true;
                        }
                    }
                    ui.close_menu();
                }
                if ui
                    .add_enabled(can_up, egui::Button::new("Move Layer Up"))
                    .clicked()
                {
                    if let Some(r) = sel_ref {
                        if self.project.move_layer_up(r) {
                            self.commit_history_now(Some("Move Layer Up"));
                            self.dirty = true;
                        }
                    }
                    ui.close_menu();
                }
                if ui
                    .add_enabled(can_down, egui::Button::new("Move Layer Down"))
                    .clicked()
                {
                    if let Some(r) = sel_ref {
                        if self.project.move_layer_down(r) {
                            self.commit_history_now(Some("Move Layer Down"));
                            self.dirty = true;
                        }
                    }
                    ui.close_menu();
                }
                if ui
                    .add_enabled(can_down, egui::Button::new("Move Layer to Bottom"))
                    .clicked()
                {
                    if let Some(r) = sel_ref {
                        if self.project.move_layer_to_bottom(r) {
                            self.commit_history_now(Some("Move Layer to Bottom"));
                            self.dirty = true;
                        }
                    }
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Layer Properties...", "F4") {
                    self.open_layer_properties();
                    ui.close_menu();
                }
            });

            ui.menu_button("Effects", |ui| {
                if menu_item(ui, "Auto-Enhance Scene", "") {
                    self.commit_history_now(None);
                    self.project.apply_auto_enhance();
                    self.commit_history_now(Some("Auto-Enhance"));
                    self.dirty = true;
                    self.set_status("Applied 1-click Auto-Enhance (Color + Clarity + Bloom)", false);
                    ui.close_menu();
                }
                ui.separator();
                if menu_item(ui, "Toggle Border Frame", "Ctrl+B") {
                    self.project.frame.enabled = !self.project.frame.enabled;
                    self.commit_history_now(Some("Toggle Border"));
                    self.dirty = true;
                    ui.close_menu();
                }
                if menu_item(ui, "Toggle Text Glow", "Ctrl+G") {
                    if let Some(tidx) = self.active_text_index() {
                        let next = !self.project.texts[tidx].glow_enabled;
                        if self.sync_all_text_style {
                            for t in &mut self.project.texts {
                                t.glow_enabled = next;
                            }
                        } else if let Some(t) = self.project.texts.get_mut(tidx) {
                            t.glow_enabled = next;
                        }
                        self.commit_history_now(Some("Toggle Glow"));
                        self.dirty = true;
                    }
                    ui.close_menu();
                }
                if menu_item(ui, "Clear Sharp Brush Mask", "") {
                    self.project.sharp_strokes.clear();
                    self.commit_history_now(Some("Clear Mask"));
                    self.dirty = true;
                    ui.close_menu();
                }
            });

            ui.menu_button("Presets", |ui| {
                if menu_item(ui, "Switch Thumbnail Style...", "") {
                    self.open_new_style_modal(true);
                    ui.close_menu();
                }
                ui.separator();
                ui.label(egui::RichText::new("Thumbnail Styles").small().weak());
                for &st in ThumbnailStyle::ALL {
                    if menu_item(ui, st.title(), st.badge()) {
                        self.new_project_with_style(st, true);
                        ui.close_menu();
                    }
                }
                ui.separator();
                ui.label(egui::RichText::new("Paint.NET Color Presets").small().weak());
                let presets = [
                    ("pink_blue", "Pink -> Blue", "Ctrl+1"),
                    ("cyan_purple", "Cyan -> Purple", "Ctrl+2"),
                    ("pastel_pink", "Pastel Pink", "Ctrl+3"),
                    ("neon_tri", "Neon Tri-Glow", "Ctrl+4"),
                    ("diag_cyan_pink", "Diag Cyan -> Pink", "Ctrl+5"),
                    ("indigo_mint", "Indigo -> Mint", "Ctrl+6"),
                    ("purple_cyan", "Purple -> Cyan", "Ctrl+7"),
                    ("chrome_right", "Chrome + Right", "Ctrl+8"),
                    ("sunset_fire", "Sunset Fire", ""),
                    ("emerald_ice", "Emerald -> Ice", ""),
                ];
                for (key, label, sc) in presets {
                    if menu_item(ui, label, sc) {
                        apply_style_preset(&mut self.project, key);
                        self.commit_history_now(Some(&format!("Preset: {label}")));
                        self.dirty = true;
                        self.set_status(format!("Applied preset: {label}"), false);
                        ui.close_menu();
                    }
                }
            });

            ui.menu_button("Help", |ui| {
                if ui.button("Keyboard Shortcuts...").clicked() {
                    self.show_shortcuts_modal = true;
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .add_enabled(
                        !self.update_checking && !self.update_downloading,
                        egui::Button::new("Check for Updates..."),
                    )
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.start_update_check(&ctx, true);
                    ui.close_menu();
                }
                ui.label(
                    egui::RichText::new(format!("Version v{}", updater::CURRENT_VERSION))
                        .size(11.0)
                        .weak(),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(upd) = self.available_update.clone() {
                    let pill = egui::Button::new(
                        egui::RichText::new(format!("Update {}", upd.tag))
                            .size(11.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(45, 123, 214));
                    if ui
                        .add(pill)
                        .on_hover_text("Click to download and install the latest release")
                        .clicked()
                    {
                        self.show_update_modal = true;
                    }
                    ui.add_space(6.0);
                }
                let display_name = if self.current_project_id.is_some() {
                    self.current_project_name.clone()
                } else {
                    self.source_bg_path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .unwrap_or("Untitled Thumbnail")
                        .to_string()
                };
                ui.label(
                    egui::RichText::new(display_name)
                        .size(11.5)
                        .color(egui::Color32::from_rgb(170, 175, 185)),
                );
            });
        });
    }

    fn ui_context_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let btn_h = 25.0_f32;

            // Project & Style actions
            if icons::icon_label_button(
                ui,
                Icon::GridHome,
                "Projects",
                egui::vec2(0.0, btn_h),
                false,
                false,
                "Browse all saved thumbnail projects (Ctrl+P)",
            )
            .clicked()
            {
                let ctx = ui.ctx().clone();
                self.open_projects_gallery(&ctx);
            }
            if icons::icon_label_button(
                ui,
                Icon::Save,
                "Save",
                egui::vec2(0.0, btn_h),
                false,
                false,
                "Save current thumbnail into your Projects Gallery",
            )
            .clicked()
            {
                let ctx = ui.ctx().clone();
                self.save_current_project(&ctx, false);
            }
            if icons::icon_label_button(
                ui,
                Icon::Styles,
                "Styles",
                egui::vec2(0.0, btn_h),
                false,
                false,
                "Switch between all 12 thumbnail styles (keeps your screenshot)",
            )
            .clicked()
            {
                self.open_new_style_modal(true);
            }

            ui.separator();

            // File & Clipboard actions
            if icons::icon_label_button(
                ui,
                Icon::Open,
                "Open",
                egui::vec2(0.0, btn_h),
                false,
                false,
                "Open Background (Ctrl+O)",
            )
            .clicked()
            {
                self.open_background_dialog();
            }
            if icons::icon_label_button(
                ui,
                Icon::Paste,
                "Paste",
                egui::vec2(0.0, btn_h),
                false,
                false,
                "Paste Screenshot from Clipboard (Ctrl+V)",
            )
            .clicked()
            {
                self.paste_background_from_clipboard();
            }
            if icons::icon_button(
                ui,
                Icon::Copy,
                btn_h,
                false,
                "Copy Full-Res Thumbnail to Clipboard (Ctrl+C)",
            )
            .clicked()
            {
                self.copy_full_res_to_clipboard();
            }

            ui.separator();

            // Undo / Redo
            let can_undo = !self.undo_stack.is_empty() || self.project != self.committed_project;
            if ui
                .add_enabled_ui(can_undo, |ui| {
                    icons::icon_button(ui, Icon::Undo, btn_h, false, "Undo (Ctrl+Z)")
                })
                .inner
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled_ui(!self.redo_stack.is_empty(), |ui| {
                    icons::icon_button(ui, Icon::Redo, btn_h, false, "Redo (Ctrl+Y)")
                })
                .inner
                .clicked()
            {
                self.redo();
            }

            ui.separator();

            // 1-Click Auto Enhance magic button
            if icons::icon_label_button(
                ui,
                Icon::SparkleMagic,
                "Auto Enhance",
                egui::vec2(0.0, btn_h),
                false,
                true,
                "1-Click Pro Color Grade, Vibrance, Clarity & Bloom boost",
            )
            .clicked()
            {
                self.commit_history_now(None);
                self.project.apply_auto_enhance();
                self.commit_history_now(Some("Auto-Enhance"));
                self.dirty = true;
                self.set_status("Applied Auto-Enhance (Color + Vibrance + Clarity + Bloom)", false);
            }

            ui.separator();

            // Quick Toggle Chips for active text layer + Border Frame
            if let Some(target_idx) = self.active_text_index() {
                let mut ext = self.project.texts[target_idx].extrude_enabled;
                if icons::toggle_chip(
                    ui,
                    Icon::Cube3d,
                    "3D",
                    &mut ext,
                    "Toggle 3D Block Extrusion + Glossy Bevel",
                ) {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.extrude_enabled = ext;
                            t.bevel_enabled = ext;
                        }
                    } else if let Some(t) = self.project.texts.get_mut(target_idx) {
                        t.extrude_enabled = ext;
                        t.bevel_enabled = ext;
                    }
                    self.mark_edit("Toggle 3D Text");
                }

                let mut gl = self.project.texts[target_idx].glow_enabled;
                if icons::toggle_chip(
                    ui,
                    Icon::SunRays,
                    "Glow",
                    &mut gl,
                    "Toggle Text Glow (Ctrl+G)",
                ) {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.glow_enabled = gl;
                        }
                    } else if let Some(t) = self.project.texts.get_mut(target_idx) {
                        t.glow_enabled = gl;
                    }
                    self.mark_edit("Toggle Glow");
                }

                let mut ol = self.project.texts[target_idx].outline_enabled;
                if icons::toggle_chip(
                    ui,
                    Icon::StickerCircle,
                    "Outline",
                    &mut ol,
                    "Toggle Text Outline Stroke",
                ) {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.outline_enabled = ol;
                        }
                    } else if let Some(t) = self.project.texts.get_mut(target_idx) {
                        t.outline_enabled = ol;
                    }
                    self.mark_edit("Toggle Outline");
                }

                let mut bx = self.project.texts[target_idx].bg_box_enabled;
                if icons::toggle_chip(
                    ui,
                    Icon::Nametag,
                    "Plate",
                    &mut bx,
                    "Toggle Minecraft Nametag / Badge Plate behind text",
                ) {
                    if let Some(t) = self.project.texts.get_mut(target_idx) {
                        t.bg_box_enabled = bx;
                    }
                    self.mark_edit("Toggle Nametag Plate");
                }
            }

            if icons::toggle_chip(
                ui,
                Icon::Guides,
                "Border",
                &mut self.project.frame.enabled,
                "Toggle Paint.NET Border Frame (Ctrl+B)",
            ) {
                self.mark_edit("Toggle Border");
            }

            // Right Side: Guides | Split | YT Preview | YT <2MB | Export PNG
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;

                if icons::icon_label_button(
                    ui,
                    Icon::Export,
                    "Export PNG",
                    egui::vec2(0.0, btn_h),
                    false,
                    true,
                    "Save full-resolution PNG (Ctrl+S)",
                )
                .clicked()
                {
                    self.export_image(false, true);
                }

                if icons::icon_label_button(
                    ui,
                    Icon::Save,
                    "YT <2MB",
                    egui::vec2(0.0, btn_h),
                    false,
                    false,
                    "Export max-quality YouTube JPG guaranteed under 2.0 MB",
                )
                .clicked()
                {
                    self.export_youtube_jpg();
                }

                // Distinctive YouTube Red Pill Button
                if yt_preview_pill_button(
                    ui,
                    btn_h,
                    self.yt_preview.open,
                    "Live YouTube Feed Simulator (Home, Up-Next & Mobile) — Shortcut: Y",
                )
                .clicked()
                {
                    self.yt_preview.open = !self.yt_preview.open;
                }

                if icons::icon_button(
                    ui,
                    Icon::Compare,
                    btn_h,
                    self.split_compare,
                    "Toggle draggable Before / After Split Curtain on Canvas",
                )
                .clicked()
                {
                    self.split_compare = !self.split_compare;
                    if self.split_compare && self.orig_tex.is_none() {
                        self.set_status(
                            "Split Compare enabled — load or paste a screenshot to compare Before / After",
                            false,
                        );
                    }
                }

                if icons::icon_button(
                    ui,
                    Icon::Guides,
                    btn_h,
                    self.show_guides,
                    "Toggle Rule-of-Thirds & YouTube 13:26 Timestamp Safe-Zone Guides (G)",
                )
                .clicked()
                {
                    self.show_guides = !self.show_guides;
                }
            });
        });
    }

    /// Paint.NET Floating-style "Tools" Utility Window (aligned 2-column vector icon grid)
    fn ui_pdn_tools_window(&mut self, ui: &mut egui::Ui) {
        pdn_utility_box(ui, "Tools", |ui| {
            let gap = 4.0_f32;
            let btn_w = ((ui.available_width() - gap) * 0.5).floor().max(72.0);
            let btn_h = 26.0_f32;
            let sz = egui::vec2(btn_w, btn_h);

            let tools = [
                (CanvasTool::MoveLayers, Icon::Move, "Move", "Move, Resize & Rotate Layers (M)"),
                (CanvasTool::TextTool, Icon::Text, "Text", "Click Canvas to Place Text (T)"),
                (
                    CanvasTool::PaintSharpMask,
                    Icon::Brush,
                    "Brush",
                    "Paint Sharp Sword/Player Cutout (B)\nLeft-drag = Sharp, Right-drag = Blur",
                ),
                (
                    CanvasTool::PickBlurCenter,
                    Icon::BlurCenter,
                    "Blur Pt",
                    "Drag Zoom/Radial Blur Center (Z)",
                ),
            ];

            egui::Grid::new("pdn_tools_grid")
                .num_columns(2)
                .spacing([gap, gap])
                .min_col_width(btn_w)
                .max_col_width(btn_w)
                .show(ui, |ui| {
                    for (i, (tool, icon, label, tip)) in tools.iter().enumerate() {
                        let active = self.canvas_tool == *tool;
                        if icons::icon_label_button(ui, *icon, label, sz, active, false, tip)
                            .clicked()
                        {
                            self.canvas_tool = *tool;
                        }
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }

                    if icons::icon_label_button(
                        ui,
                        Icon::Overlay,
                        "+ Overlay",
                        sz,
                        false,
                        false,
                        "Add PNG / ClickGUI / Character Cutout Overlay (Ctrl+Shift+O)",
                    )
                    .clicked()
                    {
                        self.open_overlay_dialog();
                    }

                    if icons::icon_label_button(
                        ui,
                        Icon::Sticker,
                        "+ Sticker",
                        sz,
                        self.inspector_tab == InspectorTab::Stickers,
                        false,
                        "Open the 10-Sticker Vector Pack (Arrows, Circles, Bolts, Starbursts)",
                    )
                    .clicked()
                    {
                        self.inspector_tab = InspectorTab::Stickers;
                    }
                    ui.end_row();

                    if icons::icon_label_button(
                        ui,
                        Icon::CenterAlign,
                        "Center",
                        sz,
                        false,
                        false,
                        "Center Title & Subtitle (Ctrl+D)",
                    )
                    .clicked()
                    {
                        self.center_text_layers();
                        self.mark_edit("Center Text");
                    }

                    if icons::icon_label_button(
                        ui,
                        Icon::Nametag,
                        "+ Nametag",
                        sz,
                        false,
                        false,
                        "Add a Minecraft-style Nametag Badge Layer",
                    )
                    .clicked()
                    {
                        self.commit_history_now(None);
                        let mc_font = self.fonts.preferred_minecraft_font();
                        let after = self.selected_layer_ref();
                        let new_id = self.project.add_nametag_layer(mc_font, "Opus 5.6", after);
                        self.selected_layer = SelectedLayerKind::Text(new_id);
                        self.inspector_tab = InspectorTab::Layer;
                        self.commit_history_now(Some("Add Nametag"));
                        self.dirty = true;
                        self.set_status("Added Minecraft Nametag layer", false);
                    }
                    ui.end_row();
                });
        });
    }

    /// Paint.NET Floating-style "Colors" Utility Window (Start/Mid/End + 72 Categorized Gradients, supports Text & Stickers!)
    fn ui_pdn_colors_window(&mut self, ui: &mut egui::Ui) {
        pdn_utility_box(ui, "Colors", |ui| {
            let sticker_idx = if let SelectedLayerKind::Sticker(st_id) = self.selected_layer {
                self.project.stickers.iter().position(|s| s.id == st_id)
            } else {
                None
            };
            let target_text_idx = self.active_text_index();

            if sticker_idx.is_none() && target_text_idx.is_none() {
                ui.label(
                    egui::RichText::new("No text or sticker layers. Add one in Layers.")
                        .size(11.5)
                        .weak(),
                );
                return;
            }

            let mut fill = if let Some(si) = sticker_idx {
                let st = &self.project.stickers[si];
                crate::model::GradientFill {
                    use_gradient: st.use_gradient,
                    color_start: st.color,
                    color_mid: None,
                    color_end: st.color_end,
                    angle_deg: 0.0,
                }
            } else {
                self.project.texts[target_text_idx.unwrap()].fill.clone()
            };

            let is_sticker_mode = sticker_idx.is_some();
            let mut fill_changed = false;
            let mut edit_label = if is_sticker_mode {
                "Sticker Color".to_string()
            } else {
                "Text Color".to_string()
            };

            let visible_presets: Vec<&GradientPreset> = GRADIENT_PRESETS
                .iter()
                .filter(|gp| match self.gradient_cat_filter {
                    None => true,
                    Some(cat) => gp.category == cat,
                })
                .collect();

            // Live Gradient Preview Bar (full width, smooth 32-step strip matching active Start/Mid/End)
            let bar_w = ui.available_width().max(120.0);
            let (bar_rect, _) =
                ui.allocate_exact_size(egui::vec2(bar_w, 16.0), egui::Sense::hover());
            let steps = 32;
            let sw = bar_rect.width() / steps as f32;
            for s in 0..steps {
                let frac = s as f32 / (steps - 1) as f32;
                let rgb = fill.sample(frac);
                let r = egui::Rect::from_min_max(
                    egui::pos2(bar_rect.left() + s as f32 * sw, bar_rect.top()),
                    egui::pos2(
                        (bar_rect.left() + (s + 1) as f32 * sw + 0.5).min(bar_rect.right()),
                        bar_rect.bottom(),
                    ),
                );
                ui.painter()
                    .rect_filled(r, 0.0, egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
            }
            ui.painter().rect_stroke(
                bar_rect,
                1.5,
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(20, 20, 22)),
                egui::StrokeKind::Inside,
            );
            ui.add_space(4.0);

            // Row 1: Start | Mid (for text) | End | Swap (<>)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Start").size(10.5).weak());
                    fill_changed |= ui.color_edit_button_srgb(&mut fill.color_start).changed();
                });
                if !is_sticker_mode {
                    ui.vertical(|ui| {
                        let mut has_mid = fill.color_mid.is_some();
                        if ui
                            .checkbox(&mut has_mid, egui::RichText::new("Mid").size(10.5))
                            .on_hover_text("Enable 3-stop middle gradient color")
                            .changed()
                        {
                            fill.color_mid = if has_mid {
                                Some(lerp_rgb(fill.color_start, fill.color_end, 0.5))
                            } else {
                                None
                            };
                            fill_changed = true;
                            edit_label = "Mid Color".to_string();
                        }
                        if let Some(ref mut mid_col) = fill.color_mid {
                            fill_changed |= ui.color_edit_button_srgb(mid_col).changed();
                        } else if ui
                            .add(
                                egui::Button::new(egui::RichText::new("+").size(10.5).weak())
                                    .min_size(egui::vec2(34.0, 18.0)),
                            )
                            .on_hover_text("Add middle gradient color")
                            .clicked()
                        {
                            fill.color_mid = Some(lerp_rgb(fill.color_start, fill.color_end, 0.5));
                            fill_changed = true;
                            edit_label = "Mid Color".to_string();
                        }
                    });
                }
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("End").size(10.5).weak());
                    fill_changed |= ui.color_edit_button_srgb(&mut fill.color_end).changed();
                });
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Swap").size(10.5).weak());
                    if ui
                        .button("<>")
                        .on_hover_text("Swap Start & End Colors")
                        .clicked()
                    {
                        std::mem::swap(&mut fill.color_start, &mut fill.color_end);
                        fill_changed = true;
                        edit_label = "Swap Colors".to_string();
                    }
                });
            });

            // Row 2: Sync All (or Sticker badge) + Dice Rand
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if is_sticker_mode {
                    ui.label(
                        egui::RichText::new("Sticker Fill")
                            .size(11.0)
                            .color(egui::Color32::from_rgb(252, 208, 92)),
                    );
                } else {
                    ui.checkbox(&mut self.sync_all_text_style, "Sync All")
                        .on_hover_text(
                            "Apply fill & gradients to all text layers.\nUncheck to style the selected layer independently.",
                        );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::icon_label_button(
                        ui,
                        Icon::Dice,
                        "Rand",
                        egui::vec2(0.0, 21.0),
                        false,
                        false,
                        "Apply a random gradient from the visible category",
                    )
                    .clicked()
                        && !visible_presets.is_empty()
                    {
                        let mut x = self.grad_rng_seed;
                        if x == 0 {
                            x = 0x9E37_79B9_7F4A_7C15;
                        }
                        x ^= x << 13;
                        x ^= x >> 7;
                        x ^= x << 17;
                        self.grad_rng_seed = x;
                        let mut idx = (x as usize) % visible_presets.len();
                        let matches_cur = |gp: &GradientPreset| {
                            fill.use_gradient
                                && fill.color_start == gp.start
                                && fill.color_mid == gp.mid
                                && fill.color_end == gp.end
                                && (is_sticker_mode || (fill.angle_deg - gp.angle_deg).abs() < 1.0)
                        };
                        if visible_presets.len() > 1 && matches_cur(visible_presets[idx]) {
                            idx = (idx + 1) % visible_presets.len();
                        }
                        let gp = visible_presets[idx];
                        fill.use_gradient = true;
                        fill.color_start = gp.start;
                        fill.color_mid = gp.mid;
                        fill.color_end = gp.end;
                        fill.angle_deg = gp.angle_deg;
                        fill_changed = true;
                        edit_label = format!("Gradient: {}", gp.name);
                        self.set_status(
                            format!("Random gradient: {} ({:.0}°)", gp.name, gp.angle_deg),
                            false,
                        );
                    }
                });
            });

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                fill_changed |= ui.checkbox(&mut fill.use_gradient, "Gradient").changed();
                if fill.use_gradient && !is_sticker_mode {
                    if ui.small_button("H").on_hover_text("Horizontal 0°").clicked() {
                        fill.angle_deg = 0.0;
                        fill_changed = true;
                    }
                    if ui.small_button("D").on_hover_text("Diagonal 45°").clicked() {
                        fill.angle_deg = 45.0;
                        fill_changed = true;
                    }
                    if ui.small_button("V").on_hover_text("Vertical 90°").clicked() {
                        fill.angle_deg = 90.0;
                        fill_changed = true;
                    }
                }
            });

            if fill.use_gradient && !is_sticker_mode {
                fill_changed |= ui
                    .add(
                        egui::Slider::new(&mut fill.angle_deg, 0.0..=180.0)
                            .text("°")
                            .step_by(1.0),
                    )
                    .changed();
            }

            if fill_changed {
                if let Some(si) = sticker_idx {
                    let st = &mut self.project.stickers[si];
                    st.use_gradient = fill.use_gradient;
                    st.color = fill.color_start;
                    st.color_end = fill.color_end;
                } else if let Some(tidx) = target_text_idx {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.fill = fill.clone();
                        }
                    } else if let Some(t) = self.project.texts.get_mut(tidx) {
                        t.fill = fill.clone();
                    }
                }
                self.mark_edit(&edit_label);
            }

            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("Gradients ({})", visible_presets.len()))
                        .size(11.0)
                        .weak(),
                );
                if let Some(si) = sticker_idx {
                    let target_name = self.project.stickers[si].name.as_str();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("[{target_name}]"))
                                .size(10.5)
                                .color(egui::Color32::from_rgb(252, 208, 92)),
                        );
                    });
                } else if !self.sync_all_text_style {
                    let target_name = target_text_idx
                        .and_then(|i| self.project.texts.get(i))
                        .map(|t| t.name.as_str())
                        .unwrap_or("Text");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("[{target_name}]"))
                                .size(10.5)
                                .color(egui::Color32::from_rgb(130, 195, 255)),
                        );
                    });
                }
            });
            ui.add_space(2.0);

            // Category Filter Pills
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                let pill = |ui: &mut egui::Ui, label: &str, active: bool| -> bool {
                    let btn = egui::Button::new(
                        egui::RichText::new(label).size(10.0).color(if active {
                            egui::Color32::WHITE
                        } else {
                            egui::Color32::from_rgb(202, 206, 214)
                        }),
                    )
                    .fill(if active {
                        egui::Color32::from_rgb(45, 123, 214)
                    } else {
                        egui::Color32::from_rgb(50, 50, 54)
                    })
                    .corner_radius(3.0)
                    .small();
                    ui.add(btn).clicked()
                };

                if pill(ui, "All", self.gradient_cat_filter.is_none()) {
                    self.gradient_cat_filter = None;
                }
                for &cat in GradientCategory::ALL {
                    if pill(ui, cat.label(), self.gradient_cat_filter == Some(cat)) {
                        self.gradient_cat_filter = Some(cat);
                    }
                }
            });

            ui.add_space(4.0);

            // Scrollable 4-column Smooth 20-step Gradient Swatch Grid (72 presets)
            let mut clicked_preset: Option<GradientPreset> = None;
            egui::ScrollArea::vertical()
                .id_salt("pdn_palette_scroll")
                .max_height(215.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let cols = 4usize;
                    let gap = 3.0_f32;
                    let avail_w = (ui.available_width() - 6.0).max(100.0);
                    let tile_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32)
                        .floor()
                        .max(24.0);
                    let tile_h = 20.0_f32;

                    egui::Grid::new("pdn_palette_grid")
                        .num_columns(cols)
                        .spacing([gap, gap])
                        .min_col_width(tile_w)
                        .max_col_width(tile_w)
                        .show(ui, |ui| {
                            for (i, gp) in visible_presets.iter().enumerate() {
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(tile_w, tile_h),
                                    egui::Sense::click(),
                                );
                                let steps = 20;
                                let sw = rect.width() / steps as f32;
                                for s in 0..steps {
                                    let frac = s as f32 / (steps - 1) as f32;
                                    let rgb = match gp.mid {
                                        Some(m) if frac < 0.5 => {
                                            lerp_rgb(gp.start, m, frac * 2.0)
                                        }
                                        Some(m) => lerp_rgb(m, gp.end, (frac - 0.5) * 2.0),
                                        None => lerp_rgb(gp.start, gp.end, frac),
                                    };
                                    let r = egui::Rect::from_min_max(
                                        egui::pos2(rect.left() + s as f32 * sw, rect.top()),
                                        egui::pos2(
                                            (rect.left() + (s + 1) as f32 * sw + 0.5)
                                                .min(rect.right()),
                                            rect.bottom(),
                                        ),
                                    );
                                    ui.painter().rect_filled(
                                        r,
                                        0.0,
                                        egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                                    );
                                }

                                let is_active = fill.use_gradient
                                    && fill.color_start == gp.start
                                    && fill.color_end == gp.end
                                    && (is_sticker_mode
                                        || (fill.color_mid == gp.mid
                                            && (fill.angle_deg - gp.angle_deg).abs() < 1.0));

                                if is_active {
                                    ui.painter().rect_stroke(
                                        rect,
                                        1.5,
                                        egui::Stroke::new(
                                            2.0_f32,
                                            egui::Color32::from_rgb(80, 175, 255),
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    ui.painter().rect_stroke(
                                        rect.shrink(1.5),
                                        1.0,
                                        egui::Stroke::new(1.0_f32, egui::Color32::WHITE),
                                        egui::StrokeKind::Inside,
                                    );
                                } else {
                                    ui.painter().rect_stroke(
                                        rect,
                                        1.5,
                                        egui::Stroke::new(
                                            if resp.hovered() { 1.5_f32 } else { 0.8_f32 },
                                            if resp.hovered() {
                                                egui::Color32::WHITE
                                            } else {
                                                egui::Color32::from_rgb(24, 24, 24)
                                            },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                }

                                let tip = format!("{} ({:.0}°)", gp.name, gp.angle_deg);
                                if resp.on_hover_text(tip).clicked() {
                                    clicked_preset = Some(**gp);
                                }
                                if i % cols == cols - 1 {
                                    ui.end_row();
                                }
                            }
                        });
                });

            if let Some(gp) = clicked_preset {
                if let Some(si) = sticker_idx {
                    let st = &mut self.project.stickers[si];
                    st.use_gradient = true;
                    st.color = gp.start;
                    st.color_end = gp.end;
                    self.mark_edit(&format!("Sticker Gradient: {}", gp.name));
                    self.set_status(format!("Sticker gradient: {}", gp.name), false);
                } else if let Some(tidx) = target_text_idx {
                    let apply_to = |t: &mut TextLayer| {
                        t.fill.use_gradient = true;
                        t.fill.color_start = gp.start;
                        t.fill.color_mid = gp.mid;
                        t.fill.color_end = gp.end;
                        t.fill.angle_deg = gp.angle_deg;
                    };
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            apply_to(t);
                        }
                    } else if let Some(t) = self.project.texts.get_mut(tidx) {
                        apply_to(t);
                    }
                    self.mark_edit(&format!("Gradient: {}", gp.name));
                    self.set_status(
                        format!("Gradient: {} ({:.0}°)", gp.name, gp.angle_deg),
                        false,
                    );
                }
            }
        });
    }

    /// Right-Top Paint.NET × Figma Pro 3-Tab Inspector (`Layer` | `Scene & FX` | `Stickers`)
    fn ui_pdn_effects_window(&mut self, ui: &mut egui::Ui) {
        pdn_utility_box(ui, "Inspector", |ui| {
            // 3-Pill Studio Tab Bar
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let layer_icon = match self.selected_layer {
                    SelectedLayerKind::Sticker(_) => Icon::Sticker,
                    SelectedLayerKind::Overlay(_) => Icon::Overlay,
                    _ => Icon::Text,
                };
                if icons::pill_tab(
                    ui,
                    layer_icon,
                    "Layer",
                    self.inspector_tab == InspectorTab::Layer,
                )
                .clicked()
                {
                    self.inspector_tab = InspectorTab::Layer;
                }
                if icons::pill_tab(
                    ui,
                    Icon::SunRays,
                    "Scene & FX",
                    self.inspector_tab == InspectorTab::SceneFx,
                )
                .clicked()
                {
                    self.inspector_tab = InspectorTab::SceneFx;
                }
                if icons::pill_tab(
                    ui,
                    Icon::Sticker,
                    "Stickers",
                    self.inspector_tab == InspectorTab::Stickers,
                )
                .clicked()
                {
                    self.inspector_tab = InspectorTab::Stickers;
                }
            });

            ui.add_space(6.0);

            match self.inspector_tab {
                InspectorTab::Layer => self.ui_inspector_layer_tab(ui),
                InspectorTab::SceneFx => self.ui_inspector_scene_fx_tab(ui),
                InspectorTab::Stickers => self.ui_inspector_stickers_tab(ui),
            }
        });
    }

    fn ui_inspector_layer_tab(&mut self, ui: &mut egui::Ui) {
        match self.selected_layer {
            SelectedLayerKind::Sticker(st_id) => {
                self.ui_inspector_sticker_controls(ui, st_id);
                return;
            }
            SelectedLayerKind::Overlay(ov_id) => {
                self.ui_inspector_overlay_controls(ui, ov_id);
                return;
            }
            _ => {}
        }

        // Text Layer Inspector (default when Text, BorderFrame, or Background is selected)
        let Some(tidx) = self.active_text_index() else {
            ui.label(
                egui::RichText::new("No text layers yet. Add one from Stickers or Layers.")
                    .size(11.5)
                    .weak(),
            );
            return;
        };

        // Quick-edit boxes for 2..4 text layers (e.g. "AI" / "CHEATER?" / "Opus 5.6")
        let show_quick_multi = self.project.texts.len() >= 2
            && self.project.texts.len() <= 4
            && self.project.texts[1].name != "Subtitle";

        if show_quick_multi {
            let mut focus_id: Option<u64> = None;
            let mut edited = false;
            for i in 0..self.project.texts.len() {
                let is_sel = i == tidx;
                let lbl = self.project.texts[i].name.clone();
                let tid = self.project.texts[i].id;
                ui.horizontal(|ui| {
                    let lbl_rt = egui::RichText::new(format!("{lbl}:"))
                        .size(11.5)
                        .color(if is_sel {
                            egui::Color32::from_rgb(130, 196, 255)
                        } else {
                            egui::Color32::from_rgb(190, 195, 205)
                        });
                    if ui.selectable_label(is_sel, lbl_rt).clicked() {
                        focus_id = Some(tid);
                    }
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.project.texts[i].text)
                            .desired_width(f32::INFINITY)
                            .hint_text("Enter text..."),
                    );
                    if resp.gained_focus() {
                        focus_id = Some(tid);
                    }
                    if resp.changed() {
                        self.project.texts[i].visible =
                            !self.project.texts[i].text.trim().is_empty();
                        edited = true;
                    }
                });
            }
            if let Some(id) = focus_id {
                self.selected_layer = SelectedLayerKind::Text(id);
            }
            if edited {
                self.mark_edit("Edit Text");
            }
        } else {
            let layer_label = self.project.texts[tidx].name.clone();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(format!("{layer_label}:")).size(11.5));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.project.texts[tidx].text)
                            .desired_width(f32::INFINITY)
                            .hint_text("Enter text..."),
                    )
                    .changed()
                {
                    self.project.texts[tidx].visible =
                        !self.project.texts[tidx].text.trim().is_empty();
                    self.mark_edit("Edit Text");
                }
            });

            if tidx == 0
                && self.project.texts.len() >= 2
                && self.project.texts[1].name == "Subtitle"
            {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Sub: ").size(11.5));
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.project.texts[1].text)
                                .desired_width(f32::INFINITY)
                                .hint_text("(optional subtitle)"),
                        )
                        .changed()
                    {
                        let has_sub = !self.project.texts[1].text.trim().is_empty();
                        self.project.texts[1].visible = has_sub;
                        self.project.texts[0].y = if has_sub { 0.47 } else { 0.50 };
                        self.mark_edit("Edit Subtitle");
                    }
                });
            }
        }

        ui.add_space(3.0);

        // Font Picker (with live search) right at top of Layer tab!
        let cur_font = self.project.texts[tidx].font_name.clone();
        let mut picked_font: Option<String> = None;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Font:").size(11.5).weak());
            let combo_w = (ui.available_width() - 4.0).max(140.0);
            egui::ComboBox::from_id_salt("inspector_font_combo")
                .selected_text(&cur_font)
                .width(combo_w)
                .show_ui(ui, |ui| {
                    ui.text_edit_singleline(&mut self.font_search)
                        .on_hover_text("Filter fonts...");
                    ui.separator();
                    let needle = self.font_search.to_lowercase();
                    for entry in &self.fonts.entries {
                        if !needle.is_empty()
                            && !entry.display_name.to_lowercase().contains(&needle)
                        {
                            continue;
                        }
                        let prefix = if entry.is_user_font { "★ " } else { "" };
                        let label = format!("{prefix}{}", entry.display_name);
                        if ui
                            .selectable_label(cur_font == entry.display_name, label)
                            .clicked()
                        {
                            picked_font = Some(entry.display_name.clone());
                        }
                    }
                });
        });
        if let Some(new_font) = picked_font {
            if self.sync_all_text_style {
                for t in &mut self.project.texts {
                    t.font_name = new_font.clone();
                }
            } else if let Some(t) = self.project.texts.get_mut(tidx) {
                t.font_name = new_font;
            }
            self.mark_edit("Change Font");
        }

        // Size slider
        if ui
            .add(
                egui::Slider::new(&mut self.project.texts[tidx].font_size, 24.0..=460.0)
                    .text("Size px"),
            )
            .changed()
        {
            self.mark_edit("Text Size");
        }

        // Align (L/C/R) + CAPS + Lock
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(egui::RichText::new("Align:").size(11.0).weak());
            let cur = self.project.texts[tidx].align;
            for (a, lbl) in [
                (TextAlign::Left, "L"),
                (TextAlign::Center, "C"),
                (TextAlign::Right, "R"),
            ] {
                if ui.selectable_label(cur == a, lbl).clicked() {
                    self.project.texts[tidx].align = a;
                    self.mark_edit("Text Align");
                }
            }
            ui.separator();
            let mut caps = self.project.texts[tidx].uppercase;
            if ui
                .checkbox(&mut caps, "CAPS")
                .on_hover_text("Auto-uppercase display text")
                .changed()
            {
                self.project.texts[tidx].uppercase = caps;
                self.mark_edit("Toggle CAPS");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let locked = self.project.texts[tidx].locked;
                if icons::icon_button(
                    ui,
                    if locked { Icon::Lock } else { Icon::Unlock },
                    21.0,
                    locked,
                    if locked {
                        "Unlock layer"
                    } else {
                        "Lock layer (prevents accidental move/delete)"
                    },
                )
                .clicked()
                {
                    self.project.texts[tidx].locked = !locked;
                    self.mark_edit("Toggle Lock");
                }
            });
        });

        // ── 3D Typography ─────────────────────────────────────────────────────
        ui.add_space(4.0);
        icons::section_header(
            ui,
            Icon::Cube3d,
            "3D Typography",
            egui::Color32::from_rgb(248, 198, 86),
        );
        ui.horizontal(|ui| {
            let mut ext = self.project.texts[tidx].extrude_enabled;
            if ui.checkbox(&mut ext, "3D Extrude").changed() {
                self.project.texts[tidx].extrude_enabled = ext;
                self.mark_edit("Toggle 3D Extrude");
            }
            let mut bv = self.project.texts[tidx].bevel_enabled;
            if ui.checkbox(&mut bv, "Bevel Rim").changed() {
                self.project.texts[tidx].bevel_enabled = bv;
                self.mark_edit("Toggle Bevel");
            }
        });
        if self.project.texts[tidx].extrude_enabled {
            if ui
                .add(
                    egui::Slider::new(&mut self.project.texts[tidx].extrude_depth, 1.0..=55.0)
                        .text("Depth"),
                )
                .changed()
            {
                self.mark_edit("3D Depth");
            }
            if ui
                .add(
                    egui::Slider::new(
                        &mut self.project.texts[tidx].extrude_angle_deg,
                        -180.0..=180.0,
                    )
                    .text("Angle °"),
                )
                .changed()
            {
                self.mark_edit("3D Angle");
            }
            ui.horizontal(|ui| {
                if ui
                    .checkbox(&mut self.project.texts[tidx].extrude_auto_color, "Auto 3D Color")
                    .changed()
                {
                    self.mark_edit("Auto 3D Color");
                }
                if !self.project.texts[tidx].extrude_auto_color {
                    ui.label(egui::RichText::new("Top:").size(10.5));
                    if ui
                        .color_edit_button_srgb(&mut self.project.texts[tidx].extrude_color_top)
                        .changed()
                    {
                        self.mark_edit("3D Top Color");
                    }
                    ui.label(egui::RichText::new("Back:").size(10.5));
                    if ui
                        .color_edit_button_srgb(&mut self.project.texts[tidx].extrude_color_bottom)
                        .changed()
                    {
                        self.mark_edit("3D Back Color");
                    }
                }
            });
        }
        if self.project.texts[tidx].bevel_enabled {
            if ui
                .add(
                    egui::Slider::new(&mut self.project.texts[tidx].bevel_strength, 0.0..=1.0)
                        .text("Bevel Rim"),
                )
                .changed()
            {
                self.mark_edit("Bevel Rim");
            }
        }
        if ui
            .add(
                egui::Slider::new(&mut self.project.texts[tidx].metallic_sheen, 0.0..=1.0)
                    .text("Metallic Sheen"),
            )
            .changed()
        {
            self.mark_edit("Metallic Sheen");
        }
        if ui
            .add(
                egui::Slider::new(&mut self.project.texts[tidx].tilt_pitch_deg, -35.0..=35.0)
                    .text("3D Pitch °"),
            )
            .changed()
        {
            self.mark_edit("3D Pitch");
        }
        if ui
            .add(
                egui::Slider::new(&mut self.project.texts[tidx].tilt_yaw_deg, -35.0..=35.0)
                    .text("3D Yaw °"),
            )
            .changed()
        {
            self.mark_edit("3D Yaw");
        }

        // ── Warp & Shape ──────────────────────────────────────────────────────
        ui.add_space(4.0);
        icons::section_header(
            ui,
            Icon::Sliders,
            "Warp & Shape",
            egui::Color32::from_rgb(94, 210, 255),
        );
        if ui
            .add(
                egui::Slider::new(&mut self.project.texts[tidx].arc_bend, -1.0..=1.0)
                    .text("Arc Curve"),
            )
            .changed()
        {
            self.mark_edit("Arc Curve");
        }
        if ui
            .add(
                egui::Slider::new(&mut self.project.texts[tidx].skew_deg, -25.0..=25.0)
                    .text("Italic Skew °"),
            )
            .changed()
        {
            self.mark_edit("Italic Skew");
        }
        if ui
            .add(
                egui::Slider::new(&mut self.project.texts[tidx].rotation_deg, -45.0..=45.0)
                    .clamping(egui::SliderClamping::Never)
                    .text("Rotation °"),
            )
            .changed()
        {
            self.mark_edit("Text Rotation");
        }
        if ui
            .add(
                egui::Slider::new(&mut self.project.texts[tidx].letter_spacing, -18.0..=24.0)
                    .text("Letter Space"),
            )
            .changed()
        {
            self.mark_edit("Letter Space");
        }

        // ── Glow, Outline & Shadow ────────────────────────────────────────────
        ui.add_space(4.0);
        icons::section_header(
            ui,
            Icon::SunRays,
            "Glow, Outline & Shadow",
            egui::Color32::from_rgb(186, 134, 255),
        );

        // Glow
        let mut gl = self.project.texts[tidx].glow_enabled;
        if ui.checkbox(&mut gl, "Glow").changed() {
            if self.sync_all_text_style {
                for t in &mut self.project.texts {
                    t.glow_enabled = gl;
                }
            } else {
                self.project.texts[tidx].glow_enabled = gl;
            }
            self.mark_edit("Toggle Glow");
        }
        if self.project.texts[tidx].glow_enabled {
            let mut gm = self.project.texts[tidx].glow_match_text;
            let mut gc = self.project.texts[tidx].glow_color;
            let mut gi = self.project.texts[tidx].glow_intensity;
            let mut gr = self.project.texts[tidx].glow_radius;
            ui.horizontal(|ui| {
                if ui.checkbox(&mut gm, "Match Text").changed() {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.glow_match_text = gm;
                        }
                    } else {
                        self.project.texts[tidx].glow_match_text = gm;
                    }
                    self.mark_edit("Glow Match Text");
                }
                if !gm {
                    ui.label(egui::RichText::new("Color:").size(11.0));
                    if ui.color_edit_button_srgb(&mut gc).changed() {
                        if self.sync_all_text_style {
                            for t in &mut self.project.texts {
                                t.glow_color = gc;
                            }
                        } else {
                            self.project.texts[tidx].glow_color = gc;
                        }
                        self.mark_edit("Glow Color");
                    }
                }
            });
            if ui
                .add(egui::Slider::new(&mut gi, 0.0..=1.5).text("Glow Strength"))
                .changed()
            {
                if self.sync_all_text_style {
                    for t in &mut self.project.texts {
                        t.glow_intensity = gi;
                    }
                } else {
                    self.project.texts[tidx].glow_intensity = gi;
                }
                self.mark_edit("Text Glow");
            }
            if ui
                .add(egui::Slider::new(&mut gr, 1.0..=40.0).text("Glow Size"))
                .changed()
            {
                if self.sync_all_text_style {
                    for t in &mut self.project.texts {
                        t.glow_radius = gr;
                    }
                } else {
                    self.project.texts[tidx].glow_radius = gr;
                }
                self.mark_edit("Glow Radius");
            }
        }

        // Inner Outline
        let mut ol = self.project.texts[tidx].outline_enabled;
        ui.horizontal(|ui| {
            if ui.checkbox(&mut ol, "Inner Outline").changed() {
                if self.sync_all_text_style {
                    for t in &mut self.project.texts {
                        t.outline_enabled = ol;
                    }
                } else {
                    self.project.texts[tidx].outline_enabled = ol;
                }
                self.mark_edit("Toggle Outline");
            }
            if ol {
                let mut oc = self.project.texts[tidx].outline_color;
                if ui.color_edit_button_srgb(&mut oc).changed() {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.outline_color = oc;
                        }
                    } else {
                        self.project.texts[tidx].outline_color = oc;
                    }
                    self.mark_edit("Outline Color");
                }
            }
        });
        if self.project.texts[tidx].outline_enabled {
            let mut ow = self.project.texts[tidx].outline_width;
            if ui
                .add(egui::Slider::new(&mut ow, 1.0..=24.0).text("Outline Width"))
                .changed()
            {
                if self.sync_all_text_style {
                    for t in &mut self.project.texts {
                        t.outline_width = ow;
                    }
                } else {
                    self.project.texts[tidx].outline_width = ow;
                }
                self.mark_edit("Outline Width");
            }
        }

        // Double Outer Stroke
        let mut ool = self.project.texts[tidx].outer_stroke_enabled;
        ui.horizontal(|ui| {
            if ui.checkbox(&mut ool, "Double Outer Stroke").changed() {
                if self.sync_all_text_style {
                    for t in &mut self.project.texts {
                        t.outer_stroke_enabled = ool;
                    }
                } else {
                    self.project.texts[tidx].outer_stroke_enabled = ool;
                }
                self.mark_edit("Toggle Double Stroke");
            }
            if ool {
                let mut ooc = self.project.texts[tidx].outer_stroke_color;
                if ui.color_edit_button_srgb(&mut ooc).changed() {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.outer_stroke_color = ooc;
                        }
                    } else {
                        self.project.texts[tidx].outer_stroke_color = ooc;
                    }
                    self.mark_edit("Outer Stroke Color");
                }
            }
        });
        if self.project.texts[tidx].outer_stroke_enabled {
            let mut oow = self.project.texts[tidx].outer_stroke_width;
            if ui
                .add(egui::Slider::new(&mut oow, 1.0..=28.0).text("Outer Width"))
                .changed()
            {
                if self.sync_all_text_style {
                    for t in &mut self.project.texts {
                        t.outer_stroke_width = oow;
                    }
                } else {
                    self.project.texts[tidx].outer_stroke_width = oow;
                }
                self.mark_edit("Outer Stroke Width");
            }
        }

        // Drop Shadow
        let mut sh = self.project.texts[tidx].shadow_enabled;
        if ui.checkbox(&mut sh, "Drop Shadow").changed() {
            if self.sync_all_text_style {
                for t in &mut self.project.texts {
                    t.shadow_enabled = sh;
                }
            } else {
                self.project.texts[tidx].shadow_enabled = sh;
            }
            self.mark_edit("Toggle Shadow");
        }
        if self.project.texts[tidx].shadow_enabled {
            let mut sop = self.project.texts[tidx].shadow_opacity;
            let mut sbl = self.project.texts[tidx].shadow_blur;
            let mut soy = self.project.texts[tidx].shadow_offset_y;
            if ui
                .add(egui::Slider::new(&mut sop, 0.0..=1.0).text("Shadow Opacity"))
                .changed()
            {
                if self.sync_all_text_style {
                    for t in &mut self.project.texts {
                        t.shadow_opacity = sop;
                    }
                } else {
                    self.project.texts[tidx].shadow_opacity = sop;
                }
                self.mark_edit("Shadow Opacity");
            }
            if ui
                .add(egui::Slider::new(&mut sbl, 0.0..=40.0).text("Shadow Blur"))
                .changed()
            {
                if self.sync_all_text_style {
                    for t in &mut self.project.texts {
                        t.shadow_blur = sbl;
                    }
                } else {
                    self.project.texts[tidx].shadow_blur = sbl;
                }
                self.mark_edit("Shadow Blur");
            }
            if ui
                .add(egui::Slider::new(&mut soy, -30.0..=40.0).text("Shadow Offset Y"))
                .changed()
            {
                if self.sync_all_text_style {
                    for t in &mut self.project.texts {
                        t.shadow_offset_y = soy;
                    }
                } else {
                    self.project.texts[tidx].shadow_offset_y = soy;
                }
                self.mark_edit("Shadow Offset Y");
            }
        }

        // ── Nametag / Badge Plate ─────────────────────────────────────────────
        ui.add_space(4.0);
        icons::section_header(
            ui,
            Icon::Nametag,
            "Nametag / Badge Plate",
            egui::Color32::from_rgb(108, 178, 255),
        );
        let mut bx = self.project.texts[tidx].bg_box_enabled;
        ui.horizontal(|ui| {
            if ui.checkbox(&mut bx, "Enable Plate").changed() {
                self.project.texts[tidx].bg_box_enabled = bx;
                self.mark_edit("Toggle Nametag Plate");
            }
            if bx {
                if ui
                    .color_edit_button_srgb(&mut self.project.texts[tidx].bg_box_color)
                    .changed()
                {
                    self.mark_edit("Plate Color");
                }
            }
        });
        if self.project.texts[tidx].bg_box_enabled {
            let mut changed_box = false;
            changed_box |= ui
                .add(
                    egui::Slider::new(&mut self.project.texts[tidx].bg_box_opacity, 0.0..=1.0)
                        .text("Plate Opacity"),
                )
                .changed();
            changed_box |= ui
                .add(
                    egui::Slider::new(&mut self.project.texts[tidx].bg_box_pad_x, 0.0..=80.0)
                        .text("Pad X"),
                )
                .changed();
            changed_box |= ui
                .add(
                    egui::Slider::new(&mut self.project.texts[tidx].bg_box_pad_y, 0.0..=50.0)
                        .text("Pad Y"),
                )
                .changed();
            changed_box |= ui
                .add(
                    egui::Slider::new(&mut self.project.texts[tidx].bg_box_radius, 0.0..=40.0)
                        .text("Corners"),
                )
                .changed();
            if changed_box {
                self.mark_edit("Nametag Plate");
            }
        }
    }

    fn ui_inspector_sticker_controls(&mut self, ui: &mut egui::Ui, st_id: u64) {
        let Some(st_idx) = self.project.stickers.iter().position(|s| s.id == st_id) else {
            return;
        };

        let mut c = false;
        let mut edit_lbl = "Edit Sticker";

        // Header + Lock toggle
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&self.project.stickers[st_idx].name)
                    .strong()
                    .size(12.5)
                    .color(egui::Color32::from_rgb(252, 208, 92)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let locked = self.project.stickers[st_idx].locked;
                if icons::icon_button(
                    ui,
                    if locked { Icon::Lock } else { Icon::Unlock },
                    21.0,
                    locked,
                    if locked {
                        "Unlock sticker"
                    } else {
                        "Lock sticker"
                    },
                )
                .clicked()
                {
                    self.project.stickers[st_idx].locked = !locked;
                    c = true;
                    edit_lbl = "Toggle Lock";
                }
            });
        });

        // Live Sticker Kind Switcher Grid (5x2 icons)
        ui.add_space(3.0);
        icons::section_header(
            ui,
            Icon::Sticker,
            "Sticker Shape",
            egui::Color32::from_rgb(252, 208, 92),
        );
        let gap = 4.0_f32;
        let cols = 5usize;
        let cell_sz = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32)
            .floor()
            .clamp(28.0, 44.0);
        egui::Grid::new("sticker_kind_picker_grid")
            .num_columns(cols)
            .spacing([gap, gap])
            .show(ui, |ui| {
                for (i, &kind) in StickerKind::ALL.iter().enumerate() {
                    let active = self.project.stickers[st_idx].kind == kind;
                    if icons::icon_button(
                        ui,
                        sticker_kind_to_icon(kind),
                        cell_sz,
                        active,
                        kind.label(),
                    )
                    .clicked()
                    {
                        let old_default = self.project.stickers[st_idx].kind.label();
                        if self.project.stickers[st_idx].name == old_default {
                            self.project.stickers[st_idx].name = kind.label().to_string();
                        }
                        self.project.stickers[st_idx].kind = kind;
                        c = true;
                        edit_lbl = "Sticker Kind";
                    }
                    if (i + 1) % cols == 0 {
                        ui.end_row();
                    }
                }
            });

        // Color & Gradient
        ui.add_space(4.0);
        icons::section_header(
            ui,
            Icon::Styles,
            "Color & Gradient",
            egui::Color32::from_rgb(96, 180, 255),
        );
        {
            let st = &mut self.project.stickers[st_idx];
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Color:").size(11.0));
                c |= ui.color_edit_button_srgb(&mut st.color).changed();
                c |= ui.checkbox(&mut st.use_gradient, "Gradient").changed();
                if st.use_gradient {
                    ui.label(egui::RichText::new("End:").size(11.0));
                    c |= ui.color_edit_button_srgb(&mut st.color_end).changed();
                }
            });
        }

        // Transform
        ui.add_space(4.0);
        icons::section_header(
            ui,
            Icon::Sliders,
            "Transform & Shape",
            egui::Color32::from_rgb(94, 210, 255),
        );
        {
            let st = &mut self.project.stickers[st_idx];
            c |= ui
                .add(egui::Slider::new(&mut st.scale, 0.05..=1.20).text("Scale"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut st.rotation_deg, -180.0..=180.0).text("Rotation °"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut st.thickness, 0.30..=2.00).text("Thickness"))
                .changed();
            if matches!(st.kind, StickerKind::CurvedArrow | StickerKind::WindSwoosh) {
                c |= ui
                    .add(egui::Slider::new(&mut st.curve, -1.0..=1.0).text("Curve"))
                    .changed();
            }
            ui.horizontal(|ui| {
                c |= ui.checkbox(&mut st.flip_x, "Flip X").changed();
                c |= ui.checkbox(&mut st.locked, "Lock Layer").changed();
            });
        }

        // Outline, Glow & Shadow
        ui.add_space(4.0);
        icons::section_header(
            ui,
            Icon::SunRays,
            "Outline, Glow & Shadow",
            egui::Color32::from_rgb(186, 134, 255),
        );
        {
            let st = &mut self.project.stickers[st_idx];
            ui.horizontal(|ui| {
                c |= ui.checkbox(&mut st.outline_enabled, "Outline").changed();
                if st.outline_enabled {
                    c |= ui.color_edit_button_srgb(&mut st.outline_color).changed();
                }
            });
            if st.outline_enabled {
                c |= ui
                    .add(egui::Slider::new(&mut st.outline_width, 1.0..=24.0).text("Outline Width"))
                    .changed();
            }

            ui.horizontal(|ui| {
                c |= ui.checkbox(&mut st.glow_enabled, "Glow").changed();
                if st.glow_enabled {
                    c |= ui.color_edit_button_srgb(&mut st.glow_color).changed();
                }
            });
            if st.glow_enabled {
                c |= ui
                    .add(egui::Slider::new(&mut st.glow_radius, 2.0..=48.0).text("Glow Size"))
                    .changed();
                c |= ui
                    .add(egui::Slider::new(&mut st.glow_intensity, 0.0..=1.8).text("Glow Power"))
                    .changed();
            }

            c |= ui
                .checkbox(&mut st.shadow_enabled, "Drop Shadow")
                .changed();
            if st.shadow_enabled {
                c |= ui
                    .add(egui::Slider::new(&mut st.shadow_blur, 0.0..=40.0).text("Shadow Blur"))
                    .changed();
                c |= ui
                    .add(egui::Slider::new(&mut st.shadow_opacity, 0.0..=1.0).text("Shadow Alpha"))
                    .changed();
            }
        }

        if c {
            self.mark_edit(edit_lbl);
        }
    }

    fn ui_inspector_overlay_controls(&mut self, ui: &mut egui::Ui, ov_id: u64) {
        let Some(ov_idx) = self.project.overlays.iter().position(|o| o.id == ov_id) else {
            return;
        };

        let mut c = false;

        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&self.project.overlays[ov_idx].name)
                    .strong()
                    .size(12.5)
                    .color(egui::Color32::from_rgb(130, 198, 255)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let locked = self.project.overlays[ov_idx].locked;
                if icons::icon_button(
                    ui,
                    if locked { Icon::Lock } else { Icon::Unlock },
                    21.0,
                    locked,
                    if locked {
                        "Unlock overlay"
                    } else {
                        "Lock overlay"
                    },
                )
                .clicked()
                {
                    self.project.overlays[ov_idx].locked = !locked;
                    c = true;
                }
            });
        });

        let ov = &mut self.project.overlays[ov_idx];

        // Magic Auto-Cutout & Cutout Border
        ui.add_space(3.0);
        icons::section_header(
            ui,
            Icon::SparkleMagic,
            "Magic Cutout & Border",
            egui::Color32::from_rgb(252, 208, 92),
        );
        c |= ui
            .checkbox(&mut ov.remove_bg_enabled, "Remove BG (Magic Auto-Cutout)")
            .on_hover_text("Automatically floods & removes solid/gradient backgrounds from image edges")
            .changed();
        if ov.remove_bg_enabled {
            c |= ui
                .add(egui::Slider::new(&mut ov.remove_bg_tolerance, 0.02..=0.60).text("Tolerance"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut ov.remove_bg_feather, 0.0..=0.35).text("Feather"))
                .changed();
        }
        ui.horizontal(|ui| {
            c |= ui
                .checkbox(&mut ov.stroke_enabled, "Cutout Border")
                .on_hover_text("Classic white/colored YouTube cutout border around subject")
                .changed();
            if ov.stroke_enabled {
                c |= ui.color_edit_button_srgb(&mut ov.stroke_color).changed();
            }
        });
        if ov.stroke_enabled {
            c |= ui
                .add(egui::Slider::new(&mut ov.stroke_width, 1.0..=32.0).text("Border Width"))
                .changed();
        }

        // Transform & 3D
        ui.add_space(4.0);
        icons::section_header(
            ui,
            Icon::Cube3d,
            "Transform & 3D",
            egui::Color32::from_rgb(94, 210, 255),
        );
        c |= ui
            .add(egui::Slider::new(&mut ov.scale, 0.05..=2.0).text("Scale"))
            .changed();
        ui.horizontal(|ui| {
            c |= ui.checkbox(&mut ov.flip_x, "Flip X").changed();
            c |= ui.checkbox(&mut ov.locked, "Lock Layer").changed();
        });
        c |= ui
            .add(egui::Slider::new(&mut ov.rotation_deg, -180.0..=180.0).text("Roll °"))
            .changed();
        c |= ui
            .add(egui::Slider::new(&mut ov.tilt_yaw_deg, -45.0..=45.0).text("3D Yaw °"))
            .changed();
        c |= ui
            .add(egui::Slider::new(&mut ov.tilt_pitch_deg, -45.0..=45.0).text("3D Pitch °"))
            .changed();

        // Rim Glow & Shadow
        ui.add_space(4.0);
        icons::section_header(
            ui,
            Icon::SunRays,
            "Rim Glow & Shadow",
            egui::Color32::from_rgb(248, 178, 86),
        );
        ui.horizontal(|ui| {
            c |= ui.checkbox(&mut ov.glow_enabled, "Rim Glow").changed();
            if ov.glow_enabled {
                c |= ui.color_edit_button_srgb(&mut ov.glow_color).changed();
            }
        });
        if ov.glow_enabled {
            c |= ui
                .add(egui::Slider::new(&mut ov.glow_radius, 2.0..=45.0).text("Glow Size"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut ov.glow_intensity, 0.0..=1.8).text("Glow Power"))
                .changed();
        }
        c |= ui
            .checkbox(&mut ov.shadow_enabled, "Drop Shadow")
            .changed();
        if ov.shadow_enabled {
            c |= ui
                .add(egui::Slider::new(&mut ov.shadow_blur, 0.0..=45.0).text("Shadow Blur"))
                .changed();
            c |= ui
                .add(egui::Slider::new(&mut ov.shadow_opacity, 0.0..=1.0).text("Shadow Alpha"))
                .changed();
        }

        // Overlay Color Grade
        ui.add_space(4.0);
        icons::section_header(
            ui,
            Icon::Sliders,
            "Overlay Color Grade",
            egui::Color32::from_rgb(186, 134, 255),
        );
        c |= ui
            .add(egui::Slider::new(&mut ov.brightness, -0.5..=0.5).text("Brightness"))
            .changed();
        c |= ui
            .add(egui::Slider::new(&mut ov.contrast, 0.5..=1.8).text("Contrast"))
            .changed();
        c |= ui
            .add(egui::Slider::new(&mut ov.saturation, 0.0..=2.0).text("Saturation"))
            .changed();

        if c {
            self.mark_edit("Overlay Properties");
        }
    }

    fn ui_inspector_scene_fx_tab(&mut self, ui: &mut egui::Ui) {
        // Top Action Strip: Auto-Enhance + Reset FX
        let gap = 5.0_f32;
        let half_w = ((ui.available_width() - gap) * 0.5).floor().max(80.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if icons::icon_label_button(
                ui,
                Icon::SparkleMagic,
                "Auto-Enhance",
                egui::vec2(half_w, 26.0),
                false,
                true,
                "1-Click Pro Color, Vibrance, Clarity & Bloom Boost",
            )
            .clicked()
            {
                self.commit_history_now(None);
                self.project.apply_auto_enhance();
                self.commit_history_now(Some("Auto-Enhance"));
                self.dirty = true;
                self.set_status("Applied 1-click Auto-Enhance", false);
            }
            if icons::icon_label_button(
                ui,
                Icon::History,
                "Reset FX",
                egui::vec2(half_w, 26.0),
                false,
                false,
                "Reset Lighting, Particles, Post-FX & Color Grade to clean defaults",
            )
            .clicked()
            {
                self.commit_history_now(None);
                self.project.lighting = LightingSettings::default();
                self.project.particles = ParticleSettings::default();
                self.project.post_fx = PostFxSettings::default();
                self.project.grade = crate::model::ColorGradeSettings::default();
                self.commit_history_now(Some("Reset Scene FX"));
                self.dirty = true;
                self.set_status("Reset Scene FX & Color Grade", false);
            }
        });

        // ── Lighting & God Rays ───────────────────────────────────────────────
        ui.add_space(5.0);
        icons::section_header(
            ui,
            Icon::SunRays,
            "Lighting & God Rays",
            egui::Color32::from_rgb(252, 206, 84),
        );
        {
            let l = &mut self.project.lighting;
            let mut lc = false;
            ui.horizontal(|ui| {
                if ui.checkbox(&mut l.rays_enabled, "God Rays").changed() {
                    if l.rays_enabled && l.rays_strength < 0.02 {
                        l.rays_strength = 0.38;
                    }
                    lc = true;
                }
                if l.rays_enabled {
                    lc |= ui.color_edit_button_srgb(&mut l.rays_color).changed();
                }
            });
            if l.rays_enabled {
                lc |= ui
                    .add(egui::Slider::new(&mut l.rays_strength, 0.0..=1.0).text("Strength"))
                    .changed();
                lc |= ui
                    .add(egui::Slider::new(&mut l.rays_count, 4..=24).text("Count"))
                    .changed();
                lc |= ui
                    .add(egui::Slider::new(&mut l.rays_spread, 0.2..=1.5).text("Spread"))
                    .changed();
                lc |= ui
                    .add(egui::Slider::new(&mut l.rays_x, 0.0..=1.0).text("Origin X"))
                    .changed();
                lc |= ui
                    .add(egui::Slider::new(&mut l.rays_y, -0.2..=1.0).text("Origin Y"))
                    .changed();
            }

            if ui
                .checkbox(&mut l.edge_glow_enabled, "VS Dual Edge Glow")
                .changed()
            {
                if l.edge_glow_enabled && l.edge_glow_strength < 0.02 {
                    l.edge_glow_strength = 0.48;
                }
                lc = true;
            }
            if l.edge_glow_enabled {
                lc |= ui
                    .add(egui::Slider::new(&mut l.edge_glow_strength, 0.0..=1.0).text("Strength"))
                    .changed();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Left:").size(11.0));
                    lc |= ui.color_edit_button_srgb(&mut l.edge_left_color).changed();
                    ui.label(egui::RichText::new("Right:").size(11.0));
                    lc |= ui.color_edit_button_srgb(&mut l.edge_right_color).changed();
                });
            }
            if lc {
                self.mark_edit("Scene Lighting");
            }
        }

        // ── Action Particles ──────────────────────────────────────────────────
        ui.add_space(5.0);
        icons::section_header(
            ui,
            Icon::SparkleMagic,
            "Action Particles",
            egui::Color32::from_rgb(94, 218, 255),
        );
        {
            let mut pc = false;
            let cols = 3usize;
            let pgap = 4.0_f32;
            let pw = ((ui.available_width() - pgap * (cols as f32 - 1.0)) / cols as f32)
                .floor()
                .max(66.0);
            egui::Grid::new("particle_kind_grid")
                .num_columns(cols)
                .spacing([pgap, pgap])
                .min_col_width(pw)
                .max_col_width(pw)
                .show(ui, |ui| {
                    for (i, &pk) in ParticleKind::ALL.iter().enumerate() {
                        let active = self.project.particles.kind == pk;
                        let btn = egui::Button::new(
                            egui::RichText::new(pk.label()).size(10.8).color(if active {
                                egui::Color32::WHITE
                            } else {
                                egui::Color32::from_rgb(206, 210, 220)
                            }),
                        )
                        .min_size(egui::vec2(pw, 23.0))
                        .fill(if active {
                            egui::Color32::from_rgb(44, 120, 216)
                        } else {
                            egui::Color32::from_rgb(46, 48, 54)
                        })
                        .corner_radius(4.0);
                        if ui.add(btn).clicked() {
                            self.project.particles.kind = pk;
                            pc = true;
                        }
                        if (i + 1) % cols == 0 {
                            ui.end_row();
                        }
                    }
                });

            if self.project.particles.kind != ParticleKind::None {
                let pt = &mut self.project.particles;
                ui.add_space(3.0);
                pc |= ui
                    .add(egui::Slider::new(&mut pt.density, 0.0..=1.0).text("Density"))
                    .changed();
                pc |= ui
                    .add(egui::Slider::new(&mut pt.intensity, 0.0..=1.0).text("Intensity"))
                    .changed();
                pc |= ui
                    .add(egui::Slider::new(&mut pt.scale, 0.4..=2.0).text("Scale"))
                    .changed();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Col:").size(10.5));
                    pc |= ui.color_edit_button_srgb(&mut pt.color).changed();
                    ui.label(egui::RichText::new("Alt:").size(10.5));
                    pc |= ui.color_edit_button_srgb(&mut pt.color_alt).changed();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::icon_label_button(
                            ui,
                            Icon::Dice,
                            "Seed",
                            egui::vec2(0.0, 21.0),
                            false,
                            false,
                            "Randomize particle pattern seed",
                        )
                        .clicked()
                        {
                            pt.seed = pt.seed.wrapping_mul(1664525).wrapping_add(1013904223);
                            pc = true;
                        }
                    });
                });
                pc |= ui
                    .checkbox(&mut pt.in_front_of_text, "In Front of Text")
                    .changed();
            }
            if pc {
                self.mark_edit("Action Particles");
            }
        }

        // ── Background Blurs ──────────────────────────────────────────────────
        ui.add_space(5.0);
        icons::section_header(
            ui,
            Icon::BlurCenter,
            "Background Blurs",
            egui::Color32::from_rgb(104, 174, 255),
        );
        {
            let mut bc = false;
            bc |= ui
                .add(
                    egui::Slider::new(&mut self.project.blur.gaussian_blur, 0.0..=30.0)
                        .text("Gaussian"),
                )
                .changed();
            bc |= ui
                .add(
                    egui::Slider::new(&mut self.project.blur.zoom_blur, 0.0..=100.0)
                        .text("Zoom Blur"),
                )
                .changed();
            bc |= ui
                .add(
                    egui::Slider::new(&mut self.project.blur.radial_blur_deg, 0.0..=20.0)
                        .text("Radial °"),
                )
                .changed();
            bc |= ui
                .add(
                    egui::Slider::new(&mut self.project.blur.center_sharp_radius, 0.0..=0.45)
                        .text("Sharp Center"),
                )
                .changed();
            if bc {
                self.mark_edit("Background Blur");
            }
        }

        // ── Color Grade & Post-FX ─────────────────────────────────────────────
        ui.add_space(5.0);
        icons::section_header(
            ui,
            Icon::Sliders,
            "Color Grade & Post-FX",
            egui::Color32::from_rgb(188, 134, 255),
        );
        {
            let mut gc = false;
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.grade.brightness, -0.35..=0.35)
                        .text("BG Bright"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.grade.bottom_fade, 0.0..=0.90)
                        .text("Bottom Fade"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.grade.contrast, 0.6..=1.7)
                        .text("Contrast"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.grade.saturation, 0.0..=2.0)
                        .text("Saturation"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.post_fx.vibrance, -0.5..=1.0)
                        .text("Vibrance"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.post_fx.temperature, -0.5..=0.5)
                        .text("Temperature"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.post_fx.clarity, 0.0..=1.0)
                        .text("Clarity"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.post_fx.bloom_strength, 0.0..=1.0)
                        .text("Bloom"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.post_fx.chromatic_aberration, 0.0..=16.0)
                        .text("RGB Split"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.grade.vignette_strength, 0.0..=1.0)
                        .text("Vignette"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.post_fx.film_grain, 0.0..=0.35)
                        .text("Film Grain"),
                )
                .changed();
            gc |= ui
                .add(
                    egui::Slider::new(&mut self.project.grade.bg_zoom, 1.0..=2.5)
                        .text("BG Zoom"),
                )
                .changed();
            if gc {
                self.mark_edit("Color Grade / Post-FX");
            }
        }

        // ── Paint.NET Border Frame ────────────────────────────────────────────
        ui.add_space(5.0);
        icons::section_header(
            ui,
            Icon::Guides,
            "Paint.NET Border Frame",
            egui::Color32::from_rgb(172, 182, 198),
        );
        {
            let mut fc = false;
            fc |= ui
                .checkbox(&mut self.project.frame.enabled, "Enable Border Frame")
                .changed();
            if self.project.frame.enabled {
                if self.project.frame.rim_mode == OuterRimMode::LightlyBlurred {
                    fc |= ui
                        .add(
                            egui::Slider::new(&mut self.project.frame.rim_blur, 0.0..=16.0)
                                .text("Border Blur"),
                        )
                        .changed();
                }
                if self.project.frame.rim_mode != OuterRimMode::SolidColor {
                    fc |= ui
                        .add(
                            egui::Slider::new(&mut self.project.frame.rim_brightness, -0.25..=0.45)
                                .text("Border Bright"),
                        )
                        .changed();
                }
                if ui
                    .checkbox(&mut self.project.frame.lock_margin, "Lock Margin")
                    .changed()
                {
                    if self.project.frame.lock_margin {
                        self.project.frame.margin_y = (self.project.frame.margin_x * 0.94).round();
                    }
                    fc = true;
                }
                if self.project.frame.lock_margin {
                    if ui
                        .add(
                            egui::Slider::new(&mut self.project.frame.margin_x, 4.0..=85.0)
                                .text("Border Size"),
                        )
                        .changed()
                    {
                        self.project.frame.margin_y = (self.project.frame.margin_x * 0.94).round();
                        fc = true;
                    }
                } else {
                    fc |= ui
                        .add(
                            egui::Slider::new(&mut self.project.frame.margin_x, 4.0..=85.0)
                                .text("Margin X"),
                        )
                        .changed();
                    fc |= ui
                        .add(
                            egui::Slider::new(&mut self.project.frame.margin_y, 4.0..=85.0)
                                .text("Margin Y"),
                        )
                        .changed();
                }
                fc |= ui
                    .add(
                        egui::Slider::new(&mut self.project.frame.border_bloom_strength, 0.0..=1.0)
                            .text("Black Bloom"),
                    )
                    .changed();
                fc |= ui
                    .add(
                        egui::Slider::new(&mut self.project.frame.border_bloom_size, 4.0..=120.0)
                            .text("Bloom Size"),
                    )
                    .changed();
                fc |= ui
                    .add(
                        egui::Slider::new(&mut self.project.frame.border_opacity, 0.0..=1.0)
                            .text("Frame Line"),
                    )
                    .changed();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Frame Color:").size(11.0));
                    fc |= ui
                        .color_edit_button_srgb(&mut self.project.frame.border_color)
                        .changed();
                    if self.project.frame.rim_mode == OuterRimMode::SolidColor {
                        ui.label(egui::RichText::new("Rim:").size(11.0));
                        fc |= ui
                            .color_edit_button_srgb(&mut self.project.frame.rim_solid_color)
                            .changed();
                    }
                });
                let f = &mut self.project.frame;
                egui::ComboBox::from_id_salt("pdn_rim_mode")
                    .selected_text(f.rim_mode.label())
                    .width((ui.available_width() - 4.0).max(160.0))
                    .show_ui(ui, |ui| {
                        for mode in [
                            OuterRimMode::LightlyBlurred,
                            OuterRimMode::SharpScreenshot,
                            OuterRimMode::SolidColor,
                        ] {
                            if ui.selectable_label(f.rim_mode == mode, mode.label()).clicked() {
                                f.rim_mode = mode;
                                fc = true;
                            }
                        }
                    });
            }
            if fc {
                self.mark_edit("Border Frame");
            }
        }
    }

    fn ui_inspector_stickers_tab(&mut self, ui: &mut egui::Ui) {
        icons::section_header(
            ui,
            Icon::Sticker,
            "Vector Stickers (1-Click Add)",
            egui::Color32::from_rgb(252, 208, 92),
        );
        ui.label(
            egui::RichText::new("Click any sticker to drop it on canvas — drag corners to resize:")
                .size(10.8)
                .weak(),
        );
        ui.add_space(4.0);

        let gap = 5.0_f32;
        let btn_w = ((ui.available_width() - gap) * 0.5).floor().max(95.0);
        let btn_h = 30.0_f32;
        let sz = egui::vec2(btn_w, btn_h);

        let items = [
            (StickerKind::CurvedArrow, "Curved Arrow"),
            (StickerKind::StraightArrow, "Straight Arrow"),
            (StickerKind::HighlightCircle, "Highlight Ring"),
            (StickerKind::Starburst, "Starburst"),
            (StickerKind::LightningBolt, "Lightning Bolt"),
            (StickerKind::WindSwoosh, "Wind Swoosh"),
            (StickerKind::Exclamation, "Exclamation !"),
            (StickerKind::Question, "Question ?"),
            (StickerKind::Checkmark, "Checkmark"),
            (StickerKind::Cross, "Cross X"),
        ];

        let mut add_kind: Option<StickerKind> = None;
        egui::Grid::new("stickers_pack_grid")
            .num_columns(2)
            .spacing([gap, gap])
            .min_col_width(btn_w)
            .max_col_width(btn_w)
            .show(ui, |ui| {
                for (i, (kind, label)) in items.iter().enumerate() {
                    if icons::icon_label_button(
                        ui,
                        sticker_kind_to_icon(*kind),
                        label,
                        sz,
                        false,
                        false,
                        &format!("Add {} sticker to canvas", kind.label()),
                    )
                    .clicked()
                    {
                        add_kind = Some(*kind);
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });

        if let Some(kind) = add_kind {
            self.add_sticker_and_select(kind, false);
        }

        if let SelectedLayerKind::Sticker(st_id) = self.selected_layer {
            if let Some(st) = self.project.stickers.iter().find(|s| s.id == st_id) {
                let st_name = st.name.clone();
                ui.add_space(5.0);
                if icons::icon_label_button(
                    ui,
                    Icon::Sliders,
                    &format!("Customize \"{st_name}\""),
                    egui::vec2(ui.available_width(), 25.0),
                    true,
                    false,
                    "Switch to the Layer tab to customize color, curve, thickness & glow",
                )
                .clicked()
                {
                    self.inspector_tab = InspectorTab::Layer;
                }
            }
        }

        // Quick-Add Pro Layers Strip
        ui.add_space(8.0);
        icons::section_header(
            ui,
            Icon::Plus,
            "Quick-Add Pro Layers",
            egui::Color32::from_rgb(96, 180, 255),
        );
        ui.add_space(2.0);
        let full_w = ui.available_width().max(140.0);
        if icons::icon_label_button(
            ui,
            Icon::Cube3d,
            "+ 3D Text",
            egui::vec2(full_w, 28.0),
            false,
            false,
            "Add a pre-styled chunky gold 3D extruded title layer",
        )
        .clicked()
        {
            self.commit_history_now(None);
            let chunky = self.fonts.preferred_chunky_3d_font();
            let after = self.selected_layer_ref();
            let new_id = self.project.add_3d_text_layer(chunky, "EPIC!", after);
            self.selected_layer = SelectedLayerKind::Text(new_id);
            self.inspector_tab = InspectorTab::Layer;
            self.commit_history_now(Some("Add 3D Text"));
            self.dirty = true;
            self.set_status("Added 3D Text layer", false);
        }
        ui.add_space(3.0);
        if icons::icon_label_button(
            ui,
            Icon::Nametag,
            "+ MC Nametag",
            egui::vec2(full_w, 28.0),
            false,
            false,
            "Add an authentic Minecraft pixel-font nametag plate",
        )
        .clicked()
        {
            self.commit_history_now(None);
            let mc_font = self.fonts.preferred_minecraft_font();
            let after = self.selected_layer_ref();
            let new_id = self.project.add_nametag_layer(mc_font, "Opus 5.6", after);
            self.selected_layer = SelectedLayerKind::Text(new_id);
            self.inspector_tab = InspectorTab::Layer;
            self.commit_history_now(Some("Add MC Nametag"));
            self.dirty = true;
            self.set_status("Added Minecraft Nametag layer", false);
        }
        ui.add_space(3.0);
        if icons::icon_label_button(
            ui,
            Icon::Overlay,
            "+ Image Cutout",
            egui::vec2(full_w, 28.0),
            false,
            false,
            "Import a character render, ClickGUI, sword, or PNG cutout (supports Magic Remove BG!)",
        )
        .clicked()
        {
            self.open_overlay_dialog();
        }
    }

    /// Paint.NET 5 "Layers" Window (`LayersForm` + `VerticalImageStrip`):
    /// Live checkerboard thumbnails, right-aligned checkboxes, drag-to-reorder, F4 Layer Properties, context menu, and 7-button bottom strip.
    fn ui_pdn_layers_window(&mut self, ui: &mut egui::Ui) {
        enum LayerCtxAction {
            OpenProps(SelectedLayerKind),
            Rename(LayerRef),
            Duplicate(LayerRef),
            Delete(LayerRef),
            MoveTop(LayerRef),
            MoveUp(LayerRef),
            MoveDown(LayerRef),
            MoveBottom(LayerRef),
        }

        // Pre-warm miniature overlay textures for the Layers strip
        for ov in &self.project.overlays {
            if !ov.path.is_empty() && !self.overlay_thumbs.contains_key(&ov.path) {
                if let Some(src) = self.engine.overlay_image(&ov.path) {
                    let small =
                        image::imageops::resize(src, 44, 26, image::imageops::FilterType::Triangle);
                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                        [small.width() as usize, small.height() as usize],
                        small.as_raw(),
                    );
                    let tex = ui.ctx().load_texture(
                        format!("ov_thumb_{}", ov.id),
                        ci,
                        egui::TextureOptions::LINEAR,
                    );
                    self.overlay_thumbs.insert(ov.path.clone(), tex);
                }
            }
        }

        pdn_utility_box(ui, "Layers", |ui| {
            self.project.sync_layer_order();
            let order = self.project.layer_order.clone();
            let total_movable = order.len();
            let mut layer_changed = false;
            let mut commit_rename: Option<(LayerRef, String)> = None;
            let mut ctx_action: Option<LayerCtxAction> = None;
            let mut drop_target_display_idx: Option<usize> = None;
            let mut row_rects: Vec<(usize, egui::Rect)> = Vec::with_capacity(total_movable);

            let bg_thumb_id = self
                .orig_tex
                .as_ref()
                .or(self.preview_tex.as_ref())
                .map(|t| t.id());

            // Sunken Paint.NET ContentBackColor (rgb 30,30,30) well
            egui::Frame::NONE
                .fill(egui::Color32::from_rgb(30, 30, 30))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(56, 56, 60)))
                .corner_radius(2.0)
                .inner_margin(egui::Margin::same(3))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("pdn_layers_scroll")
                        .max_height(154.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let pointer_pos = ui.input(|i| i.pointer.hover_pos());
                            let pointer_released = ui.input(|i| i.pointer.any_released());

                            for (display_idx, &lref) in order.iter().rev().enumerate() {
                                match lref {
                                    LayerRef::Text(id) => {
                                        if let Some(t) =
                                            self.project.texts.iter_mut().find(|x| x.id == id)
                                        {
                                            let sel =
                                                self.selected_layer == SelectedLayerKind::Text(id);
                                            if self.renaming_layer == Some(lref) {
                                                ui.horizontal(|ui| {
                                                    let te = ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut self.layer_rename_buf,
                                                        )
                                                        .desired_width(ui.available_width() - 36.0),
                                                    );
                                                    let enter = te.lost_focus()
                                                        && ui.input(|k| {
                                                            k.key_pressed(egui::Key::Enter)
                                                        });
                                                    if ui.small_button("OK").clicked() || enter {
                                                        commit_rename = Some((
                                                            lref,
                                                            self.layer_rename_buf.clone(),
                                                        ));
                                                    }
                                                });
                                            } else {
                                                let title = if t.text.trim().is_empty() {
                                                    format!("{} (empty)", t.name)
                                                } else if t.name.eq_ignore_ascii_case(t.text.trim())
                                                {
                                                    t.name.clone()
                                                } else {
                                                    format!("{} - {}", t.name, t.text.trim())
                                                };
                                                let op_byte = (t.opacity * 255.0).round() as u8;
                                                let sub = if t.blend_mode != BlendMode::Normal
                                                    || op_byte < 255
                                                {
                                                    format!(
                                                        "{} | {}%",
                                                        t.blend_mode.label(),
                                                        (t.opacity * 100.0).round() as i32
                                                    )
                                                } else {
                                                    format!("Text | {:.0}px", t.font_size)
                                                };
                                                let thumb = LayerThumbKind::Text {
                                                    fill: t.fill.clone(),
                                                    sample: t
                                                        .text
                                                        .chars()
                                                        .take(3)
                                                        .collect::<String>(),
                                                };
                                                let dragging_this =
                                                    self.layer_drag_src == Some(lref);
                                                let res = pdn_vertical_layer_row(
                                                    ui,
                                                    ("layer_row_t", id),
                                                    &title,
                                                    &sub,
                                                    &mut t.visible,
                                                    Some(&mut t.locked),
                                                    sel,
                                                    false,
                                                    dragging_this,
                                                    thumb,
                                                    &mut layer_changed,
                                                );
                                                row_rects.push((display_idx, res.rect));
                                                if res.clicked {
                                                    self.selected_layer =
                                                        SelectedLayerKind::Text(id);
                                                }
                                                if res.double_clicked {
                                                    self.selected_layer =
                                                        SelectedLayerKind::Text(id);
                                                    ctx_action = Some(LayerCtxAction::OpenProps(
                                                        SelectedLayerKind::Text(id),
                                                    ));
                                                }
                                                if res.drag_started {
                                                    self.selected_layer =
                                                        SelectedLayerKind::Text(id);
                                                    self.layer_drag_src = Some(lref);
                                                }
                                                let is_locked = t.locked;
                                                res.response.context_menu(|ui| {
                                                    if ui.button("Layer Properties... (F4)").clicked()
                                                    {
                                                        ctx_action = Some(
                                                            LayerCtxAction::OpenProps(
                                                                SelectedLayerKind::Text(id),
                                                            ),
                                                        );
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Rename").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::Rename(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Duplicate (Ctrl+J)").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::Duplicate(lref));
                                                        ui.close_menu();
                                                    }
                                                    ui.separator();
                                                    if ui.button("Move to Top").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveTop(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Move Up").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveUp(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Move Down").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveDown(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Move to Bottom").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveBottom(lref));
                                                        ui.close_menu();
                                                    }
                                                    ui.separator();
                                                    if ui
                                                        .add_enabled(
                                                            !is_locked,
                                                            egui::Button::new("Delete Layer"),
                                                        )
                                                        .clicked()
                                                    {
                                                        ctx_action =
                                                            Some(LayerCtxAction::Delete(lref));
                                                        ui.close_menu();
                                                    }
                                                });
                                            }
                                        }
                                    }
                                    LayerRef::Overlay(id) => {
                                        if let Some(ov) =
                                            self.project.overlays.iter_mut().find(|x| x.id == id)
                                        {
                                            let sel = self.selected_layer
                                                == SelectedLayerKind::Overlay(id);
                                            if self.renaming_layer == Some(lref) {
                                                ui.horizontal(|ui| {
                                                    let te = ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut self.layer_rename_buf,
                                                        )
                                                        .desired_width(ui.available_width() - 36.0),
                                                    );
                                                    let enter = te.lost_focus()
                                                        && ui.input(|k| {
                                                            k.key_pressed(egui::Key::Enter)
                                                        });
                                                    if ui.small_button("OK").clicked() || enter {
                                                        commit_rename = Some((
                                                            lref,
                                                            self.layer_rename_buf.clone(),
                                                        ));
                                                    }
                                                });
                                            } else {
                                                let sub = if ov.blend_mode != BlendMode::Normal
                                                    || ov.opacity < 0.995
                                                {
                                                    format!(
                                                        "{} | {}%",
                                                        ov.blend_mode.label(),
                                                        (ov.opacity * 100.0).round() as i32
                                                    )
                                                } else {
                                                    format!(
                                                        "Overlay | {:.0}%",
                                                        ov.scale * 100.0
                                                    )
                                                };
                                                let tex_id = self
                                                    .overlay_thumbs
                                                    .get(&ov.path)
                                                    .map(|t| t.id());
                                                let dragging_this =
                                                    self.layer_drag_src == Some(lref);
                                                let res = pdn_vertical_layer_row(
                                                    ui,
                                                    ("layer_row_o", id),
                                                    &ov.name,
                                                    &sub,
                                                    &mut ov.visible,
                                                    Some(&mut ov.locked),
                                                    sel,
                                                    false,
                                                    dragging_this,
                                                    LayerThumbKind::Image(tex_id),
                                                    &mut layer_changed,
                                                );
                                                row_rects.push((display_idx, res.rect));
                                                if res.clicked {
                                                    self.selected_layer =
                                                        SelectedLayerKind::Overlay(id);
                                                }
                                                if res.double_clicked {
                                                    self.selected_layer =
                                                        SelectedLayerKind::Overlay(id);
                                                    ctx_action = Some(LayerCtxAction::OpenProps(
                                                        SelectedLayerKind::Overlay(id),
                                                    ));
                                                }
                                                if res.drag_started {
                                                    self.selected_layer =
                                                        SelectedLayerKind::Overlay(id);
                                                    self.layer_drag_src = Some(lref);
                                                }
                                                let is_locked = ov.locked;
                                                res.response.context_menu(|ui| {
                                                    if ui.button("Layer Properties... (F4)").clicked()
                                                    {
                                                        ctx_action = Some(
                                                            LayerCtxAction::OpenProps(
                                                                SelectedLayerKind::Overlay(id),
                                                            ),
                                                        );
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Rename").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::Rename(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Duplicate (Ctrl+J)").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::Duplicate(lref));
                                                        ui.close_menu();
                                                    }
                                                    ui.separator();
                                                    if ui.button("Move to Top").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveTop(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Move Up").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveUp(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Move Down").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveDown(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Move to Bottom").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveBottom(lref));
                                                        ui.close_menu();
                                                    }
                                                    ui.separator();
                                                    if ui
                                                        .add_enabled(
                                                            !is_locked,
                                                            egui::Button::new("Delete Layer"),
                                                        )
                                                        .clicked()
                                                    {
                                                        ctx_action =
                                                            Some(LayerCtxAction::Delete(lref));
                                                        ui.close_menu();
                                                    }
                                                });
                                            }
                                        }
                                    }
                                    LayerRef::Sticker(id) => {
                                        if let Some(st) =
                                            self.project.stickers.iter_mut().find(|x| x.id == id)
                                        {
                                            let sel = self.selected_layer
                                                == SelectedLayerKind::Sticker(id);
                                            if self.renaming_layer == Some(lref) {
                                                ui.horizontal(|ui| {
                                                    let te = ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut self.layer_rename_buf,
                                                        )
                                                        .desired_width(ui.available_width() - 36.0),
                                                    );
                                                    let enter = te.lost_focus()
                                                        && ui.input(|k| {
                                                            k.key_pressed(egui::Key::Enter)
                                                        });
                                                    if ui.small_button("OK").clicked() || enter {
                                                        commit_rename = Some((
                                                            lref,
                                                            self.layer_rename_buf.clone(),
                                                        ));
                                                    }
                                                });
                                            } else {
                                                let sub = if st.blend_mode != BlendMode::Normal
                                                    || st.opacity < 0.995
                                                {
                                                    format!(
                                                        "{} | {}%",
                                                        st.blend_mode.label(),
                                                        (st.opacity * 100.0).round() as i32
                                                    )
                                                } else {
                                                    format!(
                                                        "{:.0}% | {:.0}°",
                                                        st.scale * 100.0,
                                                        st.rotation_deg
                                                    )
                                                };
                                                let dragging_this =
                                                    self.layer_drag_src == Some(lref);
                                                let res = pdn_vertical_layer_row(
                                                    ui,
                                                    ("layer_row_s", id),
                                                    &st.name,
                                                    &sub,
                                                    &mut st.visible,
                                                    Some(&mut st.locked),
                                                    sel,
                                                    false,
                                                    dragging_this,
                                                    LayerThumbKind::Sticker {
                                                        kind: st.kind,
                                                        color: st.color,
                                                    },
                                                    &mut layer_changed,
                                                );
                                                row_rects.push((display_idx, res.rect));
                                                if res.clicked {
                                                    self.selected_layer =
                                                        SelectedLayerKind::Sticker(id);
                                                }
                                                if res.double_clicked {
                                                    self.selected_layer =
                                                        SelectedLayerKind::Sticker(id);
                                                    ctx_action = Some(LayerCtxAction::OpenProps(
                                                        SelectedLayerKind::Sticker(id),
                                                    ));
                                                }
                                                if res.drag_started {
                                                    self.selected_layer =
                                                        SelectedLayerKind::Sticker(id);
                                                    self.layer_drag_src = Some(lref);
                                                }
                                                let is_locked = st.locked;
                                                res.response.context_menu(|ui| {
                                                    if ui.button("Layer Properties... (F4)").clicked()
                                                    {
                                                        ctx_action = Some(
                                                            LayerCtxAction::OpenProps(
                                                                SelectedLayerKind::Sticker(id),
                                                            ),
                                                        );
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Rename").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::Rename(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Duplicate (Ctrl+J)").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::Duplicate(lref));
                                                        ui.close_menu();
                                                    }
                                                    ui.separator();
                                                    if ui.button("Move to Top").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveTop(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Move Up").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveUp(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Move Down").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveDown(lref));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button("Move to Bottom").clicked() {
                                                        ctx_action =
                                                            Some(LayerCtxAction::MoveBottom(lref));
                                                        ui.close_menu();
                                                    }
                                                    ui.separator();
                                                    if ui
                                                        .add_enabled(
                                                            !is_locked,
                                                            egui::Button::new("Delete Layer"),
                                                        )
                                                        .clicked()
                                                    {
                                                        ctx_action =
                                                            Some(LayerCtxAction::Delete(lref));
                                                        ui.close_menu();
                                                    }
                                                });
                                            }
                                        }
                                    }
                                    LayerRef::BorderFrame => {
                                        let sel =
                                            self.selected_layer == SelectedLayerKind::BorderFrame;
                                        let sub = format!(
                                            "{:.0}x{:.0}px | {:.0}%",
                                            self.project.frame.margin_x,
                                            self.project.frame.margin_y,
                                            self.project.frame.border_opacity * 100.0
                                        );
                                        let dragging_this = self.layer_drag_src == Some(lref);
                                        let res = pdn_vertical_layer_row(
                                            ui,
                                            ("layer_row_frame", 0u64),
                                            "Border Frame",
                                            &sub,
                                            &mut self.project.frame.enabled,
                                            None,
                                            sel,
                                            false,
                                            dragging_this,
                                            LayerThumbKind::BorderFrame {
                                                color: self.project.frame.border_color,
                                            },
                                            &mut layer_changed,
                                        );
                                        row_rects.push((display_idx, res.rect));
                                        if res.clicked {
                                            self.selected_layer = SelectedLayerKind::BorderFrame;
                                        }
                                        if res.double_clicked {
                                            self.selected_layer = SelectedLayerKind::BorderFrame;
                                            ctx_action = Some(LayerCtxAction::OpenProps(
                                                SelectedLayerKind::BorderFrame,
                                            ));
                                        }
                                        if res.drag_started {
                                            self.selected_layer = SelectedLayerKind::BorderFrame;
                                            self.layer_drag_src = Some(lref);
                                        }
                                        res.response.context_menu(|ui| {
                                            if ui.button("Move to Top").clicked() {
                                                ctx_action = Some(LayerCtxAction::MoveTop(lref));
                                                ui.close_menu();
                                            }
                                            if ui.button("Move Up").clicked() {
                                                ctx_action = Some(LayerCtxAction::MoveUp(lref));
                                                ui.close_menu();
                                            }
                                            if ui.button("Move Down").clicked() {
                                                ctx_action = Some(LayerCtxAction::MoveDown(lref));
                                                ui.close_menu();
                                            }
                                            if ui.button("Move to Bottom").clicked() {
                                                ctx_action =
                                                    Some(LayerCtxAction::MoveBottom(lref));
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                }
                            }

                            // Paint.NET-style italic Background layer pinned at the bottom
                            let bg_sel = self.selected_layer == SelectedLayerKind::Background;
                            let bg_sub = if self.project.bg_visible {
                                if self.source_bg.is_some() {
                                    "Screenshot".to_string()
                                } else {
                                    "Placeholder".to_string()
                                }
                            } else {
                                "Hidden (Solid)".to_string()
                            };
                            let bg_thumb = if self.project.bg_visible {
                                LayerThumbKind::Image(bg_thumb_id)
                            } else {
                                LayerThumbKind::Solid(self.project.bg_solid_color)
                            };
                            let bg_res = pdn_vertical_layer_row(
                                ui,
                                ("layer_row_bg", 0u64),
                                "Background",
                                &bg_sub,
                                &mut self.project.bg_visible,
                                None,
                                bg_sel,
                                true,
                                false,
                                bg_thumb,
                                &mut layer_changed,
                            );
                            if bg_res.clicked {
                                self.selected_layer = SelectedLayerKind::Background;
                            }
                            if bg_res.double_clicked {
                                self.selected_layer = SelectedLayerKind::Background;
                                ctx_action = Some(LayerCtxAction::OpenProps(
                                    SelectedLayerKind::Background,
                                ));
                            }

                            // Paint.NET drag-to-reorder insertion highlight bar
                            if self.layer_drag_src.is_some() {
                                if let Some(pos) = pointer_pos {
                                    if let Some(&(best_idx, best_rect)) = row_rects
                                        .iter()
                                        .min_by(|a, b| {
                                            let da = (pos.y - a.1.center().y).abs();
                                            let db = (pos.y - b.1.center().y).abs();
                                            da.total_cmp(&db)
                                        })
                                    {
                                        drop_target_display_idx = Some(best_idx);
                                        let line_y = if pos.y < best_rect.center().y {
                                            best_rect.top()
                                        } else {
                                            best_rect.bottom()
                                        };
                                        ui.painter().line_segment(
                                            [
                                                egui::pos2(best_rect.left() + 2.0, line_y),
                                                egui::pos2(best_rect.right() - 2.0, line_y),
                                            ],
                                            egui::Stroke::new(
                                                2.5_f32,
                                                egui::Color32::from_rgb(86, 174, 255),
                                            ),
                                        );
                                    }
                                }
                                if pointer_released {
                                    if let (Some(src), Some(dst_idx)) =
                                        (self.layer_drag_src.take(), drop_target_display_idx)
                                    {
                                        if self.project.reorder_layer_display(src, dst_idx) {
                                            self.commit_history_now(Some("Reorder Layer"));
                                            self.dirty = true;
                                        }
                                    } else {
                                        self.layer_drag_src = None;
                                    }
                                }
                            }
                        });
                });

            // Handle context-menu / double-click actions
            if let Some(act) = ctx_action {
                match act {
                    LayerCtxAction::OpenProps(sel) => {
                        self.selected_layer = sel;
                        self.open_layer_properties();
                    }
                    LayerCtxAction::Rename(r) => {
                        self.renaming_layer = Some(r);
                        self.layer_rename_buf = match r {
                            LayerRef::Text(id) => self
                                .project
                                .texts
                                .iter()
                                .find(|t| t.id == id)
                                .map(|t| t.name.clone())
                                .unwrap_or_default(),
                            LayerRef::Overlay(id) => self
                                .project
                                .overlays
                                .iter()
                                .find(|o| o.id == id)
                                .map(|o| o.name.clone())
                                .unwrap_or_default(),
                            LayerRef::Sticker(id) => self
                                .project
                                .stickers
                                .iter()
                                .find(|s| s.id == id)
                                .map(|s| s.name.clone())
                                .unwrap_or_default(),
                            LayerRef::BorderFrame => String::new(),
                        };
                    }
                    LayerCtxAction::Duplicate(r) => {
                        if let Some(new_ref) = self.project.duplicate_layer(r) {
                            self.select_layer_ref(new_ref);
                            self.commit_history_now(Some("Duplicate Layer"));
                            self.dirty = true;
                        }
                    }
                    LayerCtxAction::Delete(r) => {
                        if self.project.delete_layer(r) {
                            self.renaming_layer = None;
                            self.ensure_valid_selection();
                            self.commit_history_now(Some("Delete Layer"));
                            self.dirty = true;
                        }
                    }
                    LayerCtxAction::MoveTop(r) => {
                        if self.project.move_layer_to_top(r) {
                            self.commit_history_now(Some("Move Layer to Top"));
                            self.dirty = true;
                        }
                    }
                    LayerCtxAction::MoveUp(r) => {
                        if self.project.move_layer_up(r) {
                            self.commit_history_now(Some("Move Layer Up"));
                            self.dirty = true;
                        }
                    }
                    LayerCtxAction::MoveDown(r) => {
                        if self.project.move_layer_down(r) {
                            self.commit_history_now(Some("Move Layer Down"));
                            self.dirty = true;
                        }
                    }
                    LayerCtxAction::MoveBottom(r) => {
                        if self.project.move_layer_to_bottom(r) {
                            self.commit_history_now(Some("Move Layer to Bottom"));
                            self.dirty = true;
                        }
                    }
                }
            }

            if let Some((lref, new_name)) = commit_rename {
                let trimmed = new_name.trim();
                if !trimmed.is_empty() {
                    match lref {
                        LayerRef::Text(id) => {
                            if let Some(t) = self.project.texts.iter_mut().find(|x| x.id == id) {
                                t.name = trimmed.to_string();
                                self.mark_edit("Rename Layer");
                            }
                        }
                        LayerRef::Overlay(id) => {
                            if let Some(o) = self.project.overlays.iter_mut().find(|x| x.id == id) {
                                o.name = trimmed.to_string();
                                self.mark_edit("Rename Layer");
                            }
                        }
                        LayerRef::Sticker(id) => {
                            if let Some(s) = self.project.stickers.iter_mut().find(|x| x.id == id) {
                                s.name = trimmed.to_string();
                                self.mark_edit("Rename Layer");
                            }
                        }
                        LayerRef::BorderFrame => {}
                    }
                }
                self.renaming_layer = None;
            }

            if layer_changed {
                self.mark_edit("Toggle Layer");
            }

            // Upgraded Pro 8-button Vector Icon LayersToolStrip (+Text | +Img | +Sticker | Dup | Up | Down | F4 | Trash)
            ui.add_space(4.0);
            let sel_ref = self.selected_layer_ref();
            let can_dup = matches!(
                sel_ref,
                Some(LayerRef::Text(_))
                    | Some(LayerRef::Overlay(_))
                    | Some(LayerRef::Sticker(_))
            );
            let can_del = can_dup && !self.is_selected_layer_locked();
            let can_up = sel_ref.map_or(false, |r| self.project.can_move_up(r));
            let can_down = sel_ref.map_or(false, |r| self.project.can_move_down(r));
            let shift_held = ui.input(|i| i.modifiers.shift);

            egui::Frame::NONE
                .fill(egui::Color32::from_rgb(32, 32, 34))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 54, 58)))
                .corner_radius(3.0)
                .inner_margin(egui::Margin::symmetric(4, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let gap = 3.0_f32;
                        ui.spacing_mut().item_spacing.x = gap;
                        let btn_sz = ((ui.available_width() - gap * 7.0) / 8.0)
                            .floor()
                            .clamp(22.0, 28.0);

                        if icons::icon_button(
                            ui,
                            Icon::Plus,
                            btn_sz,
                            false,
                            "Add New Text Layer (Ctrl+Shift+N)",
                        )
                        .clicked()
                        {
                            let font = self.fonts.default_font_name.clone();
                            let new_id = self.project.add_text_layer(font, sel_ref);
                            self.selected_layer = SelectedLayerKind::Text(new_id);
                            self.inspector_tab = InspectorTab::Layer;
                            self.commit_history_now(Some("Add Text Layer"));
                            self.dirty = true;
                        }

                        if icons::icon_button(
                            ui,
                            Icon::Overlay,
                            btn_sz,
                            false,
                            "Import Image / Overlay Layer (Ctrl+Shift+O)",
                        )
                        .clicked()
                        {
                            self.open_overlay_dialog();
                        }

                        if icons::icon_button(
                            ui,
                            Icon::Sticker,
                            btn_sz,
                            false,
                            "Add Vector Sticker (Shift+Click to open Sticker Pack)",
                        )
                        .clicked()
                        {
                            if shift_held {
                                self.inspector_tab = InspectorTab::Stickers;
                            } else {
                                self.add_sticker_and_select(StickerKind::CurvedArrow, true);
                            }
                        }

                        if ui
                            .add_enabled_ui(can_dup, |ui| {
                                icons::icon_button(
                                    ui,
                                    Icon::Duplicate,
                                    btn_sz,
                                    false,
                                    "Duplicate Selected Layer (Ctrl+J)",
                                )
                            })
                            .inner
                            .clicked()
                        {
                            if let Some(r) = sel_ref {
                                if let Some(new_ref) = self.project.duplicate_layer(r) {
                                    self.select_layer_ref(new_ref);
                                    self.commit_history_now(Some("Duplicate Layer"));
                                    self.dirty = true;
                                }
                            }
                        }

                        if ui
                            .add_enabled_ui(can_up, |ui| {
                                icons::icon_button(
                                    ui,
                                    Icon::ArrowUp,
                                    btn_sz,
                                    false,
                                    "Move Layer Up (Shift+Click: Move to Top)",
                                )
                            })
                            .inner
                            .clicked()
                        {
                            if let Some(r) = sel_ref {
                                let moved = if shift_held {
                                    self.project.move_layer_to_top(r)
                                } else {
                                    self.project.move_layer_up(r)
                                };
                                if moved {
                                    self.commit_history_now(Some(if shift_held {
                                        "Move Layer to Top"
                                    } else {
                                        "Move Layer Up"
                                    }));
                                    self.dirty = true;
                                }
                            }
                        }

                        if ui
                            .add_enabled_ui(can_down, |ui| {
                                icons::icon_button(
                                    ui,
                                    Icon::ArrowDown,
                                    btn_sz,
                                    false,
                                    "Move Layer Down (Shift+Click: Move to Bottom)",
                                )
                            })
                            .inner
                            .clicked()
                        {
                            if let Some(r) = sel_ref {
                                let moved = if shift_held {
                                    self.project.move_layer_to_bottom(r)
                                } else {
                                    self.project.move_layer_down(r)
                                };
                                if moved {
                                    self.commit_history_now(Some(if shift_held {
                                        "Move Layer to Bottom"
                                    } else {
                                        "Move Layer Down"
                                    }));
                                    self.dirty = true;
                                }
                            }
                        }

                        if icons::icon_button(
                            ui,
                            Icon::Sliders,
                            btn_sz,
                            false,
                            "Layer Properties (F4 / Double-click layer)",
                        )
                        .clicked()
                        {
                            self.open_layer_properties();
                        }

                        let del_tip = if can_dup && !can_del {
                            "Layer is locked — unlock it first to delete"
                        } else {
                            "Delete Selected Layer (Del)"
                        };
                        if ui
                            .add_enabled_ui(can_del, |ui| {
                                icons::icon_button(ui, Icon::Trash, btn_sz, false, del_tip)
                            })
                            .inner
                            .clicked()
                        {
                            if let Some(r) = sel_ref {
                                if self.project.delete_layer(r) {
                                    self.renaming_layer = None;
                                    self.ensure_valid_selection();
                                    self.commit_history_now(Some("Delete Layer"));
                                    self.dirty = true;
                                }
                            }
                        }
                    });
                });

            // Quick inline Layer Blending & Opacity bar right below strip
            ui.add_space(3.0);
            match self.selected_layer {
                SelectedLayerKind::Text(id) => {
                    if let Some(t) = self.project.texts.iter_mut().find(|x| x.id == id) {
                        let mut op255 = (t.opacity * 255.0).round() as u32;
                        let mut changed = false;
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Mode:").size(11.0).weak());
                            egui::ComboBox::from_id_salt(("layer_blend_text", id))
                                .selected_text(t.blend_mode.label())
                                .width(115.0)
                                .show_ui(ui, |ui| {
                                    for &mode in BlendMode::ALL {
                                        if ui
                                            .selectable_label(t.blend_mode == mode, mode.label())
                                            .clicked()
                                        {
                                            t.blend_mode = mode;
                                            changed = true;
                                        }
                                    }
                                });
                            ui.label(
                                egui::RichText::new(format!("{}%", (t.opacity * 100.0).round() as i32))
                                    .size(11.0)
                                    .weak(),
                            );
                        });
                        if ui
                            .add(egui::Slider::new(&mut op255, 0..=255).text("Opacity"))
                            .changed()
                        {
                            t.opacity = (op255 as f32 / 255.0).clamp(0.0, 1.0);
                            changed = true;
                        }
                        if changed {
                            self.mark_edit("Layer Properties");
                        }
                    }
                }
                SelectedLayerKind::Overlay(id) => {
                    if let Some(ov) = self.project.overlays.iter_mut().find(|x| x.id == id) {
                        let mut op255 = (ov.opacity * 255.0).round() as u32;
                        let mut changed = false;
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Mode:").size(11.0).weak());
                            egui::ComboBox::from_id_salt(("layer_blend_ov", id))
                                .selected_text(ov.blend_mode.label())
                                .width(115.0)
                                .show_ui(ui, |ui| {
                                    for &mode in BlendMode::ALL {
                                        if ui
                                            .selectable_label(ov.blend_mode == mode, mode.label())
                                            .clicked()
                                        {
                                            ov.blend_mode = mode;
                                            changed = true;
                                        }
                                    }
                                });
                            ui.label(
                                egui::RichText::new(format!("{}%", (ov.opacity * 100.0).round() as i32))
                                    .size(11.0)
                                    .weak(),
                            );
                        });
                        if ui
                            .add(egui::Slider::new(&mut op255, 0..=255).text("Opacity"))
                            .changed()
                        {
                            ov.opacity = (op255 as f32 / 255.0).clamp(0.0, 1.0);
                            changed = true;
                        }
                        if changed {
                            self.mark_edit("Layer Properties");
                        }
                    }
                }
                SelectedLayerKind::Sticker(id) => {
                    if let Some(st) = self.project.stickers.iter_mut().find(|x| x.id == id) {
                        let mut op255 = (st.opacity * 255.0).round() as u32;
                        let mut changed = false;
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Mode:").size(11.0).weak());
                            egui::ComboBox::from_id_salt(("layer_blend_st", id))
                                .selected_text(st.blend_mode.label())
                                .width(115.0)
                                .show_ui(ui, |ui| {
                                    for &mode in BlendMode::ALL {
                                        if ui
                                            .selectable_label(st.blend_mode == mode, mode.label())
                                            .clicked()
                                        {
                                            st.blend_mode = mode;
                                            changed = true;
                                        }
                                    }
                                });
                            ui.label(
                                egui::RichText::new(format!("{}%", (st.opacity * 100.0).round() as i32))
                                    .size(11.0)
                                    .weak(),
                            );
                        });
                        if ui
                            .add(egui::Slider::new(&mut op255, 0..=255).text("Opacity"))
                            .changed()
                        {
                            st.opacity = (op255 as f32 / 255.0).clamp(0.0, 1.0);
                            changed = true;
                        }
                        if changed {
                            self.mark_edit("Layer Properties");
                        }
                    }
                }
                SelectedLayerKind::Background => {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Solid Fallback:").size(11.0).weak());
                        if ui
                            .color_edit_button_srgb(&mut self.project.bg_solid_color)
                            .changed()
                        {
                            self.mark_edit("BG Solid Color");
                        }
                    });
                }
                SelectedLayerKind::BorderFrame => {}
            }
        });
    }

    /// Paint.NET `LayerPropertiesDialog` (F4): Name, Visible, Locked, all 14 Paint.NET Blend Modes, 0..255 Opacity, Live Preview + OK/Cancel revert.
    fn ui_layer_properties_modal(&mut self, ctx: &egui::Context) {
        let Some(modal_target) = self.layer_props_modal.as_ref().map(|m| m.target) else {
            return;
        };

        let mut close_ok = false;
        let mut close_cancel = false;
        let mut open = true;

        egui::Window::new("Layer Properties")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fade_in(false)
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(egui::Color32::from_rgb(40, 40, 40))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(104, 104, 104)))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 170),
                    }),
            )
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([340.0, 0.0])
            .show(ctx, |ui| {
                match modal_target {
                    SelectedLayerKind::Text(id) => {
                        if let Some(t) = self.project.texts.iter_mut().find(|x| x.id == id) {
                            let mut changed = false;
                            ui.label(egui::RichText::new("General").strong().size(12.0));
                            ui.horizontal(|ui| {
                                ui.label("Name:");
                                changed |= ui
                                    .add(
                                        egui::TextEdit::singleline(&mut t.name)
                                            .desired_width(f32::INFINITY),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                changed |= ui.checkbox(&mut t.visible, "Visible").changed();
                                changed |= ui.checkbox(&mut t.locked, "Locked").changed();
                            });
                            ui.separator();
                            ui.label(egui::RichText::new("Blending").strong().size(12.0));
                            ui.horizontal(|ui| {
                                ui.label("Mode:");
                                egui::ComboBox::from_id_salt("pdn_props_blend_text")
                                    .selected_text(t.blend_mode.label())
                                    .width(190.0)
                                    .show_ui(ui, |ui| {
                                        for &mode in BlendMode::ALL {
                                            if ui
                                                .selectable_label(t.blend_mode == mode, mode.label())
                                                .clicked()
                                            {
                                                t.blend_mode = mode;
                                                changed = true;
                                            }
                                        }
                                    });
                            });
                            let mut op255 = (t.opacity * 255.0).round() as u32;
                            ui.horizontal(|ui| {
                                ui.label("Opacity:");
                                if ui
                                    .add(egui::Slider::new(&mut op255, 0..=255).show_value(true))
                                    .changed()
                                {
                                    t.opacity = (op255 as f32 / 255.0).clamp(0.0, 1.0);
                                    changed = true;
                                }
                                ui.label(
                                    egui::RichText::new(format!(
                                        "({}%)",
                                        (t.opacity * 100.0).round() as i32
                                    ))
                                    .weak()
                                    .size(11.0),
                                );
                            });
                            if changed {
                                self.dirty = true;
                            }
                        }
                    }
                    SelectedLayerKind::Overlay(id) => {
                        if let Some(ov) = self.project.overlays.iter_mut().find(|x| x.id == id) {
                            let mut changed = false;
                            ui.label(egui::RichText::new("General").strong().size(12.0));
                            ui.horizontal(|ui| {
                                ui.label("Name:");
                                changed |= ui
                                    .add(
                                        egui::TextEdit::singleline(&mut ov.name)
                                            .desired_width(f32::INFINITY),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                changed |= ui.checkbox(&mut ov.visible, "Visible").changed();
                                changed |= ui.checkbox(&mut ov.locked, "Locked").changed();
                            });
                            ui.separator();
                            ui.label(egui::RichText::new("Blending").strong().size(12.0));
                            ui.horizontal(|ui| {
                                ui.label("Mode:");
                                egui::ComboBox::from_id_salt("pdn_props_blend_ov")
                                    .selected_text(ov.blend_mode.label())
                                    .width(190.0)
                                    .show_ui(ui, |ui| {
                                        for &mode in BlendMode::ALL {
                                            if ui
                                                .selectable_label(
                                                    ov.blend_mode == mode,
                                                    mode.label(),
                                                )
                                                .clicked()
                                            {
                                                ov.blend_mode = mode;
                                                changed = true;
                                            }
                                        }
                                    });
                            });
                            let mut op255 = (ov.opacity * 255.0).round() as u32;
                            ui.horizontal(|ui| {
                                ui.label("Opacity:");
                                if ui
                                    .add(egui::Slider::new(&mut op255, 0..=255).show_value(true))
                                    .changed()
                                {
                                    ov.opacity = (op255 as f32 / 255.0).clamp(0.0, 1.0);
                                    changed = true;
                                }
                                ui.label(
                                    egui::RichText::new(format!(
                                        "({}%)",
                                        (ov.opacity * 100.0).round() as i32
                                    ))
                                    .weak()
                                    .size(11.0),
                                );
                            });
                            if changed {
                                self.dirty = true;
                            }
                        }
                    }
                    SelectedLayerKind::Sticker(id) => {
                        if let Some(st) = self.project.stickers.iter_mut().find(|x| x.id == id) {
                            let mut changed = false;
                            ui.label(egui::RichText::new("General").strong().size(12.0));
                            ui.horizontal(|ui| {
                                ui.label("Name:");
                                changed |= ui
                                    .add(
                                        egui::TextEdit::singleline(&mut st.name)
                                            .desired_width(f32::INFINITY),
                                    )
                                    .changed();
                            });
                            ui.horizontal(|ui| {
                                changed |= ui.checkbox(&mut st.visible, "Visible").changed();
                                changed |= ui.checkbox(&mut st.locked, "Locked").changed();
                            });
                            ui.separator();
                            ui.label(egui::RichText::new("Blending").strong().size(12.0));
                            ui.horizontal(|ui| {
                                ui.label("Mode:");
                                egui::ComboBox::from_id_salt("pdn_props_blend_st")
                                    .selected_text(st.blend_mode.label())
                                    .width(190.0)
                                    .show_ui(ui, |ui| {
                                        for &mode in BlendMode::ALL {
                                            if ui
                                                .selectable_label(
                                                    st.blend_mode == mode,
                                                    mode.label(),
                                                )
                                                .clicked()
                                            {
                                                st.blend_mode = mode;
                                                changed = true;
                                            }
                                        }
                                    });
                            });
                            let mut op255 = (st.opacity * 255.0).round() as u32;
                            ui.horizontal(|ui| {
                                ui.label("Opacity:");
                                if ui
                                    .add(egui::Slider::new(&mut op255, 0..=255).show_value(true))
                                    .changed()
                                {
                                    st.opacity = (op255 as f32 / 255.0).clamp(0.0, 1.0);
                                    changed = true;
                                }
                                ui.label(
                                    egui::RichText::new(format!(
                                        "({}%)",
                                        (st.opacity * 100.0).round() as i32
                                    ))
                                    .weak()
                                    .size(11.0),
                                );
                            });
                            if changed {
                                self.dirty = true;
                            }
                        }
                    }
                    SelectedLayerKind::BorderFrame => {
                        let mut changed = false;
                        changed |= ui
                            .checkbox(&mut self.project.frame.enabled, "Visible")
                            .changed();
                        changed |= ui
                            .add(
                                egui::Slider::new(&mut self.project.frame.border_opacity, 0.0..=1.0)
                                    .text("Line Opacity"),
                            )
                            .changed();
                        ui.horizontal(|ui| {
                            ui.label("Border Color:");
                            changed |= ui
                                .color_edit_button_srgb(&mut self.project.frame.border_color)
                                .changed();
                        });
                        if changed {
                            self.dirty = true;
                        }
                    }
                    SelectedLayerKind::Background => {
                        let mut changed = false;
                        changed |= ui
                            .checkbox(&mut self.project.bg_visible, "Visible")
                            .changed();
                        ui.horizontal(|ui| {
                            ui.label("Solid Fallback Color:");
                            changed |= ui
                                .color_edit_button_srgb(&mut self.project.bg_solid_color)
                                .changed();
                        });
                        if changed {
                            self.dirty = true;
                        }
                    }
                }

                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            close_cancel = true;
                        }
                        let ok_btn = egui::Button::new(
                            egui::RichText::new("OK").strong().color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(45, 123, 214))
                        .min_size(egui::vec2(64.0, 22.0));
                        if ui.add(ok_btn).clicked() {
                            close_ok = true;
                        }
                    });
                });
            });

        if close_ok {
            self.layer_props_modal = None;
            self.commit_history_now(Some("Layer Properties"));
            self.dirty = true;
        } else if close_cancel || !open {
            if let Some(modal) = self.layer_props_modal.take() {
                self.project = modal.snapshot;
                self.dirty = true;
            }
        }
    }

    /// Paint.NET 5 "History" Window (`HistoryControl` sunken well + 4-button bottom strip!)
    fn ui_pdn_history_window(&mut self, ui: &mut egui::Ui) {
        enum HistoryJump {
            Initial,
            UndoTo(usize),
            RedoSteps(usize),
        }

        pdn_utility_box(ui, "History", |ui| {
            let mut jump: Option<HistoryJump> = None;

            egui::Frame::NONE
                .fill(egui::Color32::from_rgb(30, 30, 30))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(56, 56, 60)))
                .corner_radius(2.0)
                .inner_margin(egui::Margin::same(3))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("pdn_history_scroll")
                        .max_height(112.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let undo_len = self.undo_stack.len();
                            let at_initial = undo_len == 0;
                            let init_rt = egui::RichText::new("  Initial State")
                                .size(11.5)
                                .color(if at_initial {
                                    egui::Color32::WHITE
                                } else {
                                    egui::Color32::from_rgb(185, 190, 200)
                                });
                            if ui.selectable_label(at_initial, init_rt).clicked() {
                                jump = Some(HistoryJump::Initial);
                            }

                            for (i, entry) in self.undo_stack.iter().enumerate() {
                                let is_current = i + 1 == undo_len;
                                let txt = format!("  {}", entry.label);
                                let rt = egui::RichText::new(txt).size(11.5).color(if is_current {
                                    egui::Color32::WHITE
                                } else {
                                    egui::Color32::from_rgb(208, 212, 220)
                                });
                                if ui.selectable_label(is_current, rt).clicked() {
                                    jump = Some(HistoryJump::UndoTo(i));
                                }
                            }

                            // Redo items grayed out & italicized just like Paint.NET HistoryControl
                            for (r, entry) in self.redo_stack.iter().rev().enumerate() {
                                let rt = egui::RichText::new(format!("  {}", entry.label))
                                    .size(11.5)
                                    .italics()
                                    .color(egui::Color32::from_rgb(122, 126, 136));
                                if ui.selectable_label(false, rt).clicked() {
                                    jump = Some(HistoryJump::RedoSteps(r + 1));
                                }
                            }
                        });
                });

            if let Some(action) = jump {
                match action {
                    HistoryJump::Initial => {
                        if self.project != self.committed_project {
                            self.undo();
                        }
                        while !self.undo_stack.is_empty() {
                            self.undo();
                        }
                        self.set_status("Jumped to Initial State", false);
                    }
                    HistoryJump::UndoTo(target_idx) => {
                        if self.project != self.committed_project {
                            self.undo();
                        }
                        let target_len = target_idx + 1;
                        while self.undo_stack.len() > target_len {
                            self.undo();
                        }
                        if let Some(cur) = self.undo_stack.last() {
                            self.set_status(format!("History: {}", cur.label), false);
                        }
                    }
                    HistoryJump::RedoSteps(steps) => {
                        for _ in 0..steps {
                            self.redo();
                        }
                        if let Some(cur) = self.undo_stack.last() {
                            self.set_status(format!("History: {}", cur.label), false);
                        }
                    }
                }
            }

            // Paint.NET 4-button Vector Icon HistoryToolStrip (Rewind | Undo | Redo | Fast-Forward)
            ui.add_space(3.0);
            let can_undo = !self.undo_stack.is_empty() || self.project != self.committed_project;
            let can_redo = !self.redo_stack.is_empty();
            egui::Frame::NONE
                .fill(egui::Color32::from_rgb(32, 32, 34))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 54, 58)))
                .corner_radius(3.0)
                .inner_margin(egui::Margin::symmetric(4, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let h = 23.0_f32;
                        if ui
                            .add_enabled_ui(can_undo, |ui| {
                                history_seek_icon_button(ui, h, true, "Rewind to Initial State")
                            })
                            .inner
                            .clicked()
                        {
                            if self.project != self.committed_project {
                                self.undo();
                            }
                            while !self.undo_stack.is_empty() {
                                self.undo();
                            }
                        }
                        if ui
                            .add_enabled_ui(can_undo, |ui| {
                                icons::icon_label_button(
                                    ui,
                                    Icon::Undo,
                                    "Undo",
                                    egui::vec2(0.0, h),
                                    false,
                                    false,
                                    "Undo (Ctrl+Z)",
                                )
                            })
                            .inner
                            .clicked()
                        {
                            self.undo();
                        }
                        if ui
                            .add_enabled_ui(can_redo, |ui| {
                                icons::icon_label_button(
                                    ui,
                                    Icon::Redo,
                                    "Redo",
                                    egui::vec2(0.0, h),
                                    false,
                                    false,
                                    "Redo (Ctrl+Y)",
                                )
                            })
                            .inner
                            .clicked()
                        {
                            self.redo();
                        }
                        if ui
                            .add_enabled_ui(can_redo, |ui| {
                                history_seek_icon_button(ui, h, false, "Fast-Forward All")
                            })
                            .inner
                            .clicked()
                        {
                            while !self.redo_stack.is_empty() {
                                self.redo();
                            }
                        }
                    });
                });
        });
    }

    /// Full-Screen Startup Home Screen: "+" New Project card + Grid of all saved thumbnails!
    fn ui_home_projects_screen(&mut self, ctx: &egui::Context) {
        let mut action_open: Option<PathBuf> = None;
        let mut action_dup: Option<PathBuf> = None;
        let mut action_del: Option<PathBuf> = None;
        let mut action_rename: Option<(PathBuf, String)> = None;
        let mut action_new = false;
        let mut action_quick_style: Option<ThumbnailStyle> = None;
        let mut action_resume = false;
        let mut action_save_active = false;
        let mut action_open_bg = false;

        // Top Paint.NET Dark Header Bar
        egui::TopBottomPanel::top("home_header")
            .exact_height(46.0)
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(31, 31, 34))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 56, 62)))
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        egui::RichText::new("Auto Thumbnail Maker")
                            .strong()
                            .size(16.0)
                            .color(egui::Color32::from_rgb(235, 238, 244)),
                    );
                    ui.separator();

                    let btn_h = 26.0_f32;
                    if self.has_active_session {
                        if icons::icon_label_button(
                            ui,
                            Icon::Layers,
                            "Back to Editor",
                            egui::vec2(0.0, btn_h),
                            false,
                            true,
                            "Return to your active thumbnail session",
                        )
                        .clicked()
                        {
                            action_resume = true;
                        }
                        if icons::icon_label_button(
                            ui,
                            Icon::Save,
                            "Save Current",
                            egui::vec2(0.0, btn_h),
                            false,
                            false,
                            "Save active thumbnail to Projects Gallery",
                        )
                        .clicked()
                        {
                            action_save_active = true;
                        }
                    }

                    if icons::icon_label_button(
                        ui,
                        Icon::Styles,
                        "12 Styles",
                        egui::vec2(0.0, btn_h),
                        false,
                        false,
                        "Open the visual 12-Style Thumbnail Picker (Ctrl+N)",
                    )
                    .clicked()
                    {
                        action_new = true;
                    }
                    if icons::icon_label_button(
                        ui,
                        Icon::Open,
                        "Open Image",
                        egui::vec2(0.0, btn_h),
                        false,
                        false,
                        "Open a screenshot or PDN image into a new thumbnail",
                    )
                    .clicked()
                    {
                        action_open_bg = true;
                    }
                    if icons::icon_label_button(
                        ui,
                        Icon::GridHome,
                        "Folder",
                        egui::vec2(0.0, btn_h),
                        false,
                        false,
                        "Open saved projects folder in Explorer",
                    )
                    .clicked()
                    {
                        projects::open_folder_in_file_manager(&projects::projects_root_dir());
                    }

                    if let Some(upd) = self.available_update.clone() {
                        if icons::icon_label_button(
                            ui,
                            Icon::SparkleMagic,
                            &format!("Update {}", upd.tag),
                            egui::vec2(0.0, btn_h),
                            false,
                            true,
                            "Download and install the latest GitHub release",
                        )
                        .clicked()
                        {
                            self.show_update_modal = true;
                        }
                    } else if ui
                        .add_enabled_ui(!self.update_checking && !self.update_downloading, |ui| {
                            icons::icon_label_button(
                                ui,
                                Icon::SparkleMagic,
                                if self.update_checking {
                                    "Checking..."
                                } else {
                                    "Updates"
                                },
                                egui::vec2(0.0, btn_h),
                                false,
                                false,
                                &format!("Current version: v{}", updater::CURRENT_VERSION),
                            )
                        })
                        .inner
                        .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.start_update_check(&ctx, true);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.project_search)
                                .desired_width(210.0)
                                .hint_text("Search thumbnails..."),
                        );
                        let n = self.saved_projects.len();
                        ui.label(
                            egui::RichText::new(format!(
                                "{n} {}",
                                if n == 1 { "project" } else { "projects" }
                            ))
                            .size(12.0)
                            .weak(),
                        );
                    });
                });
            });

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("home_footer")
            .exact_height(26.0)
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(31, 31, 31))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(50, 50, 50)))
                    .inner_margin(egui::Margin::symmetric(14, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&self.status_msg)
                            .size(11.5)
                            .color(egui::Color32::from_rgb(185, 190, 200)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(
                                "Click + to start a new thumbnail, or drop a screenshot anywhere",
                            )
                            .size(11.5)
                            .weak(),
                        );
                    });
                });
            });

        // Main Thumbnail Grid
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(38, 38, 38))
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| {
                let needle = self.project_search.to_lowercase();
                let filtered: Vec<ProjectSummary> = self
                    .saved_projects
                    .iter()
                    .filter(|p| {
                        needle.is_empty() || p.meta.name.to_lowercase().contains(&needle)
                    })
                    .cloned()
                    .collect();

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Compact 1-Click Quick Start Styles Strip right above the Projects Grid!
                        egui::Frame::NONE
                            .fill(egui::Color32::from_rgb(32, 33, 38))
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgb(56, 58, 66),
                            ))
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 5.0);
                                    ui.label(
                                        egui::RichText::new("Quick Start Styles:")
                                            .size(12.0)
                                            .strong()
                                            .color(egui::Color32::from_rgb(220, 226, 238)),
                                    );
                                    let quick_styles = [
                                        (ThumbnailStyle::Smp3dStory, Icon::Cube3d),
                                        (ThumbnailStyle::PaintNetClassic, Icon::Guides),
                                        (ThumbnailStyle::VsBattleSplit, Icon::StickerLightning),
                                        (
                                            ThumbnailStyle::ViralArrowClickbait,
                                            Icon::StickerCurvedArrow,
                                        ),
                                        (ThumbnailStyle::Neon3dClash, Icon::SparkleMagic),
                                    ];
                                    for (st, ic) in quick_styles {
                                        if icons::icon_label_button(
                                            ui,
                                            ic,
                                            st.title(),
                                            egui::vec2(0.0, 25.0),
                                            false,
                                            false,
                                            st.subtitle(),
                                        )
                                        .clicked()
                                        {
                                            action_quick_style = Some(st);
                                        }
                                    }
                                    if icons::icon_label_button(
                                        ui,
                                        Icon::Styles,
                                        "All 12 Styles...",
                                        egui::vec2(0.0, 25.0),
                                        true,
                                        false,
                                        "Browse live previews of all 12 thumbnail templates",
                                    )
                                    .clicked()
                                    {
                                        action_new = true;
                                    }
                                });
                            });

                        ui.add_space(12.0);

                        let avail_w = ui.available_width().max(300.0);
                        let gap = 14.0_f32;
                        let cols = ((avail_w / 300.0).floor() as usize).clamp(2, 5);
                        let card_w =
                            ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                        let img_w = (card_w - 14.0).max(140.0);
                        let img_h = (img_w * 9.0 / 16.0).round();

                        // Total grid slots = 1 ("+" New Project card) + filtered.len()
                        let mut slot_idx = 0usize;

                        egui::Grid::new("home_projects_grid")
                            .num_columns(cols)
                            .spacing([gap, gap])
                            .min_col_width(card_w)
                            .max_col_width(card_w)
                            .show(ui, |ui| {
                                // === CARD #0: BIG "+" NEW PROJECT RECTANGLE ===
                                egui::Frame::NONE
                                    .fill(egui::Color32::from_rgb(44, 44, 48))
                                    .stroke(egui::Stroke::new(
                                        1.5_f32,
                                        egui::Color32::from_rgb(76, 82, 96),
                                    ))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::same(7))
                                    .show(ui, |ui| {
                                        ui.vertical(|ui| {
                                            ui.set_width(img_w);
                                            let (rect, resp) = ui.allocate_exact_size(
                                                egui::vec2(img_w, img_h),
                                                egui::Sense::click(),
                                            );
                                            let hovered = resp.hovered();
                                            ui.painter().rect_filled(
                                                rect,
                                                3.0,
                                                if hovered {
                                                    egui::Color32::from_rgb(48, 58, 74)
                                                } else {
                                                    egui::Color32::from_rgb(33, 34, 38)
                                                },
                                            );
                                            ui.painter().rect_stroke(
                                                rect,
                                                3.0,
                                                egui::Stroke::new(
                                                    1.5_f32,
                                                    if hovered {
                                                        egui::Color32::from_rgb(75, 160, 255)
                                                    } else {
                                                        egui::Color32::from_rgb(78, 82, 92)
                                                    },
                                                ),
                                                egui::StrokeKind::Inside,
                                            );

                                            // Crisp vector "+" sign right in the center of the 16:9 card!
                                            let c = rect.center();
                                            let arm = (img_h * 0.20).clamp(18.0, 34.0);
                                            let plus_col = if hovered {
                                                egui::Color32::from_rgb(125, 195, 255)
                                            } else {
                                                egui::Color32::from_rgb(190, 196, 210)
                                            };
                                            let plus_stroke = egui::Stroke::new(4.0_f32, plus_col);
                                            ui.painter().line_segment(
                                                [egui::pos2(c.x - arm, c.y), egui::pos2(c.x + arm, c.y)],
                                                plus_stroke,
                                            );
                                            ui.painter().line_segment(
                                                [egui::pos2(c.x, c.y - arm), egui::pos2(c.x, c.y + arm)],
                                                plus_stroke,
                                            );

                                            if resp
                                                .on_hover_text(
                                                    "Choose a thumbnail style & create new project (Ctrl+N)",
                                                )
                                                .clicked()
                                            {
                                                action_new = true;
                                            }

                                            ui.add_space(6.0);
                                            ui.label(
                                                egui::RichText::new("New Project")
                                                    .strong()
                                                    .size(13.0)
                                                    .color(egui::Color32::from_rgb(230, 234, 242)),
                                            );
                                            ui.label(
                                                egui::RichText::new("12 Styles  |  1920 x 1080  |  Ctrl+N")
                                                    .size(11.0)
                                                    .weak(),
                                            );
                                        });
                                    });
                                slot_idx += 1;
                                if slot_idx % cols == 0 {
                                    ui.end_row();
                                }

                                // === SAVED THUMBNAIL CARDS ===
                                for item in &filtered {
                                    let is_active = self.current_project_id.as_deref()
                                        == Some(item.meta.id.as_str());
                                    let border_col = if is_active {
                                        egui::Color32::from_rgb(65, 150, 245)
                                    } else {
                                        egui::Color32::from_rgb(64, 64, 64)
                                    };

                                    egui::Frame::NONE
                                        .fill(egui::Color32::from_rgb(46, 46, 46))
                                        .stroke(egui::Stroke::new(
                                            if is_active { 1.8_f32 } else { 1.0_f32 },
                                            border_col,
                                        ))
                                        .corner_radius(4.0)
                                        .inner_margin(egui::Margin::same(7))
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width(img_w);
                                                let (rect, resp) = ui.allocate_exact_size(
                                                    egui::vec2(img_w, img_h),
                                                    egui::Sense::click(),
                                                );
                                                if let Some(tex) =
                                                    self.project_thumbs.get(&item.meta.id)
                                                {
                                                    ui.painter().image(
                                                        tex.id(),
                                                        rect,
                                                        egui::Rect::from_min_max(
                                                            egui::pos2(0.0, 0.0),
                                                            egui::pos2(1.0, 1.0),
                                                        ),
                                                        egui::Color32::WHITE,
                                                    );
                                                } else {
                                                    ui.painter().rect_filled(
                                                        rect,
                                                        2.0,
                                                        egui::Color32::from_rgb(30, 30, 34),
                                                    );
                                                }
                                                if resp.hovered() {
                                                    ui.painter().rect_stroke(
                                                        rect,
                                                        0.0,
                                                        egui::Stroke::new(
                                                            2.0_f32,
                                                            egui::Color32::from_rgb(100, 180, 255),
                                                        ),
                                                        egui::StrokeKind::Inside,
                                                    );
                                                }
                                                if resp.on_hover_text("Open thumbnail").clicked() {
                                                    action_open = Some(item.dir.clone());
                                                }

                                                ui.add_space(6.0);

                                                if self.renaming_project_id.as_deref()
                                                    == Some(item.meta.id.as_str())
                                                {
                                                    ui.horizontal(|ui| {
                                                        let te = ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut self.rename_buf,
                                                            )
                                                            .desired_width(img_w - 46.0),
                                                        );
                                                        let enter = te.lost_focus()
                                                            && ui.input(|k| {
                                                                k.key_pressed(egui::Key::Enter)
                                                            });
                                                        if ui.small_button("OK").clicked() || enter {
                                                            action_rename = Some((
                                                                item.dir.clone(),
                                                                self.rename_buf.clone(),
                                                            ));
                                                        }
                                                    });
                                                } else {
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(&item.meta.name)
                                                                .strong()
                                                                .size(13.0),
                                                        )
                                                        .truncate(),
                                                    );
                                                }

                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(
                                                            projects::format_relative_time(
                                                                item.meta.updated_unix,
                                                            ),
                                                        )
                                                        .size(11.0)
                                                        .weak(),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if ui.small_button("Del").clicked() {
                                                                action_del = Some(item.dir.clone());
                                                            }
                                                            if ui.small_button("Copy").clicked() {
                                                                action_dup = Some(item.dir.clone());
                                                            }
                                                            if ui.small_button("Rename").clicked() {
                                                                self.renaming_project_id =
                                                                    Some(item.meta.id.clone());
                                                                self.rename_buf =
                                                                    item.meta.name.clone();
                                                            }
                                                        },
                                                    );
                                                });
                                            });
                                        });

                                    slot_idx += 1;
                                    if slot_idx % cols == 0 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
            });

        if let Some(st) = action_quick_style {
            self.new_project_with_style(st, false);
        }
        if action_new {
            self.open_new_style_modal(false);
        }
        if action_resume {
            self.screen = AppScreen::Editor;
        }
        if action_save_active {
            self.save_current_project(ctx, false);
        }
        if action_open_bg {
            if let Some(p) = rfd::FileDialog::new()
                .add_filter(
                    "Images & Paint.NET",
                    &["png", "jpg", "jpeg", "webp", "bmp", "pdn"],
                )
                .pick_file()
            {
                self.new_blank_project();
                self.load_background_path(&p);
            }
        }
        if let Some(dir) = action_open {
            self.load_saved_project(&dir);
        }
        if let Some((dir, new_name)) = action_rename {
            match projects::rename_project(&dir, &new_name) {
                Ok(()) => {
                    if self.current_project_id.as_deref()
                        == dir.file_name().and_then(|s| s.to_str())
                    {
                        self.current_project_name = new_name.trim().to_string();
                    }
                    self.renaming_project_id = None;
                    self.refresh_projects_list(ctx);
                }
                Err(e) => self.set_status(e, true),
            }
        }
        if let Some(dir) = action_dup {
            match projects::duplicate_project(&dir) {
                Ok(meta) => {
                    self.refresh_projects_list(ctx);
                    self.set_status(format!("Duplicated as \"{}\"", meta.name), false);
                }
                Err(e) => self.set_status(e, true),
            }
        }
        if let Some(dir) = action_del {
            let del_id = dir
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string());
            match projects::delete_project(&dir) {
                Ok(()) => {
                    if self.current_project_id == del_id {
                        self.current_project_id = None;
                    }
                    self.refresh_projects_list(ctx);
                    self.set_status("Deleted project", false);
                }
                Err(e) => self.set_status(e, true),
            }
        }
    }

    /// Paint.NET Classic Bottom Status Bar (Status + Cursor px + Dimensions + Zoom Slider)
    fn ui_status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (icon, icon_col, col) = if self.status_is_error {
                (
                    Icon::Warning,
                    egui::Color32::from_rgb(255, 118, 118),
                    egui::Color32::from_rgb(255, 115, 115),
                )
            } else {
                (
                    Icon::Check,
                    egui::Color32::from_rgb(92, 208, 138),
                    egui::Color32::from_rgb(205, 208, 214),
                )
            };
            let (ic_rect, _) =
                ui.allocate_exact_size(egui::vec2(13.0, 13.0), egui::Sense::hover());
            icons::paint_icon(ui.painter(), ic_rect, icon, icon_col);
            ui.label(egui::RichText::new(&self.status_msg).size(11.5).color(col));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Paint.NET Zoom Slider & Fit button
                if ui
                    .small_button(if self.zoom_fit { "[Fit]" } else { "Fit" })
                    .on_hover_text("Zoom to Window (Ctrl+0)")
                    .clicked()
                {
                    self.zoom_fit = true;
                    self.canvas_pan = egui::Vec2::ZERO;
                }
                let mut z_pct = (self.zoom_level * 100.0).round();
                if ui
                    .add(
                        egui::Slider::new(&mut z_pct, 25.0..=250.0)
                            .suffix("%")
                            .step_by(5.0),
                    )
                    .changed()
                {
                    self.zoom_fit = false;
                    self.zoom_level = (z_pct / 100.0).clamp(0.25, 3.0);
                }

                ui.separator();
                let (ew, eh) = self.target_export_dims();
                ui.label(
                    egui::RichText::new(format!("{ew} × {eh}"))
                        .size(11.5)
                        .color(egui::Color32::from_rgb(170, 175, 185)),
                );

                ui.separator();
                if let Some((cx, cy)) = self.cursor_canvas_px {
                    ui.label(
                        egui::RichText::new(format!("{cx}, {cy} px"))
                            .monospace()
                            .size(11.5)
                            .color(egui::Color32::from_rgb(175, 195, 215)),
                    );
                } else {
                    ui.label(
                        egui::RichText::new(format!(
                            "Tool: {}  |  {:.0} ms",
                            self.canvas_tool.label(),
                            self.last_render_ms
                        ))
                        .size(11.5)
                        .color(egui::Color32::from_rgb(155, 160, 170)),
                    );
                }
            });
        });
    }

    /// Paint.NET Center Workspace with Pixel Rulers, Split Before/After Wipe, Composition Guides & Interactive Transform Gizmos!
    fn ui_canvas(&mut self, ui: &mut egui::Ui) {
        let ruler_sz = if self.show_rulers { 18.0 } else { 0.0 };
        let avail = ui.available_size();
        let (full_rect, response) = ui.allocate_exact_size(avail, egui::Sense::click_and_drag());

        // Ctrl + Mouse Wheel zooms canvas; plain Scroll resizes selected unlocked layer!
        if response.hovered() {
            let (ctrl, scroll_y) = ui.input(|i| {
                (
                    i.modifiers.ctrl || i.modifiers.command,
                    i.smooth_scroll_delta.y,
                )
            });
            if scroll_y.abs() > 0.5 {
                if ctrl {
                    self.zoom_fit = false;
                    let factor = if scroll_y > 0.0 { 1.12 } else { 1.0 / 1.12 };
                    self.zoom_level = (self.zoom_level * factor).clamp(0.25, 3.0);
                } else if !self.is_selected_layer_locked() {
                    let delta_units = (scroll_y / 50.0).clamp(-3.0, 3.0);
                    match self.selected_layer {
                        SelectedLayerKind::Text(id) => {
                            if let Some(t) = self.project.texts.iter_mut().find(|x| x.id == id) {
                                t.font_size = (t.font_size + delta_units * 10.0).clamp(24.0, 460.0);
                                self.mark_edit("Resize Text");
                            }
                        }
                        SelectedLayerKind::Overlay(id) => {
                            if let Some(ov) = self.project.overlays.iter_mut().find(|x| x.id == id) {
                                ov.scale = (ov.scale + delta_units * 0.04).clamp(0.05, 2.0);
                                self.mark_edit("Resize Overlay");
                            }
                        }
                        SelectedLayerKind::Sticker(id) => {
                            if let Some(st) = self.project.stickers.iter_mut().find(|x| x.id == id) {
                                st.scale = (st.scale + delta_units * 0.03).clamp(0.05, 1.5);
                                self.mark_edit("Resize Sticker");
                            }
                        }
                        SelectedLayerKind::Background | SelectedLayerKind::BorderFrame => {}
                    }
                }
            }
            // Middle-mouse drag pans zoomed canvas
            if ui.input(|i| i.pointer.middle_down()) {
                let delta = ui.input(|i| i.pointer.delta());
                self.canvas_pan += delta;
            }
        }

        let work_rect = egui::Rect::from_min_max(
            egui::pos2(full_rect.left() + ruler_sz, full_rect.top() + ruler_sz),
            full_rect.max,
        );

        let (tw, th) = self.target_export_dims();
        let aspect = tw as f32 / th.max(1) as f32;

        let pad = 20.0;
        let max_w = (work_rect.width() - pad * 2.0).max(100.0);
        let max_h = (work_rect.height() - pad * 2.0).max(100.0);
        let (fit_w, fit_h) = if max_w / max_h > aspect {
            (max_h * aspect, max_h)
        } else {
            (max_w, max_w / aspect)
        };

        if self.zoom_fit {
            self.zoom_level = (fit_w / tw.max(1) as f32).clamp(0.25, 3.0);
        }
        let (disp_w, disp_h) = if self.zoom_fit {
            (fit_w, fit_h)
        } else {
            (tw as f32 * self.zoom_level, th as f32 * self.zoom_level)
        };

        let center = work_rect.center() + if self.zoom_fit { egui::Vec2::ZERO } else { self.canvas_pan };
        let img_rect = egui::Rect::from_center_size(center, egui::vec2(disp_w, disp_h));

        let painter = ui.painter_at(full_rect);
        // Classic Paint.NET neutral dark gray canvas workspace
        painter.rect_filled(full_rect, 0.0, egui::Color32::from_rgb(48, 48, 48));

        // Multi-layer soft Paint.NET canvas drop shadow
        for (spread, alpha) in [(7.0_f32, 24u8), (4.0, 42), (2.0, 68)] {
            painter.rect_filled(
                img_rect.expand(spread).translate(egui::vec2(1.5, 2.5)),
                2.0,
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
            );
        }

        let space_compare =
            !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_down(egui::Key::Space));
        let split_active = self.split_compare
            && !self.compare_original
            && !space_compare
            && self.orig_tex.is_some()
            && self.preview_tex.is_some();

        if split_active {
            let split_frac = self.split_compare_pos.clamp(0.03, 0.97);
            let split_x = img_rect.left() + split_frac * img_rect.width();
            if let (Some(orig), Some(prev)) = (self.orig_tex.as_ref(), self.preview_tex.as_ref()) {
                let left_rect = egui::Rect::from_min_max(
                    img_rect.min,
                    egui::pos2(split_x, img_rect.bottom()),
                );
                let right_rect = egui::Rect::from_min_max(
                    egui::pos2(split_x, img_rect.top()),
                    img_rect.max,
                );
                painter.image(
                    orig.id(),
                    left_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(split_frac, 1.0)),
                    egui::Color32::WHITE,
                );
                painter.image(
                    prev.id(),
                    right_rect,
                    egui::Rect::from_min_max(egui::pos2(split_frac, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
        } else {
            let tex_to_draw = if self.compare_original || space_compare {
                self.orig_tex.as_ref().or(self.preview_tex.as_ref())
            } else {
                self.preview_tex.as_ref()
            };
            if let Some(tex) = tex_to_draw {
                painter.image(
                    tex.id(),
                    img_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
        }

        painter.rect_stroke(
            img_rect,
            0.0,
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(24, 24, 24)),
            egui::StrokeKind::Outside,
        );

        if self.source_bg.is_none() {
            painter.text(
                egui::pos2(img_rect.center().x, img_rect.bottom() - 18.0),
                egui::Align2::CENTER_BOTTOM,
                "Drop a screenshot (PNG / JPG / PDN), Ctrl+O to Open, or Ctrl+V to Paste",
                egui::FontId::proportional(13.0),
                egui::Color32::from_rgba_unmultiplied(235, 240, 255, 200),
            );
        }

        // === COMPOSITION GUIDES & YOUTUBE 13:26 TIMESTAMP SAFE-ZONE OVERLAY ===
        if self.show_guides {
            let shadow_stroke =
                egui::Stroke::new(2.0_f32, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 75));
            let third_stroke = egui::Stroke::new(
                1.0_f32,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 115),
            );
            for f in [1.0_f32 / 3.0, 2.0 / 3.0] {
                let vx = img_rect.left() + img_rect.width() * f;
                let hy = img_rect.top() + img_rect.height() * f;
                painter.line_segment(
                    [egui::pos2(vx, img_rect.top()), egui::pos2(vx, img_rect.bottom())],
                    shadow_stroke,
                );
                painter.line_segment(
                    [egui::pos2(vx, img_rect.top()), egui::pos2(vx, img_rect.bottom())],
                    third_stroke,
                );
                painter.line_segment(
                    [egui::pos2(img_rect.left(), hy), egui::pos2(img_rect.right(), hy)],
                    shadow_stroke,
                );
                painter.line_segment(
                    [egui::pos2(img_rect.left(), hy), egui::pos2(img_rect.right(), hy)],
                    third_stroke,
                );
            }
            // Subtle center crosshair ticks
            let cc = img_rect.center();
            let c_stroke = egui::Stroke::new(
                1.0_f32,
                egui::Color32::from_rgba_unmultiplied(90, 200, 255, 140),
            );
            painter.line_segment([cc - egui::vec2(10.0, 0.0), cc + egui::vec2(10.0, 0.0)], c_stroke);
            painter.line_segment([cc - egui::vec2(0.0, 10.0), cc + egui::vec2(0.0, 10.0)], c_stroke);

            // Translucent Red Dashed YouTube 13:26 Timestamp Danger Zone (right 14%, bottom 12%)
            let dz_rect = egui::Rect::from_min_max(
                egui::pos2(
                    img_rect.right() - img_rect.width() * 0.14,
                    img_rect.bottom() - img_rect.height() * 0.12,
                ),
                img_rect.max,
            );
            painter.rect_filled(
                dz_rect,
                3.0,
                egui::Color32::from_rgba_unmultiplied(232, 38, 48, 52),
            );
            draw_dashed_rect(
                &painter,
                dz_rect.shrink(1.0),
                6.0,
                4.0,
                egui::Stroke::new(1.5_f32, egui::Color32::from_rgba_unmultiplied(255, 92, 98, 225)),
            );
            // Realistic YouTube dark timestamp pill preview inside danger zone
            let badge_w = (dz_rect.width() * 0.56).clamp(38.0, 56.0);
            let badge_h = (dz_rect.height() * 0.38).clamp(16.0, 22.0);
            let badge_rect = egui::Rect::from_min_size(
                egui::pos2(dz_rect.right() - badge_w - 6.0, dz_rect.bottom() - badge_h - 6.0),
                egui::vec2(badge_w, badge_h),
            );
            painter.rect_filled(
                badge_rect,
                3.0,
                egui::Color32::from_rgba_unmultiplied(12, 12, 14, 225),
            );
            painter.text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                "13:26",
                egui::FontId::proportional((badge_h * 0.62).clamp(9.5, 12.5)),
                egui::Color32::WHITE,
            );
            painter.text(
                egui::pos2(dz_rect.left() + 5.0, dz_rect.top() + 4.0),
                egui::Align2::LEFT_TOP,
                "YT SAFE",
                egui::FontId::proportional(9.5),
                egui::Color32::from_rgba_unmultiplied(255, 168, 172, 235),
            );
        }

        // Update live pixel coordinate readout for status bar + rulers
        let hover_pos = ui.input(|i| i.pointer.hover_pos());
        self.cursor_canvas_px = hover_pos.and_then(|p| {
            if img_rect.contains(p) {
                let px = (((p.x - img_rect.left()) / img_rect.width()) * tw as f32).round() as i32;
                let py = (((p.y - img_rect.top()) / img_rect.height()) * th as f32).round() as i32;
                Some((px.clamp(0, tw as i32), py.clamp(0, th as i32)))
            } else {
                None
            }
        });

        // Clicking canvas unfocuses text inputs so hotkeys act immediately
        if response.clicked() || response.drag_started() {
            ui.ctx().memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }

        let pointer_pos = response.interact_pointer_pos();
        let to_norm = |p: egui::Pos2| -> (f32, f32) {
            (
                ((p.x - img_rect.left()) / img_rect.width()).clamp(0.0, 1.0),
                ((p.y - img_rect.top()) / img_rect.height()).clamp(0.0, 1.0),
            )
        };

        // === INTERACTIVE SPLIT CURTAIN DRAG HANDLING ===
        let mut split_consumed_drag = false;
        if split_active {
            let split_x = img_rect.left() + self.split_compare_pos.clamp(0.03, 0.97) * img_rect.width();
            let knob_center = egui::pos2(split_x, img_rect.center().y);
            let near_split = |p: egui::Pos2| -> bool {
                (p.x - split_x).abs() <= 13.0
                    && p.y >= img_rect.top() - 6.0
                    && p.y <= img_rect.bottom() + 6.0
                    || (p - knob_center).length() <= 18.0
            };

            if hover_pos.map_or(false, near_split) || self.dragging_split_curtain {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }

            if response.drag_started() {
                if let Some(pos) = pointer_pos {
                    if near_split(pos) {
                        self.dragging_split_curtain = true;
                    }
                }
            }
            if self.dragging_split_curtain {
                split_consumed_drag = true;
                if let Some(pos) = pointer_pos {
                    self.split_compare_pos =
                        ((pos.x - img_rect.left()) / img_rect.width()).clamp(0.03, 0.97);
                }
                if response.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
                    self.dragging_split_curtain = false;
                }
            }
        } else {
            self.dragging_split_curtain = false;
        }

        // Compute current selected layer's screen-space gizmo rectangle & handle positions
        let sel_bounds = if self.canvas_tool == CanvasTool::MoveLayers && !space_compare {
            match self.selected_layer {
                SelectedLayerKind::Text(id) => self
                    .layer_bounds
                    .iter()
                    .find(|b| b.kind == BoundKind::Text && b.id == id)
                    .copied(),
                SelectedLayerKind::Overlay(id) => self
                    .layer_bounds
                    .iter()
                    .find(|b| b.kind == BoundKind::Overlay && b.id == id)
                    .copied(),
                SelectedLayerKind::Sticker(id) => self
                    .layer_bounds
                    .iter()
                    .find(|b| b.kind == BoundKind::Sticker && b.id == id)
                    .copied(),
                _ => None,
            }
        } else {
            None
        };

        let sel_rect = sel_bounds.map(|b| {
            egui::Rect::from_min_max(
                egui::pos2(
                    img_rect.left() + b.min_x * img_rect.width(),
                    img_rect.top() + b.min_y * img_rect.height(),
                ),
                egui::pos2(
                    img_rect.left() + b.max_x * img_rect.width(),
                    img_rect.top() + b.max_y * img_rect.height(),
                ),
            )
            .expand(3.0)
        });
        let sel_locked = self.is_selected_layer_locked();
        let rot_stem_len = 22.0_f32;
        let rot_knob_pos =
            sel_rect.map(|r| egui::pos2(r.center().x, r.top() - rot_stem_len));
        let corner_pts = sel_rect.map(|r| {
            [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
            ]
        });

        // Hover cursor hints for interactive transform gizmos
        if !split_consumed_drag && !sel_locked && self.drag_state.is_none() {
            if let Some(hp) = hover_pos {
                if let Some(knob) = rot_knob_pos {
                    if (hp - knob).length() <= 10.5 {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                }
                if let Some(corners) = corner_pts {
                    for (ci, cp) in corners.iter().enumerate() {
                        if (hp - *cp).length() <= 8.5 {
                            ui.ctx().set_cursor_icon(if ci == 0 || ci == 2 {
                                egui::CursorIcon::ResizeNwSe
                            } else {
                                egui::CursorIcon::ResizeNeSw
                            });
                        }
                    }
                }
            }
        }

        let mut active_rot_badge: Option<(egui::Pos2, f32, bool)> = None;

        if !split_consumed_drag {
            match self.canvas_tool {
                CanvasTool::MoveLayers | CanvasTool::TextTool => {
                    // Clicking with TextTool moves the selected unlocked Title/Subtitle directly to clicked position
                    if self.canvas_tool == CanvasTool::TextTool && response.clicked() {
                        if let Some(pos) = pointer_pos {
                            if img_rect.contains(pos) {
                                let (mut nx, mut ny) = to_norm(pos);
                                if (nx - 0.5).abs() < 0.015 {
                                    nx = 0.5;
                                }
                                if (ny - 0.5).abs() < 0.015 {
                                    ny = 0.5;
                                }
                                if let Some(idx) = self.active_text_index() {
                                    if let Some(t) = self.project.texts.get_mut(idx) {
                                        if !t.locked {
                                            t.x = nx;
                                            t.y = ny;
                                            self.mark_edit("Place Text");
                                        } else {
                                            self.set_status("Layer is locked", false);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Clicking in MoveLayers selects top unlocked layer under cursor
                    if self.canvas_tool == CanvasTool::MoveLayers && response.clicked() {
                        if let Some(pos) = pointer_pos {
                            if img_rect.contains(pos) {
                                let (nx, ny) = to_norm(pos);
                                if let Some(hit) = self
                                    .layer_bounds
                                    .iter()
                                    .rev()
                                    .find(|b| {
                                        !self.is_layer_locked(b.kind, b.id)
                                            && nx >= b.min_x - 0.015
                                            && nx <= b.max_x + 0.015
                                            && ny >= b.min_y - 0.015
                                            && ny <= b.max_y + 0.015
                                    })
                                    .copied()
                                {
                                    self.selected_layer = match hit.kind {
                                        BoundKind::Text => SelectedLayerKind::Text(hit.id),
                                        BoundKind::Overlay => SelectedLayerKind::Overlay(hit.id),
                                        BoundKind::Sticker => SelectedLayerKind::Sticker(hit.id),
                                    };
                                }
                            }
                        }
                    }

                    if response.drag_started() {
                        if let Some(pos) = pointer_pos {
                            let mut started_gizmo = false;

                            // 1. Check Gizmo Handles first (Rotation Knob, then 4 Resize Corners)
                            if self.canvas_tool == CanvasTool::MoveLayers && !sel_locked {
                                if let (Some(sr), Some(knob), Some(corners)) =
                                    (sel_rect, rot_knob_pos, corner_pts)
                                {
                                    let pivot = sr.center();
                                    let layer_info = match self.selected_layer {
                                        SelectedLayerKind::Text(id) => self
                                            .project
                                            .texts
                                            .iter()
                                            .find(|t| t.id == id)
                                            .map(|t| {
                                                (
                                                    DragTarget::Text(id),
                                                    (t.x, t.y),
                                                    t.font_size,
                                                    t.rotation_deg,
                                                )
                                            }),
                                        SelectedLayerKind::Overlay(id) => self
                                            .project
                                            .overlays
                                            .iter()
                                            .find(|o| o.id == id)
                                            .map(|o| {
                                                (
                                                    DragTarget::Overlay(id),
                                                    (o.x, o.y),
                                                    o.scale,
                                                    o.rotation_deg,
                                                )
                                            }),
                                        SelectedLayerKind::Sticker(id) => self
                                            .project
                                            .stickers
                                            .iter()
                                            .find(|s| s.id == id)
                                            .map(|s| {
                                                (
                                                    DragTarget::Sticker(id),
                                                    (s.x, s.y),
                                                    s.scale,
                                                    s.rotation_deg,
                                                )
                                            }),
                                        _ => None,
                                    };

                                    if let Some((target, start_pos, start_size, start_rot_deg)) =
                                        layer_info
                                    {
                                        if (pos - knob).length() <= 11.5 {
                                            let ang =
                                                (pos.y - pivot.y).atan2(pos.x - pivot.x);
                                            self.drag_state = Some(DragState {
                                                target,
                                                mode: GizmoDragMode::Rotate,
                                                start_mouse_norm: to_norm(pos),
                                                start_pos,
                                                start_size,
                                                start_rot_deg,
                                                start_mouse_angle: ang,
                                                start_mouse_dist: (pos - pivot).length().max(12.0),
                                                pivot_screen: pivot,
                                            });
                                            started_gizmo = true;
                                        } else if corners
                                            .iter()
                                            .any(|&cp| (pos - cp).length() <= 9.5)
                                        {
                                            let dist = (pos - pivot).length().max(14.0);
                                            self.drag_state = Some(DragState {
                                                target,
                                                mode: GizmoDragMode::ResizeCorner,
                                                start_mouse_norm: to_norm(pos),
                                                start_pos,
                                                start_size,
                                                start_rot_deg,
                                                start_mouse_angle: 0.0,
                                                start_mouse_dist: dist,
                                                pivot_screen: pivot,
                                            });
                                            started_gizmo = true;
                                        }
                                    }
                                }
                            }

                            // 2. Otherwise normal layer body drag (skipping locked layers!)
                            if !started_gizmo && img_rect.contains(pos) {
                                let (nx, ny) = to_norm(pos);
                                if self.canvas_tool == CanvasTool::MoveLayers
                                    && self.selected_layer == SelectedLayerKind::Background
                                {
                                    self.drag_state = Some(DragState {
                                        target: DragTarget::Background,
                                        mode: GizmoDragMode::Move,
                                        start_mouse_norm: (nx, ny),
                                        start_pos: (
                                            self.project.grade.bg_pan_x,
                                            self.project.grade.bg_pan_y,
                                        ),
                                        start_size: 1.0,
                                        start_rot_deg: 0.0,
                                        start_mouse_angle: 0.0,
                                        start_mouse_dist: 1.0,
                                        pivot_screen: pos,
                                    });
                                } else if let Some(hit) = self
                                    .layer_bounds
                                    .iter()
                                    .rev()
                                    .find(|b| {
                                        !self.is_layer_locked(b.kind, b.id)
                                            && nx >= b.min_x - 0.02
                                            && nx <= b.max_x + 0.02
                                            && ny >= b.min_y - 0.02
                                            && ny <= b.max_y + 0.02
                                    })
                                    .copied()
                                {
                                    match hit.kind {
                                        BoundKind::Text => {
                                            if let Some(t) =
                                                self.project.texts.iter().find(|t| t.id == hit.id)
                                            {
                                                self.selected_layer =
                                                    SelectedLayerKind::Text(hit.id);
                                                self.drag_state = Some(DragState {
                                                    target: DragTarget::Text(hit.id),
                                                    mode: GizmoDragMode::Move,
                                                    start_mouse_norm: (nx, ny),
                                                    start_pos: (t.x, t.y),
                                                    start_size: t.font_size,
                                                    start_rot_deg: t.rotation_deg,
                                                    start_mouse_angle: 0.0,
                                                    start_mouse_dist: 1.0,
                                                    pivot_screen: pos,
                                                });
                                            }
                                        }
                                        BoundKind::Overlay => {
                                            if let Some(o) = self
                                                .project
                                                .overlays
                                                .iter()
                                                .find(|o| o.id == hit.id)
                                            {
                                                self.selected_layer =
                                                    SelectedLayerKind::Overlay(hit.id);
                                                self.drag_state = Some(DragState {
                                                    target: DragTarget::Overlay(hit.id),
                                                    mode: GizmoDragMode::Move,
                                                    start_mouse_norm: (nx, ny),
                                                    start_pos: (o.x, o.y),
                                                    start_size: o.scale,
                                                    start_rot_deg: o.rotation_deg,
                                                    start_mouse_angle: 0.0,
                                                    start_mouse_dist: 1.0,
                                                    pivot_screen: pos,
                                                });
                                            }
                                        }
                                        BoundKind::Sticker => {
                                            if let Some(s) = self
                                                .project
                                                .stickers
                                                .iter()
                                                .find(|s| s.id == hit.id)
                                            {
                                                self.selected_layer =
                                                    SelectedLayerKind::Sticker(hit.id);
                                                self.drag_state = Some(DragState {
                                                    target: DragTarget::Sticker(hit.id),
                                                    mode: GizmoDragMode::Move,
                                                    start_mouse_norm: (nx, ny),
                                                    start_pos: (s.x, s.y),
                                                    start_size: s.scale,
                                                    start_rot_deg: s.rotation_deg,
                                                    start_mouse_angle: 0.0,
                                                    start_mouse_dist: 1.0,
                                                    pivot_screen: pos,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if response.dragged() {
                        if let (Some(ds), Some(pos)) = (self.drag_state, pointer_pos) {
                            match ds.mode {
                                GizmoDragMode::ResizeCorner => {
                                    let cur_dist = (pos - ds.pivot_screen).length().max(8.0);
                                    let ratio = (cur_dist / ds.start_mouse_dist).clamp(0.15, 6.0);
                                    match ds.target {
                                        DragTarget::Text(id) => {
                                            if let Some(t) = self
                                                .project
                                                .texts
                                                .iter_mut()
                                                .find(|t| t.id == id)
                                            {
                                                t.font_size =
                                                    (ds.start_size * ratio).clamp(24.0, 460.0);
                                                self.mark_edit("Resize Text");
                                            }
                                        }
                                        DragTarget::Overlay(id) => {
                                            if let Some(o) = self
                                                .project
                                                .overlays
                                                .iter_mut()
                                                .find(|o| o.id == id)
                                            {
                                                o.scale = (ds.start_size * ratio).clamp(0.05, 2.0);
                                                self.mark_edit("Resize Overlay");
                                            }
                                        }
                                        DragTarget::Sticker(id) => {
                                            if let Some(s) = self
                                                .project
                                                .stickers
                                                .iter_mut()
                                                .find(|s| s.id == id)
                                            {
                                                s.scale = (ds.start_size * ratio).clamp(0.05, 1.5);
                                                self.mark_edit("Resize Sticker");
                                            }
                                        }
                                        DragTarget::Background => {}
                                    }
                                }
                                GizmoDragMode::Rotate => {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                    let shift_snap = ui.input(|i| i.modifiers.shift);
                                    let cur_ang = (pos.y - ds.pivot_screen.y)
                                        .atan2(pos.x - ds.pivot_screen.x);
                                    let mut delta_deg =
                                        (cur_ang - ds.start_mouse_angle).to_degrees();
                                    while delta_deg > 180.0 {
                                        delta_deg -= 360.0;
                                    }
                                    while delta_deg < -180.0 {
                                        delta_deg += 360.0;
                                    }
                                    let mut new_deg = ds.start_rot_deg + delta_deg;
                                    while new_deg > 180.0 {
                                        new_deg -= 360.0;
                                    }
                                    while new_deg < -180.0 {
                                        new_deg += 360.0;
                                    }
                                    if shift_snap {
                                        new_deg = (new_deg / 15.0).round() * 15.0;
                                    }
                                    match ds.target {
                                        DragTarget::Text(id) => {
                                            if let Some(t) = self
                                                .project
                                                .texts
                                                .iter_mut()
                                                .find(|t| t.id == id)
                                            {
                                                t.rotation_deg = new_deg.clamp(-180.0, 180.0);
                                                self.mark_edit("Rotate Text");
                                            }
                                        }
                                        DragTarget::Overlay(id) => {
                                            if let Some(o) = self
                                                .project
                                                .overlays
                                                .iter_mut()
                                                .find(|o| o.id == id)
                                            {
                                                o.rotation_deg = new_deg.clamp(-180.0, 180.0);
                                                self.mark_edit("Rotate Overlay");
                                            }
                                        }
                                        DragTarget::Sticker(id) => {
                                            if let Some(s) = self
                                                .project
                                                .stickers
                                                .iter_mut()
                                                .find(|s| s.id == id)
                                            {
                                                s.rotation_deg = new_deg.clamp(-180.0, 180.0);
                                                self.mark_edit("Rotate Sticker");
                                            }
                                        }
                                        DragTarget::Background => {}
                                    }
                                    active_rot_badge = Some((pos, new_deg, shift_snap));
                                }
                                GizmoDragMode::Move => {
                                    let (nx, ny) = to_norm(pos);
                                    if ds.target == DragTarget::Background {
                                        let mut px =
                                            (ds.start_pos.0 + (nx - ds.start_mouse_norm.0))
                                                .clamp(-0.5, 0.5);
                                        let mut py =
                                            (ds.start_pos.1 + (ny - ds.start_mouse_norm.1))
                                                .clamp(-0.5, 0.5);
                                        if px.abs() < 0.012 {
                                            px = 0.0;
                                            self.snap_guide_x = Some(SnapLine {
                                                norm_pos: 0.5,
                                                is_center: true,
                                            });
                                        } else {
                                            self.snap_guide_x = None;
                                        }
                                        if py.abs() < 0.012 {
                                            py = 0.0;
                                            self.snap_guide_y = Some(SnapLine {
                                                norm_pos: 0.5,
                                                is_center: true,
                                            });
                                        } else {
                                            self.snap_guide_y = None;
                                        }
                                        self.project.grade.bg_pan_x = px;
                                        self.project.grade.bg_pan_y = py;
                                        self.mark_edit("Pan Background");
                                    } else {
                                        let raw_x =
                                            (ds.start_pos.0 + (nx - ds.start_mouse_norm.0))
                                                .clamp(0.0, 1.0);
                                        let raw_y =
                                            (ds.start_pos.1 + (ny - ds.start_mouse_norm.1))
                                                .clamp(0.0, 1.0);

                                        // Collect smart snap targets (Center 0.5, Rule-of-Thirds 1/3 & 2/3, other visible layers!)
                                        let mut cand_x: Vec<(f32, bool)> = vec![
                                            (0.5, true),
                                            (1.0 / 3.0, false),
                                            (2.0 / 3.0, false),
                                        ];
                                        let mut cand_y: Vec<(f32, bool)> = vec![
                                            (0.5, true),
                                            (1.0 / 3.0, false),
                                            (2.0 / 3.0, false),
                                        ];
                                        for t in &self.project.texts {
                                            if t.visible && ds.target != DragTarget::Text(t.id) {
                                                cand_x.push((t.x, false));
                                                cand_y.push((t.y, false));
                                            }
                                        }
                                        for o in &self.project.overlays {
                                            if o.visible && ds.target != DragTarget::Overlay(o.id) {
                                                cand_x.push((o.x, false));
                                                cand_y.push((o.y, false));
                                            }
                                        }
                                        for s in &self.project.stickers {
                                            if s.visible && ds.target != DragTarget::Sticker(s.id) {
                                                cand_x.push((s.x, false));
                                                cand_y.push((s.y, false));
                                            }
                                        }

                                        let (tx, snap_x) = find_smart_snap(raw_x, &cand_x);
                                        let (ty, snap_y) = find_smart_snap(raw_y, &cand_y);
                                        self.snap_guide_x = snap_x;
                                        self.snap_guide_y = snap_y;

                                        match ds.target {
                                            DragTarget::Text(id) => {
                                                if let Some(t) = self
                                                    .project
                                                    .texts
                                                    .iter_mut()
                                                    .find(|t| t.id == id)
                                                {
                                                    t.x = tx;
                                                    t.y = ty;
                                                    self.mark_edit("Move Text");
                                                }
                                            }
                                            DragTarget::Overlay(id) => {
                                                if let Some(o) = self
                                                    .project
                                                    .overlays
                                                    .iter_mut()
                                                    .find(|o| o.id == id)
                                                {
                                                    o.x = tx;
                                                    o.y = ty;
                                                    self.mark_edit("Move Overlay");
                                                }
                                            }
                                            DragTarget::Sticker(id) => {
                                                if let Some(s) = self
                                                    .project
                                                    .stickers
                                                    .iter_mut()
                                                    .find(|s| s.id == id)
                                                {
                                                    s.x = tx;
                                                    s.y = ty;
                                                    self.mark_edit("Move Sticker");
                                                }
                                            }
                                            DragTarget::Background => {}
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if response.drag_stopped() {
                        self.drag_state = None;
                        self.snap_guide_x = None;
                        self.snap_guide_y = None;
                    }

                    // Draw Smart Snapping Hairlines (Cyan = center, Gold = thirds / layer alignment)
                    if let Some(sx) = self.snap_guide_x {
                        let gx = img_rect.left() + sx.norm_pos * img_rect.width();
                        let col = if sx.is_center {
                            egui::Color32::from_rgba_unmultiplied(72, 214, 255, 225)
                        } else {
                            egui::Color32::from_rgba_unmultiplied(255, 206, 72, 220)
                        };
                        painter.line_segment(
                            [egui::pos2(gx, img_rect.top()), egui::pos2(gx, img_rect.bottom())],
                            egui::Stroke::new(1.3_f32, col),
                        );
                    }
                    if let Some(sy) = self.snap_guide_y {
                        let gy = img_rect.top() + sy.norm_pos * img_rect.height();
                        let col = if sy.is_center {
                            egui::Color32::from_rgba_unmultiplied(72, 214, 255, 225)
                        } else {
                            egui::Color32::from_rgba_unmultiplied(255, 206, 72, 220)
                        };
                        painter.line_segment(
                            [egui::pos2(img_rect.left(), gy), egui::pos2(img_rect.right(), gy)],
                            egui::Stroke::new(1.3_f32, col),
                        );
                    }
                }

                CanvasTool::PaintSharpMask => {
                    if let Some(hover) = hover_pos {
                        if img_rect.contains(hover) {
                            let px_r = self.brush_radius * img_rect.height();
                            painter.circle_stroke(
                                hover,
                                px_r,
                                egui::Stroke::new(
                                    1.5_f32,
                                    egui::Color32::from_rgba_unmultiplied(110, 220, 255, 220),
                                ),
                            );
                        }
                    }

                    let primary_down = ui.input(|i| i.pointer.primary_down());
                    let secondary_down = ui.input(|i| i.pointer.secondary_down());
                    if (primary_down || secondary_down) && response.hovered() {
                        if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                            if img_rect.contains(pos) {
                                let (nx, ny) = to_norm(pos);
                                let sharp = primary_down;
                                let should_add =
                                    self.project.sharp_strokes.last().map_or(true, |last| {
                                        last.sharp != sharp
                                            || (last.x - nx).hypot(last.y - ny)
                                                > (self.brush_radius * 0.22).max(0.008)
                                    });
                                if should_add {
                                    self.project.sharp_strokes.push(MaskBrushStroke {
                                        x: nx,
                                        y: ny,
                                        radius: self.brush_radius,
                                        softness: self.brush_softness,
                                        sharp,
                                    });
                                    self.mark_edit("Sharp Brush");
                                }
                            }
                        }
                    }
                }

                CanvasTool::PickBlurCenter => {
                    let cx = img_rect.left() + self.project.blur.center_x * img_rect.width();
                    let cy = img_rect.top() + self.project.blur.center_y * img_rect.height();
                    let center = egui::pos2(cx, cy);
                    let stroke = egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(70, 175, 255));
                    painter.circle_stroke(center, 12.0, stroke);
                    painter.line_segment(
                        [egui::pos2(cx - 20.0, cy), egui::pos2(cx + 20.0, cy)],
                        stroke,
                    );
                    painter.line_segment(
                        [egui::pos2(cx, cy - 20.0), egui::pos2(cx, cy + 20.0)],
                        stroke,
                    );

                    if (response.clicked() || response.dragged()) && pointer_pos.is_some() {
                        let pos = pointer_pos.unwrap();
                        if img_rect.contains(pos) {
                            let (nx, ny) = to_norm(pos);
                            self.project.blur.center_x = nx;
                            self.project.blur.center_y = ny;
                            self.mark_edit("Blur Center");
                        }
                    }
                }
            }
        }

        // === DRAW ON-CANVAS SELECTION BOX, 4 CORNER HANDLES & ROTATION LOLLIPOP ===
        if let Some(sr) = sel_rect {
            if sel_locked {
                draw_dashed_rect(
                    &painter,
                    sr,
                    5.0,
                    3.5,
                    egui::Stroke::new(
                        1.4_f32,
                        egui::Color32::from_rgba_unmultiplied(245, 184, 68, 220),
                    ),
                );
                let badge = egui::Rect::from_min_size(
                    egui::pos2(sr.left(), (sr.top() - 19.0).max(work_rect.top() + 2.0)),
                    egui::vec2(54.0, 16.0),
                );
                painter.rect_filled(
                    badge,
                    4.0,
                    egui::Color32::from_rgba_unmultiplied(26, 26, 30, 225),
                );
                painter.rect_stroke(
                    badge,
                    4.0,
                    egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(245, 184, 68)),
                    egui::StrokeKind::Inside,
                );
                icons::paint_icon(
                    &painter,
                    egui::Rect::from_min_size(
                        egui::pos2(badge.left() + 3.0, badge.top() + 2.0),
                        egui::vec2(12.0, 12.0),
                    ),
                    Icon::Lock,
                    egui::Color32::from_rgb(252, 206, 92),
                );
                painter.text(
                    egui::pos2(badge.left() + 18.0, badge.center().y),
                    egui::Align2::LEFT_CENTER,
                    "Locked",
                    egui::FontId::proportional(9.5),
                    egui::Color32::from_rgb(248, 212, 128),
                );
            } else {
                let sky = egui::Color32::from_rgb(82, 182, 255);
                let shadow = egui::Color32::from_rgba_unmultiplied(0, 0, 0, 120);
                // Crisp outer contrast shadow + 1.5px sky-blue dashed/solid bounding box
                painter.rect_stroke(
                    sr,
                    1.0,
                    egui::Stroke::new(2.8_f32, shadow),
                    egui::StrokeKind::Middle,
                );
                draw_dashed_rect(&painter, sr, 7.0, 3.5, egui::Stroke::new(1.5_f32, sky));

                // Top rotation lollipop stem + circular blue/white knob
                if let Some(knob) = rot_knob_pos {
                    let stem_bot = egui::pos2(sr.center().x, sr.top());
                    painter.line_segment([stem_bot, knob], egui::Stroke::new(2.5_f32, shadow));
                    painter.line_segment([stem_bot, knob], egui::Stroke::new(1.5_f32, sky));
                    painter.circle_filled(knob, 6.2, shadow);
                    painter.circle(
                        knob,
                        5.2,
                        egui::Color32::WHITE,
                        egui::Stroke::new(1.8_f32, sky),
                    );
                    painter.circle_filled(knob, 1.8, sky);
                }

                // 4 crisp white-filled blue-bordered 8x8 corner resize handles
                if let Some(corners) = corner_pts {
                    for cp in corners {
                        let hr = egui::Rect::from_center_size(cp, egui::vec2(8.0, 8.0));
                        painter.rect_filled(hr.expand(0.8), 1.5, shadow);
                        painter.rect(
                            hr,
                            1.5,
                            egui::Color32::WHITE,
                            egui::Stroke::new(1.6_f32, sky),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
            }
        }

        // Live floating rotation degree badge (`-12°` or `15° Snap`)
        if let Some((pos, deg, snapped)) = active_rot_badge {
            let txt = if snapped {
                format!("{deg:.0}° (15°)")
            } else {
                format!("{deg:.0}°")
            };
            let badge_pos = pos + egui::vec2(16.0, -14.0);
            let galley = painter.layout_no_wrap(
                txt,
                egui::FontId::proportional(11.0),
                egui::Color32::WHITE,
            );
            let br = egui::Rect::from_min_size(
                badge_pos,
                galley.size() + egui::vec2(12.0, 6.0),
            );
            painter.rect(
                br,
                4.0,
                egui::Color32::from_rgba_unmultiplied(18, 22, 30, 235),
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(88, 178, 255)),
                egui::StrokeKind::Inside,
            );
            painter.galley(badge_pos + egui::vec2(6.0, 3.0), galley, egui::Color32::WHITE);
        }

        // === DRAW SPLIT-SCREEN BEFORE / AFTER DIVIDER, KNOB & CORNER PILLS ===
        if split_active {
            let split_x =
                img_rect.left() + self.split_compare_pos.clamp(0.03, 0.97) * img_rect.width();
            let top = egui::pos2(split_x, img_rect.top());
            let bot = egui::pos2(split_x, img_rect.bottom());
            painter.line_segment(
                [top, bot],
                egui::Stroke::new(4.5_f32, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 120)),
            );
            painter.line_segment(
                [top, bot],
                egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
            );

            // Draggable circular `<|>` handle right in the middle
            let knob = egui::pos2(split_x, img_rect.center().y);
            painter.circle_filled(
                knob + egui::vec2(0.0, 1.5),
                15.0,
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 130),
            );
            painter.circle(
                knob,
                14.0,
                egui::Color32::from_rgb(30, 33, 40),
                egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
            );
            let arrow_stroke = egui::Stroke::new(1.8_f32, egui::Color32::WHITE);
            // Left chevron `<`
            painter.line(
                vec![
                    knob + egui::vec2(-3.0, -4.5),
                    knob + egui::vec2(-7.5, 0.0),
                    knob + egui::vec2(-3.0, 4.5),
                ],
                arrow_stroke,
            );
            // Right chevron `>`
            painter.line(
                vec![
                    knob + egui::vec2(3.0, -4.5),
                    knob + egui::vec2(7.5, 0.0),
                    knob + egui::vec2(3.0, 4.5),
                ],
                arrow_stroke,
            );

            // "BEFORE" & "AFTER" corner pills
            let draw_pill = |anchor: egui::Pos2, align_right: bool, label: &str, col: egui::Color32| {
                let g = painter.layout_no_wrap(
                    label.to_string(),
                    egui::FontId::proportional(10.5),
                    egui::Color32::WHITE,
                );
                let sz = g.size() + egui::vec2(14.0, 6.0);
                let min = if align_right {
                    egui::pos2(anchor.x - sz.x, anchor.y)
                } else {
                    anchor
                };
                let r = egui::Rect::from_min_size(min, sz);
                painter.rect(
                    r,
                    10.0,
                    egui::Color32::from_rgba_unmultiplied(16, 18, 24, 210),
                    egui::Stroke::new(1.0_f32, col),
                    egui::StrokeKind::Inside,
                );
                painter.galley(r.min + egui::vec2(7.0, 3.0), g, egui::Color32::WHITE);
            };
            draw_pill(
                img_rect.min + egui::vec2(10.0, 10.0),
                false,
                "BEFORE",
                egui::Color32::from_rgb(165, 174, 190),
            );
            draw_pill(
                egui::pos2(img_rect.right() - 10.0, img_rect.top() + 10.0),
                true,
                "AFTER",
                egui::Color32::from_rgb(82, 178, 255),
            );
        }

        // === FLOATING SHARP BRUSH HUD PILL (keeps top toolbar 100% overflow-free!) ===
        if self.canvas_tool == CanvasTool::PaintSharpMask {
            let hud_pos = egui::pos2(work_rect.center().x, work_rect.top() + 10.0);
            egui::Area::new(egui::Id::new("sharp_brush_canvas_hud"))
                .fixed_pos(hud_pos - egui::vec2(138.0, 0.0))
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgba_unmultiplied(28, 30, 36, 238))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(82, 168, 248),
                        ))
                        .corner_radius(6.0)
                        .inner_margin(egui::Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Sharp Brush:")
                                        .size(11.0)
                                        .strong()
                                        .color(egui::Color32::WHITE),
                                );
                                ui.add(
                                    egui::Slider::new(&mut self.brush_radius, 0.02..=0.25)
                                        .show_value(false),
                                );
                                if ui.small_button("Clear Mask").clicked() {
                                    self.project.sharp_strokes.clear();
                                    self.mark_edit("Clear Sharp Mask");
                                }
                            });
                        });
                });
        }

        // === PAINT.NET CLASSIC PIXEL RULERS (Top & Left) ===
        if self.show_rulers {
            draw_paintnet_rulers(&painter, full_rect, img_rect, ruler_sz, tw, th, hover_pos);
        }
    }
}

fn find_smart_snap(raw: f32, candidates: &[(f32, bool)]) -> (f32, Option<SnapLine>) {
    let mut best: Option<(f32, f32, bool)> = None;
    for &(target, is_center) in candidates {
        let thresh = if is_center { 0.011 } else { 0.0085 };
        let dist = (raw - target).abs();
        if dist <= thresh {
            let better = match best {
                None => true,
                Some((best_dist, _, best_center)) => {
                    if is_center && !best_center && dist <= best_dist + 0.003 {
                        true
                    } else {
                        dist < best_dist
                    }
                }
            };
            if better {
                best = Some((dist, target, is_center));
            }
        }
    }
    if let Some((_, pos, is_center)) = best {
        (pos, Some(SnapLine { norm_pos: pos, is_center }))
    } else {
        (raw, None)
    }
}

fn draw_dashed_rect(
    painter: &egui::Painter,
    rect: egui::Rect,
    dash: f32,
    gap: f32,
    stroke: egui::Stroke,
) {
    let step = (dash + gap).max(2.0);
    let draw_edge = |a: egui::Pos2, b: egui::Pos2| {
        let vec = b - a;
        let len = vec.length();
        if len < 0.5 {
            return;
        }
        let dir = vec / len;
        let mut t = 0.0_f32;
        while t < len {
            let end = (t + dash).min(len);
            painter.line_segment([a + dir * t, a + dir * end], stroke);
            t += step;
        }
    };
    draw_edge(rect.left_top(), rect.right_top());
    draw_edge(rect.right_top(), rect.right_bottom());
    draw_edge(rect.right_bottom(), rect.left_bottom());
    draw_edge(rect.left_bottom(), rect.left_top());
}

fn yt_preview_pill_button(
    ui: &mut egui::Ui,
    height: f32,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let icon_sz = 14.5_f32;
    let gap = 5.5_f32;
    let pad_x = 9.0_f32;
    let galley = ui.painter().layout_no_wrap(
        "YT Preview".to_string(),
        egui::FontId::proportional(11.5),
        egui::Color32::WHITE,
    );
    let content_w = icon_sz + gap + galley.size().x;
    let w = (content_w + pad_x * 2.0).ceil();
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(w, height), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let (fill, border) = if active || pressed {
            (
                egui::Color32::from_rgb(218, 34, 38),
                egui::Color32::from_rgb(255, 118, 120),
            )
        } else if hovered {
            (
                egui::Color32::from_rgb(206, 38, 42),
                egui::Color32::from_rgb(248, 102, 106),
            )
        } else {
            (
                egui::Color32::from_rgb(176, 30, 34),
                egui::Color32::from_rgb(228, 74, 78),
            )
        };
        let p = ui.painter();
        p.rect(
            rect,
            egui::CornerRadius::same(12),
            fill,
            egui::Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
        let start_x = rect.center().x - content_w * 0.5;
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(start_x + icon_sz * 0.5, rect.center().y),
            egui::vec2(icon_sz, icon_sz),
        );
        icons::paint_icon(p, icon_rect, Icon::YouTube, egui::Color32::WHITE);
        p.galley(
            egui::pos2(icon_rect.right() + gap, rect.center().y - galley.size().y * 0.5),
            galley,
            egui::Color32::WHITE,
        );
    }
    if !tooltip.is_empty() {
        resp = resp.on_hover_text(tooltip);
    }
    resp
}

fn history_seek_icon_button(
    ui: &mut egui::Ui,
    size: f32,
    is_rewind: bool,
    tooltip: &str,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if ui.is_rect_visible(rect) {
        let (fill, border, fg) = if !enabled {
            (
                egui::Color32::from_rgb(38, 39, 43),
                egui::Color32::from_rgb(54, 55, 60),
                egui::Color32::from_rgb(100, 104, 112),
            )
        } else if pressed {
            (
                egui::Color32::from_rgb(44, 114, 200),
                egui::Color32::from_rgb(86, 164, 248),
                egui::Color32::WHITE,
            )
        } else if hovered {
            (
                egui::Color32::from_rgb(62, 64, 72),
                egui::Color32::from_rgb(98, 102, 114),
                egui::Color32::from_rgb(246, 248, 252),
            )
        } else {
            (
                egui::Color32::from_rgb(44, 45, 49),
                egui::Color32::from_rgb(64, 65, 72),
                egui::Color32::from_rgb(208, 212, 222),
            )
        };
        let p = ui.painter();
        p.rect(
            rect,
            egui::CornerRadius::same(4),
            fill,
            egui::Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
        let c = rect.center();
        let r = size * 0.23;
        let st = egui::Stroke::new(1.6_f32, fg);
        if is_rewind {
            let bx = (c.x - r).floor() + 0.5;
            p.line_segment([egui::pos2(bx, c.y - r), egui::pos2(bx, c.y + r)], st);
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(bx + 1.5, c.y),
                    egui::pos2(c.x + r, c.y - r),
                    egui::pos2(c.x + r, c.y + r),
                ],
                fg,
                egui::Stroke::NONE,
            ));
        } else {
            let bx = (c.x + r).floor() + 0.5;
            p.line_segment([egui::pos2(bx, c.y - r), egui::pos2(bx, c.y + r)], st);
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(bx - 1.5, c.y),
                    egui::pos2(c.x - r, c.y - r),
                    egui::pos2(c.x - r, c.y + r),
                ],
                fg,
                egui::Stroke::NONE,
            ));
        }
    }
    if !tooltip.is_empty() {
        resp = resp.on_hover_text(tooltip);
    }
    resp
}

fn draw_paintnet_rulers(
    painter: &egui::Painter,
    full_rect: egui::Rect,
    img_rect: egui::Rect,
    ruler_sz: f32,
    tw: u32,
    th: u32,
    hover_pos: Option<egui::Pos2>,
) {
    let ruler_bg = egui::Color32::from_rgb(36, 36, 36);
    let tick_col = egui::Color32::from_rgb(130, 130, 130);
    let border_col = egui::Color32::from_rgb(22, 22, 22);

    // Top ruler bar
    let top_bar = egui::Rect::from_min_max(
        egui::pos2(full_rect.left() + ruler_sz, full_rect.top()),
        egui::pos2(full_rect.right(), full_rect.top() + ruler_sz),
    );
    painter.rect_filled(top_bar, 0.0, ruler_bg);

    // Left ruler bar
    let left_bar = egui::Rect::from_min_max(
        egui::pos2(full_rect.left(), full_rect.top() + ruler_sz),
        egui::pos2(full_rect.left() + ruler_sz, full_rect.bottom()),
    );
    painter.rect_filled(left_bar, 0.0, ruler_bg);

    // Top-left corner square
    let corner = egui::Rect::from_min_size(full_rect.min, egui::vec2(ruler_sz, ruler_sz));
    painter.rect_filled(corner, 0.0, egui::Color32::from_rgb(30, 30, 30));

    // Horizontal ticks every 200 px
    let step = if tw >= 3000 { 400 } else { 200 };
    let mut x_px = 0u32;
    while x_px <= tw {
        let sx = img_rect.left() + (x_px as f32 / tw as f32) * img_rect.width();
        if sx >= top_bar.left() && sx <= top_bar.right() {
            painter.line_segment(
                [egui::pos2(sx, top_bar.bottom() - 6.0), egui::pos2(sx, top_bar.bottom())],
                egui::Stroke::new(1.0_f32, tick_col),
            );
            painter.text(
                egui::pos2(sx + 2.0, top_bar.top() + 1.0),
                egui::Align2::LEFT_TOP,
                format!("{x_px}"),
                egui::FontId::proportional(9.0),
                tick_col,
            );
        }
        x_px += step;
    }

    // Vertical ticks every 200 px
    let mut y_px = 0u32;
    while y_px <= th {
        let sy = img_rect.top() + (y_px as f32 / th as f32) * img_rect.height();
        if sy >= left_bar.top() && sy <= left_bar.bottom() {
            painter.line_segment(
                [egui::pos2(left_bar.right() - 6.0, sy), egui::pos2(left_bar.right(), sy)],
                egui::Stroke::new(1.0_f32, tick_col),
            );
        }
        y_px += step;
    }

    // Live blue cursor marker ticks on rulers (exact Paint.NET detail!)
    if let Some(p) = hover_pos {
        let cursor_col = egui::Color32::from_rgb(75, 165, 255);
        if p.x >= top_bar.left() && p.x <= top_bar.right() {
            painter.line_segment(
                [egui::pos2(p.x, top_bar.top()), egui::pos2(p.x, top_bar.bottom())],
                egui::Stroke::new(1.2_f32, cursor_col),
            );
        }
        if p.y >= left_bar.top() && p.y <= left_bar.bottom() {
            painter.line_segment(
                [egui::pos2(left_bar.left(), p.y), egui::pos2(left_bar.right(), p.y)],
                egui::Stroke::new(1.2_f32, cursor_col),
            );
        }
    }

    painter.line_segment(
        [top_bar.left_bottom(), top_bar.right_bottom()],
        egui::Stroke::new(1.0_f32, border_col),
    );
    painter.line_segment(
        [left_bar.right_top(), left_bar.right_bottom()],
        egui::Stroke::new(1.0_f32, border_col),
    );
}

fn menu_item(ui: &mut egui::Ui, label: &str, shortcut: &str) -> bool {
    ui.add(egui::Button::new(label).shortcut_text(shortcut))
        .clicked()
}

/// Renders a crisp Paint.NET 5 docked utility window matching `AeroDarkColorTheme` (FormBackColor 40,40,40 + dark title strip).
fn pdn_utility_box(ui: &mut egui::Ui, title: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(40, 40, 40))
        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(68, 68, 72)))
        .corner_radius(3.0)
        .show(ui, |ui| {
            // Paint.NET title header strip with subtle separator line
            egui::Frame::NONE
                .fill(egui::Color32::from_rgb(28, 28, 30))
                .inner_margin(egui::Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        egui::RichText::new(title)
                            .size(11.5)
                            .strong()
                            .color(egui::Color32::from_rgb(235, 237, 242)),
                    );
                });
            let sep_rect = ui.available_rect_before_wrap();
            ui.painter().line_segment(
                [
                    egui::pos2(sep_rect.left(), sep_rect.top()),
                    egui::pos2(sep_rect.right(), sep_rect.top()),
                ],
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(56, 56, 60)),
            );

            egui::Frame::NONE
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    add_contents(ui);
                });
        });
}

enum LayerThumbKind {
    Image(Option<egui::TextureId>),
    Text {
        fill: crate::model::GradientFill,
        sample: String,
    },
    Sticker {
        kind: StickerKind,
        color: [u8; 3],
    },
    BorderFrame {
        color: [u8; 3],
    },
    Solid([u8; 3]),
}

struct LayerRowResult {
    clicked: bool,
    double_clicked: bool,
    drag_started: bool,
    rect: egui::Rect,
    response: egui::Response,
}

/// Paint.NET 5 `VerticalImageStrip` layer row upgraded with crisp vector Eye & Lock toggles:
/// `[44x26 checkerboard preview]  [Layer Name / Meta]  [Lock]  [Eye]`
#[allow(clippy::too_many_arguments)]
fn pdn_vertical_layer_row(
    ui: &mut egui::Ui,
    id_salt: (&str, u64),
    title: &str,
    subtitle: &str,
    visible: &mut bool,
    mut locked: Option<&mut bool>,
    selected: bool,
    italic_title: bool,
    is_dragging: bool,
    thumb: LayerThumbKind,
    changed: &mut bool,
) -> LayerRowResult {
    let row_h = 34.0_f32;
    let row_w = ui.available_width().max(120.0);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(row_w, row_h), egui::Sense::click_and_drag());
    let hovered = response.hovered();

    // Right-aligned Eye toggle + optional Lock toggle hit rects
    let icon_sz = 15.0_f32;
    let eye_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 12.0, rect.center().y),
        egui::vec2(icon_sz, icon_sz),
    );
    let eye_hit = eye_rect.expand(3.5);
    let lock_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 31.0, rect.center().y),
        egui::vec2(icon_sz, icon_sz),
    );
    let lock_hit = lock_rect.expand(3.5);

    let pointer_in_eye = response
        .interact_pointer_pos()
        .map_or(false, |p| eye_hit.contains(p));
    let pointer_in_lock = locked.is_some()
        && response
            .interact_pointer_pos()
            .map_or(false, |p| lock_hit.contains(p));
    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let hover_in_eye = hover_pos.map_or(false, |p| eye_hit.contains(p));
    let hover_in_lock = locked.is_some() && hover_pos.map_or(false, |p| lock_hit.contains(p));

    if hover_in_eye || hover_in_lock {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // Paint.NET `SelectionHighlightRenderer` background + crisp 1px border
    let painter = ui.painter();
    if is_dragging {
        painter.rect_filled(rect, 2.0, egui::Color32::from_rgba_unmultiplied(64, 146, 236, 130));
        painter.rect_stroke(
            rect,
            2.0,
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(120, 195, 255)),
            egui::StrokeKind::Inside,
        );
    } else if selected {
        painter.rect_filled(rect, 2.0, egui::Color32::from_rgba_unmultiplied(52, 132, 224, 96));
        painter.rect_stroke(
            rect,
            2.0,
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(88, 168, 255)),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        painter.rect_filled(rect, 2.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18));
        painter.rect_stroke(
            rect,
            2.0,
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 38)),
            egui::StrokeKind::Inside,
        );
    }

    // Left 44x26 live layer thumbnail with drop shadow + checkerboard
    let thumb_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 5.0, rect.center().y - 13.0),
        egui::vec2(44.0, 26.0),
    );
    painter.rect_filled(
        thumb_rect.translate(egui::vec2(1.5, 1.5)),
        1.0,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 120),
    );
    icons::paint_checkerboard(painter, thumb_rect, 4.0);

    match thumb {
        LayerThumbKind::Image(Some(tex_id)) => {
            painter.image(
                tex_id,
                thumb_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                if *visible {
                    egui::Color32::WHITE
                } else {
                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 110)
                },
            );
        }
        LayerThumbKind::Image(None) => {
            painter.rect_filled(
                thumb_rect.shrink(2.0),
                1.0,
                egui::Color32::from_rgb(38, 44, 58),
            );
        }
        LayerThumbKind::Solid(rgb) => {
            painter.rect_filled(thumb_rect, 0.0, egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
        }
        LayerThumbKind::BorderFrame { color } => {
            let c = egui::Color32::from_rgb(color[0], color[1], color[2]);
            painter.rect_stroke(
                thumb_rect.shrink(3.5),
                0.0,
                egui::Stroke::new(2.0_f32, c),
                egui::StrokeKind::Inside,
            );
        }
        LayerThumbKind::Sticker { kind, color } => {
            let icon_box = egui::Rect::from_center_size(thumb_rect.center(), egui::vec2(20.0, 20.0));
            let st_icon = sticker_kind_to_icon(kind);
            icons::paint_icon(
                painter,
                icon_box.translate(egui::vec2(1.0, 1.0)),
                st_icon,
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 140),
            );
            let col = egui::Color32::from_rgba_unmultiplied(
                color[0],
                color[1],
                color[2],
                if *visible { 255 } else { 115 },
            );
            icons::paint_icon(painter, icon_box, st_icon, col);
        }
        LayerThumbKind::Text { fill, sample } => {
            let band = egui::Rect::from_center_size(
                thumb_rect.center(),
                egui::vec2(thumb_rect.width() - 6.0, 14.0),
            );
            let steps = 8;
            let sw = band.width() / steps as f32;
            for s in 0..steps {
                let t = s as f32 / (steps - 1) as f32;
                let rgb = fill.sample(t);
                let seg = egui::Rect::from_min_max(
                    egui::pos2(band.left() + s as f32 * sw, band.top()),
                    egui::pos2((band.left() + (s + 1) as f32 * sw + 0.5).min(band.right()), band.bottom()),
                );
                painter.rect_filled(
                    seg,
                    0.0,
                    egui::Color32::from_rgba_unmultiplied(
                        rgb[0],
                        rgb[1],
                        rgb[2],
                        if *visible { 235 } else { 105 },
                    ),
                );
            }
            let _ = sample;
            painter.rect_stroke(
                band,
                1.0,
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 120)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                thumb_rect.center() + egui::vec2(0.8, 0.8),
                egui::Align2::CENTER_CENTER,
                "Aa",
                egui::FontId::proportional(11.0),
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 180),
            );
            painter.text(
                thumb_rect.center(),
                egui::Align2::CENTER_CENTER,
                "Aa",
                egui::FontId::proportional(11.0),
                egui::Color32::WHITE,
            );
        }
    }
    painter.rect_stroke(
        thumb_rect,
        0.0,
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(18, 18, 20)),
        egui::StrokeKind::Outside,
    );

    // Middle Layer Name + Blend/Opacity metadata
    let text_left = thumb_rect.right() + 7.0;
    let text_right = if locked.is_some() {
        lock_rect.left() - 5.0
    } else {
        eye_rect.left() - 6.0
    };
    if text_right > text_left + 12.0 {
        let clip_rect = egui::Rect::from_min_max(
            egui::pos2(text_left, rect.top() + 2.0),
            egui::pos2(text_right, rect.bottom() - 2.0),
        );
        let tp = ui.painter_at(clip_rect);
        let name_col = if *visible {
            egui::Color32::from_rgb(242, 244, 248)
        } else {
            egui::Color32::from_rgb(138, 142, 150)
        };
        let sub_col = if selected {
            egui::Color32::from_rgb(198, 220, 248)
        } else {
            egui::Color32::from_rgb(148, 152, 162)
        };
        let mut job = egui::text::LayoutJob::default();
        job.append(
            title,
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(11.5),
                color: name_col,
                italics: italic_title || !*visible,
                ..Default::default()
            },
        );
        let galley = ui.fonts(|f| f.layout_job(job));
        tp.galley(egui::pos2(text_left, rect.top() + 4.0), galley, name_col);
        tp.text(
            egui::pos2(text_left, rect.top() + 19.0),
            egui::Align2::LEFT_TOP,
            subtitle,
            egui::FontId::proportional(9.5),
            sub_col,
        );
    }

    // Lock Toggle Icon (Text / Overlay / Sticker rows)
    if let Some(ref is_locked) = locked {
        let locked_val = **is_locked;
        if hover_in_lock {
            painter.rect_filled(
                lock_rect.expand(2.0),
                3.0,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            );
        }
        let lock_col = if locked_val {
            egui::Color32::from_rgb(252, 202, 82)
        } else if hover_in_lock {
            egui::Color32::from_rgb(218, 224, 236)
        } else if hovered || selected {
            egui::Color32::from_rgb(132, 138, 152)
        } else {
            egui::Color32::from_rgb(84, 88, 98)
        };
        icons::paint_icon(
            painter,
            lock_rect,
            if locked_val { Icon::Lock } else { Icon::Unlock },
            lock_col,
        );
    }

    // Right-aligned Eye Visibility Toggle Icon
    if hover_in_eye {
        painter.rect_filled(
            eye_rect.expand(2.0),
            3.0,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 26),
        );
    }
    let eye_col = if *visible {
        if hover_in_eye {
            egui::Color32::WHITE
        } else {
            egui::Color32::from_rgb(130, 196, 255)
        }
    } else if hover_in_eye {
        egui::Color32::from_rgb(215, 220, 232)
    } else {
        egui::Color32::from_rgb(112, 116, 126)
    };
    icons::paint_icon(
        painter,
        eye_rect,
        if *visible {
            Icon::EyeOpen
        } else {
            Icon::EyeClosed
        },
        eye_col,
    );

    let _ = id_salt;
    let mut clicked = false;
    let mut double_clicked = false;
    let in_controls = pointer_in_eye || pointer_in_lock;
    if response.clicked() {
        if pointer_in_eye {
            *visible = !*visible;
            *changed = true;
        } else if pointer_in_lock {
            if let Some(lk) = locked.as_deref_mut() {
                *lk = !*lk;
                *changed = true;
            }
        } else {
            clicked = true;
        }
    }
    if response.double_clicked() && !in_controls {
        double_clicked = true;
        clicked = true;
    }
    let drag_started = response.drag_started() && !in_controls;

    LayerRowResult {
        clicked,
        double_clicked,
        drag_started,
        rect,
        response,
    }
}

/// Exact Paint.NET 5 Dark Theme palette (`PaintDotNet.VisualStyling.AeroDarkColorTheme`).
fn configure_paintnet_dark_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = egui::Color32::from_rgb(40, 40, 40);      // FormBackColor
    visuals.panel_fill = egui::Color32::from_rgb(32, 32, 32);       // ToolBar / StatusBackFillColor
    visuals.faint_bg_color = egui::Color32::from_rgb(44, 44, 46);
    visuals.extreme_bg_color = egui::Color32::from_rgb(30, 30, 30); // ContentBackColor
    visuals.window_stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(104, 104, 104)); // BorderOuterColor

    visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(40, 40, 40);
    visuals.widgets.noninteractive.bg_stroke =
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(70, 70, 74)); // SeparatorTopColor
    visuals.widgets.noninteractive.fg_stroke =
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(235, 237, 240));
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(52, 52, 56);
    visuals.widgets.inactive.weak_bg_fill = egui::Color32::from_rgb(46, 46, 50);
    visuals.widgets.inactive.bg_stroke =
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(72, 72, 76));
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(2);
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(66, 68, 74);
    visuals.widgets.hovered.bg_stroke =
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(102, 104, 112));
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(2);
    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(45, 123, 214);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(2);
    visuals.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(52, 132, 224, 135);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(88, 168, 255));

    ctx.set_visuals(visuals);
}

fn is_supported_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp" | "pdn"
            )
        })
        .unwrap_or(false)
}

#[cfg(windows)]
extern "system" {
    fn GetAsyncKeyState(vkey: i32) -> i16;
}

/// Detects rising edge of Ctrl+V (including synthetic Ctrl+V injected by Win+V Clipboard History!)
/// since egui-winit 0.31 swallows Ctrl+V without emitting any event when clipboard has an image.
#[cfg(windows)]
fn poll_windows_ctrl_v(ctx: &egui::Context, prev_down: &mut bool) -> bool {
    const VK_CONTROL: i32 = 0x11;
    const VK_V: i32 = 0x56;
    // Always read both states every frame so bit 0x0001 never carries stale presses from other apps
    let ctrl_state = unsafe { GetAsyncKeyState(VK_CONTROL) as u16 };
    let v_state = unsafe { GetAsyncKeyState(VK_V) as u16 };

    let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
    if !focused {
        *prev_down = false;
        return false;
    }

    let ctrl_down = (ctrl_state & 0x8000) != 0 || ctx.input(|i| i.modifiers.ctrl);
    let ctrl_recent = ctrl_down || (ctrl_state & 0x0001) != 0;
    let v_down = (v_state & 0x8000) != 0;
    let v_pressed_since = (v_state & 0x0001) != 0;

    let now_combo = ctrl_down && v_down;
    // Catches both normal Ctrl+V hold and ultra-fast synthetic Ctrl+V from Win+V Clipboard History!
    let triggered = (now_combo && !*prev_down) || (ctrl_recent && v_pressed_since && !*prev_down);
    *prev_down = now_combo;
    triggered
}

#[cfg(not(windows))]
fn poll_windows_ctrl_v(_ctx: &egui::Context, _prev_down: &mut bool) -> bool {
    false
}

#[cfg(windows)]
fn clipboard_has_image_or_file() -> bool {
    use clipboard_win::{formats, is_format_avail, register_format};
    if is_format_avail(formats::CF_BITMAP)
        || is_format_avail(formats::CF_DIB)
        || is_format_avail(formats::CF_DIBV5)
        || is_format_avail(formats::CF_HDROP)
    {
        return true;
    }
    if let Some(png_fmt) = register_format("PNG") {
        if is_format_avail(png_fmt.get()) {
            return true;
        }
    }
    false
}

#[cfg(not(windows))]
fn clipboard_has_image_or_file() -> bool {
    false
}

/// Bulletproof Windows clipboard image reader supporting:
/// 1. PNG stream (Paint.NET, Discord, Chrome, Firefox, ShareX)
/// 2. CF_BITMAP / CF_DIB (Windows Snipping Tool, Win+V Clipboard History, PrintScreen)
/// 3. arboard DIB/DIBV5 fallback
/// 4. CF_HDROP copied image files from Windows File Explorer (Ctrl+C on a file)
/// 5. Quoted image file paths ("Copy as path" in Windows 11 Explorer)
fn read_image_from_system_clipboard() -> Result<(RgbaImage, String), String> {
    #[cfg(windows)]
    {
        use clipboard_win::{formats, get_clipboard, register_format};

        // 1. Registered "PNG" clipboard format (preserves alpha & full quality!)
        if let Some(png_fmt) = register_format("PNG") {
            if let Ok(bytes) = get_clipboard::<Vec<u8>, _>(formats::RawData(png_fmt.get())) {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    return Ok((img.to_rgba8(), "clipboard PNG".to_string()));
                }
            }
        }

        // 2. Windows CF_BITMAP / CF_DIB (handles Win+V Clipboard History & Snipping Tool!)
        if let Ok(bmp_bytes) = get_clipboard::<Vec<u8>, _>(formats::Bitmap) {
            if let Ok(img) = image::load_from_memory(&bmp_bytes) {
                return Ok((img.to_rgba8(), "clipboard bitmap".to_string()));
            }
        }

        // 3. Copied files from Windows Explorer (CF_HDROP)
        if let Ok(files) = get_clipboard::<Vec<String>, _>(formats::FileList) {
            for f in files {
                let p = PathBuf::from(&f);
                if is_supported_image_path(&p) && p.is_file() {
                    let img = load_background_image(&p)?;
                    let name = p
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("file")
                        .to_string();
                    return Ok((img, format!("file '{name}'")));
                }
            }
        }
    }

    // 4. arboard cross-platform image fallback
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if let Ok(img_data) = cb.get_image() {
            let w = img_data.width as u32;
            let h = img_data.height as u32;
            if let Some(rgba) = RgbaImage::from_raw(w, h, img_data.bytes.into_owned()) {
                return Ok((rgba, "clipboard image".to_string()));
            }
        }
        // 5. Text path fallback (e.g. Explorer "Copy as path")
        if let Ok(txt) = cb.get_text() {
            let cleaned = txt.trim().trim_matches('"');
            let p = PathBuf::from(cleaned);
            if is_supported_image_path(&p) && p.is_file() {
                let img = load_background_image(&p)?;
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("file")
                    .to_string();
                return Ok((img, format!("path '{name}'")));
            }
        }
    }

    Err("No image or image file found on the Windows clipboard".to_string())
}

/// Generates a vibrant Minecraft-inspired sunlit scene backdrop for the New Project style picker cards.
fn make_style_preview_backdrop(w: u32, h: u32) -> RgbaImage {
    let mut img = RgbaImage::new(w, h);
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;

    for y in 0..h {
        let ny = y as f32 / hf;
        for x in 0..w {
            let nx = x as f32 / wf;

            // Sunlit forest/sky gradient with warm golden sunbeam from top-center
            let (mut r, mut g, mut b) = if ny < 0.56 {
                let t = (ny / 0.56).clamp(0.0, 1.0);
                (
                    38.0 + t * 56.0,
                    92.0 + t * 72.0,
                    155.0 - t * 48.0,
                )
            } else {
                let t = ((ny - 0.56) / 0.44).clamp(0.0, 1.0);
                (
                    42.0 - t * 14.0,
                    118.0 - t * 38.0,
                    32.0 - t * 10.0,
                )
            };

            // Subtle voxel block grid texture
            let bx = ((nx * 20.0).floor() as i32) & 1;
            let by = ((ny * 12.0).floor() as i32) & 1;
            if (bx ^ by) == 0 {
                r += 7.0;
                g += 9.0;
                b += 5.0;
            }

            // Warm golden sunlight burst behind center characters
            let sun_dx = (nx - 0.46) * 1.4;
            let sun_dy = ny - 0.24;
            let sun_d = sun_dx.hypot(sun_dy);
            let sun_glow = (1.0 - sun_d * 1.25).clamp(0.0, 1.0).powf(2.0);
            r += sun_glow * 135.0;
            g += sun_glow * 118.0;
            b += sun_glow * 42.0;

            // Left stylized character silhouette (dark purple/blue armor + cyan diamond sword glint)
            if nx > 0.08 && nx < 0.30 && ny > 0.22 && ny < 0.88 {
                let head = ny < 0.44 && nx > 0.12 && nx < 0.26;
                if head {
                    r = r * 0.25 + 180.0;
                    g = g * 0.25 + 162.0;
                    b = b * 0.25 + 150.0;
                } else if ny >= 0.44 {
                    r = r * 0.2 + 54.0;
                    g = g * 0.2 + 38.0;
                    b = b * 0.2 + 112.0;
                }
            }
            // Diagonal cyan diamond sword streak
            let sw_dist = ((nx - 0.33) + (ny - 0.45) * 0.65).abs();
            if nx > 0.24 && nx < 0.42 && ny > 0.26 && ny < 0.62 && sw_dist < 0.022 {
                r = 65.0;
                g = 235.0;
                b = 248.0;
            }

            // Right stylized character silhouette (bright orange glowing player)
            if nx > 0.64 && nx < 0.86 && ny > 0.26 && ny < 0.88 {
                let head = ny < 0.47 && nx > 0.68 && nx < 0.82;
                if head || ny >= 0.47 {
                    r = r * 0.15 + 225.0;
                    g = g * 0.15 + 128.0;
                    b = b * 0.15 + 18.0;
                }
            }

            img.put_pixel(
                x,
                y,
                image::Rgba([
                    r.clamp(0.0, 255.0) as u8,
                    g.clamp(0.0, 255.0) as u8,
                    b.clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }
    img
}
