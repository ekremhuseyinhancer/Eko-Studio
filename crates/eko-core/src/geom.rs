use serde::{Deserialize, Serialize};

/// 2B afin dönüşüm: x' = a*x + c*y + e ; y' = b*x + d*y + f
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub fn translate(x: f64, y: f64) -> Self {
        Affine {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }
    pub fn scale(sx: f64, sy: f64) -> Self {
        Affine {
            a: sx,
            d: sy,
            ..Self::IDENTITY
        }
    }
    pub fn rotate_deg(deg: f64) -> Self {
        let r = deg.to_radians();
        let (s, c) = r.sin_cos();
        Affine {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.0,
            f: 0.0,
        }
    }
    /// self ∘ other  (önce other, sonra self uygulanır)
    pub fn then_after(&self, other: &Affine) -> Affine {
        let m = self;
        let n = other;
        Affine {
            a: m.a * n.a + m.c * n.b,
            b: m.b * n.a + m.d * n.b,
            c: m.a * n.c + m.c * n.d,
            d: m.b * n.c + m.d * n.d,
            e: m.a * n.e + m.c * n.f + m.e,
            f: m.b * n.e + m.d * n.f + m.f,
        }
    }
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }
    pub fn det(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }
    pub fn invert(&self) -> Option<Affine> {
        let det = self.det();
        if det.abs() < 1e-12 {
            return None;
        }
        let id = 1.0 / det;
        Some(Affine {
            a: self.d * id,
            b: -self.b * id,
            c: -self.c * id,
            d: self.a * id,
            e: (self.c * self.f - self.d * self.e) * id,
            f: (self.b * self.e - self.a * self.f) * id,
        })
    }
    /// Birim uzunluğun ortalama ölçeği (mipmap seçimi için).
    pub fn mean_scale(&self) -> f64 {
        self.det().abs().sqrt()
    }
}

/// Katman dönüşümü: yerel kutunun merkezi (cx, cy) belgede nerede,
/// ölçek (negatif = aynalama) ve derece cinsinden açı.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transform {
    pub cx: f64,
    pub cy: f64,
    pub sx: f64,
    pub sy: f64,
    pub rotation: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            cx: 0.0,
            cy: 0.0,
            sx: 1.0,
            sy: 1.0,
            rotation: 0.0,
        }
    }
}

