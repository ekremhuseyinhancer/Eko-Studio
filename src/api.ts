// Rust komutlarına türlendirilmiş erişim. Tüm görüntü işleme Rust tarafındadır.
import { Channel } from "@tauri-apps/api/core";
import { invoke, webCall, webCompress, cancelWebCompress } from "./platform/transport";
import { isWeb } from "./platform/env";
import * as webFiles from "./platform/files";
import type {
  AdjustParams, Anchor, BrushParams, CompressRequest, CompressStart, DocState, EncodeOptions,
  ExportResult, FitMode, ImageFormat, LayerId, OutputSize, RecoveryMeta, RectF, SelMode,
  Guide, ShapeProps, TextProps, Transform, ViewArg,
} from "./types";

export interface LayerPatch {
  name?: string; visible?: boolean; locked?: boolean; opacity?: number;
  blend?: string; clip?: boolean; maskEnabled?: boolean; expanded?: boolean;
}

const bin = async (cmd: string, args: Record<string, unknown>) =>
  new Uint8Array(await invoke<ArrayBuffer>(cmd, args));

// web: sıkıştırma sonuçları (önizlenen baytlar = kaydedilecek baytlar)
const webJobs = new Map<number, { bytes: Uint8Array; report: CompressStart["report"] }>();
let webJobSeq = 0;

const unixNow = () => Math.floor(Date.now() / 1000);

