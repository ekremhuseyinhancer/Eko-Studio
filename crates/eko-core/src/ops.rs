//! Belge üzerinde saf işlemler (katman, maske, tuval dönüşümleri, kırpma…).
//! Geri alma kaydı `session` katmanında yapılır.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::doc::{
    Document, Guide, Layer, LayerId, LayerKind, LayerPos, Mask, ShapeProps, TextProps,
};
use crate::geom::{fit_mapping, Affine, Anchor, FitMode, RectF, Transform};
use crate::limits::check_dims;
use crate::raster::Raster;
use crate::render::{mask_sample, render_layer_alone};
use crate::selection::Selection;
use crate::{EkoError, Result};

pub fn new_document(w: u32, h: u32, background: Option<Rgba>) -> Result<Document> {
    check_dims(w, h)?;
    let mut doc = Document::new(w, h);
    let id = doc.alloc_id();
    let (name, fill) = match background {
        Some(c) => ("Arka plan", c.arr()),
        None => ("Katman 1", [0, 0, 0, 0]),
    };
    let mut l = Layer::new(id, name, LayerKind::Raster(Raster::new(w, h, 4, &fill)));
    l.transform = Transform::at(0.0, 0.0, w as f64, h as f64);
    doc.layers.push(l);
    Ok(doc)
}

/// Görseli yeni raster katman olarak ekler. Tuvalden büyükse orantılı olarak
/// sığacak şekilde ölçeklenir (pikseller korunur, yalnızca dönüşüm değişir).
pub fn add_image_layer(
    doc: &mut Document,
    name: &str,
    w: u32,
    h: u32,
    rgba: &[u8],
    above: Option<LayerId>,
) -> Result<LayerId> {
    check_dims(w, h)?;
    let id = doc.alloc_id();
    let mut l = Layer::new(
        id,
        name,
        LayerKind::Raster(Raster::from_buffer(w, h, 4, rgba)),
    );
    let s = (doc.width as f64 / w as f64)
        .min(doc.height as f64 / h as f64)
        .min(1.0);
    l.transform = Transform {
        cx: doc.width as f64 / 2.0,
        cy: doc.height as f64 / 2.0,
        sx: s,
        sy: s,
        rotation: 0.0,
    };
    insert_above(doc, l, above)?;
    Ok(id)
}

pub fn insert_above(doc: &mut Document, l: Layer, above: Option<LayerId>) -> Result<()> {
    let pos = match above.and_then(|a| doc.position(a)) {
        Some(p) => LayerPos {
            parent: p.parent,
            index: p.index + 1,
        },
        None => LayerPos {
            parent: None,
            index: doc.layers.len(),
        },
    };
    doc.insert(pos, l)
}

pub fn add_empty_layer(doc: &mut Document, above: Option<LayerId>) -> Result<LayerId> {
    let id = doc.alloc_id();
    let n = doc.layer_count() + 1;
    let mut l = Layer::new(
        id,
        format!("Katman {n}"),
        LayerKind::Raster(Raster::new(doc.width, doc.height, 4, &[0, 0, 0, 0])),
    );
    l.transform = Transform::at(0.0, 0.0, doc.width as f64, doc.height as f64);
    insert_above(doc, l, above)?;
    Ok(id)
}

pub fn add_text_layer(
    doc: &mut Document,
    props: TextProps,
    x: f64,
    y: f64,
    above: Option<LayerId>,
) -> Result<LayerId> {
    let id = doc.alloc_id();
    let name: String = props
        .text
        .lines()
        .next()
        .unwrap_or("Yazı")
        .chars()
        .take(24)
        .collect();
    let mut l = Layer::new(
        id,
        if name.trim().is_empty() {
            "Yazı".to_string()
        } else {
            name
        },
        LayerKind::Text { props, cache: None },
    );
    // merkez, önbellek oluşunca sol-üst sabit kalacak şekilde düzeltilir
    l.transform = Transform {
        cx: x,
        cy: y,
        ..Default::default()
    };
    insert_above(doc, l, above)?;
    Ok(id)
}

