use eframe::egui;
use image::imageops::FilterType;
use image::{RgbImage, RgbaImage};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// YouTube Studio rejects thumbnails above 2 MB (`2_000_000` bytes).
/// Keep a strict safety ceiling below 2.0 MB so uploads are never rejected.
const YT_SAFE_MAX_BYTES: usize = 1_990_000;
const JPEG_QUALITY_MAX: u8 = 97;
const JPEG_QUALITY_MIN: u8 = 55;
const JPEG_EMERGENCY_QUALITY_MIN: u8 = 10;
const FALLBACK_MAX_WIDTH: u32 = 1920;
const FALLBACK_MAX_HEIGHT: u32 = 1080;
const EMERGENCY_MAX_WIDTH: u32 = 1280;
const EMERGENCY_MAX_HEIGHT: u32 = 720;

/// Metadata returned after a smart YouTube `< 2.0 MB` JPEG export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YtExportResult {
    /// Winning JPEG quality level (typically `55..=97`).
    pub quality: u8,
    /// Exact encoded JPEG byte size written to disk (strictly `<= 1_990_000`).
    pub bytes: usize,
}

/// Exports `img` as a YouTube-ready JPEG guaranteed to stay strictly under 2.0 MB
/// (`<= 1_990_000` bytes).
///
/// Converts `img` to RGB8 and binary-searches JPEG quality from `97` down to `55` to find the
/// highest quality whose encoded size is `<= 1_990_000` bytes. If even quality `55` exceeds the
/// limit (for example, a noisy 4K render), smoothly scales to fit `1920x1080` and finds the highest
/// fitting quality before atomically writing the winning bytes to `path`.
pub fn export_youtube_under_2mb(
    img: &RgbaImage,
    path: &Path,
) -> Result<YtExportResult, String> {
    if img.width() == 0 || img.height() == 0 {
        return Err("Cannot export an empty image".to_string());
    }

    let rgb = rgba_to_rgb(img);

    // Pass 1: Binary-search Q97..=Q55 at native resolution.
    let winning = if let Some(found) =
        find_best_jpeg_quality(&rgb, JPEG_QUALITY_MIN, JPEG_QUALITY_MAX, YT_SAFE_MAX_BYTES)?
    {
        found
    } else {
        // Pass 2: Smoothly scale oversized images (e.g. noisy 4K) to fit 1920x1080 and retry Q97..=Q55.
        let scaled_1080 = if rgb.width() > FALLBACK_MAX_WIDTH || rgb.height() > FALLBACK_MAX_HEIGHT
        {
            Some(resize_to_fit(
                &rgb,
                FALLBACK_MAX_WIDTH,
                FALLBACK_MAX_HEIGHT,
            ))
        } else {
            None
        };
        let candidate = scaled_1080.as_ref().unwrap_or(&rgb);

        if let Some(found) = find_best_jpeg_quality(
            candidate,
            JPEG_QUALITY_MIN,
            JPEG_QUALITY_MAX,
            YT_SAFE_MAX_BYTES,
        )? {
            found
        } else if let Some(found) = find_best_jpeg_quality(
            candidate,
            JPEG_EMERGENCY_QUALITY_MIN,
            JPEG_QUALITY_MIN - 1,
            YT_SAFE_MAX_BYTES,
        )? {
            // Pass 3: Extreme noise fallback at <= 1080p below Q55.
            found
        } else {
            // Pass 4: Last-resort 720p downscale for pathological pure-noise inputs.
            let scaled_720 = resize_to_fit(candidate, EMERGENCY_MAX_WIDTH, EMERGENCY_MAX_HEIGHT);
            find_best_jpeg_quality(
                &scaled_720,
                JPEG_EMERGENCY_QUALITY_MIN,
                JPEG_QUALITY_MAX,
                YT_SAFE_MAX_BYTES,
            )?
            .ok_or_else(|| {
                "Failed to compress image under YouTube's 2.0 MB limit even after downscaling"
                    .to_string()
            })?
        }
    };

    let (quality, bytes) = winning;
    write_bytes_atomically(path, &bytes)?;

    Ok(YtExportResult {
        quality,
        bytes: bytes.len(),
    })
}

fn rgba_to_rgb(img: &RgbaImage) -> RgbImage {
    let (w, h) = img.dimensions();
    let mut raw = Vec::with_capacity((w as usize) * (h as usize) * 3);
    for px in img.as_raw().chunks_exact(4) {
        raw.push(px[0]);
        raw.push(px[1]);
        raw.push(px[2]);
    }
    RgbImage::from_raw(w, h, raw).expect("RGB buffer length matches RGBA image dimensions")
}

fn resize_to_fit(rgb: &RgbImage, max_w: u32, max_h: u32) -> RgbImage {
    let (w, h) = rgb.dimensions();
    if w <= max_w && h <= max_h {
        return rgb.clone();
    }
    let scale = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
    let target_w = ((w as f64) * scale).round().clamp(1.0, max_w as f64) as u32;
    let target_h = ((h as f64) * scale).round().clamp(1.0, max_h as f64) as u32;
    image::imageops::resize(rgb, target_w, target_h, FilterType::Lanczos3)
}

fn encode_jpeg_bytes(rgb: &RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut buf = Vec::with_capacity(512 * 1024);
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality);
    encoder
        .encode_image(rgb)
        .map_err(|e| format!("JPEG encoding failed at quality {quality}: {e}"))?;
    Ok(buf)
}

