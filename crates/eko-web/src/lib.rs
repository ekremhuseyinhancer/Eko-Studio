//! Eko Studio web motoru. `eko-core` WebAssembly'e derlenir ve bir Web
//! Worker içinde çalışır. Masaüstündeki Tauri komutlarıyla aynı adları ve
//! argümanları (JSON, camelCase) kabul eder; böylece arayüz iki ortamda aynı
//! kodu kullanır. Dosya yolları yerine baytlar taşınır.
//!
//! Yanıt biçimi: ilk bayt 0 ise ardından UTF-8 JSON, 1 ise ham ikili veri.

use std::path::PathBuf;

use eko_core::adjust::AdjustParams;
use eko_core::color::Rgba;
use eko_core::compress::{compress, CompressRequest};
use eko_core::doc::{Guide, LayerId, ShapeProps, TextProps};
use eko_core::export::{encode, EncodeOptions, ImageFormat, OutputSize};
use eko_core::geom::{Anchor, FitMode, RectF, Transform};
use eko_core::import::decode_bytes;
use eko_core::ops::{Align, NewMask};
use eko_core::paint::{BrushParams, PaintTarget};
use eko_core::render::View;
use eko_core::selection::SelMode;
use eko_core::session::{LayerPatch, MaskOp, SelShape, Session};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type Res<T> = Result<T, String>;

pub enum Reply {
    Json(Value),
    Bin(Vec<u8>),
}

