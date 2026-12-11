//! Yazı katmanlarının cosmic-text ile şekillendirilip rasterleştirilmesi.
//! Türkçe karakterler (ğ, ü, ş, ı, İ, ö, ç) uygulamayla gelen Noto Sans ile
//! her zaman desteklenir; istenen yazı tipi yoksa açık uyarı üretilir.

use std::sync::{Mutex, OnceLock};

use cosmic_text::{
    fontdb, Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache,
    Weight,
};

use crate::doc::{Rendered, TextAlign, TextProps};
use crate::raster::Raster;
use crate::shape::{add_shadow, shadow_pad};

pub const FALLBACK_FAMILY: &str = "Noto Sans";

const BUNDLED: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/NotoSans-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSans-Bold.ttf"),
    include_bytes!("../assets/fonts/NotoSans-Italic.ttf"),
    include_bytes!("../assets/fonts/NotoSans-BoldItalic.ttf"),
];

pub struct TextEngine {
    fs: FontSystem,
    cache: SwashCache,
}

impl TextEngine {
    pub fn new(load_system: bool) -> TextEngine {
        let mut db = fontdb::Database::new();
        if load_system {
            db.load_system_fonts();
        }
        for f in BUNDLED {
            db.load_font_data(f.to_vec());
        }
        let fs = FontSystem::new_with_locale_and_db("tr-TR".into(), db);
        TextEngine {
            fs,
            cache: SwashCache::new(),
        }
    }

    pub fn families(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .fs
            .db()
            .faces()
            .filter_map(|f| f.families.first().map(|(n, _)| n.clone()))
            .collect();
        v.sort_by_key(|s| s.to_lowercase());
        v.dedup();
        v
    }

    fn has_family(&self, fam: &str) -> bool {
        self.fs
            .db()
            .faces()
            .any(|f| f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(fam)))
    }

    fn has_style(&self, fam: &str, bold: bool, italic: bool) -> bool {
        self.fs.db().faces().any(|f| {
            f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(fam))
                && (!bold || f.weight.0 >= 600)
                && (!italic || f.style != fontdb::Style::Normal)
        })
    }

    pub fn rasterize(&mut self, p: &TextProps) -> Rendered {
        let mut warning = None;
        let mut family = p.font_family.trim().to_string();
        if family.is_empty() || !self.has_family(&family) {
            warning = Some(format!(
                "“{}” yazı tipi bu sistemde bulunamadı; yerine “{}” kullanılıyor.",
                if family.is_empty() { "(boş)" } else { &family },
                FALLBACK_FAMILY
            ));
            family = FALLBACK_FAMILY.to_string();
        } else if (p.bold || p.italic) && !self.has_style(&family, p.bold, p.italic) {
            warning = Some(format!(
                "“{family}” için istenen kalın/italik stil yok; en yakın stil kullanılıyor."
            ));
        }
        let size = p.font_size.clamp(1.0, 2000.0);
        let lh = (size * p.line_height.clamp(0.5, 5.0)).max(1.0);
        let metrics = Metrics::new(size, lh);
        let mut buffer = Buffer::new(&mut self.fs, metrics);
        let attrs = Attrs::new()
            .family(Family::Name(&family))
            .weight(if p.bold { Weight::BOLD } else { Weight::NORMAL })
            .style(if p.italic {
                Style::Italic
            } else {
                Style::Normal
            });
        let align = match p.align {
            TextAlign::Left => Align::Left,
            TextAlign::Center => Align::Center,
            TextAlign::Right => Align::Right,
        };
        buffer.set_size(None, None);
        buffer.set_text(&p.text, &attrs, Shaping::Advanced, Some(align));
        buffer.shape_until_scroll(&mut self.fs, false);
        let mut max_w = 0.0f32;
        let mut lines = 0usize;
        for run in buffer.layout_runs() {
            max_w = max_w.max(run.line_w);
            lines += 1;
        }
        let lines = lines.max(1);
        let box_w = max_w.ceil().max(1.0);
        let box_h = (lines as f32 * lh).ceil().max(1.0);
        buffer.set_size(Some(box_w), None);
        buffer.shape_until_scroll(&mut self.fs, false);

        // italik eğim ve ascender taşmaları için pay
        let pad = (size * 0.35).ceil() + shadow_pad(&p.shadow).ceil();
        let pw = (box_w + 2.0 * pad) as usize;
        let ph = (box_h + 2.0 * pad) as usize;
        let mut rgba = vec![0u8; pw * ph * 4];
        let c = p.color;
        let pad_i = pad as i32;
        buffer.draw(
            &mut self.fs,
            &mut self.cache,
            Color::rgba(c.r, c.g, c.b, c.a),
            |x, y, w, h, col| {
                let [r, g, b, a] = col.as_rgba();
                if a == 0 {
                    return;
                }
                for yy in y..y + h as i32 {
                    for xx in x..x + w as i32 {
                        let px = xx + pad_i;
                        let py = yy + pad_i;
                        if px < 0 || py < 0 || px >= pw as i32 || py >= ph as i32 {
                            continue;
                        }
                        let o = (py as usize * pw + px as usize) * 4;
                        let sa = a as f32 / 255.0;
                        let da = rgba[o + 3] as f32 / 255.0;
                        let oa = sa + da * (1.0 - sa);
                        for (k, sc) in [r, g, b].into_iter().enumerate() {
                            let v = (sc as f32 * sa + rgba[o + k] as f32 * da * (1.0 - sa)) / oa;
                            rgba[o + k] = v.round() as u8;
                        }
                        rgba[o + 3] = (oa * 255.0).round() as u8;
                    }
                }
            },
        );
        if let Some(s) = &p.shadow {
            add_shadow(&mut rgba, pw, ph, s);
        }
        Rendered {
            raster: Raster::from_buffer(pw as u32, ph as u32, 4, &rgba),
            ox: -pad as f64,
            oy: -pad as f64,
            box_w: box_w as f64,
            box_h: box_h as f64,
            warning,
        }
    }
}

