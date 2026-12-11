//! Döşemeli (tile) piksel deposu. Döşemeler `Arc` ile paylaşılır; bu sayede
//! geri alma geçmişindeki belge anlık görüntüleri yalnızca değişen döşemeleri
//! kopyalar (yazınca-kopyala). Bir fırça hareketi tüm belgeyi kopyalamaz.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub const TILE: usize = 256;
const TILE_SHIFT: usize = 8;

static REV: AtomicU64 = AtomicU64::new(1);
pub fn next_rev() -> u64 {
    REV.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
pub struct Raster {
    pub w: u32,
    pub h: u32,
    /// Kanal sayısı: 4 (RGBA, düz alfa) veya 1 (maske / seçim).
    pub ch: u8,
    tiles_x: usize,
    tiles: Vec<Arc<Vec<u8>>>,
    /// İçerik sürümü; her değişiklikte yenilenir (önbellek anahtarı).
    pub rev: u64,
}

impl std::fmt::Debug for Raster {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Raster({}x{}x{}, rev {})",
            self.w, self.h, self.ch, self.rev
        )
    }
}

impl Raster {
    pub fn new(w: u32, h: u32, ch: u8, fill: &[u8]) -> Raster {
        assert!(ch == 1 || ch == 4);
        assert_eq!(fill.len(), ch as usize);
        let tiles_x = (w as usize).div_ceil(TILE).max(1);
        let tiles_y = (h as usize).div_ceil(TILE).max(1);
        let mut proto = vec![0u8; TILE * TILE * ch as usize];
        for px in proto.chunks_exact_mut(ch as usize) {
            px.copy_from_slice(fill);
        }
        let proto = Arc::new(proto);
        Raster {
            w,
            h,
            ch,
            tiles_x,
            tiles: vec![proto; tiles_x * tiles_y],
            rev: next_rev(),
        }
    }

    pub fn from_buffer(w: u32, h: u32, ch: u8, data: &[u8]) -> Raster {
        assert_eq!(data.len(), w as usize * h as usize * ch as usize);
        let mut r = Raster::new(w, h, ch, &vec![0u8; ch as usize]);
        let c = ch as usize;
        let tiles_y = (h as usize).div_ceil(TILE).max(1);
        for ty in 0..tiles_y {
            for tx in 0..r.tiles_x {
                let mut t = vec![0u8; TILE * TILE * c];
                let x0 = tx * TILE;
                let y0 = ty * TILE;
                let cw = (w as usize).saturating_sub(x0).min(TILE);
                for yy in 0..TILE.min((h as usize).saturating_sub(y0)) {
                    let src = ((y0 + yy) * w as usize + x0) * c;
                    t[yy * TILE * c..yy * TILE * c + cw * c]
                        .copy_from_slice(&data[src..src + cw * c]);
                }
                r.tiles[ty * r.tiles_x + tx] = Arc::new(t);
            }
        }
        r
    }

    pub fn to_buffer(&self) -> Vec<u8> {
        let c = self.ch as usize;
        let (w, h) = (self.w as usize, self.h as usize);
        let mut out = vec![0u8; w * h * c];
        for y in 0..h {
            let ty = y >> TILE_SHIFT;
            let yy = y & (TILE - 1);
            for tx in 0..self.tiles_x {
                let x0 = tx * TILE;
                if x0 >= w {
                    break;
                }
                let cw = (w - x0).min(TILE);
                let t = &self.tiles[ty * self.tiles_x + tx];
                let dst = (y * w + x0) * c;
                out[dst..dst + cw * c].copy_from_slice(&t[yy * TILE * c..yy * TILE * c + cw * c]);
            }
        }
        out
    }

    #[inline]
    pub fn get4(&self, x: u32, y: u32) -> [u8; 4] {
        let (x, y) = (x as usize, y as usize);
        let t = &self.tiles[(y >> TILE_SHIFT) * self.tiles_x + (x >> TILE_SHIFT)];
        let i = ((y & (TILE - 1)) * TILE + (x & (TILE - 1))) * 4;
        [t[i], t[i + 1], t[i + 2], t[i + 3]]
    }

    #[inline]
    pub fn get1(&self, x: u32, y: u32) -> u8 {
        let (x, y) = (x as usize, y as usize);
        let t = &self.tiles[(y >> TILE_SHIFT) * self.tiles_x + (x >> TILE_SHIFT)];
        t[(y & (TILE - 1)) * TILE + (x & (TILE - 1))]
    }

