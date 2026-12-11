<script setup lang="ts">
// Tuvalin üst/sol kenarındaki cetvel. Birim: belge pikseli. Yakınlaştırma ve
// kaydırmayla birlikte güncellenir; imleç konumu, seçili katmanın kenarları
// ve kılavuzlar işaretlenir. Cetvelden tuvale sürükleyince kılavuz eklenir.
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { active, store, toast } from "../store";
import { rulerTicks, screenToDoc } from "../geometry";
import { addGuide, guidePos } from "../guides";

const props = defineProps<{ horizontal: boolean }>();
const cv = ref<HTMLCanvasElement>();
const SIZE = 20;
let w = 100, h = SIZE, dpr = 1;
let ro: ResizeObserver | null = null;

function canvasWrap(): HTMLElement | null {
  return cv.value?.closest(".canvas-area")?.querySelector(".canvas-wrap") ?? null;
}

function draw() {
  const c = cv.value;
  if (!c) return;
  const ctx = c.getContext("2d")!;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.fillStyle = "#202329";
  ctx.fillRect(0, 0, w, h);
  const len = props.horizontal ? w : h;
  const v = store.view;
  const pan = props.horizontal ? v.panX : v.panY;
  const along = (screen: number, from: number, to: number, color: string) => {
    ctx.fillStyle = color;
    if (props.horizontal) ctx.fillRect(screen, from, 1, to - from);
    else ctx.fillRect(from, screen, to - from, 1);
  };
  if (store.doc.open) {
    // belge alanı biraz daha açık
    const docLen = props.horizontal ? store.doc.width : store.doc.height;
    const a = Math.max(0, (0 - pan) * v.zoom), b = Math.min(len, (docLen - pan) * v.zoom);
    if (b > a) {
      ctx.fillStyle = "#2a2e36";
      if (props.horizontal) ctx.fillRect(a, 0, b - a, h);
      else ctx.fillRect(0, a, w, b - a);
    }
    // seçili katmanın kapladığı aralık
    const l = active.value;
    if (l?.bounds) {
      const s0 = ((props.horizontal ? l.bounds.x : l.bounds.y) - pan) * v.zoom;
      const s1 = s0 + (props.horizontal ? l.bounds.w : l.bounds.h) * v.zoom;
      ctx.fillStyle = "rgba(59,130,246,0.22)";
      if (props.horizontal) ctx.fillRect(s0, h - 3, s1 - s0, 3);
      else ctx.fillRect(w - 3, s0, 3, s1 - s0);
    }
  }
  ctx.font = "10px system-ui, sans-serif";
  ctx.textBaseline = "top";
  for (const t of rulerTicks(v.zoom, pan, len)) {
    const s = Math.round(t.screen);
    const tl = t.major ? SIZE : SIZE * 0.3;
    along(s, SIZE - tl, SIZE, t.major ? "#7c818c" : "#4b505a");
    if (t.major) {
      ctx.fillStyle = "#a3a8b3";
      const label = String(t.value);
      if (props.horizontal) ctx.fillText(label, s + 3, 2);
      else {
        ctx.save();
        ctx.translate(2, s + 3);
        ctx.rotate(Math.PI / 2);
        ctx.fillText(label, 0, -10);
        ctx.restore();
      }
    }
  }
  if (store.doc.open && store.showGuides) {
    for (const g of store.doc.guides) {
      // üst cetvel x eksenidir: dikey kılavuzları (x) gösterir; sol cetvel yatayları
      if (g.horizontal === props.horizontal) continue;
      const s = Math.round((g.pos - pan) * v.zoom);
      ctx.fillStyle = "#22d3ee";
      if (props.horizontal) ctx.fillRect(s - 3, SIZE - 4, 7, 4);
      else ctx.fillRect(SIZE - 4, s - 3, 4, 7);
    }
  }
  const d = store.guideDraft;
  if (d && d.horizontal !== props.horizontal) along(Math.round((d.pos - pan) * v.zoom), 0, SIZE, "#22d3ee");
  const cur = store.cursorDoc;
  if (cur) along(Math.round(((props.horizontal ? cur.x : cur.y) + 0.5 - pan) * v.zoom), 0, SIZE, "#f472b6");
  // kenar çizgisi
  ctx.fillStyle = "#2b2f37";
  if (props.horizontal) ctx.fillRect(0, h - 1, w, 1);
  else ctx.fillRect(w - 1, 0, 1, h);
}

