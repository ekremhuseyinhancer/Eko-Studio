//! Belge modeli. Belge verisi (bu modül), tuval görünümü (arayüzde) ve geçici
//! seçim durumu (`selection`) birbirinden ayrıdır.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::blend::BlendMode;
use crate::color::Rgba;
use crate::geom::{Affine, RectF, Transform};
use crate::raster::Raster;

pub type LayerId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shadow {
    pub color: Rgba,
    pub dx: f32,
    pub dy: f32,
    pub blur: f32,
}

impl Default for Shadow {
    fn default() -> Self {
        Shadow {
            color: Rgba::new(0, 0, 0, 160),
            dx: 4.0,
            dy: 4.0,
            blur: 6.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextProps {
    pub text: String,
    pub font_family: String,
    pub font_size: f32,
    pub color: Rgba,
    pub align: TextAlign,
    pub line_height: f32,
    pub bold: bool,
    pub italic: bool,
    pub shadow: Option<Shadow>,
}

impl Default for TextProps {
    fn default() -> Self {
        TextProps {
            text: "Yazı".into(),
            font_family: crate::text::FALLBACK_FAMILY.into(),
            font_size: 64.0,
            color: Rgba::BLACK,
            align: TextAlign::Left,
            line_height: 1.2,
            bold: false,
            italic: false,
            shadow: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShapeKind {
    Rect,
    RoundedRect,
    Circle,
    Ellipse,
    Triangle,
    Line,
    Arrow,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShapeProps {
    pub kind: ShapeKind,
    pub w: f32,
    pub h: f32,
    pub fill: Option<Rgba>,
    pub stroke: Option<Rgba>,
    pub stroke_width: f32,
    pub radius: f32,
    pub shadow: Option<Shadow>,
}

impl Default for ShapeProps {
    fn default() -> Self {
        ShapeProps {
            kind: ShapeKind::Rect,
            w: 200.0,
            h: 150.0,
            fill: Some(Rgba::new(59, 130, 246, 255)),
            stroke: None,
            stroke_width: 4.0,
            radius: 24.0,
            shadow: None,
        }
    }
}

/// Yazı/şekil katmanının rasterleştirilmiş önbelleği (kaydedilmez).
#[derive(Debug, Clone)]
pub struct Rendered {
    pub raster: Raster,
    /// Rasterın sol-üst köşesinin yerel kutu koordinatı (gölge/kenarlık taşabilir).
    pub ox: f64,
    pub oy: f64,
    pub box_w: f64,
    pub box_h: f64,
    pub warning: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Mask {
    /// Tek kanallı: 255 göster, 0 gizle.
    pub raster: Raster,
    /// Maske rasterının yerel (katman kutusu) koordinattaki sol-üst köşesi.
    pub x: i64,
    pub y: i64,
    pub enabled: bool,
    /// Maske alanı dışında kalan yerlerin değeri.
    pub outside: u8,
}

impl Mask {
    #[inline]
    pub fn value_at(&self, lx: i64, ly: i64) -> u8 {
        let mx = lx - self.x;
        let my = ly - self.y;
        if mx < 0 || my < 0 || mx >= self.raster.w as i64 || my >= self.raster.h as i64 {
            self.outside
        } else {
            self.raster.get1(mx as u32, my as u32)
        }
    }
}

#[derive(Debug, Clone)]
pub enum LayerKind {
    Raster(Raster),
    Text {
        props: TextProps,
        cache: Option<Arc<Rendered>>,
    },
    Shape {
        props: ShapeProps,
        cache: Option<Arc<Rendered>>,
    },
    Group {
        children: Vec<Layer>,
        expanded: bool,
    },
}

#[derive(Debug, Clone)]
pub struct Layer {
    pub id: LayerId,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: f32,
    pub blend: BlendMode,
    /// Kırpma maskesi: alttaki temel katmanın alfası içinde gösterilir.
    pub clip: bool,
    pub transform: Transform,
    pub mask: Option<Mask>,
    pub kind: LayerKind,
}

impl Layer {
    pub fn new(id: LayerId, name: impl Into<String>, kind: LayerKind) -> Layer {
        Layer {
            id,
            name: name.into(),
            visible: true,
            locked: false,
            opacity: 1.0,
            blend: BlendMode::Normal,
            clip: false,
            transform: Transform::default(),
            mask: None,
            kind,
        }
    }

    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            LayerKind::Raster(_) => "raster",
            LayerKind::Text { .. } => "text",
            LayerKind::Shape { .. } => "shape",
            LayerKind::Group { .. } => "group",
        }
    }

    pub fn is_group(&self) -> bool {
        matches!(self.kind, LayerKind::Group { .. })
    }

    /// Yerel kutu boyutu (dönüşüm merkezi bu kutunun ortasıdır).
    pub fn box_size(&self) -> (f64, f64) {
        match &self.kind {
            LayerKind::Raster(r) => (r.w as f64, r.h as f64),
            LayerKind::Text { cache, .. } | LayerKind::Shape { cache, .. } => cache
                .as_ref()
                .map(|c| (c.box_w, c.box_h))
                .unwrap_or((1.0, 1.0)),
            LayerKind::Group { .. } => (0.0, 0.0),
        }
    }

    /// Yerel → belge matrisi (gruplar için birim).
    pub fn matrix(&self) -> Affine {
        if self.is_group() {
            return Affine::IDENTITY;
        }
        let (w, h) = self.box_size();
        self.transform.matrix(w, h)
    }

    /// İçeriğin (rasterın) yerel koordinatlardaki sınırları.
    pub fn content_rect_local(&self) -> Option<RectF> {
        match &self.kind {
            LayerKind::Raster(r) => Some(RectF::new(0.0, 0.0, r.w as f64, r.h as f64)),
            LayerKind::Text { cache, .. } | LayerKind::Shape { cache, .. } => cache
                .as_ref()
                .map(|c| RectF::new(c.ox, c.oy, c.raster.w as f64, c.raster.h as f64)),
            LayerKind::Group { .. } => None,
        }
    }

    /// Belgede eksen hizalı sınırlar (kutu temel alınır).
    pub fn bounds(&self) -> Option<RectF> {
        match &self.kind {
            LayerKind::Group { children, .. } => {
                let mut acc: Option<RectF> = None;
                for c in children {
                    if let Some(b) = c.bounds() {
                        acc = Some(match acc {
                            Some(a) => a.union(&b),
                            None => b,
                        });
                    }
                }
                acc
            }
            _ => {
                let (w, h) = self.box_size();
                Some(RectF::new(0.0, 0.0, w, h).transformed_bounds(&self.matrix()))
            }
        }
    }

    pub fn children(&self) -> Option<&Vec<Layer>> {
        match &self.kind {
            LayerKind::Group { children, .. } => Some(children),
            _ => None,
        }
    }
    pub fn children_mut(&mut self) -> Option<&mut Vec<Layer>> {
        match &mut self.kind {
            LayerKind::Group { children, .. } => Some(children),
            _ => None,
        }
    }

    /// Bu katman veya bir üst grubu kilitli mi kontrolü için yardımcı.
    pub fn visit<'a>(&'a self, f: &mut dyn FnMut(&'a Layer)) {
        f(self);
        if let Some(ch) = self.children() {
            for c in ch {
                c.visit(f);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Document {
    pub id: String,
    pub width: u32,
    pub height: u32,
    /// Alttan üste sıralı katmanlar.
    pub layers: Vec<Layer>,
    pub next_id: LayerId,
    /// Kullanıcı kılavuz çizgileri (belge pikseli cinsinden). Çıktıya girmez.
    pub guides: Vec<Guide>,
}

/// Cetvelden çekilen kılavuz çizgisi. `horizontal` ise `pos` bir y değeridir,
/// değilse x değeridir.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Guide {
    pub horizontal: bool,
    pub pos: f64,
}

/// Bir belgede tutulabilecek en fazla kılavuz sayısı.
pub const MAX_GUIDES: usize = 500;

/// Katmanın ağaçtaki konumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerPos {
    pub parent: Option<LayerId>,
    pub index: usize,
}

impl Document {
    pub fn new(width: u32, height: u32) -> Document {
        Document {
            id: uuid::Uuid::new_v4().to_string(),
            width,
            height,
            layers: Vec::new(),
            next_id: 1,
            guides: Vec::new(),
        }
    }

    pub fn alloc_id(&mut self) -> LayerId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn find(&self, id: LayerId) -> Option<&Layer> {
        fn rec(ls: &[Layer], id: LayerId) -> Option<&Layer> {
            for l in ls {
                if l.id == id {
                    return Some(l);
                }
                if let Some(ch) = l.children() {
                    if let Some(f) = rec(ch, id) {
                        return Some(f);
                    }
                }
            }
            None
        }
        rec(&self.layers, id)
    }

    pub fn find_mut(&mut self, id: LayerId) -> Option<&mut Layer> {
        fn rec(ls: &mut [Layer], id: LayerId) -> Option<&mut Layer> {
            for l in ls.iter_mut() {
                if l.id == id {
                    return Some(l);
                }
                if let Some(ch) = l.children_mut() {
                    if let Some(f) = rec(ch, id) {
                        return Some(f);
                    }
                }
            }
            None
        }
        rec(&mut self.layers, id)
    }

    pub fn position(&self, id: LayerId) -> Option<LayerPos> {
        fn rec(ls: &[Layer], parent: Option<LayerId>, id: LayerId) -> Option<LayerPos> {
            for (i, l) in ls.iter().enumerate() {
                if l.id == id {
                    return Some(LayerPos { parent, index: i });
                }
                if let Some(ch) = l.children() {
                    if let Some(p) = rec(ch, Some(l.id), id) {
                        return Some(p);
                    }
                }
            }
            None
        }
        rec(&self.layers, None, id)
    }

    pub fn siblings_mut(&mut self, parent: Option<LayerId>) -> Option<&mut Vec<Layer>> {
        match parent {
            None => Some(&mut self.layers),
            Some(p) => self.find_mut(p)?.children_mut(),
        }
    }

    pub fn siblings(&self, parent: Option<LayerId>) -> Option<&Vec<Layer>> {
        match parent {
            None => Some(&self.layers),
            Some(p) => self.find(p)?.children(),
        }
    }

    pub fn remove(&mut self, id: LayerId) -> Option<(Layer, LayerPos)> {
        let pos = self.position(id)?;
        let sib = self.siblings_mut(pos.parent)?;
        Some((sib.remove(pos.index), pos))
    }

    pub fn insert(&mut self, pos: LayerPos, layer: Layer) -> crate::Result<()> {
        let sib = self
            .siblings_mut(pos.parent)
            .ok_or_else(|| crate::EkoError::Invalid("Hedef grup bulunamadı.".into()))?;
        let idx = pos.index.min(sib.len());
        sib.insert(idx, layer);
        Ok(())
    }

    /// `id` katmanı `ancestor`ın altında mı?
    pub fn is_descendant(&self, id: LayerId, ancestor: LayerId) -> bool {
        let mut cur = self.position(id).and_then(|p| p.parent);
        while let Some(p) = cur {
            if p == ancestor {
                return true;
            }
            cur = self.position(p).and_then(|q| q.parent);
        }
        false
    }

    /// Katman kendisi ya da bir üst grubu nedeniyle kilitli mi?
    pub fn effectively_locked(&self, id: LayerId) -> bool {
        let mut cur = Some(id);
        while let Some(c) = cur {
            match self.find(c) {
                Some(l) if l.locked => return true,
                Some(_) => cur = self.position(c).and_then(|p| p.parent),
                None => return false,
            }
        }
        false
    }

    pub fn all_ids(&self) -> Vec<LayerId> {
        let mut v = Vec::new();
        for l in &self.layers {
            l.visit(&mut |x| v.push(x.id));
        }
        v
    }

    pub fn layer_count(&self) -> usize {
        self.all_ids().len()
    }
}
