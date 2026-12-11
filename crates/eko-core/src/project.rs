//! `.ekostudio` proje biçimi (sürüm 1).
//!
//! ZIP arşivi:
//! - `manifest.json`: biçim adı, sürüm, belge ayarları ve katman ağacı
//!   (yazı/şekil özellikleri, dönüşümler, maskeler, gruplar, karışım modları)
//! - `assets/layer-<id>.png`: raster katman pikselleri (kayıpsız RGBA)
//! - `assets/mask-<id>.png`: maske pikselleri (kayıpsız 8 bit gri)
//! - `preview.png`: küçük önizleme
//!
//! Tüm görsel varlıklar arşivin içindedir; özgün dosya konumlarına bağımlılık
//! yoktur. Her varlığın SHA-256 özeti manifestte tutulur ve açılışta doğrulanır.
//! Kayıt atomiktir (geçici dosya + yeniden adlandırma).

use std::io::{Cursor, Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::blend::BlendMode;
use crate::doc::{Document, Guide, Layer, LayerKind, Mask, ShapeProps, TextProps, MAX_GUIDES};
use crate::geom::Transform;
use crate::limits::check_dims;
use crate::raster::Raster;
use crate::{EkoError, Result};

pub const FORMAT_NAME: &str = "ekostudio";
pub const FORMAT_VERSION: u32 = 1;
pub const EXTENSION: &str = "ekostudio";

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format: String,
    version: u32,
    app: String,
    document: DocRecord,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DocRecord {
    id: String,
    width: u32,
    height: u32,
    next_id: u64,
    layers: Vec<LayerRecord>,
    /// Sürüm 1 içinde sonradan eklendi; eski dosyalarda yoktur.
    #[serde(default)]
    guides: Vec<Guide>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AssetRef {
    path: String,
    width: u32,
    height: u32,
    sha256: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MaskRecord {
    asset: AssetRef,
    x: i64,
    y: i64,
    enabled: bool,
    outside: u8,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum KindRecord {
    Raster {
        asset: AssetRef,
    },
    Text {
        props: TextProps,
    },
    Shape {
        props: ShapeProps,
    },
    Group {
        children: Vec<LayerRecord>,
        expanded: bool,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LayerRecord {
    id: u64,
    name: String,
    visible: bool,
    locked: bool,
    opacity: f32,
    blend: BlendMode,
    clip: bool,
    transform: Transform,
    mask: Option<MaskRecord>,
    kind: KindRecord,
}

fn sha_hex(b: &[u8]) -> String {
    let d = Sha256::digest(b);
    d.iter().map(|x| format!("{x:02x}")).collect()
}

fn png_bytes(r: &Raster) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, r.w, r.h);
        enc.set_color(if r.ch == 4 {
            png::ColorType::Rgba
        } else {
            png::ColorType::Grayscale
        });
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut w = enc
            .write_header()
            .map_err(|e| EkoError::Encode(e.to_string()))?;
        w.write_image_data(&r.to_buffer())
            .map_err(|e| EkoError::Encode(e.to_string()))?;
    }
    Ok(out)
}

struct Writer<'a> {
    zip: zip::ZipWriter<Cursor<&'a mut Vec<u8>>>,
}

impl Writer<'_> {
    fn add(&mut self, path: &str, data: &[u8], compress: bool) -> Result<()> {
        let opts = zip::write::SimpleFileOptions::default().compression_method(if compress {
            zip::CompressionMethod::Deflated
        } else {
            zip::CompressionMethod::Stored
        });
        self.zip
            .start_file(path, opts)
            .map_err(|e| EkoError::Project(e.to_string()))?;
        self.zip.write_all(data)?;
        Ok(())
    }

    fn asset(&mut self, path: String, r: &Raster) -> Result<AssetRef> {
        let b = png_bytes(r)?;
        let sha = sha_hex(&b);
        self.add(&path, &b, false)?;
        Ok(AssetRef {
            path,
            width: r.w,
            height: r.h,
            sha256: sha,
        })
    }

    fn layer(&mut self, l: &Layer) -> Result<LayerRecord> {
        let mask = match &l.mask {
            Some(m) => Some(MaskRecord {
                asset: self.asset(format!("assets/mask-{}.png", l.id), &m.raster)?,
                x: m.x,
                y: m.y,
                enabled: m.enabled,
                outside: m.outside,
            }),
            None => None,
        };
        let kind = match &l.kind {
            LayerKind::Raster(r) => KindRecord::Raster {
                asset: self.asset(format!("assets/layer-{}.png", l.id), r)?,
            },
            LayerKind::Text { props, .. } => KindRecord::Text {
                props: props.clone(),
            },
            LayerKind::Shape { props, .. } => KindRecord::Shape {
                props: props.clone(),
            },
            LayerKind::Group { children, expanded } => KindRecord::Group {
                children: children
                    .iter()
                    .map(|c| self.layer(c))
                    .collect::<Result<_>>()?,
                expanded: *expanded,
            },
        };
        Ok(LayerRecord {
            id: l.id,
            name: l.name.clone(),
            visible: l.visible,
            locked: l.locked,
            opacity: l.opacity,
            blend: l.blend,
            clip: l.clip,
            transform: l.transform,
            mask,
            kind,
        })
    }
}

/// Projeyi bellekte ZIP olarak üretir.
pub fn to_bytes(doc: &Document, preview_png: Option<&[u8]>) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    {
        let mut w = Writer {
            zip: zip::ZipWriter::new(Cursor::new(&mut buf)),
        };
        let layers = doc
            .layers
            .iter()
            .map(|l| w.layer(l))
            .collect::<Result<Vec<_>>>()?;
        let manifest = Manifest {
            format: FORMAT_NAME.into(),
            version: FORMAT_VERSION,
            app: format!("Eko Studio {}", env!("CARGO_PKG_VERSION")),
            document: DocRecord {
                id: doc.id.clone(),
                width: doc.width,
                height: doc.height,
                next_id: doc.next_id,
                layers,
                guides: doc.guides.clone(),
            },
        };
        let json =
            serde_json::to_vec_pretty(&manifest).map_err(|e| EkoError::Project(e.to_string()))?;
        w.add("manifest.json", &json, true)?;
        if let Some(p) = preview_png {
            w.add("preview.png", p, false)?;
        }
        w.zip
            .finish()
            .map_err(|e| EkoError::Project(e.to_string()))?;
    }
    Ok(buf)
}

