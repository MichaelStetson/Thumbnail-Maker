//! Custom zero-dependency vector icon library & Paint.NET 5 × Figma Pro dark studio UI widgets.
//!
//! All glyphs are rendered directly through `egui::Painter` using pixel-snapped paths,
//! sampled curves, and strictly convex fills so icons stay razor-sharp at 14px–24px.

use eframe::egui;
use std::f32::consts::{PI, TAU};

/// Crisp vector icons covering canvas tools, layer actions, top bar commands, and built-in stickers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    // Canvas & Tools
    Move,
    Text,
    Brush,
    BlurCenter,
    Overlay,
    Sticker,
    CenterAlign,
    Nametag,

    // Layers & Actions
    EyeOpen,
    EyeClosed,
    Lock,
    Unlock,
    Plus,
    Trash,
    Duplicate,
    ArrowUp,
    ArrowDown,
    Sliders,
    Layers,
    History,

    // Top Bar & File
    GridHome,
    Save,
    Open,
    Export,
    Copy,
    Paste,
    Undo,
    Redo,
    Styles,
    YouTube,
    Compare,
    Guides,
    SparkleMagic,
    SunRays,
    Dice,
    Cube3d,
    Check,
    Warning,

    // Sticker previews (matching the 10 built-in vector stickers)
    StickerCurvedArrow,
    StickerStraightArrow,
    StickerCircle,
    StickerStarburst,
    StickerLightning,
    StickerSwoosh,
    StickerExclamation,
    StickerQuestion,
    StickerCheck,
    StickerCross,
}