pub fn add_shape_layer(
    doc: &mut Document,
    props: ShapeProps,
    x: f64,
    y: f64,
    above: Option<LayerId>,
) -> Result<LayerId> {
    let id = doc.alloc_id();
    let name = match props.kind {
        crate::doc::ShapeKind::Rect => "Dikdörtgen",
        crate::doc::ShapeKind::RoundedRect => "Yuvarlatılmış dikdörtgen",
        crate::doc::ShapeKind::Circle => "Daire",
        crate::doc::ShapeKind::Ellipse => "Elips",
        crate::doc::ShapeKind::Triangle => "Üçgen",
        crate::doc::ShapeKind::Line => "Çizgi",
        crate::doc::ShapeKind::Arrow => "Ok",
    };
    let mut l = Layer::new(
        id,
        name,
        LayerKind::Shape {
            props: props.clone(),
            cache: None,
        },
    );
    l.transform = Transform::at(x, y, props.w as f64, props.h as f64);
    insert_above(doc, l, above)?;
    Ok(id)
}

fn reid(doc: &mut Document, l: &mut Layer) {
    l.id = doc.alloc_id();
    if let Some(ch) = l.children_mut() {
        let mut v = std::mem::take(ch);
        for c in v.iter_mut() {
            reid(doc, c);
        }
        *l.children_mut().unwrap() = v;
    }
}

pub fn duplicate(doc: &mut Document, id: LayerId) -> Result<LayerId> {
    let mut l = doc.find(id).ok_or(EkoError::NoLayer)?.clone();
    reid(doc, &mut l);
    l.name = format!("{} kopya", l.name);
    let nid = l.id;
    insert_above(doc, l, Some(id))?;
    Ok(nid)
}

pub fn delete(doc: &mut Document, ids: &[LayerId]) -> Result<()> {
    for &id in ids {
        if doc.effectively_locked(id) {
            return Err(EkoError::Locked(
                doc.find(id).map(|l| l.name.clone()).unwrap_or_default(),
            ));
        }
    }
    for &id in ids {
        doc.remove(id);
    }
    Ok(())
}

pub fn move_layer(
    doc: &mut Document,
    id: LayerId,
    parent: Option<LayerId>,
    index: usize,
) -> Result<()> {
    if let Some(p) = parent {
        if p == id || doc.is_descendant(p, id) {
            return Err(EkoError::Invalid("Grup kendi içine taşınamaz.".into()));
        }
        if !doc.find(p).map(|l| l.is_group()).unwrap_or(false) {
            return Err(EkoError::Invalid("Hedef bir grup değil.".into()));
        }
    }
    let (l, old) = doc.remove(id).ok_or(EkoError::NoLayer)?;
    let mut index = index;
    if old.parent == parent && old.index < index {
        index -= 1;
    }
    doc.insert(LayerPos { parent, index }, l)
}

/// Seçili katmanları gruplar. Katmanlar ilk katmanın üst öğesine taşınır,
/// grup en üstteki seçili katmanın yerine konur. Belge sırası korunur.
pub fn group(doc: &mut Document, ids: &[LayerId]) -> Result<LayerId> {
    if ids.is_empty() {
        return Err(EkoError::Invalid("Gruplanacak katman yok.".into()));
    }
    // belge sırasına göre (alttan üste) sırala, alt öğeleri seçili grupların içindekileri at
    let order = doc.all_ids_ordered();
    let mut sel: Vec<LayerId> = order.into_iter().filter(|i| ids.contains(i)).collect();
    let snapshot = sel.clone();
    sel.retain(|i| !snapshot.iter().any(|a| a != i && doc.is_descendant(*i, *a)));
    let parent = doc.position(*sel.last().unwrap()).and_then(|p| p.parent);
    let top_pos = doc.position(*sel.last().unwrap()).unwrap();
    let gid = doc.alloc_id();
    let n = sel.len();
    let mut children = Vec::with_capacity(n);
    let mut insert_index = top_pos.index + 1;
    for id in &sel {
        let (l, pos) = doc.remove(*id).ok_or(EkoError::NoLayer)?;
        if pos.parent == parent && pos.index < insert_index {
            insert_index -= 1;
        }
        children.push(l);
    }
    let g = Layer::new(
        gid,
        format!("Grup {}", gid),
        LayerKind::Group {
            children,
            expanded: true,
        },
    );
    doc.insert(
        LayerPos {
            parent,
            index: insert_index,
        },
        g,
    )?;
    Ok(gid)
}

