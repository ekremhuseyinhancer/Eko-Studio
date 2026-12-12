//! Düz görsel çıktısı ("Normal kaydet"). Katmanlı proje kaydından tamamen
//! ayrıdır: belge düzleştirilir, isteğe bağlı çıktı ölçüsüne getirilir ve
//! seçilen biçimde kodlanır. Belge değişmez.

use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::doc::Document;
use crate::geom::{fit_mapping, Anchor, FitMode};
use crate::limits::check_dims;
use crate::render::{render_rgba8, RenderOpts, View};
use crate::{EkoError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
}

impl ImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
        }
    }
    pub fn from_path(p: &std::path::Path) -> Option<ImageFormat> {
        match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" => Some(ImageFormat::Png),
            "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
            "webp" => Some(ImageFormat::Webp),
            _ => None,
        }
    }
}

/// Çıktı ölçüsü. Belge (tuval) ölçüsünden bağımsızdır ve belgeyi değiştirmez.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum OutputSize {
    /// Belge ölçüsünde.
    #[default]
    Document,
    /// Hedef ölçü; esnetme yapılmaz.
    Custom {
        width: u32,
        height: u32,
        fit: FitMode,
        #[serde(default = "center")]
        anchor: Anchor,
        /// "Sığdır" modunda boşluk rengi (yoksa şeffaf).
        #[serde(default)]
        padding: Option<Rgba>,
    },
    /// Oranı koruyarak yüzde ölçek.
    Percent { percent: f64 },
}

fn center() -> Anchor {
    Anchor::Center
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EncodeOptions {
    /// JPEG kalitesi 1..100 (libjpeg ölçeği).
    pub jpeg_quality: u8,
    /// JPEG şeffaflık desteklemez: şeffaf alanların doldurulacağı renk.
    pub jpeg_background: Rgba,
    /// WebP kalitesi 0..100 (libwebp ölçeği; JPEG ile aynı anlama gelmez).
    pub webp_quality: f32,
    pub webp_lossless: bool,
    /// PNG kayıpsız sıkıştırma düzeyi 0..6 (oxipng ön ayarı).
    pub png_level: u8,
}

impl Default for EncodeOptions {
    fn default() -> Self {
        EncodeOptions {
            jpeg_quality: 90,
            jpeg_background: Rgba::WHITE,
            webp_quality: 90.0,
            webp_lossless: false,
            png_level: 2,
        }
    }
}

/// Çıktı ölçüsünü hesaplar.
pub fn output_dims(doc: &Document, size: &OutputSize) -> Result<(u32, u32)> {
    let (w, h) = match *size {
        OutputSize::Document => (doc.width, doc.height),
        OutputSize::Custom { width, height, .. } => (width, height),
        OutputSize::Percent { percent } => {
            if !(percent.is_finite() && percent > 0.0) {
                return Err(EkoError::Invalid("Yüzde 0'dan büyük olmalı.".into()));
            }
            (
                ((doc.width as f64 * percent / 100.0).round() as u32).max(1),
                ((doc.height as f64 * percent / 100.0).round() as u32).max(1),
            )
        }
    };
    check_dims(w, h)?;
    Ok((w, h))
}

/// Belgeyi istenen çıktı ölçüsünde düz RGBA8 olarak üretir.
pub fn render_output(doc: &Document, size: &OutputSize) -> Result<(u32, u32, Vec<u8>)> {
    let (tw, th) = output_dims(doc, size)?;
    let (fit, anchor, padding) = match *size {
        OutputSize::Custom {
            fit,
            anchor,
            padding,
            ..
        } => (fit, anchor, padding),
        _ => (FitMode::Cover, Anchor::Center, None),
    };
    let (dw, dh) = (doc.width as f64, doc.height as f64);
    // Hedef ölçü belge ölçüsüyle aynıysa (ör. 900 × 600 → 900 × 600) ölçekleme
    // yoktur; belge ölçüsünde olduğu gibi birebir üretilir.
    let same = tw == doc.width && th == doc.height;
    let view = if same || matches!(size, OutputSize::Document) {
        View::full(doc)
    } else if let OutputSize::Percent { .. } = size {
        // oran korunur; olası 1 px yuvarlama farkı için x ölçeği esas
        let s = tw as f64 / dw;
        View {
            out_w: tw,
            out_h: th,
            x0: 0.0,
            y0: 0.0,
            scale: s,
        }
    } else {
        let (s, x0, y0) = fit_mapping(dw, dh, tw as f64, th as f64, fit, anchor);
        View {
            out_w: tw,
            out_h: th,
            x0,
            y0,
            scale: s,
        }
    };
    let mut rgba = render_rgba8(doc, view, &RenderOpts::default());
    if let Some(pad) = padding {
        flatten_onto(&mut rgba, pad);
    }
    Ok((tw, th, rgba))
}

/// Şeffaf alanları verilen arka plan rengiyle doldurur (kaynak-üstü).
pub fn flatten_onto(rgba: &mut [u8], bg: Rgba) {
    let ba = bg.a as f32 / 255.0;
    for px in rgba.as_chunks_mut::<4>().0.iter_mut() {
        let a = px[3] as f32 / 255.0;
        let oa = a + ba * (1.0 - a);
        if oa <= 0.0 {
            continue;
        }
        let b = [bg.r, bg.g, bg.b];
        for k in 0..3 {
            px[k] = ((px[k] as f32 * a + b[k] as f32 * ba * (1.0 - a)) / oa).round() as u8;
        }
        px[3] = (oa * 255.0).round() as u8;
    }
}

pub fn encode_jpeg(w: u32, h: u32, rgba: &[u8], quality: u8, bg: Rgba) -> Result<Vec<u8>> {
    let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
    let opaque_bg = Rgba { a: 255, ..bg };
    for px in rgba.as_chunks::<4>().0.iter() {
        let a = px[3] as f32 / 255.0;
        let b = [opaque_bg.r, opaque_bg.g, opaque_bg.b];
        for k in 0..3 {
            rgb.push((px[k] as f32 * a + b[k] as f32 * (1.0 - a)).round() as u8);
        }
    }
    let mut out = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut out, quality.clamp(1, 100));
    enc.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
    // Not: jpeg-encoder 0.7.1 optimize Huffman tabloları bazı girdilerde hatalı
    // çıktı üretiyor (renk kayması); standart tablolar kullanılıyor.
    enc.set_optimized_huffman_tables(false);
    if w > u16::MAX as u32 || h > u16::MAX as u32 {
        return Err(EkoError::Encode(
            "JPEG en fazla 65535 px kenar destekler.".into(),
        ));
    }
    enc.encode(&rgb, w as u16, h as u16, jpeg_encoder::ColorType::Rgb)
        .map_err(|e| EkoError::Encode(e.to_string()))?;
    Ok(out)
}