/// Atomik kayıt.
pub fn save(doc: &Document, path: &Path, preview_png: Option<&[u8]>) -> Result<()> {
    let bytes = to_bytes(doc, preview_png)?;
    crate::export::write_atomic(path, &bytes)
}

fn read_entry(z: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str, max: u64) -> Result<Vec<u8>> {
    let mut f = z
        .by_name(name)
        .map_err(|_| EkoError::Project(format!("Arşivde eksik dosya: {name}")))?;
    if f.size() > max {
        return Err(EkoError::TooLarge(format!("{name} çok büyük")));
    }
    let mut v = Vec::with_capacity(f.size() as usize);
    f.read_to_end(&mut v)?;
    Ok(v)
}

fn load_asset(z: &mut zip::ZipArchive<Cursor<&[u8]>>, a: &AssetRef, ch: u8) -> Result<Raster> {
    check_dims(a.width, a.height)?;
    let b = read_entry(z, &a.path, 4 * 1024 * 1024 * 1024)?;
    if sha_hex(&b) != a.sha256 {
        return Err(EkoError::Project(format!(
            "{} bozuk (özet uyuşmuyor).",
            a.path
        )));
    }
    let dec = png::Decoder::new(Cursor::new(&b));
    let mut r = dec
        .read_info()
        .map_err(|e| EkoError::Project(format!("{}: {e}", a.path)))?;
    let info = r.info();
    if info.width != a.width || info.height != a.height || info.bit_depth != png::BitDepth::Eight {
        return Err(EkoError::Project(format!(
            "{}: beklenmeyen ölçü/biçim",
            a.path
        )));
    }
    let want = if ch == 4 {
        png::ColorType::Rgba
    } else {
        png::ColorType::Grayscale
    };
    if info.color_type != want {
        return Err(EkoError::Project(format!(
            "{}: beklenmeyen renk tipi",
            a.path
        )));
    }
    let mut data = vec![
        0u8;
        r.output_buffer_size()
            .ok_or_else(|| EkoError::Project("PNG boyutu hesaplanamadı".into()))?
    ];
    let fi = r
        .next_frame(&mut data)
        .map_err(|e| EkoError::Project(format!("{}: {e}", a.path)))?;
    data.truncate(fi.buffer_size());
    Ok(Raster::from_buffer(a.width, a.height, ch, &data))
}

