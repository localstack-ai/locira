use crate::collision::SpatialReport;
use crate::geometry::SpatialAssembly;
use anyhow::Result;
use image::{ImageFormat, Rgba, RgbaImage};
use locira_v3_physics::PhysicsCheckReport;
use std::collections::BTreeSet;
use std::io::Cursor;

fn parse_hex(hex: &str) -> Rgba<u8> {
    let h = hex.trim_start_matches('#');
    if h.len() == 6 {
        let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(148);
        let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(163);
        let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(184);
        Rgba([r, g, b, 255])
    } else {
        Rgba([148, 163, 184, 255])
    }
}

fn shade(c: Rgba<u8>, factor: f32) -> Rgba<u8> {
    Rgba([
        (c[0] as f32 * factor).clamp(0.0, 255.0) as u8,
        (c[1] as f32 * factor).clamp(0.0, 255.0) as u8,
        (c[2] as f32 * factor).clamp(0.0, 255.0) as u8,
        c[3],
    ])
}

fn blend_px(img: &mut RgbaImage, x: i32, y: i32, color: Rgba<u8>) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    let alpha = color[3] as f32 / 255.0;
    let inv = 1.0 - alpha;
    p[0] = (color[0] as f32 * alpha + p[0] as f32 * inv) as u8;
    p[1] = (color[1] as f32 * alpha + p[1] as f32 * inv) as u8;
    p[2] = (color[2] as f32 * alpha + p[2] as f32 * inv) as u8;
    p[3] = 255;
}

fn fill_rect(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba<u8>) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let lx = x0.min(x1).max(0);
    let rx = x0.max(x1).min(w - 1);
    let ty = y0.min(y1).max(0);
    let by = y0.max(y1).min(h - 1);
    for y in ty..=by {
        for x in lx..=rx {
            blend_px(img, x, y, color);
        }
    }
}

fn fill_rect_vgrad(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, base: Rgba<u8>) {
    let lx = x0.min(x1).max(0);
    let rx = x0.max(x1).min(img.width() as i32 - 1);
    let ty = y0.min(y1).max(0);
    let by = y0.max(y1).min(img.height() as i32 - 1);
    let span = (by - ty).max(1) as f32;
    for y in ty..=by {
        let u = (y - ty) as f32 / span;
        // Cylindrical highlight profile peaking around u=0.28
        let f = 0.72 + 0.45 * (1.0 - ((u - 0.28).abs() * 2.0).clamp(0.0, 1.0));
        let col = shade(base, f);
        for x in lx..=rx {
            blend_px(img, x, y, col);
        }
    }
}

fn fill_hatch(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba<u8>, step: i32) {
    let lx = x0.min(x1).max(0);
    let rx = x0.max(x1).min(img.width() as i32 - 1);
    let ty = y0.min(y1).max(0);
    let by = y0.max(y1).min(img.height() as i32 - 1);
    let s = step.max(3);
    for y in ty..=by {
        for x in lx..=rx {
            if (x + y).rem_euclid(s) == 0 {
                blend_px(img, x, y, color);
            }
        }
    }
}

fn draw_circle(img: &mut RgbaImage, cx: i32, cy: i32, r: i32, fill: Rgba<u8>, rim: Rgba<u8>) {
    let rr = r * r;
    let rim_in = (r - 1).max(0) * (r - 1).max(0);
    for dy in -r..=r {
        for dx in -r..=r {
            let d2 = dx * dx + dy * dy;
            if d2 <= rr {
                let c = if d2 >= rim_in { rim } else { fill };
                blend_px(img, cx + dx, cy + dy, c);
            }
        }
    }
}

fn stroke_rect(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba<u8>, thick: i32) {
    fill_rect(img, x0, y0, x1, y0 + thick, color);
    fill_rect(img, x0, y1 - thick, x1, y1, color);
    fill_rect(img, x0, y0, x0 + thick, y1, color);
    fill_rect(img, x1 - thick, y0, x1, y1, color);
}

fn draw_line(img: &mut RgbaImage, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgba<u8>) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let mut cx = x0;
    let mut cy = y0;
    loop {
        blend_px(img, cx, cy, color);
        if cx == x1 && cy == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            cx += sx;
        }
        if e2 <= dx {
            err += dx;
            cy += sy;
        }
    }
}

/// Zero-dependency 5x7 ASCII bitmap pixel font for crisp CPU PNG labels, axes, and legends.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        '°' => [0x06, 0x09, 0x06, 0x00, 0x00, 0x00, 0x00],
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        '>' => [0x10, 0x08, 0x04, 0x02, 0x04, 0x08, 0x10],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        _ => [0x00; 7],
    }
}

fn draw_text(img: &mut RgbaImage, x: i32, y: i32, text: &str, color: Rgba<u8>, scale: i32) {
    let s = scale.max(1);
    let mut cx = x;
    for ch in text.chars() {
        let g = glyph_5x7(ch);
        for (row, bits) in g.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    fill_rect(
                        img,
                        cx + col * s,
                        y + row as i32 * s,
                        cx + (col + 1) * s - 1,
                        y + (row as i32 + 1) * s - 1,
                        color,
                    );
                }
            }
        }
        cx += 6 * s;
    }
}

