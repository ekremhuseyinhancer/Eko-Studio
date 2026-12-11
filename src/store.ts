// Uygulama durumu. Belge verisi Rust'tadır (DocState yansıması); burada yalnızca
// arayüz durumu (araç, seçili katmanlar, görünüm, renkler) tutulur.

import { getCurrentWindow } from "@tauri-apps/api/window";
import { reactive, computed } from "vue";
import { api } from "./api";
import type { DocState, LayerDto, LayerId, SelMode, ShapeKind, TextProps, Tool, ShapeProps } from "./types";
import type { ViewState } from "./geometry";

export const emptyState: DocState = {
  open: false, docId: "", width: 0, height: 0, title: "Eko Studio", path: null, dirty: false,
  canUndo: false, canRedo: false, undoLabel: null, redoLabel: null, layers: [], selection: null,
  strokeActive: false, adjustPreview: null, warnings: [], guides: [], change: 0,
};

export interface Toast { id: number; kind: "info" | "error" | "warn" | "ok"; text: string }

export const store = reactive({
  doc: { ...emptyState } as DocState,
  tool: "move" as Tool,
  selected: [] as LayerId[],
  /** Fırça/silgi hedefi: katman pikselleri mi, maske mi. */
  editTarget: "pixels" as "pixels" | "mask",
  fg: "#000000ff",
  bg: "#ffffffff",
  view: { zoom: 1, panX: 0, panY: 0 } as ViewState,
  viewSize: { w: 800, h: 600 },
  cursorDoc: null as { x: number; y: number } | null,
  status: "Hazır",
  busy: null as null | { message: string; fraction: number | null },
  toasts: [] as Toast[],
  snapping: true,
  showRulers: localStorage.getItem("eko.rulers") !== "0",
  showGuides: true,
  lockGuides: false,
  /** Sürüklenmekte olan kılavuz (index: mevcut kılavuz, null: cetvelden yeni). */
  guideDraft: null as null | { index: number | null; horizontal: boolean; pos: number },
  dialog: null as null | string,
  renderTick: 0,
  thumbTick: 0,
  fonts: [] as string[],
  brush: { size: 30, hardness: 0.8, opacity: 1 },
  eraser: { size: 40, hardness: 0.8, opacity: 1 },
  selMode: "replace" as SelMode,
  wand: { tolerance: 32, contiguous: true, sampleAll: true },
  feather: 0,
  shapeKind: "rect" as ShapeKind,
  shapeDefaults: {
    fill: "#3b82f6ff" as string | null,
    stroke: null as string | null,
    strokeWidth: 4,
    radius: 24,
  },
  textDefaults: {
    text: "Yazı", fontFamily: "Noto Sans", fontSize: 64, color: "#000000ff", align: "left",
    lineHeight: 1.2, bold: false, italic: false, shadow: null,
  } as TextProps,
  crop: {
    rect: null as null | { x: number; y: number; w: number; h: number },
    ratio: "free" as string, // "free" | "1:1" | "4:3" | "3:2" | "16:9" | "target"
    targetW: 900,
    targetH: 600,
  },
  focusText: 0,
  rightWidth: 320,
  layersHeight: 320,
});

let toastId = 0;
export function toast(text: string, kind: Toast["kind"] = "info", ms = 4500) {
  const id = ++toastId;
  store.toasts.push({ id, kind, text });
  setTimeout(() => {
    const i = store.toasts.findIndex((t) => t.id === id);
    if (i >= 0) store.toasts.splice(i, 1);
  }, ms);
}

export function flatLayers(ls: LayerDto[] = store.doc.layers): LayerDto[] {
  const out: LayerDto[] = [];
  const rec = (xs: LayerDto[]) => xs.forEach((l) => { out.push(l); if (l.children) rec(l.children); });
  rec(ls);
  return out;
}

export function findLayer(id: LayerId | null | undefined): LayerDto | null {
  if (id == null) return null;
  return flatLayers().find((l) => l.id === id) ?? null;
}

export function parentOf(id: LayerId): LayerDto | null {
  for (const l of flatLayers()) if (l.children?.some((c) => c.id === id)) return l;
  return null;
}

export const active = computed<LayerDto | null>(() => findLayer(store.selected[store.selected.length - 1]));

/** Rust'tan gelen durumu uygula; seçimi geçerli tut, uyarıları göster. */
export function applyState(s: DocState) {
  const prevDoc = store.doc.docId;
  const sizeChanged = s.width !== store.doc.width || s.height !== store.doc.height;
  store.doc = s;
  for (const w of s.warnings) toast(w, "warn", 8000);
  const ids = new Set(flatLayers(s.layers).map((l) => l.id));
  store.selected = store.selected.filter((i) => ids.has(i));
  if (!store.selected.length && s.layers.length) store.selected = [s.layers[0].id];
  const a = findLayer(store.selected[store.selected.length - 1]);
  if (store.editTarget === "mask" && !a?.mask) store.editTarget = "pixels";
  store.renderTick++;
  store.thumbTick++;
  if (s.open && (prevDoc !== s.docId || sizeChanged)) {
    window.dispatchEvent(new CustomEvent("eko:fit"));
    if (store.tool === "crop") store.crop.rect = null;
  }
  updateTitle();
}

export function updateTitle() {
  const t = store.doc.open ? `${store.doc.dirty ? "• " : ""}${store.doc.title} — Eko Studio` : "Eko Studio";
  document.title = t;
  if ("__TAURI_INTERNALS__" in window) getCurrentWindow().setTitle(t).catch(() => {});
}

/** Rust çağrısını çalıştır; hata olursa kullanıcıya göster. */
export async function run<T>(fn: () => Promise<T>, busyMsg?: string): Promise<T | undefined> {
  if (busyMsg) store.busy = { message: busyMsg, fraction: null };
  try {
    const r = await fn();
    if (r && typeof r === "object") {
      if ("docId" in (r as object)) applyState(r as unknown as DocState);
      else if (Array.isArray(r) && r.length === 2 && r[1] && typeof r[1] === "object" && "docId" in r[1]) applyState(r[1] as DocState);
    }
    return r;
  } catch (e) {
    toast(String(e), "error", 7000);
    return undefined;
  } finally {
    if (busyMsg) store.busy = null;
  }
}

export async function refresh() {
  await run(() => api.getState());
}

export function defaultShape(kind: ShapeKind, w: number, h: number): ShapeProps {
  const line = kind === "line" || kind === "arrow";
  return {
    kind,
    w: Math.max(1, Math.round(w)),
    h: Math.max(1, Math.round(h)),
    fill: line ? null : store.shapeDefaults.fill,
    stroke: line ? (store.shapeDefaults.stroke ?? store.fg) : store.shapeDefaults.stroke,
    strokeWidth: store.shapeDefaults.strokeWidth,
    radius: store.shapeDefaults.radius,
    shadow: null,
  };
}

/** Benzersiz geri alma birleştirme anahtarı (bir sürükleme = bir adım). */
let gestureSeq = 0;
export const gestureKey = (prefix: string) => `${prefix}-${Date.now()}-${++gestureSeq}`;
