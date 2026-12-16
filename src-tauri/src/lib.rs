//! Eko Studio masaüstü kabuğu (Tauri v2). Tüm iş mantığı `eko-core`
//! crate'indedir; buradaki komutlar ince sarmalayıcılardır. Ağır işlemler
//! (açma, kaydetme, dışa aktarma, sıkıştırma) arka plan iş parçacığında
//! çalışır; arayüz donmaz. Dosyalar yalnızca kullanıcının seçtiği yerlere
//! yazılır, hiçbir yere gönderilmez.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eko_core::adjust::AdjustParams;
use eko_core::color::Rgba;
use eko_core::compress::{compress, CompressReport, CompressRequest, JobStore};
use eko_core::doc::{LayerId, ShapeProps, TextProps};
use eko_core::export::{encode, EncodeOptions, ImageFormat, OutputSize};
use eko_core::geom::{Anchor, FitMode, RectF, Transform};
use eko_core::import::{decode_bytes, decode_file, Decoded};
use eko_core::ops::{Align, NewMask};
use eko_core::paint::{BrushParams, PaintTarget};
use eko_core::render::View;
use eko_core::selection::SelMode;
use eko_core::session::{DocState, LayerPatch, MaskOp, SelShape, Session};
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Manager, State};

type Res<T> = Result<T, String>;

#[derive(Default)]
struct AppState {
    session: Mutex<Session>,
    jobs: Mutex<JobStore>,
    cancels: Mutex<HashMap<u64, Arc<AtomicBool>>>,
    next_cancel: Mutex<u64>,
    last_autosave: Mutex<u64>,
    /// İşletim sisteminden gelen "bununla aç" dosyaları (komut satırı veya
    /// macOS açma olayı); arayüz hazır olunca alınır.
    pending_open: Mutex<Vec<String>>,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn with<T>(st: &AppState, f: impl FnOnce(&mut Session) -> eko_core::Result<T>) -> Res<T> {
    let mut s = st.session.lock().map_err(err)?;
    f(&mut s).map_err(err)
}

fn state_of(st: &AppState) -> Res<DocState> {
    Ok(st.session.lock().map_err(err)?.state())
}

/// Ağır işi engelleyici iş parçacığında çalıştırır.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

fn file_name(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Görsel".into())
}

// ---------------------------------------------------------------- durum

#[tauri::command]
async fn get_state(st: State<'_, AppState>) -> Res<DocState> {
    state_of(&st)
}

#[tauri::command]
async fn undo(st: State<'_, AppState>) -> Res<DocState> {
    with(&st, |s| s.undo())?;
    state_of(&st)
}

#[tauri::command]
async fn redo(st: State<'_, AppState>) -> Res<DocState> {
    with(&st, |s| s.redo())?;
    state_of(&st)
}

#[tauri::command]
async fn seal_history(st: State<'_, AppState>) -> Res<()> {
    with(&st, |s| {
        s.seal_history();
        Ok(())
    })
}

#[tauri::command]
async fn list_fonts() -> Res<Vec<String>> {
    blocking(|| Ok(eko_core::text::engine().lock().map_err(err)?.families())).await
}

// ---------------------------------------------------------------- belge

#[tauri::command]
async fn new_document(
    st: State<'_, AppState>,
    width: u32,
    height: u32,
    background: Option<Rgba>,
) -> Res<DocState> {
    with(&st, |s| s.new_document(width, height, background))?;
    state_of(&st)
}

#[tauri::command]
async fn open_image(app: AppHandle, path: String) -> Res<DocState> {
    let p = PathBuf::from(&path);
    let size = std::fs::metadata(&p).ok().map(|m| m.len());
    let d = blocking(move || decode_file(&PathBuf::from(path)).map_err(err)).await?;
    let st = app.state::<AppState>();
    with(&st, |s| s.open_image(d, &file_name(&p), size))?;
    state_of(&st)
}

#[tauri::command]
async fn import_image(app: AppHandle, path: String, above: Option<LayerId>) -> Res<DocState> {
    let p = PathBuf::from(&path);
    let size = std::fs::metadata(&p).ok().map(|m| m.len());
    let d = blocking(move || decode_file(&PathBuf::from(path)).map_err(err)).await?;
    let st = app.state::<AppState>();
    with(&st, |s| {
        s.import_image(d, &file_name(&p), above, size).map(|_| ())
    })?;
    state_of(&st)
}

/// Panodaki görseli katman olarak ekler (yoksa yeni belge açar).
#[tauri::command]
async fn paste_image(app: AppHandle, above: Option<LayerId>) -> Res<DocState> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    let img = app
        .clipboard()
        .read_image()
        .map_err(|_| "Panoda görsel bulunamadı.".to_string())?;
    let d = Decoded {
        width: img.width(),
        height: img.height(),
        rgba: img.rgba().to_vec(),
        warnings: vec![],
    };
    eko_core::limits::check_dims(d.width, d.height).map_err(err)?;
    let st = app.state::<AppState>();
    with(&st, |s| {
        s.import_image(d, "Yapıştırılan görsel", above, None)
            .map(|_| ())
    })?;
    state_of(&st)
}

