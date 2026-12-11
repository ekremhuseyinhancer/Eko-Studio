<script setup lang="ts">
// Önce / sonra karşılaştırması: eşzamanlı yakınlaştırma ve kaydırma.
import { onMounted, ref, watch } from "vue";

const props = defineProps<{ before: ImageBitmap | null; after: ImageBitmap | null }>();
const a = ref<HTMLCanvasElement>();
const b = ref<HTMLCanvasElement>();
const zoom = ref(0); // 0 = sığdır
const pan = ref({ x: 0.5, y: 0.5 }); // görüntü merkezinin normalleştirilmiş konumu
let dragging: { x: number; y: number; px: number; py: number } | null = null;

function draw(c: HTMLCanvasElement | undefined, img: ImageBitmap | null) {
  if (!c) return;
  const dpr = window.devicePixelRatio || 1;
  const W = c.clientWidth, H = c.clientHeight;
  c.width = W * dpr;
  c.height = H * dpr;
  const ctx = c.getContext("2d")!;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, W, H);
  ctx.fillStyle = "#d6d6d6";
  for (let y = 0; y < H; y += 8) for (let x = (y / 8) % 2 ? 8 : 0; x < W; x += 16) ctx.fillRect(x, y, 8, 8);
  if (!img) return;
  const fitZ = Math.min(W / img.width, H / img.height);
  const z = zoom.value || fitZ;
  ctx.imageSmoothingEnabled = z < 2;
  const cx = pan.value.x * img.width, cy = pan.value.y * img.height;
  ctx.drawImage(img, W / 2 - cx * z, H / 2 - cy * z, img.width * z, img.height * z);
}
function redraw() {
  draw(a.value, props.before);
  draw(b.value, props.after);
}
function wheel(e: WheelEvent) {
  const img = props.after ?? props.before;
  if (!img || !a.value) return;
  const fitZ = Math.min(a.value.clientWidth / img.width, a.value.clientHeight / img.height);
  const cur = zoom.value || fitZ;
  zoom.value = Math.min(16, Math.max(fitZ, cur * Math.exp(-e.deltaY * 0.002)));
  redraw();
}
function down(e: PointerEvent) {
  dragging = { x: e.clientX, y: e.clientY, px: pan.value.x, py: pan.value.y };
  (e.target as HTMLElement).setPointerCapture(e.pointerId);
}
function move(e: PointerEvent) {
  const img = props.after ?? props.before;
  if (!dragging || !img || !a.value) return;
  const fitZ = Math.min(a.value.clientWidth / img.width, a.value.clientHeight / img.height);
  const z = zoom.value || fitZ;
  pan.value = {
    x: Math.min(1, Math.max(0, dragging.px - (e.clientX - dragging.x) / z / img.width)),
    y: Math.min(1, Math.max(0, dragging.py - (e.clientY - dragging.y) / z / img.height)),
  };
  redraw();
}
function setZoom(z: number) {
  zoom.value = z;
  if (z === 0) pan.value = { x: 0.5, y: 0.5 };
  redraw();
}
onMounted(redraw);
watch(() => [props.before, props.after], redraw);
</script>

<template>
  <div class="cmp">
    <div class="bar">
      <button class="btn sm" @click="setZoom(0)">Sığdır</button>
      <button class="btn sm" @click="setZoom(1)">%100</button>
      <button class="btn sm" @click="setZoom(2)">%200</button>
      <span class="muted small">Tekerlek: yakınlaştır · Sürükle: kaydır (iki görünüm birlikte hareket eder)</span>
    </div>
    <div class="panes">
      <figure>
        <canvas ref="a" @wheel.prevent="wheel" @pointerdown="down" @pointermove="move" @pointerup="dragging = null" />
        <figcaption>Önce (düzleştirilmiş belge)</figcaption>
      </figure>
      <figure>
        <canvas ref="b" @wheel.prevent="wheel" @pointerdown="down" @pointermove="move" @pointerup="dragging = null" />
        <figcaption>Sonra (kaydedilecek dosyanın kendisi)</figcaption>
      </figure>
    </div>
  </div>
</template>

<style scoped>
.cmp { display: flex; flex-direction: column; gap: 6px; }
.bar { display: flex; gap: 6px; align-items: center; }
.panes { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
figure { margin: 0; }
canvas { width: 100%; height: 260px; border-radius: 6px; border: 1px solid #3a3e48; cursor: grab; display: block; }
figcaption { font-size: 11.5px; color: #9aa0aa; margin-top: 3px; }
</style>
