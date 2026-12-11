//! Piksel tabanlı seçim (belge boyutunda 8 bit kapsama). Belge verisinden
//! ayrı tutulur; seçim değişiklikleri belgeyi "değişti" olarak işaretlemez.

use serde::{Deserialize, Serialize};

use crate::adjust::blur_u8_alpha;
use crate::geom::RectI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SelMode {
    #[default]
    Replace,
    Add,
    Subtract,
    Intersect,
}

#[derive(Debug, Clone)]
pub struct Selection {
    pub w: u32,
    pub h: u32,
    pub mask: Vec<u8>,
}

impl Selection {
    pub fn new(w: u32, h: u32, mask: Vec<u8>) -> Selection {
        assert_eq!(mask.len(), w as usize * h as usize);
        Selection { w, h, mask }
    }

    #[inline]
    pub fn at(&self, x: i64, y: i64) -> u8 {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            0
        } else {
            self.mask[y as usize * self.w as usize + x as usize]
        }
    }

    /// Belge koordinatında (kesirli) en yakın örnek.
    #[inline]
    pub fn at_f(&self, x: f64, y: f64) -> u8 {
        self.at(x.floor() as i64, y.floor() as i64)
    }

    pub fn is_empty(&self) -> bool {
        self.mask.iter().all(|&v| v == 0)
    }

    pub fn bounds(&self) -> Option<RectI> {
        let (w, h) = (self.w as usize, self.h as usize);
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        for y in 0..h {
            let row = &self.mask[y * w..(y + 1) * w];
            if let Some(first) = row.iter().position(|&v| v > 0) {
                let last = w - 1 - row.iter().rev().position(|&v| v > 0).unwrap();
                x0 = x0.min(first);
                x1 = x1.max(last);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
        if x0 == usize::MAX {
            None
        } else {
            Some(RectI::new(
                x0 as i64,
                y0 as i64,
                (x1 - x0 + 1) as i64,
                (y1 - y0 + 1) as i64,
            ))
        }
    }

    pub fn invert(&mut self) {
        for v in self.mask.iter_mut() {
            *v = 255 - *v;
        }
    }

    pub fn feather(&mut self, radius: f32) {
        blur_u8_alpha(&mut self.mask, self.w as usize, self.h as usize, radius);
    }

    pub fn all(w: u32, h: u32) -> Selection {
        Selection::new(w, h, vec![255; w as usize * h as usize])
    }
}

/// Yeni kapsamayı mevcut seçimle birleştirir.
pub fn combine(
    existing: Option<&Selection>,
    w: u32,
    h: u32,
    new: Vec<u8>,
    mode: SelMode,
) -> Option<Selection> {
    let out = match (mode, existing) {
        (SelMode::Replace, _) | (SelMode::Add, None) => new,
        (SelMode::Subtract, None) | (SelMode::Intersect, None) => return None,
        (SelMode::Add, Some(e)) => e
            .mask
            .iter()
            .zip(new.iter())
            .map(|(&a, &b)| a.max(b))
            .collect(),
        (SelMode::Subtract, Some(e)) => e
            .mask
            .iter()
            .zip(new.iter())
            .map(|(&a, &b)| ((a as u32 * (255 - b as u32) + 127) / 255) as u8)
            .collect(),
        (SelMode::Intersect, Some(e)) => e
            .mask
            .iter()
            .zip(new.iter())
            .map(|(&a, &b)| a.min(b))
            .collect(),
    };
    let s = Selection::new(w, h, out);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Kenarları kesirli kapsamalı dikdörtgen.
pub fn rect(w: u32, h: u32, x: f64, y: f64, rw: f64, rh: f64) -> Vec<u8> {
    let (x0, x1) = (x.min(x + rw), x.max(x + rw));
    let (y0, y1) = (y.min(y + rh), y.max(y + rh));
    let mut m = vec![0u8; w as usize * h as usize];
    let cov = |p: f64, a: f64, b: f64| ((p + 1.0).min(b) - p.max(a)).clamp(0.0, 1.0);
    let ys = (y0.floor().max(0.0) as u32)..(y1.ceil().min(h as f64) as u32);
    let xs = (x0.floor().max(0.0) as u32)..(x1.ceil().min(w as f64) as u32);
    for py in ys {
        let cy = cov(py as f64, y0, y1);
        for px in xs.clone() {
            let c = cov(px as f64, x0, x1) * cy;
            m[py as usize * w as usize + px as usize] = (c * 255.0).round() as u8;
        }
    }
    m
}

/// Elips (4×4 alt örnekleme ile yumuşak kenar).
pub fn ellipse(w: u32, h: u32, x: f64, y: f64, rw: f64, rh: f64) -> Vec<u8> {
    let (x0, x1) = (x.min(x + rw), x.max(x + rw));
    let (y0, y1) = (y.min(y + rh), y.max(y + rh));
    let cx = (x0 + x1) / 2.0;
    let cy = (y0 + y1) / 2.0;
    let rx = ((x1 - x0) / 2.0).max(1e-6);
    let ry = ((y1 - y0) / 2.0).max(1e-6);
    let mut m = vec![0u8; w as usize * h as usize];
    for py in (y0.floor().max(0.0) as u32)..(y1.ceil().min(h as f64) as u32) {
        for px in (x0.floor().max(0.0) as u32)..(x1.ceil().min(w as f64) as u32) {
            let mut n = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let fx = (px as f64 + (sx as f64 + 0.5) / 4.0 - cx) / rx;
                    let fy = (py as f64 + (sy as f64 + 0.5) / 4.0 - cy) / ry;
                    if fx * fx + fy * fy <= 1.0 {
                        n += 1;
                    }
                }
            }
            m[py as usize * w as usize + px as usize] = (n * 255 / 16) as u8;
        }
    }
    m
}