/// Binary-searches `min_q..=max_q` for the highest JPEG quality whose byte size is `<= max_bytes`.
fn find_best_jpeg_quality(
    rgb: &RgbImage,
    min_q: u8,
    max_q: u8,
    max_bytes: usize,
) -> Result<Option<(u8, Vec<u8>)>, String> {
    if min_q > max_q {
        return Ok(None);
    }

    // Fast path: check highest quality first (most 1080p thumbnails fit immediately at Q97).
    let top_buf = encode_jpeg_bytes(rgb, max_q)?;
    if top_buf.len() <= max_bytes {
        return Ok(Some((max_q, top_buf)));
    }
    if min_q == max_q {
        return Ok(None);
    }

    let mut best: Option<(u8, Vec<u8>)> = None;
    let mut lo = min_q as u16;
    let mut hi = (max_q - 1) as u16;

    while lo <= hi {
        let mid = (lo + hi) / 2;
        let q = mid as u8;
        let buf = encode_jpeg_bytes(rgb, q)?;
        if buf.len() <= max_bytes {
            best = Some((q, buf));
            lo = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            hi = mid - 1;
        }
    }

    Ok(best)
}

fn write_bytes_atomically(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "Failed to create export directory '{}': {e}",
                    parent.display()
                )
            })?;
        }
    }

    static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let base_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("thumbnail.jpg");
    let tmp_name = format!(".{base_name}.yt_tmp.{}.{seq}", std::process::id());
    let tmp_path = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(tmp_name),
        _ => std::path::PathBuf::from(tmp_name),
    };

    let write_res = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(data)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!(
            "Failed writing temporary export file '{}': {e}",
            tmp_path.display()
        ));
    }

    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!(
            "Failed finalizing export file '{}': {e}",
            path.display()
        ));
    }

    Ok(())
}

// ============================================================================
// Live YouTube Feed Simulator Modal
// ============================================================================

/// UI state for the Live YouTube Feed Simulator modal.
#[derive(Debug, Clone)]
pub struct YtPreviewState {
    pub open: bool,
    pub dark_mode: bool,
    pub mock_title: String,
    pub mock_channel: String,
    pub mock_views: String,
    pub mock_duration: String,
    pub show_danger_zone: bool,
}

impl Default for YtPreviewState {
    fn default() -> Self {
        Self {
            open: false,
            dark_mode: true,
            mock_title: "I FORCED CLAUDE TO PLAY WITH CHEATS on DonutSMP".to_string(),
            mock_channel: "@AssCheats".to_string(),
            mock_views: "142K views  •  2 hours ago".to_string(),
            mock_duration: "13:26".to_string(),
            show_danger_zone: false,
        }
    }
}

#[derive(Clone, Copy)]
struct YtPalette {
    bg: egui::Color32,
    border: egui::Color32,
    section_label: egui::Color32,
    section_hint: egui::Color32,
    title: egui::Color32,
    meta: egui::Color32,
    thumb_border: egui::Color32,
    placeholder_bg: egui::Color32,
    skeleton_bg: egui::Color32,
    skeleton_accent: egui::Color32,
    skeleton_bar: egui::Color32,
    skeleton_bar_dim: egui::Color32,
    chip_bg: egui::Color32,
    chip_text: egui::Color32,
    mobile_shell: egui::Color32,
    mobile_border: egui::Color32,
}

impl YtPalette {
    fn from_mode(dark_mode: bool) -> Self {
        if dark_mode {
            Self {
                bg: egui::Color32::from_rgb(15, 15, 15), // #0F0F0F
                border: egui::Color32::from_rgb(42, 42, 42),
                section_label: egui::Color32::from_rgb(200, 200, 200),
                section_hint: egui::Color32::from_rgb(128, 128, 128),
                title: egui::Color32::from_rgb(241, 241, 241), // #F1F1F1
                meta: egui::Color32::from_rgb(170, 170, 170),  // #AAAAAA
                thumb_border: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                placeholder_bg: egui::Color32::from_rgb(28, 28, 32),
                skeleton_bg: egui::Color32::from_rgb(31, 31, 34),
                skeleton_accent: egui::Color32::from_rgb(43, 43, 48),
                skeleton_bar: egui::Color32::from_rgb(42, 42, 45),
                skeleton_bar_dim: egui::Color32::from_rgb(32, 32, 35),
                chip_bg: egui::Color32::from_rgb(39, 39, 39),
                chip_text: egui::Color32::from_rgb(212, 212, 212),
                mobile_shell: egui::Color32::from_rgb(18, 18, 20),
                mobile_border: egui::Color32::from_rgb(52, 52, 58),
            }
        } else {
            Self {
                bg: egui::Color32::from_rgb(255, 255, 255), // #FFFFFF
                border: egui::Color32::from_rgb(224, 224, 224),
                section_label: egui::Color32::from_rgb(56, 56, 56),
                section_hint: egui::Color32::from_rgb(122, 122, 122),
                title: egui::Color32::from_rgb(15, 15, 15), // #0F0F0F
                meta: egui::Color32::from_rgb(96, 96, 96),  // #606060
                thumb_border: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 22),
                placeholder_bg: egui::Color32::from_rgb(236, 238, 242),
                skeleton_bg: egui::Color32::from_rgb(234, 234, 238),
                skeleton_accent: egui::Color32::from_rgb(218, 219, 226),
                skeleton_bar: egui::Color32::from_rgb(225, 225, 229),
                skeleton_bar_dim: egui::Color32::from_rgb(237, 237, 240),
                chip_bg: egui::Color32::from_rgb(242, 242, 242),
                chip_text: egui::Color32::from_rgb(72, 72, 72),
                mobile_shell: egui::Color32::from_rgb(252, 252, 254),
                mobile_border: egui::Color32::from_rgb(210, 212, 218),
            }
        }
    }
}