/// Paints a crisp, pixel-snapped vector `icon` centered inside `rect` in `color`.
pub fn paint_icon(painter: &egui::Painter, rect: egui::Rect, icon: Icon, color: egui::Color32) {
    let s = rect.width().min(rect.height());
    if s <= 1.0 || color.a() == 0 {
        return;
    }

    let c = rect.center();
    let ox = c.x - s * 0.5;
    let oy = c.y - s * 0.5;

    // Smooth normalized coordinate mapper [0..1] -> screen Pos2.
    let p = |u: f32, v: f32| -> egui::Pos2 { egui::pos2(ox + u * s, oy + v * s) };

    // Pixel-snapped coordinate mapper (half-pixel center for crisp 1px–2px orthogonal lines).
    let ps = |u: f32, v: f32| -> egui::Pos2 {
        egui::pos2((ox + u * s).floor() + 0.5, (oy + v * s).floor() + 0.5)
    };

    let sw = (s * 0.095).clamp(1.35, 2.1);
    let thin = (s * 0.072).clamp(1.1, 1.6);
    let bold = (s * 0.125).clamp(1.75, 2.55);
    let stroke = egui::Stroke::new(sw, color);
    let thin_stroke = egui::Stroke::new(thin, color);
    let bold_stroke = egui::Stroke::new(bold, color);

    match icon {
        // =====================================================================
        // Canvas & Tools
        // =====================================================================
        Icon::Move => {
            let cx = ps(0.50, 0.50).x;
            let cy = ps(0.50, 0.50).y;
            let top = egui::pos2(cx, p(0.50, 0.14).y);
            let bot = egui::pos2(cx, p(0.50, 0.86).y);
            let left = egui::pos2(p(0.14, 0.50).x, cy);
            let right = egui::pos2(p(0.86, 0.50).x, cy);

            painter.line_segment([top, bot], stroke);
            painter.line_segment([left, right], stroke);

            let wing = s * 0.155;
            stroke_chevron(painter, top, egui::vec2(0.0, -1.0), wing, 0.72, stroke);
            stroke_chevron(painter, bot, egui::vec2(0.0, 1.0), wing, 0.72, stroke);
            stroke_chevron(painter, left, egui::vec2(-1.0, 0.0), wing, 0.72, stroke);
            stroke_chevron(painter, right, egui::vec2(1.0, 0.0), wing, 0.72, stroke);
        }

        Icon::Text => {
            let top_y = ps(0.50, 0.20).y;
            let bot_y = ps(0.50, 0.84).y;
            let left_x = ps(0.18, 0.20).x;
            let right_x = ps(0.82, 0.20).x;
            let mid_x = ps(0.50, 0.50).x;
            let drop_y = (top_y + s * 0.12).round() + 0.5;

            // Top serif crossbar with downward end ticks
            painter.line(
                vec![
                    egui::pos2(left_x, drop_y),
                    egui::pos2(left_x, top_y),
                    egui::pos2(right_x, top_y),
                    egui::pos2(right_x, drop_y),
                ],
                stroke,
            );
            // Stem (slightly stronger weight for legibility at 14px)
            painter.line_segment(
                [egui::pos2(mid_x, top_y), egui::pos2(mid_x, bot_y)],
                egui::Stroke::new((sw * 1.12).min(2.3), color),
            );
            // Foot serif
            painter.line_segment(
                [
                    egui::pos2(ps(0.35, 0.84).x, bot_y),
                    egui::pos2(ps(0.65, 0.84).x, bot_y),
                ],
                stroke,
            );
        }

        Icon::Brush => {
            // Slanted artist handle (convex tapered quad from upper-right to middle)
            let handle = vec![
                p(0.80, 0.13),
                p(0.88, 0.21),
                p(0.54, 0.55),
                p(0.45, 0.46),
            ];
            painter.add(egui::Shape::convex_polygon(
                handle,
                with_alpha(color, 0.24),
                stroke,
            ));

            // Ferrule band
            painter.line_segment([p(0.42, 0.49), p(0.51, 0.58)], bold_stroke);

            // Curved brush bristles sweeping down-left to fine tip
            let upper = sample_quad(p(0.43, 0.51), p(0.24, 0.56), p(0.15, 0.84), 8);
            let lower = sample_quad(p(0.15, 0.84), p(0.44, 0.84), p(0.49, 0.57), 8);
            let mut bristle = upper;
            bristle.extend(lower.into_iter().skip(1));
            painter.add(egui::Shape::closed_line(bristle, stroke));
            // Inner bristle fill dot for silhouette clarity
            painter.circle_filled(p(0.34, 0.67), s * 0.085, with_alpha(color, 0.35));
        }

        Icon::BlurCenter => {
            let center = p(0.50, 0.50);
            painter.circle_stroke(center, s * 0.31, stroke);
            painter.circle_stroke(
                center,
                s * 0.18,
                egui::Stroke::new(thin, with_alpha(color, 0.50)),
            );
            painter.circle_filled(center, (s * 0.075).max(1.3), color);

            // 4 cardinal reticle ticks
            let cx = ps(0.50, 0.50).x;
            let cy = ps(0.50, 0.50).y;
            painter.line_segment([egui::pos2(cx, p(0.5, 0.09).y), egui::pos2(cx, p(0.5, 0.25).y)], stroke);
            painter.line_segment([egui::pos2(cx, p(0.5, 0.75).y), egui::pos2(cx, p(0.5, 0.91).y)], stroke);
            painter.line_segment([egui::pos2(p(0.09, 0.5).x, cy), egui::pos2(p(0.25, 0.5).x, cy)], stroke);
            painter.line_segment([egui::pos2(p(0.75, 0.5).x, cy), egui::pos2(p(0.91, 0.5).x, cy)], stroke);
        }

        Icon::Overlay => {
            let frame = egui::Rect::from_min_max(ps(0.12, 0.18), ps(0.88, 0.82));
            painter.rect(
                frame,
                s * 0.11,
                with_alpha(color, 0.10),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.circle_filled(p(0.32, 0.36), (s * 0.068).max(1.2), color);
            painter.line(
                vec![
                    p(0.18, 0.76),
                    p(0.41, 0.50),
                    p(0.57, 0.65),
                    p(0.69, 0.53),
                    p(0.83, 0.76),
                ],
                stroke,
            );
        }

        Icon::Sticker => {
            // Rounded-feel sticker body with peeled bottom-right corner
            let body = vec![
                ps(0.16, 0.16),
                ps(0.84, 0.16),
                ps(0.84, 0.57),
                ps(0.57, 0.84),
                ps(0.16, 0.84),
            ];
            painter.add(egui::Shape::convex_polygon(
                body,
                with_alpha(color, 0.10),
                stroke,
            ));
            // Peeled corner flap triangle
            let flap = vec![ps(0.57, 0.84), ps(0.57, 0.57), ps(0.84, 0.57)];
            painter.add(egui::Shape::convex_polygon(
                flap,
                with_alpha(color, 0.30),
                thin_stroke,
            ));
            // Tiny crisp 4-point star emblem inside upper-left
            paint_spark4(painter, p(0.41, 0.42), s * 0.14, color);
        }

        Icon::CenterAlign => {
            let cx = ps(0.50, 0.50).x;
            // Subtle center guide axis
            painter.line_segment(
                [egui::pos2(cx, p(0.5, 0.12).y), egui::pos2(cx, p(0.5, 0.88).y)],
                egui::Stroke::new(thin, with_alpha(color, 0.42)),
            );
            let bar_stroke = egui::Stroke::new((sw * 1.12).min(2.3), color);
            for (y_norm, half_w) in [(0.28, 0.34), (0.50, 0.21), (0.72, 0.30)] {
                let y = ps(0.50, y_norm).y;
                painter.line_segment(
                    [egui::pos2(p(0.50 - half_w, y_norm).x, y), egui::pos2(p(0.50 + half_w, y_norm).x, y)],
                    bar_stroke,
                );
            }
        }

        Icon::Nametag => {
            // Crisp chamfered diagonal tag polygon (convex pentagon)
            let tag = vec![
                p(0.49, 0.14),
                p(0.85, 0.14),
                p(0.85, 0.50),
                p(0.48, 0.87),
                p(0.13, 0.52),
            ];
            painter.add(egui::Shape::convex_polygon(
                tag,
                with_alpha(color, 0.12),
                stroke,
            ));
            // Punch hole
            painter.circle_filled(p(0.68, 0.31), (s * 0.068).max(1.2), color);
            // Subtle name line across tag body
            painter.line_segment(
                [p(0.32, 0.51), p(0.50, 0.69)],
                egui::Stroke::new(thin, with_alpha(color, 0.72)),
            );
        }

        // =====================================================================
        // Layers & Actions
        // =====================================================================
        Icon::EyeOpen => {
            let top = sample_quad(p(0.10, 0.50), p(0.50, 0.13), p(0.90, 0.50), 12);
            let bot = sample_quad(p(0.90, 0.50), p(0.50, 0.87), p(0.10, 0.50), 12);
            let mut outline = top;
            outline.extend(bot.into_iter().skip(1));
            painter.add(egui::Shape::closed_line(outline, stroke));
            painter.circle_stroke(p(0.50, 0.50), s * 0.16, stroke);
            painter.circle_filled(p(0.50, 0.50), (s * 0.068).max(1.2), color);
        }

        Icon::EyeClosed => {
            let dim_stroke = egui::Stroke::new(sw, with_alpha(color, 0.72));
            let top = sample_quad(p(0.10, 0.50), p(0.50, 0.15), p(0.90, 0.50), 12);
            let bot = sample_quad(p(0.90, 0.50), p(0.50, 0.85), p(0.10, 0.50), 12);
            let mut outline = top;
            outline.extend(bot.into_iter().skip(1));
            painter.add(egui::Shape::closed_line(outline, dim_stroke));
            painter.circle_stroke(p(0.50, 0.50), s * 0.14, egui::Stroke::new(thin, with_alpha(color, 0.55)));
            // Clear diagonal slash
            painter.line_segment([p(0.16, 0.84), p(0.84, 0.16)], bold_stroke);
        }

        Icon::Lock => {
            let body = egui::Rect::from_min_max(ps(0.20, 0.46), ps(0.80, 0.88));
            painter.rect(
                body,
                s * 0.10,
                with_alpha(color, 0.18),
                stroke,
                egui::StrokeKind::Middle,
            );
            // Closed U-arch shackle
            let mut shackle = vec![p(0.33, 0.46)];
            shackle.extend(sample_arc(p(0.50, 0.31), s * 0.17, s * 0.17, PI, TAU, 12));
            shackle.push(p(0.67, 0.46));
            painter.line(shackle, stroke);

            // Keyhole
            painter.circle_filled(p(0.50, 0.64), (s * 0.058).max(1.2), color);
            painter.line_segment([p(0.50, 0.66), p(0.50, 0.76)], thin_stroke);
        }

        Icon::Unlock => {
            let body = egui::Rect::from_min_max(ps(0.20, 0.48), ps(0.80, 0.88));
            painter.rect(
                body,
                s * 0.10,
                with_alpha(color, 0.14),
                stroke,
                egui::StrokeKind::Middle,
            );
            // Open shackle lifted clearly above right side of body
            let mut shackle = vec![p(0.33, 0.48)];
            shackle.extend(sample_arc(
                p(0.50, 0.30),
                s * 0.17,
                s * 0.17,
                PI,
                1.82 * PI,
                12,
            ));
            painter.line(shackle, stroke);

            // Keyhole
            painter.circle_filled(p(0.50, 0.66), (s * 0.055).max(1.2), color);
            painter.line_segment([p(0.50, 0.68), p(0.50, 0.77)], thin_stroke);
        }

        Icon::Plus => {
            let cx = ps(0.50, 0.50).x;
            let cy = ps(0.50, 0.50).y;
            let plus_stroke = egui::Stroke::new((sw * 1.15).min(2.3), color);
            painter.line_segment([egui::pos2(p(0.18, 0.5).x, cy), egui::pos2(p(0.82, 0.5).x, cy)], plus_stroke);
            painter.line_segment([egui::pos2(cx, p(0.5, 0.18).y), egui::pos2(cx, p(0.5, 0.82).y)], plus_stroke);
        }

        Icon::Trash => {
            let lid_y = ps(0.50, 0.26).y;
            // Lid bar
            painter.line_segment(
                [egui::pos2(p(0.17, 0.26).x, lid_y), egui::pos2(p(0.83, 0.26).x, lid_y)],
                stroke,
            );
            // Top handle
            painter.line(
                vec![
                    egui::pos2(ps(0.38, 0.26).x, lid_y),
                    ps(0.38, 0.16),
                    ps(0.62, 0.16),
                    egui::pos2(ps(0.62, 0.26).x, lid_y),
                ],
                stroke,
            );
            // Tapered bin body
            painter.line(
                vec![
                    egui::pos2(p(0.25, 0.26).x, lid_y),
                    p(0.30, 0.85),
                    p(0.70, 0.85),
                    egui::pos2(p(0.75, 0.26).x, lid_y),
                ],
                stroke,
            );
            // Inner ribs
            painter.line_segment([p(0.42, 0.40), p(0.44, 0.72)], thin_stroke);
            painter.line_segment([p(0.58, 0.40), p(0.56, 0.72)], thin_stroke);
        }

        Icon::Duplicate => {
            // Back card (cleanly clipped so lines don't cross the front card)
            painter.line(
                vec![
                    ps(0.64, 0.34),
                    ps(0.64, 0.16),
                    ps(0.16, 0.16),
                    ps(0.16, 0.64),
                    ps(0.34, 0.64),
                ],
                stroke,
            );
            // Front card
            let front = egui::Rect::from_min_max(ps(0.35, 0.35), ps(0.84, 0.84));
            painter.rect(
                front,
                s * 0.08,
                with_alpha(color, 0.16),
                stroke,
                egui::StrokeKind::Middle,
            );
        }

        Icon::ArrowUp => {
            let cx = ps(0.50, 0.50).x;
            let tip = egui::pos2(cx, p(0.50, 0.18).y);
            let tail = egui::pos2(cx, p(0.50, 0.84).y);
            painter.line_segment([tail, tip], stroke);
            stroke_chevron(painter, tip, egui::vec2(0.0, -1.0), s * 0.26, 0.76, stroke);
        }

        Icon::ArrowDown => {
            let cx = ps(0.50, 0.50).x;
            let tip = egui::pos2(cx, p(0.50, 0.82).y);
            let tail = egui::pos2(cx, p(0.50, 0.16).y);
            painter.line_segment([tail, tip], stroke);
            stroke_chevron(painter, tip, egui::vec2(0.0, 1.0), s * 0.26, 0.76, stroke);
        }

        Icon::Sliders => {
            let kr = (s * 0.085).max(1.8);
            for (y_norm, kx_norm) in [(0.25, 0.34), (0.50, 0.68), (0.75, 0.42)] {
                let y = ps(0.50, y_norm).y;
                let lx = p(0.14, y_norm).x;
                let rx = p(0.86, y_norm).x;
                let kx = p(kx_norm, y_norm).x;
                if kx - kr > lx {
                    painter.line_segment([egui::pos2(lx, y), egui::pos2(kx - kr, y)], stroke);
                }
                if kx + kr < rx {
                    painter.line_segment([egui::pos2(kx + kr, y), egui::pos2(rx, y)], stroke);
                }
                painter.circle(egui::pos2(kx, y), kr, with_alpha(color, 0.24), stroke);
            }
        }

        Icon::Layers => {
            let top = vec![p(0.50, 0.14), p(0.87, 0.33), p(0.50, 0.52), p(0.13, 0.33)];
            painter.add(egui::Shape::convex_polygon(
                top,
                with_alpha(color, 0.18),
                stroke,
            ));
            painter.line(vec![p(0.13, 0.52), p(0.50, 0.71), p(0.87, 0.52)], stroke);
            painter.line(vec![p(0.13, 0.69), p(0.50, 0.88), p(0.87, 0.69)], stroke);
        }

        Icon::History => {
            let center = p(0.53, 0.52);
            let r = s * 0.33;
            // Counter-clockwise arc from upper-left (-145 deg) going CW around back to -220 deg
            let start = -0.78 * PI;
            let end = 0.90 * PI;
            let arc = sample_arc(center, r, r, start, end, 20);
            if let Some(&arc_start) = arc.first() {
                painter.line(arc, stroke);
                // Rewind arrowhead pointing counter-clockwise at the open top-left tip
                let dir = egui::vec2(-0.62, 0.78).normalized();
                stroke_chevron(painter, arc_start, dir, s * 0.16, 0.74, stroke);
            }
            // Clock hands
            painter.line(vec![p(0.53, 0.34), center, p(0.67, 0.61)], stroke);
        }

        // =====================================================================
        // Top Bar & File
        // =====================================================================
        Icon::GridHome => {
            let cells = [
                (0.15, 0.15, 0.44, 0.44),
                (0.56, 0.15, 0.85, 0.44),
                (0.15, 0.56, 0.44, 0.85),
                (0.56, 0.56, 0.85, 0.85),
            ];
            for (x0, y0, x1, y1) in cells {
                let r = egui::Rect::from_min_max(ps(x0, y0), ps(x1, y1));
                painter.rect(
                    r,
                    s * 0.075,
                    with_alpha(color, 0.16),
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
        }

        Icon::Save => {
            // Chamfered floppy disk outline (convex pentagon)
            let disk = vec![
                ps(0.17, 0.16),
                ps(0.70, 0.16),
                ps(0.84, 0.30),
                ps(0.84, 0.84),
                ps(0.17, 0.84),
            ];
            painter.add(egui::Shape::convex_polygon(
                disk,
                with_alpha(color, 0.10),
                stroke,
            ));
            // Top shutter pocket
            painter.line(
                vec![
                    ps(0.32, 0.16),
                    ps(0.32, 0.38),
                    ps(0.64, 0.38),
                    ps(0.64, 0.16),
                ],
                thin_stroke,
            );
            painter.line_segment([ps(0.54, 0.21), ps(0.54, 0.33)], thin_stroke);
            // Bottom label window
            painter.line(
                vec![
                    ps(0.28, 0.84),
                    ps(0.28, 0.55),
                    ps(0.72, 0.55),
                    ps(0.72, 0.84),
                ],
                thin_stroke,
            );
        }

        Icon::Open => {
            // Folder back + tab
            painter.line(
                vec![
                    p(0.13, 0.78),
                    p(0.13, 0.24),
                    p(0.41, 0.24),
                    p(0.49, 0.34),
                    p(0.79, 0.34),
                    p(0.79, 0.45),
                ],
                stroke,
            );
            // Open front flap (convex parallelogram)
            let flap = vec![p(0.13, 0.78), p(0.24, 0.46), p(0.90, 0.46), p(0.79, 0.78)];
            painter.add(egui::Shape::convex_polygon(
                flap,
                with_alpha(color, 0.18),
                stroke,
            ));
        }

        Icon::Export => {
            // Bottom U-tray
            painter.line(
                vec![
                    ps(0.16, 0.56),
                    ps(0.16, 0.83),
                    ps(0.84, 0.83),
                    ps(0.84, 0.56),
                ],
                stroke,
            );
            // Rising arrow
            let cx = ps(0.50, 0.50).x;
            let tip = egui::pos2(cx, p(0.50, 0.16).y);
            painter.line_segment([egui::pos2(cx, p(0.50, 0.64).y), tip], stroke);
            stroke_chevron(painter, tip, egui::vec2(0.0, -1.0), s * 0.23, 0.75, stroke);
        }

        Icon::Copy => {
            // Back sheet peeking top-left
            painter.line(
                vec![
                    ps(0.64, 0.28),
                    ps(0.64, 0.15),
                    ps(0.18, 0.15),
                    ps(0.18, 0.70),
                    ps(0.32, 0.70),
                ],
                stroke,
            );
            // Front sheet
            let front = egui::Rect::from_min_max(ps(0.34, 0.29), ps(0.83, 0.85));
            painter.rect(
                front,
                s * 0.08,
                with_alpha(color, 0.14),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([ps(0.45, 0.49), ps(0.72, 0.49)], thin_stroke);
            painter.line_segment([ps(0.45, 0.64), ps(0.66, 0.64)], thin_stroke);
        }

        Icon::Paste => {
            let board = egui::Rect::from_min_max(ps(0.20, 0.22), ps(0.80, 0.86));
            painter.rect(
                board,
                s * 0.09,
                with_alpha(color, 0.12),
                stroke,
                egui::StrokeKind::Middle,
            );
            let clip = egui::Rect::from_min_max(ps(0.36, 0.13), ps(0.64, 0.29));
            painter.rect(
                clip,
                s * 0.06,
                with_alpha(color, 0.30),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([ps(0.34, 0.49), ps(0.66, 0.49)], thin_stroke);
            painter.line_segment([ps(0.34, 0.65), ps(0.58, 0.65)], thin_stroke);
        }

        Icon::Undo => {
            let tip = p(0.20, 0.35);
            let mut path = vec![tip, p(0.58, 0.35)];
            path.extend(
                sample_arc(
                    p(0.58, 0.56),
                    s * 0.21,
                    s * 0.21,
                    -PI * 0.5,
                    PI * 0.5,
                    12,
                )
                .into_iter()
                .skip(1),
            );
            path.push(p(0.34, 0.77));
            painter.line(path, stroke);
            stroke_chevron(painter, tip, egui::vec2(-1.0, 0.0), s * 0.20, 0.78, stroke);
        }

        Icon::Redo => {
            let tip = p(0.80, 0.35);
            let mut path = vec![tip, p(0.42, 0.35)];
            path.extend(
                sample_arc(
                    p(0.42, 0.56),
                    s * 0.21,
                    s * 0.21,
                    -PI * 0.5,
                    -PI * 1.5,
                    12,
                )
                .into_iter()
                .skip(1),
            );
            path.push(p(0.66, 0.77));
            painter.line(path, stroke);
            stroke_chevron(painter, tip, egui::vec2(1.0, 0.0), s * 0.20, 0.78, stroke);
        }

        Icon::Styles => {
            // Artist palette outline: main C-curve + subtle bottom-right thumb indent
            let mut pal = sample_arc(p(0.50, 0.50), s * 0.37, s * 0.35, 0.26 * PI, 1.90 * PI, 24);
            if let (Some(&first), Some(&last)) = (pal.first(), pal.last()) {
                let indent = sample_quad(last, p(0.64, 0.56), first, 8);
                pal.extend(indent.into_iter().skip(1).take(7));
            }
            painter.add(egui::Shape::closed_line(pal, stroke));

            // 4 vivid paint swatch dots
            let dot_r = (s * 0.062).max(1.25);
            for (u, v) in [(0.34, 0.34), (0.52, 0.27), (0.68, 0.37), (0.29, 0.53)] {
                painter.circle_filled(p(u, v), dot_r, color);
            }
            // Thumb-hole ring
            painter.circle_stroke(p(0.51, 0.67), (s * 0.075).max(1.4), thin_stroke);
        }

        Icon::YouTube => {
            let pill = egui::Rect::from_min_max(ps(0.10, 0.22), ps(0.90, 0.78));
            painter.rect(
                pill,
                s * 0.17,
                with_alpha(color, 0.16),
                stroke,
                egui::StrokeKind::Middle,
            );
            // Crisp centered play triangle (optically shifted right slightly)
            painter.add(egui::Shape::convex_polygon(
                vec![p(0.42, 0.36), p(0.67, 0.50), p(0.42, 0.64)],
                color,
                egui::Stroke::NONE,
            ));
        }

        Icon::Compare => {
            let frame = egui::Rect::from_min_max(ps(0.13, 0.21), ps(0.87, 0.79));
            let mid_x = ps(0.50, 0.50).x;
            // Shaded "before" left half
            let left_half = egui::Rect::from_min_max(
                egui::pos2(frame.left() + 1.0, frame.top() + 1.0),
                egui::pos2(mid_x, frame.bottom() - 1.0),
            );
            painter.rect_filled(left_half, 1.0, with_alpha(color, 0.24));
            painter.rect_stroke(frame, s * 0.09, stroke, egui::StrokeKind::Middle);
            // Prominent vertical divider protruding slightly top & bottom
            painter.line_segment(
                [egui::pos2(mid_x, p(0.5, 0.11).y), egui::pos2(mid_x, p(0.5, 0.89).y)],
                bold_stroke,
            );
            // Tiny left/right arrows indicating swipe comparison
            stroke_chevron(painter, p(0.27, 0.50), egui::vec2(-1.0, 0.0), s * 0.10, 0.78, thin_stroke);
            stroke_chevron(painter, p(0.73, 0.50), egui::vec2(1.0, 0.0), s * 0.10, 0.78, thin_stroke);
        }

        Icon::Guides => {
            let frame = egui::Rect::from_min_max(ps(0.14, 0.18), ps(0.86, 0.82));
            painter.rect_stroke(frame, s * 0.06, stroke, egui::StrokeKind::Middle);
            let grid_stroke = egui::Stroke::new(thin, with_alpha(color, 0.72));
            for u in [0.38, 0.62] {
                let x = ps(u, 0.50).x;
                painter.line_segment([egui::pos2(x, frame.top()), egui::pos2(x, frame.bottom())], grid_stroke);
            }
            for v in [0.39, 0.61] {
                let y = ps(0.50, v).y;
                painter.line_segment([egui::pos2(frame.left(), y), egui::pos2(frame.right(), y)], grid_stroke);
            }
        }

        Icon::SparkleMagic => {
            // Diagonal magic wand from bottom-left toward top-right
            painter.line_segment([p(0.16, 0.84), p(0.62, 0.38)], bold_stroke);
            // Wand tip ferrule accent
            painter.line_segment(
                [p(0.49, 0.45), p(0.55, 0.51)],
                egui::Stroke::new(thin, with_alpha(color, 0.85)),
            );
            // Hero 4-point sparkle at wand tip + two smaller magic sparks
            paint_spark4(painter, p(0.73, 0.27), s * 0.17, color);
            paint_spark4(painter, p(0.32, 0.26), s * 0.10, with_alpha(color, 0.88));
            paint_spark4(painter, p(0.76, 0.64), s * 0.095, with_alpha(color, 0.82));
        }

        Icon::SunRays => {
            let center = p(0.50, 0.50);
            painter.circle(center, s * 0.18, with_alpha(color, 0.24), stroke);
            for i in 0..8 {
                let ang = i as f32 * (TAU / 8.0);
                let dir = egui::vec2(ang.cos(), ang.sin());
                painter.line_segment([center + dir * (s * 0.29), center + dir * (s * 0.44)], stroke);
            }
        }

        Icon::Dice => {
            let body = egui::Rect::from_min_max(ps(0.16, 0.16), ps(0.84, 0.84));
            painter.rect(
                body,
                s * 0.14,
                with_alpha(color, 0.12),
                stroke,
                egui::StrokeKind::Middle,
            );
            let pip = (s * 0.062).max(1.25);
            for (u, v) in [
                (0.50, 0.50),
                (0.33, 0.33),
                (0.67, 0.33),
                (0.33, 0.67),
                (0.67, 0.67),
            ] {
                painter.circle_filled(p(u, v), pip, color);
            }
        }

        Icon::Cube3d => {
            let top = p(0.50, 0.12);
            let ur = p(0.84, 0.31);
            let lr = p(0.84, 0.69);
            let bot = p(0.50, 0.88);
            let ll = p(0.16, 0.69);
            let ul = p(0.16, 0.31);
            let mid = p(0.50, 0.50);

            // Subtle isometric shading on top and right faces (strictly convex quads)
            painter.add(egui::Shape::convex_polygon(
                vec![top, ur, mid, ul],
                with_alpha(color, 0.10),
                egui::Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                vec![mid, ur, lr, bot],
                with_alpha(color, 0.26),
                egui::Stroke::NONE,
            ));

            // Crisp outer hexagon + internal Y-edges
            painter.add(egui::Shape::closed_line(vec![top, ur, lr, bot, ll, ul], stroke));
            painter.line_segment([mid, ul], thin_stroke);
            painter.line_segment([mid, ur], thin_stroke);
            painter.line_segment([mid, bot], thin_stroke);
        }

        Icon::Check => {
            painter.line(vec![p(0.18, 0.53), p(0.41, 0.76), p(0.83, 0.25)], bold_stroke);
        }

        Icon::Warning => {
            let tri = vec![p(0.50, 0.15), p(0.87, 0.83), p(0.13, 0.83)];
            painter.add(egui::Shape::convex_polygon(
                tri,
                with_alpha(color, 0.15),
                stroke,
            ));
            let cx = ps(0.50, 0.50).x;
            painter.line_segment(
                [egui::pos2(cx, p(0.5, 0.37).y), egui::pos2(cx, p(0.5, 0.59).y)],
                stroke,
            );
            painter.circle_filled(egui::pos2(cx, p(0.5, 0.72).y), (s * 0.056).max(1.2), color);
        }

        // =====================================================================
        // Sticker Previews (matching the 10 built-in vector stickers)
        // =====================================================================
        Icon::StickerCurvedArrow => {
            // Sweeping YouTube clickbait curved arrow
            let tail = p(0.16, 0.80);
            let ctrl = p(0.20, 0.26);
            let neck = p(0.68, 0.30);
            let tip = p(0.86, 0.33);
            let curve = sample_quad(tail, ctrl, neck, 14);
            painter.line(curve, egui::Stroke::new((bold * 1.12).min(3.0), color));
            let dir = (tip - neck).normalized();
            filled_arrowhead(painter, tip, dir, s * 0.30, s * 0.18, color);
        }

        Icon::StickerStraightArrow => {
            let tail = p(0.15, 0.83);
            let neck = p(0.66, 0.32);
            let tip = p(0.86, 0.14);
            painter.line_segment([tail, neck], egui::Stroke::new((bold * 1.18).min(3.1), color));
            let dir = (tip - tail).normalized();
            filled_arrowhead(painter, tip, dir, s * 0.33, s * 0.20, color);
        }

        Icon::StickerCircle => {
            let center = p(0.50, 0.50);
            painter.circle_stroke(
                center,
                s * 0.35,
                egui::Stroke::new((bold * 1.15).min(3.0), color),
            );
            // Subtle energetic highlight arc inside so it feels like a clickbait marker ring
            let inner = sample_arc(center, s * 0.26, s * 0.26, -0.82 * PI, -0.18 * PI, 10);
            painter.line(inner, egui::Stroke::new(thin, with_alpha(color, 0.52)));
        }

        Icon::StickerStarburst => {
            // 8-point comic explosion starburst decomposed into 16 strictly convex center triangles
            let center = p(0.50, 0.50);
            let outer_r = s * 0.43;
            let inner_r = s * 0.22;
            let pts_count = 16usize;
            let mut ring = Vec::with_capacity(pts_count);
            for i in 0..pts_count {
                let ang = -PI * 0.5 + (i as f32) * (TAU / pts_count as f32);
                let r = if i % 2 == 0 { outer_r } else { inner_r };
                ring.push(center + egui::vec2(ang.cos() * r, ang.sin() * r));
            }
            let fill = with_alpha(color, 0.28);
            for i in 0..pts_count {
                let a = ring[i];
                let b = ring[(i + 1) % pts_count];
                painter.add(egui::Shape::convex_polygon(
                    vec![center, a, b],
                    fill,
                    egui::Stroke::NONE,
                ));
            }
            painter.add(egui::Shape::closed_line(ring, stroke));
        }

        Icon::StickerLightning => {
            // Two-triangle convex decomposition of a jagged lightning bolt
            let fill = with_alpha(color, 0.34);
            painter.add(egui::Shape::convex_polygon(
                vec![p(0.60, 0.10), p(0.22, 0.53), p(0.51, 0.53)],
                fill,
                egui::Stroke::NONE,
            ));
            painter.add(egui::Shape::convex_polygon(
                vec![p(0.49, 0.47), p(0.78, 0.47), p(0.40, 0.90)],
                fill,
                egui::Stroke::NONE,
            ));
            painter.add(egui::Shape::closed_line(
                vec![
                    p(0.60, 0.10),
                    p(0.22, 0.53),
                    p(0.48, 0.53),
                    p(0.40, 0.90),
                    p(0.78, 0.47),
                    p(0.52, 0.47),
                ],
                stroke,
            ));
        }

        Icon::StickerSwoosh => {
            // Tapered dynamic swoosh ribbon rendered as non-degenerate convex triangles/quads
            let steps = 10usize;
            let top_curve = sample_quad(p(0.11, 0.67), p(0.47, 0.72), p(0.89, 0.28), steps);
            let bot_curve = sample_quad(p(0.11, 0.67), p(0.52, 0.90), p(0.89, 0.28), steps);
            for i in 0..steps {
                let poly = if i == 0 {
                    vec![top_curve[0], top_curve[1], bot_curve[1]]
                } else if i + 1 == steps {
                    vec![top_curve[i], top_curve[i + 1], bot_curve[i]]
                } else {
                    vec![top_curve[i], top_curve[i + 1], bot_curve[i + 1], bot_curve[i]]
                };
                painter.add(egui::Shape::convex_polygon(poly, color, egui::Stroke::NONE));
            }
        }

        Icon::StickerExclamation => {
            // Chunky comic exclamation bar (tapered convex trapezoid) + bold dot
            let bar = vec![p(0.41, 0.13), p(0.59, 0.13), p(0.54, 0.61), p(0.46, 0.61)];
            painter.add(egui::Shape::convex_polygon(bar, color, egui::Stroke::NONE));
            painter.circle_filled(p(0.50, 0.80), (s * 0.105).max(1.8), color);
        }

        Icon::StickerQuestion => {
            let mut hook = sample_arc(
                p(0.50, 0.31),
                s * 0.19,
                s * 0.17,
                -0.92 * PI,
                0.28 * PI,
                14,
            );
            hook.extend(
                sample_quad(
                    *hook.last().unwrap_or(&p(0.62, 0.44)),
                    p(0.50, 0.51),
                    p(0.50, 0.62),
                    6,
                )
                .into_iter()
                .skip(1),
            );
            painter.line(hook, egui::Stroke::new((bold * 1.15).min(3.0), color));
            painter.circle_filled(p(0.50, 0.81), (s * 0.095).max(1.7), color);
        }

        Icon::StickerCheck => {
            let center = p(0.50, 0.50);
            painter.circle(center, s * 0.39, with_alpha(color, 0.18), stroke);
            painter.line(
                vec![p(0.30, 0.52), p(0.44, 0.67), p(0.72, 0.34)],
                bold_stroke,
            );
        }

        Icon::StickerCross => {
            let center = p(0.50, 0.50);
            painter.circle(center, s * 0.39, with_alpha(color, 0.18), stroke);
            painter.line_segment([p(0.34, 0.34), p(0.66, 0.66)], bold_stroke);
            painter.line_segment([p(0.66, 0.34), p(0.34, 0.66)], bold_stroke);
        }
    }
}

// =============================================================================
// Reusable Paint.NET 5 × Figma Pro Studio UI Widgets
// =============================================================================

/// Square studio icon button with active highlight, hover feedback, and optional tooltip.
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    size: f32,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let (rect, mut response) =
        ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let (fill, border, icon_col) = if !enabled {
            (
                egui::Color32::from_rgb(38, 39, 43),
                egui::Color32::from_rgb(54, 55, 60),
                egui::Color32::from_rgb(102, 106, 114),
            )
        } else if active {
            let bg = if pressed {
                egui::Color32::from_rgb(40, 114, 204)
            } else if hovered {
                egui::Color32::from_rgba_unmultiplied(60, 144, 240, 138)
            } else {
                egui::Color32::from_rgba_unmultiplied(50, 130, 224, 104)
            };
            (
                bg,
                egui::Color32::from_rgb(92, 174, 255),
                egui::Color32::WHITE,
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

        let painter = ui.painter();
        let radius = egui::CornerRadius::same(4);
        painter.rect(
            rect,
            radius,
            fill,
            egui::Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );

        let inset = (size * 0.21).clamp(3.0, 6.0);
        paint_icon(painter, rect.shrink(inset), icon, icon_col);
    }

    if !tooltip.is_empty() {
        response = response.on_hover_text(tooltip);
    }
    response
}

/// Studio button pairing a vector icon and crisp label.
///
/// Pass `size.x <= 0.0` to auto-fit width to the icon + label, or provide an explicit width.
/// Set `accent = true` for primary CTA actions (e.g. Export / Save / Magic).
pub fn icon_label_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    size: egui::Vec2,
    active: bool,
    accent: bool,
    tooltip: &str,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let h = if size.y > 0.0 { size.y } else { 26.0 };
    let font_sz = (h * 0.44).clamp(10.5, 13.0);
    let icon_sz = (h * 0.56).clamp(12.0, 17.5);
    let gap = if label.is_empty() { 0.0 } else { 5.5 };
    let pad_x = 9.0_f32;

    let (fill, border, fg_col) = if !enabled {
        (
            egui::Color32::from_rgb(38, 39, 43),
            egui::Color32::from_rgb(54, 55, 60),
            egui::Color32::from_rgb(108, 112, 120),
        )
    } else if accent {
        (
            egui::Color32::from_rgb(42, 122, 224),
            egui::Color32::from_rgb(98, 178, 255),
            egui::Color32::WHITE,
        )
    } else if active {
        (
            egui::Color32::from_rgba_unmultiplied(50, 130, 224, 108),
            egui::Color32::from_rgb(92, 174, 255),
            egui::Color32::WHITE,
        )
    } else {
        (
            egui::Color32::from_rgb(48, 49, 54),
            egui::Color32::from_rgb(72, 74, 82),
            egui::Color32::from_rgb(230, 234, 242),
        )
    };

    let galley = if label.is_empty() {
        None
    } else {
        Some(ui.painter().layout_no_wrap(
            label.to_string(),
            egui::FontId::proportional(font_sz),
            egui::Color32::PLACEHOLDER,
        ))
    };
    let text_w = galley.as_ref().map_or(0.0, |g| g.size().x);
    let content_w = icon_sz + gap + text_w;
    let w = if size.x > 0.0 {
        size.x
    } else {
        (content_w + pad_x * 2.0).ceil()
    };

    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let (draw_fill, draw_border, draw_fg) = if !enabled {
            (fill, border, fg_col)
        } else if accent {
            if pressed {
                (
                    egui::Color32::from_rgb(32, 102, 194),
                    egui::Color32::from_rgb(92, 172, 252),
                    egui::Color32::WHITE,
                )
            } else if hovered {
                (
                    egui::Color32::from_rgb(58, 140, 244),
                    egui::Color32::from_rgb(130, 200, 255),
                    egui::Color32::WHITE,
                )
            } else {
                (fill, border, fg_col)
            }
        } else if active {
            if pressed {
                (
                    egui::Color32::from_rgb(40, 114, 204),
                    egui::Color32::from_rgb(100, 180, 255),
                    egui::Color32::WHITE,
                )
            } else if hovered {
                (
                    egui::Color32::from_rgba_unmultiplied(62, 144, 240, 144),
                    egui::Color32::from_rgb(112, 188, 255),
                    egui::Color32::WHITE,
                )
            } else {
                (fill, border, fg_col)
            }
        } else if pressed {
            (
                egui::Color32::from_rgb(42, 44, 50),
                egui::Color32::from_rgb(92, 152, 224),
                egui::Color32::WHITE,
            )
        } else if hovered {
            (
                egui::Color32::from_rgb(64, 66, 74),
                egui::Color32::from_rgb(104, 108, 120),
                egui::Color32::from_rgb(248, 250, 255),
            )
        } else {
            (fill, border, fg_col)
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            egui::CornerRadius::same(4),
            draw_fill,
            egui::Stroke::new(1.0_f32, draw_border),
            egui::StrokeKind::Inside,
        );

        // Subtle top bevel sheen on accent buttons for studio polish
        if accent && enabled {
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 4.0, rect.top() + 1.5),
                    egui::pos2(rect.right() - 4.0, rect.top() + 1.5),
                ],
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 42)),
            );
        }

        let start_x = (rect.center().x - content_w * 0.5).max(rect.left() + 6.0);
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(start_x + icon_sz * 0.5, rect.center().y),
            egui::vec2(icon_sz, icon_sz),
        );
        paint_icon(painter, icon_rect, icon, draw_fg);

        if let Some(galley) = galley {
            let text_pos = egui::pos2(
                icon_rect.right() + gap,
                rect.center().y - galley.size().y * 0.5,
            );
            let clip = rect.shrink2(egui::vec2(4.0, 1.0));
            ui.painter_at(clip).galley(text_pos, galley, draw_fg);
        }
    }

    if !tooltip.is_empty() {
        response = response.on_hover_text(tooltip);
    }
    response
}