pub fn ungroup(doc: &mut Document, gid: LayerId) -> Result<Vec<LayerId>> {
    let g = doc.find(gid).ok_or(EkoError::NoLayer)?;
    if !g.is_group() {
        return Err(EkoError::Invalid("Seçili katman bir grup değil.".into()));
    }
    let (g, pos) = doc.remove(gid).unwrap();
    let LayerKind::Group { children, .. } = g.kind else {
        unreachable!()
    };
    let ids: Vec<_> = children.iter().map(|c| c.id).collect();
    for (i, mut c) in children.into_iter().enumerate() {
        // grup opaklığı alt katmanlara aktarılır (yaklaşık)
        c.opacity *= g.opacity;
        doc.insert(
            LayerPos {
                parent: pos.parent,
                index: pos.index + i,
            },
            c,
        )?;
    }
    Ok(ids)
}

impl Document {
    /// Alttan üste, derinlik öncelikli sıra.
    pub fn all_ids_ordered(&self) -> Vec<LayerId> {
        self.all_ids()
    }
}

// ---------------------------------------------------------------- dönüşümler

/// Belgedeki tüm katmanları `m` (eski belge → yeni belge) ile dönüştürür ve
/// tuvali (nw, nh) yapar. Raster pikselleri değişmez (tahribatsız); yalnızca
/// grup maskeleri (belge uzayında) yeniden örneklenir.
pub fn transform_document(doc: &mut Document, m: &Affine, nw: u32, nh: u32) -> Result<()> {
    check_dims(nw, nh)?;
    fn rec(ls: &mut [Layer], m: &Affine, nw: u32, nh: u32) {
        for l in ls.iter_mut() {
            if l.is_group() {
                if let Some(mask) = &mut l.mask {
                    *mask = resample_doc_mask(mask, m, nw, nh);
                }
                rec(l.children_mut().unwrap(), m, nw, nh);
            } else {
                let (bw, bh) = l.box_size();
                let full = m.then_after(&l.transform.matrix(bw, bh));
                l.transform = decompose(&full, bw, bh);
            }
        }
    }
    rec(&mut doc.layers, m, nw, nh);
    doc.guides = map_guides(&doc.guides, m, nw, nh);
    doc.width = nw;
    doc.height = nh;
    Ok(())
}

/// Kılavuzları tuval dönüşümüyle birlikte taşır. Eksene hizalı dönüşümlerde
/// (kırpma, ölçekleme, tuval boyutu, aynalama, 90° döndürme) kılavuz korunur;
/// yeni tuvalin dışında kalanlar ve eksene hizalı olmayan dönüşümler atılır.
pub fn map_guides(guides: &[Guide], m: &Affine, nw: u32, nh: u32) -> Vec<Guide> {
    const EPS: f64 = 1e-9;
    let axis = m.b.abs() < EPS && m.c.abs() < EPS;
    let swap = m.a.abs() < EPS && m.d.abs() < EPS;
    guides
        .iter()
        .filter_map(|g| {
            let (horizontal, pos) = if axis {
                if g.horizontal {
                    (true, m.d * g.pos + m.f)
                } else {
                    (false, m.a * g.pos + m.e)
                }
            } else if swap {
                // x' = c·y + e, y' = b·x + f
                if g.horizontal {
                    (false, m.c * g.pos + m.e)
                } else {
                    (true, m.b * g.pos + m.f)
                }
            } else {
                return None;
            };
            let limit = if horizontal { nh } else { nw } as f64;
            (pos >= -1e-6 && pos <= limit + 1e-6).then_some(Guide { horizontal, pos })
        })
        .collect()
}