/// Web görünümünden gelen kodlanmış görsel baytları (ör. panodan dosya).
#[tauri::command]
async fn import_image_bytes(app: AppHandle, request: tauri::ipc::Request<'_>) -> Res<DocState> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Beklenmeyen veri".into());
    };
    let above = request
        .headers()
        .get("x-above")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<LayerId>().ok());
    let bytes = bytes.clone();
    let d = blocking(move || decode_bytes(&bytes).map_err(err)).await?;
    let st = app.state::<AppState>();
    with(&st, |s| {
        s.import_image(d, "Yapıştırılan görsel", above, None)
            .map(|_| ())
    })?;
    state_of(&st)
}

#[tauri::command]
async fn open_project(app: AppHandle, path: String) -> Res<DocState> {
    let p = PathBuf::from(path);
    let doc = blocking(move || eko_core::project::load(&p).map(|d| (d, p)).map_err(err)).await?;
    let st = app.state::<AppState>();
    let (doc, p) = doc;
    with(&st, |s| {
        s.open_loaded(doc, p);
        Ok(())
    })?;
    state_of(&st)
}

#[tauri::command]
async fn save_project(app: AppHandle, path: String) -> Res<DocState> {
    let st = app.state::<AppState>();
    let (bytes, id) = with(&st, |s| Ok((s.project_bytes()?, s.doc()?.id.clone())))?;
    let p = PathBuf::from(&path);
    let p2 = p.clone();
    blocking(move || eko_core::export::write_atomic(&p2, &bytes).map_err(err)).await?;
    {
        let mut s = st.session.lock().map_err(err)?;
        s.mark_saved(&p);
    }
    remove_recovery(&app, &id);
    state_of(&st)
}

#[tauri::command]
async fn close_document(app: AppHandle) -> Res<DocState> {
    let st = app.state::<AppState>();
    let id = with(&st, |s| Ok(s.doc().ok().map(|d| d.id.clone())))?;
    with(&st, |s| {
        s.close();
        Ok(())
    })?;
    if let Some(id) = id {
        remove_recovery(&app, &id);
    }
    state_of(&st)
}

// ---------------------------------------------------------------- render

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

#[tauri::command]
async fn render(st: State<'_, AppState>, view: ViewArg) -> Res<Response> {
    let v = view.view()?;
    let bytes = with(&st, |s| s.render(v))?;
    Ok(Response::new(bytes))
}

#[tauri::command]
async fn render_selection(st: State<'_, AppState>, view: ViewArg) -> Res<Response> {
    let v = view.view()?;
    let bytes = with(&st, |s| s.render_selection(v))?;
    Ok(Response::new(bytes))
}

/// [w:u32 LE][h:u32 LE][RGBA...]
#[tauri::command]
async fn thumbnail(st: State<'_, AppState>, id: LayerId, size: u32, mask: bool) -> Res<Response> {
    let (w, h, px) = with(&st, |s| s.thumbnail(id, size.min(256), mask))?;
    let mut out = Vec::with_capacity(8 + px.len());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&px);
    Ok(Response::new(out))
}

#[tauri::command]
async fn pick_color(st: State<'_, AppState>, x: f64, y: f64, layer: Option<LayerId>) -> Res<Rgba> {
    with(&st, |s| s.pick_color(x, y, layer))
}

// ---------------------------------------------------------------- katmanlar

#[tauri::command]
async fn add_layer(st: State<'_, AppState>, above: Option<LayerId>) -> Res<(LayerId, DocState)> {
    let id = with(&st, |s| s.add_empty_layer(above))?;
    Ok((id, state_of(&st)?))
}

