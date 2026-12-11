<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { api } from "../api";
import { active, gestureKey, run, store } from "../store";
import * as A from "../actions";
import ColorField from "./ColorField.vue";
import type { LayerDto, Shadow, ShapeKind, ShapeProps, TextProps, Transform } from "../types";

const a = computed<LayerDto | null>(() => active.value);
const locked = computed(() => !!a.value?.effectiveLocked);

// ---------------------------------------------------------------- dönüşüm
const keepAspect = ref(true);
const geom = computed(() => {
  const l = a.value;
  if (!l || l.kind === "group") return null;
  const t = l.transform;
  const w = Math.abs(t.sx) * l.boxW, h = Math.abs(t.sy) * l.boxH;
  return { x: t.cx - w / 2, y: t.cy - h / 2, w, h, rot: t.rotation };
});
const r2 = (v: number) => Math.round(v * 100) / 100;

async function setGeom(field: "x" | "y" | "w" | "h" | "rot", v: number) {
  const l = a.value;
  const g = geom.value;
  if (!l || !g || !isFinite(v)) return;
  const t: Transform = { ...l.transform };
  if (field === "x") t.cx = v + g.w / 2;
  if (field === "y") t.cy = v + g.h / 2;
  if (field === "rot") t.rotation = ((v + 180) % 360 + 360) % 360 - 180;
  if (field === "w" || field === "h") {
    if (v < 1) return;
    let fx = field === "w" ? v / g.w : 1;
    let fy = field === "h" ? v / g.h : 1;
    if (keepAspect.value) { if (field === "w") fy = fx; else fx = fy; }
    t.sx *= fx;
    t.sy *= fy;
    // sol-üst köşe sabit (döndürülmemiş kutu için)
    t.cx = g.x + (Math.abs(t.sx) * l.boxW) / 2;
    t.cy = g.y + (Math.abs(t.sy) * l.boxH) / 2;
  }
  const s = await run(() => api.setTransform(l.id, t));
  if (s && l.kind === "shape" && (field === "w" || field === "h")) await run(() => api.bakeShape(l.id, null));
}
async function resetTransform() {
  const l = a.value;
  if (!l) return;
  await run(() => api.setTransform(l.id, { ...l.transform, sx: 1, sy: 1, rotation: 0 }));
}

// ---------------------------------------------------------------- yazı
const textArea = ref<HTMLTextAreaElement>();
const textKey = ref<string>("");
const draft = ref<TextProps | null>(null);
watch(() => a.value?.id, () => {
  const l = a.value;
  draft.value = l?.text ? { ...l.text, shadow: l.text.shadow ? { ...l.text.shadow } : null } : null;
  textKey.value = gestureKey("txt");
}, { immediate: true });
watch(() => a.value?.text, (t) => {
  if (t && document.activeElement !== textArea.value) draft.value = { ...t, shadow: t.shadow ? { ...t.shadow } : null };
});
watch(() => store.focusText, async () => {
  await nextTick();
  textArea.value?.focus();
  textArea.value?.select();
});
let textTimer = 0;
function pushText(immediate = false) {
  const l = a.value;
  if (!l || !draft.value) return;
  clearTimeout(textTimer);
  const p = { ...draft.value };
  const go = () => run(() => api.setText(l.id, p, textKey.value));
  if (immediate) go(); else textTimer = window.setTimeout(go, 120);
}
function textBlur() {
  pushText(true);
  textKey.value = gestureKey("txt");
}

// ---------------------------------------------------------------- şekil
const sdraft = ref<ShapeProps | null>(null);
watch(() => a.value?.shape, (s) => { sdraft.value = s ? { ...s, shadow: s.shadow ? { ...s.shadow } : null } : null; }, { immediate: true });
let shapeKey = gestureKey("shp");
watch(() => a.value?.id, () => (shapeKey = gestureKey("shp")));
let shapeTimer = 0;
function pushShape() {
  const l = a.value;
  if (!l || !sdraft.value) return;
  clearTimeout(shapeTimer);
  const p = { ...sdraft.value };
  shapeTimer = window.setTimeout(() => run(() => api.setShape(l.id, p, shapeKey)), 60);
}
const shapeKinds: { id: ShapeKind; label: string }[] = [
  { id: "rect", label: "Dikdörtgen" }, { id: "rounded-rect", label: "Yuvarlatılmış dikdörtgen" }, { id: "circle", label: "Daire" },
  { id: "ellipse", label: "Elips" }, { id: "triangle", label: "Üçgen" }, { id: "line", label: "Çizgi" }, { id: "arrow", label: "Ok" },
];
const defaultShadow = (): Shadow => ({ color: "#000000a0", dx: 6, dy: 6, blur: 10 });
</script>