fn collect_violation_parts(
    physics: Option<&PhysicsCheckReport>,
    spatial: Option<&SpatialReport>,
) -> BTreeSet<String> {
    let mut bad = BTreeSet::new();
    if let Some(p) = physics {
        for v in &p.violations {
            if matches!(
                v.severity,
                locira_v3_physics::ViolationSeverity::Fatal
                    | locira_v3_physics::ViolationSeverity::Warning
            ) {
                for pid in &v.parts {
                    bad.insert(pid.clone());
                }
            }
        }
    }
    if let Some(s) = spatial {
        for v in &s.violations {
            if matches!(
                v.severity,
                locira_v3_physics::ViolationSeverity::Fatal
                    | locira_v3_physics::ViolationSeverity::Warning
            ) {
                for pid in &v.parts {
                    bad.insert(pid.clone());
                }
            }
        }
    }
    bad
}

fn encode_png(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)?;
    Ok(buf.into_inner())
}

fn draw_legend_strip(img: &mut RgbaImage, items: &[(&str, Rgba<u8>)], y: i32) {
    let mut lx = 16i32;
    let w = img.width() as i32;
    for &(label, col) in items {
        let item_w = 14 + (label.len() as i32) * 6 + 14;
        if lx + item_w > w - 10 {
            break;
        }
        fill_rect(img, lx, y + 1, lx + 9, y + 9, col);
        stroke_rect(img, lx, y + 1, lx + 9, y + 9, Rgba([226, 232, 240, 140]), 0);
        draw_text(img, lx + 13, y + 2, label, Rgba([203, 213, 225, 255]), 1);
        lx += item_w;
    }
}