#[tauri::command]
async fn add_text(
    st: State<'_, AppState>,
    props: TextProps,
    x: f64,
    y: f64,
    above: Option<LayerId>,
) -> Res<(LayerId, DocState)> {
    let id = with(&st, |s| s.add_text(props, x, y, above))?;
    Ok((id, state_of(&st)?))
}

#[tauri::command]
async fn add_shape(
    st: State<'_, AppState>,
    props: ShapeProps,
    x: f64,
    y: f64,
    above: Option<LayerId>,
    rotation: Option<f64>,
) -> Res<(LayerId, DocState)> {
    let id = with(&st, |s| {
        s.add_shape_rotated(props, x, y, rotation.unwrap_or(0.0), above)
    })?;
    Ok((id, state_of(&st)?))
}

#[tauri::command]
async fn duplicate_layers(
    st: State<'_, AppState>,
    ids: Vec<LayerId>,
) -> Res<(Vec<LayerId>, DocState)> {
    let v = with(&st, |s| s.duplicate(&ids))?;
    Ok((v, state_of(&st)?))
}

#[tauri::command]
async fn delete_layers(st: State<'_, AppState>, ids: Vec<LayerId>) -> Res<DocState> {
    with(&st, |s| s.delete(&ids))?;
    state_of(&st)
}

#[tauri::command]
async fn move_layer(
    st: State<'_, AppState>,
    id: LayerId,
    parent: Option<LayerId>,
    index: usize,
) -> Res<DocState> {
    with(&st, |s| s.move_layer(id, parent, index))?;
    state_of(&st)
}

#[tauri::command]
async fn step_layer(st: State<'_, AppState>, id: LayerId, up: bool) -> Res<DocState> {
    with(&st, |s| s.step_layer(id, up))?;
    state_of(&st)
}

#[tauri::command]
async fn group_layers(st: State<'_, AppState>, ids: Vec<LayerId>) -> Res<(LayerId, DocState)> {
    let g = with(&st, |s| s.group(&ids))?;
    Ok((g, state_of(&st)?))
}

#[tauri::command]
async fn ungroup(st: State<'_, AppState>, id: LayerId) -> Res<(Vec<LayerId>, DocState)> {
    let v = with(&st, |s| s.ungroup(id))?;
    Ok((v, state_of(&st)?))
}

#[tauri::command]
async fn patch_layer(
    st: State<'_, AppState>,
    id: LayerId,
    patch: LayerPatch,
    key: Option<String>,
) -> Res<DocState> {
    with(&st, |s| s.patch_layer(id, patch, key.as_deref()))?;
    state_of(&st)
}

#[tauri::command]
async fn set_transform(
    st: State<'_, AppState>,
    id: LayerId,
    transform: Transform,
    key: Option<String>,
) -> Res<DocState> {
    with(&st, |s| s.set_transform(id, transform, key.as_deref()))?;
    state_of(&st)
}

#[tauri::command]
async fn bake_shape(st: State<'_, AppState>, id: LayerId, key: Option<String>) -> Res<DocState> {
    with(&st, |s| s.bake_shape_scale(id, key.as_deref()))?;
    state_of(&st)
}

#[tauri::command]
async fn translate_layers(
    st: State<'_, AppState>,
    ids: Vec<LayerId>,
    dx: f64,
    dy: f64,
    key: Option<String>,
) -> Res<DocState> {
    with(&st, |s| s.translate(&ids, dx, dy, key.as_deref()))?;
    state_of(&st)
}

#[tauri::command]
async fn set_guides(
    st: State<'_, AppState>,
    guides: Vec<eko_core::doc::Guide>,
    key: Option<String>,
) -> Res<DocState> {
    with(&st, |s| s.set_guides(guides, key.as_deref()))?;
    state_of(&st)
}

/// Komut satırı argümanlarından açılacak dosyalar (Windows/Linux dosya
/// ilişkilendirmesi `eko-studio <dosya>` biçiminde çağırır).
fn files_from_args(args: impl Iterator<Item = String>) -> Vec<String> {
    args.skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(|a| a.strip_prefix("file://").map(str::to_owned).unwrap_or(a))
        .filter(|a| Path::new(a).is_file())
        .collect()
}

#[tauri::command]
fn take_open_requests(st: State<'_, AppState>) -> Vec<String> {
    std::mem::take(&mut *st.pending_open.lock().unwrap())
}