/// Renders the centered Live YouTube Feed Simulator modal showing Home Feed (360px),
/// Up-Next Sidebar (168x94px), and Mobile Feed (300px) cards simultaneously.
pub fn show_yt_preview_modal(
    ctx: &egui::Context,
    state: &mut YtPreviewState,
    thumb_tex: Option<&egui::TextureHandle>,
) {
    if !state.open {
        return;
    }

    let mut open = state.open;
    if !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        open = false;
    }

    let screen = ctx.screen_rect().size();
    let win_w = (screen.x - 32.0).clamp(640.0, 948.0);
    let win_h = (screen.y - 32.0).clamp(480.0, 652.0);

    egui::Window::new("YouTube Live Preview")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fade_in(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .fixed_size([win_w, win_h])
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(egui::Color32::from_rgb(30, 31, 36))
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    egui::Color32::from_rgb(86, 90, 102),
                ))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::same(10))
                .shadow(egui::Shadow {
                    offset: [0, 10],
                    blur: 28,
                    spread: 0,
                    color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 200),
                }),
        )
        .show(ctx, |ui| {
            // Top controls bar
            draw_controls_bar(ui, state, thumb_tex.is_some());

            ui.add_space(8.0);

            // Realistic YouTube surface inside a scroll container for small viewports
            let palette = YtPalette::from_mode(state.dark_mode);
            let surface_max_h = (ui.available_height() - 36.0).max(200.0);

            egui::Frame::NONE
                .fill(palette.bg)
                .stroke(egui::Stroke::new(1.0_f32, palette.border))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("yt_preview_surface_scroll")
                        .max_height(surface_max_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            draw_home_feed_section(ui, state, thumb_tex, palette);

                            ui.add_space(10.0);
                            draw_hairline_divider(ui, palette.border);
                            ui.add_space(10.0);

                            draw_secondary_views_row(ui, state, thumb_tex, palette);
                        });
                });

            ui.add_space(6.0);

            // Bottom readability checklist strip
            draw_checklist_strip(ui, state.show_danger_zone);
        });

    state.open = open;
}

fn draw_controls_bar(ui: &mut egui::Ui, state: &mut YtPreviewState, has_thumb: bool) {
    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(39, 41, 48))
        .stroke(egui::Stroke::new(
            1.0_f32,
            egui::Color32::from_rgb(58, 61, 70),
        ))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            // Row 1: Theme toggle, Danger Zone checkbox, status indicator
            ui.horizontal(|ui| {
                paint_yt_play_badge(ui);
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Theme:")
                        .size(11.5)
                        .color(egui::Color32::from_rgb(186, 192, 204)),
                );

                draw_theme_pill(ui, "Dark", state.dark_mode, || state.dark_mode = true);
                draw_theme_pill(ui, "Light", !state.dark_mode, || state.dark_mode = false);

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);

                let dz_label = if state.show_danger_zone {
                    egui::RichText::new("Timestamp Danger Zone")
                        .size(11.5)
                        .strong()
                        .color(egui::Color32::from_rgb(255, 118, 122))
                } else {
                    egui::RichText::new("Timestamp Danger Zone")
                        .size(11.5)
                        .color(egui::Color32::from_rgb(212, 216, 224))
                };
                ui.checkbox(&mut state.show_danger_zone, dz_label)
                    .on_hover_text(
                        "Highlights YouTube's bottom-right timestamp occlusion box in red on every preview",
                    );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (dot_col, status_txt) = if has_thumb {
                        (egui::Color32::from_rgb(76, 212, 126), "Live Canvas")
                    } else {
                        (egui::Color32::from_rgb(236, 178, 66), "No Canvas Yet")
                    };
                    egui::Frame::NONE
                        .fill(egui::Color32::from_rgb(29, 31, 36))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            egui::Color32::from_rgb(56, 59, 68),
                        ))
                        .corner_radius(10.0)
                        .inner_margin(egui::Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let (dot_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(7.0, 7.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter()
                                    .circle_filled(dot_rect.center(), 3.2, dot_col);
                                ui.label(
                                    egui::RichText::new(status_txt)
                                        .size(10.5)
                                        .color(egui::Color32::from_rgb(198, 204, 214)),
                                );
                            });
                        });
                });
            });

            ui.add_space(5.0);

            // Row 2: Inline mock metadata inputs
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                ui.label(
                    egui::RichText::new("Title")
                        .size(11.0)
                        .color(egui::Color32::from_rgb(172, 178, 190)),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut state.mock_title)
                        .desired_width(320.0)
                        .hint_text("Video title..."),
                );

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Channel")
                        .size(11.0)
                        .color(egui::Color32::from_rgb(172, 178, 190)),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut state.mock_channel)
                        .desired_width(114.0)
                        .hint_text("@Channel"),
                );

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Length")
                        .size(11.0)
                        .color(egui::Color32::from_rgb(172, 178, 190)),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut state.mock_duration)
                        .desired_width(54.0)
                        .hint_text("13:26"),
                );

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Views")
                        .size(11.0)
                        .color(egui::Color32::from_rgb(172, 178, 190)),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut state.mock_views)
                        .desired_width(164.0)
                        .hint_text("142K views  •  2 hours ago"),
                );
            });
        });
}

