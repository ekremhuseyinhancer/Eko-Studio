// Saf geometri yardımcıları: görünüm dönüşümü, katman matrisi, tutamaçlar,
// yapışma kılavuzları, kırpma çerçevesi. Birim testleri: geometry.test.ts

import type { RectF, Transform } from "./types";

export interface Pt { x: number; y: number }

/** Tuval görünümü: belge pikseli → ekran (CSS px). */
export interface ViewState {
  zoom: number; // 1 = %100
  panX: number; // belge koordinatında görünümün sol-üst köşesi
  panY: number;
}

export const docToScreen = (v: ViewState, p: Pt): Pt => ({ x: (p.x - v.panX) * v.zoom, y: (p.y - v.panY) * v.zoom });
export const screenToDoc = (v: ViewState, p: Pt): Pt => ({ x: p.x / v.zoom + v.panX, y: p.y / v.zoom + v.panY });

/** İmleç altındaki belge noktası sabit kalacak şekilde yakınlaştır. */
export function zoomAt(v: ViewState, screen: Pt, newZoom: number): ViewState {
  const z = clamp(newZoom, 0.02, 64);
  const d = screenToDoc(v, screen);
  return { zoom: z, panX: d.x - screen.x / z, panY: d.y - screen.y / z };
}

/** Belgeyi görünüme sığdır (kenar payıyla). */
export function fitView(docW: number, docH: number, viewW: number, viewH: number, margin = 32): ViewState {
  const z = Math.min((viewW - 2 * margin) / docW, (viewH - 2 * margin) / docH);
  const zoom = clamp(z > 0 ? z : 1, 0.02, 64);
  return { zoom, panX: docW / 2 - viewW / zoom / 2, panY: docH / 2 - viewH / zoom / 2 };
}

export function clamp(v: number, a: number, b: number) {
  return Math.min(b, Math.max(a, v));
}

/** Afin: [a b c d e f] → x' = a x + c y + e, y' = b x + d y + f */
export type Mat = [number, number, number, number, number, number];

export function layerMatrix(t: Transform, bw: number, bh: number): Mat {
  const r = (t.rotation * Math.PI) / 180;
  const cos = Math.cos(r), sin = Math.sin(r);
  const a = cos * t.sx, b = sin * t.sx, c = -sin * t.sy, d = cos * t.sy;
  const e = t.cx - (a * bw) / 2 - (c * bh) / 2;
  const f = t.cy - (b * bw) / 2 - (d * bh) / 2;
  return [a, b, c, d, e, f];
}

export const apply = (m: Mat, p: Pt): Pt => ({ x: m[0] * p.x + m[2] * p.y + m[4], y: m[1] * p.x + m[3] * p.y + m[5] });

export function invert(m: Mat): Mat | null {
  const det = m[0] * m[3] - m[1] * m[2];
  if (Math.abs(det) < 1e-12) return null;
  const id = 1 / det;
  return [m[3] * id, -m[1] * id, -m[2] * id, m[0] * id, (m[2] * m[5] - m[3] * m[4]) * id, (m[1] * m[4] - m[0] * m[5]) * id];
}

/** Katman kutusunun dört köşesi (belge koordinatı): sol-üst, sağ-üst, sağ-alt, sol-alt. */
export function boxCorners(t: Transform, bw: number, bh: number): Pt[] {
  const m = layerMatrix(t, bw, bh);
  return [apply(m, { x: 0, y: 0 }), apply(m, { x: bw, y: 0 }), apply(m, { x: bw, y: bh }), apply(m, { x: 0, y: bh })];
}

export type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w" | "rot";

/** Tutamacın yerel kutu koordinatı (0..1). */
export const HANDLE_UV: Record<Exclude<Handle, "rot">, [number, number]> = {
  nw: [0, 0], n: [0.5, 0], ne: [1, 0], e: [1, 0.5], se: [1, 1], s: [0.5, 1], sw: [0, 1], w: [0, 0.5],
};

/**
 * Tutamaç sürüklemesinden yeni dönüşüm. Karşı kenar/köşe sabit kalır.
 * `keepAspect`: köşe tutamaçlarında oranı korur.
 */
