use thiserror::Error;

#[derive(Debug, Error)]
pub enum EkoError {
    #[error("Geçersiz işlem: {0}")]
    Invalid(String),
    #[error("Görsel çok büyük: {0}")]
    TooLarge(String),
    #[error("Dosya okunamadı veya bozuk: {0}")]
    Decode(String),
    #[error("Kodlama hatası: {0}")]
    Encode(String),
    #[error("Dosya hatası: {0}")]
    Io(#[from] std::io::Error),
    #[error("Proje dosyası hatası: {0}")]
    Project(String),
    #[error("Katman kilitli: {0}")]
    Locked(String),
    #[error("Katman bulunamadı")]
    NoLayer,
    #[error("İşlem iptal edildi")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, EkoError>;

impl serde::Serialize for EkoError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}