/// Sleek Figma-style rounded pill tab with a crisp leading vector icon.
pub fn pill_tab(ui: &mut egui::Ui, icon: Icon, label: &str, active: bool) -> egui::Response {
    let enabled = ui.is_enabled();
    let h = 24.0_f32;
    let icon_sz = 13.5_f32;
    let gap = if label.is_empty() { 0.0 } else { 5.0 };
    let pad_x = 10.0_f32;

    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(11.5),
        egui::Color32::PLACEHOLDER,
    );
    let content_w = icon_sz + gap + galley.size().x;
    let w = (content_w + pad_x * 2.0).ceil();

    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let hovered = enabled && response.hovered();

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let (fill, border, fg) = if !enabled {
            (
                egui::Color32::from_rgb(36, 37, 41),
                egui::Color32::from_rgb(50, 52, 58),
                egui::Color32::from_rgb(104, 108, 116),
            )
        } else if active {
            let bg = if hovered {
                egui::Color32::from_rgb(56, 134, 232)
            } else {
                egui::Color32::from_rgb(44, 120, 216)
            };
            (
                bg,
                egui::Color32::from_rgb(104, 182, 255),
                egui::Color32::WHITE,
            )
        } else if hovered {
            (
                egui::Color32::from_rgb(54, 56, 64),
                egui::Color32::from_rgb(84, 88, 100),
                egui::Color32::from_rgb(236, 240, 248),
            )
        } else {
            (
                egui::Color32::from_rgb(35, 36, 40),
                egui::Color32::from_rgb(54, 56, 62),
                egui::Color32::from_rgb(176, 182, 194),
            )
        };

        let painter = ui.painter();
        painter.rect(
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
        paint_icon(painter, icon_rect, icon, fg);

        if !label.is_empty() {
            let text_pos = egui::pos2(
                icon_rect.right() + gap,
                rect.center().y - galley.size().y * 0.5,
            );
            painter.galley(text_pos, galley, fg);
        }
    }

    response
}

