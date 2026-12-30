//! Crisp vector icons rendered from official **Lucide** (`24×24`) SVG paths in pure Rust.
//!
//! Icon paths sourced from https://github.com/lucide-icons/lucide (ISC License) —
//! the same open-source icon library used by Wispr Flow.
//!
//! Supports `M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `Q/q`, `A/a` (exact SVG arc conversion),
//! and `Z/z` with round line caps for browser-crisp anti-aliased rendering at any DPI.

use eframe::egui::epaint::PathShape;
use eframe::egui::{Color32, Painter, Pos2, Rect, Stroke};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug)]
pub enum Icon {
    Home,
    History,
    Dictionary,
    Models,
    Style,
    Settings,
    AudioLines,
    PanelLeft,
    Sun,
    Moon,
    Copy,
    Trash,
    Play,
    RotateCw,
    Star,
    StarFilled,
    Stop,
    Search,
    Plus,
    Pencil,
    Close,
    RefreshCw,
    Upload,
    Check,
    Mic,
}

/// Paint a `24×24`-viewBox Lucide icon centered at `center` with logical `size` (e.g. `18.0`).
pub fn paint(painter: &Painter, center: Pos2, size: f32, icon: Icon, color: Color32, stroke_w: f32) {
    let scale = size / 24.0;
    let origin = Pos2::new(center.x - size * 0.5, center.y - size * 0.5);
    let tx = |x: f32, y: f32| Pos2::new(origin.x + x * scale, origin.y + y * scale);
    let stroke = Stroke::new(stroke_w, color);

    let draw_path = |d: &str| render_svg_path(painter, d, origin, scale, stroke);
    let draw_circle = |cx: f32, cy: f32, r: f32| {
        painter.circle_stroke(tx(cx, cy), r * scale, stroke);
    };

    match icon {
        Icon::Home => {
            // Pixel-snapped 2x2 symmetric grid (exact Wispr Flow proportions: four identical 7x7 squares, 2px gap)
            let sq = (size * (7.0 / 20.0)).round().max(4.0);
            let gap = (size * (2.0 / 20.0)).round().max(1.0);
            let total = sq * 2.0 + gap;
            let ox = (center.x - total * 0.5).round();
            let oy = (center.y - total * 0.5).round();
            let cr = eframe::egui::CornerRadius::same(1);
            let st = Stroke::new((size * (1.35 / 20.0)).max(1.0), color);
            for (col, row) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let x = ox + col * (sq + gap);
                let y = oy + row * (sq + gap);
                painter.rect_stroke(
                    Rect::from_min_size(Pos2::new(x, y), eframe::egui::vec2(sq, sq)),
                    cr,
                    st,
                    eframe::egui::StrokeKind::Inside,
                );
            }
        }
        Icon::History => {
            // Rewind Arrow (#1 from catalog): open counter-clockwise arc + rounded L-chevron, no clock hands.
            // Exact geometry on a 24x24 viewBox: circle center (12, 12) r=9 from -135 deg sweeping +295 deg clockwise,
            // plus arrowhead (3, 3) -> (3, 9) -> (9, 9) with round caps and rounded corner join.
            let sw = (size * (1.85 / 24.0)).max(1.35);
            let st = Stroke::new(sw, color);
            let cap_r = sw * 0.5;
            let start_deg = -135.0_f32;
            let sweep_deg = 295.0_f32;
            let steps = 40;
            let arc_pts: Vec<Pos2> = (0..=steps)
                .map(|i| {
                    let ang = (start_deg + sweep_deg * (i as f32 / steps as f32)).to_radians();
                    tx(12.0 + 9.0 * ang.cos(), 12.0 + 9.0 * ang.sin())
                })
                .collect();
            painter.circle_filled(arc_pts[0], cap_r, color);
            painter.circle_filled(*arc_pts.last().unwrap(), cap_r, color);
            painter.add(PathShape::line(arc_pts, st));

            let arrow_pts = vec![tx(3.0, 3.0), tx(3.0, 9.0), tx(9.0, 9.0)];
            for pt in &arrow_pts {
                painter.circle_filled(*pt, cap_r, color);
            }
            painter.add(PathShape::line(arrow_pts, st));
        }
        Icon::Dictionary => {
            // Exact Material Symbols `file_present` proportions (20x20 mapped x1.2 onto 24x24):
            // Page centerline x=5..19, y=3..21, fold (15,3)->(19,7) with rounded inner corner;
            // Full-height centered paperclip x=9..15, y=8..18.
            draw_path("M15 3H6a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V7Z");
            draw_path("M15 3v4a1 1 0 0 0 1 1h3");
            let clip_stroke = Stroke::new((stroke_w * 0.82).max(1.15), color);
            render_svg_path(
                painter,
                "M15 12v3a3 3 0 0 1-6 0V9.5a1.5 1.5 0 0 1 3 0V14",
                origin,
                scale,
                clip_stroke,
            );
        }
        Icon::Models => {
            draw_path("M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z");
            draw_path("m3.3 7 8.7 5 8.7-5");
            draw_path("M12 22V12");
        }
        Icon::Style => {
            // Crisp filled geometric `TT` glyph (big T + small T, 20x20 grid)
            let s20 = size / 20.0;
            let r20 = |x1: f32, y1: f32, x2: f32, y2: f32| {
                Rect::from_min_max(
                    Pos2::new(origin.x + x1 * s20, origin.y + y1 * s20),
                    Pos2::new(origin.x + x2 * s20, origin.y + y2 * s20),
                )
            };
            painter.rect_filled(r20(2.0, 4.0, 12.0, 6.0), eframe::egui::CornerRadius::ZERO, color);
            painter.rect_filled(r20(6.0, 6.0, 8.0, 16.0), eframe::egui::CornerRadius::ZERO, color);
            painter.rect_filled(r20(11.0, 8.0, 18.0, 10.0), eframe::egui::CornerRadius::ZERO, color);
            painter.rect_filled(r20(13.5, 10.0, 15.5, 16.0), eframe::egui::CornerRadius::ZERO, color);
        }
        Icon::Settings => {
            draw_path("M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915Z");
            draw_circle(12.0, 12.0, 3.0);
        }
        Icon::AudioLines => {
            draw_path("M2 10v3");
            draw_path("M6 6v11");
            draw_path("M10 3v18");
            draw_path("M14 8v7");
            draw_path("M18 5v13");
            draw_path("M22 10v3");
        }
        Icon::PanelLeft => {
            painter.rect_stroke(
                Rect::from_min_max(tx(3.0, 3.0), tx(21.0, 21.0)),
                eframe::egui::CornerRadius::same((2.0 * scale).round().max(1.0) as u8),
                stroke,
                eframe::egui::StrokeKind::Middle,
            );
            draw_path("M9 3v18");
        }
        Icon::Sun => {
            draw_circle(12.0, 12.0, 4.0);
            draw_path("M12 2v2");
            draw_path("M12 20v2");
            draw_path("m4.93 4.93 1.41 1.41");
            draw_path("m17.66 17.66 1.41 1.41");
            draw_path("M2 12h2");
            draw_path("M20 12h2");
            draw_path("m6.34 17.66-1.41 1.41");
            draw_path("m19.07 4.93-1.41 1.41");
        }
        Icon::Moon => {
            draw_path("M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401");
        }
        Icon::Copy => {
            painter.rect_stroke(
                Rect::from_min_max(tx(8.0, 8.0), tx(22.0, 22.0)),
                eframe::egui::CornerRadius::same((2.0 * scale).round().max(1.0) as u8),
                stroke,
                eframe::egui::StrokeKind::Middle,
            );
            draw_path("M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2");
        }
        Icon::Trash => {
            draw_path("M10 11v6");
            draw_path("M14 11v6");
            draw_path("M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6");
            draw_path("M3 6h18");
            draw_path("M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2");
        }
        Icon::Play => {
            draw_path("M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z");
        }
        Icon::RotateCw => {
            draw_path("M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8");
            draw_path("M21 3v5h-5");
        }
        Icon::Star => {
            draw_path("M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.12 2.12 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.12 2.12 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.12 2.12 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.12 2.12 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.12 2.12 0 0 0 1.597-1.16z");
        }
        Icon::StarFilled => {
            let mut mesh = eframe::egui::Mesh::default();
            let c = tx(12.0, 12.2);
            mesh.colored_vertex(c, color);
            let outer = 9.2 * scale;
            let inner = 4.2 * scale;
            for i in 0..10 {
                let angle = -PI / 2.0 + (i as f32) * (PI / 5.0);
                let r = if i % 2 == 0 { outer } else { inner };
                mesh.colored_vertex(Pos2::new(c.x + r * angle.cos(), c.y + r * angle.sin()), color);
            }
            for i in 0..10u32 {
                let next = ((i + 1) % 10) + 1;
                mesh.add_triangle(0, i + 1, next);
            }
            painter.add(mesh);
        }
        Icon::Stop => {
            painter.rect_filled(
                Rect::from_center_size(center, eframe::egui::vec2(size * 0.48, size * 0.48)),
                eframe::egui::CornerRadius::same(2),
                color,
            );
        }
        Icon::Search => {
            draw_circle(11.0, 11.0, 8.0);
            draw_path("m21 21-4.34-4.34");
        }
        Icon::Plus => {
            draw_path("M5 12h14");
            draw_path("M12 5v14");
        }
        Icon::Pencil => {
            draw_path("M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z");
            draw_path("m15 5 4 4");
        }
        Icon::Close => {
            draw_path("M18 6 6 18");
            draw_path("m6 6 12 12");
        }
        Icon::RefreshCw => {
            draw_path("M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8");
            draw_path("M21 3v5h-5");
            draw_path("M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16");
            draw_path("M8 16H3v5");
        }
        Icon::Upload => {
            draw_path("M12 3v12");
            draw_path("m17 8-5-5-5 5");
            draw_path("M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4");
        }
        Icon::Check => {
            draw_path("M20 6 9 17l-5-5");
        }
        Icon::Mic => {
            // Official Lucide `mic` (`24x24`): capsule + U-cradle + stand stem
            painter.rect_stroke(
                Rect::from_min_max(tx(9.0, 2.0), tx(15.0, 15.0)),
                eframe::egui::CornerRadius::same((3.0 * scale).round().max(2.0) as u8),
                stroke,
                eframe::egui::StrokeKind::Middle,
            );
            draw_path("M19 10v2a7 7 0 0 1-14 0v-2");
            draw_path("M12 19v3");
        }
    }
}