function resize() {
  const c = cv.value;
  if (!c) return;
  dpr = window.devicePixelRatio || 1;
  w = Math.max(1, c.clientWidth);
  h = Math.max(1, c.clientHeight);
  c.width = Math.round(w * dpr);
  c.height = Math.round(h * dpr);
  draw();
}

// ---------------------------------------------------------------- kılavuz çekme

let dragging = false;
function onDown(e: PointerEvent) {
  if (!store.doc.open || e.button !== 0) return;
  if (store.lockGuides) { toast("Kılavuzlar kilitli (Görünüm menüsü).", "info"); return; }
  cv.value!.setPointerCapture(e.pointerId);
  dragging = true;
  store.showGuides = true;
  // üst cetvel yatay kılavuz, sol cetvel dikey kılavuz üretir
  store.guideDraft = null;
}
function onMove(e: PointerEvent) {
  if (!dragging) {
    const wrapEl = canvasWrap();
    if (wrapEl && store.doc.open) {
      const r = wrapEl.getBoundingClientRect();
      const p = screenToDoc(store.view, { x: e.clientX - r.left, y: e.clientY - r.top });
      store.cursorDoc = { x: Math.floor(p.x), y: Math.floor(p.y) };
    }
    return;
  }
  const wrapEl = canvasWrap();
  if (!wrapEl) return;
  const r = wrapEl.getBoundingClientRect();
  const over = e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
  const p = screenToDoc(store.view, { x: e.clientX - r.left, y: e.clientY - r.top });
  const g = guidePos(props.horizontal, props.horizontal ? p.y : p.x, e.altKey);
  store.guideDraft = over && g.inside ? { index: null, horizontal: props.horizontal, pos: g.pos } : null;
}
function onUp(e: PointerEvent) {
  if (!dragging) return;
  dragging = false;
  try { cv.value?.releasePointerCapture(e.pointerId); } catch { /* yok */ }
  const d = store.guideDraft;
  store.guideDraft = null;
  if (!d) return;
  addGuide({ horizontal: d.horizontal, pos: d.pos });
}
function onLeave() {
  if (!dragging) store.cursorDoc = null;
}

onMounted(() => {
  ro = new ResizeObserver(resize);
  ro.observe(cv.value!);
  resize();
});
onBeforeUnmount(() => ro?.disconnect());
watch(
  () => [store.view.zoom, store.view.panX, store.view.panY, store.cursorDoc, store.guideDraft, store.doc.guides,
    store.showGuides, store.doc.open, store.doc.width, store.doc.height, active.value?.bounds],
  draw,
  { deep: true },
);
</script>

<template>
  <canvas
    ref="cv"
    class="ruler"
    :class="horizontal ? 'h' : 'v'"
    :title="horizontal ? 'Cetvel (piksel) — aşağı sürükleyerek yatay kılavuz ekleyin' : 'Cetvel (piksel) — sağa sürükleyerek dikey kılavuz ekleyin'"
    @pointerdown="onDown"
    @pointermove="onMove"
    @pointerup="onUp"
    @pointercancel="onUp"
    @pointerleave="onLeave"
  />
</template>

<style scoped>
.ruler { display: block; width: 100%; height: 100%; touch-action: none; }
.ruler.h { cursor: row-resize; }
.ruler.v { cursor: col-resize; }
</style>