pub fn encode_webp(w: u32, h: u32, rgba: &[u8], quality: f32, lossless: bool) -> Result<Vec<u8>> {
    if w > 16383 || h > 16383 {
        return Err(EkoError::Encode(
            "WebP en fazla 16383 px kenar destekler.".into(),
        ));
    }
    webp_backend(w, h, rgba, quality.clamp(0.0, 100.0), lossless)
}

#[cfg(not(target_arch = "wasm32"))]
fn webp_backend(w: u32, h: u32, rgba: &[u8], quality: f32, lossless: bool) -> Result<Vec<u8>> {
    let enc = webp::Encoder::from_rgba(rgba, w, h);
    let mem = if lossless {
        enc.encode_lossless()
    } else {
        // alfa kanalı korunur (libwebp kayıplı + alfa)
        enc.encode(quality)
    };
    Ok(mem.to_vec())
}

/// Web sürümü: libwebp (C) WebAssembly'e derlenemediği için kayıplı WebP saf
/// Rust `webp-lossy`, kayıpsız WebP `image` (image-webp) ile kodlanır.
#[cfg(target_arch = "wasm32")]
fn webp_backend(w: u32, h: u32, rgba: &[u8], quality: f32, lossless: bool) -> Result<Vec<u8>> {
    if lossless {
        let mut out = Vec::new();
        use image::ImageEncoder;
        image::codecs::webp::WebPEncoder::new_lossless(&mut out)
            .write_image(rgba, w, h, image::ExtendedColorType::Rgba8)
            .map_err(|e| EkoError::Encode(e.to_string()))?;
        return Ok(out);
    }
    let mut cfg = webp_lossy::Config::new(quality);
    cfg.method = 4;
    webp_lossy::Encoder::new(cfg)
        .encode_rgba(w, h, rgba)
        .map_err(|e| EkoError::Encode(e.to_string()))
}

