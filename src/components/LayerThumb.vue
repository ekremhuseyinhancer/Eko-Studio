<script setup lang="ts">
// Katman veya maske küçük resmi (Rust'ta render edilir, sürüme göre önbelleklenir).
import { onMounted, ref, watch } from "vue";
import { api } from "../api";

const props = defineProps<{ id: number; rev: number; mask?: boolean; tick: number }>();
const cv = ref<HTMLCanvasElement>();
const cache = (window as unknown as { __ekoThumbs?: Map<string, ImageData> });
cache.__ekoThumbs ??= new Map();

async function load() {
  const key = `${props.id}:${props.rev}:${props.mask ? 1 : 0}:${props.mask ? 0 : props.tick}`;
  let data = cache.__ekoThumbs!.get(key);
  if (!data) {
    try {
      const b = await api.thumbnail(props.id, 64, !!props.mask);
      const dv = new DataView(b.buffer, b.byteOffset, 8);
      const w = dv.getUint32(0, true), h = dv.getUint32(4, true);
      data = new ImageData(new Uint8ClampedArray(b.buffer, b.byteOffset + 8, w * h * 4).slice(), w, h);
      if (cache.__ekoThumbs!.size > 400) cache.__ekoThumbs!.clear();
      cache.__ekoThumbs!.set(key, data);
    } catch {
      return;
    }
  }
  const c = cv.value;
  if (!c) return;
  c.width = 40;
  c.height = 40;
  const ctx = c.getContext("2d")!;
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, 40, 40);
  ctx.fillStyle = "#d6d6d6";
  for (let y = 0; y < 40; y += 8) for (let x = (y / 8) % 2 ? 8 : 0; x < 40; x += 16) ctx.fillRect(x, y, 8, 8);
  const tmp = document.createElement("canvas");
  tmp.width = data.width;
  tmp.height = data.height;
  tmp.getContext("2d")!.putImageData(data, 0, 0);
  const s = Math.min(40 / data.width, 40 / data.height);
  const w = data.width * s, h = data.height * s;
  ctx.drawImage(tmp, (40 - w) / 2, (40 - h) / 2, w, h);
}
onMounted(load);
watch(() => [props.id, props.rev, props.mask, props.tick], load);
</script>

<template><canvas ref="cv" class="thumb" width="40" height="40" /></template>

<style scoped>
.thumb { width: 40px; height: 40px; border-radius: 3px; display: block; }
</style>
