<script setup lang="ts">
import { computed, ref } from "vue";
import Modal from "./Modal.vue";
import AnchorPicker from "./AnchorPicker.vue";
import { api } from "../../api";
import { run, store, toast } from "../../store";
import type { Anchor, FitMode } from "../../types";

const emit = defineEmits<{ (e: "close"): void }>();
const w = ref(900);
const h = ref(600);
const mode = ref<FitMode>("cover");
const anchor = ref<Anchor>("center");
const pad = ref<"transparent" | "color">("transparent");
const color = ref("#ffffff");
const info = computed(() => {
  const W = store.doc.width, H = store.doc.height;
  const s = mode.value === "cover" ? Math.max(w.value / W, h.value / H) : Math.min(w.value / W, h.value / H);
  return { sw: Math.round(W * s), sh: Math.round(H * s), s };
});
const same = computed(() => w.value === store.doc.width && h.value === store.doc.height);
async function apply() {
  if (same.value) {
    toast(`Görsel zaten ${w.value} × ${h.value} px; değişiklik yapılmadı.`);
    emit("close");
    return;
  }
  const fill = mode.value === "contain" && pad.value === "color" ? color.value + "ff" : null;
  if (await run(() => api.fitToSize(w.value, h.value, mode.value, anchor.value, fill))) emit("close");
}
</script>

<template>
  <Modal title="Hedef ölçüye getir" :width="480" @close="emit('close')">
    <p class="muted small">Belge (tuval) tam olarak hedef piksel ölçüsü olur. Görsel asla esnetilmez; en-boy oranı korunur.</p>
    <div class="row">
      <label>Genişlik <input v-model.number="w" type="number" min="1" max="20000" /> px</label>
      <label>Yükseklik <input v-model.number="h" type="number" min="1" max="20000" /> px</label>
    </div>
    <fieldset>
      <legend>Yöntem</legend>
      <label class="chk"><input v-model="mode" type="radio" value="cover" /> Kırparak doldur — tamamen kaplar, taşan kısım kırpılır</label>
      <label class="chk"><input v-model="mode" type="radio" value="contain" /> Tamamını sığdır, boşluk ekle — görselin tamamı görünür</label>
    </fieldset>
    <div class="row"><span>Hizalama</span><AnchorPicker v-model="anchor" /></div>
    <fieldset v-if="mode === 'contain'">
      <legend>Boşluk</legend>
      <label class="chk"><input v-model="pad" type="radio" value="transparent" /> Şeffaf</label>
      <label class="chk"><input v-model="pad" type="radio" value="color" /> Renkle doldur <input v-model="color" type="color" :disabled="pad !== 'color'" /></label>
    </fieldset>
    <p v-if="same" class="small warn">Görsel zaten {{ w }} × {{ h }} px. Uygulamak hiçbir şeyi değiştirmez.</p>
    <p v-else class="small">{{ store.doc.width }} × {{ store.doc.height }} → içerik {{ info.sw }} × {{ info.sh }} px ({{ (info.s * 100).toFixed(1) }}%) → tuval {{ w }} × {{ h }} px</p>
    <template #footer>
      <button class="btn" @click="emit('close')">Vazgeç</button>
      <button class="btn primary" :disabled="same" @click="apply">Uygula</button>
    </template>
  </Modal>
</template>