/// Crisp modern studio toggle chip: vivid studio blue + gold accent when ON, subtle dark charcoal when OFF.
///
/// Returns `true` when the user clicks to toggle `*value`.
pub fn toggle_chip(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    value: &mut bool,
    tooltip: &str,
) -> bool {
    let enabled = ui.is_enabled();
    let h = 23.0_f32;
    let icon_sz = 13.0_f32;
    let gap = if label.is_empty() { 0.0 } else { 5.0 };
    let pad_x = 8.5_f32;

    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(11.0),
        egui::Color32::PLACEHOLDER,
    );
    let content_w = icon_sz + gap + galley.size().x;
    let w = (content_w + pad_x * 2.0).ceil();

    let (rect, mut response) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let hovered = enabled && response.hovered();

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let mut changed = false;
    if enabled && response.clicked() {
        *value = !*value;
        changed = true;
    }

    if ui.is_rect_visible(rect) {
        let (fill, border, icon_col, label_col) = if !enabled {
            (
                egui::Color32::from_rgb(36, 37, 41),
                egui::Color32::from_rgb(52, 54, 60),
                egui::Color32::from_rgb(98, 102, 110),
                egui::Color32::from_rgb(104, 108, 116),
            )
        } else if *value {
            let bg = if hovered {
                egui::Color32::from_rgba_unmultiplied(60, 144, 244, 118)
            } else {
                egui::Color32::from_rgba_unmultiplied(46, 128, 228, 86)
            };
            (
                bg,
                egui::Color32::from_rgb(94, 178, 255),
                egui::Color32::from_rgb(252, 208, 92), // crisp studio gold accent icon
                egui::Color32::WHITE,
            )
        } else if hovered {
            (
                egui::Color32::from_rgb(54, 56, 64),
                egui::Color32::from_rgb(90, 94, 106),
                egui::Color32::from_rgb(214, 220, 232),
                egui::Color32::from_rgb(232, 236, 244),
            )
        } else {
            (
                egui::Color32::from_rgb(38, 39, 44),
                egui::Color32::from_rgb(62, 64, 72),
                egui::Color32::from_rgb(154, 160, 172),
                egui::Color32::from_rgb(180, 186, 198),
            )
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            egui::CornerRadius::same(11),
            fill,
            egui::Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );

        let start_x = rect.center().x - content_w * 0.5;
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(start_x + icon_sz * 0.5, rect.center().y),
            egui::vec2(icon_sz, icon_sz),
        );
        paint_icon(painter, icon_rect, icon, icon_col);

        if !label.is_empty() {
            let text_pos = egui::pos2(
                icon_rect.right() + gap,
                rect.center().y - galley.size().y * 0.5,
            );
            painter.galley(text_pos, galley, label_col);
        }
    }

    if !tooltip.is_empty() {
        response = response.on_hover_text(tooltip);
    }
    let _ = response;
    changed
}

