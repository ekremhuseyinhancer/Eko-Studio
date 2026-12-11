//! Vektör şekillerin tiny-skia ile rasterleştirilmesi (kenar yumuşatmalı).

use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform as SkT};

use crate::adjust::blur_u8_alpha;
use crate::color::Rgba;
use crate::doc::{Rendered, Shadow, ShapeKind, ShapeProps};
use crate::raster::Raster;

fn paint(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.r, c.g, c.b, c.a);
    p.anti_alias = true;
    p
}

fn rounded_rect(pb: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let k = 0.552_284_8 * r;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
}

/// Premultiplied pixmap → düz RGBA8.
pub fn unpremultiply(data: &mut [u8]) {
    for px in data.as_chunks_mut::<4>().0.iter_mut() {
        let a = px[3] as u32;
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            for c in px.iter_mut().take(3) {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// İçeriğin altına gölge ekler. `rgba` düz RGBA8, w×h; gölge için yeterli
/// dolgu payı çağıran tarafından bırakılmış olmalıdır.
pub fn add_shadow(rgba: &mut [u8], w: usize, h: usize, s: &Shadow) {
    let mut alpha: Vec<u8> = rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
    blur_u8_alpha(&mut alpha, w, h, s.blur / 2.0);
    let dx = s.dx.round() as i64;
    let dy = s.dy.round() as i64;
    let sa = s.color.a as f32 / 255.0;
    let mut out = vec![0u8; rgba.len()];
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let o = ((y * w as i64 + x) * 4) as usize;
            let (sx, sy) = (x - dx, y - dy);
            let shadow_a = if sx >= 0 && sy >= 0 && sx < w as i64 && sy < h as i64 {
                alpha[(sy * w as i64 + sx) as usize] as f32 / 255.0 * sa
            } else {
                0.0
            };
            let fa = rgba[o + 3] as f32 / 255.0;
            let oa = fa + shadow_a * (1.0 - fa);
            if oa <= 0.0 {
                continue;
            }
            let sc = [s.color.r, s.color.g, s.color.b];
            for k in 0..3 {
                let v = (rgba[o + k] as f32 * fa + sc[k] as f32 * shadow_a * (1.0 - fa)) / oa;
                out[o + k] = v.round().clamp(0.0, 255.0) as u8;
            }
            out[o + 3] = (oa * 255.0).round() as u8;
        }
    }
    rgba.copy_from_slice(&out);
}

pub fn shadow_pad(s: &Option<Shadow>) -> f32 {
    match s {
        Some(s) => s.dx.abs().max(s.dy.abs()) + s.blur * 1.5 + 2.0,
        None => 0.0,
    }
}

pub fn rasterize(p: &ShapeProps) -> Rendered {
    let w = p.w.max(1.0);
    let h = p.h.max(1.0);
    let sw = p.stroke_width.max(0.0);
    let is_line = matches!(p.kind, ShapeKind::Line | ShapeKind::Arrow);
    let pad =
        (sw / 2.0 + 2.0 + if is_line { sw * 2.0 } else { 0.0 } + shadow_pad(&p.shadow)).ceil();
    let pw = (w + 2.0 * pad).ceil() as u32;
    let ph = (h + 2.0 * pad).ceil() as u32;
    let mut pm = Pixmap::new(pw.max(1), ph.max(1)).expect("pixmap");
    let t = SkT::from_translate(pad, pad);

    let mut pb = PathBuilder::new();
    match p.kind {
        ShapeKind::Rect => {
            if let Some(r) = Rect::from_xywh(0.0, 0.0, w, h) {
                pb.push_rect(r);
            }
        }
        ShapeKind::RoundedRect => rounded_rect(&mut pb, 0.0, 0.0, w, h, p.radius),
        ShapeKind::Circle | ShapeKind::Ellipse => {
            let (ew, eh) = if p.kind == ShapeKind::Circle {
                (w.min(h), w.min(h))
            } else {
                (w, h)
            };
            if let Some(r) = Rect::from_xywh((w - ew) / 2.0, (h - eh) / 2.0, ew, eh) {
                pb.push_oval(r);
            }
        }
        ShapeKind::Triangle => {
            pb.move_to(w / 2.0, 0.0);
            pb.line_to(w, h);
            pb.line_to(0.0, h);
            pb.close();
        }
        ShapeKind::Line | ShapeKind::Arrow => {
            let head = if p.kind == ShapeKind::Arrow {
                (sw * 4.0).max(10.0).min(w * 0.5)
            } else {
                0.0
            };
            pb.move_to(0.0, h / 2.0);
            pb.line_to(w - head * 0.8, h / 2.0);
        }
    }
    if let Some(path) = pb.finish() {
        if is_line {
            let color = p.stroke.or(p.fill).unwrap_or(Rgba::BLACK);
            let st = Stroke {
                width: sw.max(1.0),
                line_cap: tiny_skia::LineCap::Round,
                ..Default::default()
            };
            pm.stroke_path(&path, &paint(color), &st, t, None);
            if p.kind == ShapeKind::Arrow {
                let head = (sw * 4.0).max(10.0).min(w * 0.5);
                let half = (sw * 2.2).max(6.0);
                let mut hb = PathBuilder::new();
                hb.move_to(w, h / 2.0);
                hb.line_to(w - head, h / 2.0 - half);
                hb.line_to(w - head, h / 2.0 + half);
                hb.close();
                if let Some(hp) = hb.finish() {
                    pm.fill_path(&hp, &paint(color), FillRule::Winding, t, None);
                }
            }
        } else {
            if let Some(f) = p.fill {
                pm.fill_path(&path, &paint(f), FillRule::Winding, t, None);
            }
            if let (Some(s), true) = (p.stroke, sw > 0.0) {
                let st = Stroke {
                    width: sw,
                    ..Default::default()
                };
                pm.stroke_path(&path, &paint(s), &st, t, None);
            }
        }
    }
    let mut data = pm.take();
    unpremultiply(&mut data);
    if let Some(s) = &p.shadow {
        add_shadow(&mut data, pw as usize, ph as usize, s);
    }
    Rendered {
        raster: Raster::from_buffer(pw, ph, 4, &data),
        ox: -pad as f64,
        oy: -pad as f64,
        box_w: w as f64,
        box_h: h as f64,
        warning: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_filled_center() {
        let p = ShapeProps {
            kind: ShapeKind::Ellipse,
            w: 100.0,
            h: 50.0,
            ..Default::default()
        };
        let r = rasterize(&p);
        let cx = (50.0 - r.ox) as u32;
        let cy = (25.0 - r.oy) as u32;
        assert_eq!(r.raster.get4(cx, cy)[3], 255);
        assert_eq!(r.raster.get4(0, 0)[3], 0);
    }

    #[test]
    fn shadow_adds_alpha_outside() {
        let p = ShapeProps {
            kind: ShapeKind::Rect,
            w: 20.0,
            h: 20.0,
            shadow: Some(Shadow {
                color: Rgba::BLACK,
                dx: 6.0,
                dy: 6.0,
                blur: 0.0,
            }),
            ..Default::default()
        };
        let r = rasterize(&p);
        let x = (24.0 - r.ox) as u32;
        let y = (24.0 - r.oy) as u32;
        assert!(r.raster.get4(x, y)[3] > 200);
    }
}
