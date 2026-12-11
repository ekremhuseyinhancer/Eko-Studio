//! Eko Studio çekirdeği: belge modeli, render, maskeler, seçim, fırça,
//! proje formatı, içe/dışa aktarma ve sıkıştırma.
//!
//! Bu crate Tauri'den bağımsızdır; tüm iş mantığı burada test edilir.

pub mod adjust;
pub mod blend;
pub mod color;
pub mod compress;
pub mod doc;
pub mod error;
pub mod export;
pub mod geom;
pub mod history;
pub mod import;
pub mod ops;
pub mod paint;
pub mod project;
pub mod raster;
pub mod render;
pub mod selection;
pub mod session;
pub mod shape;
pub mod text;

pub use error::{EkoError, Result};

/// Belge ve görsel boyutları için üst sınırlar (bellek koruması).
pub mod limits {
    /// Tek kenar için azami piksel.
    pub const MAX_DIM: u32 = 20_000;
    /// Toplam piksel sınırı (≈ 200 MP).
    #[cfg(not(target_arch = "wasm32"))]
    pub const MAX_PIXELS: u64 = 200_000_000;
    /// Web sürümü: WebAssembly en fazla 4 GB adres alanı kullanır; katmanlar,
    /// geri alma ve önizleme için pay bırakmak üzere ≈ 50 MP.
    #[cfg(target_arch = "wasm32")]
    pub const MAX_PIXELS: u64 = 50_000_000;
    /// Kod çözücü için azami bellek ayırma.
    #[cfg(not(target_arch = "wasm32"))]
    pub const MAX_DECODE_ALLOC: u64 = 2 * 1024 * 1024 * 1024;
    #[cfg(target_arch = "wasm32")]
    pub const MAX_DECODE_ALLOC: u64 = 768 * 1024 * 1024;
    /// Geri alma geçmişi adımı.
    pub const MAX_HISTORY: usize = 100;

    pub fn check_dims(w: u32, h: u32) -> crate::Result<()> {
        if w == 0 || h == 0 {
            return Err(crate::EkoError::Invalid(
                "Genişlik ve yükseklik 0 olamaz.".into(),
            ));
        }
        if w > MAX_DIM || h > MAX_DIM || (w as u64) * (h as u64) > MAX_PIXELS {
            return Err(crate::EkoError::TooLarge(format!(
                "{w} × {h} piksel desteklenen sınırı aşıyor (kenar en fazla {MAX_DIM} px, toplam en fazla {} MP).",
                MAX_PIXELS / 1_000_000
            )));
        }
        Ok(())
    }
}