/// Kutu matrisini (döndürme + ölçek + öteleme) Transform'a ayrıştırır.
pub fn decompose(full: &Affine, bw: f64, bh: f64) -> Transform {
    let (cx, cy) = full.apply(bw / 2.0, bh / 2.0);
    let sx = (full.a * full.a + full.b * full.b).sqrt();
    let rot = full.b.atan2(full.a).to_degrees();
    let sy = if sx > 0.0 { full.det() / sx } else { 1.0 };
    let mut rot = rot;
    if rot.abs() < 1e-9 {
        rot = 0.0;
    }
    Transform {
        cx,
        cy,
        sx,
        sy,
        rotation: rot,
    }
}

fn resample_doc_mask(mask: &Mask, m: &Affine, nw: u32, nh: u32) -> Mask {
    let inv = m.invert().unwrap_or(Affine::IDENTITY);
    let mut out = vec![0u8; nw as usize * nh as usize];
    for y in 0..nh {
        for x in 0..nw {
            let (ox, oy) = inv.apply(x as f64 + 0.5, y as f64 + 0.5);
            out[(y * nw + x) as usize] = (mask_sample(mask, ox, oy) * 255.0).round() as u8;
        }
    }
    Mask {
        raster: Raster::from_buffer(nw, nh, 1, &out),
        x: 0,
        y: 0,
        enabled: mask.enabled,
        outside: mask.outside,
    }
}

/// Serbest kırpma: dikdörtgen (belge koordinatı) yeni tuval olur. Tuval
/// dışına taşan pikseller silinmez; katmanlar yalnızca kaydırılır.
pub fn crop(doc: &mut Document, r: RectF) -> Result<()> {
    let x = r.x.round();
    let y = r.y.round();
    let w = r.w.round().max(1.0) as u32;
    let h = r.h.round().max(1.0) as u32;
    transform_document(doc, &Affine::translate(-x, -y), w, h)
}

/// Kırpma çerçevesini hedef piksel ölçüsüne getirir (ör. 900 × 600).
/// Çerçeve, hedef oranında olmalıdır; değilse oranı koruyarak ortalanmış
/// en büyük alt çerçeve kullanılır — görsel asla esnetilmez.
pub fn crop_to_size(doc: &mut Document, r: RectF, tw: u32, th: u32) -> Result<()> {
    check_dims(tw, th)?;
    let (s, x0, y0) = fit_mapping(
        r.w,
        r.h,
        tw as f64,
        th as f64,
        FitMode::Cover,
        Anchor::Center,
    );
    let m = Affine::scale(s, s).then_after(&Affine::translate(-(r.x + x0), -(r.y + y0)));
    transform_document(doc, &m, tw, th)
}

/// Görsel boyutu: tüm içerik yeni ölçüye ölçeklenir.
pub fn resize_image(doc: &mut Document, w: u32, h: u32) -> Result<()> {
    let fx = w as f64 / doc.width as f64;
    let fy = h as f64 / doc.height as f64;
    transform_document(doc, &Affine::scale(fx, fy), w, h)
}

/// Tuval boyutu: içerik ölçeklenmez, referans noktasına göre yerleşir.
pub fn canvas_size(doc: &mut Document, w: u32, h: u32, anchor: Anchor) -> Result<()> {
    let (fx, fy) = anchor.factors();
    let dx = (w as f64 - doc.width as f64) * fx;
    let dy = (h as f64 - doc.height as f64) * fy;
    transform_document(doc, &Affine::translate(dx.round(), dy.round()), w, h)
}

/// Tuvali 90/180/270 derece saat yönünde döndürür.
pub fn rotate_canvas(doc: &mut Document, deg: i32) -> Result<()> {
    let (w, h) = (doc.width as f64, doc.height as f64);
    let deg = deg.rem_euclid(360);
    let (m, nw, nh) = match deg {
        90 => (
            Affine::translate(h, 0.0).then_after(&Affine::rotate_deg(90.0)),
            doc.height,
            doc.width,
        ),
        180 => (
            Affine::translate(w, h).then_after(&Affine::rotate_deg(180.0)),
            doc.width,
            doc.height,
        ),
        270 => (
            Affine::translate(0.0, w).then_after(&Affine::rotate_deg(270.0)),
            doc.height,
            doc.width,
        ),
        _ => return Ok(()),
    };
    // kayan nokta yuvarlama artıklarını temizle
    let m = Affine {
        a: m.a.round(),
        b: m.b.round(),
        c: m.c.round(),
        d: m.d.round(),
        e: m.e,
        f: m.f,
    };
    transform_document(doc, &m, nw, nh)
}

