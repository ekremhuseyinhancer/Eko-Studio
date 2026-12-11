//! Görsel içe aktarma: biçim tespiti, bellek sınırları, EXIF yönü ve ICC
//! renk profilinin sRGB'ye dönüştürülmesi.

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageReader, Limits};

use crate::limits::{check_dims, MAX_DECODE_ALLOC, MAX_DIM};
use crate::{EkoError, Result};

pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub warnings: Vec<String>,
}

pub fn decode_bytes(bytes: &[u8]) -> Result<Decoded> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| EkoError::Decode(e.to_string()))?;
    if reader.format().is_none() {
        return Err(EkoError::Decode(
            "Desteklenmeyen veya tanınmayan görsel biçimi.".into(),
        ));
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIM);
    limits.max_image_height = Some(MAX_DIM);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    let mut dec = reader.into_decoder().map_err(map_img_err)?;
    let (w, h) = dec.dimensions();
    check_dims(w, h)?;
    let mut warnings = Vec::new();
    let orientation = dec
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let icc = dec.icc_profile().ok().flatten();
    let color = dec.color_type();
    let mut img = DynamicImage::from_decoder(dec).map_err(map_img_err)?;
    img.apply_orientation(orientation);
    if color.bytes_per_pixel() / color.channel_count() > 1 {
        warnings
            .push("Görsel 16/32 bit derinlikte; düzenleme için 8 bit/kanala dönüştürüldü.".into());
    }
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    let mut data = rgba.into_raw();
    if let Some(icc) = icc {
        convert_icc_to_srgb(&icc, &mut data, &mut warnings);
    }
    Ok(Decoded {
        width,
        height,
        rgba: data,
        warnings,
    })
}

pub fn decode_file(path: &std::path::Path) -> Result<Decoded> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > 1024 * 1024 * 1024 {
        return Err(EkoError::TooLarge("Dosya 1 GB'den büyük.".into()));
    }
    let bytes = std::fs::read(path)?;
    decode_bytes(&bytes)
}

fn map_img_err(e: image::ImageError) -> EkoError {
    match e {
        image::ImageError::Limits(l) => {
            EkoError::TooLarge(format!("Bellek/boyut sınırı aşıldı: {l}"))
        }
        image::ImageError::Unsupported(u) => {
            EkoError::Decode(format!("Desteklenmeyen içerik: {u}"))
        }
        other => EkoError::Decode(other.to_string()),
    }
}

/// ICC profili sRGB değilse qcms ile dönüştürür. Ayrıştırılamayan veya
/// desteklenmeyen (ör. CMYK, gri) profillerde sessizce yanlış yorumlamak
/// yerine uyarı üretir.
fn convert_icc_to_srgb(icc: &[u8], data: &mut [u8], warnings: &mut Vec<String>) {
    let Some(src) = qcms::Profile::new_from_slice(icc, false) else {
        warnings.push("Gömülü renk profili okunamadı; renkler sRGB varsayılarak gösteriliyor ve farklı görünebilir.".into());
        return;
    };
    if is_srgb_like(icc) {
        return;
    }
    let mut dst = qcms::Profile::new_sRGB();
    dst.precache_output_transform();
    match qcms::Transform::new(&src, &dst, qcms::DataType::RGBA8, qcms::Intent::Perceptual) {
        Some(t) => {
            t.apply(data);
            warnings.push("Gömülü renk profili sRGB'ye dönüştürüldü.".into());
        }
        None => warnings.push(
            "Gömülü renk profili desteklenmiyor (ör. CMYK veya gri); renkler sRGB varsayılarak gösteriliyor ve farklı görünebilir.".into(),
        ),
    }
}

fn is_srgb_like(icc: &[u8]) -> bool {
    // profil açıklamasında sRGB geçiyorsa dönüştürmeye gerek yok
    let s = String::from_utf8_lossy(icc);
    let compact: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    compact.contains("sRGB") && !compact.contains("Display P3") && !compact.contains("AdobeRGB")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_file_is_error() {
        assert!(decode_bytes(b"not an image at all").is_err());
        // PNG imzası ama bozuk gövde
        let mut bad = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bad.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0]);
        assert!(decode_bytes(&bad).is_err());
    }

    #[test]
    fn exif_orientation_applied() {
        // 2x1 JPEG yerine: PNG'de EXIF yok; burada JPEG + EXIF orientation=6 (90° saat yönü) üretelim
        let mut img = image::RgbImage::new(4, 2);
        for x in 0..4 {
            for y in 0..2 {
                img.put_pixel(x, y, image::Rgb([if x < 2 { 255 } else { 0 }, 0, 0]));
            }
        }
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 95)
            .encode_image(&img)
            .unwrap();
        let with_exif = insert_exif_orientation(&jpg, 6);
        let d = decode_bytes(&with_exif).unwrap();
        assert_eq!((d.width, d.height), (2, 4), "döndürülmüş ölçüler");
    }

    /// Test yardımcı: JPEG'e minimal APP1 EXIF (Orientation) ekler.
    pub(crate) fn insert_exif_orientation(jpg: &[u8], o: u16) -> Vec<u8> {
        let mut tiff = vec![b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1];
        tiff.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1]);
        tiff.extend_from_slice(&o.to_be_bytes());
        tiff.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(&tiff);
        let len = (app1.len() + 2) as u16;
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&app1);
        out.extend_from_slice(&jpg[2..]);
        out
    }
}
