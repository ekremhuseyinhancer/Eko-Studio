<script setup lang="ts">
import { computed } from "vue";
import { active, store } from "../store";
import * as A from "../actions";
import { api } from "../api";
import { run } from "../store";
import { fitView, zoomAt } from "../geometry";
import type { SelMode, ShapeKind } from "../types";

const modes: { id: SelMode; label: string; title: string }[] = [
  { id: "replace", label: "Yeni", title: "Yeni seçim" },
  { id: "add", label: "Ekle", title: "Seçime ekle (Shift)" },
  { id: "subtract", label: "Çıkar", title: "Seçimden çıkar (Alt)" },
  { id: "intersect", label: "Kesişim", title: "Kesişim (Shift+Alt)" },
];
const shapes: { id: ShapeKind; label: string }[] = [
  { id: "rect", label: "Dikdörtgen" },
  { id: "rounded-rect", label: "Yuvarlatılmış" },
  { id: "circle", label: "Daire" },
  { id: "ellipse", label: "Elips" },
  { id: "triangle", label: "Üçgen" },
  { id: "line", label: "Çizgi" },
  { id: "arrow", label: "Ok" },
];
const brushOpts = computed(() => (store.tool === "eraser" ? store.eraser : store.brush));
const hex6 = (c: string | null) => (c ?? "#000000").slice(0, 7);
const toolName = computed(() => ({
  move: "Taşı", "marquee-rect": "Dikdörtgen seçim", "marquee-ellipse": "Elips seçim", lasso: "Kement", wand: "Sihirli değnek",
  crop: "Kırp", brush: "Fırça", eraser: "Silgi", eyedropper: "Damlalık", text: "Yazı", shape: "Şekil", hand: "El", zoom: "Yakınlaştır",
}[store.tool]));

async function applyFeather() {
  if (store.feather > 0) await run(() => api.feather(store.feather));
}
function fit() {
  store.view = fitView(store.doc.width, store.doc.height, store.viewSize.w, store.viewSize.h);
}
function actual() {
  store.view = zoomAt(fitView(store.doc.width, store.doc.height, store.viewSize.w, store.viewSize.h), { x: store.viewSize.w / 2, y: store.viewSize.h / 2 }, 1);
}
function swapTarget() {
  const w = store.crop.targetW;
  store.crop.targetW = store.crop.targetH;
  store.crop.targetH = w;
}
</script>

