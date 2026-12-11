<script setup lang="ts">
// Etkileşimli tuval. Piksel içeriği Rust'ta (önizleme ve dışa aktarmayla aynı
// render motoru) üretilir; burada yalnızca görünür bölge, ekran çözünürlüğünde
// istenir ve araç geri bildirimleri (seçim, tutamaçlar, kırpma çerçevesi,
// kılavuzlar, fırça imleci) ayrı bir katmanda çizilir.
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { api } from "../api";
import logoUrl from "../assets/logo.png";
import { active, applyState, defaultShape, findLayer, flatLayers, gestureKey, run, store, toast } from "../store";
import {
  boxCorners, clamp, constrainCrop, docToScreen, fitView, HANDLE_UV, largestRatioRect, layerMatrix,
  apply as mApply, normRect, pointInPoly, renderRequest, resizeFromHandle, rotateFromPointer, screenToDoc,
  snapMove, unionRects, zoomAt, type Handle, type Pt,
} from "../geometry";
import type { LayerDto, LayerId, RectF, SelMode, Transform } from "../types";
import { applyCrop, openFile } from "../actions";
import { modKey } from "../units";
import { guidePos, setGuides } from "../guides";

const wrap = ref<HTMLDivElement>();
const base = ref<HTMLCanvasElement>();
const overlay = ref<HTMLCanvasElement>();
let dpr = window.devicePixelRatio || 1;
let cssW = 800, cssH = 600;

// ---------------------------------------------------------------- render

interface Img { bmp: ImageBitmap; x0: number; y0: number; w: number; h: number; scale: number }
let img: Img | null = null;
let selImg: { canvas: HTMLCanvasElement; edges: Int32Array; outW: number; outH: number; x0: number; y0: number; w: number; h: number } | null = null;
let inflight = false;
let pending = false;
let checker: CanvasPattern | null = null;

async function requestRender() {
  if (!store.doc.open) {
    img = null;
    selImg = null;
    draw();
    drawOverlay();
    return;
  }
  if (inflight) {
    pending = true;
    return;
  }
  inflight = true;
  try {
    const rq = renderRequest(store.view, cssW, cssH, store.doc.width, store.doc.height, dpr);
    if (!rq) {
      img = null;
      draw();
      return;
    }
    const view = { outW: rq.outW, outH: rq.outH, x0: rq.x0, y0: rq.y0, scale: rq.scale };
    const bytes = await api.render(view);
    if (bytes.length !== rq.outW * rq.outH * 4) return;
    const data = new ImageData(new Uint8ClampedArray(bytes.buffer, bytes.byteOffset, bytes.length), rq.outW, rq.outH);
    const bmp = await createImageBitmap(data);
    img?.bmp.close();
    img = { bmp, x0: rq.x0, y0: rq.y0, w: rq.w, h: rq.h, scale: rq.scale };
    if (store.doc.selection) await fetchSelection(view, rq);
    else selImg = null;
    draw();
    drawOverlay();
  } catch (e) {
    console.error(e);
  } finally {
    inflight = false;
    if (pending) {
      pending = false;
      requestRender();
    }
  }
}

async function fetchSelection(view: { outW: number; outH: number; x0: number; y0: number; scale: number }, rq: { x0: number; y0: number; w: number; h: number }) {
  const m = await api.renderSelection(view);
  const { outW, outH } = view;
  const edges: number[] = [];
  for (let y = 0; y < outH; y++) {
    for (let x = 0; x < outW; x++) {
      const i = y * outW + x;
      const v = m[i] >= 128;
      if (!v) continue;
      if (x === 0 || y === 0 || x === outW - 1 || y === outH - 1 || m[i - 1] < 128 || m[i + 1] < 128 || m[i - outW] < 128 || m[i + outW] < 128) edges.push(i);
    }
  }
  const c = selImg?.canvas ?? document.createElement("canvas");
  c.width = outW;
  c.height = outH;
  selImg = { canvas: c, edges: Int32Array.from(edges), outW, outH, x0: rq.x0, y0: rq.y0, w: rq.w, h: rq.h };
  paintAnts();
}

let antPhase = 0;
function paintAnts() {
  if (!selImg) return;
  const ctx = selImg.canvas.getContext("2d")!;
  const id = ctx.createImageData(selImg.outW, selImg.outH);
  const d = id.data;
  for (const i of selImg.edges) {
    const x = i % selImg.outW, y = (i / selImg.outW) | 0;
    const on = ((x + y + antPhase) >> 2) & 1;
    const o = i * 4;
    const c = on ? 255 : 0;
    d[o] = c; d[o + 1] = c; d[o + 2] = c; d[o + 3] = 255;
  }
  ctx.putImageData(id, 0, 0);
}

function docRectOnScreen() {
  const p = docToScreen(store.view, { x: 0, y: 0 });
  return { x: p.x, y: p.y, w: store.doc.width * store.view.zoom, h: store.doc.height * store.view.zoom };
}