#[derive(Clone, Copy)]
enum Token {
    Cmd(char),
    Num(f32),
}

fn tokenize(d: &str) -> Vec<Token> {
    let bytes = d.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() || ch == ',' {
            i += 1;
        } else if ch.is_ascii_alphabetic() {
            out.push(Token::Cmd(ch));
            i += 1;
        } else {
            let start = i;
            if bytes[i] == b'-' || bytes[i] == b'+' {
                i += 1;
            }
            let mut seen_dot = false;
            while i < bytes.len() {
                let b = bytes[i];
                if b.is_ascii_digit() {
                    i += 1;
                } else if b == b'.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            if i == start {
                i += 1;
                continue;
            }
            if let Ok(v) = d[start..i].parse::<f32>() {
                out.push(Token::Num(v));
            }
        }
    }
    out
}

fn render_svg_path(painter: &Painter, d: &str, origin: Pos2, scale: f32, stroke: Stroke) {
    let toks = tokenize(d);
    let mut idx = 0;
    let mut cmd = '\0';
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    let mut sx = 0.0f32;
    let mut sy = 0.0f32;
    let mut pts: Vec<Pos2> = Vec::new();
    let map = |x: f32, y: f32| Pos2::new(origin.x + x * scale, origin.y + y * scale);

    let next_num = |i: &mut usize| -> Option<f32> {
        if let Some(Token::Num(v)) = toks.get(*i).copied() {
            *i += 1;
            Some(v)
        } else {
            None
        }
    };

    let flush = |pts: &mut Vec<Pos2>, closed: bool| {
        if pts.len() >= 2 {
            let cap_r = stroke.width * 0.5;
            if !closed {
                painter.circle_filled(pts[0], cap_r, stroke.color);
                painter.circle_filled(*pts.last().unwrap(), cap_r, stroke.color);
            }
            let taken = std::mem::take(pts);
            let shape = if closed {
                PathShape::closed_line(taken, stroke)
            } else {
                PathShape::line(taken, stroke)
            };
            painter.add(shape);
        } else {
            pts.clear();
        }
    };

    while idx < toks.len() {
        if let Token::Cmd(c) = toks[idx] {
            cmd = c;
            idx += 1;
        }
        match cmd {
            'M' | 'm' => {
                flush(&mut pts, false);
                let (Some(x), Some(y)) = (next_num(&mut idx), next_num(&mut idx)) else { break };
                if cmd == 'm' { cx += x; cy += y; cmd = 'l'; } else { cx = x; cy = y; cmd = 'L'; }
                sx = cx;
                sy = cy;
                pts.push(map(cx, cy));
            }
            'L' | 'l' => {
                let (Some(x), Some(y)) = (next_num(&mut idx), next_num(&mut idx)) else { break };
                if cmd == 'l' { cx += x; cy += y; } else { cx = x; cy = y; }
                pts.push(map(cx, cy));
            }
            'H' | 'h' => {
                let Some(x) = next_num(&mut idx) else { break };
                if cmd == 'h' { cx += x; } else { cx = x; }
                pts.push(map(cx, cy));
            }
            'V' | 'v' => {
                let Some(y) = next_num(&mut idx) else { break };
                if cmd == 'v' { cy += y; } else { cy = y; }
                pts.push(map(cx, cy));
            }
            'C' | 'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_num(&mut idx), next_num(&mut idx),
                    next_num(&mut idx), next_num(&mut idx),
                    next_num(&mut idx), next_num(&mut idx),
                ) else { break };
                let (ax1, ay1, ax2, ay2, ax, ay) = if cmd == 'c' {
                    (cx + x1, cy + y1, cx + x2, cy + y2, cx + x, cy + y)
                } else {
                    (x1, y1, x2, y2, x, y)
                };
                let steps = 10;
                for s in 1..=steps {
                    let t = s as f32 / steps as f32;
                    let mt = 1.0 - t;
                    let px = mt * mt * mt * cx + 3.0 * mt * mt * t * ax1 + 3.0 * mt * t * t * ax2 + t * t * t * ax;
                    let py = mt * mt * mt * cy + 3.0 * mt * mt * t * ay1 + 3.0 * mt * t * t * ay2 + t * t * t * ay;
                    pts.push(map(px, py));
                }
                cx = ax;
                cy = ay;
            }
            'Q' | 'q' => {
                let (Some(x1), Some(y1), Some(x), Some(y)) = (
                    next_num(&mut idx), next_num(&mut idx),
                    next_num(&mut idx), next_num(&mut idx),
                ) else { break };
                let (ax1, ay1, ax, ay) = if cmd == 'q' {
                    (cx + x1, cy + y1, cx + x, cy + y)
                } else {
                    (x1, y1, x, y)
                };
                let steps = 8;
                for s in 1..=steps {
                    let t = s as f32 / steps as f32;
                    let mt = 1.0 - t;
                    let px = mt * mt * cx + 2.0 * mt * t * ax1 + t * t * ax;
                    let py = mt * mt * cy + 2.0 * mt * t * ay1 + t * t * ay;
                    pts.push(map(px, py));
                }
                cx = ax;
                cy = ay;
            }
            'A' | 'a' => {
                let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep), Some(x), Some(y)) = (
                    next_num(&mut idx), next_num(&mut idx), next_num(&mut idx),
                    next_num(&mut idx), next_num(&mut idx),
                    next_num(&mut idx), next_num(&mut idx),
                ) else { break };
                let (ex, ey) = if cmd == 'a' { (cx + x, cy + y) } else { (x, y) };
                sample_arc(cx, cy, rx, ry, rot, large != 0.0, sweep != 0.0, ex, ey, &mut pts, map);
                cx = ex;
                cy = ey;
            }
            'Z' | 'z' => {
                flush(&mut pts, true);
                cx = sx;
                cy = sy;
            }
            _ => break,
        }
    }
    flush(&mut pts, false);
}

