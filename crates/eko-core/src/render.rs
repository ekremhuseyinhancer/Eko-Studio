//! Belge render motoru. Ekran önizlemesi ve dışa aktarma aynı kodu kullanır;
//! yalnızca hedef ölçek/bölge değişir. Böylece katman sırası, alfa, maskeler,
//! yazılar ve karışım modları her iki yolda da birebir aynıdır.

use std::collections::HashMap;

use rayon::prelude::*;

use crate::blend::{composite, BlendMode};
use crate::doc::{Document, Layer, LayerId, LayerKind, Mask};
use crate::geom::{Affine, RectF};
use crate::raster::{mips_for, Raster};

/// Çıktı pikseli (i, j) merkezi → belge noktası (x0 + (i+0.5)/scale, y0 + (j+0.5)/scale).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub out_w: u32,
    pub out_h: u32,
    pub x0: f64,
    pub y0: f64,
    pub scale: f64,
}

impl View {
    pub fn full(doc: &Document) -> View {
        View {
            out_w: doc.width,
            out_h: doc.height,
            x0: 0.0,
            y0: 0.0,
            scale: 1.0,
        }
    }
    #[inline]
    fn doc_point(&self, i: u32, j: u32) -> (f64, f64) {
        (
            self.x0 + (i as f64 + 0.5) / self.scale,
            self.y0 + (j as f64 + 0.5) / self.scale,
        )
    }
    /// Belge dikdörtgenini kapsayan çıktı piksel aralığı.
    fn pixel_span(&self, r: &RectF) -> (u32, u32, u32, u32) {
        let i0 = ((r.x - self.x0) * self.scale - 1.0).floor().max(0.0);
        let j0 = ((r.y - self.y0) * self.scale - 1.0).floor().max(0.0);
        let i1 = ((r.right() - self.x0) * self.scale + 1.0)
            .ceil()
            .min(self.out_w as f64);
        let j1 = ((r.bottom() - self.y0) * self.scale + 1.0)
            .ceil()
            .min(self.out_h as f64);
        if i1 <= i0 || j1 <= j0 {
            return (0, 0, 0, 0);
        }
        (i0 as u32, j0 as u32, i1 as u32, j1 as u32)
    }
}

#[derive(Default)]
pub struct RenderOpts<'a> {
    /// Ayar önizlemesi gibi geçici içerik: bu katmanların rasterı yerine kullanılır.
    pub overrides: Option<&'a HashMap<LayerId, Raster>>,
    /// Tuval dışını şeffaf bırak (varsayılan: evet).
    pub no_canvas_clip: bool,
}

type Px = [f32; 4];

#[inline]
fn bilinear<F: Fn(i64, i64) -> Px>(x: f64, y: f64, fetch: F) -> Px {
    let fx = x.floor();
    let fy = y.floor();
    let tx = (x - fx) as f32;
    let ty = (y - fy) as f32;
    let x0 = fx as i64;
    let y0 = fy as i64;
    let a = fetch(x0, y0);
    let b = fetch(x0 + 1, y0);
    let c = fetch(x0, y0 + 1);
    let d = fetch(x0 + 1, y0 + 1);
    let mut o = [0.0f32; 4];
    for k in 0..4 {
        let top = a[k] + (b[k] - a[k]) * tx;
        let bot = c[k] + (d[k] - c[k]) * tx;
        o[k] = top + (bot - top) * ty;
    }
    o
}

/// Raster (+ mip) örnekleyici: premultiplied 0..1 değer döner.
struct Sampler<'a> {
    r: &'a Raster,
    mip: Option<std::sync::Arc<crate::raster::MipChain>>,
    level: usize, // 0 = tam çözünürlük
}

impl<'a> Sampler<'a> {
    fn new(r: &'a Raster, footprint: f64) -> Self {
        if footprint >= 2.0 && (r.w > 1 || r.h > 1) {
            let mip = mips_for(r);
            let want = footprint.log2().floor() as usize;
            let level = want.min(mip.levels.len());
            if level > 0 {
                return Sampler {
                    r,
                    mip: Some(mip),
                    level,
                };
            }
        }
        Sampler {
            r,
            mip: None,
            level: 0,
        }
    }