<template>
  <div class="options">
    <span class="tname">{{ toolName }}</span>
    <template v-if="store.tool === 'move'">
      <label class="chk"><input v-model="store.snapping" type="checkbox" /> Kılavuzlara yapış</label>
      <span class="hint">Tıkla: katman seç · Shift: çoklu · Köşe tutamacı: oranlı (Shift: serbest) · Döndürme tutamacı (Shift: 15°) · Ok tuşları: 1 px</span>
      <div class="grow" />
      <button class="ib" title="Sola hizala" @click="A.align('left', false)">⇤</button>
      <button class="ib" title="Yatay ortala" @click="A.align('h-center', false)">↔</button>
      <button class="ib" title="Sağa hizala" @click="A.align('right', false)">⇥</button>
      <button class="ib" title="Üste hizala" @click="A.align('top', false)">⤒</button>
      <button class="ib" title="Dikey ortala" @click="A.align('v-center', false)">↕</button>
      <button class="ib" title="Alta hizala" @click="A.align('bottom', false)">⤓</button>
      <button class="btn sm" title="Tuvalde ortala" @click="A.align('h-center', true).then(() => A.align('v-center', true))">Tuvalde ortala</button>
    </template>

    <template v-else-if="['marquee-rect', 'marquee-ellipse', 'lasso', 'wand'].includes(store.tool)">
      <div class="seg">
        <button v-for="m in modes" :key="m.id" :class="{ on: store.selMode === m.id }" :title="m.title" @click="store.selMode = m.id">{{ m.label }}</button>
      </div>
      <template v-if="store.tool === 'wand'">
        <label>Tolerans <input v-model.number="store.wand.tolerance" type="range" min="0" max="255" /> <input v-model.number="store.wand.tolerance" class="num" type="number" min="0" max="255" /></label>
        <label class="chk"><input v-model="store.wand.contiguous" type="checkbox" /> Bitişik</label>
        <label class="chk" title="Kapalıysa yalnızca etkin katman örneklenir"><input v-model="store.wand.sampleAll" type="checkbox" /> Tüm katmanlardan örnekle</label>
      </template>
      <label>Yumuşatma <input v-model.number="store.feather" class="num" type="number" min="0" max="250" /> px</label>
      <button class="btn sm" :disabled="!store.doc.selection || store.feather <= 0" @click="applyFeather">Kenarı yumuşat</button>
      <button class="btn sm" :disabled="!store.doc.open" @click="A.invertSelection">Ters çevir</button>
      <button class="btn sm" :disabled="!store.doc.selection" @click="A.deselect">Seçimi kaldır</button>
      <button class="btn sm" :disabled="!store.doc.selection || !active" @click="A.copySelectionToLayer">Yeni katmana kopyala</button>
      <button class="btn sm" :disabled="!store.doc.selection || !active || !!active?.mask" @click="A.addMask('from-selection')">Seçimden maske</button>
    </template>

    <template v-else-if="store.tool === 'crop'">
      <label>Oran
        <select v-model="store.crop.ratio">
          <option value="free">Serbest</option>
          <option value="1:1">1:1</option>
          <option value="4:3">4:3</option>
          <option value="3:4">3:4</option>
          <option value="3:2">3:2</option>
          <option value="2:3">2:3</option>
          <option value="16:9">16:9</option>
          <option value="9:16">9:16</option>
          <option value="target">Hedef piksel ölçüsü</option>
        </select>
      </label>
      <template v-if="store.crop.ratio === 'target'">
        <input v-model.number="store.crop.targetW" class="num" type="number" min="1" max="20000" title="Çıktı genişliği (px)" />
        <span>×</span>
        <input v-model.number="store.crop.targetH" class="num" type="number" min="1" max="20000" title="Çıktı yüksekliği (px)" />
        <span>px</span>
        <button class="ib" title="Yönü değiştir" @click="swapTarget">⇄</button>
        <span class="hint">Çerçeve bu oranda kilitlidir; seçilen alan esnetilmeden tam bu ölçüye getirilir.</span>
      </template>
      <span v-else class="hint">Çerçeveyi sürükleyin, köşelerden boyutlandırın; içindeki alan kalır.</span>
      <div class="grow" />
      <button class="btn sm" @click="store.crop.rect = null; store.tool = 'crop'">Sıfırla (Esc)</button>
      <button class="btn sm primary" :disabled="!store.crop.rect" @click="A.applyCrop">Kırp (Enter)</button>
    </template>

    <template v-else-if="store.tool === 'brush' || store.tool === 'eraser'">
      <label>Boyut <input v-model.number="brushOpts.size" type="range" min="1" max="500" /> <input v-model.number="brushOpts.size" class="num" type="number" min="1" max="1000" /> px</label>
      <label>Sertlik <input v-model.number="brushOpts.hardness" type="range" min="0" max="1" step="0.01" /> {{ Math.round(brushOpts.hardness * 100) }}%</label>
      <label>Opaklık <input v-model.number="brushOpts.opacity" type="range" min="0.01" max="1" step="0.01" /> {{ Math.round(brushOpts.opacity * 100) }}%</label>
      <div class="seg" title="Fırçanın neyi düzenlediği">
        <button :class="{ on: store.editTarget === 'pixels' }" @click="store.editTarget = 'pixels'">Katman pikselleri</button>
        <button :class="{ on: store.editTarget === 'mask' }" :disabled="!active?.mask" @click="store.editTarget = 'mask'">Maske</button>
      </div>
      <span v-if="store.editTarget === 'mask'" class="hint warn">Maske düzenleniyor: siyah gizler, beyaz gösterir, gri kısmen gösterir{{ store.tool === 'eraser' ? ' (silgi beyaz boyar)' : '' }}.</span>
      <span v-else-if="active && active.kind !== 'raster' && active.kind !== 'group'" class="hint warn">Yazı/şekil katmanına boyamak için önce Katman › Rasterleştir.</span>
    </template>

    <template v-else-if="store.tool === 'eyedropper'">
      <span class="hint">Tıkla: ön plan rengini al · Alt+tıkla: arka plan rengini al (birleşik görüntüden)</span>
    </template>

    <template v-else-if="store.tool === 'text'">
      <label>Yazı tipi
        <select v-model="store.textDefaults.fontFamily">
          <option v-for="f in store.fonts" :key="f" :value="f">{{ f }}</option>
        </select>
      </label>
      <label>Boyut <input v-model.number="store.textDefaults.fontSize" class="num" type="number" min="1" max="2000" /> px</label>
      <label class="chk"><input v-model="store.textDefaults.bold" type="checkbox" /> <b>K</b></label>
      <label class="chk"><input v-model="store.textDefaults.italic" type="checkbox" /> <i>İ</i></label>
      <span class="hint">Renk: ön plan rengi. Tuvale tıklayın; metni sağdaki Özellikler panelinden düzenleyin.</span>
    </template>

    <template v-else-if="store.tool === 'shape'">
      <div class="seg">
        <button v-for="s in shapes" :key="s.id" :class="{ on: store.shapeKind === s.id }" @click="store.shapeKind = s.id">{{ s.label }}</button>
      </div>
      <label class="chk"><input type="checkbox" :checked="store.shapeDefaults.fill !== null" @change="store.shapeDefaults.fill = ($event.target as HTMLInputElement).checked ? '#3b82f6ff' : null" /> Dolgu</label>
      <input v-if="store.shapeDefaults.fill" type="color" :value="hex6(store.shapeDefaults.fill)" @input="store.shapeDefaults.fill = ($event.target as HTMLInputElement).value + 'ff'" />
      <label class="chk"><input type="checkbox" :checked="store.shapeDefaults.stroke !== null" @change="store.shapeDefaults.stroke = ($event.target as HTMLInputElement).checked ? '#111827ff' : null" /> Kenarlık</label>
      <input v-if="store.shapeDefaults.stroke" type="color" :value="hex6(store.shapeDefaults.stroke)" @input="store.shapeDefaults.stroke = ($event.target as HTMLInputElement).value + 'ff'" />
      <label>Kalınlık <input v-model.number="store.shapeDefaults.strokeWidth" class="num" type="number" min="0" max="200" /></label>
      <span class="hint">Sürükleyerek çizin (Shift: kare/daire).</span>
    </template>

    <template v-else-if="store.tool === 'hand' || store.tool === 'zoom'">
      <button class="btn sm" :disabled="!store.doc.open" @click="fit">Ekrana sığdır</button>
      <button class="btn sm" :disabled="!store.doc.open" @click="actual">%100</button>
      <span class="hint">Ctrl/⌘ + tekerlek: yakınlaştır · Tekerlek: kaydır · Boşluk + sürükle: kaydır</span>
    </template>
  </div>