#[tauri::command]
async fn align_layers(
    st: State<'_, AppState>,
    ids: Vec<LayerId>,
    how: Align,
    to_canvas: bool,
) -> Res<DocState> {
    with(&st, |s| s.align(&ids, how, to_canvas))?;
    state_of(&st)
}

#[tauri::command]
async fn set_text(
    st: State<'_, AppState>,
    id: LayerId,
    props: TextProps,
    key: Option<String>,
) -> Res<DocState> {
    with(&st, |s| s.set_text(id, props, key.as_deref()))?;
    state_of(&st)
}

#[tauri::command]
async fn set_shape(
    st: State<'_, AppState>,
    id: LayerId,
    props: ShapeProps,
    key: Option<String>,
) -> Res<DocState> {
    with(&st, |s| s.set_shape(id, props, key.as_deref()))?;
    state_of(&st)
}

#[tauri::command]
async fn rasterize_layer(st: State<'_, AppState>, id: LayerId) -> Res<DocState> {
    with(&st, |s| s.rasterize_layer(id))?;
    state_of(&st)
}

#[tauri::command]
async fn add_mask(st: State<'_, AppState>, id: LayerId, how: NewMask) -> Res<DocState> {
    with(&st, |s| s.add_mask(id, how))?;
    state_of(&st)
}

#[tauri::command]
async fn mask_op(st: State<'_, AppState>, id: LayerId, op: MaskOp) -> Res<DocState> {
    with(&st, |s| s.mask_op(id, op))?;
    state_of(&st)
}

// ---------------------------------------------------------------- seçim

#[tauri::command]
async fn select_shape(
    st: State<'_, AppState>,
    shape: SelShape,
    rect: RectF,
    mode: SelMode,
) -> Res<DocState> {
    with(&st, |s| s.select_shape(shape, rect, mode))?;
    state_of(&st)
}

#[tauri::command]
async fn select_lasso(
    st: State<'_, AppState>,
    points: Vec<(f64, f64)>,
    mode: SelMode,
) -> Res<DocState> {
    with(&st, |s| s.select_lasso(&points, mode))?;
    state_of(&st)
}