    /// Raster koordinatında (piksel kenarı = tam sayı) örnekle.
    #[inline]
    fn sample(&self, rx: f64, ry: f64) -> Px {
        let ch = self.r.ch;
        if self.level == 0 {
            let (w, h) = (self.r.w as i64, self.r.h as i64);
            let r = self.r;
            bilinear(rx - 0.5, ry - 0.5, |x, y| {
                if x < 0 || y < 0 || x >= w || y >= h {
                    return [0.0; 4];
                }
                if ch == 4 {
                    let p = r.get4(x as u32, y as u32);
                    let a = p[3] as f32 / 255.0;
                    [
                        p[0] as f32 / 255.0 * a,
                        p[1] as f32 / 255.0 * a,
                        p[2] as f32 / 255.0 * a,
                        a,
                    ]
                } else {
                    let v = r.get1(x as u32, y as u32) as f32 / 255.0;
                    [v, v, v, v]
                }
            })
        } else {
            let mip = self.mip.as_ref().unwrap();
            let (lw, lh, ref data) = mip.levels[self.level - 1];
            let sx = lw as f64 / self.r.w as f64;
            let sy = lh as f64 / self.r.h as f64;
            let (lw, lh) = (lw as i64, lh as i64);
            bilinear(rx * sx - 0.5, ry * sy - 0.5, |x, y| {
                if x < 0 || y < 0 || x >= lw || y >= lh {
                    return [0.0; 4];
                }
                if ch == 4 {
                    let i = ((y * lw + x) * 4) as usize;
                    [
                        data[i] as f32 / 255.0,
                        data[i + 1] as f32 / 255.0,
                        data[i + 2] as f32 / 255.0,
                        data[i + 3] as f32 / 255.0,
                    ]
                } else {
                    let v = data[(y * lw + x) as usize] as f32 / 255.0;
                    [v, v, v, v]
                }
            })
        }
    }
}

/// Maske değeri (0..1), yerel koordinatta, çift doğrusal.
#[inline]
pub fn mask_sample(m: &Mask, lx: f64, ly: f64) -> f32 {
    let p = bilinear(lx - 0.5, ly - 0.5, |x, y| {
        let v = m.value_at(x, y) as f32 / 255.0;
        [v, 0.0, 0.0, 0.0]
    });
    p[0]
}

struct Ctx<'a> {
    view: View,
    opts: &'a RenderOpts<'a>,
}

fn new_buf(v: &View) -> Vec<Px> {
    vec![[0.0; 4]; v.out_w as usize * v.out_h as usize]
}

/// Tek bir (grup olmayan) katmanın içeriğini maske dahil, opaklık hariç
/// premultiplied olarak üretir.
fn layer_content(layer: &Layer, ctx: &Ctx) -> Option<Vec<Px>> {
    let v = ctx.view;
    let (raster, ox, oy): (&Raster, f64, f64) = match &layer.kind {
        LayerKind::Raster(r) => {
            let r = ctx
                .opts
                .overrides
                .and_then(|o| o.get(&layer.id))
                .unwrap_or(r);
            (r, 0.0, 0.0)
        }
        LayerKind::Text { cache, .. } | LayerKind::Shape { cache, .. } => {
            let c = cache.as_ref()?;
            (&c.raster, c.ox, c.oy)
        }
        LayerKind::Group { .. } => return None,
    };
    let m = layer.matrix();
    let inv = m.invert()?;
    let content = RectF::new(ox, oy, raster.w as f64, raster.h as f64);
    let bounds = content.transformed_bounds(&m);
    let (i0, j0, i1, j1) = v.pixel_span(&bounds);
    let mut buf = new_buf(&v);
    if i1 == 0 {
        return Some(buf);
    }
    let footprint = 1.0 / (v.scale * m.mean_scale());
    let sampler = Sampler::new(raster, footprint);
    let mask = layer.mask.as_ref().filter(|mk| mk.enabled);
    let w = v.out_w as usize;
    buf.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
        let j = j as u32;
        if j < j0 || j >= j1 {
            return;
        }
        for i in i0..i1 {
            let (dx, dy) = v.doc_point(i, j);
            let (lx, ly) = inv.apply(dx, dy);
            let mut p = sampler.sample(lx - ox, ly - oy);
            if p[3] <= 0.0 {
                continue;
            }
            if let Some(mk) = mask {
                let mv = mask_sample(mk, lx, ly);
                for c in p.iter_mut() {
                    *c *= mv;
                }
            }
            row[i as usize] = p;
        }
    });
    Some(buf)
}