/// Exact W3C SVG elliptical arc conversion (F.6.5) sampled smoothly.
#[allow(clippy::too_many_arguments)]
fn sample_arc(
    x1: f32, y1: f32,
    mut rx: f32, mut ry: f32,
    phi_deg: f32,
    large_arc: bool,
    sweep: bool,
    x2: f32, y2: f32,
    pts: &mut Vec<Pos2>,
    map: impl Fn(f32, f32) -> Pos2,
) {
    if (x1 - x2).abs() < 1e-4 && (y1 - y2).abs() < 1e-4 {
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-4 || ry < 1e-4 {
        pts.push(map(x2, y2));
        return;
    }
    let phi = phi_deg * PI / 180.0;
    let cos_p = phi.cos();
    let sin_p = phi.sin();
    let dx = (x1 - x2) * 0.5;
    let dy = (y1 - y2) * 0.5;
    let x1p = cos_p * dx + sin_p * dy;
    let y1p = -sin_p * dx + cos_p * dy;

    let mut rx2 = rx * rx;
    let mut ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let lambda = x1p2 / rx2 + y1p2 / ry2;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx2 = rx * rx;
        ry2 = ry * ry;
    }

    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(1e-8);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);
    let cx = cos_p * cxp - sin_p * cyp + (x1 + x2) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (y1 + y2) * 0.5;

    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let cross = ux * vy - uy * vx;
        let dot = ux * vx + uy * vy;
        cross.atan2(dot)
    };
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let theta1 = angle(1.0, 0.0, ux, uy);
    let mut dtheta = angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let steps = ((dtheta.abs() / (PI / 10.0)).ceil() as usize).clamp(4, 28);
    for s in 1..=steps {
        let th = theta1 + dtheta * (s as f32 / steps as f32);
        let px = cos_p * rx * th.cos() - sin_p * ry * th.sin() + cx;
        let py = sin_p * rx * th.cos() + cos_p * ry * th.sin() + cy;
        pts.push(map(px, py));
    }
}
