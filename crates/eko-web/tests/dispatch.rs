//! Web motoru komut dağıtıcısı (yerel olarak çalıştırılır; aynı kod wasm'a derlenir).
use eko_web::{Engine, Reply};
use serde_json::{json, Value};

fn call(e: &mut Engine, cmd: &str, a: Value, body: &[u8]) -> Reply {
    e.call(cmd, &a, body)
        .unwrap_or_else(|err| panic!("{cmd}: {err}"))
}
fn as_json(r: Reply) -> Value {
    match r {
        Reply::Json(v) => v,
        Reply::Bin(_) => panic!("JSON bekleniyordu"),
    }
}
fn as_bin(r: Reply) -> Vec<u8> {
    match r {
        Reply::Bin(b) => b,
        Reply::Json(_) => panic!("ikili bekleniyordu"),
    }
}

fn png_bytes(w: u32, h: u32) -> Vec<u8> {
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            px.extend_from_slice(&[(x % 256) as u8, (y % 256) as u8, 90, 255]);
        }
    }
    eko_core::export::encode_png(w, h, &px, 0).unwrap()
}

#[test]
fn web_flow_open_crop_export_project_roundtrip() {
    let mut e = Engine::new();
    let st = as_json(call(
        &mut e,
        "open_image_bytes",
        json!({"name": "foto.png"}),
        &png_bytes(1366, 768),
    ));
    assert_eq!(
        (st["width"].as_u64(), st["height"].as_u64()),
        (Some(1366), Some(768))
    );
    assert_eq!(st["title"], "foto");
    let st = as_json(call(
        &mut e,
        "fit_to_size",
        json!({"width": 900, "height": 600, "mode": "cover", "anchor": "center", "fill": null}),
        &[],
    ));
    assert_eq!(
        (st["width"].as_u64(), st["height"].as_u64()),
        (Some(900), Some(600))
    );
    let v = as_json(call(
        &mut e,
        "add_text",
        json!({"props": {"text": "Çağrı", "fontFamily": "Noto Sans", "fontSize": 40, "color": "#ffffffff", "align": "left", "lineHeight": 1.2, "bold": false, "italic": false, "shadow": null}, "x": 10, "y": 10, "above": null}),
        &[],
    ));
    assert!(v[0].as_u64().is_some());

    let opts = json!({"jpegQuality": 85, "jpegBackground": "#ffffffff", "webpQuality": 80, "webpLossless": false, "pngLevel": 1});
    for fmt in ["png", "jpeg", "webp"] {
        let b = as_bin(call(
            &mut e,
            "export_bytes",
            json!({"format": fmt, "options": opts, "size": {"mode": "document"}}),
            &[],
        ));
        let w = u32::from_le_bytes(b[0..4].try_into().unwrap());
        let h = u32::from_le_bytes(b[4..8].try_into().unwrap());
        assert_eq!((w, h), (900, 600));
        let img = image::load_from_memory(&b[8..]).unwrap();
        assert_eq!((img.width(), img.height()), (900, 600), "{fmt}");
    }

    // otomatik kurtarma: değişiklik varsa bayt, ikinci kez boş
    let snap = as_bin(call(&mut e, "autosave_snapshot", json!({}), &[]));
    assert!(!snap.is_empty());
    assert!(as_bin(call(&mut e, "autosave_snapshot", json!({}), &[])).is_empty());

    let proj = as_bin(call(&mut e, "project_bytes", json!({}), &[]));
    let st = as_json(call(
        &mut e,
        "mark_saved",
        json!({"name": "deneme.ekostudio"}),
        &[],
    ));
    assert_eq!(st["dirty"], false);
    assert_eq!(st["title"], "deneme.ekostudio");
    call(&mut e, "close_document", json!({}), &[]);
    let st = as_json(call(
        &mut e,
        "open_project_bytes",
        json!({"name": "deneme.ekostudio"}),
        &proj,
    ));
    assert_eq!(st["layers"].as_array().unwrap().len(), 2);
    assert_eq!(st["dirty"], false);

    let st = as_json(call(
        &mut e,
        "recovery_open_bytes",
        json!({"originalPath": "deneme.ekostudio"}),
        &snap,
    ));
    assert_eq!(st["dirty"], true);

    assert!(e.call("yok_boyle_komut", &json!({}), &[]).is_err());
    assert!(e.call("crop", &json!({"rect": "bozuk"}), &[]).is_err());
}

#[test]
fn web_compress_reports_and_hits_target() {
    let (w, h) = (1200u32, 800u32);
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            px.extend_from_slice(&[
                (x * 7 % 256) as u8,
                (y * 3 % 256) as u8,
                ((x ^ y) % 256) as u8,
                255,
            ]);
        }
    }
    let req = r##"{"format":"jpeg","mode":"target-size","quality":90,"targetBytes":150000,"png":{"level":2,"allowColorReduction":false,"maxColors":256},"jpegBackground":"#ffffffff"}"##;
    let out = eko_web::compress_rgba(w, h, &px, req, &|_, _| {}).unwrap();
    let n = u32::from_le_bytes(out[0..4].try_into().unwrap()) as usize;
    let report: Value = serde_json::from_slice(&out[4..4 + n]).unwrap();
    let bytes = &out[4 + n..];
    assert_eq!(report["size"].as_u64().unwrap() as usize, bytes.len());
    assert!(bytes.len() <= 150_000 && report["reached"] == true);
}