/// Serbest kement: kapalı çokgen, sıfırdan farklı sarım kuralı,
/// dikeyde 4 alt satır, yatayda kesirli kapsama.
pub fn polygon(w: u32, h: u32, pts: &[(f64, f64)]) -> Vec<u8> {
    let mut m = vec![0u8; w as usize * h as usize];
    if pts.len() < 3 {
        return m;
    }
    let ymin = pts
        .iter()
        .map(|p| p.1)
        .fold(f64::MAX, f64::min)
        .floor()
        .max(0.0) as i64;
    let ymax = pts
        .iter()
        .map(|p| p.1)
        .fold(f64::MIN, f64::max)
        .ceil()
        .min(h as f64) as i64;
    const S: usize = 4;
    let mut acc = vec![0f32; w as usize];
    let mut xs: Vec<(f64, i32)> = Vec::new();
    for py in ymin..ymax {
        acc.iter_mut().for_each(|v| *v = 0.0);
        for sub in 0..S {
            let sy = py as f64 + (sub as f64 + 0.5) / S as f64;
            xs.clear();
            for i in 0..pts.len() {
                let (ax, ay) = pts[i];
                let (bx, by) = pts[(i + 1) % pts.len()];
                if (ay <= sy && by > sy) || (by <= sy && ay > sy) {
                    let t = (sy - ay) / (by - ay);
                    xs.push((ax + t * (bx - ax), if by > ay { 1 } else { -1 }));
                }
            }
            xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let mut wind = 0;
            for k in 0..xs.len() {
                let prev = wind;
                wind += xs[k].1;
                if prev == 0 && wind != 0 {
                    // span başlangıcı; sonu wind tekrar 0 olduğunda
                    let start = xs[k].0;
                    let mut wnd = wind;
                    let mut end = start;
                    for item in xs.iter().skip(k + 1) {
                        wnd += item.1;
                        if wnd == 0 {
                            end = item.0;
                            break;
                        }
                    }
                    let a = start.max(0.0);
                    let b = end.min(w as f64);
                    if b > a {
                        let ia = a.floor() as usize;
                        let ib = (b.ceil() as usize).min(w as usize);
                        for (px, slot) in acc.iter_mut().enumerate().take(ib).skip(ia) {
                            let c = ((px as f64 + 1.0).min(b) - (px as f64).max(a)).clamp(0.0, 1.0);
                            *slot += c as f32;
                        }
                    }
                }
            }
        }
        let row = &mut m[py as usize * w as usize..(py as usize + 1) * w as usize];
        for (o, a) in row.iter_mut().zip(acc.iter()) {
            *o = ((a / S as f32).min(1.0) * 255.0).round() as u8;
        }
    }
    m
}

