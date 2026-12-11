//! "Sıkıştırarak kaydet": kaliteye göre veya hedef dosya boyutuna göre.
//!
//! - JPEG ve WebP: sınırlandırılmış ikili arama (en fazla ~9 kodlama).
//!   Bu iki biçimin "kalite" ölçekleri aynı anlama gelmez; ayrı ele alınır.
//! - PNG: kayıpsız optimizasyon (oxipng); renk azaltma yalnızca kullanıcı
//!   açıkça izin verirse ve açıkça raporlanarak yapılır.
//! - Piksel ölçüleri varsayılan olarak korunur; çözünürlük asla izinsiz düşürülmez.
//! - Sonuç her zaman gerçek kodlanmış baytlardır; önizleme ve kaydedilen
//!   dosya aynı bayt dizisidir.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::export::{encode_jpeg, encode_webp, optimize_png, ImageFormat};
use crate::{EkoError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CompressMode {
    Quality,
    TargetSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PngOptions {
    /// oxipng düzeyi 0..6
    pub level: u8,
    /// Kayıplı renk azaltmaya (paletli PNG) izin ver.
    pub allow_color_reduction: bool,
    /// Kalite modunda renk azaltma uygulanacaksa azami renk sayısı (2..256).
    pub max_colors: u16,
}

impl Default for PngOptions {
    fn default() -> Self {
        PngOptions {
            level: 3,
            allow_color_reduction: false,
            max_colors: 256,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CompressRequest {
    pub format: ImageFormat,
    pub mode: CompressMode,
    /// Kalite modunda kalite; hedef modunda aranacak en yüksek kalite.
    /// JPEG: 1..100, WebP: 0..100.
    pub quality: f32,
    /// Hedef modunda azami bayt (1 KB = 1000 bayt).
    pub target_bytes: u64,
    pub png: PngOptions,
    pub jpeg_background: Rgba,
}

impl Default for CompressRequest {
    fn default() -> Self {
        CompressRequest {
            format: ImageFormat::Jpeg,
            mode: CompressMode::Quality,
            quality: 80.0,
            target_bytes: 258_000,
            png: PngOptions::default(),
            jpeg_background: Rgba::WHITE,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub label: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressReport {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    pub size: u64,
    /// Hedef modunda: hedefe ulaşıldı mı.
    pub reached: Option<bool>,
    pub target_bytes: Option<u64>,
    /// Kullanılan parametre açıklaması (ör. "JPEG kalite 74").
    pub setting: String,
    pub quality_used: Option<f32>,
    pub colors_used: Option<u16>,
    pub attempts: Vec<Attempt>,
    pub message: String,
    pub suggestions: Vec<String>,
}

pub struct Compressed {
    pub bytes: Vec<u8>,
    pub report: CompressReport,
}

fn fmt_size(b: u64) -> String {
    if b >= 1_000_000 {
        format!("{:.2} MB", b as f64 / 1_000_000.0)
    } else {
        format!("{:.1} KB", b as f64 / 1000.0)
    }
}

fn check(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(EkoError::Cancelled)
    } else {
        Ok(())
    }
}

/// Paletli (renk azaltılmış) PNG. NeuQuant ile en fazla `colors` renk.
pub fn encode_png_quantized(
    w: u32,
    h: u32,
    rgba: &[u8],
    colors: u16,
    level: u8,
) -> Result<Vec<u8>> {
    let colors = colors.clamp(2, 256) as usize;
    let nq = color_quant::NeuQuant::new(10, colors, rgba);
    let palette_rgba = nq.color_map_rgba();
    let mut idx = Vec::with_capacity(w as usize * h as usize);
    for px in rgba.as_chunks::<4>().0.iter() {
        idx.push(nq.index_of(px) as u8);
    }
    let n = palette_rgba.len() / 4;
    let mut plte = Vec::with_capacity(n * 3);
    let mut trns = Vec::with_capacity(n);
    for c in palette_rgba.as_chunks::<4>().0.iter() {
        plte.extend_from_slice(&c[..3]);
        trns.push(c[3]);
    }
    let mut raw = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut raw, w, h);
        enc.set_color(png::ColorType::Indexed);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_palette(plte);
        if trns.iter().any(|&a| a < 255) {
            enc.set_trns(trns);
        }
        let mut wr = enc
            .write_header()
            .map_err(|e| EkoError::Encode(e.to_string()))?;
        wr.write_image_data(&idx)
            .map_err(|e| EkoError::Encode(e.to_string()))?;
    }
    optimize_png(&raw, level)
}

fn encode_lossless_png(w: u32, h: u32, rgba: &[u8], level: u8) -> Result<Vec<u8>> {
    crate::export::encode_png(w, h, rgba, level)
}

/// Ana giriş. `progress(0..1, açıklama)`.
pub fn compress(
    w: u32,
    h: u32,
    rgba: &[u8],
    req: &CompressRequest,
    progress: &dyn Fn(f32, &str),
    cancel: &AtomicBool,
) -> Result<Compressed> {
    match req.format {
        ImageFormat::Jpeg | ImageFormat::Webp => compress_lossy(w, h, rgba, req, progress, cancel),
        ImageFormat::Png => compress_png(w, h, rgba, req, progress, cancel),
    }
}

fn compress_lossy(
    w: u32,
    h: u32,
    rgba: &[u8],
    req: &CompressRequest,
    progress: &dyn Fn(f32, &str),
    cancel: &AtomicBool,
) -> Result<Compressed> {
    let is_jpeg = req.format == ImageFormat::Jpeg;
    let name = if is_jpeg { "JPEG" } else { "WebP" };
    let (qmin, qmax_allowed) = if is_jpeg {
        (5i32, 100i32)
    } else {
        (0i32, 100i32)
    };
    let enc = |q: i32| -> Result<Vec<u8>> {
        if is_jpeg {
            encode_jpeg(w, h, rgba, q as u8, req.jpeg_background)
        } else {
            encode_webp(w, h, rgba, q as f32, false)
        }
    };
    let mut attempts = Vec::new();
    let top = (req.quality.round() as i32).clamp(qmin, qmax_allowed);
    let mk = |bytes: Vec<u8>,
              q: i32,
              attempts: Vec<Attempt>,
              reached: Option<bool>,
              message: String,
              suggestions: Vec<String>| {
        let size = bytes.len() as u64;
        Compressed {
            bytes,
            report: CompressReport {
                format: req.format,
                width: w,
                height: h,
                size,
                reached,
                target_bytes: if req.mode == CompressMode::TargetSize {
                    Some(req.target_bytes)
                } else {
                    None
                },
                setting: format!("{name} kalite {q}"),
                quality_used: Some(q as f32),
                colors_used: None,
                attempts,
                message,
                suggestions,
            },
        }
    };
    if req.mode == CompressMode::Quality {
        progress(0.1, &format!("{name} kalite {top} kodlanıyor"));
        check(cancel)?;
        let b = enc(top)?;
        attempts.push(Attempt {
            label: format!("kalite {top}"),
            bytes: b.len() as u64,
        });
        let msg = format!(
            "{name} kalite {top} ile {} oluştu.",
            fmt_size(b.len() as u64)
        );
        return Ok(mk(b, top, attempts, None, msg, vec![]));
    }
    let target = req.target_bytes.max(1);
    // 1) üst sınır
    progress(0.05, &format!("{name} kalite {top} deneniyor"));
    check(cancel)?;
    let b_top = enc(top)?;
    attempts.push(Attempt {
        label: format!("kalite {top}"),
        bytes: b_top.len() as u64,
    });
    if b_top.len() as u64 <= target {
        let msg = format!(
            "Hedefe ulaşıldı: {name} kalite {top} → {} (hedef {}).",
            fmt_size(b_top.len() as u64),
            fmt_size(target)
        );
        return Ok(mk(b_top, top, attempts, Some(true), msg, vec![]));
    }
    // 2) alt sınır
    progress(0.15, &format!("{name} kalite {qmin} deneniyor"));
    check(cancel)?;
    let b_min = enc(qmin)?;
    attempts.push(Attempt {
        label: format!("kalite {qmin}"),
        bytes: b_min.len() as u64,
    });
    if b_min.len() as u64 > target {
        let mut sug = vec![];
        if is_jpeg {
            sug.push(
                "WebP biçimini deneyin; aynı görsel kalitede genellikle daha küçüktür.".to_string(),
            );
        } else {
            sug.push("JPEG biçimini deneyin.".to_string());
        }
        sug.push("İsterseniz çıktı ölçüsünü (piksel) küçültebilirsiniz; bu yalnızca sizin seçiminizle yapılır.".to_string());
        let msg = format!(
            "Hedefe ulaşılamadı: en düşük denenen kalite ({qmin}) bile {} üretiyor; hedef {}. Piksel ölçüleri korunarak bu hedefe inilemiyor.",
            fmt_size(b_min.len() as u64),
            fmt_size(target)
        );
        return Ok(mk(b_min, qmin, attempts, Some(false), msg, sug));
    }
    // 3) ikili arama: lo sığar, hi sığmaz
    let (mut lo, mut hi) = (qmin, top);
    let mut best = b_min;
    let mut steps = 0;
    while hi - lo > 1 {
        check(cancel)?;
        let mid = (lo + hi) / 2;
        steps += 1;
        progress(
            0.15 + 0.8 * (steps as f32 / 7.0).min(1.0),
            &format!("{name} kalite {mid} deneniyor"),
        );
        let b = enc(mid)?;
        attempts.push(Attempt {
            label: format!("kalite {mid}"),
            bytes: b.len() as u64,
        });
        if b.len() as u64 <= target {
            lo = mid;
            best = b;
        } else {
            hi = mid;
        }
    }
    let msg = format!(
        "Hedefe ulaşıldı: {name} kalite {lo} → {} (hedef {}). {} kodlama denendi.",
        fmt_size(best.len() as u64),
        fmt_size(target),
        attempts.len()
    );
    Ok(mk(best, lo, attempts, Some(true), msg, vec![]))
}

fn compress_png(
    w: u32,
    h: u32,
    rgba: &[u8],
    req: &CompressRequest,
    progress: &dyn Fn(f32, &str),
    cancel: &AtomicBool,
) -> Result<Compressed> {
    let level = req.png.level.min(6);
    let mut attempts = Vec::new();
    let report = |bytes: &Vec<u8>,
                  colors: Option<u16>,
                  attempts: Vec<Attempt>,
                  reached: Option<bool>,
                  message: String,
                  suggestions: Vec<String>| CompressReport {
        format: ImageFormat::Png,
        width: w,
        height: h,
        size: bytes.len() as u64,
        reached,
        target_bytes: if req.mode == CompressMode::TargetSize {
            Some(req.target_bytes)
        } else {
            None
        },
        setting: match colors {
            None => format!("PNG kayıpsız, optimizasyon düzeyi {level}"),
            Some(c) => format!("PNG renk azaltma: {c} renk (kayıplı), düzey {level}"),
        },
        quality_used: None,
        colors_used: colors,
        attempts,
        message,
        suggestions,
    };
    if req.mode == CompressMode::Quality {
        check(cancel)?;
        if req.png.allow_color_reduction {
            let c = req.png.max_colors.clamp(2, 256);
            progress(0.2, &format!("{c} renge indiriliyor"));
            let b = encode_png_quantized(w, h, rgba, c, level)?;
            attempts.push(Attempt {
                label: format!("{c} renk"),
                bytes: b.len() as u64,
            });
            let msg = format!(
                "PNG {c} renge indirildi (kayıplı) → {}.",
                fmt_size(b.len() as u64)
            );
            let r = report(&b, Some(c), attempts, None, msg, vec![]);
            return Ok(Compressed {
                bytes: b,
                report: r,
            });
        }
        progress(0.2, "Kayıpsız PNG optimize ediliyor");
        let b = encode_lossless_png(w, h, rgba, level)?;
        attempts.push(Attempt {
            label: "kayıpsız".into(),
            bytes: b.len() as u64,
        });
        let msg = format!("Kayıpsız PNG → {}.", fmt_size(b.len() as u64));
        let r = report(&b, None, attempts, None, msg, vec![]);
        return Ok(Compressed {
            bytes: b,
            report: r,
        });
    }
    let target = req.target_bytes.max(1);
    progress(0.1, "Kayıpsız PNG optimize ediliyor");
    check(cancel)?;
    let lossless = encode_lossless_png(w, h, rgba, level)?;
    attempts.push(Attempt {
        label: "kayıpsız".into(),
        bytes: lossless.len() as u64,
    });
    if lossless.len() as u64 <= target {
        let msg = format!(
            "Hedefe kayıpsız ulaşıldı: {} (hedef {}).",
            fmt_size(lossless.len() as u64),
            fmt_size(target)
        );
        let r = report(&lossless, None, attempts, Some(true), msg, vec![]);
        return Ok(Compressed {
            bytes: lossless,
            report: r,
        });
    }
    if !req.png.allow_color_reduction {
        let msg = format!(
            "Hedefe ulaşılamadı: kayıpsız PNG {} (hedef {}). Renk azaltma kapalı olduğu için görüntü değiştirilmedi.",
            fmt_size(lossless.len() as u64),
            fmt_size(target)
        );
        let sug = vec![
            "Renk azaltmaya (kayıplı, paletli PNG) izin verebilirsiniz.".to_string(),
            "Şeffaflık gerekiyorsa WebP, gerekmiyorsa JPEG çok daha küçük olur.".to_string(),
            "İsterseniz çıktı ölçüsünü küçültebilirsiniz (yalnızca sizin seçiminizle).".to_string(),
        ];
        let r = report(&lossless, None, attempts, Some(false), msg, sug);
        return Ok(Compressed {
            bytes: lossless,
            report: r,
        });
    }
    let steps = [256u16, 128, 64, 32, 16];
    let mut smallest: Option<(Vec<u8>, u16)> = None;
    for (i, &c) in steps.iter().enumerate() {
        check(cancel)?;
        progress(
            0.2 + 0.75 * (i as f32 / steps.len() as f32),
            &format!("{c} renk deneniyor"),
        );
        let b = encode_png_quantized(w, h, rgba, c, level)?;
        attempts.push(Attempt {
            label: format!("{c} renk"),
            bytes: b.len() as u64,
        });
        if b.len() as u64 <= target {
            let msg = format!(
                "Hedefe renk azaltmayla ulaşıldı: {c} renk → {} (hedef {}). Bu kayıplı bir işlemdir.",
                fmt_size(b.len() as u64),
                fmt_size(target)
            );
            let r = report(&b, Some(c), attempts, Some(true), msg, vec![]);
            return Ok(Compressed {
                bytes: b,
                report: r,
            });
        }
        if smallest
            .as_ref()
            .map(|s| b.len() < s.0.len())
            .unwrap_or(true)
        {
            smallest = Some((b, c));
        }
    }
    let (b, c) = smallest.unwrap();
    let msg = format!(
        "Hedefe ulaşılamadı: 16 renkte bile en küçük sonuç {} ({c} renk); hedef {}.",
        fmt_size(b.len() as u64),
        fmt_size(target)
    );
    let sug = vec![
        "WebP veya JPEG biçimini deneyin.".to_string(),
        "İsterseniz çıktı ölçüsünü küçültebilirsiniz (yalnızca sizin seçiminizle).".to_string(),
    ];
    let r = report(&b, Some(c), attempts, Some(false), msg, sug);
    Ok(Compressed {
        bytes: b,
        report: r,
    })
}

/// Sıkıştırma sonuçları. Önizlemede gösterilen ve ölçülen bayt dizisi,
/// "Kaydet" ile diske yazılan dizinin ta kendisidir (yeniden kodlama yok).
#[derive(Default)]
pub struct JobStore {
    next: u64,
    jobs: Vec<(u64, Compressed)>,
}

impl JobStore {
    pub fn insert(&mut self, c: Compressed) -> u64 {
        self.next += 1;
        self.jobs.push((self.next, c));
        while self.jobs.len() > 4 {
            self.jobs.remove(0);
        }
        self.next
    }

    pub fn preview(&self, id: u64) -> Option<&[u8]> {
        self.jobs
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, c)| c.bytes.as_slice())
    }

    pub fn report(&self, id: u64) -> Option<&CompressReport> {
        self.jobs
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, c)| &c.report)
    }

    pub fn save(&self, id: u64, path: &std::path::Path) -> Result<CompressReport> {
        let (_, c) = self.jobs.iter().find(|(i, _)| *i == id).ok_or_else(|| {
            EkoError::Invalid("Sıkıştırma sonucu bulunamadı; lütfen yeniden hesaplayın.".into())
        })?;
        crate::export::write_atomic(path, &c.bytes)?;
        Ok(c.report.clone())
    }
}
