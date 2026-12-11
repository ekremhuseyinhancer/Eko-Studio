<script setup lang="ts">
// Görsel ayarları: önizleme geçicidir (belge değişmez); Uygula tek geri alma adımıdır,
// İptal kaynak görüntüye dokunmaz.
import { onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import Modal from "./Modal.vue";
import { api } from "../../api";
import { active, run, store, toast } from "../../store";
import type { AdjustParams } from "../../types";

const emit = defineEmits<{ (e: "close"): void }>();
const p = reactive<AdjustParams>({ brightness: 0, contrast: 0, saturation: 0, temperature: 0, grayscale: false, blur: 0, sharpen: 0 });
const layer = active.value;
const ok = ref(!!layer && layer.kind === "raster" && !layer.effectiveLocked);
const previewing = ref(false);
let timer = 0;
let seq = 0;
let applied = false;

async function preview() {
  if (!ok.value || !layer) return;
  const my = ++seq;
  previewing.value = true;
  try {
    await api.adjustPreview(layer.id, { ...p });
    if (my === seq) store.renderTick++;
  } catch (e) {
    toast(String(e), "error");
  } finally {
    if (my === seq) previewing.value = false;
  }
}
watch(p, () => {
  clearTimeout(timer);
  timer = window.setTimeout(preview, 90);
});

async function apply() {
  clearTimeout(timer);
  if (!layer) return;
  await api.adjustPreview(layer.id, { ...p }).catch(() => {});
  const r = await run(() => api.adjustApply(), "Ayar uygulanıyor…");
  if (r) {
    applied = true;
    emit("close");
  }
}
async function cancel() {
  clearTimeout(timer);
  await run(() => api.adjustCancel());
  emit("close");
}
function reset() {
  Object.assign(p, { brightness: 0, contrast: 0, saturation: 0, temperature: 0, grayscale: false, blur: 0, sharpen: 0 });
}
onMounted(() => {
  if (!layer) toast("Bir katman seçin.", "warn");
  else if (layer.kind !== "raster") toast("Ayarlar piksel katmanlarına uygulanır. Yazı/şekil için önce Katman › Rasterleştir.", "warn", 7000);
  else if (layer.effectiveLocked) toast("Katman kilitli.", "warn");
});
onBeforeUnmount(() => {
  clearTimeout(timer);
  if (!applied) api.adjustCancel().then(() => store.renderTick++).catch(() => {});
});
const sliders: { k: keyof AdjustParams; label: string; min: number; max: number; step?: number }[] = [
  { k: "brightness", label: "Parlaklık", min: -100, max: 100 },
  { k: "contrast", label: "Kontrast", min: -100, max: 100 },
  { k: "saturation", label: "Doygunluk", min: -100, max: 100 },
  { k: "temperature", label: "Renk sıcaklığı (soğuk ↔ sıcak)", min: -100, max: 100 },
  { k: "blur", label: "Bulanıklık (px)", min: 0, max: 100, step: 0.5 },
  { k: "sharpen", label: "Keskinleştirme (%)", min: 0, max: 300 },
];
</script>

<template>
  <Modal title="Görsel ayarları" :width="460" @close="cancel">
    <p v-if="layer" class="muted small">Katman: <b>{{ layer.name }}</b>. Önizleme belgeyi değiştirmez; “Uygula” geri alınabilir tek adımdır.</p>
    <template v-if="ok">
      <label v-for="s in sliders" :key="s.k" class="sl">
        <span>{{ s.label }}</span>
        <input v-model.number="(p[s.k] as number)" type="range" :min="s.min" :max="s.max" :step="s.step ?? 1" />
        <input v-model.number="(p[s.k] as number)" type="number" :min="s.min" :max="s.max" :step="s.step ?? 1" style="width: 62px" />
      </label>
      <label class="chk"><input v-model="p.grayscale" type="checkbox" /> Siyah-beyaz</label>
      <p class="small muted">{{ previewing ? "Önizleme hesaplanıyor…" : "Önizleme güncel." }}</p>
    </template>
    <template #footer>
      <button class="btn" @click="reset">Sıfırla</button>
      <button class="btn" @click="cancel">İptal</button>
      <button class="btn primary" :disabled="!ok" @click="apply">Uygula</button>
    </template>
  </Modal>
</template>

<style scoped>
.sl { display: grid; grid-template-columns: 170px 1fr auto; align-items: center; gap: 8px; }
</style>