    /// Bir pikseli yazar (gerekirse döşemeyi kopyalar). Toplu işlemler için
    /// `modify_region` tercih edilmeli.
    pub fn set(&mut self, x: u32, y: u32, px: &[u8]) {
        let c = self.ch as usize;
        let (x, y) = (x as usize, y as usize);
        let t =
            Arc::make_mut(&mut self.tiles[(y >> TILE_SHIFT) * self.tiles_x + (x >> TILE_SHIFT)]);
        let i = ((y & (TILE - 1)) * TILE + (x & (TILE - 1))) * c;
        t[i..i + c].copy_from_slice(px);
    }

    /// Dikdörtgen bölgedeki her piksel için `f(x, y, px)` çağırır; yalnızca
    /// bölgeye değen döşemeler kopyalanır. Döşemeler paralel işlenir.
    pub fn modify_region<F>(&mut self, x0: u32, y0: u32, x1: u32, y1: u32, f: F)
    where
        F: Fn(u32, u32, &mut [u8]) + Sync,
    {
        use rayon::prelude::*;
        let x1 = x1.min(self.w);
        let y1 = y1.min(self.h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let c = self.ch as usize;
        let tiles_x = self.tiles_x;
        let tx0 = x0 as usize >> TILE_SHIFT;
        let tx1 = (x1 as usize - 1) >> TILE_SHIFT;
        let ty0 = y0 as usize >> TILE_SHIFT;
        let ty1 = (y1 as usize - 1) >> TILE_SHIFT;
        self.tiles.par_iter_mut().enumerate().for_each(|(i, tile)| {
            let tx = i % tiles_x;
            let ty = i / tiles_x;
            if tx < tx0 || tx > tx1 || ty < ty0 || ty > ty1 {
                return;
            }
            let t = Arc::make_mut(tile);
            let bx = (tx * TILE) as u32;
            let by = (ty * TILE) as u32;
            let sx = x0.max(bx);
            let ex = x1.min(bx + TILE as u32);
            let sy = y0.max(by);
            let ey = y1.min(by + TILE as u32);
            for y in sy..ey {
                for x in sx..ex {
                    let o = (((y - by) as usize) * TILE + (x - bx) as usize) * c;
                    f(x, y, &mut t[o..o + c]);
                }
            }
        });
        self.rev = next_rev();
    }

    pub fn map_all<F>(&mut self, f: F)
    where
        F: Fn(u32, u32, &mut [u8]) + Sync,
    {
        let (w, h) = (self.w, self.h);
        self.modify_region(0, 0, w, h, f);
    }

    /// Sürümü yenile (doğrudan `set` çağrılarından sonra).
    pub fn touch(&mut self) {
        self.rev = next_rev();
    }

    /// İki raster aynı döşemeleri mi paylaşıyor (test/teşhis).
    pub fn shared_tiles_with(&self, other: &Raster) -> usize {
        self.tiles
            .iter()
            .zip(other.tiles.iter())
            .filter(|(a, b)| Arc::ptr_eq(a, b))
            .count()
    }

    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    /// Bayt cinsinden yaklaşık boyut.
    pub fn byte_size(&self) -> usize {
        self.tiles.len() * TILE * TILE * self.ch as usize
    }

    /// Alt bölgeyi yeni raster olarak kopyalar (sınır dışı = 0).
    pub fn crop(&self, x: i64, y: i64, w: u32, h: u32) -> Raster {
        let c = self.ch as usize;
        let mut buf = vec![0u8; w as usize * h as usize * c];
        for yy in 0..h as i64 {
            let sy = y + yy;
            if sy < 0 || sy >= self.h as i64 {
                continue;
            }
            for xx in 0..w as i64 {
                let sx = x + xx;
                if sx < 0 || sx >= self.w as i64 {
                    continue;
                }
                let o = (yy as usize * w as usize + xx as usize) * c;
                if c == 4 {
                    buf[o..o + 4].copy_from_slice(&self.get4(sx as u32, sy as u32));
                } else {
                    buf[o] = self.get1(sx as u32, sy as u32);
                }
            }
        }
        Raster::from_buffer(w, h, self.ch, &buf)
    }
}

/// Önceden süzülmüş küçültme seviyeleri (mipmap). Seviye 0 kullanılmaz:
/// tam çözünürlükte örnekleme doğrudan döşemelerden yapılır.
pub struct MipChain {
    pub levels: Vec<(u32, u32, Vec<u8>)>, // seviye 1.. ; düz değil, premultiplied RGBA8 / tek kanal
    pub ch: u8,
}

fn downsample(
    w: u32,
    h: u32,
    ch: usize,
    src: &(dyn Fn(u32, u32, usize) -> u32 + Sync),
) -> (u32, u32, Vec<u8>) {
    let nw = w.div_ceil(2).max(1);
    let nh = h.div_ceil(2).max(1);
    let mut out = vec![0u8; nw as usize * nh as usize * ch];
    use rayon::prelude::*;
    out.par_chunks_mut(nw as usize * ch)
        .enumerate()
        .for_each(|(y, row)| {
            let y = y as u32;
            for x in 0..nw {
                for k in 0..ch {
                    let mut s = 0u32;
                    let mut n = 0u32;
                    for dy in 0..2 {
                        for dx in 0..2 {
                            let sx = x * 2 + dx;
                            let sy = y * 2 + dy;
                            if sx < w && sy < h {
                                s += src(sx, sy, k);
                                n += 1;
                            }
                        }
                    }
                    row[x as usize * ch + k] = ((s + n / 2) / n) as u8;
                }
            }
        });
    (nw, nh, out)
}

impl MipChain {
    pub fn build(r: &Raster) -> MipChain {
        let ch = r.ch as usize;
        let mut levels: Vec<(u32, u32, Vec<u8>)> = Vec::new();
        if r.w <= 1 && r.h <= 1 {
            return MipChain { levels, ch: r.ch };
        }
        // seviye 1: döşemelerden (premultiplied)
        let first = downsample(r.w, r.h, ch, &|x, y, k| {
            if ch == 1 {
                r.get1(x, y) as u32
            } else {
                let p = r.get4(x, y);
                if k == 3 {
                    p[3] as u32
                } else {
                    (p[k] as u32 * p[3] as u32 + 127) / 255
                }
            }
        });
        levels.push(first);
        while levels.len() < 16 {
            let (w, h, ref data) = *levels.last().unwrap();
            if w <= 1 && h <= 1 {
                break;
            }
            let d = data.clone();
            let next = downsample(w, h, ch, &|x, y, k| {
                d[((y * w + x) as usize) * ch + k] as u32
            });
            levels.push(next);
        }
        MipChain { levels, ch: r.ch }
    }
}

type MipCache = Mutex<(HashMap<u64, Arc<MipChain>>, Vec<u64>)>;

fn mip_cache() -> &'static MipCache {
    static C: OnceLock<MipCache> = OnceLock::new();
    C.get_or_init(|| Mutex::new((HashMap::new(), Vec::new())))
}

