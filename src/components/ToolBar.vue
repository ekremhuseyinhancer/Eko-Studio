<script setup lang="ts">
import { store } from "../store";
import type { Tool } from "../types";

const tools: { id: Tool; label: string; key: string; icon: string }[] = [
  { id: "move", label: "Taşı ve dönüştür", key: "V", icon: "M12 2l3 3h-2v6h6V9l3 3-3 3v-2h-6v6h2l-3 3-3-3h2v-6H5v2l-3-3 3-3v2h6V5H9z" },
  { id: "marquee-rect", label: "Dikdörtgen seçim", key: "M", icon: "M3 3h4v2H5v2H3zm6 0h6v2H9zm8 0h4v4h-2V5h-2zM3 9h2v6H3zm16 0h2v6h-2zM3 17h2v2h2v2H3zm16 0h2v4h-4v-2h2zM9 19h6v2H9z" },
  { id: "marquee-ellipse", label: "Elips seçim", key: "Shift+M", icon: "M12 4c5 0 9 3.6 9 8s-4 8-9 8-9-3.6-9-8 4-8 9-8zm0 2c-3.9 0-7 2.7-7 6s3.1 6 7 6 7-2.7 7-6-3.1-6-7-6z" },
  { id: "lasso", label: "Serbest kement", key: "L", icon: "M12 3c5 0 9 2.7 9 6s-4 6-9 6c-1 0-2-.1-2.9-.3.6.8.9 1.6.9 2.3 0 2-2 4-4 4l-.5-2c1.3 0 2.5-1.1 2.5-2 0-.9-1-1.9-2.5-2.7C3.9 13.2 3 11.2 3 9c0-3.3 4-6 9-6zm0 2C8 5 5 7 5 9s3 4 7 4 7-2 7-4-3-4-7-4z" },
  { id: "wand", label: "Sihirli değnek", key: "W", icon: "M3 19l11-11 2 2L5 21zm13-15l1-2 1 2 2 1-2 1-1 2-1-2-2-1zm4 6l.7-1.3L22 8l-1.3-.7L20 6l-.7 1.3L18 8l1.3.7z" },
  { id: "crop", label: "Kırp", key: "C", icon: "M6 2v14h14v2h-4v4h-2v-4H6a2 2 0 01-2-2V8H0V6h4V2zm2 4h8a2 2 0 012 2v6h-2V8H8z" },
  { id: "brush", label: "Fırça", key: "B", icon: "M20.7 4.6l-1.3-1.3a1 1 0 00-1.4 0L9 12.3l2.7 2.7 9-9a1 1 0 000-1.4zM7 14c-1.7 0-3 1.3-3 3 0 1.3-1.2 2-2 2 .9 1.2 2.5 2 4 2 2.2 0 4-1.8 4-4 0-1.7-1.3-3-3-3z" },
  { id: "eraser", label: "Silgi", key: "E", icon: "M16.2 3.6l4.2 4.2a2 2 0 010 2.8L11 20h9v2H7l-4.4-4.4a2 2 0 010-2.8L13.4 3.6a2 2 0 012.8 0zM5.5 15.3l3.6 3.6 3.3-3.3-3.6-3.6z" },
  { id: "eyedropper", label: "Renk damlalığı", key: "I", icon: "M20.7 5.6l-2.3-2.3a1 1 0 00-1.4 0l-3.1 3.1-1.9-1.9-1.4 1.4 1.4 1.4L3 16.3V21h4.7l9-9 1.4 1.4 1.4-1.4-1.9-1.9 3.1-3.1a1 1 0 000-1.4zM6.9 19H5v-1.9l8.1-8.1 1.9 1.9z" },
  { id: "text", label: "Yazı", key: "T", icon: "M5 4h14v3h-2V6h-4v12h2v2H9v-2h2V6H7v1H5z" },
  { id: "shape", label: "Şekil", key: "U", icon: "M3 3h9v9H3zm2 2v5h5V5zm11 1a5 5 0 110 10 5 5 0 010-10zm0 2a3 3 0 100 6 3 3 0 000-6zM6 14l4 7H2z" },
  { id: "hand", label: "El (kaydır) — Boşluk tuşu", key: "H", icon: "M13 2a1.5 1.5 0 011.5 1.5V10h1V4.5a1.5 1.5 0 013 0V12h1V7.5a1.5 1.5 0 013 0V15c0 3.9-3.1 7-7 7h-2c-2.4 0-4.4-1.3-5.6-3.3L4 13.4a1.5 1.5 0 012.5-1.6L8 14V5.5a1.5 1.5 0 013 0V10h.5V3.5A1.5 1.5 0 0113 2z" },
  { id: "zoom", label: "Yakınlaştır (Alt: uzaklaştır)", key: "Z", icon: "M10 3a7 7 0 015.6 11.2l5.6 5.6-1.4 1.4-5.6-5.6A7 7 0 1110 3zm0 2a5 5 0 100 10 5 5 0 000-10zm-1 2h2v2h2v2h-2v2H9v-2H7V9h2z" },
];

function swap() {
  const f = store.fg;
  store.fg = store.bg;
  store.bg = f;
}
const hex6 = (c: string) => c.slice(0, 7);
</script>

<template>
  <aside class="toolbar" aria-label="Araçlar">
    <button
      v-for="t in tools"
      :key="t.id"
      class="tool"
      :class="{ on: store.tool === t.id }"
      :title="`${t.label} (${t.key})`"
      :aria-label="t.label"
      @click="store.tool = t.id"
    >
      <svg viewBox="0 0 24 24" width="20" height="20"><path :d="t.icon" fill="currentColor" /></svg>
    </button>
    <div class="colors" title="Ön plan / arka plan rengi (X: değiştir, D: varsayılan)">
      <label class="sw fg" :style="{ background: hex6(store.fg) }" title="Ön plan rengi">
        <input type="color" :value="hex6(store.fg)" @input="store.fg = ($event.target as HTMLInputElement).value + 'ff'" />
      </label>
      <label class="sw bg" :style="{ background: hex6(store.bg) }" title="Arka plan rengi">
        <input type="color" :value="hex6(store.bg)" @input="store.bg = ($event.target as HTMLInputElement).value + 'ff'" />
      </label>
      <button class="swap" title="Renkleri değiştir (X)" @click="swap">⇄</button>
    </div>
  </aside>
</template>

<style scoped>
.toolbar { width: 48px; background: #1e2026; border-right: 1px solid #2b2f37; display: flex; flex-direction: column; align-items: center; padding: 6px 0; gap: 2px; overflow-y: auto; overflow-x: hidden; flex-shrink: 0; box-sizing: border-box; }
.tool { width: 36px; height: 34px; border: 0; border-radius: 6px; background: none; color: #c9ccd3; display: flex; align-items: center; justify-content: center; }
.tool:hover { background: #2b2f38; }
.tool.on { background: #3b82f6; color: #fff; }
.colors { position: relative; width: 40px; height: 44px; margin-top: 10px; }
.sw { position: absolute; width: 24px; height: 24px; border: 2px solid #e5e7eb; border-radius: 4px; cursor: pointer; overflow: hidden; }
.sw input { opacity: 0; width: 100%; height: 100%; cursor: pointer; }
.fg { left: 2px; top: 2px; z-index: 2; }
.bg { left: 14px; top: 14px; }
.swap { position: absolute; right: -4px; top: -2px; border: 0; background: none; color: #9aa0aa; font-size: 11px; padding: 0; }
</style>
