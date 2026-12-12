//! Kabul testleri: kullanıcı spesifikasyonundaki "DOĞRULAMA" maddeleri.

use std::sync::atomic::AtomicBool;

use eko_core::blend::BlendMode;
use eko_core::color::Rgba;
use eko_core::compress::{compress, CompressMode, CompressRequest, JobStore, PngOptions};
use eko_core::doc::{LayerKind, ShapeKind, ShapeProps, TextProps};
use eko_core::export::{encode, render_output, EncodeOptions, ImageFormat, OutputSize};
use eko_core::geom::{Anchor, FitMode, RectF, Transform};
use eko_core::import::Decoded;
use eko_core::ops::NewMask;
use eko_core::paint::{BrushParams, PaintTarget};
use eko_core::render::{flatten, pick};
use eko_core::selection::SelMode;
use eko_core::session::{LayerPatch, MaskOp, SelShape, Session};

fn setup() {
    std::env::set_var("EKO_NO_SYSTEM_FONTS", "1");
}

/// 1366×768 test görseli: gri zemin, ortada 200×200 kırmızı kare.
fn test_image_1366() -> Decoded {
    let (w, h) = (1366u32, 768u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let in_sq = (583..783).contains(&x) && (284..484).contains(&y);
            let c = if in_sq {
                [255, 0, 0, 255]
            } else {
                [128, 128, 128, 255]
            };
            rgba[i..i + 4].copy_from_slice(&c);
        }
    }
    Decoded {
        width: w,
        height: h,
        rgba,
        warnings: vec![],
    }
}

/// Kırmızı bölgenin sınır kutusu (genişlik, yükseklik).
fn red_bbox(w: u32, h: u32, rgba: &[u8]) -> (u32, u32) {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if rgba[i] > 200 && rgba[i + 1] < 60 && rgba[i + 3] > 200 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    (x1 - x0 + 1, y1 - y0 + 1)
}

#[test]
fn exact_900x600_from_1366x768_without_stretch() {
    setup();
    let mut s = Session::new();
    s.open_image(test_image_1366(), "foto", None).unwrap();
    let doc = s.doc().unwrap();

    // 1) Dışa aktarma ölçüsü: kırparak doldur
    let cover = OutputSize::Custom {
        width: 900,
        height: 600,
        fit: FitMode::Cover,
        anchor: Anchor::Center,
        padding: None,
    };
    let (w, h, px) = render_output(doc, &cover).unwrap();
    assert_eq!((w, h), (900, 600));
    let (bw, bh) = red_bbox(w, h, &px);
    assert!(
        (bw as i32 - bh as i32).abs() <= 1,
        "kare kare kalmalı: {bw}×{bh}"
    );
    // ölçek 600/768 = 0.78125 → kare ≈ 156 px
    assert!((bw as f64 - 156.25).abs() <= 2.0, "{bw}");
    assert!(
        px.chunks(4).all(|p| p[3] == 255),
        "kırparak doldurda boşluk olmamalı"
    );

    // 2) Tamamını sığdır, boşluk ekle
    let contain = OutputSize::Custom {
        width: 900,
        height: 600,
        fit: FitMode::Contain,
        anchor: Anchor::Center,
        padding: None,
    };
    let (w, h, px) = render_output(doc, &contain).unwrap();
    assert_eq!((w, h), (900, 600));
    let (bw, bh) = red_bbox(w, h, &px);
    assert!((bw as i32 - bh as i32).abs() <= 1, "{bw}×{bh}");
    // üst satır boşluk (şeffaf), orta satır dolu
    assert_eq!(px[3], 0, "sığdırda üst boşluk şeffaf");
    assert_eq!(px[((300 * 900 + 450) * 4 + 3) as usize], 255);
    // görsel 900 × 506 alana sığar: (600-506)/2 ≈ 47 px boşluk
    let first_opaque_row = (0..600)
        .find(|&y| px[((y * 900 + 450) * 4 + 3) as usize] == 255)
        .unwrap();
    assert!((46..=48).contains(&first_opaque_row), "{first_opaque_row}");

    // 3) Belge işlemi: hedef ölçüyle kırpma (900:600 çerçeve)
    let frame = RectF::new(100.0, 0.0, 1152.0, 768.0); // 3:2
    s.crop(frame, Some((900, 600))).unwrap();
    let d = s.doc().unwrap();
    assert_eq!((d.width, d.height), (900, 600));
    let px = flatten(d);
    let (bw, bh) = red_bbox(900, 600, &px);
    assert!((bw as i32 - bh as i32).abs() <= 1, "{bw}×{bh}");
    // kaynak pikseller korunur: katman rasterı hâlâ 1366×768
    match &d.layers[0].kind {
        LayerKind::Raster(r) => assert_eq!((r.w, r.h), (1366, 768)),
        _ => panic!(),
    }

    // 4) Kodlanmış dosyanın ölçüsü de tam 900×600
    let bytes = encode(900, 600, &px, ImageFormat::Jpeg, &EncodeOptions::default()).unwrap();
    let dec = image::load_from_memory(&bytes).unwrap();
    assert_eq!((dec.width(), dec.height()), (900, 600));
}