fn draw_theme_pill(ui: &mut egui::Ui, label: &str, active: bool, mut on_click: impl FnMut()) {
    let fill = if active {
        egui::Color32::from_rgb(204, 34, 34)
    } else {
        egui::Color32::from_rgb(52, 55, 64)
    };
    let text_col = if active {
        egui::Color32::WHITE
    } else {
        egui::Color32::from_rgb(198, 202, 212)
    };
    let btn = egui::Button::new(egui::RichText::new(label).size(11.0).color(text_col))
        .fill(fill)
        .stroke(egui::Stroke::new(
            1.0_f32,
            if active {
                egui::Color32::from_rgb(240, 86, 86)
            } else {
                egui::Color32::from_rgb(72, 76, 88)
            },
        ))
        .corner_radius(4.0);
    if ui.add(btn).clicked() {
        on_click();
    }
}

fn paint_yt_play_badge(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(22.0, 15.0), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.5, egui::Color32::from_rgb(230, 33, 23));
    let cx = rect.center().x;
    let cy = rect.center().y;
    p.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(cx - 2.5, cy - 3.6),
            egui::pos2(cx + 4.0, cy),
            egui::pos2(cx - 2.5, cy + 3.6),
        ],
        egui::Color32::WHITE,
        egui::Stroke::NONE,
    ));
}

fn draw_home_feed_section(
    ui: &mut egui::Ui,
    state: &YtPreviewState,
    thumb_tex: Option<&egui::TextureHandle>,
    palette: YtPalette,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("HOME FEED  •  360px Desktop Card")
                .size(10.5)
                .strong()
                .color(palette.section_label),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new("Flanked by neighboring cards to judge pop & contrast")
                    .size(10.0)
                    .color(palette.section_hint),
            );
        });
    });
    ui.add_space(6.0);

    // Center the 3-card feed strip: [248px competitor] [14px] [360px YOUR card] [14px] [248px competitor]
    let competitor_w = 248.0_f32;
    let main_w = 360.0_f32;
    let gap = 14.0_f32;
    let total_w = competitor_w * 2.0 + main_w + gap * 2.0;
    let left_pad = ((ui.available_width() - total_w) * 0.5).max(0.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if left_pad > 0.0 {
            ui.add_space(left_pad);
        }

        // Left realistic competitor skeleton card
        draw_competitor_home_card(ui, competitor_w, "18:42", 0, palette);
        ui.add_space(gap);

        // Center: YOUR 360px Home Feed card
        ui.vertical(|ui| {
            ui.set_width(main_w);
            ui.spacing_mut().item_spacing.y = 0.0;

            let thumb_size = egui::vec2(main_w, (main_w * 9.0 / 16.0).round());
            paint_thumbnail_box(
                ui,
                thumb_size,
                12.0,
                thumb_tex,
                &state.mock_duration,
                11.5,
                egui::vec2(8.0, 8.0),
                state.show_danger_zone,
                true,
                palette,
            );

            ui.add_space(9.0);

            // Metadata row: avatar + 2-line title + channel/views + kebab menu
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                paint_avatar_badge(ui, 34.0, &state.mock_channel);
                ui.add_space(10.0);

                let text_w = main_w - 34.0 - 10.0 - 14.0;
                ui.vertical(|ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 2.0;

                    add_clamped_label(
                        ui,
                        fallback_str(&state.mock_title, "Untitled Video"),
                        13.5,
                        palette.title,
                        text_w,
                        2,
                    );
                    add_clamped_label(
                        ui,
                        fallback_str(&state.mock_channel, "@Channel"),
                        11.5,
                        palette.meta,
                        text_w,
                        1,
                    );
                    add_clamped_label(
                        ui,
                        fallback_str(&state.mock_views, "0 views"),
                        11.5,
                        palette.meta,
                        text_w,
                        1,
                    );
                });

                paint_kebab_menu(ui, 14.0, palette.meta);
            });
        });

        ui.add_space(gap);
        // Right realistic competitor skeleton card
        draw_competitor_home_card(ui, competitor_w, "09:15", 1, palette);
    });
}

fn draw_competitor_home_card(
    ui: &mut egui::Ui,
    width: f32,
    duration: &str,
    variant: u8,
    palette: YtPalette,
) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;

        let thumb_h = (width * 9.0 / 16.0).round();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, thumb_h), egui::Sense::hover());
        paint_skeleton_thumb(ui, rect, 12.0, duration, 10.0, variant, palette);

        ui.add_space(9.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (av_rect, _) =
                ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
            ui.painter()
                .circle_filled(av_rect.center(), 15.0, palette.skeleton_bar);

            ui.add_space(9.0);
            let bar_w = width - 39.0;
            ui.vertical(|ui| {
                ui.set_width(bar_w);
                ui.spacing_mut().item_spacing.y = 6.0;
                paint_skeleton_bar(ui, bar_w * 0.92, 11.0, palette.skeleton_bar);
                paint_skeleton_bar(ui, bar_w * 0.68, 11.0, palette.skeleton_bar);
                paint_skeleton_bar(ui, bar_w * 0.48, 8.5, palette.skeleton_bar_dim);
            });
        });
    });
}