</template>

<style scoped>
.options { display: flex; align-items: center; gap: 10px; height: 40px; padding: 0 10px; background: #1e2026; border-bottom: 1px solid #2b2f37; font-size: 12.5px; white-space: nowrap; overflow-x: auto; }
.tname { font-weight: 600; color: #e5e7eb; min-width: 92px; }
label { display: flex; align-items: center; gap: 6px; color: #c9ccd3; }
.chk { gap: 4px; }
.num { width: 64px; }
input[type="range"] { width: 110px; }
.hint { color: #8b919c; font-size: 12px; min-width: 0; flex-shrink: 1; overflow: hidden; text-overflow: ellipsis; }
.hint.warn { color: #fbbf24; }
.grow { flex: 1; }
.seg { display: flex; border: 1px solid #383c46; border-radius: 6px; overflow: hidden; }
.seg button { background: #262a31; color: #c9ccd3; border: 0; padding: 4px 9px; font-size: 12px; border-right: 1px solid #383c46; }
.seg button:last-child { border-right: 0; }
.seg button.on { background: #3b82f6; color: white; }
.seg button:disabled { color: #5b616b; }
.ib { background: #262a31; border: 1px solid #383c46; color: #d7dae0; border-radius: 5px; width: 28px; height: 26px; }
</style>