<template>
  <section class="panel props">
    <header class="ph"><span>Özellikler</span></header>
    <div class="body">
      <template v-if="!store.doc.open">
        <p class="muted small">Belge açık değil.</p>
      </template>
      <template v-else-if="!a">
        <div class="kv"><span>Belge (tuval)</span><b>{{ store.doc.width }} × {{ store.doc.height }} px</b></div>
        <p class="muted small">Bir katman seçin.</p>
      </template>
      <template v-else>
        <div class="kv">
          <span>{{ { raster: "Piksel katmanı", text: "Yazı katmanı", shape: "Şekil katmanı", group: "Grup" }[a.kind] }}</span>
          <b class="ellip">{{ a.name }}</b>
        </div>
        <p v-if="locked" class="note warn">🔒 Bu katman kilitli; düzenlemeler engellendi.</p>
        <p v-if="a.warning" class="note warn">⚠ {{ a.warning }}</p>

        <!-- dönüşüm -->
        <fieldset v-if="geom" :disabled="locked">
          <legend>Dönüşüm</legend>
          <div class="grid4">
            <label>X <input type="number" step="1" :value="r2(geom.x)" @change="setGeom('x', +($event.target as HTMLInputElement).value)" /></label>
            <label>Y <input type="number" step="1" :value="r2(geom.y)" @change="setGeom('y', +($event.target as HTMLInputElement).value)" /></label>
            <label>G <input type="number" step="1" min="1" :value="r2(geom.w)" title="Genişlik (px)" @change="setGeom('w', +($event.target as HTMLInputElement).value)" /></label>
            <label>Y <input type="number" step="1" min="1" :value="r2(geom.h)" title="Yükseklik (px)" @change="setGeom('h', +($event.target as HTMLInputElement).value)" /></label>
          </div>
          <div class="row">
            <label class="chk"><input v-model="keepAspect" type="checkbox" /> Oranı kilitle</label>
            <label>Açı <input type="number" step="1" :value="r2(geom.rot)" style="width: 64px" @change="setGeom('rot', +($event.target as HTMLInputElement).value)" />°</label>
          </div>
          <div class="row">
            <button class="btn sm" @click="A.flipLayer(true)">Yatay aynala</button>
            <button class="btn sm" @click="A.flipLayer(false)">Dikey aynala</button>
            <button class="btn sm" @click="resetTransform">Sıfırla</button>
          </div>
          <p class="muted small">Ölçek: {{ Math.round(a.transform.sx * 1000) / 10 }}% × {{ Math.round(a.transform.sy * 1000) / 10 }}% — kaynak pikseller korunur.</p>
        </fieldset>
        <fieldset v-else-if="a.kind === 'group' && a.bounds">
          <legend>Grup</legend>
          <p class="small">Sınırlar: {{ Math.round(a.bounds.w) }} × {{ Math.round(a.bounds.h) }} px. Grubu Taşı aracıyla taşıyın.</p>
        </fieldset>

        <fieldset :disabled="locked">
          <legend>Katman</legend>
          <label class="chk"><input type="checkbox" :checked="a.clip" @change="run(() => api.patchLayer(a!.id, { clip: ($event.target as HTMLInputElement).checked }))" /> Kırpma maskesi (alttaki katmanın alfası içinde göster)</label>
          <div class="row">
            <button v-if="a.kind === 'raster'" class="btn sm" @click="A.openDialogNamed('adjust')">Ayarlar…</button>
            <button v-if="a.kind === 'text' || a.kind === 'shape'" class="btn sm" @click="A.rasterizeLayer">Rasterleştir</button>
          </div>
        </fieldset>

        <!-- maske -->
        <fieldset :disabled="locked">
          <legend>Katman maskesi</legend>
          <template v-if="a.mask">
            <div class="seg wide">
              <button :class="{ on: store.editTarget === 'pixels' }" @click="store.editTarget = 'pixels'">Katmanı düzenle</button>
              <button :class="{ on: store.editTarget === 'mask' }" @click="store.editTarget = 'mask'">Maskeyi düzenle</button>
            </div>
            <p class="small" :class="store.editTarget === 'mask' ? 'warn' : 'muted'">
              {{ store.editTarget === "mask" ? "Fırça/silgi şu an MASKEYE boyar (siyah gizler, beyaz gösterir)." : "Fırça/silgi katman piksellerine boyar." }}
            </p>
            <div class="row">
              <label class="chk"><input type="checkbox" :checked="a.mask.enabled" @change="A.maskOp(($event.target as HTMLInputElement).checked ? 'enable' : 'disable')" /> Etkin</label>
              <button class="btn sm" @click="A.maskOp('invert')">Ters çevir</button>
              <button class="btn sm danger" @click="A.maskOp('delete')">Kaldır</button>
            </div>
          </template>
          <template v-else>
            <div class="row">
              <button class="btn sm" @click="A.addMask('reveal-all')">Maske ekle</button>
              <button class="btn sm" @click="A.addMask('hide-all')">Gizleyen maske</button>
              <button class="btn sm" :disabled="!store.doc.selection" @click="A.addMask('from-selection')">Seçimden</button>
            </div>
          </template>
        </fieldset>

        <!-- yazı -->
        <fieldset v-if="a.kind === 'text' && draft" :disabled="locked">
          <legend>Yazı</legend>
          <textarea ref="textArea" v-model="draft.text" rows="3" spellcheck="false" @input="pushText()" @blur="textBlur" />
          <label>Yazı tipi
            <select v-model="draft.fontFamily" @change="pushText(true)">
              <option v-if="!store.fonts.includes(draft.fontFamily)" :value="draft.fontFamily">{{ draft.fontFamily }} (bulunamadı)</option>
              <option v-for="f in store.fonts" :key="f" :value="f">{{ f }}</option>
            </select>
          </label>
          <div class="row">
            <label>Boyut <input v-model.number="draft.fontSize" type="number" min="1" max="2000" style="width: 64px" @change="pushText(true)" /></label>
            <label>Satır <input v-model.number="draft.lineHeight" type="number" min="0.5" max="5" step="0.05" style="width: 60px" @change="pushText(true)" /></label>
            <ColorField v-model="draft.color" alpha @commit="pushText(true)" />
          </div>
          <div class="row">
            <div class="seg">
              <button :class="{ on: draft.align === 'left' }" @click="draft.align = 'left'; pushText(true)">Sol</button>
              <button :class="{ on: draft.align === 'center' }" @click="draft.align = 'center'; pushText(true)">Orta</button>
              <button :class="{ on: draft.align === 'right' }" @click="draft.align = 'right'; pushText(true)">Sağ</button>
            </div>
            <label class="chk"><input v-model="draft.bold" type="checkbox" @change="pushText(true)" /> <b>Kalın</b></label>
            <label class="chk"><input v-model="draft.italic" type="checkbox" @change="pushText(true)" /> <i>İtalik</i></label>
          </div>
          <label class="chk"><input type="checkbox" :checked="!!draft.shadow" @change="draft.shadow = ($event.target as HTMLInputElement).checked ? defaultShadow() : null; pushText(true)" /> Gölge</label>
          <div v-if="draft.shadow" class="row">
            <ColorField v-model="draft.shadow.color" alpha @commit="pushText(true)" />
            <label>X <input v-model.number="draft.shadow.dx" type="number" style="width: 48px" @change="pushText(true)" /></label>
            <label>Y <input v-model.number="draft.shadow.dy" type="number" style="width: 48px" @change="pushText(true)" /></label>
            <label>Bulanık <input v-model.number="draft.shadow.blur" type="number" min="0" style="width: 48px" @change="pushText(true)" /></label>
          </div>
        </fieldset>

        <!-- şekil -->
        <fieldset v-if="a.kind === 'shape' && sdraft" :disabled="locked">
          <legend>Şekil</legend>
          <label>Tür
            <select v-model="sdraft.kind" @change="pushShape">
              <option v-for="k in shapeKinds" :key="k.id" :value="k.id">{{ k.label }}</option>
            </select>
          </label>
          <div class="row">
            <label>G <input v-model.number="sdraft.w" type="number" min="1" style="width: 64px" @change="pushShape" /></label>
            <label>Y <input v-model.number="sdraft.h" type="number" min="1" style="width: 64px" @change="pushShape" /></label>
            <label v-if="sdraft.kind === 'rounded-rect'">Köşe <input v-model.number="sdraft.radius" type="number" min="0" style="width: 54px" @change="pushShape" /></label>
          </div>
          <div class="row">
            <label class="chk"><input type="checkbox" :checked="!!sdraft.fill" @change="sdraft.fill = ($event.target as HTMLInputElement).checked ? '#3b82f6ff' : null; pushShape()" /> Dolgu</label>
            <ColorField v-if="sdraft.fill" v-model="sdraft.fill" alpha @commit="pushShape" />
          </div>
          <div class="row">
            <label class="chk"><input type="checkbox" :checked="!!sdraft.stroke" @change="sdraft.stroke = ($event.target as HTMLInputElement).checked ? '#111827ff' : null; pushShape()" /> Kenarlık</label>
            <ColorField v-if="sdraft.stroke" v-model="sdraft.stroke" alpha @commit="pushShape" />
            <label>Kalınlık <input v-model.number="sdraft.strokeWidth" type="number" min="0" max="500" style="width: 54px" @change="pushShape" /></label>
          </div>
          <label class="chk"><input type="checkbox" :checked="!!sdraft.shadow" @change="sdraft.shadow = ($event.target as HTMLInputElement).checked ? defaultShadow() : null; pushShape()" /> Gölge</label>
          <div v-if="sdraft.shadow" class="row">
            <ColorField v-model="sdraft.shadow.color" alpha @commit="pushShape" />
            <label>X <input v-model.number="sdraft.shadow.dx" type="number" style="width: 48px" @change="pushShape" /></label>
            <label>Y <input v-model.number="sdraft.shadow.dy" type="number" style="width: 48px" @change="pushShape" /></label>
            <label>Bulanık <input v-model.number="sdraft.shadow.blur" type="number" min="0" style="width: 48px" @change="pushShape" /></label>
          </div>
        </fieldset>
      </template>
    </div>
  </section>