/// Raster sürümüne göre önbelleklenmiş mip zinciri.
pub fn mips_for(r: &Raster) -> Arc<MipChain> {
    {
        let c = mip_cache().lock().unwrap();
        if let Some(m) = c.0.get(&r.rev) {
            return m.clone();
        }
    }
    let m = Arc::new(MipChain::build(r));
    let mut c = mip_cache().lock().unwrap();
    c.0.insert(r.rev, m.clone());
    c.1.push(r.rev);
    while c.1.len() > 48 {
        let old = c.1.remove(0);
        c.0.remove(&old);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_cow() {
        let w = 300;
        let h = 280;
        let mut data = vec![0u8; w * h * 4];
        for (i, b) in data.iter_mut().enumerate() {
            *b = (i % 251) as u8;
        }
        let r = Raster::from_buffer(w as u32, h as u32, 4, &data);
        assert_eq!(r.to_buffer(), data);
        let mut r2 = r.clone();
        r2.modify_region(0, 0, 10, 10, |_, _, px| px.copy_from_slice(&[1, 2, 3, 4]));
        // yalnızca bir döşeme kopyalandı
        assert_eq!(r.shared_tiles_with(&r2), r.tile_count() - 1);
        assert_eq!(r2.get4(5, 5), [1, 2, 3, 4]);
        assert_eq!(
            r.get4(5, 5),
            [
                data[(5 * w + 5) * 4],
                data[(5 * w + 5) * 4 + 1],
                data[(5 * w + 5) * 4 + 2],
                data[(5 * w + 5) * 4 + 3]
            ]
        );
        assert_ne!(r.rev, r2.rev);
    }

    #[test]
    fn mips() {
        let r = Raster::new(5, 3, 4, &[255, 0, 0, 255]);
        let m = MipChain::build(&r);
        assert_eq!((m.levels[0].0, m.levels[0].1), (3, 2));
        assert_eq!(&m.levels[0].2[0..4], &[255, 0, 0, 255]);
    }
}