/// Sihirli değnek. `rgba`: belge boyutunda düz RGBA8.
pub fn magic_wand(
    rgba: &[u8],
    w: u32,
    h: u32,
    x: u32,
    y: u32,
    tolerance: u8,
    contiguous: bool,
) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let mut m = vec![0u8; w * h];
    if x as usize >= w || y as usize >= h {
        return m;
    }
    let si = (y as usize * w + x as usize) * 4;
    let seed = [rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]];
    let tol = tolerance as i32;
    let matches = |i: usize| -> bool {
        let p = &rgba[i * 4..i * 4 + 4];
        // tamamen şeffaf pikseller renkten bağımsız eşit kabul edilir
        if p[3] == 0 && seed[3] == 0 {
            return true;
        }
        (0..4).all(|k| (p[k] as i32 - seed[k] as i32).abs() <= tol)
    };
    if !contiguous {
        for (i, v) in m.iter_mut().enumerate() {
            if matches(i) {
                *v = 255;
            }
        }
        return m;
    }
    let mut stack = vec![y as usize * w + x as usize];
    m[stack[0]] = 255;
    while let Some(i) = stack.pop() {
        let (px, py) = (i % w, i / w);
        let mut try_push = |j: usize, m: &mut Vec<u8>| {
            if m[j] == 0 && matches(j) {
                m[j] = 255;
                stack.push(j);
            }
        };
        if px > 0 {
            try_push(i - 1, &mut m);
        }
        if px + 1 < w {
            try_push(i + 1, &mut m);
        }
        if py > 0 {
            try_push(i - w, &mut m);
        }
        if py + 1 < h {
            try_push(i + w, &mut m);
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_and_modes() {
        let a = rect(10, 10, 0.0, 0.0, 5.0, 10.0);
        let s = combine(None, 10, 10, a, SelMode::Replace).unwrap();
        assert_eq!(s.at(4, 4), 255);
        assert_eq!(s.at(5, 4), 0);
        let b = rect(10, 10, 3.0, 0.0, 7.0, 10.0);
        let sub = combine(Some(&s), 10, 10, b.clone(), SelMode::Subtract).unwrap();
        assert_eq!(sub.at(2, 0), 255);
        assert_eq!(sub.at(3, 0), 0);
        let add = combine(Some(&s), 10, 10, b, SelMode::Add).unwrap();
        assert_eq!(add.bounds(), Some(RectI::new(0, 0, 10, 10)));
    }

    #[test]
    fn polygon_triangle_area() {
        let m = polygon(100, 100, &[(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)]);
        let area: f64 = m.iter().map(|&v| v as f64 / 255.0).sum();
        assert!((area - 5000.0).abs() < 60.0, "{area}");
    }

    #[test]
    fn wand_contiguous_vs_global() {
        // 3x1: kırmızı, mavi, kırmızı
        let img = [255, 0, 0, 255, 0, 0, 255, 255, 255, 0, 0, 255];
        let c = magic_wand(&img, 3, 1, 0, 0, 10, true);
        assert_eq!(c, vec![255, 0, 0]);
        let g = magic_wand(&img, 3, 1, 0, 0, 10, false);
        assert_eq!(g, vec![255, 0, 255]);
    }

    #[test]
    fn ellipse_center() {
        let m = ellipse(20, 20, 0.0, 0.0, 20.0, 20.0);
        assert_eq!(m[10 * 20 + 10], 255);
        assert_eq!(m[0], 0);
    }
}