#[tauri::command]
async fn select_wand(
    st: State<'_, AppState>,
    x: f64,
    y: f64,
    tolerance: u8,
    contiguous: bool,
    layer: Option<LayerId>,
    mode: SelMode,
) -> Res<DocState> {
    with(&st, |s| {
        s.select_wand(x, y, tolerance, contiguous, layer, mode)
    })?;
    state_of(&st)
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum SelCmd {
    All,
    Deselect,
    Invert,
}

#[tauri::command]
async fn selection_cmd(st: State<'_, AppState>, cmd: SelCmd) -> Res<DocState> {
    with(&st, |s| match cmd {
        SelCmd::All => s.select_all(),
        SelCmd::Deselect => {
            s.deselect();
            Ok(())
        }
        SelCmd::Invert => s.invert_selection(),
    })?;
    state_of(&st)
}

#[tauri::command]
async fn feather_selection(st: State<'_, AppState>, radius: f32) -> Res<DocState> {
    with(&st, |s| s.feather_selection(radius))?;
    state_of(&st)
}

#[tauri::command]
async fn selection_to_layer(st: State<'_, AppState>, id: LayerId) -> Res<(LayerId, DocState)> {
    let nid = with(&st, |s| s.selection_to_layer(id))?;
    Ok((nid, state_of(&st)?))
}

// ---------------------------------------------------------------- fırça

#[tauri::command]
async fn stroke_begin(
    st: State<'_, AppState>,
    id: LayerId,
    target: PaintTarget,
    params: BrushParams,
) -> Res<()> {
    with(&st, |s| s.stroke_begin(id, target, params))
}

#[tauri::command]
async fn stroke_points(st: State<'_, AppState>, points: Vec<(f64, f64)>) -> Res<()> {
    with(&st, |s| s.stroke_points(&points))
}

#[tauri::command]
async fn stroke_end(st: State<'_, AppState>) -> Res<DocState> {
    with(&st, |s| s.stroke_end())?;
    state_of(&st)
}

// ---------------------------------------------------------------- ayarlar

#[tauri::command]
async fn adjust_preview(app: AppHandle, id: LayerId, params: AdjustParams) -> Res<()> {
    blocking(move || {
        let st = app.state::<AppState>();
        with(&st, |s| s.adjust_preview(id, params))
    })
    .await
}

#[tauri::command]
async fn adjust_apply(st: State<'_, AppState>) -> Res<DocState> {
    with(&st, |s| s.adjust_apply())?;
    state_of(&st)
}

#[tauri::command]
async fn adjust_cancel(st: State<'_, AppState>) -> Res<DocState> {
    with(&st, |s| {
        s.adjust_cancel();
        Ok(())
    })?;
    state_of(&st)
}

// ---------------------------------------------------------------- görüntü

#[tauri::command]
async fn crop(st: State<'_, AppState>, rect: RectF, target: Option<(u32, u32)>) -> Res<DocState> {
    with(&st, |s| s.crop(rect, target))?;
    state_of(&st)
}

#[tauri::command]
async fn resize_image(st: State<'_, AppState>, width: u32, height: u32) -> Res<DocState> {
    with(&st, |s| s.resize_image(width, height))?;
    state_of(&st)
}

#[tauri::command]
async fn canvas_size(
    st: State<'_, AppState>,
    width: u32,
    height: u32,
    anchor: Anchor,
) -> Res<DocState> {
    with(&st, |s| s.canvas_size(width, height, anchor))?;
    state_of(&st)
}

#[tauri::command]
async fn rotate_canvas(st: State<'_, AppState>, degrees: i32) -> Res<DocState> {
    with(&st, |s| s.rotate_canvas(degrees))?;
    state_of(&st)
}

#[tauri::command]
async fn flip_canvas(st: State<'_, AppState>, horizontal: bool) -> Res<DocState> {
    with(&st, |s| s.flip_canvas(horizontal))?;
    state_of(&st)
}

#[tauri::command]
async fn fit_to_size(
    st: State<'_, AppState>,
    width: u32,
    height: u32,
    mode: FitMode,
    anchor: Anchor,
    fill: Option<Rgba>,
) -> Res<DocState> {
    with(&st, |s| s.fit_to_size(width, height, mode, anchor, fill))?;
    state_of(&st)
}

// ---------------------------------------------------------------- dışa aktarma

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    job: u64,
    fraction: f32,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportResult {
    path: String,
    bytes: u64,
    width: u32,
    height: u32,
}

#[tauri::command]
async fn output_dims(st: State<'_, AppState>, size: OutputSize) -> Res<(u32, u32)> {
    with(&st, |s| eko_core::export::output_dims(s.doc()?, &size))
}

/// Çıktı ölçüsünde düz RGBA ([w][h][rgba]); sıkıştırma "önce" önizlemesi için.
#[tauri::command]
async fn output_rgba(st: State<'_, AppState>, size: OutputSize) -> Res<Response> {
    let (w, h, px) = with(&st, |s| s.render_output(&size))?;
    let mut out = Vec::with_capacity(8 + px.len());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&px);
    Ok(Response::new(out))
}