/// Grup maskesi (grupların dönüşümü yoktur, maske belge koordinatındadır).
fn apply_doc_mask(buf: &mut [Px], mask: &Mask, v: &View) {
    let w = v.out_w as usize;
    buf.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
        for (i, p) in row.iter_mut().enumerate() {
            if p[3] <= 0.0 {
                continue;
            }
            let (dx, dy) = v.doc_point(i as u32, j as u32);
            let mv = mask_sample(mask, dx, dy);
            for c in p.iter_mut() {
                *c *= mv;
            }
        }
    });
}

enum Base {
    None,
    Hidden,
    Alpha(Vec<f32>),
}

fn render_stack(layers: &[Layer], ctx: &Ctx, out: &mut [Px]) {
    let mut base = Base::None;
    for layer in layers {
        let clipped = layer.clip && !matches!(base, Base::None);
        if !layer.visible || layer.opacity <= 0.0 {
            if !clipped {
                base = Base::Hidden;
            }
            continue;
        }
        if clipped && matches!(base, Base::Hidden) {
            continue;
        }
        let buf = match &layer.kind {
            LayerKind::Group { children, .. } => {
                let mut g = new_buf(&ctx.view);
                render_stack(children, ctx, &mut g);
                if let Some(mk) = layer.mask.as_ref().filter(|m| m.enabled) {
                    apply_doc_mask(&mut g, mk, &ctx.view);
                }
                Some(g)
            }
            _ => layer_content(layer, ctx),
        };
        let Some(mut buf) = buf else {
            if !clipped {
                base = Base::Hidden;
            }
            continue;
        };
        if clipped {
            if let Base::Alpha(ba) = &base {
                buf.par_iter_mut().zip(ba.par_iter()).for_each(|(p, a)| {
                    for c in p.iter_mut() {
                        *c *= *a;
                    }
                });
            }
        } else {
            base = Base::Alpha(buf.par_iter().map(|p| p[3]).collect());
        }
        let op = layer.opacity.clamp(0.0, 1.0);
        let mode: BlendMode = layer.blend;
        out.par_iter_mut().zip(buf.par_iter()).for_each(|(d, s)| {
            if s[3] <= 0.0 {
                return;
            }
            let s = [s[0] * op, s[1] * op, s[2] * op, s[3] * op];
            composite(d, s, mode);
        });
    }
}

/// Premultiplied f32 render.
pub fn render_premul(doc: &Document, view: View, opts: &RenderOpts) -> Vec<Px> {
    let ctx = Ctx { view, opts };
    let mut out = new_buf(&view);
    render_stack(&doc.layers, &ctx, &mut out);
    if !opts.no_canvas_clip {
        // tuval dışını kırp (kenarda kısmi kapsama)
        let w = view.out_w as usize;
        let (cw, ch) = (doc.width as f64, doc.height as f64);
        let half = 0.5 / view.scale;
        out.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
            for (i, p) in row.iter_mut().enumerate() {
                let (x, y) = view.doc_point(i as u32, j as u32);
                let cxv = ((x + half).min(cw) - (x - half).max(0.0)).clamp(0.0, 2.0 * half)
                    / (2.0 * half);
                let cyv = ((y + half).min(ch) - (y - half).max(0.0)).clamp(0.0, 2.0 * half)
                    / (2.0 * half);
                let cov = (cxv * cyv) as f32;
                if cov < 1.0 {
                    for c in p.iter_mut() {
                        *c *= cov;
                    }
                }
            }
        });
    }
    out
}