export function resizeFromHandle(
  start: Transform, bw: number, bh: number, handle: Exclude<Handle, "rot">, pointer: Pt, keepAspect: boolean,
): Transform {
  const m = layerMatrix(start, bw, bh);
  const inv = invert(m);
  if (!inv) return start;
  const [hu, hv] = HANDLE_UV[handle];
  const au = 1 - hu, av = 1 - hv; // karşı nokta
  const anchorDoc = apply(m, { x: au * bw, y: av * bh });
  const local = apply(inv, pointer); // yerel (ölçeksiz kutu) koordinat
  // yeni ölçek çarpanları (yerel eksenlerde)
  let fx = hu === 0.5 ? 1 : (local.x - au * bw) / ((hu - au) * bw);
  let fy = hv === 0.5 ? 1 : (local.y - av * bh) / ((hv - av) * bh);
  if (!isFinite(fx)) fx = 1;
  if (!isFinite(fy)) fy = 1;
  if (keepAspect && hu !== 0.5 && hv !== 0.5) {
    const f = Math.abs(fx) > Math.abs(fy) ? fx : fy;
    fx = Math.sign(fx || 1) * Math.abs(f);
    fy = Math.sign(fy || 1) * Math.abs(f);
  }
  const minF = 1e-3;
  if (Math.abs(fx) < minF) fx = minF * Math.sign(fx || 1);
  if (Math.abs(fy) < minF) fy = minF * Math.sign(fy || 1);
  const t: Transform = { ...start, sx: start.sx * fx, sy: start.sy * fy };
  // karşı nokta yerinde kalsın
  const m2 = layerMatrix(t, bw, bh);
  const a2 = apply(m2, { x: au * bw, y: av * bh });
  return { ...t, cx: t.cx + anchorDoc.x - a2.x, cy: t.cy + anchorDoc.y - a2.y };
}

/** Merkez etrafında döndürme; `snap` ise 15° adımlar. */
export function rotateFromPointer(start: Transform, startPointer: Pt, pointer: Pt, snap: boolean): Transform {
  const a0 = Math.atan2(startPointer.y - start.cy, startPointer.x - start.cx);
  const a1 = Math.atan2(pointer.y - start.cy, pointer.x - start.cx);
  let deg = start.rotation + ((a1 - a0) * 180) / Math.PI;
  if (snap) deg = Math.round(deg / 15) * 15;
  deg = ((deg + 180) % 360 + 360) % 360 - 180;
  return { ...start, rotation: Math.round(deg * 100) / 100 };
}

export function unionRects(rs: RectF[]): RectF | null {
  if (!rs.length) return null;
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const r of rs) {
    x0 = Math.min(x0, r.x); y0 = Math.min(y0, r.y);
    x1 = Math.max(x1, r.x + r.w); y1 = Math.max(y1, r.y + r.h);
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

export interface SnapResult { dx: number; dy: number; guidesX: number[]; guidesY: number[] }

/**
 * Taşınan kutunun kenar/merkezlerini hedef çizgilere yapıştırır.
 * `threshold` belge pikseli cinsindendir (ekranda sabit his için zoom'a bölünmeli).
 */
export function snapMove(moving: RectF, dx: number, dy: number, targetsX: number[], targetsY: number[], threshold: number): SnapResult {
  const xs = [moving.x + dx, moving.x + moving.w / 2 + dx, moving.x + moving.w + dx];
  const ys = [moving.y + dy, moving.y + moving.h / 2 + dy, moving.y + moving.h + dy];
  let best = { d: threshold + 1, adj: 0, line: NaN };
  for (const x of xs) for (const t of targetsX) {
    const d = Math.abs(t - x);
    if (d <= threshold && d < best.d) best = { d, adj: t - x, line: t };
  }
  let bestY = { d: threshold + 1, adj: 0, line: NaN };
  for (const y of ys) for (const t of targetsY) {
    const d = Math.abs(t - y);
    if (d <= threshold && d < bestY.d) bestY = { d, adj: t - y, line: t };
  }
  return {
    dx: dx + (best.d <= threshold ? best.adj : 0),
    dy: dy + (bestY.d <= threshold ? bestY.adj : 0),
    guidesX: best.d <= threshold ? [best.line] : [],
    guidesY: bestY.d <= threshold ? [bestY.line] : [],
  };
}

/** Kırpma çerçevesini oran kısıtıyla normalleştirir ve tuvale sınırlar. */
export function constrainCrop(r: RectF, ratio: number | null, docW: number, docH: number): RectF {
  let { x, y, w, h } = normRect(r);
  if (ratio && ratio > 0) {
    if (w / h > ratio) w = h * ratio; else h = w / ratio;
  }
  w = Math.min(w, docW); h = Math.min(h, docH);
  if (ratio && ratio > 0) {
    if (w / h > ratio) w = h * ratio; else h = w / ratio;
  }
  x = clamp(x, 0, docW - w); y = clamp(y, 0, docH - h);
  return { x, y, w: Math.max(1, w), h: Math.max(1, h) };
}

export function normRect(r: RectF): RectF {
  const x = Math.min(r.x, r.x + r.w), y = Math.min(r.y, r.y + r.h);
  return { x, y, w: Math.abs(r.w), h: Math.abs(r.h) };
}

/** Oranlı en büyük merkezî çerçeve. */
export function largestRatioRect(docW: number, docH: number, ratio: number): RectF {
  let w = docW, h = docW / ratio;
  if (h > docH) { h = docH; w = docH * ratio; }
  return { x: (docW - w) / 2, y: (docH - h) / 2, w, h };
}

export function pointInPoly(p: Pt, poly: Pt[]): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const a = poly[i], b = poly[j];
    if ((a.y > p.y) !== (b.y > p.y) && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  }
  return inside;
}