impl Reply {
    pub fn encode(self) -> Vec<u8> {
        match self {
            Reply::Json(v) => {
                let mut out = vec![0u8];
                out.extend(serde_json::to_vec(&v).unwrap_or_default());
                out
            }
            Reply::Bin(b) => {
                let mut out = Vec::with_capacity(b.len() + 1);
                out.push(1);
                out.extend(b);
                out
            }
        }
    }
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn json<T: Serialize>(v: T) -> Res<Reply> {
    serde_json::to_value(v).map(Reply::Json).map_err(err)
}

fn arg<T: DeserializeOwned>(a: &Value, k: &str) -> Res<T> {
    serde_json::from_value(a.get(k).cloned().unwrap_or(Value::Null))
        .map_err(|e| format!("Geçersiz argüman “{k}”: {e}"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ViewArg {
    out_w: u32,
    out_h: u32,
    x0: f64,
    y0: f64,
    scale: f64,
}

impl ViewArg {
    fn view(&self) -> Res<View> {
        if self.out_w == 0
            || self.out_h == 0
            || self.out_w > 8192
            || self.out_h > 8192
            || self.scale.is_nan()
            || self.scale <= 0.0
        {
            return Err("Geçersiz görünüm".into());
        }
        Ok(View {
            out_w: self.out_w,
            out_h: self.out_h,
            x0: self.x0,
            y0: self.y0,
            scale: self.scale,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum SelCmd {
    All,
    Deselect,
    Invert,
}

fn with_header(w: u32, h: u32, px: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + px.len());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&px);
    out
}

fn stem(name: &str) -> String {
    let n = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match n.rfind('.') {
        Some(i) if i > 0 => n[..i].to_string(),
        _ => n.to_string(),
    }
}

/// Oturum + son otomatik kayıt sayacı.
#[derive(Default)]
pub struct Engine {
    pub session: Session,
    last_autosave: u64,
}

impl Engine {
    pub fn new() -> Engine {
        Engine::default()
    }

    fn state(&mut self) -> Res<Reply> {
        json(self.session.state())
    }

    /// Tek giriş noktası: komut adı, JSON argümanlar, isteğe bağlı gövde.
    pub fn call(&mut self, cmd: &str, a: &Value, body: &[u8]) -> Res<Reply> {
        let s = &mut self.session;
        macro_rules! st {
            ($e:expr) => {{
                $e.map_err(err)?;
                return self.state();
            }};
        }
        macro_rules! with_id {
            ($e:expr) => {{
                let id = $e.map_err(err)?;
                return json((id, self.session.state()));
            }};
        }
        let k = |name: &str| -> Res<Option<String>> { arg(a, name) };
        match cmd {
            "get_state" => self.state(),
            "undo" => st!(s.undo()),
            "redo" => st!(s.redo()),
            "seal_history" => {
                s.seal_history();
                json(())
            }
            "list_fonts" => json(eko_core::text::engine().lock().map_err(err)?.families()),

            "new_document" => st!(s.new_document(
                arg(a, "width")?,
                arg(a, "height")?,
                arg::<Option<Rgba>>(a, "background")?
            )),
            // web: dosya baytları gövdede, ad ve boyut argümanda
            "open_image_bytes" => {
                let name: String = arg(a, "name")?;
                let d = decode_bytes(body).map_err(err)?;
                st!(s.open_image(d, &stem(&name), Some(body.len() as u64)))
            }
            "import_image_bytes" => {
                let name: Option<String> = arg(a, "name")?;
                let above: Option<LayerId> = arg(a, "above")?;
                let d = decode_bytes(body).map_err(err)?;
                let n = name
                    .map(|n| stem(&n))
                    .unwrap_or_else(|| "Yapıştırılan görsel".into());
                st!(s
                    .import_image(d, &n, above, Some(body.len() as u64))
                    .map(|_| ()))
            }
            "open_project_bytes" => {
                let name: String = arg(a, "name")?;
                let doc = eko_core::project::from_bytes(body).map_err(err)?;
                s.open_loaded(doc, PathBuf::from(name));
                self.state()
            }
            "project_bytes" => Ok(Reply::Bin(s.project_bytes().map_err(err)?)),
            "mark_saved" => {
                let name: String = arg(a, "name")?;
                s.mark_saved(&PathBuf::from(name));
                self.state()
            }
            "close_document" => {
                s.close();
                self.state()
            }

            "render" => {
                let v: ViewArg = arg(a, "view")?;
                Ok(Reply::Bin(s.render(v.view()?).map_err(err)?))
            }
            "render_selection" => {
                let v: ViewArg = arg(a, "view")?;
                Ok(Reply::Bin(s.render_selection(v.view()?).map_err(err)?))
            }
            "thumbnail" => {
                let size: u32 = arg(a, "size")?;
                let (w, h, px) = s
                    .thumbnail(arg(a, "id")?, size.min(256), arg(a, "mask")?)
                    .map_err(err)?;
                Ok(Reply::Bin(with_header(w, h, px)))
            }
            "pick_color" => json(
                s.pick_color(arg(a, "x")?, arg(a, "y")?, arg(a, "layer")?)
                    .map_err(err)?,
            ),

            "add_layer" => with_id!(s.add_empty_layer(arg(a, "above")?)),
            "add_text" => with_id!(s.add_text(
                arg::<TextProps>(a, "props")?,
                arg(a, "x")?,
                arg(a, "y")?,
                arg(a, "above")?
            )),
            "add_shape" => with_id!(s.add_shape_rotated(
                arg::<ShapeProps>(a, "props")?,
                arg(a, "x")?,
                arg(a, "y")?,
                arg::<Option<f64>>(a, "rotation")?.unwrap_or(0.0),
                arg(a, "above")?
            )),
            "duplicate_layers" => with_id!(s.duplicate(&arg::<Vec<LayerId>>(a, "ids")?)),
            "delete_layers" => st!(s.delete(&arg::<Vec<LayerId>>(a, "ids")?)),
            "move_layer" => st!(s.move_layer(arg(a, "id")?, arg(a, "parent")?, arg(a, "index")?)),
            "step_layer" => st!(s.step_layer(arg(a, "id")?, arg(a, "up")?)),
            "group_layers" => with_id!(s.group(&arg::<Vec<LayerId>>(a, "ids")?)),
            "ungroup" => with_id!(s.ungroup(arg(a, "id")?)),
            "patch_layer" => st!(s.patch_layer(
                arg(a, "id")?,
                arg::<LayerPatch>(a, "patch")?,
                k("key")?.as_deref()
            )),
            "set_transform" => st!(s.set_transform(
                arg(a, "id")?,
                arg::<Transform>(a, "transform")?,
                k("key")?.as_deref()
            )),
            "bake_shape" => st!(s.bake_shape_scale(arg(a, "id")?, k("key")?.as_deref())),
            "translate_layers" => st!(s.translate(
                &arg::<Vec<LayerId>>(a, "ids")?,
                arg(a, "dx")?,
                arg(a, "dy")?,
                k("key")?.as_deref()
            )),
            "set_guides" => {
                st!(s.set_guides(arg::<Vec<Guide>>(a, "guides")?, k("key")?.as_deref()))
            }
            "align_layers" => st!(s.align(
                &arg::<Vec<LayerId>>(a, "ids")?,
                arg::<Align>(a, "how")?,
                arg(a, "toCanvas")?
            )),
            "set_text" => st!(s.set_text(
                arg(a, "id")?,
                arg::<TextProps>(a, "props")?,
                k("key")?.as_deref()
            )),
            "set_shape" => st!(s.set_shape(
                arg(a, "id")?,
                arg::<ShapeProps>(a, "props")?,
                k("key")?.as_deref()
            )),
            "rasterize_layer" => st!(s.rasterize_layer(arg(a, "id")?)),
            "add_mask" => st!(s.add_mask(arg(a, "id")?, arg::<NewMask>(a, "how")?)),
            "mask_op" => st!(s.mask_op(arg(a, "id")?, arg::<MaskOp>(a, "op")?)),

            "select_shape" => st!(s.select_shape(
                arg::<SelShape>(a, "shape")?,
                arg::<RectF>(a, "rect")?,
                arg::<SelMode>(a, "mode")?
            )),
            "select_lasso" => st!(s.select_lasso(
                &arg::<Vec<(f64, f64)>>(a, "points")?,
                arg::<SelMode>(a, "mode")?
            )),
            "select_wand" => st!(s.select_wand(
                arg(a, "x")?,
                arg(a, "y")?,
                arg(a, "tolerance")?,
                arg(a, "contiguous")?,
                arg(a, "layer")?,
                arg::<SelMode>(a, "mode")?
            )),
            "selection_cmd" => st!(match arg::<SelCmd>(a, "cmd")? {
                SelCmd::All => s.select_all(),
                SelCmd::Deselect => {
                    s.deselect();
                    Ok(())
                }
                SelCmd::Invert => s.invert_selection(),
            }),
            "feather_selection" => st!(s.feather_selection(arg(a, "radius")?)),
            "selection_to_layer" => with_id!(s.selection_to_layer(arg(a, "id")?)),

            "stroke_begin" => {
                s.stroke_begin(
                    arg(a, "id")?,
                    arg::<PaintTarget>(a, "target")?,
                    arg::<BrushParams>(a, "params")?,
                )
                .map_err(err)?;
                json(())
            }
            "stroke_points" => {
                s.stroke_points(&arg::<Vec<(f64, f64)>>(a, "points")?)
                    .map_err(err)?;
                json(())
            }
            "stroke_end" => st!(s.stroke_end()),

            "adjust_preview" => {
                s.adjust_preview(arg(a, "id")?, arg::<AdjustParams>(a, "params")?)
                    .map_err(err)?;
                json(())
            }
            "adjust_apply" => st!(s.adjust_apply()),
            "adjust_cancel" => {
                s.adjust_cancel();
                self.state()
            }

            "crop" => st!(s.crop(arg::<RectF>(a, "rect")?, arg(a, "target")?)),
            "resize_image" => st!(s.resize_image(arg(a, "width")?, arg(a, "height")?)),
            "canvas_size" => st!(s.canvas_size(
                arg(a, "width")?,
                arg(a, "height")?,
                arg::<Anchor>(a, "anchor")?
            )),
            "rotate_canvas" => st!(s.rotate_canvas(arg(a, "degrees")?)),
            "flip_canvas" => st!(s.flip_canvas(arg(a, "horizontal")?)),
            "fit_to_size" => st!(s.fit_to_size(
                arg(a, "width")?,
                arg(a, "height")?,
                arg::<FitMode>(a, "mode")?,
                arg::<Anchor>(a, "anchor")?,
                arg::<Option<Rgba>>(a, "fill")?
            )),

            "output_dims" => {
                let size: OutputSize = arg(a, "size")?;
                json(eko_core::export::output_dims(s.doc().map_err(err)?, &size).map_err(err)?)
            }
            "output_rgba" => {
                let size: OutputSize = arg(a, "size")?;
                let (w, h, px) = s.render_output(&size).map_err(err)?;
                Ok(Reply::Bin(with_header(w, h, px)))
            }
            // web "Normal kaydet": kodlanmış dosya baytları ([w][h][dosya])
            "export_bytes" => {
                let size: OutputSize = arg(a, "size")?;
                let format: ImageFormat = arg(a, "format")?;
                let options: EncodeOptions = arg(a, "options")?;
                let (w, h, px) = s.render_output(&size).map_err(err)?;
                let bytes = encode(w, h, &px, format, &options).map_err(err)?;
                Ok(Reply::Bin(with_header(w, h, bytes)))
            }
            "source_file_size" => json(s.source_file_size),

            // otomatik kurtarma: değişiklik varsa proje baytları, yoksa boş
            "autosave_snapshot" => {
                let change = s.change_counter();
                if !s.is_dirty() || self.last_autosave == change {
                    return Ok(Reply::Bin(vec![]));
                }
                self.last_autosave = change;
                Ok(Reply::Bin(self.session.project_bytes().map_err(err)?))
            }
            "recovery_open_bytes" => {
                let original: Option<String> = arg(a, "originalPath")?;
                st!(s.open_recovery_bytes(body, original.map(PathBuf::from)))
            }
            _ => Err(format!("Bilinmeyen komut: {cmd}")),
        }
    }
}

/// Sıkıştırma (ayrı worker'da, iptal = worker'ı sonlandırmak). Çıktı:
/// [rapor JSON uzunluğu: u32 LE][rapor JSON][kodlanmış dosya baytları].
pub fn compress_rgba(
    w: u32,
    h: u32,
    rgba: &[u8],
    request_json: &str,
    progress: &dyn Fn(f32, &str),
) -> Res<Vec<u8>> {
    let req: CompressRequest = serde_json::from_str(request_json).map_err(err)?;
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let c = compress(w, h, rgba, &req, progress, &cancel).map_err(err)?;
    let report = serde_json::to_vec(&c.report).map_err(err)?;
    let mut out = Vec::with_capacity(4 + report.len() + c.bytes.len());
    out.extend_from_slice(&(report.len() as u32).to_le_bytes());
    out.extend_from_slice(&report);
    out.extend_from_slice(&c.bytes);
    Ok(out)
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(start)]
    pub fn start() {
        console_error_panic_hook::set_once();
    }

    #[wasm_bindgen]
    pub struct WebEngine(super::Engine);

    #[wasm_bindgen]
    impl WebEngine {
        #[wasm_bindgen(constructor)]
        pub fn new() -> WebEngine {
            WebEngine(super::Engine::new())
        }

        /// `args` JSON metnidir; hata metni JS istisnası olarak döner.
        pub fn call(&mut self, cmd: &str, args: &str, body: &[u8]) -> Result<Vec<u8>, JsError> {
            let a: serde_json::Value = if args.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::from_str(args).map_err(|e| JsError::new(&e.to_string()))?
            };
            self.0
                .call(cmd, &a, body)
                .map(super::Reply::encode)
                .map_err(|e| JsError::new(&e))
        }
    }

    #[wasm_bindgen]
    pub fn compress_rgba(
        w: u32,
        h: u32,
        rgba: &[u8],
        request_json: &str,
        progress: &js_sys::Function,
    ) -> Result<Vec<u8>, JsError> {
        super::compress_rgba(w, h, rgba, request_json, &|f, m| {
            let _ = progress.call2(
                &JsValue::NULL,
                &JsValue::from_f64(f as f64),
                &JsValue::from_str(m),
            );
        })
        .map_err(|e| JsError::new(&e))
    }
}