/// Paints a crisp Paint.NET-style transparency checkerboard inside `rect`.
pub fn paint_checkerboard(painter: &egui::Painter, rect: egui::Rect, cell: f32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let tile = cell.max(2.0);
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

/// Renders a clean inspector section header with an accent pill bar, vector icon, title, and trailing rule.
pub fn section_header(ui: &mut egui::Ui, icon: Icon, title: &str, accent: egui::Color32) {
    let w = ui.available_width().max(80.0);
    let h = 21.0_f32;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());

    if !ui.is_rect_visible(rect) {
        return;
    }

    let painter = ui.painter();

    // Left vertical accent pill
    let bar = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - 6.0),
        egui::vec2(2.5, 12.0),
    );
    painter.rect_filled(bar, 1.5, accent);

    // Crisp vector icon
    let icon_sz = 13.5_f32;
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(bar.right() + 5.5 + icon_sz * 0.5, rect.center().y),
        egui::vec2(icon_sz, icon_sz),
    );
    paint_icon(painter, icon_rect, icon, accent);

    // Crisp studio title
    let title_col = egui::Color32::from_rgb(234, 238, 246);
    let galley = painter.layout_no_wrap(
        title.to_string(),
        egui::FontId::proportional(11.5),
        title_col,
    );
    let text_x = icon_rect.right() + 5.0;
    let text_y = rect.center().y - galley.size().y * 0.5;
    let rule_start_x = text_x + galley.size().x + 8.0;
    painter.galley(egui::pos2(text_x, text_y), galley, title_col);

    // Subtle trailing divider line
    if rule_start_x < rect.right() - 4.0 {
        let rule_y = rect.center().y.floor() + 0.5;
        painter.line_segment(
            [egui::pos2(rule_start_x, rule_y), egui::pos2(rect.right(), rule_y)],
            egui::Stroke::new(1.0_f32, with_alpha(accent, 0.26)),
        );
    }
}