/// Pure-Rust zero-VRAM CPU engineering longitudinal cutaway PNG renderer
/// with metallic shading, 45° section hatching, gear teeth, ball bearings, labels & legend.
pub fn render_cutaway_png(
    assembly: &SpatialAssembly,
    physics: Option<&PhysicsCheckReport>,
    spatial: Option<&SpatialReport>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    let mut img = RgbaImage::from_pixel(width, height, Rgba([13, 20, 36, 255]));
    let bad_parts = collect_violation_parts(physics, spatial);

    // Subtle CAD blueprint grid
    let grid_col = Rgba([26, 36, 54, 255]);
    for gx in (0..width as i32).step_by(40) {
        draw_line(&mut img, gx, 0, gx, height as i32 - 1, grid_col);
    }
    for gy in (0..height as i32).step_by(40) {
        draw_line(&mut img, 0, gy, width as i32 - 1, gy, grid_col);
    }

    // Header title
    draw_text(&mut img, 16, 12, &assembly.model_name.to_uppercase(), Rgba([226, 232, 240, 255]), 1);
    if let Some(ph) = physics {
        let ratio_s = ph
            .kinematics
            .overall_ratio
            .map(|r| format!("RATIO {:+.2}:1", r))
            .unwrap_or_else(|| "RATIO NONE".into());
        let status_col = if ph.valid && spatial.map(|s| s.valid).unwrap_or(true) {
            Rgba([52, 211, 153, 255])
        } else {
            Rgba([244, 63, 94, 255])
        };
        let status_txt = if ph.valid && spatial.map(|s| s.valid).unwrap_or(true) { "PASS" } else { "FAULT" };
        draw_text(&mut img, width as i32 - 170, 12, &format!("{status_txt} | {ratio_s}"), status_col, 1);
    }

    // Auto-fit world bounds leaving room for header & bottom legend
    let pad_x = 34.0;
    let pad_top = 34.0;
    let pad_bot = 36.0;
    let bx = (assembly.bounds.max.x - assembly.bounds.min.x).max(80.0);
    let by = (assembly.bounds.max.y - assembly.bounds.min.y).max(80.0);
    let scale_x = (width as f64 - pad_x * 2.0) / bx;
    let scale_y = (height as f64 - pad_top - pad_bot) / by;
    let scale = scale_x.min(scale_y) * 0.90;
    let mid_x = (assembly.bounds.min.x + assembly.bounds.max.x) * 0.5;
    let mid_y = (assembly.bounds.min.y + assembly.bounds.max.y) * 0.5;
    let cy_off = (pad_top - pad_bot) * 0.5;

    let to_px = |wx: f64, wy: f64| -> (i32, i32) {
        let sx = (width as f64 * 0.5 + (wx - mid_x) * scale) as i32;
        let sy = (height as f64 * 0.5 + cy_off - (wy - mid_y) * scale) as i32;
        (sx, sy)
    };

    // Dashed centerline (y = 0)
    let (_, cy0) = to_px(0.0, 0.0);
    let axis_col = Rgba([100, 116, 139, 190]);
    for x in (18..(width as i32 - 18)).step_by(14) {
        draw_line(&mut img, x, cy0, (x + 8).min(width as i32 - 18), cy0, axis_col);
    }

    // Draw housings first, then internals
    let mut ordered: Vec<_> = assembly.parts.iter().collect();
    ordered.sort_by_key(|p| if p.is_housing { 0 } else { 1 });

    for p in ordered {
        let base_col = parse_hex(&p.color_hex);
        let fill_col = Rgba([base_col[0], base_col[1], base_col[2], if p.is_housing { 135 } else { 235 }]);
        let is_bad = bad_parts.contains(&p.part_id);
        let x0 = p.center.x - p.length_mm * 0.5;
        let x1 = p.center.x + p.length_mm * 0.5;

        if p.inner_radius_mm > 0.1 {
            let (px0, py0) = to_px(x0, p.center.y + p.outer_radius_mm);
            let (px1, py1) = to_px(x1, p.center.y + p.inner_radius_mm);
            fill_rect_vgrad(&mut img, px0, py0, px1, py1, fill_col);
            let (bx0, by0) = to_px(x0, p.center.y - p.inner_radius_mm);
            let (bx1, by1) = to_px(x1, p.center.y - p.outer_radius_mm);
            fill_rect_vgrad(&mut img, bx0, by0, bx1, by1, fill_col);

            // 45° section hatching on housing & ring walls
            if p.is_housing || p.archetype_id == "internal_ring_gear" {
                let hcol = Rgba([226, 232, 240, 48]);
                fill_hatch(&mut img, px0, py0, px1, py1, hcol, 7);
                fill_hatch(&mut img, bx0, by0, bx1, by1, hcol, 7);
            }

            // Rolling bearing chrome ball circles inside raceway
            if p.archetype_id == "rolling_bearing" {
                let br = (((py1 - py0).abs().min((px1 - px0).abs())) / 2 - 2).clamp(3, 8);
                let mx = (px0 + px1) / 2;
                draw_circle(&mut img, mx, (py0 + py1) / 2, br, Rgba([226, 232, 240, 255]), Rgba([71, 85, 105, 255]));
                draw_circle(&mut img, mx, (by0 + by1) / 2, br, Rgba([226, 232, 240, 255]), Rgba([71, 85, 105, 255]));
            }

            // Gear tooth notches on spur/internal gears
            if p.archetype_id == "spur_gear" || p.archetype_id == "internal_ring_gear" {
                let tcol = Rgba([15, 23, 42, 160]);
                for k in 1..6 {
                    let tx = px0 + ((px1 - px0) * k) / 6;
                    draw_line(&mut img, tx, py0, tx, py0 + 4, tcol);
                    draw_line(&mut img, tx, by1, tx, by1 - 4, tcol);
                }
            }

            // Alternating plate stripes for clutch packs
            if p.archetype_id == "wet_clutch_pack" {
                let plates = 7;
                for k in 1..plates {
                    let tx = x0 + (x1 - x0) * (k as f64 / plates as f64);
                    let (lx, ly0) = to_px(tx, p.center.y + p.outer_radius_mm);
                    let (_, ly1) = to_px(tx, p.center.y + p.inner_radius_mm);
                    let stripe = if k % 2 == 0 { Rgba([248, 250, 252, 230]) } else { Rgba([30, 41, 59, 240]) };
                    draw_line(&mut img, lx, ly0, lx, ly1, stripe);
                    let (_, bly0) = to_px(tx, p.center.y - p.inner_radius_mm);
                    let (_, bly1) = to_px(tx, p.center.y - p.outer_radius_mm);
                    draw_line(&mut img, lx, bly0, lx, bly1, stripe);
                }
            }

            if is_bad {
                let red = Rgba([244, 63, 94, 255]);
                stroke_rect(&mut img, px0, py0, px1, py1, red, 2);
                stroke_rect(&mut img, bx0, by0, bx1, by1, red, 2);
            } else {
                let rim = Rgba([226, 232, 240, 155]);
                stroke_rect(&mut img, px0, py0, px1, py1, rim, 0);
                stroke_rect(&mut img, bx0, by0, bx1, by1, rim, 0);
            }
        } else {
            let (px0, py0) = to_px(x0, p.center.y + p.outer_radius_mm);
            let (px1, py1) = to_px(x1, p.center.y - p.outer_radius_mm);
            fill_rect_vgrad(&mut img, px0, py0, px1, py1, fill_col);
            if is_bad {
                stroke_rect(&mut img, px0, py0, px1, py1, Rgba([244, 63, 94, 255]), 2);
            } else {
                stroke_rect(&mut img, px0, py0, px1, py1, Rgba([226, 232, 240, 175]), 0);
            }
        }

        // Spin direction arrow from kinematics (centered cleanly inside solid or hollow wall)
        if let Some(w) = physics.and_then(|ph| ph.kinematics.part_omega.get(&p.part_id)) {
            if w.abs() > 1e-2 {
                let arrow_y = if p.inner_radius_mm > 1.0 {
                    p.center.y + (p.inner_radius_mm + p.outer_radius_mm) * 0.5
                } else {
                    p.center.y
                };
                let (cx, cy) = to_px(p.center.x, arrow_y);
                let col = if *w > 0.0 { Rgba([52, 211, 153, 255]) } else { Rgba([251, 191, 36, 255]) };
                let dir = if *w > 0.0 { 1 } else { -1 };
                draw_line(&mut img, cx - 7 * dir, cy, cx + 7 * dir, cy, col);
                draw_line(&mut img, cx + 7 * dir, cy, cx + 3 * dir, cy - 4, col);
                draw_line(&mut img, cx + 7 * dir, cy, cx + 3 * dir, cy + 4, col);
            }
        }
    }

    // Bottom legend strip
    fill_rect(&mut img, 0, height as i32 - 26, width as i32 - 1, height as i32 - 1, Rgba([10, 16, 30, 235]));
    draw_line(&mut img, 0, height as i32 - 26, width as i32 - 1, height as i32 - 26, Rgba([51, 65, 85, 255]));
    draw_legend_strip(
        &mut img,
        &[
            ("CASE", Rgba([71, 85, 105, 255])),
            ("SHAFT", Rgba([203, 213, 225, 255])),
            ("GEAR", Rgba([96, 165, 250, 255])),
            ("CLUTCH", Rgba([249, 115, 22, 255])),
            ("BRAKE", Rgba([251, 113, 133, 255])),
            ("BEARING", Rgba([59, 130, 246, 255])),
            ("SEAL", Rgba([16, 185, 129, 255])),
            ("FAULT", Rgba([244, 63, 94, 255])),
        ],
        height as i32 - 19,
    );

    encode_png(&img)
}