pub fn flip_canvas(doc: &mut Document, horizontal: bool) -> Result<()> {
    let (w, h) = (doc.width as f64, doc.height as f64);
    let m = if horizontal {
        Affine::translate(w, 0.0).then_after(&Affine::scale(-1.0, 1.0))
    } else {
        Affine::translate(0.0, h).then_after(&Affine::scale(1.0, -1.0))
    };
    transform_document(doc, &m, doc.width, doc.height)
}

/// Görüntüyü hedef ölçüye getirir: "Kırparak doldur" veya "Tamamını sığdır,
/// boşluk ekle". Esnetme yapılmaz. Sığdır modunda isteğe bağlı dolgu katmanı.
pub fn fit_to_size(
    doc: &mut Document,
    tw: u32,
    th: u32,
    mode: FitMode,
    anchor: Anchor,
    fill: Option<Rgba>,
) -> Result<()> {
    check_dims(tw, th)?;
    let (s, x0, y0) = fit_mapping(
        doc.width as f64,
        doc.height as f64,
        tw as f64,
        th as f64,
        mode,
        anchor,
    );
    let m = Affine::scale(s, s).then_after(&Affine::translate(-x0, -y0));
    transform_document(doc, &m, tw, th)?;
    if let (FitMode::Contain, Some(c)) = (mode, fill) {
        let id = doc.alloc_id();
        let mut l = Layer::new(
            id,
            "Boşluk dolgusu",
            LayerKind::Raster(Raster::new(tw, th, 4, &c.arr())),
        );
        l.transform = Transform::at(0.0, 0.0, tw as f64, th as f64);
        doc.layers.insert(0, l);
    }
    Ok(())
}