impl Transform {
    /// Kutusu (0,0)-(w,h) olan bir katmanı belgenin (x, y) sol-üst köşesine yerleştirir.
    pub fn at(x: f64, y: f64, w: f64, h: f64) -> Self {
        Transform {
            cx: x + w / 2.0,
            cy: y + h / 2.0,
            ..Default::default()
        }
    }
    /// Yerel (kutu) → belge.
    pub fn matrix(&self, box_w: f64, box_h: f64) -> Affine {
        Affine::translate(self.cx, self.cy)
            .then_after(&Affine::rotate_deg(self.rotation))
            .then_after(&Affine::scale(self.sx, self.sy))
            .then_after(&Affine::translate(-box_w / 2.0, -box_h / 2.0))
    }
    pub fn is_finite(&self) -> bool {
        [self.cx, self.cy, self.sx, self.sy, self.rotation]
            .iter()
            .all(|v| v.is_finite())
            && self.sx.abs() > 1e-6
            && self.sy.abs() > 1e-6
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct RectF {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl RectF {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        RectF { x, y, w, h }
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn union(&self, o: &RectF) -> RectF {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        RectF::new(
            x,
            y,
            self.right().max(o.right()) - x,
            self.bottom().max(o.bottom()) - y,
        )
    }
    /// Bir afin altında kutunun eksen hizalı sınırları.
    pub fn transformed_bounds(&self, m: &Affine) -> RectF {
        let pts = [
            m.apply(self.x, self.y),
            m.apply(self.right(), self.y),
            m.apply(self.x, self.bottom()),
            m.apply(self.right(), self.bottom()),
        ];
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (x, y) in pts {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        RectF::new(x0, y0, x1 - x0, y1 - y0)
    }
}

/// Tam sayı dikdörtgen (piksel alanı).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RectI {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

impl RectI {
    pub fn new(x: i64, y: i64, w: i64, h: i64) -> Self {
        RectI { x, y, w, h }
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
    pub fn intersect(&self, o: &RectI) -> RectI {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = (self.x + self.w).min(o.x + o.w);
        let y1 = (self.y + self.h).min(o.y + o.h);
        RectI::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
    }
    pub fn from_f_outer(r: &RectF) -> RectI {
        let x0 = r.x.floor() as i64;
        let y0 = r.y.floor() as i64;
        let x1 = r.right().ceil() as i64;
        let y1 = r.bottom().ceil() as i64;
        RectI::new(x0, y0, x1 - x0, y1 - y0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Anchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Anchor {
    /// (0, 0.5, 1) çarpanları.
    pub fn factors(self) -> (f64, f64) {
        use Anchor::*;
        match self {
            TopLeft => (0.0, 0.0),
            Top => (0.5, 0.0),
            TopRight => (1.0, 0.0),
            Left => (0.0, 0.5),
            Center => (0.5, 0.5),
            Right => (1.0, 0.5),
            BottomLeft => (0.0, 1.0),
            Bottom => (0.5, 1.0),
            BottomRight => (1.0, 1.0),
        }
    }
}

/// Hedef ölçüye getirme stratejisi. Esnetme bilerek yoktur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FitMode {
    /// Kırparak doldur: en-boy oranını koruyarak hedefi tamamen kaplar, taşanı kırpar.
    Cover,
    /// Tamamını sığdır, boşluk ekle.
    Contain,
}

/// (kaynak w,h) → hedef (tw, th) için ölçek ve kaynak koordinatında sol-üst ofset.
/// Dönüş: (ölçek, kaynak_x0, kaynak_y0) — hedef pikseli (i, j) kaynakta
/// x0 + (i+0.5)/ölçek noktasına karşılık gelir.
pub fn fit_mapping(
    sw: f64,
    sh: f64,
    tw: f64,
    th: f64,
    mode: FitMode,
    anchor: Anchor,
) -> (f64, f64, f64) {
    let s = match mode {
        FitMode::Cover => (tw / sw).max(th / sh),
        FitMode::Contain => (tw / sw).min(th / sh),
    };
    let (fx, fy) = anchor.factors();
    // hedefin kaynak cinsinden boyutu
    let vw = tw / s;
    let vh = th / s;
    let x0 = (sw - vw) * fx;
    let y0 = (sh - vh) * fy;
    (s, x0, y0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affine_inverse() {
        let t = Transform {
            cx: 100.0,
            cy: 50.0,
            sx: 2.0,
            sy: -0.5,
            rotation: 33.0,
        };
        let m = t.matrix(40.0, 20.0);
        let inv = m.invert().unwrap();
        let (x, y) = m.apply(3.0, 7.0);
        let (u, v) = inv.apply(x, y);
        assert!((u - 3.0).abs() < 1e-9 && (v - 7.0).abs() < 1e-9);
        // merkez korunur
        let (x, y) = m.apply(20.0, 10.0);
        assert!((x - 100.0).abs() < 1e-9 && (y - 50.0).abs() < 1e-9);
    }

    #[test]
    fn cover_mapping_1366_to_900x600() {
        let (s, x0, y0) = fit_mapping(1366.0, 768.0, 900.0, 600.0, FitMode::Cover, Anchor::Center);
        // yükseklik sınırlar: 600/768
        assert!((s - 600.0 / 768.0).abs() < 1e-12);
        assert!(y0.abs() < 1e-9);
        assert!(x0 > 0.0);
        let (s2, _, y02) = fit_mapping(
            1366.0,
            768.0,
            900.0,
            600.0,
            FitMode::Contain,
            Anchor::Center,
        );
        assert!((s2 - 900.0 / 1366.0).abs() < 1e-12);
        assert!(y02 < 0.0); // üst/alt boşluk
    }
}
