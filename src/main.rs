#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod fonts;
mod fx;
mod icons;
mod model;
mod pdn;
mod projects;
mod render;
mod updater;
mod yt_preview;

use crate::fonts::FontLibrary;
use crate::model::{apply_style_preset, ResolutionPreset, ThumbnailProject, ThumbnailStyle};
use crate::pdn::load_background_image;
use crate::render::RenderEngine;
use std::path::PathBuf;

fn main() {
    updater::cleanup_old_binary();
    let args: Vec<String> = std::env::args().collect();

    // Check if user requested headless CLI auto-generation mode (`--out` or `--help`)
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }

    if args.iter().any(|a| a == "--out") {
        if let Err(e) = run_cli(&args[1..]) {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
        return;
    }

    // Optional initial background passed as first positional arg or `--bg <path>`
    let mut initial_bg: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--bg" && i + 1 < args.len() {
            initial_bg = Some(PathBuf::from(&args[i + 1]));
            i += 2;
        } else if !args[i].starts_with('-') && initial_bg.is_none() {
            initial_bg = Some(PathBuf::from(&args[i]));
            i += 1;
        } else {
            i += 1;
        }
    }

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Auto Thumbnail Maker")
        .with_inner_size([1420.0, 820.0])
        .with_min_inner_size([1020.0, 620.0])
        .with_drag_and_drop(true);

    if let Some(icon) = load_embedded_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    if let Err(e) = eframe::run_native(
        "Auto Thumbnail Maker",
        options,
        Box::new(move |cc| Ok(Box::new(app::ThumbnailApp::new(cc, initial_bg)))),
    ) {
        eprintln!("Failed to start GUI: {e}");
        std::process::exit(1);
    }
}