fn rebuild(z: &mut zip::ZipArchive<Cursor<&[u8]>>, r: LayerRecord, depth: usize) -> Result<Layer> {
    if depth > 64 {
        return Err(EkoError::Project("Grup derinliği çok fazla.".into()));
    }
    let kind = match r.kind {
        KindRecord::Raster { asset } => LayerKind::Raster(load_asset(z, &asset, 4)?),
        KindRecord::Text { props } => LayerKind::Text { props, cache: None },
        KindRecord::Shape { props } => LayerKind::Shape { props, cache: None },
        KindRecord::Group { children, expanded } => LayerKind::Group {
            children: children
                .into_iter()
                .map(|c| rebuild(z, c, depth + 1))
                .collect::<Result<_>>()?,
            expanded,
        },
    };
    let mask = match r.mask {
        Some(m) => Some(Mask {
            raster: load_asset(z, &m.asset, 1)?,
            x: m.x,
            y: m.y,
            enabled: m.enabled,
            outside: m.outside,
        }),
        None => None,
    };
    if !r.transform.is_finite() {
        return Err(EkoError::Project(format!(
            "“{}” katmanının dönüşümü geçersiz.",
            r.name
        )));
    }
    Ok(Layer {
        id: r.id,
        name: r.name,
        visible: r.visible,
        locked: r.locked,
        opacity: r.opacity.clamp(0.0, 1.0),
        blend: r.blend,
        clip: r.clip,
        transform: r.transform,
        mask,
        kind,
    })
}

pub fn from_bytes(bytes: &[u8]) -> Result<Document> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| EkoError::Project(format!("Geçerli bir Eko Studio projesi değil: {e}")))?;
    let mj = read_entry(&mut z, "manifest.json", 64 * 1024 * 1024)?;
    let m: Manifest = serde_json::from_slice(&mj)
        .map_err(|e| EkoError::Project(format!("manifest.json okunamadı: {e}")))?;
    if m.format != FORMAT_NAME {
        return Err(EkoError::Project(
            "Bu dosya bir Eko Studio projesi değil.".into(),
        ));
    }
    if m.version > FORMAT_VERSION {
        return Err(EkoError::Project(format!(
            "Proje daha yeni bir sürümle kaydedilmiş (biçim {}); bu sürüm en fazla {} açabilir.",
            m.version, FORMAT_VERSION
        )));
    }
    check_dims(m.document.width, m.document.height)?;
    let layers = m
        .document
        .layers
        .into_iter()
        .map(|l| rebuild(&mut z, l, 0))
        .collect::<Result<Vec<_>>>()?;
    let mut doc = Document {
        id: m.document.id,
        width: m.document.width,
        height: m.document.height,
        layers,
        next_id: m.document.next_id,
        guides: m
            .document
            .guides
            .into_iter()
            .filter(|g| g.pos.is_finite())
            .take(MAX_GUIDES)
            .collect(),
    };
    let max_id = doc.all_ids().into_iter().max().unwrap_or(0);
    doc.next_id = doc.next_id.max(max_id + 1);
    Ok(doc)
}

pub fn load(path: &Path) -> Result<Document> {
    let bytes = std::fs::read(path)?;
    from_bytes(&bytes)
}