/// Katmanı (grup ise tüm alt katmanlarıyla) belgede öteler.
pub fn translate(l: &mut Layer, dx: f64, dy: f64) {
    match &mut l.kind {
        LayerKind::Group { children, .. } => {
            for c in children.iter_mut() {
                translate(c, dx, dy);
            }
            if let Some(m) = &mut l.mask {
                m.x += dx.round() as i64;
                m.y += dy.round() as i64;
            }
        }
        _ => {
            l.transform.cx += dx;
            l.transform.cy += dy;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Align {
    Left,
    HCenter,
    Right,
    Top,
    VCenter,
    Bottom,
}

/// Katmanları tuvale (tek katman) veya seçimin ortak sınırına göre hizalar.
pub fn align(doc: &mut Document, ids: &[LayerId], how: Align, to_canvas: bool) -> Result<()> {
    let bounds: Vec<(LayerId, RectF)> = ids
        .iter()
        .filter_map(|&i| doc.find(i).and_then(|l| l.bounds()).map(|b| (i, b)))
        .collect();
    if bounds.is_empty() {
        return Ok(());
    }
    let reference = if to_canvas || bounds.len() == 1 {
        RectF::new(0.0, 0.0, doc.width as f64, doc.height as f64)
    } else {
        bounds
            .iter()
            .skip(1)
            .fold(bounds[0].1, |a, (_, b)| a.union(b))
    };
    for (id, b) in bounds {
        if doc.effectively_locked(id) {
            continue;
        }
        let (dx, dy) = match how {
            Align::Left => (reference.x - b.x, 0.0),
            Align::HCenter => (reference.x + reference.w / 2.0 - (b.x + b.w / 2.0), 0.0),
            Align::Right => (reference.right() - b.right(), 0.0),
            Align::Top => (0.0, reference.y - b.y),
            Align::VCenter => (0.0, reference.y + reference.h / 2.0 - (b.y + b.h / 2.0)),
            Align::Bottom => (0.0, reference.bottom() - b.bottom()),
        };
        if let Some(l) = doc.find_mut(id) {
            translate(l, dx, dy);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- maskeler

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NewMask {
    RevealAll,
    HideAll,
    FromSelection,
}

/// Katman maskesi ekler. Maske katmanın yerel uzayındadır (katmanla birlikte
/// taşınır/döner); tuvali ve katman kutusunu kapsayacak büyüklükte oluşturulur.
pub fn add_mask(
    doc: &mut Document,
    id: LayerId,
    how: NewMask,
    sel: Option<&Selection>,
) -> Result<()> {
    let (dw, dh) = (doc.width as f64, doc.height as f64);
    let l = doc.find(id).ok_or(EkoError::NoLayer)?;
    if l.mask.is_some() {
        return Err(EkoError::Invalid("Katmanın zaten bir maskesi var.".into()));
    }
    let (rect, m) = if l.is_group() {
        (RectF::new(0.0, 0.0, dw, dh), Affine::IDENTITY)
    } else {
        let (bw, bh) = l.box_size();
        let m = l.matrix();
        let inv = m
            .invert()
            .ok_or_else(|| EkoError::Invalid("Dönüşüm tersinir değil.".into()))?;
        let canvas_local = RectF::new(0.0, 0.0, dw, dh).transformed_bounds(&inv);
        (RectF::new(0.0, 0.0, bw, bh).union(&canvas_local), m)
    };
    let x0 = rect.x.floor() as i64;
    let y0 = rect.y.floor() as i64;
    let mw = (rect.right().ceil() as i64 - x0).max(1) as u32;
    let mh = (rect.bottom().ceil() as i64 - y0).max(1) as u32;
    check_dims(mw, mh)?;
    let (fill, outside) = match how {
        NewMask::RevealAll => (255u8, 255u8),
        NewMask::HideAll => (0, 0),
        NewMask::FromSelection => (0, 0),
    };
    let mut raster = Raster::new(mw, mh, 1, &[fill]);
    if how == NewMask::FromSelection {
        let s = sel.ok_or_else(|| EkoError::Invalid("Aktif seçim yok.".into()))?;
        raster.map_all(|x, y, px| {
            let (dx, dy) = m.apply((x as i64 + x0) as f64 + 0.5, (y as i64 + y0) as f64 + 0.5);
            px[0] = s.at_f(dx, dy);
        });
    }
    let l = doc.find_mut(id).unwrap();
    l.mask = Some(Mask {
        raster,
        x: x0,
        y: y0,
        enabled: true,
        outside,
    });
    Ok(())
}

pub fn invert_mask(doc: &mut Document, id: LayerId) -> Result<()> {
    let l = doc.find_mut(id).ok_or(EkoError::NoLayer)?;
    let m = l
        .mask
        .as_mut()
        .ok_or_else(|| EkoError::Invalid("Katmanda maske yok.".into()))?;
    m.raster.map_all(|_, _, px| px[0] = 255 - px[0]);
    m.outside = 255 - m.outside;
    Ok(())
}

// ---------------------------------------------------------------- diğer

/// Seçili alanı (katmanın görünen hâli, maske dahil) yeni katmana kopyalar.
pub fn selection_to_layer(doc: &mut Document, id: LayerId, sel: &Selection) -> Result<LayerId> {
    let b = sel
        .bounds()
        .ok_or_else(|| EkoError::Invalid("Seçim boş.".into()))?;
    let full = render_layer_alone(doc, id).ok_or(EkoError::NoLayer)?;
    let (w, h) = (b.w as u32, b.h as u32);
    let mut out = vec![0u8; w as usize * h as usize * 4];
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let sx = b.x + x;
            let sy = b.y + y;
            let si = ((sy * doc.width as i64 + sx) * 4) as usize;
            let o = ((y * w as i64 + x) * 4) as usize;
            let s = sel.at(sx, sy) as u32;
            out[o..o + 3].copy_from_slice(&full[si..si + 3]);
            out[o + 3] = ((full[si + 3] as u32 * s + 127) / 255) as u8;
        }
    }
    let nid = doc.alloc_id();
    let name = format!(
        "{} (seçimden)",
        doc.find(id).map(|l| l.name.as_str()).unwrap_or("Katman")
    );
    let mut l = Layer::new(
        nid,
        name,
        LayerKind::Raster(Raster::from_buffer(w, h, 4, &out)),
    );
    l.transform = Transform::at(b.x as f64, b.y as f64, w as f64, h as f64);
    insert_above(doc, l, Some(id))?;
    Ok(nid)
}

/// Yazı/şekil katmanını piksel katmanına çevirir (açık rasterleştirme).
pub fn rasterize(doc: &mut Document, id: LayerId) -> Result<()> {
    let l = doc.find_mut(id).ok_or(EkoError::NoLayer)?;
    let cache: Arc<crate::doc::Rendered> = match &l.kind {
        LayerKind::Text { cache: Some(c), .. } | LayerKind::Shape { cache: Some(c), .. } => {
            c.clone()
        }
        LayerKind::Raster(_) => return Ok(()),
        _ => return Err(EkoError::Invalid("Bu katman rasterleştirilemez.".into())),
    };
    let old = l.matrix();
    let (rw, rh) = (cache.raster.w as f64, cache.raster.h as f64);
    let (cx, cy) = old.apply(cache.ox + rw / 2.0, cache.oy + rh / 2.0);
    l.transform.cx = cx;
    l.transform.cy = cy;
    if let Some(m) = &mut l.mask {
        m.x -= cache.ox.round() as i64;
        m.y -= cache.oy.round() as i64;
    }
    l.kind = LayerKind::Raster(cache.raster.clone());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_and_ungroup_keep_order() {
        let mut d = new_document(100, 100, Some(Rgba::WHITE)).unwrap();
        let a = add_empty_layer(&mut d, None).unwrap();
        let b = add_empty_layer(&mut d, None).unwrap();
        let c = add_empty_layer(&mut d, None).unwrap();
        let g = group(&mut d, &[c, a]).unwrap();
        let top: Vec<_> = d.layers.iter().map(|l| l.id).collect();
        assert_eq!(top, vec![1, b, g]);
        let kids: Vec<_> = d
            .find(g)
            .unwrap()
            .children()
            .unwrap()
            .iter()
            .map(|l| l.id)
            .collect();
        assert_eq!(kids, vec![a, c]);
        ungroup(&mut d, g).unwrap();
        let top: Vec<_> = d.layers.iter().map(|l| l.id).collect();
        assert_eq!(top, vec![1, b, a, c]);
    }

    #[test]
    fn move_into_self_rejected() {
        let mut d = new_document(10, 10, None).unwrap();
        let a = add_empty_layer(&mut d, None).unwrap();
        let g = group(&mut d, &[a]).unwrap();
        assert!(move_layer(&mut d, g, Some(g), 0).is_err());
    }

    #[test]
    fn canvas_rotate_keeps_content() {
        let mut d = new_document(40, 20, None).unwrap();
        let id = d.layers[0].id;
        if let LayerKind::Raster(r) = &mut d.find_mut(id).unwrap().kind {
            r.set(0, 0, &[255, 0, 0, 255]);
            r.touch();
        }
        rotate_canvas(&mut d, 90).unwrap();
        assert_eq!((d.width, d.height), (20, 40));
        // sol-üst piksel saat yönünde 90° sonra sağ-üste gelir
        let px = crate::render::pick(&d, 19.5, 0.5);
        assert_eq!(px, [255, 0, 0, 255]);
    }

    #[test]
    fn canvas_size_anchor() {
        let mut d = new_document(10, 10, Some(Rgba::BLACK)).unwrap();
        canvas_size(&mut d, 20, 10, Anchor::Right).unwrap();
        assert_eq!(crate::render::pick(&d, 2.0, 5.0)[3], 0);
        assert_eq!(crate::render::pick(&d, 15.0, 5.0), [0, 0, 0, 255]);
    }
}