/// Kayıpsız PNG; ardından oxipng ile optimize (düzey 0..6).
pub fn encode_png(w: u32, h: u32, rgba: &[u8], level: u8) -> Result<Vec<u8>> {
    let mut raw = Vec::new();
    {
        let enc = image::codecs::png::PngEncoder::new_with_quality(
            &mut raw,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Adaptive,
        );
        use image::ImageEncoder;
        enc.write_image(rgba, w, h, image::ExtendedColorType::Rgba8)
            .map_err(|e| EkoError::Encode(e.to_string()))?;
    }
    optimize_png(&raw, level)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn optimize_png(png: &[u8], level: u8) -> Result<Vec<u8>> {
    let mut opts = oxipng::Options::from_preset(level.min(6));
    opts.strip = oxipng::StripChunks::Safe;
    oxipng::optimize_from_memory(png, &opts).map_err(|e| EkoError::Encode(e.to_string()))
}

/// Web sürümü: oxipng (libdeflate, C) yerine aynı piksel verisini (palet ve
/// saydamlık korunarak) en yüksek zlib düzeyi ve uyarlamalı filtreyle yeniden
/// sıkıştırır; daha küçük olanı döndürür. Kayıpsızdır.
#[cfg(target_arch = "wasm32")]
pub fn optimize_png(png_bytes: &[u8], level: u8) -> Result<Vec<u8>> {
    if level == 0 {
        return Ok(png_bytes.to_vec());
    }
    let err = |e: &dyn std::fmt::Display| EkoError::Encode(e.to_string());
    let dec = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut reader = dec.read_info().map_err(|e| err(&e))?;
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| err(&"PNG çok büyük"))?
    ];
    let frame = reader.next_frame(&mut buf).map_err(|e| err(&e))?;
    let info = reader.info();
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, frame.width, frame.height);
        enc.set_color(frame.color_type);
        enc.set_depth(frame.bit_depth);
        if let Some(p) = &info.palette {
            enc.set_palette(p.to_vec());
        }
        if let Some(t) = &info.trns {
            enc.set_trns(t.to_vec());
        }
        enc.set_compression(png::Compression::High);
        enc.set_filter(png::Filter::Adaptive);
        let mut w = enc.write_header().map_err(|e| err(&e))?;
        w.write_image_data(&buf[..frame.buffer_size()])
            .map_err(|e| err(&e))?;
    }
    Ok(if out.len() < png_bytes.len() {
        out
    } else {
        png_bytes.to_vec()
    })
}

pub fn encode(
    w: u32,
    h: u32,
    rgba: &[u8],
    format: ImageFormat,
    o: &EncodeOptions,
) -> Result<Vec<u8>> {
    match format {
        ImageFormat::Png => encode_png(w, h, rgba, o.png_level),
        ImageFormat::Jpeg => encode_jpeg(w, h, rgba, o.jpeg_quality, o.jpeg_background),
        ImageFormat::Webp => encode_webp(w, h, rgba, o.webp_quality, o.webp_lossless),
    }
}

/// Atomik dosya yazımı: aynı klasörde geçici dosyaya yazar, diske zorlar ve
/// hedefin üzerine taşır. Yarım kalan yazım mevcut dosyayı bozmaz.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let mut tmp = tempfile::Builder::new()
        .prefix(".eko-kayit-")
        .suffix(".tmp")
        .tempfile_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| EkoError::Io(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_solid_colors_roundtrip() {
        for (c, sz) in [
            ([255u8, 0, 0], 40u32),
            ([0, 0, 255], 40),
            ([255, 0, 0], 37),
            ([10, 200, 30], 16),
        ] {
            let rgba: Vec<u8> = (0..sz * sz).flat_map(|_| [c[0], c[1], c[2], 255]).collect();
            let b = encode_jpeg(sz, sz, &rgba, 90, Rgba::WHITE).unwrap();
            let d = image::load_from_memory(&b).unwrap().to_rgb8();
            let p = d.get_pixel(sz / 2, sz / 2).0;
            for k in 0..3 {
                assert!((p[k] as i32 - c[k] as i32).abs() < 12, "{c:?} {sz} → {p:?}");
            }
        }
    }
}
