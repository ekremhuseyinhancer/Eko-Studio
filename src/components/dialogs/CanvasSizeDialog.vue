<script setup lang="ts">
import { ref } from "vue";
import Modal from "./Modal.vue";
import AnchorPicker from "./AnchorPicker.vue";
import { api } from "../../api";
import { run, store, toast } from "../../store";
import type { Anchor } from "../../types";

const emit = defineEmits<{ (e: "close"): void }>();
const w = ref(store.doc.width);
const h = ref(store.doc.height);
const anchor = ref<Anchor>("center");
async function apply() {
  if (w.value === store.doc.width && h.value === store.doc.height) {
    toast(`Görsel zaten ${w.value} × ${h.value} px; değişiklik yapılmadı.`);
    emit("close");
    return;
  }
  if (await run(() => api.canvasSize(w.value, h.value, anchor.value))) emit("close");
}
</script>

<template>
  <Modal title="Tuval boyutu" @close="emit('close')">
    <p class="muted small">İçerik ölçeklenmez; tuval referans noktasına göre büyür veya küçülür. Taşan içerik silinmez, tuval dışında kalır.</p>
    <div class="kv"><span>Şu anki tuval</span><b>{{ store.doc.width }} × {{ store.doc.height }} px</b></div>
    <div class="row">
      <label>Genişlik <input v-model.number="w" type="number" min="1" max="20000" /> px</label>
      <label>Yükseklik <input v-model.number="h" type="number" min="1" max="20000" /> px</label>
    </div>
    <div class="row"><span>Referans noktası</span><AnchorPicker v-model="anchor" /></div>
    <template #footer>
      <button class="btn" @click="emit('close')">Vazgeç</button>
      <button class="btn primary" @click="apply">Uygula</button>
    </template>
  </Modal>
</template>
