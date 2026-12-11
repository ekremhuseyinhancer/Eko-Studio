//! W3C Compositing and Blending Level 1 ile uyumlu karışım modları.
//! Formüller sRGB (gama kodlu) değerler üzerinde, 0..1 aralığında uygulanır;
//! tarayıcı tuvali ve yaygın editörlerle aynı sonucu verir.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    SoftLight,
    Difference,
}

#[inline]
fn hard_light(cb: f32, cs: f32) -> f32 {
    if cs <= 0.5 {
        cb * 2.0 * cs
    } else {
        let s = 2.0 * cs - 1.0;
        cb + s - cb * s
    }
}

#[inline]
fn soft_light(cb: f32, cs: f32) -> f32 {
    if cs <= 0.5 {
        cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb)
    } else {
        let d = if cb <= 0.25 {
            ((16.0 * cb - 12.0) * cb + 4.0) * cb
        } else {
            cb.sqrt()
        };
        cb + (2.0 * cs - 1.0) * (d - cb)
    }
}

impl BlendMode {
    /// B(Cb, Cs): düz (premultiplied olmayan) değerler.
    #[inline]
    pub fn mix(self, cb: f32, cs: f32) -> f32 {
        match self {
            BlendMode::Normal => cs,
            BlendMode::Multiply => cb * cs,
            BlendMode::Screen => cb + cs - cb * cs,
            BlendMode::Overlay => hard_light(cs, cb),
            BlendMode::Darken => cb.min(cs),
            BlendMode::Lighten => cb.max(cs),
            BlendMode::SoftLight => soft_light(cb, cs),
            BlendMode::Difference => (cb - cs).abs(),
        }
    }
}

/// Premultiplied kaynak `s` (rgba, alfa dahil) → premultiplied hedef `d` üzerine.
/// co = cs·(1-αb) + αs·αb·B(Cb,Cs) + cb·(1-αs)   (premultiplied, W3C §9 + source-over)
#[inline]
pub fn composite(d: &mut [f32; 4], s: [f32; 4], mode: BlendMode) {
    let sa = s[3];
    if sa <= 0.0 {
        return;
    }
    let da = d[3];
    if mode == BlendMode::Normal || da <= 0.0 {
        for k in 0..3 {
            d[k] = s[k] + d[k] * (1.0 - sa);
        }
    } else {
        for k in 0..3 {
            let cs = s[k] / sa;
            let cb = d[k] / da;
            let b = mode.mix(cb, cs).clamp(0.0, 1.0);
            d[k] = s[k] * (1.0 - da) + sa * da * b + d[k] * (1.0 - sa);
        }
    }
    d[3] = sa + da * (1.0 - sa);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over(bg: [f32; 4], fg: [f32; 4], m: BlendMode) -> [f32; 4] {
        let mut d = bg;
        composite(&mut d, fg, m);
        d
    }

    #[test]
    fn opaque_modes() {
        let bg = [0.5, 0.2, 1.0, 1.0];
        let fg = [0.4, 0.4, 0.4, 1.0];
        let m = over(bg, fg, BlendMode::Multiply);
        assert!((m[0] - 0.2).abs() < 1e-6 && (m[1] - 0.08).abs() < 1e-6);
        let s = over(bg, fg, BlendMode::Screen);
        assert!((s[0] - (0.5 + 0.4 - 0.2)).abs() < 1e-6);
        let o = over(bg, fg, BlendMode::Overlay);
        // cb=0.5 → hard_light(cs=0.4, cb=0.5) : cb<=0.5 → 2*0.4*0.5 = 0.4
        assert!((o[0] - 0.4).abs() < 1e-6);
        // cb=1.0 → screen(cs, 2cb-1) = 0.4 + 1 - 0.4 = 1
        assert!((o[2] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn transparent_backdrop_shows_source() {
        let r = over([0.0; 4], [0.3, 0.0, 0.0, 0.5], BlendMode::Multiply);
        assert!((r[0] - 0.3).abs() < 1e-6 && (r[3] - 0.5).abs() < 1e-6);
    }
}