/** Görünür belge bölgesi ve istenecek render ölçeği. */
export function renderRequest(v: ViewState, viewW: number, viewH: number, docW: number, docH: number, dpr: number) {
  const x0 = Math.max(0, Math.floor(v.panX));
  const y0 = Math.max(0, Math.floor(v.panY));
  const x1 = Math.min(docW, Math.ceil(v.panX + viewW / v.zoom));
  const y1 = Math.min(docH, Math.ceil(v.panY + viewH / v.zoom));
  if (x1 <= x0 || y1 <= y0) return null;
  // yakınlaştırınca belge çözünürlüğünden fazlası istenmez; pikseller büyütülerek çizilir
  const scale = Math.min(v.zoom * dpr, 1);
  const outW = Math.max(1, Math.round((x1 - x0) * scale));
  const outH = Math.max(1, Math.round((y1 - y0) * scale));
  return { x0, y0, w: x1 - x0, h: y1 - y0, outW, outH, scale: outW / (x1 - x0) };
}

// ---------------------------------------------------------------- cetvel

const RULER_STEPS = [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 2500, 5000, 10000, 20000, 50000];

/** Ana çentik aralığı (belge pikseli) ve ara çentik sayısı: ana çentikler en az
 *  `minPx` CSS piksel aralıklı olur, ara çentikler en az 5 px. */
export function rulerStep(zoom: number, minPx = 64): { major: number; subdiv: number } {
  const major = RULER_STEPS.find((s) => s * zoom >= minPx) ?? RULER_STEPS[RULER_STEPS.length - 1];
  const cands = major % 10 === 0 ? [10, 5, 2] : major % 5 === 0 ? [5] : major % 2 === 0 ? [2] : [1];
  const subdiv = cands.find((n) => (major / n) * zoom >= 5) ?? 1;
  return { major, subdiv };
}

export interface RulerTick { screen: number; value: number; major: boolean }

/** Ekranın [0, length] aralığındaki çentikler. `pan` görünümün sol/üst
 *  kenarındaki belge koordinatıdır (ViewState.panX / panY). */
export function rulerTicks(zoom: number, pan: number, length: number): RulerTick[] {
  const { major, subdiv } = rulerStep(zoom);
  const step = major / subdiv;
  const first = Math.floor(pan / step);
  const last = Math.ceil((pan + length / zoom) / step);
  const out: RulerTick[] = [];
  for (let i = first; i <= last && out.length < 5000; i++) {
    const value = i * step;
    const isMajor = i % subdiv === 0;
    out.push({ screen: (value - pan) * zoom, value: Math.round(value * 1000) / 1000, major: isMajor });
  }
  return out;
}

/** `pos` en yakın hedefe `tol` (belge pikseli) içindeyse ona yapışır. */
export function snapValue(pos: number, targets: number[], tol: number): number {
  let best = pos, bd = tol;
  for (const t of targets) {
    const d = Math.abs(t - pos);
    if (d <= bd) { bd = d; best = t; }
  }
  return best;
}