fn draw_secondary_views_row(
    ui: &mut egui::Ui,
    state: &YtPreviewState,
    thumb_tex: Option<&egui::TextureHandle>,
    palette: YtPalette,
) {
    let avail_w = ui.available_width();
    let divider_space = 22.0_f32;
    let mobile_col_w = 340.0_f32.min((avail_w * 0.42).max(304.0));
    let sidebar_col_w = (avail_w - mobile_col_w - divider_space).max(300.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // Left: Up-Next Sidebar Mini Card (168x94px)
        ui.vertical(|ui| {
            ui.set_width(sidebar_col_w);
            ui.spacing_mut().item_spacing.y = 0.0;

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("UP-NEXT SIDEBAR  •  168×94px")
                        .size(10.5)
                        .strong()
                        .color(palette.section_label),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("(tiny text legibility check)")
                        .size(10.0)
                        .color(palette.section_hint),
                );
            });
            ui.add_space(8.0);

            // YOUR 168x94 Up-Next mini card
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                paint_thumbnail_box(
                    ui,
                    egui::vec2(168.0, 94.0),
                    8.0,
                    thumb_tex,
                    &state.mock_duration,
                    9.5,
                    egui::vec2(4.0, 4.0),
                    state.show_danger_zone,
                    false,
                    palette,
                );

                ui.add_space(9.0);
                let meta_w = (sidebar_col_w - 168.0 - 9.0 - 14.0).max(110.0);
                ui.vertical(|ui| {
                    ui.set_width(meta_w);
                    ui.spacing_mut().item_spacing.y = 2.0;

                    add_clamped_label(
                        ui,
                        fallback_str(&state.mock_title, "Untitled Video"),
                        12.5,
                        palette.title,
                        meta_w,
                        2,
                    );
                    ui.add_space(1.0);
                    add_clamped_label(
                        ui,
                        fallback_str(&state.mock_channel, "@Channel"),
                        11.0,
                        palette.meta,
                        meta_w,
                        1,
                    );
                    add_clamped_label(
                        ui,
                        fallback_str(&state.mock_views, "0 views"),
                        11.0,
                        palette.meta,
                        meta_w,
                        1,
                    );
                    ui.add_space(3.0);
                    egui::Frame::NONE
                        .fill(palette.chip_bg)
                        .corner_radius(3.0)
                        .inner_margin(egui::Margin::symmetric(5, 1))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("New")
                                    .size(9.5)
                                    .strong()
                                    .color(palette.chip_text),
                            );
                        });
                });

                paint_kebab_menu(ui, 14.0, palette.meta);
            });

            ui.add_space(10.0);

            // Neighboring Up-Next skeleton item for realistic sidebar rhythm
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(168.0, 94.0), egui::Sense::hover());
                paint_skeleton_thumb(ui, rect, 8.0, "11:04", 9.5, 2, palette);

                ui.add_space(9.0);
                let meta_w = (sidebar_col_w - 168.0 - 9.0).max(110.0);
                ui.vertical(|ui| {
                    ui.set_width(meta_w);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add_space(2.0);
                    paint_skeleton_bar(ui, meta_w * 0.88, 10.5, palette.skeleton_bar);
                    paint_skeleton_bar(ui, meta_w * 0.62, 10.5, palette.skeleton_bar);
                    paint_skeleton_bar(ui, meta_w * 0.42, 8.5, palette.skeleton_bar_dim);
                    paint_skeleton_bar(ui, meta_w * 0.54, 8.5, palette.skeleton_bar_dim);
                });
            });
        });

        // Vertical divider between Sidebar and Mobile views
        let (div_rect, _) =
            ui.allocate_exact_size(egui::vec2(divider_space, 224.0), egui::Sense::hover());
        let mid_x = div_rect.center().x;
        ui.painter().line_segment(
            [
                egui::pos2(mid_x, div_rect.top() + 4.0),
                egui::pos2(mid_x, div_rect.bottom() - 4.0),
            ],
            egui::Stroke::new(1.0_f32, palette.border),
        );

        // Right: Mobile Feed Preview (300px wide full-bleed card)
        ui.vertical(|ui| {
            ui.set_width(mobile_col_w);
            ui.spacing_mut().item_spacing.y = 0.0;

            ui.label(
                egui::RichText::new("MOBILE FEED  •  300px Full-Bleed")
                    .size(10.5)
                    .strong()
                    .color(palette.section_label),
            );
            ui.add_space(8.0);

            let card_w = 300.0_f32;
            let left_inset = ((mobile_col_w - card_w) * 0.5).max(0.0);
            ui.horizontal(|ui| {
                if left_inset > 0.0 {
                    ui.add_space(left_inset);
                }

                egui::Frame::NONE
                    .fill(palette.mobile_shell)
                    .stroke(egui::Stroke::new(1.0_f32, palette.mobile_border))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::ZERO)
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(card_w);
                            ui.spacing_mut().item_spacing.y = 0.0;

                            // Minimal phone top speaker notch accent
                            let (notch_rect, _) = ui.allocate_exact_size(
                                egui::vec2(card_w, 12.0),
                                egui::Sense::hover(),
                            );
                            let pill = egui::Rect::from_center_size(
                                notch_rect.center(),
                                egui::vec2(44.0, 3.5),
                            );
                            ui.painter()
                                .rect_filled(pill, 2.0, palette.skeleton_accent);

                            // Edge-to-edge full-bleed 300x169 mobile thumbnail
                            let thumb_size =
                                egui::vec2(card_w, (card_w * 9.0 / 16.0).round());
                            paint_thumbnail_box(
                                ui,
                                thumb_size,
                                0.0,
                                thumb_tex,
                                &state.mock_duration,
                                11.0,
                                egui::vec2(7.0, 7.0),
                                state.show_danger_zone,
                                true,
                                palette,
                            );

                            // Mobile channel + title row
                            egui::Frame::NONE
                                .inner_margin(egui::Margin::symmetric(9, 8))
                                .show(ui, |ui| {
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = 0.0;
                                        paint_avatar_badge(ui, 30.0, &state.mock_channel);
                                        ui.add_space(8.0);

                                        let text_w = card_w - 18.0 - 30.0 - 8.0 - 12.0;
                                        ui.vertical(|ui| {
                                            ui.set_width(text_w);
                                            ui.spacing_mut().item_spacing.y = 2.0;

                                            add_clamped_label(
                                                ui,
                                                fallback_str(&state.mock_title, "Untitled Video"),
                                                12.5,
                                                palette.title,
                                                text_w,
                                                2,
                                            );

                                            let combined_meta = format!(
                                                "{}  •  {}",
                                                fallback_str(&state.mock_channel, "@Channel"),
                                                fallback_str(&state.mock_views, "0 views")
                                            );
                                            add_clamped_label(
                                                ui,
                                                &combined_meta,
                                                10.5,
                                                palette.meta,
                                                text_w,
                                                1,
                                            );
                                        });

                                        paint_kebab_menu(ui, 12.0, palette.meta);
                                    });
                                });
                        });
                    });
            });
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn paint_thumbnail_box(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    corner_radius: f32,
    thumb_tex: Option<&egui::TextureHandle>,
    duration: &str,
    pill_font_size: f32,
    pill_inset: egui::Vec2,
    show_danger_zone: bool,
    show_danger_label: bool,
    palette: YtPalette,
) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());

    if let Some(tex) = thumb_tex {
        egui::Image::from_texture(tex)
            .corner_radius(corner_radius)
            .paint_at(ui, rect);
    } else {
        let p = ui.painter();
        p.rect_filled(rect, corner_radius, palette.placeholder_bg);
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "No Thumbnail Preview",
            egui::FontId::proportional((size.y * 0.09).clamp(10.0, 14.0)),
            palette.meta,
        );
    }

    // Crisp hairline border so thumbnails never blend invisibly into dark/light backgrounds
    ui.painter().rect_stroke(
        rect,
        corner_radius,
        egui::Stroke::new(1.0_f32, palette.thumb_border),
        egui::StrokeKind::Inside,
    );

    // Measure duration pill first so the danger zone always wraps it accurately
    let trimmed_dur = duration.trim();
    let pill_galley = if trimmed_dur.is_empty() {
        None
    } else {
        Some(ui.fonts(|f| {
            f.layout_no_wrap(
                trimmed_dur.to_string(),
                egui::FontId::proportional(pill_font_size),
                egui::Color32::WHITE,
            )
        }))
    };

    let pill_pad = if size.x < 200.0 {
        egui::vec2(4.0, 1.5)
    } else {
        egui::vec2(5.0, 2.0)
    };
    let pill_rect = pill_galley.as_ref().map(|g| {
        let psize = g.size() + pill_pad * 2.0;
        let max = rect.max - pill_inset;
        egui::Rect::from_min_max(max - psize, max)
    });

    // Optional red bottom-right timestamp occlusion danger zone
    if show_danger_zone {
        let base_w = (rect.width() * 0.24).max(52.0);
        let base_h = (rect.height() * 0.22).max(24.0);
        let needed_w = pill_rect
            .map(|pr| (rect.max.x - pr.min.x) + 8.0)
            .unwrap_or(base_w);
        let needed_h = pill_rect
            .map(|pr| (rect.max.y - pr.min.y) + 8.0)
            .unwrap_or(base_h);
        let dz_w = base_w.max(needed_w).min(rect.width() * 0.46);
        let dz_h = base_h.max(needed_h).min(rect.height() * 0.42);
        let dz_rect = egui::Rect::from_min_max(
            egui::pos2(rect.max.x - dz_w, rect.max.y - dz_h),
            rect.max,
        );

        let p = ui.painter();
        let dz_corner = egui::CornerRadius {
            nw: 4,
            ne: 0,
            sw: 0,
            se: corner_radius.round().clamp(0.0, 255.0) as u8,
        };
        p.rect_filled(
            dz_rect,
            dz_corner,
            egui::Color32::from_rgba_unmultiplied(235, 34, 44, 92),
        );

        // Diagonal warning hatch clipped to danger box
        let hatch_painter = p.with_clip_rect(dz_rect);
        let hatch_col = egui::Color32::from_rgba_unmultiplied(255, 92, 98, 95);
        let step = 8.0_f32;
        let mut x = dz_rect.min.x - dz_rect.height();
        while x < dz_rect.max.x {
            hatch_painter.line_segment(
                [
                    egui::pos2(x, dz_rect.max.y),
                    egui::pos2(x + dz_rect.height(), dz_rect.min.y),
                ],
                egui::Stroke::new(1.0_f32, hatch_col),
            );
            x += step;
        }

        p.rect_stroke(
            dz_rect,
            dz_corner,
            egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(255, 72, 80)),
            egui::StrokeKind::Inside,
        );

        if show_danger_label {
            p.text(
                egui::pos2(dz_rect.min.x + 4.0, dz_rect.min.y + 3.0),
                egui::Align2::LEFT_TOP,
                "TIMESTAMP ZONE",
                egui::FontId::proportional(8.0),
                egui::Color32::from_rgb(255, 226, 228),
            );
        }
    }

    // Authentic semi-transparent black YouTube timestamp pill
    if let (Some(galley), Some(pr)) = (pill_galley, pill_rect) {
        let p = ui.painter();
        let pill_r = if size.x < 200.0 { 3.0 } else { 4.0 };
        p.rect_filled(pr, pill_r, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 206));
        let text_pos = egui::pos2(
            pr.center().x - galley.size().x * 0.5,
            pr.center().y - galley.size().y * 0.5,
        );
        p.galley(text_pos, galley, egui::Color32::WHITE);
    }
}