// =============================================================================
// Private Vector Geometry Helpers
// =============================================================================

#[inline]
fn with_alpha(c: egui::Color32, mul: f32) -> egui::Color32 {
    let a = ((c.a() as f32) * mul).clamp(0.0, 255.0).round() as u8;
    egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn sample_quad(a: egui::Pos2, ctrl: egui::Pos2, b: egui::Pos2, steps: usize) -> Vec<egui::Pos2> {
    let n = steps.max(2);
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        let x = u * u * a.x + 2.0 * u * t * ctrl.x + t * t * b.x;
        let y = u * u * a.y + 2.0 * u * t * ctrl.y + t * t * b.y;
        pts.push(egui::pos2(x, y));
    }
    pts
}

fn sample_arc(
    center: egui::Pos2,
    rx: f32,
    ry: f32,
    start_angle: f32,
    end_angle: f32,
    steps: usize,
) -> Vec<egui::Pos2> {
    let n = steps.max(2);
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let ang = start_angle + (end_angle - start_angle) * t;
        pts.push(egui::pos2(
            center.x + ang.cos() * rx,
            center.y + ang.sin() * ry,
        ));
    }
    pts
}

/// Draws a symmetrical open chevron arrowhead at `tip` pointing along normalized `dir`.
fn stroke_chevron(
    painter: &egui::Painter,
    tip: egui::Pos2,
    dir: egui::Vec2,
    wing_len: f32,
    half_angle: f32,
    stroke: egui::Stroke,
) {
    let back = -dir.normalized();
    let (sin_a, cos_a) = half_angle.sin_cos();
    let left_v = egui::vec2(back.x * cos_a - back.y * sin_a, back.x * sin_a + back.y * cos_a);
    let right_v = egui::vec2(back.x * cos_a + back.y * sin_a, -back.x * sin_a + back.y * cos_a);
    painter.line(
        vec![tip + left_v * wing_len, tip, tip + right_v * wing_len],
        stroke,
    );
}