/// "Normal kaydet": seçilen biçim ayarlarıyla, hedef boyut zorlamadan.
#[tauri::command]
async fn export_image(
    app: AppHandle,
    path: String,
    format: ImageFormat,
    options: EncodeOptions,
    size: OutputSize,
) -> Res<ExportResult> {
    let st = app.state::<AppState>();
    let (w, h, px) = with(&st, |s| s.render_output(&size))?;
    blocking(move || {
        let bytes = encode(w, h, &px, format, &options).map_err(err)?;
        let p = PathBuf::from(&path);
        eko_core::export::write_atomic(&p, &bytes).map_err(err)?;
        Ok(ExportResult {
            path,
            bytes: bytes.len() as u64,
            width: w,
            height: h,
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CompressStart {
    job: u64,
    report: CompressReport,
    /// Açılan kaynak dosyanın boyutu (bilinmiyorsa yok).
    source_file_bytes: Option<u64>,
    /// Sıkıştırılmamış RGBA boyutu (genişlik × yükseklik × 4).
    raw_bytes: u64,
}

#[tauri::command]
async fn compress_start(
    app: AppHandle,
    request: CompressRequest,
    size: OutputSize,
    progress: Channel<Progress>,
    job_hint: u64,
) -> Res<CompressStart> {
    let st = app.state::<AppState>();
    let (w, h, px) = with(&st, |s| s.render_output(&size))?;
    let source = with(&st, |s| Ok(s.source_file_size))?;
    let cancel = Arc::new(AtomicBool::new(false));
    st.cancels
        .lock()
        .map_err(err)?
        .insert(job_hint, cancel.clone());
    let ch = progress.clone();
    let result = blocking(move || {
        compress(
            w,
            h,
            &px,
            &request,
            &|f, m| {
                let _ = ch.send(Progress {
                    job: job_hint,
                    fraction: f,
                    message: m.to_string(),
                });
            },
            &cancel,
        )
        .map_err(err)
    })
    .await;
    st.cancels.lock().map_err(err)?.remove(&job_hint);
    let c = result?;
    let report = c.report.clone();
    let job = st.jobs.lock().map_err(err)?.insert(c);
    Ok(CompressStart {
        job,
        report,
        source_file_bytes: source,
        raw_bytes: w as u64 * h as u64 * 4,
    })
}

#[tauri::command]
async fn compress_cancel(st: State<'_, AppState>, job_hint: u64) -> Res<()> {
    if let Some(c) = st.cancels.lock().map_err(err)?.get(&job_hint) {
        c.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
async fn next_job_id(st: State<'_, AppState>) -> Res<u64> {
    let mut n = st.next_cancel.lock().map_err(err)?;
    *n += 1;
    Ok(*n)
}

/// Önizleme için kodlanmış baytların kendisi (kaydedilecek dosyayla aynı).
#[tauri::command]
async fn compress_bytes(st: State<'_, AppState>, job: u64) -> Res<Response> {
    let jobs = st.jobs.lock().map_err(err)?;
    let b = jobs.preview(job).ok_or("Sonuç bulunamadı")?.to_vec();
    Ok(Response::new(b))
}

#[tauri::command]
async fn compress_save(app: AppHandle, job: u64, path: String) -> Res<ExportResult> {
    blocking(move || {
        let st = app.state::<AppState>();
        let jobs = st.jobs.lock().map_err(err)?;
        let r = jobs.save(job, Path::new(&path)).map_err(err)?;
        Ok(ExportResult {
            path,
            bytes: r.size,
            width: r.width,
            height: r.height,
        })
    })
    .await
}

// ---------------------------------------------------------------- kurtarma

fn recovery_dir(app: &AppHandle) -> Option<PathBuf> {
    let d = app.path().app_data_dir().ok()?.join("kurtarma");
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn remove_recovery(app: &AppHandle, doc_id: &str) {
    if let Some(d) = recovery_dir(app) {
        let _ = std::fs::remove_file(d.join(format!("{doc_id}.ekostudio")));
        let _ = std::fs::remove_file(d.join(format!("{doc_id}.json")));
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecoveryMeta {
    doc_id: String,
    title: String,
    original_path: Option<String>,
    saved_at_unix: u64,
}

/// Değişiklik varsa kurtarma kaydı yazar. Asıl proje dosyasına dokunmaz.
#[tauri::command]
async fn autosave(app: AppHandle) -> Res<bool> {
    let st = app.state::<AppState>();
    let snapshot = {
        let mut s = st.session.lock().map_err(err)?;
        let change = s.change_counter();
        let mut last = st.last_autosave.lock().map_err(err)?;
        if !s.is_dirty() || *last == change {
            None
        } else {
            *last = change;
            let state = s.state();
            Some((s.project_bytes().map_err(err)?, state))
        }
    };
    let Some((bytes, state)) = snapshot else {
        return Ok(false);
    };
    let dir = recovery_dir(&app).ok_or("Kurtarma klasörü oluşturulamadı")?;
    blocking(move || {
        let meta = RecoveryMeta {
            doc_id: state.doc_id.clone(),
            title: state.title.clone(),
            original_path: state.path.clone(),
            saved_at_unix: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        };
        eko_core::export::write_atomic(&dir.join(format!("{}.ekostudio", state.doc_id)), &bytes)
            .map_err(err)?;
        eko_core::export::write_atomic(
            &dir.join(format!("{}.json", state.doc_id)),
            &serde_json::to_vec(&meta).map_err(err)?,
        )
        .map_err(err)?;
        Ok(true)
    })
    .await
}

#[tauri::command]
async fn recovery_list(app: AppHandle) -> Res<Vec<RecoveryMeta>> {
    let Some(dir) = recovery_dir(&app) else {
        return Ok(vec![]);
    };
    let mut out = vec![];
    for e in std::fs::read_dir(dir).map_err(err)?.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) == Some("json") {
            if let Ok(m) =
                serde_json::from_slice::<RecoveryMeta>(&std::fs::read(&p).unwrap_or_default())
            {
                if p.with_extension("ekostudio").exists() {
                    out.push(m);
                }
            }
        }
    }
    out.sort_by_key(|m| std::cmp::Reverse(m.saved_at_unix));
    Ok(out)
}

#[tauri::command]
async fn recovery_open(app: AppHandle, doc_id: String) -> Res<DocState> {
    let dir = recovery_dir(&app).ok_or("Kurtarma klasörü yok")?;
    let meta: RecoveryMeta =
        serde_json::from_slice(&std::fs::read(dir.join(format!("{doc_id}.json"))).map_err(err)?)
            .map_err(err)?;
    let st = app.state::<AppState>();
    with(&st, |s| {
        s.open_recovery(
            &dir.join(format!("{doc_id}.ekostudio")),
            meta.original_path.map(PathBuf::from),
        )
    })?;
    state_of(&st)
}

#[tauri::command]
async fn recovery_discard(app: AppHandle, doc_id: String) -> Res<()> {
    remove_recovery(&app, &doc_id);
    Ok(())
}

/// Microsoft Store (MSIX) kurulumu mu? Store bu kopyaları kendisi günceller; uygulama
/// kendi kendine güncelleme indirmemeli. `EKO_STUDIO_STORE` ile derlenen kopyalar ve
/// MSIX paketinden çalışan kopyalar (Windows paket kimliği olan süreçler) Store sayılır.
fn store_install() -> bool {
    if option_env!("EKO_STUDIO_STORE").is_some() {
        return true;
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentPackageFullName(length: *mut u32, name: *mut u16) -> i32;
        }
        const APPMODEL_ERROR_NO_PACKAGE: i32 = 15700;
        let mut length = 0u32;
        // Paketli süreçte ERROR_INSUFFICIENT_BUFFER, paketsizde APPMODEL_ERROR_NO_PACKAGE döner.
        let rc = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) };
        rc != APPMODEL_ERROR_NO_PACKAGE
    }
    #[cfg(not(windows))]
    false
}

/// Bu kopya uygulama içinden güncelleme sunabilir mi (siteden / GitHub'dan kurulanlar).
#[tauri::command]
fn can_self_update() -> bool {
    !store_install()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_process::init());
    if !store_install() {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    builder
        .manage(AppState {
            pending_open: Mutex::new(files_from_args(std::env::args())),
            ..AppState::default()
        })
        .invoke_handler(tauri::generate_handler![
            can_self_update,
            get_state,
            undo,
            redo,
            seal_history,
            list_fonts,
            new_document,
            open_image,
            import_image,
            paste_image,
            import_image_bytes,
            open_project,
            save_project,
            close_document,
            render,
            render_selection,
            thumbnail,
            pick_color,
            add_layer,
            add_text,
            add_shape,
            duplicate_layers,
            delete_layers,
            move_layer,
            step_layer,
            group_layers,
            ungroup,
            patch_layer,
            set_transform,
            bake_shape,
            translate_layers,
            set_guides,
            align_layers,
            set_text,
            set_shape,
            rasterize_layer,
            add_mask,
            mask_op,
            select_shape,
            select_lasso,
            select_wand,
            selection_cmd,
            feather_selection,
            selection_to_layer,
            stroke_begin,
            stroke_points,
            stroke_end,
            adjust_preview,
            adjust_apply,
            adjust_cancel,
            crop,
            resize_image,
            canvas_size,
            rotate_canvas,
            flip_canvas,
            fit_to_size,
            output_dims,
            output_rgba,
            export_image,
            compress_start,
            compress_cancel,
            next_job_id,
            compress_bytes,
            compress_save,
            autosave,
            recovery_list,
            recovery_open,
            recovery_discard,
            take_open_requests,
        ])
        .build(tauri::generate_context!())
        .expect("Eko Studio başlatılamadı")
        .run(|_app, _event| {
            // macOS: Finder'dan "bununla aç" dosyaları olay olarak gelir
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                use tauri::Emitter;
                let files: Vec<String> = urls
                    .iter()
                    .filter_map(|u| u.to_file_path().ok())
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect();
                if !files.is_empty() {
                    let st = _app.state::<AppState>();
                    st.pending_open.lock().unwrap().extend(files);
                    let _ = _app.emit("eko-open-requests", ());
                }
            }
        });
}