#[test]
fn fit_to_size_document_op() {
    setup();
    let mut s = Session::new();
    s.open_image(test_image_1366(), "foto", None).unwrap();
    s.fit_to_size(
        900,
        600,
        FitMode::Contain,
        Anchor::Center,
        Some(Rgba::WHITE),
    )
    .unwrap();
    let d = s.doc().unwrap();
    assert_eq!((d.width, d.height), (900, 600));
    let px = flatten(d);
    assert_eq!(&px[0..4], &[255, 255, 255, 255], "boşluk beyaz dolgu");
    let (bw, bh) = red_bbox(900, 600, &px);
    assert!((bw as i32 - bh as i32).abs() <= 1);
}

fn build_rich_session() -> Session {
    let mut s = Session::new();
    s.new_document(400, 300, Some(Rgba::new(240, 240, 240, 255)))
        .unwrap();
    let bg = s.doc().unwrap().layers[0].id;
    // görsel katmanı
    let mut rgba = vec![0u8; 200 * 100 * 4];
    for (i, p) in rgba.chunks_mut(4).enumerate() {
        p.copy_from_slice(&[(i % 200) as u8, 100, 200, 255]);
    }
    let img = s
        .import_image(
            Decoded {
                width: 200,
                height: 100,
                rgba,
                warnings: vec![],
            },
            "Görsel",
            Some(bg),
            None,
        )
        .unwrap();
    s.set_transform(
        img,
        Transform {
            cx: 200.0,
            cy: 150.0,
            sx: 1.2,
            sy: 1.2,
            rotation: 15.0,
        },
        None,
    )
    .unwrap();
    // seçimden maske + maskeye fırça
    s.select_shape(
        SelShape::Ellipse,
        RectF::new(120.0, 90.0, 160.0, 120.0),
        SelMode::Replace,
    )
    .unwrap();
    s.add_mask(img, NewMask::FromSelection).unwrap();
    s.deselect();
    s.stroke_begin(
        img,
        PaintTarget::Mask,
        BrushParams {
            size: 20.0,
            hardness: 0.3,
            opacity: 1.0,
            color: Rgba::BLACK,
            erase: false,
        },
    )
    .unwrap();
    s.stroke_points(&[(150.0, 150.0), (250.0, 150.0)]).unwrap();
    s.stroke_end().unwrap();
    // şekil + yazı + kırpma maskesi + grup
    let shape = s
        .add_shape(
            ShapeProps {
                kind: ShapeKind::RoundedRect,
                w: 120.0,
                h: 80.0,
                stroke: Some(Rgba::BLACK),
                stroke_width: 3.0,
                ..Default::default()
            },
            20.0,
            20.0,
            Some(img),
        )
        .unwrap();
    s.patch_layer(
        shape,
        LayerPatch {
            blend: Some(BlendMode::Multiply),
            opacity: Some(0.7),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    let text = s
        .add_text(
            TextProps {
                text: "Çığ öğrencisi İzmir'de".into(),
                font_size: 28.0,
                color: Rgba::new(10, 20, 200, 255),
                bold: true,
                ..Default::default()
            },
            30.0,
            220.0,
            Some(shape),
        )
        .unwrap();
    let fill = s.add_empty_layer(Some(text)).unwrap();
    s.stroke_begin(
        fill,
        PaintTarget::Pixels,
        BrushParams {
            size: 60.0,
            hardness: 1.0,
            opacity: 1.0,
            color: Rgba::new(255, 200, 0, 255),
            erase: false,
        },
    )
    .unwrap();
    s.stroke_points(&[(20.0, 230.0), (380.0, 230.0)]).unwrap();
    s.stroke_end().unwrap();
    s.patch_layer(
        fill,
        LayerPatch {
            clip: Some(true),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    let g = s.group(&[shape, text, fill]).unwrap();
    s.patch_layer(
        g,
        LayerPatch {
            name: Some("Başlık grubu".into()),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    s.add_mask(g, NewMask::RevealAll).unwrap();
    s
}

#[test]
fn project_roundtrip_preserves_layers_masks_and_editability() {
    setup();
    let mut s = build_rich_session();
    let before = flatten(s.doc().unwrap());
    let st_before = s.state();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deneme.ekostudio");
    s.save_project(&path).unwrap();
    assert!(!s.state().dirty);

    let mut s2 = Session::new();
    s2.open_project(&path).unwrap();
    let after = flatten(s2.doc().unwrap());
    assert_eq!(before, after, "yeniden açılan proje aynı görünmeli");
    let st_after = s2.state();
    fn strip(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(m) => {
                m.remove("rev");
                m.values_mut().for_each(strip);
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut a = serde_json::to_value(&st_before.layers).unwrap();
    let mut b = serde_json::to_value(&st_after.layers).unwrap();
    strip(&mut a);
    strip(&mut b);
    assert_eq!(
        a, b,
        "katman ağacı, maskeler, dönüşümler, yazı/şekil özellikleri korunmalı"
    );

    // düzenlenebilirlik: yazı ve şekil hâlâ vektör/yazı katmanı
    let group = &st_after.layers[0];
    assert_eq!(group.kind, "group");
    assert!(group.mask.is_some());
    let kids = group.children.as_ref().unwrap();
    let text = kids.iter().find(|l| l.kind == "text").unwrap();
    assert_eq!(text.text.as_ref().unwrap().text, "Çığ öğrencisi İzmir'de");
    let shape = kids.iter().find(|l| l.kind == "shape").unwrap();
    assert_eq!(shape.blend, BlendMode::Multiply);
    let clipped = kids.iter().find(|l| l.clip).unwrap();
    assert_eq!(clipped.kind, "raster");
    let img = st_after.layers.iter().find(|l| l.name == "Görsel").unwrap();
    assert!(img.mask.as_ref().unwrap().enabled);

    // yazıyı yeniden açtıktan sonra düzenle
    let mut tp = text.text.clone().unwrap();
    tp.text = "Güncellendi".into();
    s2.set_text(text.id, tp, None).unwrap();
    assert_ne!(after, flatten(s2.doc().unwrap()));

    // bozuk dosya kontrollü hata verir
    let mut bytes = std::fs::read(&path).unwrap();
    let n = bytes.len();
    bytes.truncate(n / 2);
    let bad = dir.path().join("bozuk.ekostudio");
    std::fs::write(&bad, &bytes).unwrap();
    assert!(Session::new().open_project(&bad).is_err());
}

#[test]
fn atomic_save_does_not_clobber_on_failure() {
    setup();
    let mut s = build_rich_session();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.ekostudio");
    s.save_project(&path).unwrap();
    let good = std::fs::read(&path).unwrap();
    // var olmayan klasöre kayıt başarısız olmalı ve mevcut dosyaya dokunmamalı
    let bad_path = dir.path().join("yok").join("p.ekostudio");
    assert!(s.save_project(&bad_path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), good);
    // geçici dosya kalmamalı
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".eko-kayit-"))
        .collect();
    assert!(leftovers.is_empty());
}

fn approx(a: [u8; 4], b: [f32; 4], tol: f32) -> bool {
    a.iter()
        .zip(b.iter())
        .all(|(x, y)| (*x as f32 - y).abs() <= tol)
}

#[test]
fn mask_opacity_blend_applied_in_export() {
    setup();
    let bgc = [200.0f32, 100.0, 50.0];
    let top = [100.0f32, 150.0, 200.0];
    for mode in [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
    ] {
        let mut s = Session::new();
        s.new_document(100, 20, Some(Rgba::new(200, 100, 50, 255)))
            .unwrap();
        let bg = s.doc().unwrap().layers[0].id;
        let rgba: Vec<u8> = (0..100 * 20).flat_map(|_| [100u8, 150, 200, 255]).collect();
        let l = s
            .import_image(
                Decoded {
                    width: 100,
                    height: 20,
                    rgba,
                    warnings: vec![],
                },
                "üst",
                Some(bg),
                None,
            )
            .unwrap();
        s.patch_layer(
            l,
            LayerPatch {
                blend: Some(mode),
                opacity: Some(0.5),
                ..Default::default()
            },
            None,
        )
        .unwrap();
        // maske: sol yarı beyaz (göster), sağ yarı siyah (gizle); orta şerit gri
        s.select_shape(
            SelShape::Rect,
            RectF::new(0.0, 0.0, 50.0, 20.0),
            SelMode::Replace,
        )
        .unwrap();
        s.add_mask(l, NewMask::FromSelection).unwrap();
        s.deselect();
        let doc = s.doc().unwrap();
        let (w, h, px) = render_output(doc, &OutputSize::Document).unwrap();
        let png = encode(w, h, &px, ImageFormat::Png, &EncodeOptions::default()).unwrap();
        let dec = image::load_from_memory(&png).unwrap().to_rgba8();
        let at = |x: u32| dec.get_pixel(x, 10).0;
        let b = |cb: f32, cs: f32| -> f32 {
            let (cb, cs) = (cb / 255.0, cs / 255.0);
            let r = match mode {
                BlendMode::Normal => cs,
                BlendMode::Multiply => cb * cs,
                BlendMode::Screen => cb + cs - cb * cs,
                BlendMode::Overlay => {
                    if cb <= 0.5 {
                        2.0 * cb * cs
                    } else {
                        1.0 - 2.0 * (1.0 - cb) * (1.0 - cs)
                    }
                }
                _ => unreachable!(),
            };
            r * 255.0
        };
        let expected: [f32; 4] = [
            bgc[0] * 0.5 + b(bgc[0], top[0]) * 0.5,
            bgc[1] * 0.5 + b(bgc[1], top[1]) * 0.5,
            bgc[2] * 0.5 + b(bgc[2], top[2]) * 0.5,
            255.0,
        ];
        assert!(
            approx(at(10), expected, 1.5),
            "{mode:?}: {:?} beklenen {:?}",
            at(10),
            expected
        );
        assert!(
            approx(at(90), [bgc[0], bgc[1], bgc[2], 255.0], 0.5),
            "{mode:?} maskelenen alan arka plan olmalı: {:?}",
            at(90)
        );

        // maskeyi devre dışı bırakınca sağ taraf da karışır
        s.mask_op(l, MaskOp::Disable).unwrap();
        let p = pick(s.doc().unwrap(), 90.0, 10.0);
        assert!(approx(p, expected, 1.5), "{mode:?}");
    }
}

#[test]
fn gray_mask_partially_reveals() {
    setup();
    let mut s = Session::new();
    s.new_document(10, 10, Some(Rgba::BLACK)).unwrap();
    let bg = s.doc().unwrap().layers[0].id;
    let rgba: Vec<u8> = (0..100).flat_map(|_| [255u8, 255, 255, 255]).collect();
    let l = s
        .import_image(
            Decoded {
                width: 10,
                height: 10,
                rgba,
                warnings: vec![],
            },
            "beyaz",
            Some(bg),
            None,
        )
        .unwrap();
    s.add_mask(l, NewMask::RevealAll).unwrap();
    s.stroke_begin(
        l,
        PaintTarget::Mask,
        BrushParams {
            size: 100.0,
            hardness: 1.0,
            opacity: 1.0,
            color: Rgba::new(128, 128, 128, 255),
            erase: false,
        },
    )
    .unwrap();
    s.stroke_points(&[(5.0, 5.0)]).unwrap();
    s.stroke_end().unwrap();
    let p = pick(s.doc().unwrap(), 5.0, 5.0);
    assert!((p[0] as i32 - 128).abs() <= 1, "{p:?}");
}

#[test]
fn clipping_mask_shows_image_inside_shape_alpha() {
    setup();
    let mut s = Session::new();
    s.new_document(100, 100, None).unwrap();
    let base = s.doc().unwrap().layers[0].id;
    let shape = s
        .add_shape(
            ShapeProps {
                kind: ShapeKind::Rect,
                w: 40.0,
                h: 40.0,
                fill: Some(Rgba::WHITE),
                ..Default::default()
            },
            0.0,
            0.0,
            Some(base),
        )
        .unwrap();
    let rgba: Vec<u8> = (0..100 * 100).flat_map(|_| [0u8, 200, 0, 255]).collect();
    let img = s
        .import_image(
            Decoded {
                width: 100,
                height: 100,
                rgba,
                warnings: vec![],
            },
            "yeşil",
            Some(shape),
            None,
        )
        .unwrap();
    s.patch_layer(
        img,
        LayerPatch {
            clip: Some(true),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    let d = s.doc().unwrap();
    assert_eq!(pick(d, 20.0, 20.0), [0, 200, 0, 255]);
    assert_eq!(pick(d, 70.0, 70.0)[3], 0, "şekil dışında görünmemeli");
}

#[test]
fn brush_mask_and_other_ops_are_undoable() {
    setup();
    let mut s = Session::new();
    s.new_document(64, 64, Some(Rgba::WHITE)).unwrap();
    let id = s.doc().unwrap().layers[0].id;
    let base = flatten(s.doc().unwrap());

    // fırça: tek hareket = tek geri alma adımı
    s.stroke_begin(
        id,
        PaintTarget::Pixels,
        BrushParams {
            size: 10.0,
            hardness: 1.0,
            opacity: 1.0,
            color: Rgba::BLACK,
            erase: false,
        },
    )
    .unwrap();
    for i in 0..30 {
        s.stroke_points(&[(2.0 + i as f64 * 2.0, 32.0)]).unwrap();
    }
    s.stroke_end().unwrap();
    let painted = flatten(s.doc().unwrap());
    assert_ne!(base, painted);
    assert_eq!(s.state().undo_label.as_deref(), Some("Fırça"));
    assert!(s.undo().unwrap());
    assert_eq!(flatten(s.doc().unwrap()), base);
    assert!(s.redo().unwrap());
    assert_eq!(flatten(s.doc().unwrap()), painted);

    // silgi
    s.stroke_begin(
        id,
        PaintTarget::Pixels,
        BrushParams {
            size: 10.0,
            hardness: 1.0,
            opacity: 1.0,
            color: Rgba::BLACK,
            erase: true,
        },
    )
    .unwrap();
    s.stroke_points(&[(32.0, 10.0)]).unwrap();
    s.stroke_end().unwrap();
    assert_eq!(pick(s.doc().unwrap(), 32.0, 10.0)[3], 0);
    s.undo().unwrap();
    assert_eq!(pick(s.doc().unwrap(), 32.0, 10.0)[3], 255);

    // maske ekle + boya + ters çevir: her biri geri alınabilir
    s.add_mask(id, NewMask::RevealAll).unwrap();
    s.stroke_begin(
        id,
        PaintTarget::Mask,
        BrushParams {
            size: 16.0,
            hardness: 1.0,
            opacity: 1.0,
            color: Rgba::BLACK,
            erase: false,
        },
    )
    .unwrap();
    s.stroke_points(&[(10.0, 10.0)]).unwrap();
    s.stroke_end().unwrap();
    assert_eq!(pick(s.doc().unwrap(), 10.0, 10.0)[3], 0);
    s.mask_op(id, MaskOp::Invert).unwrap();
    assert_eq!(pick(s.doc().unwrap(), 10.0, 10.0)[3], 255);
    assert_eq!(pick(s.doc().unwrap(), 50.0, 50.0)[3], 0);
    s.undo().unwrap(); // ters çevirme
    assert_eq!(pick(s.doc().unwrap(), 10.0, 10.0)[3], 0);
    s.undo().unwrap(); // maske boyama
    assert_eq!(pick(s.doc().unwrap(), 10.0, 10.0)[3], 255);
    s.undo().unwrap(); // maske ekleme
    assert!(s.doc().unwrap().layers[0].mask.is_none());

    // kırpma ve ayarlar
    s.crop(RectF::new(10.0, 10.0, 20.0, 20.0), None).unwrap();
    assert_eq!(s.doc().unwrap().width, 20);
    s.undo().unwrap();
    assert_eq!(s.doc().unwrap().width, 64);
    let pre = flatten(s.doc().unwrap());
    s.adjust_preview(
        id,
        eko_core::adjust::AdjustParams {
            brightness: -80.0,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        flatten(s.doc().unwrap()),
        pre,
        "önizleme kaynak belgeyi değiştirmez"
    );
    s.adjust_cancel();
    assert_eq!(
        flatten(s.doc().unwrap()),
        pre,
        "iptal kaynak görüntüyü değiştirmez"
    );
    s.adjust_preview(
        id,
        eko_core::adjust::AdjustParams {
            brightness: -80.0,
            ..Default::default()
        },
    )
    .unwrap();
    s.adjust_apply().unwrap();
    assert_ne!(flatten(s.doc().unwrap()), pre);
    s.undo().unwrap();
    assert_eq!(flatten(s.doc().unwrap()), pre);
}

#[test]
fn brush_history_shares_unchanged_tiles() {
    setup();
    let mut s = Session::new();
    s.new_document(2048, 2048, Some(Rgba::WHITE)).unwrap();
    let id = s.doc().unwrap().layers[0].id;
    let before = s.doc().unwrap().clone();
    s.stroke_begin(id, PaintTarget::Pixels, BrushParams::default())
        .unwrap();
    s.stroke_points(&[(10.0, 10.0), (40.0, 40.0)]).unwrap();
    s.stroke_end().unwrap();
    let (LayerKind::Raster(a), LayerKind::Raster(b)) =
        (&before.layers[0].kind, &s.doc().unwrap().layers[0].kind)
    else {
        panic!()
    };
    // 8×8 = 64 döşemeden yalnızca dokunulan 1 tanesi kopyalanmış olmalı
    assert_eq!(a.shared_tiles_with(b), a.tile_count() - 1);
}

#[test]
fn locked_layers_reject_edits() {
    setup();
    let mut s = Session::new();
    s.new_document(32, 32, Some(Rgba::WHITE)).unwrap();
    let id = s.doc().unwrap().layers[0].id;
    s.patch_layer(
        id,
        LayerPatch {
            locked: Some(true),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert!(s
        .stroke_begin(id, PaintTarget::Pixels, BrushParams::default())
        .is_err());
    assert!(s.set_transform(id, Transform::default(), None).is_err());
    assert!(s.delete(&[id]).is_err());
    assert!(s
        .patch_layer(
            id,
            LayerPatch {
                opacity: Some(0.2),
                ..Default::default()
            },
            None
        )
        .is_err());
    assert!(s.add_mask(id, NewMask::RevealAll).is_err());
    // görünürlük ve kilit değiştirilebilir
    s.patch_layer(
        id,
        LayerPatch {
            visible: Some(false),
            ..Default::default()
        },
        None,
    )
    .unwrap();
}

#[test]
fn selection_limits_brush_and_copy_to_layer() {
    setup();
    let mut s = Session::new();
    s.new_document(50, 50, Some(Rgba::WHITE)).unwrap();
    let id = s.doc().unwrap().layers[0].id;
    s.select_shape(
        SelShape::Rect,
        RectF::new(0.0, 0.0, 25.0, 50.0),
        SelMode::Replace,
    )
    .unwrap();
    s.select_shape(
        SelShape::Rect,
        RectF::new(0.0, 0.0, 10.0, 50.0),
        SelMode::Subtract,
    )
    .unwrap();
    s.stroke_begin(
        id,
        PaintTarget::Pixels,
        BrushParams {
            size: 8.0,
            hardness: 1.0,
            opacity: 1.0,
            color: Rgba::BLACK,
            erase: false,
        },
    )
    .unwrap();
    s.stroke_points(&[(2.0, 25.0), (48.0, 25.0)]).unwrap();
    s.stroke_end().unwrap();
    let d = s.doc().unwrap();
    assert_eq!(pick(d, 5.0, 25.0), [255, 255, 255, 255], "çıkarılan alan");
    assert_eq!(pick(d, 15.0, 25.0), [0, 0, 0, 255], "seçili alan");
    assert_eq!(pick(d, 40.0, 25.0), [255, 255, 255, 255], "seçim dışı");
    let nid = s.selection_to_layer(id).unwrap();
    let l = s.doc().unwrap().find(nid).unwrap();
    assert_eq!(l.box_size(), (15.0, 50.0));
    s.invert_selection().unwrap();
    assert_eq!(s.selection().unwrap().at(5, 5), 255);
    s.select_wand(40.0, 40.0, 10, true, None, SelMode::Replace)
        .unwrap();
    assert!(s.selection().is_some());
}

#[test]
fn png_webp_transparency_and_jpeg_background() {
    setup();
    let mut s = Session::new();
    s.new_document(40, 40, None).unwrap();
    let id = s.doc().unwrap().layers[0].id;
    s.stroke_begin(
        id,
        PaintTarget::Pixels,
        BrushParams {
            size: 20.0,
            hardness: 1.0,
            opacity: 0.5,
            color: Rgba::new(0, 0, 255, 255),
            erase: false,
        },
    )
    .unwrap();
    s.stroke_points(&[(20.0, 20.0)]).unwrap();
    s.stroke_end().unwrap();
    let (w, h, px) = s.render_output(&OutputSize::Document).unwrap();
    let o = EncodeOptions {
        jpeg_background: Rgba::new(255, 0, 0, 255),
        ..Default::default()
    };

    let png = image::load_from_memory(&encode(w, h, &px, ImageFormat::Png, &o).unwrap())
        .unwrap()
        .to_rgba8();
    assert_eq!(png.get_pixel(0, 0).0[3], 0, "PNG şeffaf köşe");
    assert!(
        (png.get_pixel(20, 20).0[3] as i32 - 128).abs() <= 1,
        "PNG yarı saydam"
    );

    for lossless in [true, false] {
        let webp = image::load_from_memory(
            &encode(
                w,
                h,
                &px,
                ImageFormat::Webp,
                &EncodeOptions {
                    webp_lossless: lossless,
                    ..o
                },
            )
            .unwrap(),
        )
        .unwrap()
        .to_rgba8();
        assert_eq!(
            webp.get_pixel(0, 0).0[3],
            0,
            "WebP şeffaf köşe (kayıpsız={lossless})"
        );
        assert!(
            (webp.get_pixel(20, 20).0[3] as i32 - 128).abs() <= 3,
            "WebP alfa (kayıpsız={lossless})"
        );
    }

    let jpg = image::load_from_memory(&encode(w, h, &px, ImageFormat::Jpeg, &o).unwrap())
        .unwrap()
        .to_rgb8();
    let c = jpg.get_pixel(2, 2).0;
    assert!(
        c[0] > 240 && c[1] < 15 && c[2] < 15,
        "JPEG şeffaf alan seçilen arka planla dolmalı: {c:?}"
    );
    let m = jpg.get_pixel(20, 20).0; // %50 mavi + kırmızı
    assert!(
        (m[0] as i32 - 128).abs() < 12 && (m[2] as i32 - 128).abs() < 12,
        "{m:?}"
    );
}

/// Fotoğraf benzeri (yumuşak geçiş + doku + gürültü) sentetik görsel.
fn photo_like(w: u32, h: u32, seed: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity((w * h * 4) as usize);
    let mut st = seed.wrapping_mul(2654435761).max(1);
    for y in 0..h {
        for x in 0..w {
            st ^= st << 13;
            st ^= st >> 17;
            st ^= st << 5;
            let n = (st % 24) as f32 - 12.0;
            let fx = x as f32 / w as f32;
            let fy = y as f32 / h as f32;
            let t = ((fx * 23.0).sin() * (fy * 17.0).cos()) * 40.0;
            v.push((fx * 200.0 + t + n).clamp(0.0, 255.0) as u8);
            v.push((fy * 180.0 + 30.0 - t + n).clamp(0.0, 255.0) as u8);
            v.push(((1.0 - fx) * 150.0 + 60.0 + n).clamp(0.0, 255.0) as u8);
            v.push(255);
        }
    }
    v
}

#[test]
fn target_size_reached_or_honestly_reported() {
    setup();
    let (w, h) = (2400u32, 1600u32);
    let px = photo_like(w, h, 7);
    let original_png = encode(
        w,
        h,
        &px,
        ImageFormat::Png,
        &EncodeOptions {
            png_level: 0,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        original_png.len() > 4_000_000,
        "kaynak ≈5 MB olmalı: {}",
        original_png.len()
    );
    let cancel = AtomicBool::new(false);
    let noop = |_: f32, _: &str| {};

    // 5 MB → 258 KB (JPEG)
    for fmt in [ImageFormat::Jpeg, ImageFormat::Webp] {
        let req = CompressRequest {
            format: fmt,
            mode: CompressMode::TargetSize,
            quality: 90.0,
            target_bytes: 258_000,
            ..Default::default()
        };
        let r = compress(w, h, &px, &req, &noop, &cancel).unwrap();
        assert_eq!(
            r.report.reached,
            Some(true),
            "{fmt:?}: {}",
            r.report.message
        );
        assert!(r.bytes.len() as u64 <= 258_000);
        assert_eq!(
            r.report.size,
            r.bytes.len() as u64,
            "rapor gerçek baytları göstermeli"
        );
        assert_eq!(
            (r.report.width, r.report.height),
            (w, h),
            "çözünürlük korunmalı"
        );
        assert!(
            r.report.attempts.len() <= 9,
            "sınırlı arama: {}",
            r.report.attempts.len()
        );
        let dec = image::load_from_memory(&r.bytes).unwrap();
        assert_eq!((dec.width(), dec.height()), (w, h));
    }

    // ulaşılamayan hedef: dürüst rapor, ölçü küçültülmez
    let req = CompressRequest {
        format: ImageFormat::Jpeg,
        mode: CompressMode::TargetSize,
        quality: 90.0,
        target_bytes: 5_000,
        ..Default::default()
    };
    let r = compress(w, h, &px, &req, &noop, &cancel).unwrap();
    assert_eq!(r.report.reached, Some(false));
    assert!(r.report.size > 5_000);
    assert!(!r.report.suggestions.is_empty());
    assert!(r.report.message.contains("ulaşılamadı"));
    assert_eq!((r.report.width, r.report.height), (w, h));

    // PNG: renk azaltma izni yoksa görüntü değiştirilmez ve raporlanır
    let small = photo_like(300, 200, 3);
    let req = CompressRequest {
        format: ImageFormat::Png,
        mode: CompressMode::TargetSize,
        target_bytes: 20_000,
        png: PngOptions::default(),
        ..Default::default()
    };
    let r = compress(300, 200, &small, &req, &noop, &cancel).unwrap();
    assert_eq!(r.report.reached, Some(false));
    assert!(r.report.colors_used.is_none());
    // izin verilirse renk azaltma açıkça raporlanır
    let req = CompressRequest {
        png: PngOptions {
            allow_color_reduction: true,
            ..Default::default()
        },
        target_bytes: 60_000,
        ..req
    };
    let r = compress(300, 200, &small, &req, &noop, &cancel).unwrap();
    assert_eq!(r.report.reached, Some(true), "{}", r.report.message);
    assert!(r.report.colors_used.is_some());
    assert!(r.report.setting.contains("renk"));

    // iptal
    let c2 = AtomicBool::new(true);
    assert!(compress(
        w,
        h,
        &px,
        &CompressRequest {
            mode: CompressMode::TargetSize,
            ..Default::default()
        },
        &noop,
        &c2
    )
    .is_err());
}

#[test]
fn compression_preview_bytes_equal_saved_file() {
    setup();
    let (w, h) = (640u32, 480u32);
    let px = photo_like(w, h, 11);
    let cancel = AtomicBool::new(false);
    let req = CompressRequest {
        format: ImageFormat::Webp,
        mode: CompressMode::TargetSize,
        quality: 85.0,
        target_bytes: 40_000,
        ..Default::default()
    };
    let r = compress(w, h, &px, &req, &|_, _| {}, &cancel).unwrap();
    let mut jobs = JobStore::default();
    let id = jobs.insert(r);
    let preview = jobs.preview(id).unwrap().to_vec();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cikti.webp");
    let saved_report = jobs.save(id, &path).unwrap();
    let on_disk = std::fs::read(&path).unwrap();
    assert_eq!(
        preview, on_disk,
        "önizlemede ölçülen bayt dizisi diske yazılanla aynı olmalı"
    );
    assert_eq!(saved_report.size, on_disk.len() as u64);
    assert_eq!(std::fs::metadata(&path).unwrap().len(), saved_report.size);
}

#[test]
fn compression_does_not_modify_document() {
    setup();
    let mut s = build_rich_session();
    let before = flatten(s.doc().unwrap());
    let st = s.state();
    let (w, h, px) = s.render_output(&OutputSize::Document).unwrap();
    let _ = compress(
        w,
        h,
        &px,
        &CompressRequest::default(),
        &|_, _| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(flatten(s.doc().unwrap()), before);
    assert_eq!(s.state().change, st.change);
}

#[test]
fn text_layer_turkish_and_font_fallback_warning() {
    setup();
    let mut s = Session::new();
    s.new_document(300, 100, Some(Rgba::WHITE)).unwrap();
    let id = s
        .add_text(
            TextProps {
                text: "şğüİı".into(),
                font_family: "Olmayan Yazı Tipi".into(),
                ..Default::default()
            },
            10.0,
            10.0,
            None,
        )
        .unwrap();
    let st = s.state();
    let l = st.layers.iter().find(|l| l.id == id).unwrap();
    assert!(l.warning.as_ref().unwrap().contains("bulunamadı"));
    // sol-üst köşe tıklanan noktada
    let b = l.bounds.unwrap();
    assert!((b.x - 10.0).abs() < 1e-6 && (b.y - 10.0).abs() < 1e-6);
}

#[test]
fn history_coalesces_slider_drags() {
    setup();
    let mut s = Session::new();
    s.new_document(10, 10, Some(Rgba::WHITE)).unwrap();
    let id = s.doc().unwrap().layers[0].id;
    for i in 0..20 {
        s.patch_layer(
            id,
            LayerPatch {
                opacity: Some(1.0 - i as f32 * 0.02),
                ..Default::default()
            },
            Some("drag-1"),
        )
        .unwrap();
    }
    s.undo().unwrap();
    assert_eq!(s.doc().unwrap().layers[0].opacity, 1.0);
    assert!(!s.state().can_undo);
}

// ---------------------------------------------------------------- kılavuzlar

#[test]
fn guides_saved_undoable_and_follow_canvas_ops() {
    use eko_core::doc::Guide;
    let mut s = Session::new();
    s.new_document(1366, 768, Some(Rgba::WHITE)).unwrap();
    let g = vec![
        Guide {
            horizontal: false,
            pos: 683.0,
        },
        Guide {
            horizontal: true,
            pos: 100.25,
        },
        Guide {
            horizontal: false,
            pos: 1300.0,
        },
    ];
    s.set_guides(g, None).unwrap();
    let st = s.state();
    assert_eq!(st.guides.len(), 3);
    // yarım piksele yuvarlanır
    assert_eq!(st.guides[1].pos, 100.5);
    // tuval dışı reddedilir, belge değişmez
    assert!(s
        .set_guides(
            vec![Guide {
                horizontal: true,
                pos: 900.0
            }],
            None
        )
        .is_err());
    assert_eq!(s.state().guides.len(), 3);

    // proje kaydet / aç: kılavuzlar korunur
    let bytes = s.project_bytes().unwrap();
    let doc = eko_core::project::from_bytes(&bytes).unwrap();
    assert_eq!(doc.guides, s.state().guides);

    // kırpma kılavuzları kaydırır, dışarıda kalanı atar
    s.crop(
        RectF {
            x: 300.0,
            y: 50.0,
            w: 900.0,
            h: 600.0,
        },
        None,
    )
    .unwrap();
    let st = s.state();
    assert_eq!(
        st.guides,
        vec![
            Guide {
                horizontal: false,
                pos: 383.0
            },
            Guide {
                horizontal: true,
                pos: 50.5
            },
        ]
    );
    // 90° döndürme: dikey kılavuz yataya döner
    s.rotate_canvas(90).unwrap();
    let st = s.state();
    assert_eq!(st.width, 600);
    assert!(st
        .guides
        .iter()
        .any(|g| g.horizontal && (g.pos - 383.0).abs() < 1e-6));
    assert!(st
        .guides
        .iter()
        .any(|g| !g.horizontal && (g.pos - (600.0 - 50.5)).abs() < 1e-6));

    // geri al: önce döndürme, sonra kırpma, sonra kılavuz ekleme
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(s.state().guides.len(), 3);
    s.undo().unwrap();
    assert!(s.state().guides.is_empty());
}

#[test]
fn same_size_operations_are_noops() {
    setup();
    let mut s = Session::new();
    s.open_image(test_image_1366(), "foto", None).unwrap();
    s.crop(RectF::new(100.0, 0.0, 1152.0, 768.0), Some((900, 600)))
        .unwrap();
    s.mark_saved(std::path::Path::new("/tmp/eko-ayni-olcu.ekostudio"));
    let before = flatten(s.doc().unwrap());
    let st0 = s.state();

    // 900 × 600 belgeyi yine 900 × 600'e getirmek hiçbir şey yapmamalı
    s.resize_image(900, 600).unwrap();
    s.canvas_size(900, 600, Anchor::Center).unwrap();
    s.fit_to_size(900, 600, FitMode::Cover, Anchor::Center, None)
        .unwrap();
    s.fit_to_size(900, 600, FitMode::Contain, Anchor::Center, None)
        .unwrap();
    s.crop(RectF::new(0.0, 0.0, 900.0, 600.0), Some((900, 600)))
        .unwrap();
    s.crop(RectF::new(0.0, 0.0, 900.0, 600.0), None).unwrap();

    let st = s.state();
    assert!(!st.dirty, "aynı ölçü işlemleri belgeyi kirletmemeli");
    assert_eq!(st.change, st0.change, "yeni işlem kaydedilmemeli");
    assert_eq!(
        st.undo_label, st0.undo_label,
        "geri al hâlâ ilk kırpmayı göstermeli"
    );
    let d = s.doc().unwrap();
    assert_eq!((d.width, d.height), (900, 600));
    assert_eq!(flatten(d), before, "pikseller birebir aynı kalmalı");

    // Dışa aktarma: 900 × 600 hedef ölçü = belge ölçüsü, yeniden örnekleme yok
    let custom = OutputSize::Custom {
        width: 900,
        height: 600,
        fit: FitMode::Cover,
        anchor: Anchor::Center,
        padding: None,
    };
    let (_, _, a) = render_output(d, &custom).unwrap();
    let (_, _, b) = render_output(d, &OutputSize::Document).unwrap();
    assert_eq!(a, b);
    let (_, _, c) = render_output(d, &OutputSize::Percent { percent: 100.0 }).unwrap();
    assert_eq!(c, b);
}