</template>

<style scoped>
.props { display: flex; flex-direction: column; min-height: 0; }
.body { flex: 1; overflow-y: auto; padding: 8px 10px 16px; display: flex; flex-direction: column; gap: 8px; }
fieldset { border: 1px solid #2f333c; border-radius: 8px; padding: 8px 10px 10px; display: flex; flex-direction: column; gap: 8px; margin: 0; }
fieldset:disabled { opacity: 0.6; }
legend { font-size: 11.5px; color: #9aa0aa; padding: 0 4px; text-transform: uppercase; letter-spacing: 0.04em; }
label { display: flex; align-items: center; gap: 6px; font-size: 12.5px; color: #c9ccd3; }
.grid4 { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; }
.grid4 input { width: 100%; min-width: 0; }
.row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
.kv { display: flex; justify-content: space-between; gap: 8px; font-size: 12.5px; }
.ellip { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 60%; }
textarea { width: 100%; resize: vertical; font-family: inherit; }
select { min-width: 0; flex: 1; }
.note { margin: 0; font-size: 12px; padding: 6px 8px; border-radius: 6px; background: #2a2d34; }
.warn { color: #fbbf24; }
.seg { display: flex; border: 1px solid #383c46; border-radius: 6px; overflow: hidden; }
.seg.wide button { flex: 1; }
.seg button { background: #262a31; color: #c9ccd3; border: 0; padding: 4px 9px; font-size: 12px; border-right: 1px solid #383c46; }
.seg button:last-child { border-right: 0; }
.seg button.on { background: #3b82f6; color: white; }
</style>
