//! Uygulama oturumu: açık belge, geri alma geçmişi, geçici seçim, süren
//! fırça hareketi ve ayar önizlemesi. Tauri komutları bu API'yi sarar;
//! tüm davranış burada, arayüzden bağımsız olarak test edilir.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::adjust::{apply_raster, AdjustParams};
use crate::blend::BlendMode;
use crate::color::Rgba;
use crate::doc::{Document, Guide, Layer, LayerId, LayerKind, ShapeProps, TextProps, MAX_GUIDES};
use crate::export::{render_output, OutputSize};
use crate::geom::{Affine, Anchor, FitMode, RectF, RectI, Transform};
use crate::history::History;
use crate::import::Decoded;
use crate::ops;
use crate::paint::{BrushParams, PaintTarget, StrokeState};
use crate::raster::Raster;
use crate::render::{self, RenderOpts, View};
use crate::selection::{self, SelMode, Selection};
use crate::{EkoError, Result};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaskDto {
    pub enabled: bool,
    pub rev: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerDto {
    pub id: LayerId,
    pub name: String,
    pub kind: &'static str,
    pub visible: bool,
    pub locked: bool,
    pub effective_locked: bool,
    pub opacity: f32,
    pub blend: BlendMode,
    pub clip: bool,
    pub transform: Transform,
    pub box_w: f64,
    pub box_h: f64,
    pub bounds: Option<RectF>,
    pub mask: Option<MaskDto>,
    pub rev: u64,
    pub text: Option<TextProps>,
    pub shape: Option<ShapeProps>,
    pub warning: Option<String>,
    pub children: Option<Vec<LayerDto>>,
    pub expanded: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocState {
    pub open: bool,
    pub doc_id: String,
    pub width: u32,
    pub height: u32,
    pub title: String,
    pub path: Option<String>,
    pub dirty: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
    /// En üstteki katman listenin başında (paneldeki sırayla).
    pub layers: Vec<LayerDto>,
    pub selection: Option<RectI>,
    pub stroke_active: bool,
    pub adjust_preview: Option<LayerId>,
    pub warnings: Vec<String>,
    pub guides: Vec<Guide>,
    pub change: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LayerPatch {
    pub name: Option<String>,
    pub visible: Option<bool>,
    pub locked: Option<bool>,
    pub opacity: Option<f32>,
    pub blend: Option<BlendMode>,
    pub clip: Option<bool>,
    pub mask_enabled: Option<bool>,
    pub expanded: Option<bool>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SelShape {
    Rect,
    Ellipse,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum MaskOp {
    Invert,
    Delete,
    Enable,
    Disable,
}

struct ActiveStroke {
    layer: LayerId,
    target: PaintTarget,
    state: StrokeState,
    before: Document,
}

struct AdjustPreview {
    layer: LayerId,
    params: AdjustParams,
    overrides: HashMap<LayerId, Raster>,
}

#[derive(Default)]
pub struct Session {
    doc: Option<Document>,
    history: History,
    selection: Option<Selection>,
    stroke: Option<ActiveStroke>,
    adjust: Option<AdjustPreview>,
    pub path: Option<PathBuf>,
    counter: u64,
    saved_counter: u64,
    /// İlk açılan görselin dosya boyutu (sıkıştırma karşılaştırması için).
    pub source_file_size: Option<u64>,
    /// Görselden açılan (henüz proje olarak kaydedilmemiş) belgenin adı.
    display_name: Option<String>,
    warnings: Vec<String>,
}

fn locked_err(doc: &Document, id: LayerId) -> EkoError {
    EkoError::Locked(format!(
        "“{}” kilitli. Düzenlemek için kilidi açın.",
        doc.find(id).map(|l| l.name.as_str()).unwrap_or("?")
    ))
}

impl Session {
    pub fn new() -> Session {
        Session::default()
    }

    pub fn doc(&self) -> Result<&Document> {
        self.doc
            .as_ref()
            .ok_or_else(|| EkoError::Invalid("Açık belge yok.".into()))
    }

    pub fn is_dirty(&self) -> bool {
        self.doc.is_some() && self.counter != self.saved_counter
    }

    pub fn change_counter(&self) -> u64 {
        self.counter
    }

    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    /// Belge değişikliği: hata olursa belge eski hâline döner.
    fn edit<R>(
        &mut self,
        label: &str,
        key: Option<&str>,
        f: impl FnOnce(&mut Document) -> Result<R>,
    ) -> Result<R> {
        self.finish_pending();
        let before = self.doc()?.clone();
        let doc = self.doc.as_mut().unwrap();
        match f(doc) {
            Ok(r) => {
                refresh_caches(doc);
                self.history.record(label, before, key);
                self.counter += 1;
                // tuval ölçüsü değiştiyse seçim geçersizleşir
                if let Some(s) = &self.selection {
                    let d = self.doc.as_ref().unwrap();
                    if s.w != d.width || s.h != d.height {
                        self.selection = None;
                    }
                }
                Ok(r)
            }
            Err(e) => {
                self.doc = Some(before);
                Err(e)
            }
        }
    }

    /// Süren fırça/ayar işlemleri başka bir işlemden önce sonlandırılır.
    fn finish_pending(&mut self) {
        if self.stroke.is_some() {
            let _ = self.stroke_end();
        }
        self.adjust = None;
    }

    fn check_unlocked(&self, id: LayerId) -> Result<()> {
        let d = self.doc()?;
        if d.find(id).is_none() {
            return Err(EkoError::NoLayer);
        }
        if d.effectively_locked(id) {
            return Err(locked_err(d, id));
        }
        Ok(())
    }

    fn reset_with(&mut self, doc: Document, path: Option<PathBuf>) {
        self.doc = Some(doc);
        self.history.clear();
        self.selection = None;
        self.stroke = None;
        self.adjust = None;
        self.path = path;
        self.display_name = None;
        self.counter += 1;
        refresh_caches(self.doc.as_mut().unwrap());
    }

    // ------------------------------------------------------------ belge

    pub fn new_document(&mut self, w: u32, h: u32, background: Option<Rgba>) -> Result<()> {
        let doc = ops::new_document(w, h, background)?;
        self.reset_with(doc, None);
        self.saved_counter = self.counter.wrapping_sub(1); // yeni belge kaydedilmemiş
        self.source_file_size = None;
        Ok(())
    }

    /// Görseli yeni belge olarak açar (belge ölçüsü = görsel ölçüsü).
    pub fn open_image(&mut self, d: Decoded, name: &str, file_size: Option<u64>) -> Result<()> {
        let mut doc = Document::new(d.width, d.height);
        let id = ops::add_image_layer(&mut doc, name, d.width, d.height, &d.rgba, None)?;
        doc.find_mut(id).unwrap().transform =
            Transform::at(0.0, 0.0, d.width as f64, d.height as f64);
        self.reset_with(doc, None);
        self.display_name = Some(name.to_string());
        self.saved_counter = self.counter.wrapping_sub(1);
        self.source_file_size = file_size;
        self.warnings.extend(d.warnings);
        Ok(())
    }

    /// Görseli açık belgeye yeni katman olarak ekler (yoksa yeni belge açar).
    pub fn import_image(
        &mut self,
        d: Decoded,
        name: &str,
        above: Option<LayerId>,
        file_size: Option<u64>,
    ) -> Result<LayerId> {
        if self.doc.is_none() {
            self.open_image(d, name, file_size)?;
            return Ok(self.doc()?.layers[0].id);
        }
        let warnings = d.warnings.clone();
        let id = self.edit("Görsel ekle", None, |doc| {
            ops::add_image_layer(doc, name, d.width, d.height, &d.rgba, above)
        })?;
        self.warnings.extend(warnings);
        Ok(id)
    }

    pub fn open_project(&mut self, path: &Path) -> Result<()> {
        let doc = crate::project::load(path)?;
        self.reset_with(doc, Some(path.to_path_buf()));
        self.saved_counter = self.counter;
        self.source_file_size = None;
        Ok(())
    }

    /// Arka planda okunmuş projeyi oturuma yükler.
    pub fn open_loaded(&mut self, doc: Document, path: PathBuf) {
        self.reset_with(doc, Some(path));
        self.saved_counter = self.counter;
        self.source_file_size = None;
    }

    /// Kayıt (arka planda) başarıyla tamamlandığında çağrılır.
    pub fn mark_saved(&mut self, path: &Path) {
        self.path = Some(path.to_path_buf());
        self.saved_counter = self.counter;
        self.history.seal();
    }

    /// Kurtarma kaydından açar: dosya yolu bilinmez, değişmiş sayılır.
    pub fn open_recovery(&mut self, path: &Path, original: Option<PathBuf>) -> Result<()> {
        let doc = crate::project::load(path)?;
        self.reset_with(doc, original);
        self.saved_counter = self.counter.wrapping_sub(1);
        Ok(())
    }

    /// Kurtarma kaydından (bellekteki baytlardan) açar; değişmiş sayılır.
    pub fn open_recovery_bytes(&mut self, bytes: &[u8], original: Option<PathBuf>) -> Result<()> {
        let doc = crate::project::from_bytes(bytes)?;
        self.reset_with(doc, original);
        self.saved_counter = self.counter.wrapping_sub(1);
        Ok(())
    }

    pub fn project_bytes(&mut self) -> Result<Vec<u8>> {
        self.finish_pending();
        let doc = self.doc()?;
        let preview = self.preview_png(256).ok();
        crate::project::to_bytes(doc, preview.as_deref())
    }

    fn preview_png(&self, max: u32) -> Result<Vec<u8>> {
        let d = self.doc()?;
        let s = (max as f64 / d.width.max(d.height) as f64).min(1.0);
        let w = ((d.width as f64 * s).round() as u32).max(1);
        let h = ((d.height as f64 * s).round() as u32).max(1);
        let px = render::render_rgba8(
            d,
            View {
                out_w: w,
                out_h: h,
                x0: 0.0,
                y0: 0.0,
                scale: s,
            },
            &RenderOpts::default(),
        );
        crate::export::encode_png(w, h, &px, 0)
    }

    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        let bytes = self.project_bytes()?;
        crate::export::write_atomic(path, &bytes)?;
        self.path = Some(path.to_path_buf());
        self.saved_counter = self.counter;
        self.history.seal();
        Ok(())
    }

    pub fn close(&mut self) {
        self.doc = None;
        self.history.clear();
        self.selection = None;
        self.stroke = None;
        self.adjust = None;
        self.path = None;
        self.counter += 1;
        self.saved_counter = self.counter;
    }

    pub fn undo(&mut self) -> Result<bool> {
        self.finish_pending();
        let cur = self.doc()?.clone();
        match self.history.undo(cur) {
            Some((d, _)) => {
                self.doc = Some(d);
                self.counter += 1;
                self.fix_selection();
                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn redo(&mut self) -> Result<bool> {
        self.finish_pending();
        let cur = self.doc()?.clone();
        match self.history.redo(cur) {
            Some((d, _)) => {
                self.doc = Some(d);
                self.counter += 1;
                self.fix_selection();
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn fix_selection(&mut self) {
        if let (Some(s), Some(d)) = (&self.selection, &self.doc) {
            if s.w != d.width || s.h != d.height {
                self.selection = None;
            }
        }
    }

    pub fn seal_history(&mut self) {
        self.history.seal();
    }

    // ------------------------------------------------------------ durum

    pub fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }

    pub fn state(&mut self) -> DocState {
        let warnings = self.take_warnings();
        let Some(doc) = &self.doc else {
            return DocState {
                open: false,
                doc_id: String::new(),
                width: 0,
                height: 0,
                title: "Eko Studio".into(),
                path: None,
                dirty: false,
                can_undo: false,
                can_redo: false,
                undo_label: None,
                redo_label: None,
                layers: vec![],
                selection: None,
                stroke_active: false,
                adjust_preview: None,
                warnings,
                guides: vec![],
                change: self.counter,
            };
        };
        fn dto(doc: &Document, l: &Layer) -> LayerDto {
            let (bw, bh) = l.box_size();
            let (rev, text, shape, warning) = match &l.kind {
                LayerKind::Raster(r) => (r.rev, None, None, None),
                LayerKind::Text { props, cache } => (
                    cache.as_ref().map(|c| c.raster.rev).unwrap_or(0),
                    Some(props.clone()),
                    None,
                    cache.as_ref().and_then(|c| c.warning.clone()),
                ),
                LayerKind::Shape { props, cache } => (
                    cache.as_ref().map(|c| c.raster.rev).unwrap_or(0),
                    None,
                    Some(props.clone()),
                    None,
                ),
                LayerKind::Group { .. } => (0, None, None, None),
            };
            LayerDto {
                id: l.id,
                name: l.name.clone(),
                kind: l.kind_name(),
                visible: l.visible,
                locked: l.locked,
                effective_locked: doc.effectively_locked(l.id),
                opacity: l.opacity,
                blend: l.blend,
                clip: l.clip,
                transform: l.transform,
                box_w: bw,
                box_h: bh,
                bounds: l.bounds(),
                mask: l.mask.as_ref().map(|m| MaskDto {
                    enabled: m.enabled,
                    rev: m.raster.rev,
                }),
                rev,
                text,
                shape,
                warning,
                children: l
                    .children()
                    .map(|ch| ch.iter().rev().map(|c| dto(doc, c)).collect()),
                expanded: matches!(l.kind, LayerKind::Group { expanded: true, .. }),
            }
        }
        DocState {
            open: true,
            doc_id: doc.id.clone(),
            width: doc.width,
            height: doc.height,
            title: self
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().to_string())
                .or_else(|| self.display_name.clone())
                .unwrap_or_else(|| "Adsız".into()),
            path: self.path.as_ref().map(|p| p.to_string_lossy().to_string()),
            dirty: self.counter != self.saved_counter,
            can_undo: self.history.can_undo() || self.stroke.is_some(),
            can_redo: self.history.can_redo(),
            undo_label: self.history.undo_label().map(str::to_string),
            redo_label: self.history.redo_label().map(str::to_string),
            layers: doc.layers.iter().rev().map(|l| dto(doc, l)).collect(),
            selection: self.selection.as_ref().and_then(|s| s.bounds()),
            stroke_active: self.stroke.is_some(),
            adjust_preview: self.adjust.as_ref().map(|a| a.layer),
            warnings,
            guides: doc.guides.clone(),
            change: self.counter,
        }
    }

    // ------------------------------------------------------------ render

    pub fn render(&self, view: View) -> Result<Vec<u8>> {
        let doc = self.doc()?;
        let opts = RenderOpts {
            overrides: self.adjust.as_ref().map(|a| &a.overrides),
            ..Default::default()
        };
        Ok(render::render_rgba8(doc, view, &opts))
    }

    /// Seçim maskesinin görünümdeki örneklemesi (piksel başına 1 bayt).
    pub fn render_selection(&self, view: View) -> Result<Vec<u8>> {
        let mut out = vec![0u8; view.out_w as usize * view.out_h as usize];
        if let Some(s) = &self.selection {
            for j in 0..view.out_h {
                for i in 0..view.out_w {
                    let x = view.x0 + (i as f64 + 0.5) / view.scale;
                    let y = view.y0 + (j as f64 + 0.5) / view.scale;
                    out[(j * view.out_w + i) as usize] = s.at_f(x, y);
                }
            }
        }
        Ok(out)
    }

    pub fn thumbnail(&self, id: LayerId, size: u32, of_mask: bool) -> Result<(u32, u32, Vec<u8>)> {
        render::thumbnail(self.doc()?, id, size, of_mask).ok_or(EkoError::NoLayer)
    }

    pub fn pick_color(&self, x: f64, y: f64, layer: Option<LayerId>) -> Result<Rgba> {
        let doc = self.doc()?;
        let px = match layer {
            Some(id) => {
                let mut tmp = doc.clone();
                let l = doc.find(id).ok_or(EkoError::NoLayer)?.clone();
                tmp.layers = vec![l];
                tmp.layers[0].visible = true;
                render::pick(&tmp, x, y)
            }
            None => render::pick(doc, x, y),
        };
        Ok(Rgba::new(px[0], px[1], px[2], px[3]))
    }

    pub fn render_output(&self, size: &OutputSize) -> Result<(u32, u32, Vec<u8>)> {
        render_output(self.doc()?, size)
    }

    // ------------------------------------------------------------ katmanlar

    pub fn add_empty_layer(&mut self, above: Option<LayerId>) -> Result<LayerId> {
        self.edit("Yeni katman", None, |d| ops::add_empty_layer(d, above))
    }

    pub fn add_text(
        &mut self,
        props: TextProps,
        x: f64,
        y: f64,
        above: Option<LayerId>,
    ) -> Result<LayerId> {
        self.edit("Yazı ekle", None, |d| {
            let id = ops::add_text_layer(d, props, x, y, above)?;
            refresh_caches(d);
            let l = d.find_mut(id).unwrap();
            let (bw, bh) = l.box_size();
            l.transform.cx = x + bw / 2.0;
            l.transform.cy = y + bh / 2.0;
            Ok(id)
        })
    }

    pub fn add_shape(
        &mut self,
        props: ShapeProps,
        x: f64,
        y: f64,
        above: Option<LayerId>,
    ) -> Result<LayerId> {
        self.edit("Şekil ekle", None, |d| {
            ops::add_shape_layer(d, props, x, y, above)
        })
    }

    /// Şekli (x, y) sol-üst köşeli kutuya yerleştirip merkez etrafında döndürür.
    pub fn add_shape_rotated(
        &mut self,
        props: ShapeProps,
        x: f64,
        y: f64,
        rotation: f64,
        above: Option<LayerId>,
    ) -> Result<LayerId> {
        if !rotation.is_finite() {
            return Err(EkoError::Invalid("Geçersiz açı.".into()));
        }
        self.edit("Şekil ekle", None, |d| {
            let id = ops::add_shape_layer(d, props, x, y, above)?;
            d.find_mut(id).unwrap().transform.rotation = rotation;
            Ok(id)
        })
    }

    pub fn duplicate(&mut self, ids: &[LayerId]) -> Result<Vec<LayerId>> {
        self.edit("Katmanı çoğalt", None, |d| {
            ids.iter().map(|&i| ops::duplicate(d, i)).collect()
        })
    }

    pub fn delete(&mut self, ids: &[LayerId]) -> Result<()> {
        self.edit("Katmanı sil", None, |d| ops::delete(d, ids))
    }

    /// Katmanı taşır. `index_from_top`: hedef kardeş listesinde (taşınan katman
    /// hariç) üstten sayılan konum — arayüz listesi üstten alta sıralıdır.
    pub fn move_layer(
        &mut self,
        id: LayerId,
        parent: Option<LayerId>,
        index_from_top: usize,
    ) -> Result<()> {
        self.edit("Katman sırası", None, |d| {
            if let Some(p) = parent {
                if p == id || d.is_descendant(p, id) {
                    return Err(EkoError::Invalid("Grup kendi içine taşınamaz.".into()));
                }
                if !d.find(p).map(|l| l.is_group()).unwrap_or(false) {
                    return Err(EkoError::Invalid("Hedef bir grup değil.".into()));
                }
            }
            let (l, _) = d.remove(id).ok_or(EkoError::NoLayer)?;
            let len = d.siblings(parent).map(|s| s.len()).unwrap_or(0);
            let index = len - index_from_top.min(len);
            d.insert(crate::doc::LayerPos { parent, index }, l)
        })
    }

    /// Katmanı bir adım yukarı/aşağı taşır (aynı üst öğe içinde).
    pub fn step_layer(&mut self, id: LayerId, up: bool) -> Result<()> {
        self.edit("Katman sırası", None, |d| {
            let pos = d.position(id).ok_or(EkoError::NoLayer)?;
            let sib = d.siblings_mut(pos.parent).unwrap();
            if up && pos.index + 1 < sib.len() {
                sib.swap(pos.index, pos.index + 1);
            } else if !up && pos.index > 0 {
                sib.swap(pos.index, pos.index - 1);
            }
            Ok(())
        })
    }

    pub fn group(&mut self, ids: &[LayerId]) -> Result<LayerId> {
        self.edit("Grupla", None, |d| ops::group(d, ids))
    }

    pub fn ungroup(&mut self, id: LayerId) -> Result<Vec<LayerId>> {
        self.edit("Grubu çöz", None, |d| ops::ungroup(d, id))
    }

    pub fn patch_layer(&mut self, id: LayerId, p: LayerPatch, key: Option<&str>) -> Result<()> {
        let needs_unlock = p.opacity.is_some()
            || p.blend.is_some()
            || p.clip.is_some()
            || p.mask_enabled.is_some();
        if needs_unlock {
            self.check_unlocked(id)?;
        }
        let label = if p.visible.is_some() {
            "Görünürlük"
        } else if p.locked.is_some() {
            "Kilit"
        } else if p.name.is_some() {
            "Yeniden adlandır"
        } else if p.opacity.is_some() {
            "Opaklık"
        } else if p.blend.is_some() {
            "Karışım modu"
        } else if p.clip.is_some() {
            "Kırpma maskesi"
        } else if p.mask_enabled.is_some() {
            "Maske etkin"
        } else {
            "Katman özellikleri"
        };
        self.edit(label, key, |d| {
            let l = d.find_mut(id).ok_or(EkoError::NoLayer)?;
            if let Some(v) = p.name {
                let v = v.trim().to_string();
                if !v.is_empty() {
                    l.name = v;
                }
            }
            if let Some(v) = p.visible {
                l.visible = v;
            }
            if let Some(v) = p.locked {
                l.locked = v;
            }
            if let Some(v) = p.opacity {
                l.opacity = v.clamp(0.0, 1.0);
            }
            if let Some(v) = p.blend {
                l.blend = v;
            }
            if let Some(v) = p.clip {
                l.clip = v;
            }
            if let Some(v) = p.mask_enabled {
                if let Some(m) = &mut l.mask {
                    m.enabled = v;
                }
            }
            if let (Some(v), LayerKind::Group { expanded, .. }) = (p.expanded, &mut l.kind) {
                *expanded = v;
            }
            Ok(())
        })
    }

    pub fn set_transform(&mut self, id: LayerId, t: Transform, key: Option<&str>) -> Result<()> {
        self.check_unlocked(id)?;
        if !t.is_finite() {
            return Err(EkoError::Invalid("Geçersiz dönüşüm değeri.".into()));
        }
        self.edit("Dönüştür", key, |d| {
            let l = d.find_mut(id).ok_or(EkoError::NoLayer)?;
            if l.is_group() {
                return Err(EkoError::Invalid(
                    "Grup doğrudan dönüştürülemez; taşımayı kullanın.".into(),
                ));
            }
            l.transform = t;
            Ok(())
        })
    }

    /// Şekil katmanında ölçeği geometriye aktarır (kenarlık kalınlığı korunur).
    pub fn bake_shape_scale(&mut self, id: LayerId, key: Option<&str>) -> Result<()> {
        let is_scaled_shape = matches!(self.doc()?.find(id), Some(l) if matches!(l.kind, LayerKind::Shape{..}) && ((l.transform.sx.abs() - 1.0).abs() > 1e-9 || (l.transform.sy.abs() - 1.0).abs() > 1e-9));
        if !is_scaled_shape {
            return Ok(());
        }
        self.check_unlocked(id)?;
        self.edit("Dönüştür", key, |d| {
            let l = d.find_mut(id).unwrap();
            let (sx, sy) = (l.transform.sx, l.transform.sy);
            if let LayerKind::Shape { props, cache } = &mut l.kind {
                props.w = (props.w as f64 * sx.abs()).max(1.0) as f32;
                props.h = (props.h as f64 * sy.abs()).max(1.0) as f32;
                *cache = None;
            }
            l.transform.sx = sx.signum();
            l.transform.sy = sy.signum();
            Ok(())
        })
    }

    /// Kılavuz listesinin tamamını değiştirir (ekle/taşı/sil/temizle tek
    /// geri alınabilir adım; `key` sürüklemeleri birleştirir).
    pub fn set_guides(&mut self, guides: Vec<Guide>, key: Option<&str>) -> Result<()> {
        if guides.len() > MAX_GUIDES {
            return Err(EkoError::Invalid(format!(
                "En fazla {MAX_GUIDES} kılavuz eklenebilir."
            )));
        }
        let (w, h) = {
            let d = self.doc()?;
            (d.width as f64, d.height as f64)
        };
        let mut clean = Vec::with_capacity(guides.len());
        for g in guides {
            let limit = if g.horizontal { h } else { w };
            if !g.pos.is_finite() || g.pos < 0.0 || g.pos > limit {
                return Err(EkoError::Invalid("Kılavuz tuvalin dışında.".into()));
            }
            // yarım piksele yuvarla: ekranda net, sayısal girişte tutarlı
            clean.push(Guide {
                horizontal: g.horizontal,
                pos: (g.pos * 2.0).round() / 2.0,
            });
        }
        if self.doc()?.guides == clean {
            return Ok(());
        }
        self.edit("Kılavuzlar", key, |d| {
            d.guides = clean;
            Ok(())
        })
    }

    pub fn translate(
        &mut self,
        ids: &[LayerId],
        dx: f64,
        dy: f64,
        key: Option<&str>,
    ) -> Result<()> {
        for &id in ids {
            self.check_unlocked(id)?;
        }
        self.edit("Taşı", key, |d| {
            // iç içe seçimlerde iki kez taşımayı önle
            let top: Vec<_> = ids
                .iter()
                .copied()
                .filter(|&i| !ids.iter().any(|&a| a != i && d.is_descendant(i, a)))
                .collect();
            for id in top {
                let l = d.find_mut(id).ok_or(EkoError::NoLayer)?;
                ops::translate(l, dx, dy);
            }
            Ok(())
        })
    }

    pub fn align(&mut self, ids: &[LayerId], how: ops::Align, to_canvas: bool) -> Result<()> {
        self.edit("Hizala", None, |d| ops::align(d, ids, how, to_canvas))
    }

    /// Yazı özelliklerini günceller; döndürülmemiş yazıda sol-üst köşe sabit kalır.
    pub fn set_text(&mut self, id: LayerId, props: TextProps, key: Option<&str>) -> Result<()> {
        self.check_unlocked(id)?;
        self.edit("Yazıyı düzenle", key, |d| {
            let l = d.find_mut(id).ok_or(EkoError::NoLayer)?;
            let (ow, oh) = l.box_size();
            let LayerKind::Text { props: p, cache } = &mut l.kind else {
                return Err(EkoError::Invalid("Katman bir yazı katmanı değil.".into()));
            };
            *p = props;
            *cache = None;
            let r = crate::text::engine().lock().unwrap().rasterize(p);
            let (nw, nh) = (r.box_w, r.box_h);
            *cache = Some(Arc::new(r));
            // sol-üst köşeyi koru: merkezi yerel kaymayla ötele
            let ddx = (nw - ow) / 2.0;
            let ddy = (nh - oh) / 2.0;
            let lin = Affine::rotate_deg(l.transform.rotation)
                .then_after(&Affine::scale(l.transform.sx, l.transform.sy));
            let (mx, my) = lin.apply(ddx, ddy);
            l.transform.cx += mx;
            l.transform.cy += my;
            Ok(())
        })
    }

    pub fn set_shape(&mut self, id: LayerId, props: ShapeProps, key: Option<&str>) -> Result<()> {
        self.check_unlocked(id)?;
        self.edit("Şekli düzenle", key, |d| {
            let l = d.find_mut(id).ok_or(EkoError::NoLayer)?;
            let LayerKind::Shape { props: p, cache } = &mut l.kind else {
                return Err(EkoError::Invalid("Katman bir şekil katmanı değil.".into()));
            };
            *p = props;
            *cache = None;
            Ok(())
        })
    }

    pub fn rasterize_layer(&mut self, id: LayerId) -> Result<()> {
        self.check_unlocked(id)?;
        self.edit("Rasterleştir", None, |d| ops::rasterize(d, id))
    }

    // ------------------------------------------------------------ maskeler

    pub fn add_mask(&mut self, id: LayerId, how: ops::NewMask) -> Result<()> {
        self.check_unlocked(id)?;
        let sel = self.selection.clone();
        let label = if how == ops::NewMask::FromSelection {
            "Seçimden maske"
        } else {
            "Maske ekle"
        };
        self.edit(label, None, |d| ops::add_mask(d, id, how, sel.as_ref()))
    }

    pub fn mask_op(&mut self, id: LayerId, op: MaskOp) -> Result<()> {
        self.check_unlocked(id)?;
        let label = match op {
            MaskOp::Invert => "Maskeyi ters çevir",
            MaskOp::Delete => "Maskeyi kaldır",
            MaskOp::Enable => "Maskeyi etkinleştir",
            MaskOp::Disable => "Maskeyi devre dışı bırak",
        };
        self.edit(label, None, |d| {
            let l = d.find_mut(id).ok_or(EkoError::NoLayer)?;
            if l.mask.is_none() {
                return Err(EkoError::Invalid("Katmanda maske yok.".into()));
            }
            match op {
                MaskOp::Invert => ops::invert_mask(d, id),
                MaskOp::Delete => {
                    l.mask = None;
                    Ok(())
                }
                MaskOp::Enable | MaskOp::Disable => {
                    l.mask.as_mut().unwrap().enabled = op == MaskOp::Enable;
                    Ok(())
                }
            }
        })
    }

    // ------------------------------------------------------------ seçim

    fn apply_selection(&mut self, cov: Vec<u8>, mode: SelMode) -> Result<()> {
        let d = self.doc()?;
        self.selection = selection::combine(self.selection.as_ref(), d.width, d.height, cov, mode);
        Ok(())
    }

    pub fn select_shape(&mut self, shape: SelShape, r: RectF, mode: SelMode) -> Result<()> {
        let d = self.doc()?;
        let cov = match shape {
            SelShape::Rect => selection::rect(d.width, d.height, r.x, r.y, r.w, r.h),
            SelShape::Ellipse => selection::ellipse(d.width, d.height, r.x, r.y, r.w, r.h),
        };
        self.apply_selection(cov, mode)
    }

    pub fn select_lasso(&mut self, pts: &[(f64, f64)], mode: SelMode) -> Result<()> {
        let d = self.doc()?;
        let cov = selection::polygon(d.width, d.height, pts);
        self.apply_selection(cov, mode)
    }

    /// Sihirli değnek; `layer` verilirse yalnızca o katmanın pikselleri örneklenir.
    pub fn select_wand(
        &mut self,
        x: f64,
        y: f64,
        tolerance: u8,
        contiguous: bool,
        layer: Option<LayerId>,
        mode: SelMode,
    ) -> Result<()> {
        let d = self.doc()?;
        let img = match layer {
            Some(id) => render::render_layer_alone(d, id).ok_or(EkoError::NoLayer)?,
            None => render::flatten(d),
        };
        if x < 0.0 || y < 0.0 || x >= d.width as f64 || y >= d.height as f64 {
            return Ok(());
        }
        let cov = selection::magic_wand(
            &img, d.width, d.height, x as u32, y as u32, tolerance, contiguous,
        );
        self.apply_selection(cov, mode)
    }

    pub fn select_all(&mut self) -> Result<()> {
        let d = self.doc()?;
        self.selection = Some(Selection::all(d.width, d.height));
        Ok(())
    }

    pub fn deselect(&mut self) {
        self.selection = None;
    }

    pub fn invert_selection(&mut self) -> Result<()> {
        let (w, h) = (self.doc()?.width, self.doc()?.height);
        match &mut self.selection {
            Some(s) => {
                s.invert();
                if s.is_empty() {
                    self.selection = None;
                }
            }
            None => self.selection = Some(Selection::all(w, h)),
        }
        Ok(())
    }

    pub fn feather_selection(&mut self, radius: f32) -> Result<()> {
        if let Some(s) = &mut self.selection {
            s.feather(radius.clamp(0.0, 250.0));
            if s.is_empty() {
                self.selection = None;
            }
        }
        Ok(())
    }

    pub fn selection_to_layer(&mut self, id: LayerId) -> Result<LayerId> {
        let sel = self
            .selection
            .clone()
            .ok_or_else(|| EkoError::Invalid("Aktif seçim yok.".into()))?;
        self.edit("Seçimi yeni katmana kopyala", None, |d| {
            ops::selection_to_layer(d, id, &sel)
        })
    }

    // ------------------------------------------------------------ fırça

    pub fn stroke_begin(
        &mut self,
        id: LayerId,
        target: PaintTarget,
        params: BrushParams,
    ) -> Result<()> {
        self.finish_pending();
        self.check_unlocked(id)?;
        let doc = self.doc()?;
        let l = doc.find(id).ok_or(EkoError::NoLayer)?;
        let (orig, to_target) = match target {
            PaintTarget::Pixels => match &l.kind {
                LayerKind::Raster(r) => (r.clone(), l.matrix().invert().ok_or_else(|| EkoError::Invalid("Dönüşüm tersinir değil.".into()))?),
                LayerKind::Group { .. } => return Err(EkoError::Invalid("Gruba doğrudan boyanamaz; bir katman seçin.".into())),
                _ => {
                    return Err(EkoError::Invalid(
                        "Yazı ve şekil katmanlarında piksel düzenlemek için önce Katman › Rasterleştir komutunu kullanın.".into(),
                    ))
                }
            },
            PaintTarget::Mask => {
                let m = l.mask.as_ref().ok_or_else(|| EkoError::Invalid("Katmanda maske yok.".into()))?;
                let inv = l.matrix().invert().ok_or_else(|| EkoError::Invalid("Dönüşüm tersinir değil.".into()))?;
                (m.raster.clone(), Affine::translate(-(m.x as f64), -(m.y as f64)).then_after(&inv))
            }
        };
        let state = StrokeState::new(params, target, orig, to_target)
            .ok_or_else(|| EkoError::Invalid("Fırça başlatılamadı.".into()))?;
        let before = doc.clone();
        self.stroke = Some(ActiveStroke {
            layer: id,
            target,
            state,
            before,
        });
        Ok(())
    }

    pub fn stroke_points(&mut self, pts: &[(f64, f64)]) -> Result<()> {
        let Some(st) = self.stroke.as_mut() else {
            return Err(EkoError::Invalid("Süren fırça hareketi yok.".into()));
        };
        let doc = self.doc.as_mut().unwrap();
        let l = doc.find_mut(st.layer).ok_or(EkoError::NoLayer)?;
        let target = match st.target {
            PaintTarget::Pixels => match &mut l.kind {
                LayerKind::Raster(r) => r,
                _ => return Err(EkoError::NoLayer),
            },
            PaintTarget::Mask => &mut l.mask.as_mut().ok_or(EkoError::NoLayer)?.raster,
        };
        st.state.add_points(pts, target, self.selection.as_ref());
        Ok(())
    }

    pub fn stroke_end(&mut self) -> Result<()> {
        if let Some(st) = self.stroke.take() {
            if st.state.touched {
                let label = match (st.target, st.state.params.erase) {
                    (PaintTarget::Pixels, false) => "Fırça",
                    (PaintTarget::Pixels, true) => "Silgi",
                    (PaintTarget::Mask, _) => "Maske boyama",
                };
                self.history.record(label, st.before, None);
                self.counter += 1;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------ ayarlar

    pub fn adjust_preview(&mut self, id: LayerId, params: AdjustParams) -> Result<()> {
        self.check_unlocked(id)?;
        if self.stroke.is_some() {
            self.stroke_end()?;
        }
        let d = self.doc()?;
        let l = d.find(id).ok_or(EkoError::NoLayer)?;
        let LayerKind::Raster(r) = &l.kind else {
            return Err(EkoError::Invalid(
                "Ayarlar piksel katmanlarına uygulanır. Yazı/şekil için önce rasterleştirin."
                    .into(),
            ));
        };
        let adjusted = apply_raster(r, &params);
        let mut overrides = HashMap::new();
        overrides.insert(id, adjusted);
        self.adjust = Some(AdjustPreview {
            layer: id,
            params,
            overrides,
        });
        Ok(())
    }

    pub fn adjust_cancel(&mut self) {
        self.adjust = None;
    }

    pub fn adjust_apply(&mut self) -> Result<()> {
        let Some(a) = self.adjust.take() else {
            return Err(EkoError::Invalid("Önizlenen ayar yok.".into()));
        };
        if a.params.is_identity() {
            return Ok(());
        }
        let raster = a.overrides.get(&a.layer).cloned().unwrap();
        let id = a.layer;
        self.edit("Görsel ayarı", None, |d| {
            let l = d.find_mut(id).ok_or(EkoError::NoLayer)?;
            l.kind = LayerKind::Raster(raster);
            Ok(())
        })
    }

    // ------------------------------------------------------------ görüntü

    pub fn crop(&mut self, r: RectF, target: Option<(u32, u32)>) -> Result<()> {
        if r.w < 1.0 || r.h < 1.0 {
            return Err(EkoError::Invalid("Kırpma alanı çok küçük.".into()));
        }
        // Tüm tuvali aynı ölçüye "kırpmak" hiçbir şeyi değiştirmez: yeniden
        // örnekleme, geçmiş kaydı ya da kaydedilmemiş işareti üretme.
        {
            let d = self.doc()?;
            let (dw, dh) = (d.width as f64, d.height as f64);
            let full =
                r.x.round() == 0.0 && r.y.round() == 0.0 && r.w.round() == dw && r.h.round() == dh;
            let same = target.is_none_or(|(w, h)| w == d.width && h == d.height);
            if full && same {
                return Ok(());
            }
        }
        match target {
            Some((w, h)) => self.edit("Kırp", None, |d| ops::crop_to_size(d, r, w, h)),
            None => self.edit("Kırp", None, |d| ops::crop(d, r)),
        }
    }

    pub fn resize_image(&mut self, w: u32, h: u32) -> Result<()> {
        if self.same_size(w, h)? {
            return Ok(());
        }
        self.edit("Görsel boyutu", None, |d| ops::resize_image(d, w, h))
    }

    /// Belge zaten bu ölçüdeyse boyut işlemleri hiçbir şey yapmaz.
    fn same_size(&self, w: u32, h: u32) -> Result<bool> {
        let d = self.doc()?;
        Ok(d.width == w && d.height == h)
    }

    pub fn canvas_size(&mut self, w: u32, h: u32, anchor: Anchor) -> Result<()> {
        if self.same_size(w, h)? {
            return Ok(());
        }
        self.edit("Tuval boyutu", None, |d| ops::canvas_size(d, w, h, anchor))
    }

    pub fn rotate_canvas(&mut self, deg: i32) -> Result<()> {
        self.edit("Tuvali döndür", None, |d| ops::rotate_canvas(d, deg))
    }

    pub fn flip_canvas(&mut self, horizontal: bool) -> Result<()> {
        self.edit("Tuvali aynala", None, |d| ops::flip_canvas(d, horizontal))
    }

    pub fn fit_to_size(
        &mut self,
        w: u32,
        h: u32,
        mode: FitMode,
        anchor: Anchor,
        fill: Option<Rgba>,
    ) -> Result<()> {
        // Zaten hedef ölçüdeyse kırpılacak ya da boşluk eklenecek bir şey yok.
        if self.same_size(w, h)? {
            return Ok(());
        }
        self.edit("Hedef ölçüye getir", None, |d| {
            ops::fit_to_size(d, w, h, mode, anchor, fill)
        })
    }
}

/// Önbelleği olmayan yazı/şekil katmanlarını rasterleştirir.
pub fn refresh_caches(doc: &mut Document) {
    fn rec(ls: &mut [Layer]) {
        for l in ls.iter_mut() {
            match &mut l.kind {
                LayerKind::Text { props, cache } if cache.is_none() => {
                    *cache = Some(Arc::new(
                        crate::text::engine().lock().unwrap().rasterize(props),
                    ));
                }
                LayerKind::Shape { props, cache } if cache.is_none() => {
                    *cache = Some(Arc::new(crate::shape::rasterize(props)));
                }
                LayerKind::Group { children, .. } => rec(children),
                _ => {}
            }
        }
    }
    rec(&mut doc.layers);
}