export const api = {
  getState: () => invoke<DocState>("get_state"),
  undo: () => invoke<DocState>("undo"),
  redo: () => invoke<DocState>("redo"),
  sealHistory: () => invoke<void>("seal_history"),
  listFonts: () => invoke<string[]>("list_fonts"),

  newDocument: (width: number, height: number, background: string | null) =>
    invoke<DocState>("new_document", { width, height, background }),
  openImage: (path: string) => invoke<DocState>("open_image", { path }),
  importImage: (path: string, above: LayerId | null) => invoke<DocState>("import_image", { path, above }),
  pasteImage: (above: LayerId | null) => invoke<DocState>("paste_image", { above }),
  importImageBytes: (bytes: Uint8Array, above: LayerId | null, name: string | null = null) =>
    isWeb
      ? webCall<DocState>("import_image_bytes", { above, name }, bytes)
      : invoke<DocState>("import_image_bytes", bytes, { headers: { "x-above": above == null ? "" : String(above) } }),
  // ---- yalnızca web: dosya yolu yerine baytlar
  openImageBytes: (name: string, bytes: Uint8Array) => webCall<DocState>("open_image_bytes", { name }, bytes),
  openProjectBytes: (name: string, bytes: Uint8Array) => webCall<DocState>("open_project_bytes", { name }, bytes),
  projectBytes: async () => new Uint8Array(await webCall<ArrayBuffer>("project_bytes")),
  markSaved: (name: string) => webCall<DocState>("mark_saved", { name }),
  /** [w][h][dosya baytları] */
  exportBytes: async (format: ImageFormat, options: EncodeOptions, size: OutputSize) => {
    const b = new Uint8Array(await webCall<ArrayBuffer>("export_bytes", { format, options, size }));
    const dv = new DataView(b.buffer, b.byteOffset, 8);
    return { width: dv.getUint32(0, true), height: dv.getUint32(4, true), bytes: b.slice(8) };
  },
  openProject: (path: string) => invoke<DocState>("open_project", { path }),
  saveProject: (path: string) => invoke<DocState>("save_project", { path }),
  closeDocument: async () => {
    if (isWeb) {
      const st = await invoke<DocState>("get_state");
      if (st.open) await webFiles.recoveryDelete(st.docId);
      webFiles.forgetProjectHandle();
    }
    return invoke<DocState>("close_document");
  },

  render: (view: ViewArg) => bin("render", { view }),
  renderSelection: (view: ViewArg) => bin("render_selection", { view }),
  thumbnail: (id: LayerId, size: number, mask: boolean) => bin("thumbnail", { id, size, mask }),
  pickColor: (x: number, y: number, layer: LayerId | null) => invoke<string>("pick_color", { x, y, layer }),

  addLayer: (above: LayerId | null) => invoke<[LayerId, DocState]>("add_layer", { above }),
  addText: (props: TextProps, x: number, y: number, above: LayerId | null) =>
    invoke<[LayerId, DocState]>("add_text", { props, x, y, above }),
  addShape: (props: ShapeProps, x: number, y: number, above: LayerId | null, rotation = 0) =>
    invoke<[LayerId, DocState]>("add_shape", { props, x, y, above, rotation }),
  duplicate: (ids: LayerId[]) => invoke<[LayerId[], DocState]>("duplicate_layers", { ids }),
  deleteLayers: (ids: LayerId[]) => invoke<DocState>("delete_layers", { ids }),
  moveLayer: (id: LayerId, parent: LayerId | null, index: number) => invoke<DocState>("move_layer", { id, parent, index }),
  stepLayer: (id: LayerId, up: boolean) => invoke<DocState>("step_layer", { id, up }),
  group: (ids: LayerId[]) => invoke<[LayerId, DocState]>("group_layers", { ids }),
  ungroup: (id: LayerId) => invoke<[LayerId[], DocState]>("ungroup", { id }),
  patchLayer: (id: LayerId, patch: LayerPatch, key: string | null = null) =>
    invoke<DocState>("patch_layer", { id, patch, key }),
  setTransform: (id: LayerId, transform: Transform, key: string | null = null) =>
    invoke<DocState>("set_transform", { id, transform, key }),
  bakeShape: (id: LayerId, key: string | null) => invoke<DocState>("bake_shape", { id, key }),
  translate: (ids: LayerId[], dx: number, dy: number, key: string | null) =>
    invoke<DocState>("translate_layers", { ids, dx, dy, key }),
  setGuides: (guides: Guide[], key: string | null = null) => invoke<DocState>("set_guides", { guides, key }),
  align: (ids: LayerId[], how: string, toCanvas: boolean) => invoke<DocState>("align_layers", { ids, how, toCanvas }),
  setText: (id: LayerId, props: TextProps, key: string | null = null) => invoke<DocState>("set_text", { id, props, key }),
  setShape: (id: LayerId, props: ShapeProps, key: string | null = null) => invoke<DocState>("set_shape", { id, props, key }),
  rasterize: (id: LayerId) => invoke<DocState>("rasterize_layer", { id }),
  addMask: (id: LayerId, how: "reveal-all" | "hide-all" | "from-selection") => invoke<DocState>("add_mask", { id, how }),
  maskOp: (id: LayerId, op: "invert" | "delete" | "enable" | "disable") => invoke<DocState>("mask_op", { id, op }),

  selectShape: (shape: "rect" | "ellipse", rect: RectF, mode: SelMode) => invoke<DocState>("select_shape", { shape, rect, mode }),
  selectLasso: (points: [number, number][], mode: SelMode) => invoke<DocState>("select_lasso", { points, mode }),
  selectWand: (x: number, y: number, tolerance: number, contiguous: boolean, layer: LayerId | null, mode: SelMode) =>
    invoke<DocState>("select_wand", { x, y, tolerance, contiguous, layer, mode }),
  selectionCmd: (cmd: "all" | "deselect" | "invert") => invoke<DocState>("selection_cmd", { cmd }),
  feather: (radius: number) => invoke<DocState>("feather_selection", { radius }),
  selectionToLayer: (id: LayerId) => invoke<[LayerId, DocState]>("selection_to_layer", { id }),

  strokeBegin: (id: LayerId, target: "pixels" | "mask", params: BrushParams) => invoke<void>("stroke_begin", { id, target, params }),
  strokePoints: (points: [number, number][]) => invoke<void>("stroke_points", { points }),
  strokeEnd: () => invoke<DocState>("stroke_end"),

  adjustPreview: (id: LayerId, params: AdjustParams) => invoke<void>("adjust_preview", { id, params }),
  adjustApply: () => invoke<DocState>("adjust_apply"),
  adjustCancel: () => invoke<DocState>("adjust_cancel"),

  crop: (rect: RectF, target: [number, number] | null) => invoke<DocState>("crop", { rect, target }),
  resizeImage: (width: number, height: number) => invoke<DocState>("resize_image", { width, height }),
  canvasSize: (width: number, height: number, anchor: Anchor) => invoke<DocState>("canvas_size", { width, height, anchor }),
  rotateCanvas: (degrees: number) => invoke<DocState>("rotate_canvas", { degrees }),
  flipCanvas: (horizontal: boolean) => invoke<DocState>("flip_canvas", { horizontal }),
  fitToSize: (width: number, height: number, mode: FitMode, anchor: Anchor, fill: string | null) =>
    invoke<DocState>("fit_to_size", { width, height, mode, anchor, fill }),

  outputDims: (size: OutputSize) => invoke<[number, number]>("output_dims", { size }),
  outputRgba: (size: OutputSize) => bin("output_rgba", { size }),
  exportImage: (path: string, format: ImageFormat, options: EncodeOptions, size: OutputSize) =>
    invoke<ExportResult>("export_image", { path, format, options, size }),
  nextJobId: () => (isWeb ? Promise.resolve(++webJobSeq) : invoke<number>("next_job_id")),
  compressStart: async (
    request: CompressRequest, size: OutputSize, jobHint: number,
    onProgress: (p: { job: number; fraction: number; message: string }) => void,
  ): Promise<CompressStart> => {
    if (isWeb) {
      const raw = new Uint8Array(await webCall<ArrayBuffer>("output_rgba", { size }));
      const dv = new DataView(raw.buffer, raw.byteOffset, 8);
      const w = dv.getUint32(0, true), h = dv.getUint32(4, true);
      const source = await webCall<number | null>("source_file_size");
      const r = await webCompress<CompressStart["report"]>(w, h, raw.slice(8), request,
        (fraction, message) => onProgress({ job: jobHint, fraction, message }));
      const job = ++webJobSeq;
      webJobs.clear();
      webJobs.set(job, r);
      return { job, report: r.report, sourceFileBytes: source, rawBytes: w * h * 4 };
    }
    const ch = new Channel<{ job: number; fraction: number; message: string }>();
    ch.onmessage = onProgress;
    return invoke<CompressStart>("compress_start", { request, size, progress: ch, jobHint });
  },
  compressCancel: async (jobHint: number) => {
    if (isWeb) cancelWebCompress();
    else await invoke<void>("compress_cancel", { jobHint });
  },
  compressBytes: async (job: number) => {
    if (isWeb) {
      const j = webJobs.get(job);
      if (!j) throw new Error("Sonuç bulunamadı");
      return j.bytes;
    }
    return bin("compress_bytes", { job });
  },
  compressSave: (job: number, path: string) => invoke<ExportResult>("compress_save", { job, path }),

  takeOpenRequests: () => invoke<string[]>("take_open_requests"),
  autosave: async () => {
    if (!isWeb) return invoke<boolean>("autosave");
    const b = new Uint8Array(await webCall<ArrayBuffer>("autosave_snapshot"));
    if (!b.length) return false;
    const st = await invoke<DocState>("get_state");
    await webFiles.recoveryPut({ docId: st.docId, title: st.title, originalPath: st.path, savedAtUnix: unixNow() }, b);
    return true;
  },
  recoveryList: (): Promise<RecoveryMeta[]> => (isWeb ? webFiles.recoveryList() : invoke<RecoveryMeta[]>("recovery_list")),
  recoveryOpen: async (docId: string) => {
    if (!isWeb) return invoke<DocState>("recovery_open", { docId });
    const r = await webFiles.recoveryGet(docId);
    if (!r) throw new Error("Kurtarma kaydı bulunamadı.");
    return webCall<DocState>("recovery_open_bytes", { originalPath: r.meta.originalPath }, r.bytes);
  },
  recoveryDiscard: (docId: string) => (isWeb ? webFiles.recoveryDelete(docId) : invoke<void>("recovery_discard", { docId })),
};
