<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import { api } from "../api";
import { active, findLayer, run, store } from "../store";
import * as A from "../actions";
import LayerThumb from "./LayerThumb.vue";
import type { BlendMode, LayerDto, LayerId } from "../types";

const blends: { id: BlendMode; label: string }[] = [
  { id: "normal", label: "Normal" },
  { id: "multiply", label: "Çarp (Multiply)" },
  { id: "screen", label: "Ekran (Screen)" },
  { id: "overlay", label: "Bindirme (Overlay)" },
  { id: "darken", label: "Koyulaştır" },
  { id: "lighten", label: "Açıklaştır" },
  { id: "soft-light", label: "Yumuşak ışık" },
  { id: "difference", label: "Fark" },
];

interface Row { l: LayerDto; depth: number; parent: LayerId | null; index: number }
const rows = computed<Row[]>(() => {
  const out: Row[] = [];
  const rec = (ls: LayerDto[], depth: number, parent: LayerId | null) =>
    ls.forEach((l, index) => {
      out.push({ l, depth, parent, index });
      if (l.children && l.expanded) rec(l.children, depth + 1, l.id);
    });
  rec(store.doc.layers, 0, null);
  return out;
});

const renaming = ref<LayerId | null>(null);
const renameText = ref("");
const renameInput = ref<HTMLInputElement[]>();

function select(l: LayerDto, e: MouseEvent, target: "pixels" | "mask" = "pixels") {
  if (e.metaKey || e.ctrlKey) {
    store.selected = store.selected.includes(l.id) ? store.selected.filter((i) => i !== l.id) : [...store.selected, l.id];
  } else if (e.shiftKey && store.selected.length) {
    const ids = rows.value.map((r) => r.l.id);
    const a = ids.indexOf(store.selected[store.selected.length - 1]);
    const b = ids.indexOf(l.id);
    const [s, t] = a < b ? [a, b] : [b, a];
    store.selected = ids.slice(s, t + 1);
  } else {
    store.selected = [l.id];
  }
  store.editTarget = target === "mask" && l.mask ? "mask" : "pixels";
}

async function startRename(l: LayerDto) {
  renaming.value = l.id;
  renameText.value = l.name;
  await nextTick();
  renameInput.value?.[0]?.select();
}
async function commitRename(l: LayerDto) {
  if (renaming.value !== l.id) return;
  renaming.value = null;
  if (renameText.value.trim() && renameText.value !== l.name) await run(() => api.patchLayer(l.id, { name: renameText.value }));
}

// ---- sürükle bırak
const dragId = ref<LayerId | null>(null);
const dropHint = ref<{ id: LayerId; where: "above" | "below" | "into" } | null>(null);

function onDragStart(l: LayerDto, e: DragEvent) {
  dragId.value = l.id;
  e.dataTransfer?.setData("text/plain", String(l.id));
  if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
}
function onDragOver(r: Row, e: DragEvent) {
  if (dragId.value == null || dragId.value === r.l.id) return;
  e.preventDefault();
  const el = e.currentTarget as HTMLElement;
  const rect = el.getBoundingClientRect();
  const f = (e.clientY - rect.top) / rect.height;
  const where = r.l.kind === "group" && f > 0.3 && f < 0.7 ? "into" : f < 0.5 ? "above" : "below";
  dropHint.value = { id: r.l.id, where };
}
async function onDrop(r: Row) {
  const id = dragId.value;
  const h = dropHint.value;
  dragId.value = null;
  dropHint.value = null;
  if (id == null || !h || id === r.l.id) return;
  let parent: LayerId | null, index: number;
  if (h.where === "into") {
    parent = r.l.id;
    index = 0;
  } else {
    parent = r.parent;
    const sibs = (parent == null ? store.doc.layers : findLayer(parent)?.children ?? []).filter((x) => x.id !== id);
    const pos = sibs.findIndex((x) => x.id === r.l.id);
    index = h.where === "above" ? pos : pos + 1;
  }
  await run(() => api.moveLayer(id, parent, Math.max(0, index)));
}