fn paint_skeleton_thumb(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    corner_radius: f32,
    duration: &str,
    pill_font_size: f32,
    variant: u8,
    palette: YtPalette,
) {
    let p = ui.painter();
    p.rect_filled(rect, corner_radius, palette.skeleton_bg);

    // Subtle low-contrast abstract composition so competitor cards look like muted feed video stills
    let clip = p.with_clip_rect(rect);
    let band_h = rect.height() * 0.36;
    let band_y = match variant % 3 {
        0 => rect.bottom() - band_h,
        1 => rect.top(),
        _ => rect.center().y - band_h * 0.3,
    };
    clip.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(rect.left(), band_y),
            egui::vec2(rect.width(), band_h),
        ),
        0.0,
        palette.skeleton_accent,
    );

    let focus_center = match variant % 3 {
        0 => egui::pos2(rect.left() + rect.width() * 0.30, rect.top() + rect.height() * 0.44),
        1 => egui::pos2(rect.left() + rect.width() * 0.68, rect.top() + rect.height() * 0.52),
        _ => egui::pos2(rect.left() + rect.width() * 0.46, rect.top() + rect.height() * 0.42),
    };
    clip.circle_filled(focus_center, rect.height() * 0.22, palette.skeleton_bar);

    p.rect_stroke(
        rect,
        corner_radius,
        egui::Stroke::new(1.0_f32, palette.thumb_border),
        egui::StrokeKind::Inside,
    );

    // Muted duration pill
    let galley = ui.fonts(|f| {
        f.layout_no_wrap(
            duration.to_string(),
            egui::FontId::proportional(pill_font_size),
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 210),
        )
    });
    let pad = egui::vec2(4.0, 1.5);
    let inset = if rect.width() < 200.0 { 4.0 } else { 7.0 };
    let pr = egui::Rect::from_min_max(
        rect.max - egui::vec2(inset, inset) - (galley.size() + pad * 2.0),
        rect.max - egui::vec2(inset, inset),
    );
    p.rect_filled(pr, 3.0, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 150));
    p.galley(
        egui::pos2(
            pr.center().x - galley.size().x * 0.5,
            pr.center().y - galley.size().y * 0.5,
        ),
        galley,
        egui::Color32::WHITE,
    );
}

