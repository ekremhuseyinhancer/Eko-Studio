// Kılavuz çizgileri: yapışma hedefleri ve konum hesabı (cetvel ve tuval ortak).
import { api } from "./api";
import { flatLayers, gestureKey, run, store } from "./store";
import { snapValue } from "./geometry";
import type { Guide } from "./types";

export function guideTargets(horizontal: boolean): number[] {
  const t = horizontal ? [0, store.doc.height / 2, store.doc.height] : [0, store.doc.width / 2, store.doc.width];
  for (const l of flatLayers()) {
    if (!l.visible || !l.bounds || l.kind === "group") continue;
    const b = l.bounds;
    if (horizontal) t.push(b.y, b.y + b.h / 2, b.y + b.h);
    else t.push(b.x, b.x + b.w / 2, b.x + b.w);
  }
  const s = store.doc.selection;
  if (s) {
    if (horizontal) t.push(s.y, s.y + s.h);
    else t.push(s.x, s.x + s.w);
  }
  return t;
}

/** Belge koordinatını kılavuz konumuna çevirir (yapışma + yarım piksel).
 *  `inside`: konum tuvalin içinde mi. */
export function guidePos(horizontal: boolean, docValue: number, altKey: boolean): { pos: number; inside: boolean } {
  let pos = Math.round(docValue);
  if (store.snapping && !altKey) {
    const s = snapValue(docValue, guideTargets(horizontal), 6 / store.view.zoom);
    if (s !== docValue) pos = s;
  }
  pos = Math.round(pos * 2) / 2;
  const limit = horizontal ? store.doc.height : store.doc.width;
  return { pos, inside: pos >= 0 && pos <= limit };
}

export function setGuides(guides: Guide[]) {
  return run(() => api.setGuides(guides, gestureKey("guide")));
}

export function addGuide(g: Guide) {
  return setGuides([...store.doc.guides, g]);
}

export function clearGuides() {
  if (store.doc.guides.length) return setGuides([]);
}

/** Tuvalin ortasına (veya kenarlarına) hazır kılavuzlar. */
export function addCenterGuides() {
  const w = store.doc.width, h = store.doc.height;
  const want: Guide[] = [{ horizontal: false, pos: w / 2 }, { horizontal: true, pos: h / 2 }];
  const have = store.doc.guides;
  const add = want
    .map((g) => ({ ...g, pos: Math.round(g.pos * 2) / 2 }))
    .filter((g) => !have.some((x) => x.horizontal === g.horizontal && x.pos === g.pos));
  if (add.length) return setGuides([...have, ...add]);
}