const opacityKey = ref<string | null>(null);
async function setOpacity(v: number) {
  const a = active.value;
  if (!a) return;
  opacityKey.value ??= `op-${Date.now()}`;
  await run(() => api.patchLayer(a.id, { opacity: v / 100 }, opacityKey.value));
}
async function endOpacity() {
  opacityKey.value = null;
  await api.sealHistory();
}
const kindIcon = (l: LayerDto) => ({ raster: "", text: "T", shape: "◆", group: "" }[l.kind]);
</script>

<template>
  <section class="panel layers">
    <header class="ph">
      <span>Katmanlar</span>
    </header>
    <div v-if="active" class="row-ctrls">
      <select :value="active.blend" :disabled="active.effectiveLocked" title="Karışım modu" @change="run(() => api.patchLayer(active!.id, { blend: ($event.target as HTMLSelectElement).value }))">
        <option v-for="b in blends" :key="b.id" :value="b.id">{{ b.label }}</option>
      </select>
      <label title="Opaklık">
        <input type="range" min="0" max="100" :value="Math.round(active.opacity * 100)" :disabled="active.effectiveLocked" @input="setOpacity(+($event.target as HTMLInputElement).value)" @change="endOpacity" />
        <span class="pct">{{ Math.round(active.opacity * 100) }}%</span>
      </label>
    </div>
    <div class="list" role="tree" aria-label="Katman listesi">
      <div
        v-for="r in rows"
        :key="r.l.id"
        class="layer"
        role="treeitem"
        :aria-selected="store.selected.includes(r.l.id)"
        :class="{
          sel: store.selected.includes(r.l.id),
          above: dropHint?.id === r.l.id && dropHint.where === 'above',
          below: dropHint?.id === r.l.id && dropHint.where === 'below',
          into: dropHint?.id === r.l.id && dropHint.where === 'into',
          hidden: !r.l.visible,
        }"
        :style="{ paddingLeft: 6 + r.depth * 16 + 'px' }"
        draggable="true"
        @dragstart="onDragStart(r.l, $event)"
        @dragover="onDragOver(r, $event)"
        @dragleave="dropHint = null"
        @drop.prevent="onDrop(r)"
        @click="select(r.l, $event)"
      >
        <button class="eye" :title="r.l.visible ? 'Gizle' : 'Göster'" @click.stop="run(() => api.patchLayer(r.l.id, { visible: !r.l.visible }))">
          {{ r.l.visible ? "👁" : "–" }}
        </button>
        <span v-if="r.l.clip" class="clip" title="Kırpma maskesi: alttaki katmanın alfası içinde">↳</span>
        <button v-if="r.l.kind === 'group'" class="exp" :title="r.l.expanded ? 'Daralt' : 'Genişlet'" @click.stop="run(() => api.patchLayer(r.l.id, { expanded: !r.l.expanded }))">
          {{ r.l.expanded ? "▾" : "▸" }}
        </button>
        <div
          v-if="r.l.kind !== 'group'"
          class="tb"
          :class="{ target: store.selected.includes(r.l.id) && store.editTarget === 'pixels' && !!r.l.mask }"
          title="Katman içeriği — tıklayınca fırça katmana boyar"
          @click.stop="select(r.l, $event, 'pixels')"
        >
          <LayerThumb :id="r.l.id" :rev="r.l.rev" :tick="r.l.kind === 'raster' ? 0 : store.thumbTick" />
          <span v-if="kindIcon(r.l)" class="kind">{{ kindIcon(r.l) }}</span>
        </div>
        <div v-else class="folder">📁</div>
        <div
          v-if="r.l.mask"
          class="tb mask"
          :class="{ target: store.selected.includes(r.l.id) && store.editTarget === 'mask', off: !r.l.mask.enabled }"
          :title="r.l.mask.enabled ? 'Katman maskesi — tıklayınca fırça maskeye boyar' : 'Maske devre dışı'"
          @click.stop="select(r.l, $event, 'mask')"
        >
          <LayerThumb :id="r.l.id" :rev="r.l.mask.rev" mask :tick="0" />
          <span v-if="!r.l.mask.enabled" class="x">✕</span>
        </div>
        <input
          v-if="renaming === r.l.id"
          ref="renameInput"
          v-model="renameText"
          class="rename"
          @click.stop
          @keydown.enter="commitRename(r.l)"
          @keydown.esc="renaming = null"
          @blur="commitRename(r.l)"
        />
        <span v-else class="name" :title="r.l.warning ?? r.l.name" @dblclick.stop="startRename(r.l)">
          {{ r.l.name }}<span v-if="r.l.warning" class="warn"> ⚠</span>
        </span>
        <button class="lock" :class="{ on: r.l.locked }" :title="r.l.locked ? 'Kilidi aç' : 'Kilitle'" @click.stop="run(() => api.patchLayer(r.l.id, { locked: !r.l.locked }))">
          {{ r.l.locked ? "🔒" : "🔓" }}
        </button>
      </div>
      <p v-if="!rows.length" class="muted small pad">Belge açık değil.</p>
    </div>
    <footer class="pf">
      <button title="Yeni katman (Ctrl+Shift+N)" :disabled="!store.doc.open" @click="A.newLayer">＋</button>
      <button title="Grupla (Ctrl+G)" :disabled="!active" @click="A.groupLayers">📁</button>
      <button title="Maske ekle (tümünü göster) — seçim varsa seçimden" :disabled="!active || !!active.mask" @click="A.addMask(store.doc.selection ? 'from-selection' : 'reveal-all')">◐</button>
      <button title="Kırpma maskesi (alttaki katmana)" :disabled="!active" @click="A.toggleClip">↳</button>
      <button title="Çoğalt (Ctrl+J)" :disabled="!active" @click="A.duplicateLayers">⧉</button>
      <button title="Yukarı" :disabled="!active" @click="A.stepLayer(true)">↑</button>
      <button title="Aşağı" :disabled="!active" @click="A.stepLayer(false)">↓</button>
      <button title="Sil (Delete)" :disabled="!active" @click="A.deleteLayers">🗑</button>
    </footer>
  </section>