/// Düz (premultiplied olmayan) RGBA8 çıktı.
pub fn render_rgba8(doc: &Document, view: View, opts: &RenderOpts) -> Vec<u8> {
    let pm = render_premul(doc, view, opts);
    let mut out = vec![0u8; pm.len() * 4];
    out.par_chunks_mut(4).zip(pm.par_iter()).for_each(|(o, p)| {
        let a = p[3].clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        for k in 0..3 {
            o[k] = ((p[k] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        o[3] = (a * 255.0).round() as u8;
    });
    out
}

/// Belgeyi kendi ölçüsünde düzleştir.
pub fn flatten(doc: &Document) -> Vec<u8> {
    render_rgba8(doc, View::full(doc), &RenderOpts::default())
}

/// Tek bir noktadaki birleşik rengi (damlalık).
pub fn pick(doc: &Document, x: f64, y: f64) -> [u8; 4] {
    let v = View {
        out_w: 1,
        out_h: 1,
        x0: x.floor(),
        y0: y.floor(),
        scale: 1.0,
    };
    let px = render_rgba8(doc, v, &RenderOpts::default());
    [px[0], px[1], px[2], px[3]]
}

/// Bir katmanın (grup dahil) tek başına, tuval boyutunda görüntüsü.
pub fn render_layer_alone(doc: &Document, id: LayerId) -> Option<Vec<u8>> {
    let l = doc.find(id)?.clone();
    let mut tmp = Document {
        layers: vec![l],
        ..doc.clone()
    };
    tmp.layers[0].visible = true;
    tmp.layers[0].clip = false;
    tmp.layers[0].opacity = 1.0;
    tmp.layers[0].blend = BlendMode::Normal;
    Some(flatten(&tmp))
}

/// Küçük resim: katman içeriği (maske uygulanmadan) veya maskenin kendisi.
pub fn thumbnail(
    doc: &Document,
    id: LayerId,
    size: u32,
    of_mask: bool,
) -> Option<(u32, u32, Vec<u8>)> {
    let l = doc.find(id)?;
    let size = size.max(8);
    if of_mask {
        let m = l.mask.as_ref()?;
        // maske kutusu: katman kutusu (gruplarda tuval)
        let (bw, bh) = if l.is_group() {
            (doc.width as f64, doc.height as f64)
        } else {
            l.box_size()
        };
        let s = (size as f64 / bw.max(bh)).min(1.0);
        let tw = ((bw * s).round() as u32).max(1);
        let th = ((bh * s).round() as u32).max(1);
        let mut out = vec![0u8; (tw * th * 4) as usize];
        for j in 0..th {
            for i in 0..tw {
                let lx = (i as f64 + 0.5) / s;
                let ly = (j as f64 + 0.5) / s;
                let v = m.value_at(lx.floor() as i64, ly.floor() as i64);
                let o = ((j * tw + i) * 4) as usize;
                out[o..o + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        return Some((tw, th, out));
    }
    // içerik: katmanın kendi kutusu ölçeğinde, maskesiz
    let mut l2 = l.clone();
    l2.mask = None;
    l2.visible = true;
    l2.opacity = 1.0;
    l2.clip = false;
    l2.blend = BlendMode::Normal;
    let (bx, by, bw, bh) = if l.is_group() {
        (0.0, 0.0, doc.width as f64, doc.height as f64)
    } else {
        let b = l.bounds()?;
        (b.x, b.y, b.w.max(1.0), b.h.max(1.0))
    };
    let s = size as f64 / bw.max(bh);
    let tw = ((bw * s).round() as u32).max(1);
    let th = ((bh * s).round() as u32).max(1);
    let tmp = Document {
        layers: vec![l2],
        ..doc.clone()
    };
    let v = View {
        out_w: tw,
        out_h: th,
        x0: bx,
        y0: by,
        scale: s,
    };
    Some((
        tw,
        th,
        render_rgba8(
            &tmp,
            v,
            &RenderOpts {
                no_canvas_clip: true,
                ..Default::default()
            },
        ),
    ))
}

/// Ayar/dönüşüm yardımcı: belge → çıktı pikseli matrisi.
pub fn view_matrix(v: &View) -> Affine {
    Affine::scale(v.scale, v.scale).then_after(&Affine::translate(-v.x0, -v.y0))
}