/// Draws a solid convex triangular arrowhead at `tip` pointing along normalized `dir`.
fn filled_arrowhead(
    painter: &egui::Painter,
    tip: egui::Pos2,
    dir: egui::Vec2,
    len: f32,
    half_width: f32,
    color: egui::Color32,
) {
    let d = dir.normalized();
    let perp = egui::vec2(-d.y, d.x);
    let base = tip - d * len;
    painter.add(egui::Shape::convex_polygon(
        vec![tip, base + perp * half_width, base - perp * half_width],
        color,
        egui::Stroke::NONE,
    ));
}

/// Paints a crisp 4-point star sparkle centered at `center` using 4 strictly convex triangles.
fn paint_spark4(painter: &egui::Painter, center: egui::Pos2, radius: f32, color: egui::Color32) {
    let inner = radius * 0.28;
    let n = egui::pos2(center.x, center.y - radius);
    let e = egui::pos2(center.x + radius, center.y);
    let s = egui::pos2(center.x, center.y + radius);
    let w = egui::pos2(center.x - radius, center.y);

    let ne = egui::pos2(center.x + inner, center.y - inner);
    let se = egui::pos2(center.x + inner, center.y + inner);
    let sw = egui::pos2(center.x - inner, center.y + inner);
    let nw = egui::pos2(center.x - inner, center.y - inner);

    for (tip, a, b) in [(n, ne, nw), (e, se, ne), (s, sw, se), (w, nw, sw)] {
        painter.add(egui::Shape::convex_polygon(
            vec![center, b, tip, a],
            color,
            egui::Stroke::NONE,
        ));
    }
}