</template>

<style scoped>
.layers { display: flex; flex-direction: column; min-height: 120px; }
.row-ctrls { display: flex; gap: 8px; align-items: center; padding: 6px 8px; border-bottom: 1px solid #2b2f37; }
.row-ctrls select { flex: 1; min-width: 0; }
.row-ctrls label { display: flex; align-items: center; gap: 4px; }
.row-ctrls input[type="range"] { width: 90px; }
.pct { width: 36px; text-align: right; font-size: 12px; color: #c9ccd3; }
.list { flex: 1; overflow-y: auto; }
.layer { display: flex; align-items: center; gap: 6px; height: 50px; padding-right: 6px; border-bottom: 1px solid #23262d; cursor: default; }
.layer:hover { background: #262a31; }
.layer.sel { background: #24364f; }
.layer.hidden .name, .layer.hidden .tb { opacity: 0.45; }
.layer.above { box-shadow: inset 0 2px 0 #60a5fa; }
.layer.below { box-shadow: inset 0 -2px 0 #60a5fa; }
.layer.into { outline: 2px solid #60a5fa; outline-offset: -2px; }
.eye, .lock, .exp { background: none; border: 0; color: #c9ccd3; width: 22px; padding: 0; font-size: 13px; }
.lock { opacity: 0.35; }
.lock.on { opacity: 1; }
.layer:hover .lock { opacity: 0.8; }
.clip { color: #93c5fd; width: 10px; }
.tb { position: relative; border: 2px solid transparent; border-radius: 4px; }
.tb.target { border-color: #fbbf24; }
.tb.mask.off { opacity: 0.5; }
.tb .kind { position: absolute; right: -2px; bottom: -2px; background: #111827; color: #fff; font-size: 9px; border-radius: 3px; padding: 0 3px; }
.tb .x { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; color: #ef4444; font-weight: 700; }
.folder { width: 44px; text-align: center; font-size: 22px; }
.name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; }
.warn { color: #fbbf24; }
.rename { flex: 1; min-width: 0; }
.pf { display: flex; gap: 2px; padding: 4px; border-top: 1px solid #2b2f37; }
.pf button { flex: 1; background: #262a31; border: 1px solid #343842; color: #d7dae0; border-radius: 5px; height: 28px; }
.pf button:disabled { opacity: 0.4; }
.pad { padding: 10px; }
</style>
