use crate::fonts::FontLibrary;
use crate::model::{
    apply_style_preset, lerp_rgb, BlendMode, GradientCategory, GradientPreset, LayerRef,
    MaskBrushStroke, OuterRimMode, OverlayLayer, ResolutionPreset, TextAlign, TextLayer,
    ThumbnailProject, GRADIENT_PRESETS,
};
use crate::pdn::load_background_image;
use crate::projects::{self, ProjectSummary};
use crate::render::{LayerBounds, RenderEngine};
use crate::updater::{self, ReleaseUpdate, UpdateEvent};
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
    BorderFrame,
    Background,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragTarget {
    Text(u64),
    Overlay(u64),
    Background,
}

#[derive(Debug, Clone, Copy)]
struct DragState {
    target: DragTarget,
    start_mouse_norm: (f32, f32),
    start_pos: (f32, f32),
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
    renaming_layer: Option<LayerRef>,
    layer_rename_buf: String,
    layer_drag_src: Option<LayerRef>,
    layer_props_modal: Option<LayerPropsModal>,
    overlay_thumbs: HashMap<String, egui::TextureHandle>,
    font_search: String,
    gradient_cat_filter: Option<GradientCategory>,
    sync_all_text_style: bool,
    grad_rng_seed: u64,

    canvas_tool: CanvasTool,
    brush_radius: f32,
    brush_softness: f32,
    compare_original: bool,
    high_res_preview: bool,
    show_rulers: bool,
    show_history_panel: bool,
    show_shortcuts_modal: bool,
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
    snap_guide_x: bool,
    snap_guide_y: bool,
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
            renaming_layer: None,
            layer_rename_buf: String::new(),
            layer_drag_src: None,
            layer_props_modal: None,
            overlay_thumbs: HashMap::new(),
            font_search: String::new(),
            gradient_cat_filter: None,
            sync_all_text_style: true,
            grad_rng_seed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64 | 1)
                .unwrap_or(0x9E37_79B9_7F4A_7C15),
            canvas_tool: CanvasTool::MoveLayers,
            brush_radius: 0.09,
            brush_softness: 0.55,
            compare_original: false,
            high_res_preview: false,
            show_rulers: true,
            show_history_panel: true,
            show_shortcuts_modal: false,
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
            snap_guide_x: false,
            snap_guide_y: false,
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
            SelectedLayerKind::BorderFrame => Some(LayerRef::BorderFrame),
            SelectedLayerKind::Background => None,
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
            SelectedLayerKind::BorderFrame | SelectedLayerKind::Background => true,
        };
        if !valid {
            if let Some(t) = self.project.texts.first() {
                self.selected_layer = SelectedLayerKind::Text(t.id);
            } else if let Some(o) = self.project.overlays.first() {
                self.selected_layer = SelectedLayerKind::Overlay(o.id);
            } else {
                self.selected_layer = SelectedLayerKind::BorderFrame;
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
                target: DragTarget::Text(_) | DragTarget::Overlay(_),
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

    fn new_blank_project(&mut self) {
        self.commit_history_now(None);
        let font = self.fonts.default_font_name.clone();
        self.project = ThumbnailProject::new_default(font);
        self.project.sync_layer_order();
        self.selected_layer = SelectedLayerKind::Text(1);
        self.renaming_layer = None;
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
        self.set_status("Started new project (Ctrl+N)", false);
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
                    self.new_blank_project();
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

        // Single-key Paint.NET tool hotkeys (when not typing in a text box!)
        if !ctrl && !shift {
            if ctx.input(|i| i.key_pressed(egui::Key::M)) {
                self.canvas_tool = CanvasTool::MoveLayers;
            } else if ctx.input(|i| i.key_pressed(egui::Key::T)) {
                self.canvas_tool = CanvasTool::TextTool;
            } else if ctx.input(|i| i.key_pressed(egui::Key::B)) {
                self.canvas_tool = CanvasTool::PaintSharpMask;
            } else if ctx.input(|i| i.key_pressed(egui::Key::Z)) {
                self.canvas_tool = CanvasTool::PickBlurCenter;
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
                        self.selected_layer = match new_ref {
                            LayerRef::Text(id) => SelectedLayerKind::Text(id),
                            LayerRef::Overlay(id) => SelectedLayerKind::Overlay(id),
                            LayerRef::BorderFrame => SelectedLayerKind::BorderFrame,
                        };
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
        if self.project.texts.is_empty() {
            let id = self.project.alloc_id();
            self.project
                .texts
                .push(TextLayer::default_title(id, self.fonts.default_font_name.clone()));
        }
        if self.project.texts.len() < 2 {
            let id = self.project.alloc_id();
            self.project.texts.push(TextLayer::default_subtitle(
                id,
                self.fonts.default_font_name.clone(),
            ));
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
                let ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
                if ctrl && ctx.input(|i| i.key_pressed(egui::Key::N)) {
                    self.new_blank_project();
                    return;
                }
                if poll_windows_ctrl_v(ctx, &mut self.prev_win_ctrl_v) {
                    self.new_blank_project();
                    self.paste_background_from_clipboard();
                    return;
                }
            }
            self.ui_home_projects_screen(ctx);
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
            .exact_height(34.0)
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(40, 40, 40))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(56, 56, 56)))
                    .inner_margin(egui::Margin::symmetric(8, 4)),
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
        // 4. RIGHT DOCK — PAINT.NET "PROPERTIES / EFFECTS" + "LAYERS" + "HISTORY"
        // ============================================================
        egui::SidePanel::right("pdn_right_dock")
            .resizable(true)
            .default_width(305.0)
            .min_width(275.0)
            .max_width(400.0)
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(34, 34, 34))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 54, 54)))
                    .inner_margin(egui::Margin::same(6)),
            )
            .show(ctx, |ui| {
                let dock_h = ui.available_height();
                let layers_reserve = 285.0_f32;
                let effects_max_h = (dock_h - layers_reserve).max(170.0);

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

        // Paint.NET F4 Layer Properties modal dialog (live preview + Cancel revert)
        self.ui_layer_properties_modal(ctx);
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
                        ("Ctrl + N", "New Thumbnail Project"),
                        ("Ctrl + Shift + N", "Add New Text Layer"),
                        ("Ctrl + J", "Duplicate Selected Layer"),
                        ("F4", "Layer Properties (Blend Mode & Opacity)"),
                        ("Ctrl + Z", "Undo"),
                        ("Ctrl + Y / Ctrl + Shift + Z", "Redo"),
                        ("Ctrl + O", "Open Background (PNG / JPG / PDN)"),
                        ("Ctrl + Shift + O", "Add Overlay Image (ClickGUI / Logo)"),
                        ("Ctrl + V", "Paste Screenshot from Clipboard"),
                        ("Ctrl + C", "Copy Full-Res Thumbnail to Clipboard"),
                        ("Ctrl + S", "Save PNG (overwrite last path)"),
                        ("Ctrl + Shift + S", "Save PNG As..."),
                        ("Ctrl + E", "Export JPG"),
                        ("Ctrl + B", "Toggle Paint.NET Border Frame"),
                        ("Ctrl + G", "Toggle Text Glow"),
                        ("Ctrl + D", "Center Title & Subtitle"),
                        ("Ctrl + R", "Reset to Default Style"),
                        ("Ctrl + 1 .. 8", "Apply Style Presets"),
                        ("Ctrl + L / Ctrl + Shift + P", "Load / Save Preset JSON"),
                        ("Ctrl + + / - / 0 / Scroll", "Zoom In / Out / Fit Window"),
                        ("Scroll (over Canvas)", "Resize Selected Layer (Title / Sub / Overlay)"),
                        ("M / T / B / Z", "Move / Text / Sharp Brush / Blur Center"),
                        ("Hold Space", "Compare Original (Before / After)"),
                        ("Esc", "Exit Text Input / Switch to Move Tool"),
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
                if menu_item(ui, "New Project", "Ctrl+N") {
                    self.new_blank_project();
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
                ui.checkbox(&mut self.show_history_panel, "History Window");
                ui.checkbox(&mut self.compare_original, "Before / After (Hold Space)");
                if ui.checkbox(&mut self.high_res_preview, "HD 720p Preview").changed() {
                    self.orig_tex = None;
                    self.dirty = true;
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
                let can_dup_del = matches!(
                    sel_ref,
                    Some(LayerRef::Text(_)) | Some(LayerRef::Overlay(_))
                );
                let can_up = sel_ref.map_or(false, |r| self.project.can_move_up(r));
                let can_down = sel_ref.map_or(false, |r| self.project.can_move_down(r));

                if menu_item(ui, "Add New Text Layer", "Ctrl+Shift+N") {
                    let font = self.fonts.default_font_name.clone();
                    let new_id = self.project.add_text_layer(font, sel_ref);
                    self.selected_layer = SelectedLayerKind::Text(new_id);
                    self.commit_history_now(Some("Add Text Layer"));
                    self.dirty = true;
                    ui.close_menu();
                }
                if menu_item(ui, "Import From File...", "Ctrl+Shift+O") {
                    self.open_overlay_dialog();
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .add_enabled(
                        can_dup_del,
                        egui::Button::new("Duplicate Layer").shortcut_text("Ctrl+J"),
                    )
                    .clicked()
                {
                    if let Some(r) = sel_ref {
                        if let Some(new_ref) = self.project.duplicate_layer(r) {
                            self.selected_layer = match new_ref {
                                LayerRef::Text(id) => SelectedLayerKind::Text(id),
                                LayerRef::Overlay(id) => SelectedLayerKind::Overlay(id),
                                LayerRef::BorderFrame => SelectedLayerKind::BorderFrame,
                            };
                            self.commit_history_now(Some("Duplicate Layer"));
                            self.dirty = true;
                        }
                    }
                    ui.close_menu();
                }
                if ui
                    .add_enabled(can_dup_del, egui::Button::new("Delete Layer"))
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
            // Paint.NET quick action buttons (clean text, zero tofu glyphs)
            let proj_btn = egui::Button::new(
                egui::RichText::new("Projects").strong().color(egui::Color32::from_rgb(145, 200, 255)),
            );
            if ui
                .add(proj_btn)
                .on_hover_text("Browse all saved thumbnail projects (Ctrl+P)")
                .clicked()
            {
                let ctx = ui.ctx().clone();
                self.open_projects_gallery(&ctx);
            }
            if ui
                .button("Save Project")
                .on_hover_text("Save current thumbnail into your Projects Gallery")
                .clicked()
            {
                let ctx = ui.ctx().clone();
                self.save_current_project(&ctx, false);
            }
            ui.separator();
            if ui.button("Open").on_hover_text("Open Background (Ctrl+O)").clicked() {
                self.open_background_dialog();
            }
            if ui.button("Copy").on_hover_text("Copy Thumbnail (Ctrl+C)").clicked() {
                self.copy_full_res_to_clipboard();
            }
            if ui.button("Paste").on_hover_text("Paste Screenshot (Ctrl+V)").clicked() {
                self.paste_background_from_clipboard();
            }
            ui.separator();

            let can_undo = !self.undo_stack.is_empty() || self.project != self.committed_project;
            if ui
                .add_enabled(can_undo, egui::Button::new("Undo"))
                .on_hover_text("Undo (Ctrl+Z)")
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled(!self.redo_stack.is_empty(), egui::Button::new("Redo"))
                .on_hover_text("Redo (Ctrl+Y)")
                .clicked()
            {
                self.redo();
            }
            ui.separator();

            // Paint.NET-style Font & Quick Text Bar right on the top toolbar!
            if let Some(target_idx) = self.active_text_index() {
                ui.label(egui::RichText::new("Font:").weak().size(12.0));
                let cur_font = self.project.texts[target_idx].font_name.clone();
                let mut picked_font: Option<String> = None;
                egui::ComboBox::from_id_salt("pdn_top_font")
                    .selected_text(&cur_font)
                    .width(175.0)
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
                if let Some(new_font) = picked_font {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.font_name = new_font.clone();
                        }
                    } else if let Some(t) = self.project.texts.get_mut(target_idx) {
                        t.font_name = new_font;
                    }
                    self.mark_edit("Change Font");
                }

                ui.label(egui::RichText::new("Size:").weak().size(12.0));
                if ui
                    .add(
                        egui::DragValue::new(&mut self.project.texts[target_idx].font_size)
                            .speed(2.0)
                            .range(24.0..=460.0)
                            .suffix(" px"),
                    )
                    .changed()
                {
                    self.mark_edit("Text Size");
                }

                ui.separator();

                let mut gl = self.project.texts[target_idx].glow_enabled;
                if ui.checkbox(&mut gl, "Glow").on_hover_text("Toggle Text Glow (Ctrl+G)").changed() {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.glow_enabled = gl;
                        }
                    } else if let Some(t) = self.project.texts.get_mut(target_idx) {
                        t.glow_enabled = gl;
                    }
                    self.mark_edit("Toggle Glow");
                }
                let mut sh = self.project.texts[target_idx].shadow_enabled;
                if ui.checkbox(&mut sh, "Shadow").changed() {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.shadow_enabled = sh;
                        }
                    } else if let Some(t) = self.project.texts.get_mut(target_idx) {
                        t.shadow_enabled = sh;
                    }
                    self.mark_edit("Toggle Shadow");
                }
                let mut ol = self.project.texts[target_idx].outline_enabled;
                if ui.checkbox(&mut ol, "Outline").changed() {
                    if self.sync_all_text_style {
                        for t in &mut self.project.texts {
                            t.outline_enabled = ol;
                        }
                    } else if let Some(t) = self.project.texts.get_mut(target_idx) {
                        t.outline_enabled = ol;
                    }
                    self.mark_edit("Toggle Outline");
                }
            }
            if ui
                .checkbox(&mut self.project.frame.enabled, "Border")
                .on_hover_text("Toggle Paint.NET Border Frame (Ctrl+B)")
                .changed()
            {
                self.mark_edit("Toggle Border");
            }

            if self.canvas_tool == CanvasTool::PaintSharpMask {
                ui.separator();
                ui.label(egui::RichText::new("Brush:").weak().size(12.0));
                ui.add(egui::Slider::new(&mut self.brush_radius, 0.02..=0.25).show_value(false));
                if ui.small_button("Clear Mask").clicked() {
                    self.project.sharp_strokes.clear();
                    self.mark_edit("Clear Sharp Mask");
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let save_btn = egui::Button::new(
                    egui::RichText::new("Export PNG")
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(egui::Color32::from_rgb(45, 123, 214));
                if ui.add(save_btn).on_hover_text("Save PNG (Ctrl+S)").clicked() {
                    self.export_image(false, true);
                }
            });
        });
    }

    /// Paint.NET Floating-style "Tools" Utility Window (aligned 2-column grid)
    fn ui_pdn_tools_window(&mut self, ui: &mut egui::Ui) {
        pdn_utility_box(ui, "Tools", |ui| {
            let gap = 4.0_f32;
            let btn_w = ((ui.available_width() - gap) * 0.5).floor().max(60.0);
            let btn_h = 26.0_f32;

            let tools = [
                (CanvasTool::MoveLayers, "Move", "Move Text & Overlays (M)"),
                (CanvasTool::TextTool, "Text", "Text Mode (T)"),
                (
                    CanvasTool::PaintSharpMask,
                    "Brush",
                    "Paint Sharp Sword/Player Cutout (B)\nLeft-drag = Sharp, Right-drag = Blur",
                ),
                (
                    CanvasTool::PickBlurCenter,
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
                    for (i, (tool, label, tip)) in tools.iter().enumerate() {
                        let active = self.canvas_tool == *tool;
                        let btn = egui::Button::new(
                            egui::RichText::new(*label).size(12.0).color(if active {
                                egui::Color32::WHITE
                            } else {
                                egui::Color32::from_rgb(224, 226, 230)
                            }),
                        )
                        .min_size(egui::vec2(btn_w, btn_h))
                        .fill(if active {
                            egui::Color32::from_rgb(45, 123, 214)
                        } else {
                            egui::Color32::from_rgb(50, 50, 50)
                        });
                        if ui.add(btn).on_hover_text(*tip).clicked() {
                            self.canvas_tool = *tool;
                        }
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }

                    // Bottom row inside the SAME grid so left/right edges match 100% pixel-perfectly!
                    let ov_btn = egui::Button::new(egui::RichText::new("+ Overlay").size(12.0))
                        .min_size(egui::vec2(btn_w, btn_h))
                        .fill(egui::Color32::from_rgb(50, 50, 50));
                    if ui
                        .add(ov_btn)
                        .on_hover_text("Add PNG / ClickGUI Overlay (Ctrl+Shift+O)")
                        .clicked()
                    {
                        self.open_overlay_dialog();
                    }

                    let ctr_btn = egui::Button::new(egui::RichText::new("Center").size(12.0))
                        .min_size(egui::vec2(btn_w, btn_h))
                        .fill(egui::Color32::from_rgb(50, 50, 50));
                    if ui
                        .add(ctr_btn)
                        .on_hover_text("Center Text (Ctrl+D)")
                        .clicked()
                    {
                        self.center_text_layers();
                        self.mark_edit("Center Text");
                    }
                    ui.end_row();
                });
        });
    }

    /// Paint.NET Floating-style "Colors" Utility Window (Start/Mid/End + 72+ Categorized Gradients)
    fn ui_pdn_colors_window(&mut self, ui: &mut egui::Ui) {
        pdn_utility_box(ui, "Colors", |ui| {
            let Some(target_idx) = self.active_text_index() else {
                ui.label(
                    egui::RichText::new("No text layers. Click + Text in Layers.")
                        .size(11.5)
                        .weak(),
                );
                return;
            };
            let mut fill = self.project.texts[target_idx].fill.clone();
            let mut fill_changed = false;
            let mut edit_label = "Text Color".to_string();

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

            // Row 1: Start | Mid (optional 3-stop) | End | Swap (<>)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Start").size(10.5).weak());
                    fill_changed |= ui.color_edit_button_srgb(&mut fill.color_start).changed();
                });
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

            // Row 2: Sync All + Rand
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.sync_all_text_style, "Sync All")
                    .on_hover_text(
                        "Apply fill & gradients to all text layers.\nUncheck to style the selected Title or Subtitle independently.",
                    );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Rand")
                                    .size(11.0)
                                    .color(egui::Color32::from_rgb(230, 236, 245)),
                            )
                            .fill(egui::Color32::from_rgb(54, 62, 76)),
                        )
                        .on_hover_text("Apply a random gradient from the visible category")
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
                                && (fill.angle_deg - gp.angle_deg).abs() < 1.0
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
                if fill.use_gradient {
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

            if fill.use_gradient {
                fill_changed |= ui
                    .add(
                        egui::Slider::new(&mut fill.angle_deg, 0.0..=180.0)
                            .text("°")
                            .step_by(1.0),
                    )
                    .changed();
            }

            if fill_changed {
                if self.sync_all_text_style {
                    for t in &mut self.project.texts {
                        t.fill = fill.clone();
                    }
                } else if let Some(t) = self.project.texts.get_mut(target_idx) {
                    t.fill = fill.clone();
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
                if !self.sync_all_text_style {
                    let target_name = self
                        .project
                        .texts
                        .get(target_idx)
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

            // Scrollable 4-column Smooth 20-step Gradient Swatch Grid (72+ presets)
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
                                    && fill.color_mid == gp.mid
                                    && fill.color_end == gp.end
                                    && (fill.angle_deg - gp.angle_deg).abs() < 1.0;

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
                } else if let Some(t) = self.project.texts.get_mut(target_idx) {
                    apply_to(t);
                }
                self.mark_edit(&format!("Gradient: {}", gp.name));
                self.set_status(format!("Gradient: {} ({:.0}°)", gp.name, gp.angle_deg), false);
            }
        });
    }

    /// Right-Top Paint.NET "Text & Effects" Inspector Window
    fn ui_pdn_effects_window(&mut self, ui: &mut egui::Ui) {
        pdn_utility_box(ui, "Text & Effects", |ui| {
            let target_idx = self.active_text_index();

            if let Some(tidx) = target_idx {
                let layer_label = self.project.texts[tidx].name.clone();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("{layer_label}:")).size(12.0));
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

                // Quick Subtitle box when editing primary Title on standard 2-text layout
                if tidx == 0 && self.project.texts.len() >= 2 && self.project.texts[1].name == "Subtitle" {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Sub: ").size(12.0));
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

                // Size + Align for active text layer
                if ui
                    .add(
                        egui::Slider::new(&mut self.project.texts[tidx].font_size, 24.0..=460.0)
                            .text("Text Size"),
                    )
                    .changed()
                {
                    self.mark_edit("Text Size");
                }
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Align:").size(11.5).weak());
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
                });

                if self.project.texts[tidx].glow_enabled {
                    let mut gi = self.project.texts[tidx].glow_intensity;
                    let mut gr = self.project.texts[tidx].glow_radius;
                    let mut gm = self.project.texts[tidx].glow_match_text;
                    let mut gc = self.project.texts[tidx].glow_color;
                    if ui
                        .add(egui::Slider::new(&mut gi, 0.0..=1.5).text("Glow"))
                        .changed()
                    {
                        if self.sync_all_text_style {
                            for t in &mut self.project.texts {
                                t.glow_intensity = gi;
                            }
                        } else if let Some(t) = self.project.texts.get_mut(tidx) {
                            t.glow_intensity = gi;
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
                        } else if let Some(t) = self.project.texts.get_mut(tidx) {
                            t.glow_radius = gr;
                        }
                        self.mark_edit("Glow Radius");
                    }
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut gm, "Match Text").changed() {
                            if self.sync_all_text_style {
                                for t in &mut self.project.texts {
                                    t.glow_match_text = gm;
                                }
                            } else if let Some(t) = self.project.texts.get_mut(tidx) {
                                t.glow_match_text = gm;
                            }
                            self.mark_edit("Glow Match Text");
                        }
                        if !gm {
                            ui.label(egui::RichText::new("Color:").size(11.5));
                            if ui.color_edit_button_srgb(&mut gc).changed() {
                                if self.sync_all_text_style {
                                    for t in &mut self.project.texts {
                                        t.glow_color = gc;
                                    }
                                } else if let Some(t) = self.project.texts.get_mut(tidx) {
                                    t.glow_color = gc;
                                }
                                self.mark_edit("Glow Color");
                            }
                        }
                    });
                }

                if self.project.texts[tidx].outline_enabled {
                    let mut ow = self.project.texts[tidx].outline_width;
                    let mut oc = self.project.texts[tidx].outline_color;
                    if ui
                        .add(egui::Slider::new(&mut ow, 1.0..=24.0).text("Outline px"))
                        .changed()
                    {
                        if self.sync_all_text_style {
                            for t in &mut self.project.texts {
                                t.outline_width = ow;
                            }
                        } else if let Some(t) = self.project.texts.get_mut(tidx) {
                            t.outline_width = ow;
                        }
                        self.mark_edit("Outline Width");
                    }
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Outline Color:").size(11.5));
                        if ui.color_edit_button_srgb(&mut oc).changed() {
                            if self.sync_all_text_style {
                                for t in &mut self.project.texts {
                                    t.outline_color = oc;
                                }
                            } else if let Some(t) = self.project.texts.get_mut(tidx) {
                                t.outline_color = oc;
                            }
                            self.mark_edit("Outline Color");
                        }
                    });
                }
            } else {
                ui.label(
                    egui::RichText::new("No text layers (click + Text in Layers)")
                        .size(11.5)
                        .weak(),
                );
            }

            ui.separator();
            ui.label(egui::RichText::new("Blurs (Whole Background)").size(11.5).strong());
            if ui
                .add(
                    egui::Slider::new(&mut self.project.blur.gaussian_blur, 0.0..=30.0)
                        .text("Gaussian"),
                )
                .changed()
            {
                self.mark_edit("Gaussian Blur");
            }
            if ui
                .add(
                    egui::Slider::new(&mut self.project.blur.zoom_blur, 0.0..=100.0)
                        .text("Zoom Blur"),
                )
                .changed()
            {
                self.mark_edit("Zoom Blur");
            }
            if ui
                .add(
                    egui::Slider::new(&mut self.project.blur.radial_blur_deg, 0.0..=20.0)
                        .text("Radial °"),
                )
                .changed()
            {
                self.mark_edit("Radial Blur");
            }

            ui.separator();
            ui.label(egui::RichText::new("Border & Brightness").size(11.5).strong());
            if ui
                .add(
                    egui::Slider::new(&mut self.project.grade.brightness, -0.35..=0.35)
                        .text("BG Bright"),
                )
                .changed()
            {
                self.mark_edit("BG Brightness");
            }
            if self.project.frame.enabled {
                if self.project.frame.rim_mode == OuterRimMode::LightlyBlurred {
                    if ui
                        .add(
                            egui::Slider::new(&mut self.project.frame.rim_blur, 0.0..=16.0)
                                .text("Border Blur"),
                        )
                        .changed()
                    {
                        self.mark_edit("Border Blur");
                    }
                }
                if self.project.frame.rim_mode != OuterRimMode::SolidColor {
                    if ui
                        .add(
                            egui::Slider::new(&mut self.project.frame.rim_brightness, -0.25..=0.45)
                                .text("Border Bright"),
                        )
                        .changed()
                    {
                        self.mark_edit("Border Brightness");
                    }
                }
                if ui
                    .checkbox(&mut self.project.frame.lock_margin, "Lock Margin")
                    .changed()
                {
                    if self.project.frame.lock_margin {
                        self.project.frame.margin_y = (self.project.frame.margin_x * 0.94).round();
                    }
                    self.mark_edit("Lock Margin");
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
                        self.mark_edit("Border Width");
                    }
                } else {
                    if ui
                        .add(
                            egui::Slider::new(&mut self.project.frame.margin_x, 4.0..=85.0)
                                .text("Margin X"),
                        )
                        .changed()
                    {
                        self.mark_edit("Border Margin X");
                    }
                    if ui
                        .add(
                            egui::Slider::new(&mut self.project.frame.margin_y, 4.0..=85.0)
                                .text("Margin Y"),
                        )
                        .changed()
                    {
                        self.mark_edit("Border Margin Y");
                    }
                }
                if ui
                    .add(
                        egui::Slider::new(&mut self.project.frame.border_bloom_strength, 0.0..=1.0)
                            .text("Black Bloom"),
                    )
                    .changed()
                {
                    self.mark_edit("Black Bloom");
                }
                if ui
                    .add(
                        egui::Slider::new(&mut self.project.frame.border_bloom_size, 4.0..=120.0)
                            .text("Bloom Size"),
                    )
                    .changed()
                {
                    self.mark_edit("Bloom Size");
                }
                if ui
                    .add(
                        egui::Slider::new(&mut self.project.frame.border_opacity, 0.0..=1.0)
                            .text("Frame Line"),
                    )
                    .changed()
                {
                    self.mark_edit("Frame Shadow");
                }
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Frame Color:").size(11.5));
                    if ui
                        .color_edit_button_srgb(&mut self.project.frame.border_color)
                        .changed()
                    {
                        self.mark_edit("Frame Color");
                    }
                    if self.project.frame.rim_mode == OuterRimMode::SolidColor {
                        ui.label(egui::RichText::new("Rim:").size(11.5));
                        if ui
                            .color_edit_button_srgb(&mut self.project.frame.rim_solid_color)
                            .changed()
                        {
                            self.mark_edit("Rim Color");
                        }
                    }
                });
            }

            // Selected Overlay quick 3D controls if an overlay is selected in Layers!
            if let SelectedLayerKind::Overlay(ov_id) = self.selected_layer {
                if let Some(ov) = self.project.overlays.iter_mut().find(|o| o.id == ov_id) {
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!("Overlay: {}", ov.name))
                            .size(11.5)
                            .strong(),
                    );
                    let mut c = false;
                    c |= ui.add(egui::Slider::new(&mut ov.scale, 0.08..=1.5).text("Scale")).changed();
                    c |= ui
                        .add(egui::Slider::new(&mut ov.rotation_deg, -180.0..=180.0).text("Roll °"))
                        .changed();
                    c |= ui
                        .add(egui::Slider::new(&mut ov.tilt_yaw_deg, -45.0..=45.0).text("3D Yaw °"))
                        .changed();
                    c |= ui
                        .add(
                            egui::Slider::new(&mut ov.tilt_pitch_deg, -45.0..=45.0)
                                .text("3D Pitch °"),
                        )
                        .changed();
                    c |= ui.checkbox(&mut ov.shadow_enabled, "Drop Shadow").changed();
                    if c {
                        self.mark_edit("Overlay Transform");
                    }
                }
            }

            // Collapsible More Adjustments (Contrast, Saturation, Shadow, Sharp Center)
            ui.add_space(2.0);
            egui::CollapsingHeader::new("More Adjustments")
                .default_open(false)
                .show(ui, |ui| {
                    let mut c = false;
                    c |= ui
                        .add(
                            egui::Slider::new(&mut self.project.grade.bg_zoom, 1.0..=2.5)
                                .text("BG Zoom"),
                        )
                        .changed();
                    c |= ui
                        .add(
                            egui::Slider::new(&mut self.project.grade.contrast, 0.6..=1.7)
                                .text("Contrast"),
                        )
                        .changed();
                    c |= ui
                        .add(
                            egui::Slider::new(&mut self.project.grade.saturation, 0.0..=2.0)
                                .text("Saturation"),
                        )
                        .changed();
                    c |= ui
                        .add(
                            egui::Slider::new(&mut self.project.grade.vignette_strength, 0.0..=1.0)
                                .text("Vignette"),
                        )
                        .changed();
                    c |= ui
                        .add(
                            egui::Slider::new(&mut self.project.blur.center_sharp_radius, 0.0..=0.45)
                                .text("Sharp Center"),
                        )
                        .changed();

                    if let Some(tidx) = target_idx {
                        let mut sop = self.project.texts[tidx].shadow_opacity;
                        if ui
                            .add(egui::Slider::new(&mut sop, 0.0..=1.0).text("Shadow Alpha"))
                            .changed()
                        {
                            if self.sync_all_text_style {
                                for t in &mut self.project.texts {
                                    t.shadow_opacity = sop;
                                }
                            } else if let Some(t) = self.project.texts.get_mut(tidx) {
                                t.shadow_opacity = sop;
                            }
                            c = true;
                        }
                        let mut rot = self.project.texts[tidx].rotation_deg;
                        if ui
                            .add(egui::Slider::new(&mut rot, -25.0..=25.0).text("Text Angle °"))
                            .changed()
                        {
                            if self.sync_all_text_style {
                                for t in &mut self.project.texts {
                                    t.rotation_deg = rot;
                                }
                            } else if let Some(t) = self.project.texts.get_mut(tidx) {
                                t.rotation_deg = rot;
                            }
                            c = true;
                        }
                    }
                    let f = &mut self.project.frame;
                    egui::ComboBox::from_id_salt("pdn_rim_mode")
                        .selected_text(f.rim_mode.label())
                        .show_ui(ui, |ui| {
                            for mode in [
                                OuterRimMode::LightlyBlurred,
                                OuterRimMode::SharpScreenshot,
                                OuterRimMode::SolidColor,
                            ] {
                                if ui.selectable_label(f.rim_mode == mode, mode.label()).clicked() {
                                    f.rim_mode = mode;
                                    c = true;
                                }
                            }
                        });
                    if c {
                        self.mark_edit("Adjustment");
                    }
                });
        });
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
                                                    if ui.button("Delete Layer").clicked() {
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
                                                    if ui.button("Delete Layer").clicked() {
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
                            LayerRef::BorderFrame => String::new(),
                        };
                    }
                    LayerCtxAction::Duplicate(r) => {
                        if let Some(new_ref) = self.project.duplicate_layer(r) {
                            self.selected_layer = match new_ref {
                                LayerRef::Text(id) => SelectedLayerKind::Text(id),
                                LayerRef::Overlay(id) => SelectedLayerKind::Overlay(id),
                                LayerRef::BorderFrame => SelectedLayerKind::BorderFrame,
                            };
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
                        LayerRef::BorderFrame => {}
                    }
                }
                self.renaming_layer = None;
            }

            if layer_changed {
                self.mark_edit("Toggle Layer");
            }

            // Classic Paint.NET 7-button bottom LayersToolStrip (+T | +O | Del | Dup | Up | Dn | F4)
            ui.add_space(4.0);
            let sel_ref = self.selected_layer_ref();
            let can_dup_del = matches!(
                sel_ref,
                Some(LayerRef::Text(_)) | Some(LayerRef::Overlay(_))
            );
            let can_up = sel_ref.map_or(false, |r| self.project.can_move_up(r));
            let can_down = sel_ref.map_or(false, |r| self.project.can_move_down(r));
            let shift_held = ui.input(|i| i.modifiers.shift);

            egui::Frame::NONE
                .fill(egui::Color32::from_rgb(32, 32, 32))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 54, 58)))
                .corner_radius(2.0)
                .inner_margin(egui::Margin::symmetric(4, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let gap = 3.0_f32;
                        ui.spacing_mut().item_spacing.x = gap;
                        let btn_w = ((ui.available_width() - gap * 6.0) / 7.0).max(28.0);
                        let sz = egui::vec2(btn_w, 20.0);
                        if ui
                            .add(egui::Button::new(egui::RichText::new("+T").size(11.0)).min_size(sz))
                            .on_hover_text("Add New Text Layer (Ctrl+Shift+N)")
                            .clicked()
                        {
                            let font = self.fonts.default_font_name.clone();
                            let new_id = self.project.add_text_layer(font, sel_ref);
                            self.selected_layer = SelectedLayerKind::Text(new_id);
                            self.commit_history_now(Some("Add Text Layer"));
                            self.dirty = true;
                        }
                        if ui
                            .add(egui::Button::new(egui::RichText::new("+O").size(11.0)).min_size(sz))
                            .on_hover_text("Import Image / Overlay Layer (Ctrl+Shift+O)")
                            .clicked()
                        {
                            self.open_overlay_dialog();
                        }
                        if ui
                            .add_enabled(
                                can_dup_del,
                                egui::Button::new(egui::RichText::new("Del").size(11.0)).min_size(sz),
                            )
                            .on_hover_text("Delete Selected Layer")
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
                        if ui
                            .add_enabled(
                                can_dup_del,
                                egui::Button::new(egui::RichText::new("Dup").size(11.0)).min_size(sz),
                            )
                            .on_hover_text("Duplicate Selected Layer (Ctrl+J)")
                            .clicked()
                        {
                            if let Some(r) = sel_ref {
                                if let Some(new_ref) = self.project.duplicate_layer(r) {
                                    self.selected_layer = match new_ref {
                                        LayerRef::Text(id) => SelectedLayerKind::Text(id),
                                        LayerRef::Overlay(id) => SelectedLayerKind::Overlay(id),
                                        LayerRef::BorderFrame => SelectedLayerKind::BorderFrame,
                                    };
                                    self.commit_history_now(Some("Duplicate Layer"));
                                    self.dirty = true;
                                }
                            }
                        }
                        if ui
                            .add_enabled(
                                can_up,
                                egui::Button::new(egui::RichText::new("Up").size(11.0)).min_size(sz),
                            )
                            .on_hover_text("Move Layer Up (Shift+Click: Move to Top)")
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
                            .add_enabled(
                                can_down,
                                egui::Button::new(egui::RichText::new("Dn").size(11.0)).min_size(sz),
                            )
                            .on_hover_text("Move Layer Down (Shift+Click: Move to Bottom)")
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
                        if ui
                            .add(egui::Button::new(egui::RichText::new("F4").size(11.0)).min_size(sz))
                            .on_hover_text("Layer Properties (F4 / Double-click layer)")
                            .clicked()
                        {
                            self.open_layer_properties();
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

    /// Paint.NET `LayerPropertiesDialog` (F4): Name, Visible, all 14 Paint.NET Blend Modes, 0..255 Opacity, Live Preview + OK/Cancel revert.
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
            .fixed_size([330.0, 0.0])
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
                            changed |= ui.checkbox(&mut t.visible, "Visible").changed();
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
                            changed |= ui.checkbox(&mut ov.visible, "Visible").changed();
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

            // Paint.NET 4-button HistoryToolStrip (|< | < | > | >|)
            ui.add_space(3.0);
            let can_undo = !self.undo_stack.is_empty() || self.project != self.committed_project;
            let can_redo = !self.redo_stack.is_empty();
            egui::Frame::NONE
                .fill(egui::Color32::from_rgb(32, 32, 32))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 54, 58)))
                .corner_radius(2.0)
                .inner_margin(egui::Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if ui
                            .add_enabled(can_undo, egui::Button::new("|<").small())
                            .on_hover_text("Rewind to Initial State")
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
                            .add_enabled(can_undo, egui::Button::new("< Undo").small())
                            .on_hover_text("Undo (Ctrl+Z)")
                            .clicked()
                        {
                            self.undo();
                        }
                        if ui
                            .add_enabled(can_redo, egui::Button::new("Redo >").small())
                            .on_hover_text("Redo (Ctrl+Y)")
                            .clicked()
                        {
                            self.redo();
                        }
                        if ui
                            .add_enabled(can_redo, egui::Button::new(">|").small())
                            .on_hover_text("Fast-forward All")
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
        let mut action_resume = false;
        let mut action_save_active = false;
        let mut action_open_bg = false;

        // Top Paint.NET Dark Header Bar
        egui::TopBottomPanel::top("home_header")
            .exact_height(46.0)
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(31, 31, 31))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 54, 54)))
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Auto Thumbnail Maker")
                            .strong()
                            .size(16.0)
                            .color(egui::Color32::from_rgb(235, 238, 244)),
                    );
                    ui.separator();

                    if self.has_active_session {
                        let res_btn = egui::Button::new(
                            egui::RichText::new("Back to Editor")
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(45, 123, 214));
                        if ui.add(res_btn).clicked() {
                            action_resume = true;
                        }
                        if ui.button("Save Current").clicked() {
                            action_save_active = true;
                        }
                    }

                    if ui.button("Open Image...").clicked() {
                        action_open_bg = true;
                    }
                    if ui
                        .button("Open Folder")
                        .on_hover_text("Open saved projects folder")
                        .clicked()
                    {
                        projects::open_folder_in_file_manager(&projects::projects_root_dir());
                    }

                    if let Some(upd) = self.available_update.clone() {
                        let pill = egui::Button::new(
                            egui::RichText::new(format!("Update {}", upd.tag))
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(45, 123, 214));
                        if ui
                            .add(pill)
                            .on_hover_text("Download and install the latest GitHub release")
                            .clicked()
                        {
                            self.show_update_modal = true;
                        }
                    } else if ui
                        .add_enabled(
                            !self.update_checking && !self.update_downloading,
                            egui::Button::new(if self.update_checking {
                                "Checking..."
                            } else {
                                "Check Updates"
                            }),
                        )
                        .on_hover_text(format!(
                            "Current version: v{}",
                            updater::CURRENT_VERSION
                        ))
                        .clicked()
                    {
                        let ctx = ui.ctx().clone();
                        self.start_update_check(&ctx, true);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.project_search)
                                .desired_width(220.0)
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

                                            if resp.on_hover_text("Create a new thumbnail (Ctrl+N)").clicked() {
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
                                                egui::RichText::new("1920 x 1080  |  Ctrl+N")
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

        if action_new {
            self.new_blank_project();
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
            let col = if self.status_is_error {
                egui::Color32::from_rgb(255, 115, 115)
            } else {
                egui::Color32::from_rgb(205, 208, 214)
            };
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

    /// Paint.NET Center Workspace with Top/Left Pixel Rulers, Drop Shadow, Zoom, and Live Canvas!
    fn ui_canvas(&mut self, ui: &mut egui::Ui) {
        let ruler_sz = if self.show_rulers { 18.0 } else { 0.0 };
        let avail = ui.available_size();
        let (full_rect, response) = ui.allocate_exact_size(avail, egui::Sense::click_and_drag());

        // Ctrl + Mouse Wheel zooms canvas; plain Scroll resizes selected layer!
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
                } else {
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
                                ov.scale = (ov.scale + delta_units * 0.04).clamp(0.08, 1.5);
                                self.mark_edit("Resize Overlay");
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

        // Multi-layer soft Paint.NET canvas drop shadow (matching BackgroundCanvasLayerView)
        for (spread, alpha) in [(7.0_f32, 24u8), (4.0, 42), (2.0, 68)] {
            painter.rect_filled(
                img_rect.expand(spread).translate(egui::vec2(1.5, 2.5)),
                2.0,
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
            );
        }

        let space_compare =
            !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_down(egui::Key::Space));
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

        // Clicking canvas unfocuses text inputs so Ctrl+Z/C/V act immediately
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

        match self.canvas_tool {
            CanvasTool::MoveLayers | CanvasTool::TextTool => {
                // Clicking with TextTool moves the selected Title/Subtitle directly to clicked position (with center snapping)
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
                                    t.x = nx;
                                    t.y = ny;
                                    self.mark_edit("Place Text");
                                }
                            }
                        }
                    }
                }

                if response.drag_started() {
                    if let Some(pos) = pointer_pos {
                        if img_rect.contains(pos) {
                            let (nx, ny) = to_norm(pos);
                            if self.canvas_tool == CanvasTool::MoveLayers
                                && self.selected_layer == SelectedLayerKind::Background
                            {
                                self.drag_state = Some(DragState {
                                    target: DragTarget::Background,
                                    start_mouse_norm: (nx, ny),
                                    start_pos: (
                                        self.project.grade.bg_pan_x,
                                        self.project.grade.bg_pan_y,
                                    ),
                                });
                            } else if let Some(hit) = self
                                .layer_bounds
                                .iter()
                                .rev()
                                .find(|b| {
                                    nx >= b.min_x - 0.02
                                        && nx <= b.max_x + 0.02
                                        && ny >= b.min_y - 0.02
                                        && ny <= b.max_y + 0.02
                                })
                                .copied()
                            {
                                if hit.is_text {
                                    if let Some(t) =
                                        self.project.texts.iter().find(|t| t.id == hit.id)
                                    {
                                        self.selected_layer = SelectedLayerKind::Text(hit.id);
                                        self.drag_state = Some(DragState {
                                            target: DragTarget::Text(hit.id),
                                            start_mouse_norm: (nx, ny),
                                            start_pos: (t.x, t.y),
                                        });
                                    }
                                } else if let Some(o) =
                                    self.project.overlays.iter().find(|o| o.id == hit.id)
                                {
                                    self.selected_layer = SelectedLayerKind::Overlay(hit.id);
                                    self.drag_state = Some(DragState {
                                        target: DragTarget::Overlay(hit.id),
                                        start_mouse_norm: (nx, ny),
                                        start_pos: (o.x, o.y),
                                    });
                                }
                            }
                        }
                    }
                }

                if response.dragged() {
                    if let (Some(ds), Some(pos)) = (self.drag_state, pointer_pos) {
                        let (nx, ny) = to_norm(pos);
                        match ds.target {
                            DragTarget::Background => {
                                let mut px = (ds.start_pos.0 + (nx - ds.start_mouse_norm.0))
                                    .clamp(-0.5, 0.5);
                                let mut py = (ds.start_pos.1 + (ny - ds.start_mouse_norm.1))
                                    .clamp(-0.5, 0.5);
                                self.snap_guide_x = px.abs() < 0.012;
                                self.snap_guide_y = py.abs() < 0.012;
                                if self.snap_guide_x {
                                    px = 0.0;
                                }
                                if self.snap_guide_y {
                                    py = 0.0;
                                }
                                self.project.grade.bg_pan_x = px;
                                self.project.grade.bg_pan_y = py;
                                self.mark_edit("Pan Background");
                            }
                            DragTarget::Text(id) => {
                                let mut tx = (ds.start_pos.0 + (nx - ds.start_mouse_norm.0))
                                    .clamp(0.0, 1.0);
                                let mut ty = (ds.start_pos.1 + (ny - ds.start_mouse_norm.1))
                                    .clamp(0.0, 1.0);
                                self.snap_guide_x = (tx - 0.5).abs() < 0.012;
                                self.snap_guide_y = (ty - 0.5).abs() < 0.012;
                                if self.snap_guide_x {
                                    tx = 0.5;
                                }
                                if self.snap_guide_y {
                                    ty = 0.5;
                                }
                                if let Some(t) = self.project.texts.iter_mut().find(|t| t.id == id)
                                {
                                    t.x = tx;
                                    t.y = ty;
                                    self.mark_edit("Move Text");
                                }
                            }
                            DragTarget::Overlay(id) => {
                                let mut tx = (ds.start_pos.0 + (nx - ds.start_mouse_norm.0))
                                    .clamp(0.0, 1.0);
                                let mut ty = (ds.start_pos.1 + (ny - ds.start_mouse_norm.1))
                                    .clamp(0.0, 1.0);
                                self.snap_guide_x = (tx - 0.5).abs() < 0.012;
                                self.snap_guide_y = (ty - 0.5).abs() < 0.012;
                                if self.snap_guide_x {
                                    tx = 0.5;
                                }
                                if self.snap_guide_y {
                                    ty = 0.5;
                                }
                                if let Some(o) =
                                    self.project.overlays.iter_mut().find(|o| o.id == id)
                                {
                                    o.x = tx;
                                    o.y = ty;
                                    self.mark_edit("Move Overlay");
                                }
                            }
                        }
                    }
                }

                if response.drag_stopped() {
                    self.drag_state = None;
                    self.snap_guide_x = false;
                    self.snap_guide_y = false;
                }

                let guide_stroke = egui::Stroke::new(
                    1.0_f32,
                    egui::Color32::from_rgba_unmultiplied(80, 180, 255, 200),
                );
                if self.snap_guide_x {
                    let cx = img_rect.center().x;
                    painter.line_segment(
                        [egui::pos2(cx, img_rect.top()), egui::pos2(cx, img_rect.bottom())],
                        guide_stroke,
                    );
                }
                if self.snap_guide_y {
                    let cy = img_rect.center().y;
                    painter.line_segment(
                        [egui::pos2(img_rect.left(), cy), egui::pos2(img_rect.right(), cy)],
                        guide_stroke,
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
                            let should_add = self.project.sharp_strokes.last().map_or(true, |last| {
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

        // === PAINT.NET CLASSIC PIXEL RULERS (Top & Left) ===
        if self.show_rulers {
            draw_paintnet_rulers(&painter, full_rect, img_rect, ruler_sz, tw, th, hover_pos);
        }
    }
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

/// Paints Paint.NET's classic checkerboard pattern inside `rect` (`CheckerboardUtil.cs`).
fn draw_pdn_checkerboard(painter: &egui::Painter, rect: egui::Rect, tile: f32) {
    let light = egui::Color32::from_rgb(216, 216, 220);
    let dark = egui::Color32::from_rgb(172, 172, 178);
    painter.rect_filled(rect, 0.0, light);
    let cols = (rect.width() / tile).ceil() as i32;
    let rows = (rect.height() / tile).ceil() as i32;
    for r in 0..rows {
        let y0 = rect.top() + r as f32 * tile;
        let y1 = (y0 + tile).min(rect.bottom());
        for c in 0..cols {
            if (r + c) & 1 == 1 {
                let x0 = rect.left() + c as f32 * tile;
                let x1 = (x0 + tile).min(rect.right());
                painter.rect_filled(
                    egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1)),
                    0.0,
                    dark,
                );
            }
        }
    }
}

/// Paint.NET 5 `VerticalImageStrip` layer row:
/// `[44x26 checkerboard miniature preview]  [Layer Name / Blend·Opacity]  [Right-aligned Checkbox]`
#[allow(clippy::too_many_arguments)]
fn pdn_vertical_layer_row(
    ui: &mut egui::Ui,
    id_salt: (&str, u64),
    title: &str,
    subtitle: &str,
    visible: &mut bool,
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

    // Right-aligned Paint.NET checkbox hit area (`VerticalImageStrip.MeasureItemPartRectangles`)
    let cb_size = 14.0_f32;
    let cb_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 12.0, rect.center().y),
        egui::vec2(cb_size, cb_size),
    );
    let cb_hit = cb_rect.expand(4.0);
    let pointer_in_cb = response
        .interact_pointer_pos()
        .map_or(false, |p| cb_hit.contains(p));
    let hover_in_cb = ui
        .input(|i| i.pointer.hover_pos())
        .map_or(false, |p| cb_hit.contains(p));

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
    draw_pdn_checkerboard(painter, thumb_rect, 4.0);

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
        LayerThumbKind::Text { fill, sample } => {
            // Paint a mini gradient band + glyph sample so text layers are instantly recognizable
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
            // Crisp drop-shadowed "Aa" glyph on top of the gradient bar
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
    let text_right = cb_rect.left() - 6.0;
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
        let name_text = if italic_title {
            format!("{title}")
        } else {
            title.to_string()
        };
        let mut job = egui::text::LayoutJob::default();
        job.append(
            &name_text,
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

    // Right-aligned Paint.NET Checkbox
    let cb_bg = if *visible {
        if hover_in_cb {
            egui::Color32::from_rgb(70, 152, 242)
        } else {
            egui::Color32::from_rgb(48, 128, 218)
        }
    } else if hover_in_cb {
        egui::Color32::from_rgb(56, 56, 62)
    } else {
        egui::Color32::from_rgb(36, 36, 40)
    };
    painter.rect_filled(cb_rect, 2.0, cb_bg);
    painter.rect_stroke(
        cb_rect,
        2.0,
        egui::Stroke::new(
            1.0_f32,
            if *visible || hover_in_cb {
                egui::Color32::from_rgb(115, 182, 255)
            } else {
                egui::Color32::from_rgb(95, 98, 106)
            },
        ),
        egui::StrokeKind::Inside,
    );
    if *visible {
        let p1 = egui::pos2(cb_rect.left() + 3.0, cb_rect.center().y + 0.5);
        let p2 = egui::pos2(cb_rect.center().x - 0.8, cb_rect.bottom() - 3.2);
        let p3 = egui::pos2(cb_rect.right() - 2.8, cb_rect.top() + 3.5);
        let ck = egui::Stroke::new(1.8_f32, egui::Color32::WHITE);
        painter.line_segment([p1, p2], ck);
        painter.line_segment([p2, p3], ck);
    }

    let _ = id_salt;
    let mut clicked = false;
    let mut double_clicked = false;
    if response.clicked() {
        if pointer_in_cb {
            *visible = !*visible;
            *changed = true;
        } else {
            clicked = true;
        }
    }
    if response.double_clicked() && !pointer_in_cb {
        double_clicked = true;
        clicked = true;
    }
    let drag_started = response.drag_started() && !pointer_in_cb;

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