fn paint_skeleton_bar(ui: &mut egui::Ui, width: f32, height: f32, color: egui::Color32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(width.max(12.0), height), egui::Sense::hover());
    ui.painter().rect_filled(rect, height * 0.35, color);
}

fn paint_avatar_badge(ui: &mut egui::Ui, diameter: f32, channel: &str) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(diameter, diameter), egui::Sense::hover());
    let p = ui.painter();
    let radius = diameter * 0.5;
    let center = rect.center();

    // Rich YouTube-creator badge with subtle inner ring
    p.circle_filled(center, radius, egui::Color32::from_rgb(204, 38, 52));
    p.circle_stroke(
        center,
        radius - 0.8,
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 55)),
    );

    let initial = channel
        .trim()
        .trim_start_matches('@')
        .chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('Y')
        .to_ascii_uppercase();

    p.text(
        center,
        egui::Align2::CENTER_CENTER,
        initial.to_string(),
        egui::FontId::proportional((diameter * 0.48).round()),
        egui::Color32::WHITE,
    );
}

fn paint_kebab_menu(ui: &mut egui::Ui, width: f32, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::hover());
    let p = ui.painter();
    let cx = rect.right() - 4.0;
    let top = rect.top() + 5.0;
    for i in 0..3 {
        p.circle_filled(egui::pos2(cx, top + i as f32 * 4.5), 1.35, color);
    }
}

fn add_clamped_label(
    ui: &mut egui::Ui,
    text: &str,
    font_size: f32,
    color: egui::Color32,
    max_width: f32,
    max_rows: usize,
) {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(font_size),
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: max_width.max(40.0),
        max_rows,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    ui.add(egui::Label::new(job).selectable(false));
}

fn draw_hairline_divider(ui: &mut egui::Ui, color: egui::Color32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.center().y),
        ],
        egui::Stroke::new(1.0_f32, color),
    );
}