/// Paylaşılan motor (sistem yazı tiplerini ilk kullanımda yükler).
/// `EKO_NO_SYSTEM_FONTS=1` ile yalnızca gömülü yazı tipleri (testler için).
pub fn engine() -> &'static Mutex<TextEngine> {
    static E: OnceLock<Mutex<TextEngine>> = OnceLock::new();
    E.get_or_init(|| {
        // web sürümünde sistem yazı tiplerine erişilemez
        let sys = cfg!(not(target_arch = "wasm32"))
            && std::env::var("EKO_NO_SYSTEM_FONTS")
                .map(|v| v != "1")
                .unwrap_or(true);
        Mutex::new(TextEngine::new(sys))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_text_renders_and_missing_font_warns() {
        let mut e = TextEngine::new(false);
        let p = TextProps {
            text: "Ğüşİıöç Merhaba".into(),
            font_size: 40.0,
            ..Default::default()
        };
        let r = e.rasterize(&p);
        assert!(r.warning.is_none(), "{:?}", r.warning);
        assert!(r.box_w > 100.0);
        let buf = r.raster.to_buffer();
        assert!(buf.chunks(4).any(|p| p[3] > 200));
        let p2 = TextProps {
            font_family: "Hiç Olmayan Font".into(),
            ..p
        };
        let r2 = e.rasterize(&p2);
        assert!(r2.warning.unwrap().contains("Noto Sans"));
    }

    #[test]
    fn multiline_height() {
        let mut e = TextEngine::new(false);
        let one = e.rasterize(&TextProps {
            text: "a".into(),
            ..Default::default()
        });
        let two = e.rasterize(&TextProps {
            text: "a\nb".into(),
            ..Default::default()
        });
        assert!(two.box_h > one.box_h * 1.8);
    }
}