function draw() {
  const c = base.value;
  if (!c) return;
  const ctx = c.getContext("2d")!;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.fillStyle = "#1b1d22";
  ctx.fillRect(0, 0, cssW, cssH);
  if (!store.doc.open) return;
  const r = docRectOnScreen();
  // gölge
  ctx.fillStyle = "rgba(0,0,0,0.45)";
  ctx.fillRect(r.x + 3, r.y + 4, r.w, r.h);
  // dama deseni (şeffaflık)
  if (!checker) {
    const pc = document.createElement("canvas");
    pc.width = 16;
    pc.height = 16;
    const p = pc.getContext("2d")!;
    p.fillStyle = "#ffffff";
    p.fillRect(0, 0, 16, 16);
    p.fillStyle = "#d6d6d6";
    p.fillRect(0, 0, 8, 8);
    p.fillRect(8, 8, 8, 8);
    checker = ctx.createPattern(pc, "repeat");
  }
  ctx.save();
  ctx.beginPath();
  ctx.rect(r.x, r.y, r.w, r.h);
  ctx.clip();
  ctx.fillStyle = checker!;
  ctx.fillRect(r.x, r.y, r.w, r.h);
  if (img) {
    const p = docToScreen(store.view, { x: img.x0, y: img.y0 });
    ctx.imageSmoothingEnabled = store.view.zoom * dpr < 2;
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(img.bmp, p.x, p.y, img.w * store.view.zoom, img.h * store.view.zoom);
  }
  ctx.restore();
}

// ---------------------------------------------------------------- overlay

type Drag =
  | { kind: "pan"; sx: number; sy: number; px: number; py: number }
  | { kind: "move"; ids: LayerId[]; start: Pt; sent: Pt; key: string; bounds: RectF | null; tx: number[]; ty: number[]; busy: boolean; want: Pt | null; failed: boolean }
  | { kind: "handle"; id: LayerId; handle: Handle; startT: Transform; bw: number; bh: number; start: Pt; key: string; busy: boolean; want: Transform | null; shape: boolean }
  | { kind: "marquee"; start: Pt; cur: Pt; shape: "rect" | "ellipse"; mode: SelMode }
  | { kind: "lasso"; pts: Pt[]; mode: SelMode }
  | { kind: "paint"; queue: [number, number][]; flushing: Promise<void> | null; ok: boolean }
  | { kind: "crop-new"; start: Pt }
  | { kind: "crop-move"; start: Pt; orig: RectF }
  | { kind: "crop-handle"; handle: Exclude<Handle, "rot">; orig: RectF }
  | { kind: "shape"; start: Pt; cur: Pt }
  | { kind: "guide"; index: number; horizontal: boolean };

let drag: Drag | null = null;
const guides = { x: [] as number[], y: [] as number[] };
let hoverScreen: Pt | null = null;
const spaceDown = ref(false);