fn draw_checklist_strip(ui: &mut egui::Ui, danger_zone_on: bool) {
    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(36, 38, 45))
        .stroke(egui::Stroke::new(
            1.0_f32,
            egui::Color32::from_rgb(56, 60, 70),
        ))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(
                        "Tip: Check that important text isn't covered by the bottom-right timestamp pill and still pops at 168px sidebar size.",
                    )
                    .size(11.0)
                    .color(egui::Color32::from_rgb(198, 204, 216)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let badge = if danger_zone_on {
                        ("Danger Zone ON", egui::Color32::from_rgb(255, 118, 122))
                    } else {
                        ("3 Live Sizes", egui::Color32::from_rgb(132, 188, 255))
                    };
                    ui.label(egui::RichText::new(badge.0).size(10.5).strong().color(badge.1));
                });
            });
        });
}

fn fallback_str<'a>(s: &'a str, fallback: &'a str) -> &'a str {
    if s.trim().is_empty() {
        fallback
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_test_path(tag: &str) -> PathBuf {
        static TEST_SEQ: AtomicU64 = AtomicU64::new(0);
        let n = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "yt_preview_test_{tag}_{}_{n}.jpg",
            std::process::id()
        ))
    }

    #[test]
    fn export_youtube_under_2mb_produces_valid_jpeg_under_limit() {
        let (w, h) = (1920u32, 1080u32);
        let mut img = RgbaImage::new(w, h);
        for (x, y, px) in img.enumerate_pixels_mut() {
            let r = ((x.wrapping_mul(3) ^ y.wrapping_mul(5)) & 0xFF) as u8;
            let g = (((x + y) / 4) & 0xFF) as u8;
            let b = ((x.wrapping_mul(7).wrapping_add(y.wrapping_mul(11))) & 0xFF) as u8;
            *px = image::Rgba([r, g, b, 255]);
        }

        let out_path = temp_test_path("1080p");
        let res = export_youtube_under_2mb(&img, &out_path)
            .expect("1080p YouTube export should succeed");

        assert!(
            res.bytes > 0 && res.bytes <= YT_SAFE_MAX_BYTES && res.bytes < 2_000_000,
            "Expected valid JPEG strictly < 2_000_000 bytes, got {} bytes",
            res.bytes
        );
        assert!(
            (JPEG_QUALITY_MIN..=JPEG_QUALITY_MAX).contains(&res.quality),
            "Expected quality in {}..={}, got {}",
            JPEG_QUALITY_MIN,
            JPEG_QUALITY_MAX,
            res.quality
        );

        let disk_bytes = std::fs::read(&out_path).expect("output JPEG should exist on disk");
        let _ = std::fs::remove_file(&out_path);

        assert_eq!(disk_bytes.len(), res.bytes);
        assert!(disk_bytes.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert!(disk_bytes.ends_with(&[0xFF, 0xD9]));

        let decoded =
            image::load_from_memory_with_format(&disk_bytes, image::ImageFormat::Jpeg)
                .expect("written bytes must decode as a valid JPEG");
        assert_eq!(decoded.width(), w);
        assert_eq!(decoded.height(), h);
    }

    #[test]
    fn export_youtube_under_2mb_downscales_noisy_4k_under_limit() {
        let (w, h) = (3840u32, 2160u32);
        let mut raw = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        for chunk in raw.chunks_exact_mut(4) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            chunk[0] = (state & 0xFF) as u8;
            chunk[1] = ((state >> 8) & 0xFF) as u8;
            chunk[2] = ((state >> 16) & 0xFF) as u8;
            chunk[3] = 255;
        }
        let img = RgbaImage::from_raw(w, h, raw).expect("4K RGBA buffer");

        let out_path = temp_test_path("noisy_4k");
        let res = export_youtube_under_2mb(&img, &out_path)
            .expect("noisy 4K export should downscale and succeed");

        assert!(
            res.bytes > 0 && res.bytes <= YT_SAFE_MAX_BYTES && res.bytes < 2_000_000,
            "Expected noisy 4K export strictly < 2_000_000 bytes, got {} bytes",
            res.bytes
        );

        let disk_bytes = std::fs::read(&out_path).expect("output JPEG should exist on disk");
        let _ = std::fs::remove_file(&out_path);

        let decoded =
            image::load_from_memory_with_format(&disk_bytes, image::ImageFormat::Jpeg)
                .expect("written bytes must decode as a valid JPEG");
        assert!(decoded.width() <= FALLBACK_MAX_WIDTH);
        assert!(decoded.height() <= FALLBACK_MAX_HEIGHT);
    }

    #[test]
    fn yt_preview_state_defaults_match_spec() {
        let state = YtPreviewState::default();
        assert!(!state.open);
        assert!(state.dark_mode);
        assert_eq!(
            state.mock_title,
            "I FORCED CLAUDE TO PLAY WITH CHEATS on DonutSMP"
        );
        assert_eq!(state.mock_channel, "@AssCheats");
        assert_eq!(state.mock_views, "142K views  •  2 hours ago");
        assert_eq!(state.mock_duration, "13:26");
        assert!(!state.show_danger_zone);
    }

    #[test]
    fn show_yt_preview_modal_renders_dark_and_light_modes_cleanly() {
        let ctx = egui::Context::default();
        let mut state = YtPreviewState {
            open: true,
            ..Default::default()
        };

        // Pass 1: Dark mode without danger zone
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            show_yt_preview_modal(ctx, &mut state, None);
        });
        assert!(state.open);

        // Pass 2: Light mode with danger zone enabled
        state.dark_mode = false;
        state.show_danger_zone = true;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            show_yt_preview_modal(ctx, &mut state, None);
        });
        assert!(state.open);
    }
}
