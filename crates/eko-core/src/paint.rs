//! Fırça / silgi motoru. Bir fırça hareketi (bas-sürükle-bırak) boyunca
//! kapsama tamponunda "en büyük" birleştirme yapılır ve sonuç, başlangıçtaki
//! piksellere tek seferde uygulanır: opaklık hareket içinde birikmez ve tüm
//! hareket geri alma geçmişinde tek adım olur.

use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::geom::Affine;
use crate::raster::Raster;
use crate::selection::Selection;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrushParams {
    /// Çap, belge pikseli.
    pub size: f32,
    /// 0..1 (1 = sert kenar)
    pub hardness: f32,
    /// 0..1
    pub opacity: f32,
    pub color: Rgba,
    pub erase: bool,
}

impl Default for BrushParams {
    fn default() -> Self {
        BrushParams {
            size: 30.0,
            hardness: 0.8,
            opacity: 1.0,
            color: Rgba::BLACK,
            erase: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PaintTarget {
    Pixels,
    Mask,
}

pub struct StrokeState {
    pub params: BrushParams,
    pub target: PaintTarget,
    /// belge → hedef raster piksel koordinatı
    inv: Affine,
    /// hedef raster piksel koordinatı → belge
    fwd: Affine,
    local_scale: f64,
    pub orig: Raster,
    cov: Vec<u8>,
    last: Option<(f64, f64)>,
    residual: f64,
    pub touched: bool,
}

impl StrokeState {
    /// `to_target`: belge → hedef raster piksel uzayı afini.
    pub fn new(
        params: BrushParams,
        target: PaintTarget,
        orig: Raster,
        to_target: Affine,
    ) -> Option<StrokeState> {
        let inv = to_target;
        let fwd = inv.invert()?;
        let n = orig.w as usize * orig.h as usize;
        Some(StrokeState {
            params,
            target,
            inv,
            fwd,
            local_scale: inv.mean_scale(),
            orig,
            cov: vec![0; n],
            last: None,
            residual: 0.0,
            touched: false,
        })
    }

    fn dab(&mut self, dx: f64, dy: f64, dirty: &mut Option<(i64, i64, i64, i64)>) {
        let (cx, cy) = self.inv.apply(dx, dy);
        let r = (self.params.size as f64 / 2.0 * self.local_scale).max(0.5);
        let hard = (self.params.hardness as f64).clamp(0.0, 1.0);
        let inner = r * hard;
        let (w, h) = (self.orig.w as i64, self.orig.h as i64);
        let x0 = ((cx - r - 1.0).floor() as i64).max(0);
        let y0 = ((cy - r - 1.0).floor() as i64).max(0);
        let x1 = ((cx + r + 1.0).ceil() as i64).min(w);
        let y1 = ((cy + r + 1.0).ceil() as i64).min(h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for y in y0..y1 {
            for x in x0..x1 {
                let ddx = x as f64 + 0.5 - cx;
                let ddy = y as f64 + 0.5 - cy;
                let d = (ddx * ddx + ddy * ddy).sqrt();
                let a = if hard >= 0.999 {
                    (r + 0.5 - d).clamp(0.0, 1.0)
                } else if d <= inner {
                    1.0
                } else if d >= r {
                    0.0
                } else {
                    let t = (d - inner) / (r - inner);
                    1.0 - t * t * (3.0 - 2.0 * t)
                };
                if a <= 0.0 {
                    continue;
                }
                let i = (y * w + x) as usize;
                let v = (a * 255.0).round() as u8;
                if v > self.cov[i] {
                    self.cov[i] = v;
                }
            }
        }
        *dirty = Some(match *dirty {
            None => (x0, y0, x1, y1),
            Some((a, b, c, d)) => (a.min(x0), b.min(y0), c.max(x1), d.max(y1)),
        });
    }

    /// Noktaları (belge koordinatı) ekler ve hedef rasteri günceller.
    pub fn add_points(&mut self, pts: &[(f64, f64)], target: &mut Raster, sel: Option<&Selection>) {
        let spacing = (self.params.size as f64 * 0.12).max(0.5);
        let mut dirty = None;
        for &p in pts {
            match self.last {
                None => {
                    self.dab(p.0, p.1, &mut dirty);
                    self.last = Some(p);
                    self.residual = 0.0;
                }
                Some(l) => {
                    let (dx, dy) = (p.0 - l.0, p.1 - l.1);
                    let len = (dx * dx + dy * dy).sqrt();
                    if len < 1e-9 {
                        continue;
                    }
                    let mut t = spacing - self.residual;
                    while t <= len {
                        self.dab(l.0 + dx * t / len, l.1 + dy * t / len, &mut dirty);
                        t += spacing;
                    }
                    self.residual = len - (t - spacing);
                    self.last = Some(p);
                }
            }
        }
        if let Some((x0, y0, x1, y1)) = dirty {
            self.touched = true;
            self.apply(target, sel, x0 as u32, y0 as u32, x1 as u32, y1 as u32);
        }
    }

    fn apply(
        &self,
        target: &mut Raster,
        sel: Option<&Selection>,
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
    ) {
        let p = self.params;
        let w = self.orig.w as usize;
        let orig = &self.orig;
        let cov = &self.cov;
        let fwd = self.fwd;
        let sel_at = |x: u32, y: u32| -> f32 {
            match sel {
                None => 1.0,
                Some(s) => {
                    let (dx, dy) = fwd.apply(x as f64 + 0.5, y as f64 + 0.5);
                    s.at_f(dx, dy) as f32 / 255.0
                }
            }
        };
        match self.target {
            PaintTarget::Pixels => {
                let ca = p.color.a as f32 / 255.0;
                target.modify_region(x0, y0, x1, y1, |x, y, px| {
                    let c = cov[y as usize * w + x as usize];
                    let o = orig.get4(x, y);
                    if c == 0 {
                        px.copy_from_slice(&o);
                        return;
                    }
                    let k = c as f32 / 255.0 * p.opacity * sel_at(x, y);
                    if p.erase {
                        px[..3].copy_from_slice(&o[..3]);
                        px[3] = (o[3] as f32 * (1.0 - k)).round() as u8;
                    } else {
                        let sa = k * ca;
                        let da = o[3] as f32 / 255.0;
                        let oa = sa + da * (1.0 - sa);
                        if oa <= 0.0 {
                            px.copy_from_slice(&[0, 0, 0, 0]);
                            return;
                        }
                        let sc = [p.color.r, p.color.g, p.color.b];
                        for i in 0..3 {
                            px[i] = ((sc[i] as f32 * sa + o[i] as f32 * da * (1.0 - sa)) / oa)
                                .round()
                                .clamp(0.0, 255.0) as u8;
                        }
                        px[3] = (oa * 255.0).round() as u8;
                    }
                });
            }
            PaintTarget::Mask => {
                // maskede renk = gri seviye; silgi maskeyi beyaza (göster) boyar
                let v = if p.erase {
                    255.0
                } else {
                    p.color.luma() as f32
                };
                target.modify_region(x0, y0, x1, y1, |x, y, px| {
                    let c = cov[y as usize * w + x as usize];
                    let o = orig.get1(x, y) as f32;
                    if c == 0 {
                        px[0] = o as u8;
                        return;
                    }
                    let k = c as f32 / 255.0 * p.opacity * sel_at(x, y);
                    px[0] = (o + (v - o) * k).round().clamp(0.0, 255.0) as u8;
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_opacity_does_not_accumulate() {
        let orig = Raster::new(50, 10, 4, &[255, 255, 255, 255]);
        let mut t = orig.clone();
        let params = BrushParams {
            size: 6.0,
            hardness: 1.0,
            opacity: 0.5,
            color: Rgba::BLACK,
            erase: false,
        };
        let mut s = StrokeState::new(params, PaintTarget::Pixels, orig, Affine::IDENTITY).unwrap();
        // aynı yerden birkaç kez geç
        s.add_points(&[(5.0, 5.0), (45.0, 5.0), (5.0, 5.0)], &mut t, None);
        let px = t.get4(25, 5);
        assert!((px[0] as i32 - 128).abs() <= 1, "{px:?}");
    }

    #[test]
    fn selection_limits_stroke() {
        let orig = Raster::new(20, 20, 4, &[0, 0, 0, 0]);
        let mut t = orig.clone();
        let sel = Selection::new(20, 20, crate::selection::rect(20, 20, 0.0, 0.0, 10.0, 20.0));
        let params = BrushParams {
            size: 4.0,
            hardness: 1.0,
            opacity: 1.0,
            color: Rgba::new(255, 0, 0, 255),
            erase: false,
        };
        let mut s = StrokeState::new(params, PaintTarget::Pixels, orig, Affine::IDENTITY).unwrap();
        s.add_points(&[(2.0, 10.0), (18.0, 10.0)], &mut t, Some(&sel));
        assert_eq!(t.get4(5, 10)[3], 255);
        assert_eq!(t.get4(15, 10)[3], 0);
    }

    #[test]
    fn mask_paint_gray() {
        let orig = Raster::new(10, 10, 1, &[255]);
        let mut t = orig.clone();
        let params = BrushParams {
            size: 4.0,
            hardness: 1.0,
            opacity: 1.0,
            color: Rgba::new(128, 128, 128, 255),
            erase: false,
        };
        let mut s = StrokeState::new(params, PaintTarget::Mask, orig, Affine::IDENTITY).unwrap();
        s.add_points(&[(5.0, 5.0)], &mut t, None);
        assert_eq!(t.get1(5, 5), 128);
        assert_eq!(t.get1(0, 0), 255);
    }
}
