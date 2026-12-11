//! Görsel ayarları (parlaklık, kontrast, doygunluk, sıcaklık, siyah-beyaz,
//! bulanıklık, keskinleştirme) ve ortak bulanıklaştırma yardımcıları.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::raster::Raster;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AdjustParams {
    /// -100..100
    pub brightness: f32,
    /// -100..100
    pub contrast: f32,
    /// -100..100
    pub saturation: f32,
    /// -100 (soğuk) .. 100 (sıcak)
    pub temperature: f32,
    pub grayscale: bool,
    /// Gauss bulanıklık yarıçapı (piksel, sigma), 0..100
    pub blur: f32,
    /// Keskinleştirme miktarı %, 0..300
    pub sharpen: f32,
}

impl AdjustParams {
    pub fn is_identity(&self) -> bool {
        *self == AdjustParams::default()
    }
}

fn boxes_for_gauss(sigma: f32, n: usize) -> Vec<usize> {
    let w_ideal = ((12.0 * sigma * sigma / n as f32) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as i32;
    if wl % 2 == 0 {
        wl -= 1;
    }
    let wu = wl + 2;
    let m_ideal = (12.0 * sigma * sigma
        - (n as i32 * wl * wl) as f32
        - 4.0 * n as f32 * wl as f32
        - 3.0 * n as f32)
        / (-4.0 * wl as f32 - 4.0);
    let m = m_ideal.round() as i32;
    (0..n as i32)
        .map(|i| (if i < m { wl } else { wu }).max(1) as usize / 2)
        .collect()
}

fn box_line(
    src: &[f32],
    dst: &mut [f32],
    n: usize,
    stride: usize,
    ch: usize,
    r: usize,
    clamp_edges: bool,
) {
    // src/dst: n öğe, her biri `ch` kanal, ardışık öğeler arası `stride` (öğe cinsinden ch katı)
    let norm = 1.0 / (2 * r + 1) as f32;
    for k in 0..ch {
        let get = |i: isize| -> f32 {
            if i < 0 {
                if clamp_edges {
                    src[k]
                } else {
                    0.0
                }
            } else if i as usize >= n {
                if clamp_edges {
                    src[(n - 1) * stride + k]
                } else {
                    0.0
                }
            } else {
                src[i as usize * stride + k]
            }
        };
        let mut acc = 0.0f32;
        for i in -(r as isize)..=(r as isize) {
            acc += get(i);
        }
        for i in 0..n {
            dst[i * stride + k] = acc * norm;
            acc += get(i as isize + r as isize + 1) - get(i as isize - r as isize);
        }
    }
}

/// Ayrılabilir 3 geçişli kutu bulanıklığı ile Gauss yaklaşımı.
/// `data`: w*h*ch f32. `clamp_edges=false` ise kenar dışı 0 kabul edilir.
pub fn gaussian_blur_f32(
    data: &mut [f32],
    w: usize,
    h: usize,
    ch: usize,
    sigma: f32,
    clamp_edges: bool,
) {
    if sigma < 0.3 || w == 0 || h == 0 {
        return;
    }
    let boxes = boxes_for_gauss(sigma, 3);
    let mut tmp = vec![0.0f32; data.len()];
    for &r in &boxes {
        if r == 0 {
            continue;
        }
        // yatay
        tmp.par_chunks_mut(w * ch)
            .zip(data.par_chunks(w * ch))
            .for_each(|(d, s)| {
                box_line(s, d, w, ch, ch, r, clamp_edges);
            });
        // dikey: sütunları geçici dizilere alarak
        let cols: Vec<Vec<f32>> = (0..w)
            .into_par_iter()
            .map(|x| {
                let mut col = vec![0.0f32; h * ch];
                for y in 0..h {
                    for k in 0..ch {
                        col[y * ch + k] = tmp[(y * w + x) * ch + k];
                    }
                }
                let mut out = vec![0.0f32; h * ch];
                box_line(&col, &mut out, h, ch, ch, r, clamp_edges);
                out
            })
            .collect();
        data.par_chunks_mut(w * ch)
            .enumerate()
            .for_each(|(y, row)| {
                for x in 0..w {
                    for k in 0..ch {
                        row[x * ch + k] = cols[x][y * ch + k];
                    }
                }
            });
    }
}

pub fn blur_u8_alpha(data: &mut [u8], w: usize, h: usize, sigma: f32) {
    if sigma < 0.3 {
        return;
    }
    let mut f: Vec<f32> = data.iter().map(|&v| v as f32).collect();
    gaussian_blur_f32(&mut f, w, h, 1, sigma, false);
    for (d, s) in data.iter_mut().zip(f) {
        *d = s.round().clamp(0.0, 255.0) as u8;
    }
}

/// RGBA8 (düz) tampon üzerinde ayarları uygular.
pub fn apply_rgba(buf: &mut [u8], w: usize, h: usize, p: &AdjustParams) {
    if p.blur > 0.0 || p.sharpen > 0.0 {
        // premultiplied f32
        let mut f: Vec<f32> = Vec::with_capacity(buf.len());
        for px in buf.as_chunks::<4>().0.iter() {
            let a = px[3] as f32 / 255.0;
            f.extend_from_slice(&[
                px[0] as f32 / 255.0 * a,
                px[1] as f32 / 255.0 * a,
                px[2] as f32 / 255.0 * a,
                a,
            ]);
        }
        if p.blur > 0.0 {
            gaussian_blur_f32(&mut f, w, h, 4, p.blur, true);
        }
        if p.sharpen > 0.0 {
            let mut b = f.clone();
            gaussian_blur_f32(&mut b, w, h, 4, 1.5, true);
            let amt = p.sharpen / 100.0;
            f.par_chunks_mut(4)
                .zip(b.par_chunks(4))
                .for_each(|(o, bl)| {
                    let a = o[3];
                    for k in 0..3 {
                        o[k] = (o[k] + (o[k] - bl[k]) * amt).clamp(0.0, a);
                    }
                });
        }
        buf.par_chunks_mut(4)
            .zip(f.par_chunks(4))
            .for_each(|(o, s)| {
                let a = s[3].clamp(0.0, 1.0);
                o[3] = (a * 255.0).round() as u8;
                if a > 0.0 {
                    for k in 0..3 {
                        o[k] = ((s[k] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                }
            });
    }
    let needs_color = p.brightness != 0.0
        || p.contrast != 0.0
        || p.saturation != 0.0
        || p.temperature != 0.0
        || p.grayscale;
    if !needs_color {
        return;
    }
    let lut = |c: f32| -> f32 {
        let mut c = c + p.brightness / 100.0 * 0.5;
        if p.contrast != 0.0 {
            let k = p.contrast.clamp(-100.0, 99.0) / 100.0;
            let f = ((k + 1.0) * std::f32::consts::FRAC_PI_4).tan();
            c = (c - 0.5) * f + 0.5;
        }
        c
    };
    let sat = 1.0 + p.saturation / 100.0;
    let temp = p.temperature / 100.0 * 0.12;
    buf.par_chunks_mut(4).for_each(|px| {
        let mut c = [
            px[0] as f32 / 255.0,
            px[1] as f32 / 255.0,
            px[2] as f32 / 255.0,
        ];
        c[0] += temp;
        c[2] -= temp;
        for v in c.iter_mut() {
            *v = lut(*v);
        }
        let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        if p.grayscale {
            c = [l, l, l];
        } else if sat != 1.0 {
            for v in c.iter_mut() {
                *v = l + (*v - l) * sat;
            }
        }
        for k in 0..3 {
            px[k] = (c[k].clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    });
}

pub fn apply_raster(r: &Raster, p: &AdjustParams) -> Raster {
    let mut buf = r.to_buffer();
    apply_rgba(&mut buf, r.w as usize, r.h as usize, p);
    Raster::from_buffer(r.w, r.h, 4, &buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_keeps_pixels() {
        let mut b = vec![10, 20, 30, 255, 200, 100, 50, 128];
        let orig = b.clone();
        apply_rgba(&mut b, 2, 1, &AdjustParams::default());
        assert_eq!(b, orig);
    }

    #[test]
    fn grayscale_and_brightness() {
        let mut b = vec![255, 0, 0, 255];
        apply_rgba(
            &mut b,
            1,
            1,
            &AdjustParams {
                grayscale: true,
                ..Default::default()
            },
        );
        assert_eq!(b[0], b[1]);
        assert_eq!(b[1], b[2]);
        let mut c = vec![100, 100, 100, 255];
        apply_rgba(
            &mut c,
            1,
            1,
            &AdjustParams {
                brightness: 50.0,
                ..Default::default()
            },
        );
        assert!(c[0] > 150);
    }

    #[test]
    fn blur_spreads() {
        let w = 21;
        let mut d = vec![0u8; w * w];
        d[10 * w + 10] = 255;
        blur_u8_alpha(&mut d, w, w, 2.0);
        assert!(d[10 * w + 10] < 255 && d[10 * w + 12] > 0);
    }
}