function drawOverlay() {
  const c = overlay.value;
  if (!c) return;
  const ctx = c.getContext("2d")!;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, cssW, cssH);
  if (!store.doc.open) return;
  const v = store.view;
  const S = (p: Pt) => docToScreen(v, p);

  // seçim kenarı (yürüyen karıncalar)
  if (selImg && store.doc.selection) {
    const p = S({ x: selImg.x0, y: selImg.y0 });
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(selImg.canvas, p.x, p.y, selImg.w * v.zoom, selImg.h * v.zoom);
  }

  // seçili katman kutuları ve tutamaçlar
  const tool = store.tool;
  if (tool === "move" || tool === "text" || tool === "shape") {
    for (const id of store.selected) {
      const l = findLayer(id);
      if (!l || !l.visible) continue;
      if (l.kind === "group") {
        if (l.bounds) {
          const a = S({ x: l.bounds.x, y: l.bounds.y });
          ctx.strokeStyle = "rgba(96,165,250,0.8)";
          ctx.setLineDash([4, 3]);
          ctx.strokeRect(a.x + 0.5, a.y + 0.5, l.bounds.w * v.zoom, l.bounds.h * v.zoom);
          ctx.setLineDash([]);
        }
        continue;
      }
      const pts = boxCorners(l.transform, l.boxW, l.boxH).map(S);
      ctx.strokeStyle = l.effectiveLocked ? "rgba(248,113,113,0.9)" : "#60a5fa";
      ctx.lineWidth = 1;
      ctx.beginPath();
      pts.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
      ctx.closePath();
      ctx.stroke();
      if (tool === "move" && store.selected.length === 1 && !l.effectiveLocked) {
        for (const [h, p] of handlePositions(l)) {
          ctx.fillStyle = "#ffffff";
          ctx.strokeStyle = "#2563eb";
          if (h === "rot") {
            const top = S(mApply(layerMatrix(l.transform, l.boxW, l.boxH), { x: l.boxW / 2, y: 0 }));
            ctx.beginPath();
            ctx.moveTo(top.x, top.y);
            ctx.lineTo(p.x, p.y);
            ctx.stroke();
            ctx.beginPath();
            ctx.arc(p.x, p.y, 5, 0, Math.PI * 2);
            ctx.fill();
            ctx.stroke();
          } else {
            ctx.fillRect(p.x - 4, p.y - 4, 8, 8);
            ctx.strokeRect(p.x - 4 + 0.5, p.y - 4 + 0.5, 8, 8);
          }
        }
      }
    }
  }

  // kullanıcı kılavuzları (cetvelden çekilen)
  const gd = store.guideDraft;
  if (store.showGuides || gd) {
    ctx.strokeStyle = "#22d3ee";
    ctx.lineWidth = 1;
    const list = store.showGuides ? store.doc.guides.map((g, i) => (gd && gd.index === i ? null : g)) : [];
    if (gd) list.push({ horizontal: gd.horizontal, pos: gd.pos });
    for (const g of list) {
      if (!g) continue;
      const p = S(g.horizontal ? { x: 0, y: g.pos } : { x: g.pos, y: 0 });
      ctx.beginPath();
      if (g.horizontal) { ctx.moveTo(0, Math.round(p.y) + 0.5); ctx.lineTo(cssW, Math.round(p.y) + 0.5); }
      else { ctx.moveTo(Math.round(p.x) + 0.5, 0); ctx.lineTo(Math.round(p.x) + 0.5, cssH); }
      ctx.stroke();
    }
  }

  // yapışma kılavuzları
  ctx.strokeStyle = "#f472b6";
  ctx.lineWidth = 1;
  for (const gx of guides.x) {
    const p = S({ x: gx, y: 0 });
    ctx.beginPath();
    ctx.moveTo(Math.round(p.x) + 0.5, 0);
    ctx.lineTo(Math.round(p.x) + 0.5, cssH);
    ctx.stroke();
  }
  for (const gy of guides.y) {
    const p = S({ x: 0, y: gy });
    ctx.beginPath();
    ctx.moveTo(0, Math.round(p.y) + 0.5);
    ctx.lineTo(cssW, Math.round(p.y) + 0.5);
    ctx.stroke();
  }

  // seçim çizimi önizlemesi
  if (drag?.kind === "marquee") {
    const r = normRect({ x: drag.start.x, y: drag.start.y, w: drag.cur.x - drag.start.x, h: drag.cur.y - drag.start.y });
    const a = S({ x: r.x, y: r.y });
    ctx.setLineDash([5, 4]);
    ctx.strokeStyle = "#ffffff";
    if (drag.shape === "rect") ctx.strokeRect(a.x + 0.5, a.y + 0.5, r.w * v.zoom, r.h * v.zoom);
    else {
      ctx.beginPath();
      ctx.ellipse(a.x + (r.w * v.zoom) / 2, a.y + (r.h * v.zoom) / 2, (r.w * v.zoom) / 2, (r.h * v.zoom) / 2, 0, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.setLineDash([]);
  }
  if (drag?.kind === "lasso" && drag.pts.length > 1) {
    ctx.strokeStyle = "#ffffff";
    ctx.setLineDash([5, 4]);
    ctx.beginPath();
    drag.pts.forEach((p, i) => {
      const s = S(p);
      if (i) ctx.lineTo(s.x, s.y); else ctx.moveTo(s.x, s.y);
    });
    ctx.stroke();
    ctx.setLineDash([]);
  }
  if (drag?.kind === "shape") {
    const a = S(drag.start), b = S(drag.cur);
    ctx.strokeStyle = "#60a5fa";
    ctx.setLineDash([4, 3]);
    if (store.shapeKind === "line" || store.shapeKind === "arrow") {
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
    } else ctx.strokeRect(Math.min(a.x, b.x) + 0.5, Math.min(a.y, b.y) + 0.5, Math.abs(b.x - a.x), Math.abs(b.y - a.y));
    ctx.setLineDash([]);
  }

  // kırpma çerçevesi
  if (tool === "crop" && store.crop.rect) {
    const r = store.crop.rect;
    const a = S({ x: r.x, y: r.y });
    const w = r.w * v.zoom, h = r.h * v.zoom;
    const d = docRectOnScreen();
    ctx.fillStyle = "rgba(0,0,0,0.55)";
    ctx.beginPath();
    ctx.rect(d.x, d.y, d.w, d.h);
    ctx.rect(a.x, a.y, w, h);
    ctx.fill("evenodd");
    ctx.strokeStyle = "#ffffff";
    ctx.lineWidth = 1;
    ctx.strokeRect(a.x + 0.5, a.y + 0.5, w, h);
    ctx.strokeStyle = "rgba(255,255,255,0.35)";
    for (let i = 1; i < 3; i++) {
      ctx.beginPath();
      ctx.moveTo(a.x + (w * i) / 3, a.y);
      ctx.lineTo(a.x + (w * i) / 3, a.y + h);
      ctx.moveTo(a.x, a.y + (h * i) / 3);
      ctx.lineTo(a.x + w, a.y + (h * i) / 3);
      ctx.stroke();
    }
    ctx.fillStyle = "#ffffff";
    for (const [, uv] of Object.entries(HANDLE_UV)) ctx.fillRect(a.x + uv[0] * w - 4, a.y + uv[1] * h - 4, 8, 8);
    const label = store.crop.ratio === "target"
      ? `${store.crop.targetW} × ${store.crop.targetH} px çıktı (seçilen alan ${Math.round(r.w)} × ${Math.round(r.h)})`
      : `${Math.round(r.w)} × ${Math.round(r.h)} px`;
    ctx.font = "12px system-ui, sans-serif";
    const tw = ctx.measureText(label).width + 12;
    ctx.fillStyle = "rgba(17,24,39,0.9)";
    ctx.fillRect(a.x, a.y + h + 6, tw, 20);
    ctx.fillStyle = "#fff";
    ctx.fillText(label, a.x + 6, a.y + h + 20);
  }

  // fırça imleci
  if ((tool === "brush" || tool === "eraser") && hoverScreen) {
    const size = (tool === "brush" ? store.brush.size : store.eraser.size) * v.zoom;
    ctx.strokeStyle = "rgba(0,0,0,0.7)";
    ctx.beginPath();
    ctx.arc(hoverScreen.x, hoverScreen.y, Math.max(1, size / 2), 0, Math.PI * 2);
    ctx.stroke();
    ctx.strokeStyle = store.editTarget === "mask" ? "rgba(250,204,21,0.95)" : "rgba(255,255,255,0.9)";
    ctx.beginPath();
    ctx.arc(hoverScreen.x, hoverScreen.y, Math.max(1, size / 2) + 1, 0, Math.PI * 2);
    ctx.stroke();
  }
}

function handlePositions(l: LayerDto): [Handle, Pt][] {
  const m = layerMatrix(l.transform, l.boxW, l.boxH);
  const out: [Handle, Pt][] = [];
  for (const [h, uv] of Object.entries(HANDLE_UV) as [Exclude<Handle, "rot">, [number, number]][]) {
    out.push([h, docToScreen(store.view, mApply(m, { x: uv[0] * l.boxW, y: uv[1] * l.boxH }))]);
  }
  // döndürme tutamacı: üst kenarın 28px üstü (ekranda)
  const top = docToScreen(store.view, mApply(m, { x: l.boxW / 2, y: 0 }));
  const ctr = docToScreen(store.view, { x: l.transform.cx, y: l.transform.cy });
  let dx = top.x - ctr.x, dy = top.y - ctr.y;
  const len = Math.hypot(dx, dy) || 1;
  if (l.transform.sy < 0) { dx = -dx; dy = -dy; }
  out.push(["rot", { x: top.x + (dx / len) * 28 * Math.sign(l.transform.sy || 1), y: top.y + (dy / len) * 28 * Math.sign(l.transform.sy || 1) }]);
  return out;
}

// ---------------------------------------------------------------- yardımcılar

function localPt(e: PointerEvent | MouseEvent | WheelEvent): Pt {
  const r = wrap.value!.getBoundingClientRect();
  return { x: e.clientX - r.left, y: e.clientY - r.top };
}

function selModeFrom(e: PointerEvent): SelMode {
  if (e.shiftKey && e.altKey) return "intersect";
  if (e.shiftKey) return "add";
  if (e.altKey) return "subtract";
  return store.selMode;
}

function hitLayer(p: Pt): LayerDto | null {
  for (const l of flatLayers()) {
    if (!l.visible || l.kind === "group") continue;
    if (!ancestorsVisible(l.id)) continue;
    if (pointInPoly(p, boxCorners(l.transform, l.boxW, l.boxH))) return l;
  }
  return null;
}

function ancestorsVisible(id: LayerId): boolean {
  const rec = (ls: LayerDto[], vis: boolean): boolean | null => {
    for (const l of ls) {
      if (l.id === id) return vis;
      if (l.children) {
        const r = rec(l.children, vis && l.visible);
        if (r !== null) return r;
      }
    }
    return null;
  };
  return rec(store.doc.layers, true) ?? true;
}

function cropRatio(): number | null {
  const r = store.crop.ratio;
  if (r === "free") return null;
  if (r === "target") return store.crop.targetW / store.crop.targetH;
  const [a, b] = r.split(":").map(Number);
  return a / b;
}

function initCrop() {
  if (!store.doc.open) return;
  const ratio = cropRatio();
  store.crop.rect = ratio ? largestRatioRect(store.doc.width, store.doc.height, ratio) : { x: 0, y: 0, w: store.doc.width, h: store.doc.height };
}

function snapTargets(exclude: LayerId[]) {
  const tx = [0, store.doc.width / 2, store.doc.width];
  const ty = [0, store.doc.height / 2, store.doc.height];
  for (const l of flatLayers()) {
    if (exclude.includes(l.id) || !l.visible || !l.bounds || l.kind === "group") continue;
    const b = l.bounds;
    tx.push(b.x, b.x + b.w / 2, b.x + b.w);
    ty.push(b.y, b.y + b.h / 2, b.y + b.h);
  }
  if (store.showGuides) {
    for (const g of store.doc.guides) (g.horizontal ? ty : tx).push(g.pos);
  }
  return { tx, ty };
}

/** Ekran noktasına 4 px içindeki kılavuzun sırası (taşıma aracı). */
function guideAt(sp: Pt): number | null {
  if (!store.showGuides || store.lockGuides) return null;
  let best: number | null = null, bd = 4;
  store.doc.guides.forEach((g, i) => {
    const q = docToScreen(store.view, { x: g.pos, y: g.pos });
    const d = Math.abs(g.horizontal ? q.y - sp.y : q.x - sp.x);
    if (d <= bd) { bd = d; best = i; }
  });
  return best;
}

// ---------------------------------------------------------------- işaretçi

async function onDown(e: PointerEvent) {
  if (!store.doc.open) return;
  wrap.value!.setPointerCapture(e.pointerId);
  const sp = localPt(e);
  const p = screenToDoc(store.view, sp);
  const tool = spaceDown.value || e.button === 1 ? "hand" : store.tool;
  if (e.button === 2) return;

  if (tool === "hand") {
    drag = { kind: "pan", sx: sp.x, sy: sp.y, px: store.view.panX, py: store.view.panY };
    return;
  }
  if (tool === "zoom") {
    store.view = zoomAt(store.view, sp, store.view.zoom * (e.altKey ? 0.5 : 2));
    return;
  }
  if (tool === "move") {
    // tutamaçlar
    const a = active.value;
    if (a && store.selected.length === 1 && a.kind !== "group" && !a.effectiveLocked) {
      for (const [h, hp] of handlePositions(a)) {
        if (Math.hypot(hp.x - sp.x, hp.y - sp.y) <= 7) {
          drag = { kind: "handle", id: a.id, handle: h, startT: { ...a.transform }, bw: a.boxW, bh: a.boxH, start: p, key: gestureKey("tr"), busy: false, want: null, shape: a.kind === "shape" };
          return;
        }
      }
    }
    const gi = guideAt(sp);
    if (gi !== null) {
      const g = store.doc.guides[gi];
      drag = { kind: "guide", index: gi, horizontal: g.horizontal };
      store.guideDraft = { index: gi, horizontal: g.horizontal, pos: g.pos };
      return;
    }
    const inSelected = store.selected.some((id) => {
      const l = findLayer(id);
      if (!l) return false;
      if (l.kind === "group") return l.bounds ? p.x >= l.bounds.x && p.y >= l.bounds.y && p.x <= l.bounds.x + l.bounds.w && p.y <= l.bounds.y + l.bounds.h : false;
      return pointInPoly(p, boxCorners(l.transform, l.boxW, l.boxH));
    });
    if (!inSelected) {
      const hit = hitLayer(p);
      if (hit) {
        store.selected = e.shiftKey ? [...store.selected.filter((i) => i !== hit.id), hit.id] : [hit.id];
        store.editTarget = "pixels";
      } else if (!e.shiftKey) {
        return;
      }
    }
    const ids = store.selected.slice();
    if (!ids.length) return;
    const locked = ids.map(findLayer).find((l) => l?.effectiveLocked);
    if (locked) {
      toast(`“${locked.name}” kilitli; taşınamaz.`, "warn");
      return;
    }
    const bounds = unionRects(ids.map((i) => findLayer(i)?.bounds).filter((b): b is RectF => !!b));
    const { tx, ty } = snapTargets(ids);
    drag = { kind: "move", ids, start: p, sent: { x: 0, y: 0 }, key: gestureKey("mv"), bounds, tx, ty, busy: false, want: null, failed: false };
    return;
  }
  if (tool === "marquee-rect" || tool === "marquee-ellipse") {
    drag = { kind: "marquee", start: p, cur: p, shape: tool === "marquee-rect" ? "rect" : "ellipse", mode: selModeFrom(e) };
    return;
  }
  if (tool === "lasso") {
    drag = { kind: "lasso", pts: [p], mode: selModeFrom(e) };
    return;
  }
  if (tool === "wand") {
    const layer = store.wand.sampleAll ? null : active.value?.id ?? null;
    await run(() => api.selectWand(p.x, p.y, store.wand.tolerance, store.wand.contiguous, layer, selModeFrom(e)));
    return;
  }
  if (tool === "eyedropper") {
    const c = await run(() => api.pickColor(p.x, p.y, null));
    if (c) {
      if (e.altKey) store.bg = c; else store.fg = c;
      store.status = `Renk alındı: ${c}`;
    }
    return;
  }
  if (tool === "brush" || tool === "eraser") {
    const a = active.value;
    if (!a) return toast("Boyamak için bir katman seçin.", "warn");
    const opts = tool === "brush" ? store.brush : store.eraser;
    const target = store.editTarget === "mask" && a.mask ? "mask" : "pixels";
    const params = { size: opts.size, hardness: opts.hardness, opacity: opts.opacity, color: store.fg, erase: tool === "eraser" };
    const d: Drag = { kind: "paint", queue: [[p.x, p.y]], flushing: null, ok: true };
    drag = d;
    try {
      await api.strokeBegin(a.id, target, params);
    } catch (err) {
      d.ok = false;
      toast(String(err), "error", 7000);
      drag = null;
      return;
    }
    flushPaint(d);
    return;
  }
  if (tool === "crop") {
    const r = store.crop.rect;
    if (r) {
      const a = docToScreen(store.view, { x: r.x, y: r.y });
      for (const [h, uv] of Object.entries(HANDLE_UV) as [Exclude<Handle, "rot">, [number, number]][]) {
        const hx = a.x + uv[0] * r.w * store.view.zoom, hy = a.y + uv[1] * r.h * store.view.zoom;
        if (Math.hypot(hx - sp.x, hy - sp.y) <= 8) {
          drag = { kind: "crop-handle", handle: h, orig: { ...r } };
          return;
        }
      }
      if (p.x >= r.x && p.y >= r.y && p.x <= r.x + r.w && p.y <= r.y + r.h) {
        drag = { kind: "crop-move", start: p, orig: { ...r } };
        return;
      }
    }
    drag = { kind: "crop-new", start: p };
    return;
  }
  if (tool === "text") {
    const hit = hitLayer(p);
    if (hit && hit.kind === "text") {
      store.selected = [hit.id];
      store.focusText++;
      return;
    }
    const props = { ...store.textDefaults, color: store.fg, text: "Yazı" };
    const r = await run(() => api.addText(props, p.x, p.y, active.value?.id ?? null));
    if (r) {
      store.selected = [r[0]];
      store.focusText++;
    }
    return;
  }
  if (tool === "shape") {
    drag = { kind: "shape", start: p, cur: p };
    return;
  }
}

function flushPaint(d: Extract<Drag, { kind: "paint" }>) {
  if (d.flushing || !d.ok) return;
  d.flushing = (async () => {
    while (d.queue.length && d.ok) {
      const batch = d.queue.splice(0, d.queue.length);
      try {
        await api.strokePoints(batch);
      } catch (err) {
        d.ok = false;
        toast(String(err), "error");
      }
      await requestRender();
    }
    d.flushing = null;
  })();
}

function pumpMove(d: Extract<Drag, { kind: "move" }>) {
  if (d.busy || !d.want || d.failed) return;
  d.busy = true;
  (async () => {
    while (d.want && !d.failed) {
      const w = d.want;
      d.want = null;
      const ddx = w.x - d.sent.x, ddy = w.y - d.sent.y;
      if (Math.abs(ddx) < 1e-9 && Math.abs(ddy) < 1e-9) continue;
      try {
        const s = await api.translate(d.ids, ddx, ddy, d.key);
        d.sent = w;
        applyState(s);
      } catch (err) {
        d.failed = true;
        toast(String(err), "error");
      }
    }
    d.busy = false;
  })();
}

function pumpHandle(d: Extract<Drag, { kind: "handle" }>) {
  if (d.busy || !d.want) return;
  d.busy = true;
  (async () => {
    while (d.want) {
      const t = d.want;
      d.want = null;
      try {
        applyState(await api.setTransform(d.id, t, d.key));
      } catch (err) {
        toast(String(err), "error");
        break;
      }
    }
    d.busy = false;
  })();
}

function onMove(e: PointerEvent) {
  const sp = localPt(e);
  hoverScreen = sp;
  const p = screenToDoc(store.view, sp);
  store.cursorDoc = store.doc.open ? { x: Math.floor(p.x), y: Math.floor(p.y) } : null;
  if (!drag) {
    if (store.tool === "brush" || store.tool === "eraser") drawOverlay();
    updateCursor(sp);
    return;
  }
  switch (drag.kind) {
    case "guide": {
      const g = guidePos(drag.horizontal, drag.horizontal ? p.y : p.x, e.altKey);
      store.guideDraft = { index: drag.index, horizontal: drag.horizontal, pos: g.inside ? g.pos : (drag.horizontal ? p.y : p.x) };
      drawOverlay();
      break;
    }
    case "pan":
      store.view = { ...store.view, panX: drag.px - (sp.x - drag.sx) / store.view.zoom, panY: drag.py - (sp.y - drag.sy) / store.view.zoom };
      break;
    case "move": {
      let dx = p.x - drag.start.x, dy = p.y - drag.start.y;
      if (e.shiftKey) {
        if (Math.abs(dx) > Math.abs(dy)) dy = 0; else dx = 0;
      }
      guides.x = [];
      guides.y = [];
      if (store.snapping && drag.bounds && !e.altKey) {
        const s = snapMove(drag.bounds, dx, dy, drag.tx, drag.ty, 6 / store.view.zoom);
        dx = s.dx;
        dy = s.dy;
        guides.x = s.guidesX;
        guides.y = s.guidesY;
      }
      drag.want = { x: Math.round(dx * 100) / 100, y: Math.round(dy * 100) / 100 };
      pumpMove(drag);
      break;
    }
    case "handle": {
      const t = drag.handle === "rot"
        ? rotateFromPointer(drag.startT, drag.start, p, e.shiftKey)
        : resizeFromHandle(drag.startT, drag.bw, drag.bh, drag.handle, p, ["nw", "ne", "se", "sw"].includes(drag.handle) && !e.shiftKey);
      drag.want = t;
      pumpHandle(drag);
      break;
    }
    case "marquee":
      drag.cur = e.shiftKey && !drag.mode.startsWith("add") ? squareFrom(drag.start, p) : p;
      break;
    case "lasso": {
      const last = drag.pts[drag.pts.length - 1];
      if (Math.hypot(last.x - p.x, last.y - p.y) * store.view.zoom > 2) drag.pts.push(p);
      break;
    }
    case "paint": {
      const evs = (e.getCoalescedEvents?.() ?? [e]) as PointerEvent[];
      for (const ev of evs) {
        const q = screenToDoc(store.view, localPt(ev));
        drag.queue.push([q.x, q.y]);
      }
      flushPaint(drag);
      break;
    }
    case "crop-new":
      store.crop.rect = constrainCrop({ x: drag.start.x, y: drag.start.y, w: p.x - drag.start.x, h: p.y - drag.start.y }, cropRatio(), store.doc.width, store.doc.height);
      break;
    case "crop-move": {
      const o = drag.orig;
      store.crop.rect = { ...o, x: clamp(o.x + p.x - drag.start.x, 0, store.doc.width - o.w), y: clamp(o.y + p.y - drag.start.y, 0, store.doc.height - o.h) };
      break;
    }
    case "crop-handle": {
      const o = drag.orig;
      const [hu, hv] = HANDLE_UV[drag.handle];
      let x0 = o.x, y0 = o.y, x1 = o.x + o.w, y1 = o.y + o.h;
      if (hu === 0) x0 = p.x; else if (hu === 1) x1 = p.x;
      if (hv === 0) y0 = p.y; else if (hv === 1) y1 = p.y;
      x0 = clamp(x0, 0, store.doc.width); x1 = clamp(x1, 0, store.doc.width);
      y0 = clamp(y0, 0, store.doc.height); y1 = clamp(y1, 0, store.doc.height);
      const ratio = cropRatio();
      let r = normRect({ x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
      if (ratio) {
        // sabit köşe korunarak oran uygulanır
        let w = r.w, h = r.h;
        if (hu === 0.5) w = h * ratio; else if (hv === 0.5) h = w / ratio; else if (w / h > ratio) w = h * ratio; else h = w / ratio;
        const ax = hu === 0 ? o.x + o.w : hu === 1 ? o.x : o.x + o.w / 2;
        const ay = hv === 0 ? o.y + o.h : hv === 1 ? o.y : o.y + o.h / 2;
        r = {
          x: hu === 0 ? ax - w : hu === 1 ? ax : ax - w / 2,
          y: hv === 0 ? ay - h : hv === 1 ? ay : ay - h / 2,
          w, h,
        };
      }
      store.crop.rect = constrainCrop(r, ratio, store.doc.width, store.doc.height);
      break;
    }
    case "shape":
      drag.cur = e.shiftKey && !["line", "arrow"].includes(store.shapeKind) ? squareFrom(drag.start, p) : p;
      break;
  }
  drawOverlay();
}

function squareFrom(a: Pt, b: Pt): Pt {
  const s = Math.max(Math.abs(b.x - a.x), Math.abs(b.y - a.y));
  return { x: a.x + Math.sign(b.x - a.x || 1) * s, y: a.y + Math.sign(b.y - a.y || 1) * s };
}

async function onUp(e: PointerEvent) {
  const d = drag;
  drag = null;
  guides.x = [];
  guides.y = [];
  try { wrap.value?.releasePointerCapture(e.pointerId); } catch { /* yok */ }
  if (!d) return;
  switch (d.kind) {
    case "guide": {
      const gd = store.guideDraft;
      store.guideDraft = null;
      if (!gd) break;
      const limit = d.horizontal ? store.doc.height : store.doc.width;
      const list = store.doc.guides.slice();
      // tuvalin dışına sürüklenen kılavuz silinir
      if (gd.pos < 0 || gd.pos > limit) list.splice(d.index, 1);
      else list[d.index] = { horizontal: d.horizontal, pos: gd.pos };
      await setGuides(list);
      drawOverlay();
      break;
    }
    case "marquee": {
      const r = normRect({ x: d.start.x, y: d.start.y, w: d.cur.x - d.start.x, h: d.cur.y - d.start.y });
      if (r.w * store.view.zoom < 2 && r.h * store.view.zoom < 2) {
        if (d.mode === "replace") await run(() => api.selectionCmd("deselect"));
      } else await run(() => api.selectShape(d.shape, r, d.mode));
      break;
    }
    case "lasso":
      if (d.pts.length > 2) await run(() => api.selectLasso(d.pts.map((p) => [p.x, p.y] as [number, number]), d.mode));
      else if (d.mode === "replace") await run(() => api.selectionCmd("deselect"));
      break;
    case "paint":
      while (d.flushing) await d.flushing;
      if (d.ok) await run(() => api.strokeEnd());
      else await run(() => api.strokeEnd());
      break;
    case "move":
      while (d.busy) await new Promise((r) => setTimeout(r, 10));
      if (d.want) {
        pumpMove(d);
        while (d.busy) await new Promise((r) => setTimeout(r, 10));
      }
      await api.sealHistory();
      break;
    case "handle":
      while (d.busy) await new Promise((r) => setTimeout(r, 10));
      if (d.want) {
        pumpHandle(d);
        while (d.busy) await new Promise((r) => setTimeout(r, 10));
      }
      if (d.shape) await run(() => api.bakeShape(d.id, d.key));
      await api.sealHistory();
      break;
    case "shape": {
      const kind = store.shapeKind;
      const line = kind === "line" || kind === "arrow";
      if (line) {
        const len = Math.hypot(d.cur.x - d.start.x, d.cur.y - d.start.y);
        if (len < 2) break;
        const h = Math.max(store.shapeDefaults.strokeWidth * 4, 12);
        const props = defaultShape(kind, len, h);
        const angle = (Math.atan2(d.cur.y - d.start.y, d.cur.x - d.start.x) * 180) / Math.PI;
        const cx = (d.start.x + d.cur.x) / 2, cy = (d.start.y + d.cur.y) / 2;
        const r = await run(() => api.addShape(props, cx - len / 2, cy - h / 2, active.value?.id ?? null, angle));
        if (r) store.selected = [r[0]];
      } else {
        const r0 = normRect({ x: d.start.x, y: d.start.y, w: d.cur.x - d.start.x, h: d.cur.y - d.start.y });
        const r1 = r0.w < 2 || r0.h < 2 ? { x: d.start.x, y: d.start.y, w: 200, h: kind === "circle" ? 200 : 150 } : r0;
        const r = await run(() => api.addShape(defaultShape(kind, r1.w, r1.h), r1.x, r1.y, active.value?.id ?? null, 0));
        if (r) store.selected = [r[0]];
      }
      break;
    }
  }
  drawOverlay();
}

function onLeave() {
  hoverScreen = null;
  store.cursorDoc = null;
  drawOverlay();
}

function onWheel(e: WheelEvent) {
  if (!store.doc.open) return;
  const sp = localPt(e);
  if (e.ctrlKey || e.metaKey) {
    const f = Math.exp(-e.deltaY * (e.deltaMode === 1 ? 0.05 : 0.0025));
    store.view = zoomAt(store.view, sp, store.view.zoom * f);
  } else {
    const k = e.deltaMode === 1 ? 16 : 1;
    const dx = (e.shiftKey ? e.deltaY : e.deltaX) * k;
    const dy = (e.shiftKey ? 0 : e.deltaY) * k;
    store.view = { ...store.view, panX: store.view.panX + dx / store.view.zoom, panY: store.view.panY + dy / store.view.zoom };
  }
}

function onDbl(e: MouseEvent) {
  if (store.tool === "crop" && store.crop.rect) {
    applyCrop();
    return;
  }
  const p = screenToDoc(store.view, localPt(e));
  const hit = hitLayer(p);
  if (hit && hit.kind === "text") {
    store.selected = [hit.id];
    store.focusText++;
  }
}

const cursor = ref("default");
function updateCursor(sp: Pt) {
  if (spaceDown.value) { cursor.value = "grab"; return; }
  const t = store.tool;
  let c = "default";
  if (t === "hand") c = "grab";
  else if (t === "zoom") c = "zoom-in";
  else if (["marquee-rect", "marquee-ellipse", "lasso", "crop", "shape"].includes(t)) c = "crosshair";
  else if (t === "wand" || t === "eyedropper") c = "crosshair";
  else if (t === "text") c = "text";
  else if (t === "brush" || t === "eraser") c = "none";
  else if (t === "move") {
    c = "move";
    const gi = guideAt(sp);
    if (gi !== null) c = store.doc.guides[gi].horizontal ? "row-resize" : "col-resize";
    const a = active.value;
    if (a && store.selected.length === 1 && a.kind !== "group" && !a.effectiveLocked) {
      for (const [h, hp] of handlePositions(a)) {
        if (Math.hypot(hp.x - sp.x, hp.y - sp.y) <= 7) {
          c = h === "rot" ? "alias" : ["n", "s"].includes(h) ? "ns-resize" : ["e", "w"].includes(h) ? "ew-resize" : ["nw", "se"].includes(h) ? "nwse-resize" : "nesw-resize";
        }
      }
    }
  }
  cursor.value = c;
}

// ---------------------------------------------------------------- yaşam döngüsü

function resize() {
  const el = wrap.value;
  if (!el) return;
  dpr = window.devicePixelRatio || 1;
  cssW = Math.max(1, el.clientWidth);
  cssH = Math.max(1, el.clientHeight);
  store.viewSize = { w: cssW, h: cssH };
  for (const c of [base.value!, overlay.value!]) {
    c.width = Math.round(cssW * dpr);
    c.height = Math.round(cssH * dpr);
    c.style.width = `${cssW}px`;
    c.style.height = `${cssH}px`;
  }
  draw();
  drawOverlay();
  requestRender();
}

function fit() {
  if (!store.doc.open) return;
  store.view = fitView(store.doc.width, store.doc.height, cssW, cssH);
}

let ro: ResizeObserver | null = null;
let antTimer = 0;
let renderTimer = 0;

function onKey(e: KeyboardEvent) {
  const typing = (e.target as HTMLElement)?.closest?.("input, textarea, select, [contenteditable]");
  if (e.code === "Space" && !typing) {
    if (e.type === "keydown") {
      if (!spaceDown.value) { spaceDown.value = true; cursor.value = "grab"; }
      e.preventDefault();
    } else {
      spaceDown.value = false;
      cursor.value = "default";
    }
  }
  if (e.type === "keydown" && store.tool === "crop" && !typing) {
    if (e.key === "Enter") { e.preventDefault(); applyCrop(); }
    if (e.key === "Escape") { initCrop(); drawOverlay(); }
  }
  if (e.type === "keydown" && store.tool === "move" && !typing && e.key.startsWith("Arrow") && store.selected.length) {
    e.preventDefault();
    const step = e.shiftKey ? 10 : 1;
    const dx = e.key === "ArrowLeft" ? -step : e.key === "ArrowRight" ? step : 0;
    const dy = e.key === "ArrowUp" ? -step : e.key === "ArrowDown" ? step : 0;
    run(() => api.translate(store.selected, dx, dy, "nudge"));
  }
}

onMounted(() => {
  ro = new ResizeObserver(resize);
  ro.observe(wrap.value!);
  resize();
  window.addEventListener("eko:fit", fit);
  window.addEventListener("eko:render", requestRender);
  window.addEventListener("keydown", onKey);
  window.addEventListener("keyup", onKey);
  antTimer = window.setInterval(() => {
    if (selImg && store.doc.selection) {
      antPhase = (antPhase + 1) % 8;
      paintAnts();
      drawOverlay();
    }
  }, 120);
});

onBeforeUnmount(() => {
  ro?.disconnect();
  window.removeEventListener("eko:fit", fit);
  window.removeEventListener("eko:render", requestRender);
  window.removeEventListener("keydown", onKey);
  window.removeEventListener("keyup", onKey);
  clearInterval(antTimer);
  clearTimeout(renderTimer);
});

// görünüm değişince hemen eski görüntüyü dönüştürerek çiz, sonra netleştir
watch(() => [store.view.zoom, store.view.panX, store.view.panY], () => {
  draw();
  drawOverlay();
  clearTimeout(renderTimer);
  renderTimer = window.setTimeout(requestRender, 40);
});
watch(() => store.renderTick, () => requestRender());
watch(() => [store.doc.guides, store.showGuides, store.guideDraft], () => drawOverlay(), { deep: true });
watch(() => [store.selected.slice(), store.tool, store.crop.ratio, store.crop.targetW, store.crop.targetH], (n, o) => {
  if (store.tool === "crop" && (!store.crop.rect || (o && (n[2] !== o[2] || n[3] !== o[3] || n[4] !== o[4])))) initCrop();
  drawOverlay();
});
watch(() => store.doc.open, (o) => { if (o) setTimeout(fit, 0); });

const emptyHint = computed(() => !store.doc.open);
defineExpose({ fit });
</script>

<template>
  <div
    ref="wrap"
    class="canvas-wrap"
    :style="{ cursor }"
    @pointerdown="onDown"
    @pointermove="onMove"
    @pointerup="onUp"
    @pointercancel="onUp"
    @pointerleave="onLeave"
    @wheel.prevent="onWheel"
    @dblclick="onDbl"
    @contextmenu.prevent
  >
    <canvas ref="base" class="cv" />
    <canvas ref="overlay" class="cv" />
    <div v-if="emptyHint" class="empty">
      <div class="empty-card">
        <img class="empty-logo" :src="logoUrl" alt="" draggable="false" />
        <h2>Eko Studio</h2>
        <p>Bir görsel açın, yeni belge oluşturun veya dosyayı buraya sürükleyip bırakın.</p>
        <div class="row">
          <button class="btn primary" @click="store.dialog = 'new'">Yeni belge…</button>
          <button class="btn" @click="openFile">Aç…</button>
        </div>
        <p class="muted small">Panodan yapıştırmak için {{ modKey }}+V</p>
      </div>
    </div>
  </div>
</template>

<style scoped>
.canvas-wrap { position: relative; flex: 1; overflow: hidden; background: #1b1d22; touch-action: none; user-select: none; }
.cv { position: absolute; inset: 0; }
.empty { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; pointer-events: none; }
.empty-card { pointer-events: auto; background: #23262d; border: 1px solid #343842; border-radius: 12px; padding: 28px 32px; text-align: center; max-width: 420px; }
.empty-logo { width: 88px; height: 88px; display: block; margin: 0 auto 10px; }
.empty-card h2 { margin: 0 0 8px; font-weight: 600; }
.empty-card .row { display: flex; gap: 8px; justify-content: center; margin-top: 16px; }
</style>