fn load_embedded_app_icon() -> Option<eframe::egui::IconData> {
    const ICON_PNG: &[u8] = include_bytes!("../assets/icon_256.png");
    let img = image::load_from_memory(ICON_PNG).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(eframe::egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn run_cli(args: &[String]) -> Result<(), String> {
    let mut bg_path: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut preset_json: Option<PathBuf> = None;
    let mut style_template: Option<String> = None;
    let mut style_preset: Option<String> = None;
    let mut title: Option<String> = None;
    let mut subtitle: Option<String> = None;
    let mut nametag: Option<String> = None;
    let mut zoom_blur: Option<f32> = None;
    let mut radial_blur: Option<f32> = None;
    let mut gaussian_blur: Option<f32> = None;
    let mut no_frame = false;
    let mut auto_enhance = false;
    let mut res_4k = false;

    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let next = |idx: &mut usize| -> Result<String, String> {
            *idx += 1;
            args.get(*idx)
                .cloned()
                .ok_or_else(|| format!("Missing value for {flag}"))
        };
        match flag {
            "--bg" => bg_path = Some(PathBuf::from(next(&mut i)?)),
            "--out" => out_path = Some(PathBuf::from(next(&mut i)?)),
            "--project" => preset_json = Some(PathBuf::from(next(&mut i)?)),
            "--style" => style_template = Some(next(&mut i)?),
            "--preset" => style_preset = Some(next(&mut i)?),
            "--title" => title = Some(next(&mut i)?),
            "--subtitle" => subtitle = Some(next(&mut i)?),
            "--nametag" => nametag = Some(next(&mut i)?),
            "--zoom-blur" => {
                zoom_blur = Some(
                    next(&mut i)?
                        .parse()
                        .map_err(|_| "Invalid --zoom-blur number")?,
                )
            }
            "--radial-blur" => {
                radial_blur = Some(
                    next(&mut i)?
                        .parse()
                        .map_err(|_| "Invalid --radial-blur number")?,
                )
            }
            "--gaussian-blur" => {
                gaussian_blur = Some(
                    next(&mut i)?
                        .parse()
                        .map_err(|_| "Invalid --gaussian-blur number")?,
                )
            }
            "--no-frame" => no_frame = true,
            "--auto-enhance" => auto_enhance = true,
            "--4k" => res_4k = true,
            other => return Err(format!("Unknown option: {other}")),
        }
        i += 1;
    }

    let out_path = out_path.ok_or("Missing --out <file.png>")?;
    let mut fonts = FontLibrary::scan_system();

    let mut project = if let Some(jp) = preset_json {
        let s = std::fs::read_to_string(&jp)
            .map_err(|e| format!("Failed to read preset JSON: {e}"))?;
        serde_json::from_str::<ThumbnailProject>(&s)
            .map_err(|e| format!("Invalid preset JSON: {e}"))?
    } else if let Some(ref st_key) = style_template {
        let style = ThumbnailStyle::from_key(st_key).ok_or_else(|| {
            format!(
                "Unknown --style '{st_key}'. Valid: smp_3d, paintnet_classic, neon_3d, vs_battle, viral_arrow, clean_cinematic, spotlight_3d, chrome_showcase, glitch_montage, emerald_hardcore, tier_list, blank"
            )
        })?;
        style.build_project(
            fonts.default_font_name.clone(),
            fonts.preferred_chunky_3d_font(),
            fonts.preferred_minecraft_font(),
        )
    } else {
        ThumbnailProject::new_default(fonts.default_font_name.clone())
    };

    if let Some(ref key) = style_preset {
        apply_style_preset(&mut project, key);
    }
    if let Some(t) = title {
        if let Some(layer) = project.texts.get_mut(0) {
            layer.text = t;
            layer.visible = true;
        }
    }
    if let Some(sub) = subtitle {
        if let Some(layer) = project.texts.get_mut(1) {
            if sub.is_empty() {
                layer.visible = false;
            } else {
                layer.text = sub;
                layer.visible = true;
            }
        }
    }
    if let Some(tag) = nametag {
        if let Some(layer) = project.texts.get_mut(2) {
            if tag.is_empty() {
                layer.visible = false;
            } else {
                layer.text = tag;
                layer.visible = true;
            }
        }
    }
    if let Some(zb) = zoom_blur {
        project.blur.zoom_blur = zb;
    }
    if let Some(rb) = radial_blur {
        project.blur.radial_blur_deg = rb;
    }
    if let Some(gb) = gaussian_blur {
        project.blur.gaussian_blur = gb;
    }
    if no_frame {
        project.frame.enabled = false;
    }
    if auto_enhance {
        project.apply_auto_enhance();
    }
    if res_4k {
        project.resolution = ResolutionPreset::Uhd4k;
    }

    let bg = match bg_path {
        Some(ref p) => Some(load_background_image(p)?),
        None => None,
    };
    let (sw, sh) = bg.as_ref().map(|i| i.dimensions()).unwrap_or((1920, 1080));
    let (w, h) = project.resolution.dimensions(sw, sh);

    let t0 = std::time::Instant::now();
    let mut engine = RenderEngine::new();
    let (img, _) = engine.render(&project, bg.as_ref(), 1, &mut fonts, w, h, false);
    img.save(&out_path)
        .map_err(|e| format!("Failed saving {}: {e}", out_path.display()))?;

    println!(
        "Rendered {w}x{h} thumbnail in {:.0}ms -> {}",
        t0.elapsed().as_secs_f32() * 1000.0,
        out_path.display()
    );
    Ok(())
}

fn print_help() {
    println!(
        r#"Auto Thumbnail Maker (Rust) — Paint.NET Style Studio

GUI Mode (default):
  thumbnail-maker.exe [optional_background.png]

CLI Auto-Generation Mode:
  thumbnail-maker.exe --bg <img|pdn> --title "Title" [--subtitle "Sub"] --out <out.png>

Options:
  --bg <path>             Background image (PNG, JPG, WebP, BMP, or PDN)
  --style <name>          Thumbnail style template: smp_3d, paintnet_classic, neon_3d,
                          vs_battle, viral_arrow, clean_cinematic, spotlight_3d,
                          chrome_showcase, glitch_montage, emerald_hardcore, tier_list, blank
  --title <text>          Primary text layer (or Top Word in smp_3d)
  --subtitle <text>       Secondary text layer (or Main Title in smp_3d; "" to hide)
  --nametag <text>        Third text layer / Minecraft Nametag (e.g. "Opus 5.6")
  --preset <name>         Paint.NET color preset: pink_blue, cyan_purple, pastel_pink,
                          neon_tri, diag_cyan_pink, indigo_mint, purple_cyan,
                          chrome_right, sunset_fire, emerald_ice
  --project <preset.json> Load full saved JSON preset
  --zoom-blur <0..100>    Override Zoom Blur amount
  --radial-blur <0..25>   Override Radial Spin Blur degrees
  --gaussian-blur <0..40> Override Gaussian Blur radius
  --no-frame              Disable Paint.NET inset frame
  --auto-enhance          Apply one-click color, clarity & bloom boost
  --4k                    Export at 3840x2160
  --out <path>            Output PNG/JPG path
"#
    );
}