/// Pure-Rust zero-VRAM CPU depth-sorted 3D isometric engineering PNG renderer
/// sized to fill ~70% of the canvas with outer+inner rings, axis triad, and legend.
pub fn render_isometric_png(
    assembly: &SpatialAssembly,
    physics: Option<&PhysicsCheckReport>,
    spatial: Option<&SpatialReport>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    let mut img = RgbaImage::from_pixel(width, height, Rgba([13, 20, 36, 255]));
    let bad_parts = collect_violation_parts(physics, spatial);

    // Subtle grid
    let grid_col = Rgba([26, 36, 54, 255]);
    for gx in (0..width as i32).step_by(40) {
        draw_line(&mut img, gx, 0, gx, height as i32 - 1, grid_col);
    }
    for gy in (0..height as i32).step_by(40) {
        draw_line(&mut img, 0, gy, width as i32 - 1, gy, grid_col);
    }
    draw_text(&mut img, 16, 12, &format!("ISO: {}", assembly.model_name.to_uppercase()), Rgba([226, 232, 240, 255]), 1);

    let bx = (assembly.bounds.max.x - assembly.bounds.min.x).max(80.0);
    let by = (assembly.bounds.max.y - assembly.bounds.min.y).max(80.0);
    let max_span = bx.max(by) * 0.92;
    let scale = (width.min(height) as f64 * 0.84) / max_span;

    let project = |x: f64, y: f64, z: f64| -> (i32, i32) {
        let iso_x = (x * 0.82 - z * 0.58) * scale;
        let iso_y = (y * 0.90 + x * 0.24 + z * 0.34) * scale;
        (
            (width as f64 * 0.5 + iso_x) as i32,
            (height as f64 * 0.5 - iso_y) as i32,
        )
    };

    let mut ordered: Vec<_> = assembly.parts.iter().collect();
    ordered.sort_by(|a, b| {
        (a.center.x + a.center.z)
            .partial_cmp(&(b.center.x + b.center.z))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for p in ordered {
        let mut col = parse_hex(&p.color_hex);
        if bad_parts.contains(&p.part_id) {
            col = Rgba([244, 63, 94, 255]);
        } else if p.is_housing {
            col = Rgba([100, 116, 139, 150]);
        }

        let x0 = p.center.x - p.length_mm * 0.5;
        let x1 = p.center.x + p.length_mm * 0.5;
        let segs = if p.is_housing { 28 } else { 24 };

        // Draw outer + inner rings for hollow parts (with 270 deg cutaway on housing)
        let max_ang = if p.is_housing { std::f64::consts::TAU * 0.72 } else { std::f64::consts::TAU };
        let radii: Vec<f64> = if p.inner_radius_mm > 2.0 && !p.is_housing {
            vec![p.outer_radius_mm, p.inner_radius_mm]
        } else {
            vec![p.outer_radius_mm]
        };

        for &rad in &radii {
            for ring_x in [x0, x1] {
                let mut prev: Option<(i32, i32)> = None;
                for k in 0..=segs {
                    let th = (k as f64 / segs as f64) * max_ang;
                    let wy = p.center.y + rad * th.cos();
                    let wz = p.center.z + rad * th.sin();
                    let pt = project(ring_x, wy, wz);
                    if let Some(pv) = prev {
                        draw_line(&mut img, pv.0, pv.1, pt.0, pt.1, col);
                    }
                    prev = Some(pt);
                }
            }
        }
        // Axial longitudinal struts
        for k in (0..segs).step_by(3) {
            let th = (k as f64 / segs as f64) * max_ang;
            let wy = p.center.y + p.outer_radius_mm * th.cos();
            let wz = p.center.z + p.outer_radius_mm * th.sin();
            let p0 = project(x0, wy, wz);
            let p1 = project(x1, wy, wz);
            draw_line(&mut img, p0.0, p0.1, p1.0, p1.1, col);
        }
    }

    // X/Y/Z axis triad in bottom-left
    let ox = 42;
    let oy = height as i32 - 54;
    draw_line(&mut img, ox, oy, ox + 26, oy - 7, Rgba([244, 63, 94, 255]));
    draw_text(&mut img, ox + 29, oy - 11, "X", Rgba([244, 63, 94, 255]), 1);
    draw_line(&mut img, ox, oy, ox, oy - 28, Rgba([52, 211, 153, 255]));
    draw_text(&mut img, ox - 3, oy - 38, "Y", Rgba([52, 211, 153, 255]), 1);
    draw_line(&mut img, ox, oy, ox - 18, oy + 11, Rgba([56, 189, 248, 255]));
    draw_text(&mut img, ox - 27, oy + 10, "Z", Rgba([56, 189, 248, 255]), 1);

    fill_rect(&mut img, 0, height as i32 - 26, width as i32 - 1, height as i32 - 1, Rgba([10, 16, 30, 235]));
    draw_legend_strip(
        &mut img,
        &[
            ("CASE", Rgba([100, 116, 139, 255])),
            ("SHAFT", Rgba([203, 213, 225, 255])),
            ("GEAR", Rgba([96, 165, 250, 255])),
            ("CLUTCH", Rgba([249, 115, 22, 255])),
            ("BRAKE", Rgba([251, 113, 133, 255])),
            ("FAULT", Rgba([244, 63, 94, 255])),
        ],
        height as i32 - 19,
    );

    encode_png(&img)
}

fn thermal_color(temp_c: f64, is_clamped: bool) -> Rgba<u8> {
    if is_clamped {
        return Rgba([34, 211, 238, 255]); // Steam cyan band (100 C boiling clamp)
    }
    let t = ((temp_c - 10.0) / 240.0).clamp(0.0, 1.0);
    if t < 0.22 {
        let u = t / 0.22;
        Rgba([
            (136.0 + u * 80.0) as u8,
            (28.0 + u * 45.0) as u8,
            (58.0 + u * 20.0) as u8,
            255,
        ])
    } else if t < 0.45 {
        let u = (t - 0.22) / 0.23;
        Rgba([
            (216.0 - u * 40.0) as u8,
            (73.0 + u * 48.0) as u8,
            (78.0 - u * 28.0) as u8,
            255,
        ])
    } else if t < 0.72 {
        let u = (t - 0.45) / 0.27;
        Rgba([
            (176.0 + u * 64.0) as u8,
            (121.0 + u * 10.0) as u8,
            (50.0 - u * 24.0) as u8,
            255,
        ])
    } else {
        let u = (t - 0.72) / 0.28;
        Rgba([
            (240.0 + u * 15.0).min(255.0) as u8,
            (131.0 + u * 70.0).min(255.0) as u8,
            (26.0 + u * 30.0) as u8,
            255,
        ])
    }
}

/// Pure-Rust zero-VRAM renderer for ANY Universal BondGraph trace
/// with layer labels, temperatures, colorbar, labeled Y/X sparkline axes, and curve legend.
pub fn render_bond_graph_png(
    graph: &locira_v3_physics::BondGraph,
    trace: &locira_v3_physics::SimulationTrace,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    let mut img = RgbaImage::from_pixel(width, height, Rgba([13, 20, 36, 255]));
    let grid_col = Rgba([26, 36, 54, 255]);
    for gx in (0..width as i32).step_by(40) {
        draw_line(&mut img, gx, 0, gx, height as i32 - 1, grid_col);
    }
    for gy in (0..height as i32).step_by(40) {
        draw_line(&mut img, 0, gy, width as i32 - 1, gy, grid_col);
    }
    draw_text(&mut img, 16, 10, &graph.name.to_uppercase(), Rgba([226, 232, 240, 255]), 1);

    let colors = [
        Rgba([251, 146, 60, 255]),
        Rgba([244, 63, 94, 255]),
        Rgba([251, 191, 36, 255]),
        Rgba([56, 189, 248, 255]),
        Rgba([52, 211, 153, 255]),
        Rgba([167, 139, 250, 255]),
    ];

    if !graph.spatial_layers.is_empty() {
        let snap_idx = (trace.snapshots.len() * 9 / 20).min(trace.snapshots.len().saturating_sub(1));
        let snap = trace.snapshots.get(snap_idx);
        if let Some(s) = snap {
            let t_hdr = format!("T = {:.0} S / {:.0} S", s.t_s, trace.duration_s);
            draw_text(&mut img, width as i32 - (t_hdr.len() as i32 * 6 + 16), 10, &t_hdr, Rgba([148, 163, 184, 255]), 1);
        }

        let top_area_h = (height as f64 * 0.54) as i32;
        let total_thick: f64 = graph.spatial_layers.iter().map(|l| l.thickness_mm).sum::<f64>().max(1.0);
        let max_w: f64 = graph.spatial_layers.iter().map(|l| l.width_mm).fold(1.0_f64, f64::max);
        let mut cur_y = 28i32;
        let usable_h = (top_area_h - 42).max(80) as f64;

        for layer in &graph.spatial_layers {
            let lh = ((layer.thickness_mm / total_thick) * usable_h).max(20.0) as i32;
            let lw = ((layer.width_mm / max_w) * (width as f64 * 0.58)).max(80.0) as i32;
            let x0 = 96i32;
            let x1 = x0 + lw;
            let y1 = cur_y + lh;

            let temp = snap
                .and_then(|s| s.efforts.get(&layer.node_id).copied())
                .or_else(|| trace.peak_efforts.get(&layer.node_id).copied())
                .unwrap_or(22.0);
            let is_clamped = snap
                .map(|s| s.clamped_nodes.iter().any(|c| c == &layer.node_id))
                .unwrap_or(false);

            let col = thermal_color(temp, is_clamped);
            fill_rect_vgrad(&mut img, x0, cur_y, x1, y1, col);
            let has_fault = trace.exergy.violations.iter().any(|v| {
                matches!(
                    v.severity,
                    locira_v3_physics::ViolationSeverity::Fatal
                        | locira_v3_physics::ViolationSeverity::Warning
                ) && v.nodes.iter().any(|n| n == &layer.node_id)
            });
            let rim = if has_fault { Rgba([244, 63, 94, 255]) } else { Rgba([226, 232, 240, 175]) };
            stroke_rect(&mut img, x0, cur_y, x1, y1, rim, if has_fault { 2 } else { 0 });

            // Left layer label + right temperature readout
            let lbl = layer.label.to_uppercase();
            draw_text(&mut img, 12, cur_y + lh / 2 - 4, &lbl, Rgba([226, 232, 240, 255]), 1);
            let t_txt = if is_clamped {
                format!("{temp:.1} C CLAMP")
            } else {
                format!("{temp:.1} C")
            };
            draw_text(&mut img, x1 + 12, cur_y + lh / 2 - 4, &t_txt, if is_clamped { Rgba([34, 211, 238, 255]) } else { Rgba([248, 250, 252, 255]) }, 1);
            cur_y = y1 + 4;
        }

        // Right-side vertical temperature colorbar
        let cb_x0 = width as i32 - 86;
        let cb_x1 = cb_x0 + 16;
        let cb_y0 = 30i32;
        let cb_y1 = top_area_h - 14;
        for y in cb_y0..=cb_y1 {
            let frac = 1.0 - (y - cb_y0) as f64 / (cb_y1 - cb_y0).max(1) as f64;
            let tc = 10.0 + frac * 240.0;
            let c = thermal_color(tc, false);
            draw_line(&mut img, cb_x0, y, cb_x1, y, c);
        }
        stroke_rect(&mut img, cb_x0, cb_y0, cb_x1, cb_y1, Rgba([148, 163, 184, 200]), 0);
        draw_text(&mut img, cb_x1 + 6, cb_y0, "250 C", Rgba([203, 213, 225, 255]), 1);
        draw_text(&mut img, cb_x1 + 6, (cb_y0 + cb_y1) / 2 - 4, "130 C", Rgba([203, 213, 225, 255]), 1);
        draw_text(&mut img, cb_x1 + 6, cb_y1 - 7, "10 C", Rgba([203, 213, 225, 255]), 1);

        // Bottom time-series sparkline chart with labeled axes & thresholds
        let chart_y0 = top_area_h + 18;
        let chart_y1 = height as i32 - 38;
        let chart_x0 = 56i32;
        let chart_x1 = width as i32 - 30;
        fill_rect(&mut img, chart_x0, chart_y0, chart_x1, chart_y1, Rgba([10, 16, 30, 235]));
        stroke_rect(&mut img, chart_x0, chart_y0, chart_x1, chart_y1, Rgba([71, 85, 105, 255]), 0);

        let layer_ids: Vec<&str> = graph.spatial_layers.iter().map(|l| l.node_id.as_str()).collect();
        let mut y_min = f64::INFINITY;
        let mut y_max = f64::NEG_INFINITY;
        for s in &trace.snapshots {
            for &lid in &layer_ids {
                if let Some(&val) = s.efforts.get(lid) {
                    if val.is_finite() {
                        y_min = y_min.min(val);
                        y_max = y_max.max(val);
                    }
                }
            }
        }
        let mut ref_lines: Vec<(f64, Rgba<u8>, String)> = Vec::new();
        for node in &graph.nodes {
            match &node.kind {
                locira_v3_physics::ElementKind::ThresholdClamp { threshold_effort, .. } => {
                    let attached = graph.bonds.iter().any(|b| {
                        (b.from_node == node.id && layer_ids.contains(&b.to_node.as_str()))
                            || (b.to_node == node.id && layer_ids.contains(&b.from_node.as_str()))
                    });
                    if attached && threshold_effort.is_finite() {
                        ref_lines.push((*threshold_effort, Rgba([34, 211, 238, 150]), format!("{:.0}C CLAMP", threshold_effort)));
                        y_min = y_min.min(*threshold_effort);
                        y_max = y_max.max(*threshold_effort);
                    }
                }
                locira_v3_physics::ElementKind::ThresholdSensor { threshold_effort, severity_on_hit, label, .. } => {
                    let attached = graph.bonds.iter().any(|b| {
                        (b.from_node == node.id && layer_ids.contains(&b.to_node.as_str()))
                            || (b.to_node == node.id && layer_ids.contains(&b.from_node.as_str()))
                    });
                    if attached && threshold_effort.is_finite() {
                        let col = if matches!(severity_on_hit, locira_v3_physics::ViolationSeverity::Fatal) {
                            Rgba([244, 63, 94, 160])
                        } else {
                            Rgba([251, 191, 36, 150])
                        };
                        let short = label.split('_').next().unwrap_or("LIM");
                        ref_lines.push((*threshold_effort, col, format!("{:.0}C {}", threshold_effort, short)));
                        y_min = y_min.min(*threshold_effort);
                        y_max = y_max.max(*threshold_effort);
                    }
                }
                _ => {}
            }
        }
        if !y_min.is_finite() || !y_max.is_finite() {
            y_min = 0.0;
            y_max = 100.0;
        }
        let span = (y_max - y_min).max(20.0);
        let plot_min = y_min - span * 0.08;
        let plot_max = y_max + span * 0.10;
        let plot_span = (plot_max - plot_min).max(1.0);
        let map_y = |val: f64| -> i32 {
            let frac = ((val - plot_min) / plot_span).clamp(0.0, 1.0);
            chart_y1 - (frac * (chart_y1 - chart_y0) as f64) as i32
        };

        // Y-axis ticks
        draw_text(&mut img, 8, chart_y0, &format!("{plot_max:.0}"), Rgba([148, 163, 184, 255]), 1);
        draw_text(&mut img, 8, (chart_y0 + chart_y1) / 2 - 4, &format!("{:.0}", (plot_min + plot_max) * 0.5), Rgba([148, 163, 184, 255]), 1);
        draw_text(&mut img, 8, chart_y1 - 7, &format!("{plot_min:.0}"), Rgba([148, 163, 184, 255]), 1);
        // X-axis ticks
        draw_text(&mut img, chart_x0, chart_y1 + 4, "0S", Rgba([148, 163, 184, 255]), 1);
        draw_text(&mut img, (chart_x0 + chart_x1) / 2 - 12, chart_y1 + 4, &format!("{:.0}S", trace.duration_s * 0.5), Rgba([148, 163, 184, 255]), 1);
        draw_text(&mut img, chart_x1 - 28, chart_y1 + 4, &format!("{:.0}S", trace.duration_s), Rgba([148, 163, 184, 255]), 1);

        let ref_count = ref_lines.len().max(1);
        for (ri, (ref_v, col, lbl)) in ref_lines.into_iter().enumerate() {
            let ry = map_y(ref_v);
            for x in (chart_x0..chart_x1).step_by(12) {
                draw_line(&mut img, x, ry, (x + 6).min(chart_x1), ry, col);
            }
            let lbl_w = lbl.len() as i32 * 6;
            let usable_w = (chart_x1 - chart_x0 - lbl_w - 16).max(0);
            let lx = chart_x0 + 8 + ((usable_w * ri as i32) / ref_count as i32);
            let ly = (ry - 9).max(chart_y0 + 2);
            fill_rect(&mut img, lx - 2, ly - 1, lx + lbl_w + 1, ly + 8, Rgba([10, 16, 30, 220]));
            draw_text(&mut img, lx, ly, &lbl, col, 1);
        }

        if trace.snapshots.len() >= 2 {
            let n = trace.snapshots.len();
            for (li, &lid) in layer_ids.iter().enumerate() {
                let col = colors[li % colors.len()];
                let mut prev: Option<(i32, i32)> = None;
                for (i, s) in trace.snapshots.iter().enumerate() {
                    if let Some(&val) = s.efforts.get(lid) {
                        let px = chart_x0 + ((i as f64 / (n - 1) as f64) * (chart_x1 - chart_x0) as f64) as i32;
                        let py = map_y(val);
                        if let Some(p) = prev {
                            draw_line(&mut img, p.0, p.1, px, py, col);
                            draw_line(&mut img, p.0, (p.1 + 1).min(chart_y1), px, (py + 1).min(chart_y1), col);
                        }
                        prev = Some((px, py));
                    }
                }
            }
        }

        // Bottom legend strip for sparkline curves
        let mut legend_items: Vec<(&str, Rgba<u8>)> = Vec::new();
        for (li, l) in graph.spatial_layers.iter().enumerate() {
            legend_items.push((l.label.as_str(), colors[li % colors.len()]));
        }
        draw_legend_strip(&mut img, &legend_items, height as i32 - 16);
    } else {
        // Generic Bond-Graph topology circle layout with labels and red SCAP/Exergy fault outlines
        let n = graph.nodes.len().max(1);
        let cx = width as f64 * 0.5;
        let cy = height as f64 * 0.48;
        let rad = (width.min(height) as f64 * 0.34).max(60.0);
        let mut pos: std::collections::BTreeMap<&str, (i32, i32)> = std::collections::BTreeMap::new();
        for (i, node) in graph.nodes.iter().enumerate() {
            let ang = (i as f64 / n as f64) * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            pos.insert(
                node.id.as_str(),
                ((cx + rad * ang.cos()) as i32, (cy + rad * ang.sin()) as i32),
            );
        }
        let mut bad_nodes = BTreeSet::new();
        for v in &trace.scap.violations {
            if matches!(v.severity, locira_v3_physics::ViolationSeverity::Fatal | locira_v3_physics::ViolationSeverity::Warning) {
                for id in &v.nodes { bad_nodes.insert(id.clone()); }
            }
        }
        for v in &trace.exergy.violations {
            if matches!(v.severity, locira_v3_physics::ViolationSeverity::Fatal | locira_v3_physics::ViolationSeverity::Warning) {
                for id in &v.nodes { bad_nodes.insert(id.clone()); }
            }
        }
        for b in &graph.bonds {
            if let (Some(&p0), Some(&p1)) = (pos.get(b.from_node.as_str()), pos.get(b.to_node.as_str())) {
                let is_conflict = trace.scap.bond_causality.get(&b.id)
                    == Some(&locira_v3_physics::BondCausality::Conflict);
                let col = if is_conflict { Rgba([244, 63, 94, 255]) } else { Rgba([100, 116, 139, 255]) };
                draw_line(&mut img, p0.0, p0.1, p1.0, p1.1, col);
            }
        }
        for node in &graph.nodes {
            if let Some(&(px, py)) = pos.get(node.id.as_str()) {
                let bad = bad_nodes.contains(&node.id);
                let (fill, sym) = match node.kind {
                    locira_v3_physics::ElementKind::EffortSource { .. } => (Rgba([56, 189, 248, 255]), "SE"),
                    locira_v3_physics::ElementKind::FlowSource { .. } => (Rgba([14, 165, 233, 255]), "SF"),
                    locira_v3_physics::ElementKind::Compliance { .. } => (Rgba([251, 146, 60, 255]), "C"),
                    locira_v3_physics::ElementKind::Inertia { .. } => (Rgba([167, 139, 250, 255]), "I"),
                    locira_v3_physics::ElementKind::Resistor { .. } => (Rgba([251, 191, 36, 255]), "R"),
                    locira_v3_physics::ElementKind::Transformer { .. } => (Rgba([45, 212, 191, 255]), "TF"),
                    locira_v3_physics::ElementKind::Gyrator { .. } => (Rgba([244, 114, 182, 255]), "GY"),
                    locira_v3_physics::ElementKind::ThresholdClamp { .. } => (Rgba([34, 211, 238, 255]), "CL"),
                    locira_v3_physics::ElementKind::ThresholdSensor { .. } => (Rgba([250, 204, 21, 255]), "SN"),
                    locira_v3_physics::ElementKind::Ground { .. } => (Rgba([52, 211, 153, 255]), "G"),
                    locira_v3_physics::ElementKind::Junction0 => (Rgba([148, 163, 184, 255]), "0"),
                    locira_v3_physics::ElementKind::Junction1 => (Rgba([148, 163, 184, 255]), "1"),
                };
                fill_rect(&mut img, px - 18, py - 12, px + 18, py + 12, fill);
                let rim = if bad { Rgba([244, 63, 94, 255]) } else { Rgba([226, 232, 240, 220]) };
                stroke_rect(&mut img, px - 18, py - 12, px + 18, py + 12, rim, if bad { 2 } else { 0 });
                draw_text(&mut img, px - (sym.len() as i32 * 3), py - 3, sym, Rgba([15, 23, 42, 255]), 1);
                let id_w = node.id.len() as i32 * 6;
                let id_x = px - id_w / 2;
                fill_rect(&mut img, id_x - 3, py + 13, id_x + id_w + 2, py + 23, Rgba([10, 16, 30, 230]));
                draw_text(&mut img, id_x, py + 15, &node.id, Rgba([203, 213, 225, 255]), 1);
            }
        }
        draw_legend_strip(
            &mut img,
            &[
                ("SE/SF SRC", Rgba([56, 189, 248, 255])),
                ("C MASS", Rgba([251, 146, 60, 255])),
                ("I INERTIA", Rgba([167, 139, 250, 255])),
                ("R LOSS", Rgba([251, 191, 36, 255])),
                ("CL CLAMP", Rgba([34, 211, 238, 255])),
                ("G GND", Rgba([52, 211, 153, 255])),
                ("FAULT", Rgba([244, 63, 94, 255])),
            ],
            height as i32 - 18,
        );
    }

    encode_png(&img)
}
